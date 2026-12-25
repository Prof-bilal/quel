//! Lazy `quel-studio` discovery and stdio MCP client.
//!
//! Nothing here runs on startup. The companion binary is spawned on the first
//! `/imggen` or `/videogen` tool call and is reaped by `mcp_mux::reap_idle_servers`
//! after `DEFAULT_MCP_IDLE_TTL_SECS`.

use crate::mcp_mux::{DEFAULT_MCP_IDLE_TTL_SECS, QuelMcpMux};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const SERVER_ID: &str = "quel-studio";

static MUX: OnceLock<QuelMcpMux> = OnceLock::new();
static SESSION: Mutex<Option<StudioSession>> = Mutex::new(None);

struct StudioSession {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

/// Install the shared mux used to track the lazy `quel-studio` child.
pub fn set_mux(mux: QuelMcpMux) {
    mux.register_lazy_server(SERVER_ID);
    let _ = MUX.set(mux);
}

pub fn mux() -> Option<&'static QuelMcpMux> {
    MUX.get()
}

/// Find `quel-studio` on demand: `$PATH`, `~/.local/bin`, then sibling builds.
pub fn discover_quel_studio() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("QUEL_STUDIO_BIN") {
        let p = PathBuf::from(explicit);
        if is_executable(&p) {
            return Some(p);
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join("quel-studio");
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".local/bin/quel-studio");
        if is_executable(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(8) {
            for rel in [
                "quel-studio/target/release/quel-studio",
                "quel-studio/target/debug/quel-studio",
                "../quel-studio/target/release/quel-studio",
                "../quel-studio/target/debug/quel-studio",
            ] {
                let p = dir.join(rel);
                if is_executable(&p) {
                    return Some(std::fs::canonicalize(&p).unwrap_or(p));
                }
            }
        }
    }
    let cwd = std::env::current_dir().ok()?;
    for dir in cwd.ancestors().take(6) {
        for rel in [
            "quel-studio/target/release/quel-studio",
            "quel-studio/target/debug/quel-studio",
            "../quel-studio/target/release/quel-studio",
            "../quel-studio/target/debug/quel-studio",
        ] {
            let p = dir.join(rel);
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    None
}

pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn missing_studio_hint() -> String {
    "quel-studio is not installed. Install it in PATH or ~/.local/bin, or build it in ../quel-studio/target/release/quel-studio.".into()
}

/// Dispatch one launch pack to `quel-studio run`. Returns stdout JSON manifest.
pub fn run_launch_pack(spec: &Path, out: &Path) -> Result<String> {
    let Some(bin) = discover_quel_studio() else {
        bail!("{}", missing_studio_hint());
    };
    let output = Command::new(&bin)
        .arg("run")
        .arg("--spec")
        .arg(spec)
        .arg("--out")
        .arg(out)
        .output()
        .with_context(|| format!("failed to start {}", bin.display()))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        bail!("quel-studio failed: {}", err.trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Connection hint for `/connect mcp`. No process starts unless the caller opens it.
pub fn mcp_connect_hint() -> String {
    match discover_quel_studio() {
        Some(bin) => format!(
            "quel-studio found at {}. MCP command: `{} mcp` (stdio, auto-exits after 60s idle). Quel starts it lazily via mcp_mux (idle TTL {}s).",
            bin.display(),
            bin.display(),
            DEFAULT_MCP_IDLE_TTL_SECS
        ),
        None => missing_studio_hint(),
    }
}

fn spawn_session() -> Result<StudioSession> {
    let Some(bin) = discover_quel_studio() else {
        bail!("{}", missing_studio_hint());
    };
    let mut cmd = Command::new(&bin);
    cmd.arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn `{} mcp`", bin.display()))?;
    let stdin = child.stdin.take().context("quel-studio mcp stdin")?;
    let stdout = child.stdout.take().context("quel-studio mcp stdout")?;
    let mut session = StudioSession {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        next_id: 1,
    };
    let init = session.rpc(
        "initialize",
        json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "quel", "version": env!("CARGO_PKG_VERSION") }
        }),
    )?;
    if init.get("error").is_some() {
        bail!("quel-studio initialize failed: {init}");
    }
    let _ = writeln!(
        session.stdin,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    );
    let _ = session.stdin.flush();
    if let Some(mux) = mux() {
        mux.mark_server_used(SERVER_ID, Some(session.child.id()), Instant::now());
    }
    Ok(session)
}

impl StudioSession {
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        writeln!(self.stdin, "{}", serde_json::to_string(&req)?)?;
        self.stdin.flush()?;
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line)?;
        if n == 0 {
            bail!("quel-studio MCP closed stdout");
        }
        let resp: Value = serde_json::from_str(line.trim()).context("invalid MCP JSON from quel-studio")?;
        if let Some(err) = resp.get("error") {
            bail!("quel-studio MCP error: {err}");
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn with_session<T>(f: impl FnOnce(&mut StudioSession) -> Result<T>) -> Result<T> {
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(session) = guard.as_mut()
        && session.child.try_wait().ok().flatten().is_some()
    {
        *guard = None;
    }
    if guard.is_none() {
        *guard = Some(spawn_session()?);
    }
    let session = guard.as_mut().expect("session");
    let result = f(session);
    if let Some(mux) = mux() {
        mux.mark_server_used(SERVER_ID, Some(session.child.id()), Instant::now());
    }
    result
}

/// Call a `quel-studio` MCP tool. Spawns the server on first use.
pub fn call_studio_tool(name: &str, arguments: Value) -> Result<Value> {
    let result = with_session(|session| {
        session.rpc(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments
            }),
        )
    })?;
    if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        let text = result
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("quel-studio tool failed");
        bail!("{text}");
    }
    let text = result
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("text"))
        .and_then(|t| t.as_str());
    if let Some(text) = text {
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            return Ok(value);
        }
        return Ok(json!({ "text": text }));
    }
    Ok(result)
}

pub async fn call_studio_tool_async(name: &str, arguments: Value) -> Result<Value> {
    let name = name.to_string();
    tokio::task::spawn_blocking(move || call_studio_tool(&name, arguments))
        .await
        .context("quel-studio MCP worker")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_spawn_studio_on_discovery() {
        let _ = discover_quel_studio();
        assert!(
            SESSION.lock().unwrap().is_none(),
            "discovery must not spawn quel-studio"
        );
        assert!(
            mux().is_none_or(|m| !m.is_server_spawned(SERVER_ID)),
            "mux must stay idle until first tool call"
        );
    }
}
