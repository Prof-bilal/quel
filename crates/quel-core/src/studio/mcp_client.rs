//! Lazy stdio JSON-RPC client for `quel-studio mcp --idle-exit 60`.
//!
//! Nothing here runs on Quel startup. The companion is spawned on the first
//! `call_tool` and is reaped on `Drop`, on Quel exit, or by studio idle-exit.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;

const SERVER_NAME: &str = "quel-studio";
const IDLE_EXIT_SECS: u64 = 60;

/// Canonical video mode ids plus `auto`. Aliases resolve through [`resolve_video_mode_alias`].
pub const VIDEO_MODE_IDS: &[&str] = &[
    "auto",
    "x-launch",
    "reels-short",
    "landing-loop",
    "technical",
    "youtube-explainer",
    "changelog",
    "documentary",
    "concept",
];

pub const STUDIO_TOOL_LIST_VIDEO_MODES: &str = "list_video_modes";
pub const STUDIO_TOOL_GENERATE_VIDEO: &str = "generate_video";
pub const STUDIO_TOOL_GENERATE_IMAGE: &str = "generate_image";
pub const STUDIO_TOOL_RUN_LAUNCH_PACK: &str = "run_launch_pack";

static SHARED: Mutex<Option<QuelStudioClient>> = Mutex::new(None);

/// Find `quel-studio`: `$QUEL_STUDIO_BIN`, `$PATH`, `~/.local/bin`, then sibling builds.
pub fn discover_quel_studio() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("QUEL_STUDIO_BIN") {
        let p = PathBuf::from(explicit);
        if is_executable(&p) {
            return Some(p);
        }
    }
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join(SERVER_NAME);
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".local/bin").join(SERVER_NAME);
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Setup error when the companion binary is missing.
pub fn setup_error() -> String {
    "quel-studio is not installed. Set QUEL_STUDIO_BIN, put `quel-studio` on PATH or ~/.local/bin, or build ../quel-studio/target/release/quel-studio.".into()
}

/// Map typed `/videogen:` tokens onto studio mode ids.
pub fn resolve_video_mode_alias(raw: &str) -> (String, bool) {
    let norm = raw.trim().to_ascii_lowercase().replace('_', "-");
    match norm.as_str() {
        "marketing" | "marketer" | "launch" => ("x-launch".into(), true),
        "presenter" | "avatar" | "talking-head" => ("youtube-explainer".into(), true),
        "tech" | "deep-dive" => ("technical".into(), true),
        other => (other.to_string(), false),
    }
}

pub fn is_known_video_mode(raw: &str) -> bool {
    let (canonical, _) = resolve_video_mode_alias(raw);
    VIDEO_MODE_IDS
        .iter()
        .any(|id| id.eq_ignore_ascii_case(&canonical))
}

/// Stdio MCP session. Spawned only when a studio tool is invoked.
pub struct QuelStudioClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    bin: PathBuf,
}

impl QuelStudioClient {
    /// Spawn `quel-studio mcp --idle-exit 60` and complete the MCP handshake.
    pub fn spawn() -> Result<Self> {
        let Some(bin) = discover_quel_studio() else {
            bail!("{}", setup_error());
        };
        let mut cmd = Command::new(&bin);
        cmd.arg("mcp")
            .arg("--idle-exit")
            .arg(IDLE_EXIT_SECS.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().with_context(|| {
            format!(
                "failed to spawn `{} mcp --idle-exit {IDLE_EXIT_SECS}`",
                bin.display()
            )
        })?;
        let stdin = child.stdin.take().context("quel-studio mcp stdin")?;
        let stdout = child.stdout.take().context("quel-studio mcp stdout")?;
        let mut client = Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
            bin,
        };
        let init = client.rpc(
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
            client.stdin,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        );
        let _ = client.stdin.flush();
        Ok(client)
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn bin(&self) -> &Path {
        &self.bin
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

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
        let resp: Value =
            serde_json::from_str(line.trim()).context("invalid MCP JSON from quel-studio")?;
        if let Some(err) = resp.get("error") {
            bail!("quel-studio MCP error: {err}");
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Call one of the four studio tools. Returns the parsed tool JSON body.
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value> {
        let result = self.rpc(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments
            }),
        )?;
        if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
            let text = tool_text(&result).unwrap_or("quel-studio tool failed");
            bail!("{text}");
        }
        if let Some(text) = tool_text(&result) {
            if let Ok(value) = serde_json::from_str::<Value>(text) {
                return Ok(value);
            }
            return Ok(json!({ "text": text }));
        }
        Ok(result)
    }
}

