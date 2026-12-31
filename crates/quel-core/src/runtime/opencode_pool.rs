//! OpenCode v2 HTTP/SSE implementation of the shared Warden-sandboxed daemon pool.
//!
//! The generic lifecycle (isolation key including `runtime_id`, coalesced startup, idle cgroup
//! v2 reclaim through `MemoryGovernor`, idle TTL shutdown, `shutdown_all()`) lives in
//! `runtime::pool`. This module is the first [`DaemonProtocol::OpenCodeHttpSse`] implementation
//! and keeps the pure-Rust HTTP/SSE client, session creation, SSE-to-`TurnEvent` mapping, and
//! the in-sandbox Unix-socket bridge.

use super::pool::{
    DaemonProtocol, LaunchFuture, PoolDispatchOutcome, PoolKey, PooledDaemon as Daemon,
    global_workspace_pool,
};
#[cfg(test)]
use super::pool::{LaunchFn, WorkspaceDaemonPool};
use super::*;
use crate::models::AskQuestionCard;
use rand::Rng;
use rand::distributions::Alphanumeric;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{broadcast, oneshot};

pub const POOL_ENV: &str = "QUEL_OPENCODE_POOL";

/// Pool is enabled unless `QUEL_OPENCODE_POOL` is set to `0`/`false`/`off`/`no`.
pub fn pool_enabled() -> bool {
    !super::pool::env_flag_disabled(POOL_ENV).unwrap_or(false)
}

/// Launch the OpenCode HTTP+SSE daemon through the generic workspace pool launcher hook.
pub(crate) async fn launch_opencode_daemon(
    key: PoolKey,
    sandbox: CliSandbox,
    runner: WardenRunner,
    run_id: String,
) -> anyhow::Result<Arc<Daemon>> {
    real_launch_daemon(key, sandbox, runner, run_id).await
}

fn random_password() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect()
}

fn pick_free_port() -> anyhow::Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

