//! Lightweight Unix-domain-socket client helper for `quel-daemon`.
//! Shared by both `quel-tui` and `quel-desktop` (Tauri v2) so both talk to the
//! same running daemon instance (auto-starting it when absent).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::UnixStream;

/// Protocol version spoken by `quel-daemon` and its clients.
pub const DAEMON_API_VERSION: &str = "1";

/// Default socket path: `$XDG_RUNTIME_DIR/quel/daemon.sock`,
/// falling back to `~/.local/state/quel/daemon.sock`.
pub fn default_daemon_socket_path() -> PathBuf {
    if let Some(env_sock) = std::env::var_os("QUEL_DAEMON_SOCKET")
        && !env_sock.is_empty()
    {
        return PathBuf::from(env_sock);
    }
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("quel").join("daemon.sock");
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local").join("state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    state.join("quel").join("daemon.sock")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonRequest {
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonResponse {
    pub id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<DaemonErrorBody>,
}

/// Returns true if a `quel-daemon` is currently accepting connections on `sock`.
pub fn is_daemon_running(sock: &Path) -> bool {
    #[cfg(unix)]
    {
        UnixStream::connect(sock).is_ok()
    }
    #[cfg(not(unix))]
    {
        let _ = sock;
        false
    }
}

/// Send one synchronous JSON-RPC/NDJSON request to `quel-daemon` and return its response.
/// Skips any intermediate streaming `event` lines until the matching response arrives.
pub fn call_daemon(sock: &Path, method: &str, params: Value) -> Result<Value> {
    let mut result = None;
    call_daemon_streaming(sock, method, params, |_ev| {}).map(|v| {
        result = Some(v);
    })?;
    Ok(result.unwrap_or(Value::Null))
}

/// Send one synchronous request to `quel-daemon`, invoking `on_event` for each streamed NDJSON event line.
pub fn call_daemon_streaming<F>(
    sock: &Path,
    method: &str,
    params: Value,
    mut on_event: F,
) -> Result<Value>
where
    F: FnMut(Value),
{
    #[cfg(unix)]
    {
        let mut stream = UnixStream::connect(sock)
            .with_context(|| format!("failed to connect to quel-daemon at {}", sock.display()))?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;

        let id = uuid::Uuid::new_v4().to_string();
        let req = DaemonRequest {
            id: id.clone(),
            method: method.to_string(),
            params,
        };
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        stream.write_all(line.as_bytes())?;
        stream.flush()?;

        let reader = BufReader::new(stream);
        for raw in reader.lines() {
            let raw = raw.context("reading response from quel-daemon")?;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let val: Value = serde_json::from_str(trimmed)
                .with_context(|| format!("invalid JSON from quel-daemon: {trimmed}"))?;
            if val.get("event").is_some() && val.get("ok").is_none() {
                on_event(val);
                continue;
            }
            let resp: DaemonResponse = serde_json::from_value(val)
                .context("unexpected response envelope from quel-daemon")?;
            if resp.ok {
                return Ok(resp.result.unwrap_or(Value::Null));
            }
            let err = resp.error.unwrap_or(DaemonErrorBody {
                code: "unknown".into(),
                message: "daemon returned error without details".into(),
            });
            bail!("quel-daemon error [{}]: {}", err.code, err.message);
        }
        bail!("quel-daemon closed socket before sending response")
    }
    #[cfg(not(unix))]
    {
        let _ = (sock, method, params, on_event);
        bail!("quel-daemon Unix socket client is only supported on Unix")
    }
}

/// Find the `quel-daemon` binary next to the current executable, in `$PATH`, or in cargo target dirs.
pub fn find_daemon_binary() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("quel-daemon");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join("quel-daemon");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Ensure a `quel-daemon` is running on `sock`, auto-spawning it detached if absent.
pub fn ensure_daemon_running(sock: &Path) -> Result<()> {
    if is_daemon_running(sock) {
        return Ok(());
    }
    let Some(bin) = find_daemon_binary() else {
        bail!(
            "quel-daemon is not running at {} and `quel-daemon` binary was not found in PATH or next to current executable",
            sock.display()
        );
    };
    let mut cmd = Command::new(bin);
    cmd.arg("--socket")
        .arg(sock)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc::setsid();
                Ok(())
            });
        }
    }
    cmd.spawn().context("failed to auto-start quel-daemon")?;

    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if is_daemon_running(sock) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!(
        "timed out waiting for quel-daemon to bind {}",
        sock.display()
    )
}

/// Convenience helper returning daemon status JSON (`daemon.status`).
pub fn daemon_status(sock: &Path) -> Result<Value> {
    call_daemon(sock, "daemon.status", json!({}))
}

/// Convenience helper listing workspace threads from the shared daemon store.
pub fn daemon_list_threads(sock: &Path, project_path: &str) -> Result<Vec<crate::WorkspaceThread>> {
    let val = call_daemon(
        sock,
        "threads.list",
        json!({ "project_path": project_path }),
    )?;
    let threads = val
        .get("threads")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    Ok(serde_json::from_value(threads)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_socket_path_uses_daemon_sock_filename() {
        let p = default_daemon_socket_path();
        assert_eq!(p.file_name().and_then(|s| s.to_str()), Some("daemon.sock"));
    }

    #[test]
    fn daemon_running_returns_false_for_missing_socket() {
        let missing = PathBuf::from("/tmp/quel-nonexistent-daemon-test.sock");
        assert!(!is_daemon_running(&missing));
    }
}