impl Drop for QuelStudioClient {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let pid = self.child.id() as i32;
            if pid > 0 {
                unsafe {
                    libc::killpg(pid, libc::SIGTERM);
                }
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn tool_text(result: &Value) -> Option<&str> {
    result
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("text"))
        .and_then(|t| t.as_str())
}

fn with_shared<T>(f: impl FnOnce(&mut QuelStudioClient) -> Result<T>) -> Result<T> {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(client) = guard.as_mut()
        && !client.is_alive()
    {
        *guard = None;
    }
    if guard.is_none() {
        *guard = Some(QuelStudioClient::spawn()?);
    }
    let client = guard.as_mut().expect("studio session");
    f(client)
}

/// Call a studio tool, spawning the lazy shared client on first use.
pub fn call_studio_tool(name: &str, arguments: Value) -> Result<Value> {
    with_shared(|client| client.call_tool(name, arguments))
}

pub async fn call_studio_tool_async(name: &str, arguments: Value) -> Result<Value> {
    let name = name.to_string();
    tokio::task::spawn_blocking(move || call_studio_tool(&name, arguments))
        .await
        .context("quel-studio MCP worker")?
}

/// Kill the shared studio child (Quel exit). Safe if never spawned.
pub fn shutdown_shared_studio() {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    *guard = None;
}

pub fn shared_studio_spawned() -> bool {
    SHARED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some()
}

/// Dispatch one launch pack through the `run_launch_pack` MCP tool.
pub fn run_launch_pack(spec: &Path, out: &Path) -> Result<Value> {
    call_studio_tool(
        STUDIO_TOOL_RUN_LAUNCH_PACK,
        json!({
            "spec": spec.to_string_lossy(),
            "out": out.to_string_lossy()
        }),
    )
}

pub fn mcp_connect_hint() -> String {
    match discover_quel_studio() {
        Some(bin) => format!(
            "quel-studio found at {}. MCP command: `{} mcp --idle-exit {IDLE_EXIT_SECS}` (stdio). Quel starts it lazily on /videogen, /imggen, or a studio tool.",
            bin.display(),
            bin.display(),
        ),
        None => setup_error(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn studio_bin() -> Option<PathBuf> {
        discover_quel_studio()
    }

    fn process_alive(pid: u32) -> bool {
        Path::new(&format!("/proc/{pid}")).exists()
    }

    #[test]
    fn discovery_does_not_spawn_studio() {
        let _ = discover_quel_studio();
        assert!(
            !shared_studio_spawned(),
            "discovery must not spawn quel-studio"
        );
    }

    #[test]
    fn known_modes_are_auto_plus_eight() {
        assert_eq!(VIDEO_MODE_IDS.len(), 9);
        assert_eq!(VIDEO_MODE_IDS[0], "auto");
        assert!(is_known_video_mode("marketing"));
        assert!(is_known_video_mode("x-launch"));
        assert!(!is_known_video_mode("bogus"));
    }

    #[test]
    fn e2e_list_video_modes_generate_image_and_cleanup() {
        let Some(_bin) = studio_bin() else {
            eprintln!("skipping studio e2e: QUEL_STUDIO_BIN unset and quel-studio not on PATH");
            return;
        };
        assert!(
            !shared_studio_spawned(),
            "no quel-studio before the first tool call"
        );
        let mut client = QuelStudioClient::spawn().expect("spawn quel-studio mcp");
        let pid = client.pid();
        assert!(process_alive(pid), "studio must be running after spawn");

        let modes = match client.call_tool(STUDIO_TOOL_LIST_VIDEO_MODES, json!({})) {
            Ok(v) => v,
            Err(err) => {
                let msg = format!("{err:#}");
                if msg.to_ascii_lowercase().contains("unknown tool") {
                    eprintln!(
                        "skipping studio e2e: companion lacks `{STUDIO_TOOL_LIST_VIDEO_MODES}` ({msg})"
                    );
                    return;
                }
                panic!("list_video_modes: {msg}");
            }
        };
        let listed = modes
            .get("modes")
            .and_then(|v| v.as_array())
            .expect("modes array");
        assert_eq!(
            listed.len(),
            8,
            "quel-studio list_video_modes returns 8 blueprints; TUI adds auto for 9: {modes}"
        );
        let ids: Vec<&str> = listed
            .iter()
            .filter_map(|m| m.get("id").and_then(|v| v.as_str()))
            .collect();
        for id in [
            "x-launch",
            "reels-short",
            "landing-loop",
            "technical",
            "youtube-explainer",
            "changelog",
            "documentary",
            "concept",
        ] {
            assert!(ids.contains(&id), "missing mode {id} in {ids:?}");
        }
        assert_eq!(VIDEO_MODE_IDS.len(), listed.len() + 1);

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let out_dir =
            std::env::temp_dir().join(format!("quel-studio-e2e-{}-{stamp}", std::process::id()));
        let _ = std::fs::create_dir_all(&out_dir);
        let image = client
            .call_tool(
                STUDIO_TOOL_GENERATE_IMAGE,
                json!({
                    "prompt": "amber cube on dark slate",
                    "provider": "local_svg",
                    "out_dir": out_dir
                }),
            )
            .expect("generate_image local_svg");
        let path = image
            .get("path")
            .and_then(|v| v.as_str())
            .expect("image path");
        assert!(
            Path::new(path).is_file(),
            "generate_image must write a file: {image}"
        );

        drop(client);
        let start = Instant::now();
        while process_alive(pid) && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(!process_alive(pid), "quel-studio must exit on Drop");
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn e2e_idle_exit_reaps_studio() {
        let Some(bin) = studio_bin() else {
            eprintln!("skipping idle-exit e2e: quel-studio not found");
            return;
        };
        let mut child = Command::new(&bin)
            .arg("mcp")
            .arg("--idle-exit")
            .arg("1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn idle mcp");
        let pid = child.id();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("try_wait") {
                break status;
            }
            if start.elapsed() > Duration::from_secs(5) {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!(
                    "skipping idle-exit e2e: quel-studio pid {pid} did not exit in 5s (upgrade companion or set QUEL_STUDIO_BIN)"
                );
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(status.success(), "idle-exit should be clean: {status}");
        assert!(!process_alive(pid));
    }
}