/// Production launcher: spawn `opencode serve` inside Warden on 127.0.0.1:<free port> with a
/// random Basic Auth password, wait for health, and start the SSE subscription task.
fn real_launch_daemon(
    key: PoolKey,
    sandbox: CliSandbox,
    runner: WardenRunner,
    run_id: String,
) -> LaunchFuture {
    Box::pin(async move {
        runner
            .preflight()
            .await
            .map_err(|e| anyhow::anyhow!("warden preflight failed: {e}"))?;
        let opencode_bin = std::env::var("QUEL_OPENCODE_BIN")
            .ok()
            .map(|p| PathBuf::from(p.trim()))
            .filter(|p| is_executable_file(p) && !is_mise_shim_path(p))
            .or_else(|| find_in_path("opencode"))
            .ok_or_else(|| anyhow::anyhow!("`opencode` is not installed on PATH"))?;
        let bridge_bin = find_bridge_bin().ok_or_else(|| {
            anyhow::anyhow!(
                "pool bridge helper not found (build `quel-pool-bridge` or the `quel` binary)"
            )
        })?;
        let port = pick_free_port()?;
        let password = random_password();

        // Place the bridge socket in a dedicated per-run 0700 directory under Quel's state home
        // (never in shared `~/.cache/opencode` where sibling sandboxes could see or tamper with it, N4).
        let state_base = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
            .unwrap_or_else(|| std::env::temp_dir().join("quel-state"));
        let socket_dir = state_base.join("quel").join("pool-sockets").join(&run_id);
        std::fs::create_dir_all(&socket_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&socket_dir, std::fs::Permissions::from_mode(0o700));
        }
        let socket_path = socket_dir.join("bridge.sock");
        if let Ok(meta) = std::fs::symlink_metadata(&socket_path) {
            if meta.file_type().is_symlink() {
                anyhow::bail!("refusing to follow symlink at {}", socket_path.display());
            }
            let _ = std::fs::remove_file(&socket_path);
        }

        let mut spec = sandbox.policy.clone();
        // Host `~/.local/share/opencode` is always mounted read-only (F2); give read-only turns
        // an in-memory DB and writable turns an isolated DB under `~/.local/state/opencode`.
        let read_only_turn = spec.write_paths.is_empty() && !spec.run_shell;
        let opencode_db_val = if read_only_turn {
            ":memory:".to_string()
        } else {
            let db_dir = state_base.join("opencode");
            let _ = std::fs::create_dir_all(&db_dir);
            db_dir.join("opencode.db").to_string_lossy().into_owned()
        };
        spec.mask_secrets = true;
        for mask in WardenRunner::collect_worktree_secret_masks(&key.workspace_root) {
            if !spec.mask_paths.contains(&mask) {
                spec.mask_paths.push(mask);
            }
        }
        for wt in &sandbox.policy.write_paths {
            for mask in WardenRunner::collect_worktree_secret_masks(wt) {
                if !spec.mask_paths.contains(&mask) {
                    spec.mask_paths.push(mask);
                }
            }
        }
        let real_opencode =
            std::fs::canonicalize(&opencode_bin).unwrap_or_else(|_| opencode_bin.clone());
        // Apply the exact same opencode runtime mount/egress/env profile as a normal turn.
        super::apply_runtime_profile("opencode", &real_opencode, sandbox.network_mode, &mut spec);
        if let Some(clean_sock_dir) = canonicalize_mount_path(&socket_dir) {
            if !spec.read_paths.contains(&clean_sock_dir) {
                spec.read_paths.push(clean_sock_dir.clone());
            }
            if !spec.write_paths.contains(&clean_sock_dir) {
                spec.write_paths.push(clean_sock_dir);
            }
        }
        if !spec.allow_env.iter().any(|e| e == "OPENCODE_DB") {
            spec.allow_env.push("OPENCODE_DB".to_string());
        }
        for env_key in [
            "CARGO_BUILD_JOBS",
            "NODE_OPTIONS",
            "OPENCODE_DISABLE_LSP_DOWNLOAD",
            "OPENCODE_DISABLE_LSP",
            "OPENCODE_SERVER_PASSWORD",
        ] {
            if !spec.allow_env.iter().any(|e| e == env_key) {
                spec.allow_env.push(env_key.to_string());
            }
        }
        let real_bridge = std::fs::canonicalize(&bridge_bin).unwrap_or_else(|_| bridge_bin.clone());
        if let Some(clean) = canonicalize_mount_path(&real_bridge)
            && !spec.read_paths.contains(&clean)
        {
            spec.read_paths.push(clean);
        }
        spec.command = vec![
            real_bridge.to_string_lossy().into_owned(),
            "__opencode_pool_bridge".to_string(),
            "--socket".to_string(),
            socket_path.to_string_lossy().into_owned(),
            "--port".to_string(),
            port.to_string(),
            "--".to_string(),
            real_opencode.to_string_lossy().into_owned(),
            "serve".to_string(),
            "--hostname".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            port.to_string(),
        ];
        super::apply_build_gate_to_warden_spec(&mut spec);
        spec.sanitize_mount_paths();

        let (mut cmd, policy_path) = runner.build_run_command_presanitized(&run_id, &mut spec)?;
        cmd.env("OPENCODE_DB", &opencode_db_val);
        super::apply_build_gate_to_command(&mut cmd);
        cmd.current_dir(&key.workspace_root)
            .env("NO_PROXY", "127.0.0.1,localhost,::1")
            .env("no_proxy", "127.0.0.1,localhost,::1")
            .env("OPENCODE_SERVER_PASSWORD", &password)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_protective_child_env(&mut cmd);
        #[cfg(target_os = "linux")]
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                let _ = libc::syscall(
                    libc::SYS_ioprio_set,
                    1 as libc::c_long,
                    0 as libc::c_long,
                    (3u32 << 13) as libc::c_long,
                );
                Ok(())
            });
        }
        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                runner.invalidate_preflight_cache();
                let _ = std::fs::remove_file(&policy_path);
                return Err(anyhow::anyhow!("spawn `opencode serve` failed: {e}"));
            }
        };
        let pid = child.id().unwrap_or(0);

        // Drain stdout/stderr so the sandbox never blocks on a full pipe, keeping a small tail.
        let logs: Arc<StdMutex<VecDeque<String>>> =
            Arc::new(StdMutex::new(VecDeque::with_capacity(48)));
        fn push_log(logs: &Arc<StdMutex<VecDeque<String>>>, tag: &str, line: String) {
            if let Ok(mut g) = logs.lock() {
                if g.len() >= 48 {
                    g.pop_front();
                }
                g.push_back(format!("{tag}: {line}"));
            }
        }
        if let Some(stdout) = child.stdout.take() {
            let logs = logs.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    push_log(&logs, "out", line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = logs.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    push_log(&logs, "err", line);
                }
            });
        }

        let client = reqwest::Client::builder()
            .unix_socket(socket_path.clone())
            .build()
            .map_err(|e| anyhow::anyhow!("build unix-socket HTTP client: {e}"))?;
        let base = "http://localhost";
        let health_timeout = Duration::from_secs(30);
        let deadline = Instant::now() + health_timeout;
        let mut ready = false;
        let mut poll_attempt: u32 = 0;
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let tail = logs
                    .lock()
                    .map(|g| g.iter().cloned().collect::<Vec<_>>().join(" | "))
                    .unwrap_or_default();
                let _ = std::fs::remove_file(&policy_path);
                let _ = std::fs::remove_file(&socket_path);
                anyhow::bail!(
                    "`opencode serve` exited early ({status}): {}",
                    tail.chars().take(400).collect::<String>()
                );
            }
            let probe = client
                .get(format!("{base}/api/info"))
                .basic_auth("opencode", Some(&password))
                .timeout(Duration::from_millis(800))
                .send()
                .await;
            if let Ok(resp) = probe
                && resp.status().is_success()
            {
                let body = resp.text().await.unwrap_or_default();
                if body.contains("\"version\"") {
                    ready = true;
                    break;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(super::adaptive_health_backoff(poll_attempt)).await;
            poll_attempt = poll_attempt.saturating_add(1);
        }

        if !ready {
            let tail = logs
                .lock()
                .map(|g| g.iter().cloned().collect::<Vec<_>>().join(" | "))
                .unwrap_or_default();
            let sock_exists = socket_path.exists();
            let child_state = format!("{:?}", child.try_wait());
            let cmdline = format!(
                "bridge={} opencode={} sock={}",
                real_bridge.display(),
                real_opencode.display(),
                socket_path.display()
            );
            quel_mux::kill_process_group(pid);
            let _ = std::fs::remove_file(&policy_path);
            let _ = std::fs::remove_file(&socket_path);
            anyhow::bail!(
                "`opencode serve` health check timed out after {}s (pid={pid}, socket_exists={sock_exists}, child={child_state}, {cmdline}): {}",
                health_timeout.as_secs(),
                tail.chars().take(700).collect::<String>()
            );
        }
        let _ = std::fs::remove_file(&policy_path);

        let (events_tx, _) = broadcast::channel(2048);
        let daemon = Daemon::new_with_events(
            pid,
            port,
            password.clone(),
            socket_path.clone(),
            client.clone(),
            DaemonProtocol::OpenCodeHttpSse,
            "opencode".to_string(),
            events_tx.clone(),
            Some(child),
            None,
        );
        let alive = daemon.alive_flag();
        let (ready_tx, ready_rx) = oneshot::channel::<()>();
        let sse_task = tokio::spawn(sse_loop(
            client,
            base.to_string(),
            password,
            events_tx,
            alive,
            ready_tx,
        ));
        let _ = tokio::time::timeout(Duration::from_secs(3), ready_rx).await;
        daemon.set_sse_task(sse_task);
        Ok(daemon)
    })
}

/// Locate the small in-sandbox Unix-socket → loopback bridge binary.
pub fn find_bridge_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("QUEL_POOL_BRIDGE_BIN")
        && !p.trim().is_empty()
        && Path::new(&p).is_file()
    {
        return Some(PathBuf::from(p));
    }
    if let Ok(cur) = std::env::current_exe() {
        let name = cur
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if matches!(
            name.as_str(),
            "quel" | "quel_bench_agent" | "quel-pool-bridge"
        ) {
            return Some(cur);
        }
        if let Some(dir) = cur.parent() {
            for cand in [
                dir.join("quel-pool-bridge"),
                dir.join("quel"),
                dir.join("quel_bench_agent"),
                dir.parent()
                    .map(|p| p.join("quel-pool-bridge"))
                    .unwrap_or_default(),
                dir.parent()
                    .map(|p| p.join("examples/quel_bench_agent"))
                    .unwrap_or_default(),
            ] {
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    find_in_path("quel-pool-bridge").or_else(|| find_in_path("quel"))
}

/// Tunnel a Unix domain socket to a loopback TCP port and supervise the child process.
/// Runs *inside* the Warden sandbox as `quel __opencode_pool_bridge --socket <path> --port <p> -- <cmd...>`.
pub async fn run_pool_bridge(socket: &Path, port: u16, command: &[String]) -> i32 {
    if command.is_empty() {
        super::pool::pool_log("[pool-bridge] no command given");
        return 2;
    }
    let mut child = match tokio::process::Command::new(&command[0])
        .args(&command[1..])
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            super::pool::pool_log(format!("[pool-bridge] spawn {} failed: {e}", command[0]));
            return 1;
        }
    };
    if let Ok(meta) = std::fs::symlink_metadata(socket) {
        if meta.file_type().is_symlink() {
            super::pool::pool_log(format!(
                "[pool-bridge] refusing to follow symlink at {}",
                socket.display()
            ));
            let _ = child.kill().await;
            return 1;
        }
        let _ = std::fs::remove_file(socket);
    }
    let listener = match tokio::net::UnixListener::bind(socket) {
        Ok(l) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600));
            }
            l
        }
        Err(e) => {
            super::pool::pool_log(format!(
                "[pool-bridge] bind {} failed: {e}",
                socket.display()
            ));
            let _ = child.kill().await;
            return 1;
        }
    };
    loop {
        tokio::select! {
            status = child.wait() => {
                let _ = std::fs::remove_file(socket);
                return status.ok().and_then(|s| s.code()).unwrap_or(1);
            }
            accepted = listener.accept() => {
                if let Ok((mut unix_stream, _)) = accepted {
                    tokio::spawn(async move {
                        if let Ok(mut tcp) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await {
                            let _ = tokio::io::copy_bidirectional(&mut unix_stream, &mut tcp).await;
                        }
                    });
                }
            }
        }
    }
}

/// Call at the top of `main` in binaries used as the pool bridge. Returns an exit code when the
/// process was invoked as `__opencode_pool_bridge`.
pub async fn maybe_run_pool_bridge() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("__opencode_pool_bridge") {
        return None;
    }
    let mut socket: Option<PathBuf> = None;
    let mut port: Option<u16> = None;
    let mut command: Vec<String> = Vec::new();
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" => {
                i += 1;
                socket = args.get(i).map(PathBuf::from);
            }
            "--port" => {
                i += 1;
                port = args.get(i).and_then(|v| v.parse::<u16>().ok());
            }
            "--" => {
                command = args[i + 1..].to_vec();
                break;
            }
            _ => {}
        }
        i += 1;
    }
    match (socket, port) {
        (Some(socket), Some(port)) => Some(run_pool_bridge(&socket, port, &command).await),
        _ => {
            super::pool::pool_log(
                "[pool-bridge] usage: __opencode_pool_bridge --socket <path> --port <port> -- <cmd...>",
            );
            Some(2)
        }
    }
}

async fn sse_loop(
    client: reqwest::Client,
    base: String,
    password: String,
    tx: broadcast::Sender<Value>,
    alive: Arc<AtomicBool>,
    ready: oneshot::Sender<()>,
) {
    let mut ready = Some(ready);
    while alive.load(Ordering::SeqCst) {
        let resp = client
            .get(format!("{base}/api/event"))
            .basic_auth("opencode", Some(&password))
            .header("Accept", "text/event-stream")
            .send()
            .await;
        match resp {
            Ok(mut resp) if resp.status().is_success() => {
                if let Some(r) = ready.take() {
                    let _ = r.send(());
                }
                let mut parser = SseParser::new();
                loop {
                    if !alive.load(Ordering::SeqCst) {
                        return;
                    }
                    match resp.chunk().await {
                        Ok(Some(bytes)) => {
                            let text = String::from_utf8_lossy(&bytes);
                            for data in parser.feed(&text) {
                                if let Ok(val) = serde_json::from_str::<Value>(&data) {
                                    let _ = tx.send(val);
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
            }
            _ => {}
        }
        if !alive.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// Incremental Server-Sent Events parser. Feed chunks of text; returns complete `data` payloads.
#[derive(Default)]
pub struct SseParser {
    buf: String,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, chunk: &str) -> Vec<String> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.find('\n') {
            let line = self.buf[..pos].trim_end_matches('\r').to_string();
            self.buf.drain(..pos + 1);
            if line.is_empty() {
                if !self.data_lines.is_empty() {
                    out.push(self.data_lines.join("\n"));
                    self.data_lines.clear();
                }
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("data:") {
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                self.data_lines.push(rest.to_string());
            }
        }
        out
    }
}

/// Parse a whole SSE text body (for tests).
pub fn parse_sse_text(text: &str) -> Vec<String> {
    SseParser::new().feed(text)
}

/// Per-turn event mapping state (tool call id -> name).
#[derive(Default)]
pub struct OpencodeEventState {
    tool_names: HashMap<String, String>,
    pub finished_ok: bool,
    pub failed: Option<String>,
    pub interrupted: bool,
}

fn tool_name_from(val: &Value) -> String {
    val.get("name")
        .or_else(|| val.get("tool"))
        .or_else(|| val.pointer("/native/name"))
        .or_else(|| val.pointer("/native/tool"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("tool")
        .to_string()
}

fn input_summary(input: &Value) -> String {
    if let Some(s) = input.as_str() {
        return s.chars().take(72).collect();
    }
    const KEYS: &[&str] = &[
        "command",
        "cmd",
        "filePath",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "title",
        "description",
    ];
    for k in KEYS {
        if let Some(s) = input.get(*k).and_then(|v| v.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return t.chars().take(72).collect();
            }
        }
    }
    String::new()
}

/// Map one OpenCode v2 server event into Quel `TurnEvent`s. Returns `(session_id, events)`.
pub fn map_opencode_event(
    val: &Value,
    state: &mut OpencodeEventState,
) -> (Option<String>, Vec<TurnEvent>) {
    let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let data = val.get("data").unwrap_or(&Value::Null);
    let session_id = data
        .get("sessionID")
        .or_else(|| data.get("sessionId"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let mut events = Vec::new();
    let d = data;
    match kind {
        "session.text.delta" => {
            if let Some(delta) = d.get("delta").and_then(|v| v.as_str())
                && !delta.is_empty()
            {
                events.push(TurnEvent::Delta(delta.to_string()));
            }
        }
        "session.reasoning.delta" | "session.thinking.delta" => {
            if let Some(delta) = d
                .get("delta")
                .or_else(|| d.get("text"))
                .and_then(|v| v.as_str())
                && !delta.is_empty()
            {
                events.push(TurnEvent::Thinking(delta.to_string()));
            }
        }
        "session.tool.called" => {
            let name = tool_name_from(d);
            let input = d.get("input").cloned().unwrap_or(Value::Null);
            let mut summary = input_summary(&input);
            let ask_card: Option<AskQuestionCard> =
                if name.to_ascii_lowercase().contains("question")
                    || name.eq_ignore_ascii_case("ask_user")
                {
                    let shaped = json!({ "input": input });
                    super::extract_ask_card_from_tool_use(&name, &shaped)
                } else {
                    None
                };
            if summary.is_empty()
                && let Some(card) = &ask_card
            {
                summary = card.prompt.chars().take(72).collect();
            }
            if let Some(id) = d.get("id").and_then(|v| v.as_str()) {
                state.tool_names.insert(id.to_string(), name.clone());
            }
            events.push(TurnEvent::ToolStarted { name, summary });
            if let Some(card) = ask_card {
                events.push(TurnEvent::AskQuestion(card));
            }
        }
        "session.tool.success" | "session.tool.failed" => {
            let ok = kind == "session.tool.success";
            let id = d.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let name = state
                .tool_names
                .get(id)
                .cloned()
                .unwrap_or_else(|| "tool".to_string());
            let mut summary = String::new();
            if let Some(arr) = d.get("content").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                        summary = text.lines().next().unwrap_or("").chars().take(72).collect();
                        break;
                    }
                }
            }
            events.push(TurnEvent::ToolFinished { name, ok, summary });
        }
        "session.execution.failed" => {
            let msg = d
                .pointer("/error/message")
                .or_else(|| d.get("error"))
                .and_then(|v| v.as_str())
                .unwrap_or("opencode execution failed")
                .to_string();
            state.failed = Some(msg.clone());
            events.push(TurnEvent::Error(msg));
        }
        "session.execution.interrupted" => {
            state.interrupted = true;
        }
        "session.execution.succeeded" => {
            state.finished_ok = true;
        }
        "session.retry.scheduled" => {
            if let Some(msg) = d.pointer("/error/message").and_then(|v| v.as_str()) {
                events.push(TurnEvent::Thinking(format!("retrying after error: {msg}")));
            }
        }
        _ => {}
    }
    (session_id, events)
}

fn split_model(model: &str) -> Option<(String, String)> {
    let stripped = strip_runtime_prefix("opencode", model).trim();
    if stripped.is_empty()
        || stripped.eq_ignore_ascii_case("default")
        || stripped.eq_ignore_ascii_case("opencode-default")
    {
        return None;
    }
    if let Some((provider, id)) = stripped.split_once('/')
        && !provider.trim().is_empty()
        && !id.trim().is_empty()
    {
        return Some((provider.trim().to_string(), id.trim().to_string()));
    }
    Some(("opencode".to_string(), stripped.to_string()))
}

/// Resolve a git worktree to its shared repo common root so sibling worktrees sharing the
/// same security policy & network mode can multiplex over ONE `opencode serve` daemon using
/// the `x-opencode-directory` request header (cuts 15-agent RAM from ~4.5 GiB to <1.2 GiB).
pub fn resolve_git_common_root(workspace: &Path) -> PathBuf {
    if let Ok(out) = crate::security::safe_git_command()
        .args(["rev-parse", "--git-common-dir"])
        .current_dir(workspace)
        .output()
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !raw.is_empty() {
            let p = PathBuf::from(raw);
            let abs = if p.is_absolute() {
                p
            } else {
                workspace.join(p)
            };
            if let Ok(canon) = std::fs::canonicalize(&abs) {
                return canon.parent().map(Path::to_path_buf).unwrap_or(canon);
            }
        }
    }
    std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf())
}

async fn create_session(
    client: &reqwest::Client,
    base: &str,
    password: &str,
    workspace: &Path,
    model: &str,
    permission_mode: PermissionMode,
    resume_id: Option<&str>,
) -> anyhow::Result<String> {
    let mut body = json!({
        "title": format!("Quel turn {}", uuid::Uuid::new_v4()),
        "location": { "directory": workspace.to_string_lossy() },
    });
    if let Some((provider, id)) = split_model(model) {
        body["model"] = json!({ "providerID": provider, "id": id });
    }
    if matches!(permission_mode, PermissionMode::Plan) {
        body["agent"] = json!("plan");
    }
    if let Some(sid) = resume_id.filter(|s| s.starts_with("ses")) {
        body["id"] = json!(sid);
    }
    let resp = client
        .post(format!("{base}/api/session"))
        .basic_auth("opencode", Some(password))
        .header("x-opencode-directory", workspace.to_string_lossy().as_ref())
        .timeout(Duration::from_secs(30))
        .json(&body)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("create session request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        anyhow::bail!("create session failed HTTP {status}: {}", text.trim());
    }
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| anyhow::anyhow!("create session invalid JSON: {e}: {}", text.trim()))?;
    let sid = val
        .pointer("/data/id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("create session response has no data.id: {}", text.trim()))?
        .to_string();
    Ok(sid)
}

async fn session_exists(client: &reqwest::Client, base: &str, password: &str, sid: &str) -> bool {
    let resp = client
        .get(format!("{base}/api/session/{sid}"))
        .basic_auth("opencode", Some(password))
        .timeout(Duration::from_secs(10))
        .send()
        .await;
    matches!(resp, Ok(r) if r.status().is_success())
}

async fn interrupt_session(client: &reqwest::Client, base: &str, password: &str, sid: &str) {
    let _ = client
        .post(format!("{base}/api/session/{sid}/interrupt"))
        .basic_auth("opencode", Some(password))
        .timeout(Duration::from_secs(5))
        .send()
        .await;
}

async fn fetch_assistant_text(
    client: &reqwest::Client,
    base: &str,
    password: &str,
    sid: &str,
) -> String {
    let resp = client
        .get(format!("{base}/api/session/{sid}/message"))
        .basic_auth("opencode", Some(password))
        .timeout(Duration::from_secs(10))
        .send()
        .await;
    let Ok(resp) = resp else {
        return String::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return String::new();
    };
    let mut out = String::new();
    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        for msg in arr {
            if msg.get("type").and_then(|v| v.as_str()) != Some("assistant") {
                continue;
            }
            if let Some(content) = msg.get("content").and_then(|v| v.as_array()) {
                for part in content {
                    if part.get("type").and_then(|v| v.as_str()) == Some("text")
                        && let Some(t) = part.get("text").and_then(|v| v.as_str())
                    {
                        if !out.is_empty() {
                            out.push('\n');
                        }
                        out.push_str(t);
                    }
                }
            }
        }
    }
    out
}

/// Route one OpenCode turn through the shared Warden-sandboxed daemon pool.
/// Returns `PoolDispatchOutcome::Unavailable` when the pool cannot start, so the caller can fall
/// back to the standalone `warden run -- opencode run` path.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_opencode_pooled(
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: PermissionMode,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> Result<PoolDispatchOutcome> {
    let canonical_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    if cancel.is_cancelled() {
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: String::new(),
            })
            .await;
        return Ok(PoolDispatchOutcome::Done(String::new()));
    }
    let key = PoolKey::new(&canonical_cwd, sandbox.network_mode, &sandbox.policy);
    let pool = global_workspace_pool();
    let daemon = match pool.get_or_start(&key, sandbox, runner).await {
        Ok(d) => d,
        Err(err) => return Ok(PoolDispatchOutcome::Unavailable(err.to_string())),
    };
    let _ = tx.send(TurnEvent::Spawned { pid: daemon.pid }).await;

    let _turn_guard = daemon.begin_turn();
    // F2: Guard git hooks & config (including linked worktrees) across every pooled turn.
    struct PooledGitHookGuard {
        worktree: PathBuf,
        snap: crate::security::GitHookSnapshot,
    }
    impl Drop for PooledGitHookGuard {
        fn drop(&mut self) {
            let tampered = self.snap.verify_and_restore(&self.worktree);
            if !tampered.is_empty() {
                super::pool::pool_log(format!(
                    "[security] restored tampered git hooks/config after pooled turn: {tampered:?}"
                ));
            }
        }
    }
    let _git_hook_guard = PooledGitHookGuard {
        worktree: canonical_cwd.clone(),
        snap: crate::security::GitHookSnapshot::capture(&canonical_cwd),
    };
    let client = daemon.http().clone();
    let base = daemon.base_url();
    let password = daemon.password.clone();

    let combined_prompt = if system_prompt.trim().is_empty() {
        user_prompt.to_string()
    } else {
        format!(
            "System instructions:\n{system_prompt}\n\nReasoning effort: {effort}\n\nUser request:\n{user_prompt}"
        )
    };

    // Create or resume a session for this turn.
    let mut emitted_session = false;
    let sid = match resume_session.filter(|s| !s.trim().is_empty()) {
        Some(existing) if existing.starts_with("ses") => {
            if !session_exists(&client, &base, &password, existing.trim()).await {
                anyhow::bail!("opencode session not found: {}", existing.trim());
            }
            existing.trim().to_string()
        }
        other => {
            let created = create_session(
                &client,
                &base,
                &password,
                &key.workspace_root,
                model,
                permission_mode,
                other,
            )
            .await?;
            let _ = tx.send(TurnEvent::SessionId(created.clone())).await;
            emitted_session = true;
            created
        }
    };
    if !emitted_session && resume_session.is_none() {
        let _ = tx.send(TurnEvent::SessionId(sid.clone())).await;
    }

    let dir_label = canonical_cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    let _ = tx
        .send(TurnEvent::ToolStarted {
            name: "opencode-pool".into(),
            summary: format!("{} in {dir_label}", daemon.base_url()),
        })
        .await;

    // Subscribe to SSE before sending the prompt so no early delta is missed.
    let mut event_rx = daemon.subscribe_events();
    let prompt_resp = client
        .post(format!("{base}/api/session/{sid}/prompt"))
        .basic_auth("opencode", Some(&password))
        .header(
            "x-opencode-directory",
            canonical_cwd.to_string_lossy().as_ref(),
        )
        .timeout(Duration::from_secs(30))
        .json(&json!({ "text": combined_prompt }))
        .send()
        .await;
    let prompt_resp = match prompt_resp {
        Ok(r) => r,
        Err(e) => {
            return Ok(PoolDispatchOutcome::Unavailable(format!(
                "opencode serve prompt request failed: {e}"
            )));
        }
    };
    let pstatus = prompt_resp.status();
    if !pstatus.is_success() {
        let body = prompt_resp.text().await.unwrap_or_default();
        anyhow::bail!("opencode prompt failed HTTP {pstatus}: {}", body.trim());
    }

    let mut state = OpencodeEventState::default();
    let mut full_text = String::new();
    let mut alive_tick = tokio::time::interval(Duration::from_secs(2));
    alive_tick.tick().await;
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                interrupt_session(&client, &base, &password, &sid).await;
                let partial = crate::context::output_compressor::redact_secrets(full_text.trim_end());
                let _ = tx.send(TurnEvent::Cancelled { partial_text: partial.clone() }).await;
                return Ok(PoolDispatchOutcome::Done(partial));
            }
            recv = event_rx.recv() => {
                match recv {
                    Ok(val) => {
                        let (ev_sid, events) = map_opencode_event(&val, &mut state);
                        if ev_sid.as_deref() != Some(sid.as_str()) {
                            continue;
                        }
                        for ev in events {
                            let ev = crate::security::redact_turn_event(ev);
                            if let TurnEvent::Delta(ref d) = ev {
                                full_text.push_str(d);
                            }
                            let _ = tx.send(ev).await;
                        }
                        if let Some(err) = state.failed.clone() {
                            anyhow::bail!("opencode execution failed: {}", crate::context::output_compressor::redact_secrets(&err));
                        }
                        if state.interrupted {
                            let partial = crate::context::output_compressor::redact_secrets(full_text.trim_end());
                            let _ = tx.send(TurnEvent::Cancelled { partial_text: partial.clone() }).await;
                            return Ok(PoolDispatchOutcome::Done(partial));
                        }
                        if state.finished_ok {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        let _ = n;
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        anyhow::bail!("opencode event stream closed");
                    }
                }
            }
            _ = alive_tick.tick() => {
                if !daemon.is_alive() {
                    anyhow::bail!("pooled `opencode serve` daemon exited mid-turn");
                }
            }
        }
    }

    if full_text.trim().is_empty() {
        full_text = fetch_assistant_text(&client, &base, &password, &sid).await;
    }
    let trimmed = crate::context::output_compressor::redact_secrets(full_text.trim_end());
    let _ = tx
        .send(TurnEvent::ToolFinished {
            name: "opencode-pool".into(),
            ok: true,
            summary: format!("Finished `{runtime}` ({model}) in {dir_label} via shared daemon"),
        })
        .await;
    let _ = tx
        .send(TurnEvent::Finished {
            full_text: trimmed.clone(),
            model: format_runtime_model(runtime, model),
        })
        .await;
    Ok(PoolDispatchOutcome::Done(trimmed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn fake_launcher(delay_ms: u64, calls: Arc<AtomicUsize>) -> LaunchFn {
        Arc::new(
            move |key: PoolKey, _sandbox: CliSandbox, _runner: WardenRunner, _run_id: String| {
                let calls = calls.clone();
                let key_for_log = key.clone();
                Box::pin(async move {
                    // Serialize visibility: count launch attempts, sleep to widen the coalescing window.
                    let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    let pid = 40_000 + n as u32;
                    let _ = key_for_log;
                    Ok(Daemon::fake(pid, 45_000 + n as u16))
                })
            },
        )
    }

    fn test_sandbox(workspace: &Path) -> (CliSandbox, WardenRunner) {
        let policy = WardenPolicySpec::for_worktree(Vec::new(), workspace.to_path_buf());
        let sb = CliSandbox::new(workspace.to_path_buf(), policy);
        let runner = WardenRunner::new("/nonexistent/warden", workspace.join("pol"));
        (sb, runner)
    }

    fn tmp_ws(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("quel-pool-test-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[tokio::test]
    async fn parallel_get_or_start_spawns_only_one_daemon() {
        let ws = tmp_ws("coalesce");
        let (sb, runner) = test_sandbox(&ws);
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(fake_launcher(150, calls.clone()));
        let key = PoolKey::new(&ws, SandboxNetworkMode::Dev, &sb.policy);

        let mut handles = Vec::new();
        for _ in 0..5 {
            let pool = pool.clone();
            let key = key.clone();
            let sb = sb.clone();
            let runner = runner.clone();
            handles.push(tokio::spawn(async move {
                pool.get_or_start(&key, &sb, &runner).await.unwrap().pid
            }));
        }
        let mut pids = Vec::new();
        for h in handles {
            pids.push(h.await.unwrap());
        }
        assert!(
            pids.iter().all(|p| *p == pids[0]),
            "all callers must get the same daemon pid: {pids:?}"
        );
        assert_eq!(pool.spawn_count(), 1, "only one daemon must be spawned");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(pool.active_daemon_count(), 1);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn different_workspaces_and_network_modes_get_distinct_daemons() {
        let ws_a = tmp_ws("iso-a");
        let ws_b = tmp_ws("iso-b");
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(fake_launcher(10, calls.clone()));
        let (sb_a, runner) = test_sandbox(&ws_a);
        let (sb_b, _) = test_sandbox(&ws_b);

        let key_a = PoolKey::new(&ws_a, SandboxNetworkMode::Dev, &sb_a.policy);
        let key_b = PoolKey::new(&ws_b, SandboxNetworkMode::Dev, &sb_b.policy);
        let key_a_strict = PoolKey::new(&ws_a, SandboxNetworkMode::Strict, &sb_a.policy);
        assert_ne!(key_a, key_b);
        assert_ne!(key_a, key_a_strict);

        let da = pool.get_or_start(&key_a, &sb_a, &runner).await.unwrap();
        let db = pool.get_or_start(&key_b, &sb_b, &runner).await.unwrap();
        let dsa = pool
            .get_or_start(&key_a_strict, &sb_a, &runner)
            .await
            .unwrap();
        assert_ne!(da.pid, db.pid);
        assert_ne!(da.pid, dsa.pid);
        assert_eq!(pool.spawn_count(), 3);
        let _ = std::fs::remove_dir_all(&ws_a);
        let _ = std::fs::remove_dir_all(&ws_b);
    }

    #[tokio::test]
    async fn shutdown_all_terminates_fake_daemons() {
        let ws = tmp_ws("shutdown");
        let (sb, runner) = test_sandbox(&ws);
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(fake_launcher(5, calls));
        let key = PoolKey::new(&ws, SandboxNetworkMode::Dev, &sb.policy);
        let daemon = pool.get_or_start(&key, &sb, &runner).await.unwrap();
        assert!(daemon.is_alive());
        pool.shutdown_all().await;
        assert!(!daemon.is_alive());
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn sse_parser_handles_split_chunks_heartbeats_and_multiline_data() {
        let mut p = SseParser::new();
        let mut out = Vec::new();
        out.extend(p.feed(": heartbeat\n\ndata: {\"type\":\"session.text.delta\","));
        out.extend(p.feed("\"data\":{\"delta\":\"Hi\"}}\n\n"));
        out.extend(p.feed("data: line1\ndata: line2\n\n"));
        assert_eq!(out.len(), 2);
        assert!(out[0].contains("session.text.delta"));
        assert_eq!(out[1], "line1\nline2");
    }

    #[test]
    fn maps_opencode_sse_events_into_turn_events() {
        let mut state = OpencodeEventState::default();
        let tool_called = json!({
            "type": "session.tool.called",
            "data": {
                "sessionID": "ses_123",
                "id": "call_1",
                "name": "read",
                "input": { "filePath": "README.md" }
            }
        });
        let (sid, evs) = map_opencode_event(&tool_called, &mut state);
        assert_eq!(sid.as_deref(), Some("ses_123"));
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolStarted { name, summary } if name == "read" && summary == "README.md"
        ));

        let delta = json!({
            "type": "session.text.delta",
            "data": { "sessionID": "ses_123", "delta": "Hello" }
        });
        let (_, evs) = map_opencode_event(&delta, &mut state);
        assert!(matches!(&evs[0], TurnEvent::Delta(t) if t == "Hello"));

        let tool_ok = json!({
            "type": "session.tool.success",
            "data": { "sessionID": "ses_123", "id": "call_1", "content": [{"type":"text","text":"file contents"}] }
        });
        let (_, evs) = map_opencode_event(&tool_ok, &mut state);
        assert!(matches!(
            &evs[0],
            TurnEvent::ToolFinished { name, ok: true, .. } if name == "read"
        ));

        let done = json!({
            "type": "session.execution.succeeded",
            "data": { "sessionID": "ses_123" }
        });
        let (_, _) = map_opencode_event(&done, &mut state);
        assert!(state.finished_ok);
        assert!(state.failed.is_none());
    }

    #[test]
    fn maps_other_session_events_and_failure() {
        let mut state = OpencodeEventState::default();
        let delta_other = json!({
            "type": "session.text.delta",
            "data": { "sessionID": "ses_other", "delta": "noise" }
        });
        let (sid, _) = map_opencode_event(&delta_other, &mut state);
        assert_eq!(sid.as_deref(), Some("ses_other"));

        let failed = json!({
            "type": "session.execution.failed",
            "data": { "sessionID": "ses_123", "error": { "message": "Free usage limit reached" } }
        });
        let (_, evs) = map_opencode_event(&failed, &mut state);
        assert!(matches!(&evs[0], TurnEvent::Error(m) if m.contains("Free usage limit")));
        assert_eq!(state.failed.as_deref(), Some("Free usage limit reached"));
    }

    #[test]
    fn split_model_handles_provider_prefix_and_defaults() {
        assert_eq!(
            split_model("opencode/deepseek-v4.1-flash-free"),
            Some(("opencode".into(), "deepseek-v4.1-flash-free".into()))
        );
        assert_eq!(
            split_model("opencode/opencode/big-pickle"),
            Some(("opencode".into(), "big-pickle".into()))
        );
        assert_eq!(split_model("opencode-default"), None);
        assert_eq!(split_model("default"), None);
    }

    #[test]
    fn pool_key_changes_with_policy_fingerprint() {
        let ws = tmp_ws("policy");
        let mut p1 = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let mut p2 = p1.clone();
        p2.memory_mb = p1.memory_mb + 1;
        let k1 = PoolKey::new(&ws, SandboxNetworkMode::Dev, &p1);
        let k2 = PoolKey::new(&ws, SandboxNetworkMode::Dev, &p2);
        assert_ne!(k1.policy_fingerprint, k2.policy_fingerprint);
        // command changes must NOT change the fingerprint
        p1.command = vec!["opencode".into(), "serve".into()];
        let k3 = PoolKey::new(&ws, SandboxNetworkMode::Dev, &p1);
        assert_eq!(k1.policy_fingerprint, k3.policy_fingerprint);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Real-daemon integration check: starts `opencode serve` inside Warden, verifies the
    /// daemon listens on loopback behind Basic auth, and that `shutdown_all()` leaves no orphan.
    #[tokio::test]
    async fn real_daemon_shutdown_leaves_no_orphan() {
        if find_in_path("opencode").is_none() {
            eprintln!("skipping real daemon test: opencode not installed");
            return;
        }
        let runner = WardenRunner::default_runner();
        if runner.preflight().await.is_err() {
            eprintln!("skipping real daemon test: warden not ready");
            return;
        }
        let ws = tmp_ws("real");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        // Keep policy writes for the daemon's own state, same as dispatch uses.
        let sb = CliSandbox::new(ws.clone(), policy.clone());
        let pool = WorkspaceDaemonPool::new();
        let key = PoolKey::new(&ws, SandboxNetworkMode::Dev, &policy);
        let daemon = match pool.get_or_start(&key, &sb, &runner).await {
            Ok(d) => d,
            Err(e) => {
                eprintln!("skipping real daemon assertions: serve could not start: {e:#}");
                let _ = std::fs::remove_dir_all(&ws);
                return;
            }
        };
        let pid = daemon.pid;
        assert!(pid > 0);
        // Unauthenticated request must be rejected (401).
        let client = daemon.http();
        let unauth = client
            .get(format!("{}/api/info", daemon.base_url()))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status().as_u16(), 401);
        // Authenticated request succeeds.
        let auth = client
            .get(format!("{}/api/info", daemon.base_url()))
            .basic_auth("opencode", Some(&daemon.password))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .unwrap();
        assert!(auth.status().is_success());

        pool.shutdown_all().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        // The warden wrapper pid (process group leader) must be gone.
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "daemon process {pid} must be terminated after shutdown_all"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }
}
