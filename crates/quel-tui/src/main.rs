#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod app;
mod clipboard;
mod pool_tracker;
mod pty_manager;
mod theme;
mod ui;

use anyhow::{Context, Result};
use app::{App, BackendDispatch};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, MouseButton, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use quel_core::{
    CliSandbox, NativeHttpProvider, QuelStore, SecretStore, TailscalePeer, Tier1OllamaClient,
    TurnEvent, WardenRunner, discover_tailscale_linux_peers,
    dispatch_cli_turn_with_mode_and_session, install_quel_slice, native_http_provider_from_runtime,
    stream_native_http_cancellable_with_key, sync_models_for_provider_report_with_secrets,
};
use quel_mux::{CgroupCaps, MemoryPressure, OmarchyStatus, Osc7501State, WorkerPool};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Core channel messages from quel-core / background agents into the TUI event loop.
#[derive(Debug)]
enum CoreEvent {
    TurnDelta {
        turn_id: u64,
        thread_id: String,
        delta: String,
    },
    ThinkingDelta {
        turn_id: u64,
        thread_id: String,
        text: String,
    },
    ToolStarted {
        turn_id: u64,
        thread_id: String,
        name: String,
        summary: String,
    },
    ToolFinished {
        turn_id: u64,
        thread_id: String,
        name: String,
        ok: bool,
        summary: String,
    },
    ImageGenerated {
        turn_id: u64,
        thread_id: String,
        path: String,
        model: String,
        bytes: usize,
        caption: Option<String>,
    },
    ImageError {
        turn_id: u64,
        thread_id: String,
        message: String,
    },
    TurnFinished {
        turn_id: u64,
        thread_id: String,
        full_text: String,
        model: String,
    },
    TurnCancelled {
        thread_id: String,
    },
    TurnFailed {
        turn_id: u64,
        thread_id: String,
        error: String,
    },
    TurnSpawned {
        turn_id: u64,
        thread_id: String,
        pid: u32,
    },
    TurnQueued {
        turn_id: u64,
        thread_id: String,
        position: usize,
        reason: String,
    },
    TurnAdmitted {
        turn_id: u64,
        thread_id: String,
    },
    TurnUsage {
        thread_id: String,
        input_tokens: u64,
        output_tokens: u64,
        cache_read_tokens: u64,
        cache_write_tokens: u64,
        cost_usd: f64,
    },
    WardenEgressBlocked {
        turn_id: u64,
        thread_id: String,
        host: String,
    },
    AskQuestion {
        turn_id: u64,
        thread_id: String,
        card: quel_core::AskQuestionCard,
    },
    SessionId {
        turn_id: u64,
        thread_id: String,
        session_id: String,
    },
    SandboxStatus {
        ready: bool,
    },
    ModelsSynced {
        provider: String,
        request_id: u64,
        models: Vec<String>,
        warning: Option<String>,
        source_summary: String,
    },
    TailscaleDiscovered(Vec<TailscalePeer>),
    McpOAuthFinished {
        server_id: String,
        connected: bool,
        tools_cached: usize,
        message: String,
    },
    RemoteBoxTested {
        box_id: String,
        ssh_target: String,
        ssh_key_path: String,
        warden_ready: bool,
        message: String,
    },
    QuelSshKeyReady {
        pub_key: String,
        path: String,
    },
    OpenRouterHeadlessRequired {
        auth_url: String,
        verifier: String,
    },
    WranglerAccountDetected(String),
    CloudKeyStatuses(Vec<quel_core::CloudProviderId>),
    NativeKeysDetected(Vec<String>),
    ClipboardImage(std::path::PathBuf),
    ClipboardText(String),
    MediaInboxImported(Vec<String>),
    PoolRssSampled {
        epoch: u64,
        samples: Vec<(String, u32, quel_mux::ProcessTreeMemory)>,
        host_pressure: quel_mux::MemoryPressure,
    },
    StatusToast(String),
    AgentLoginUpdate {
        agent: String,
        url: Option<String>,
        code: Option<String>,
        status: String,
    },
    AgentLoginFinished {
        agent: String,
        ok: bool,
        status: String,
    },
    CaptureFinished {
        ok: bool,
        message: String,
    },
    #[allow(dead_code)]
    VideoRenderProgress(String),
    StudioEvent(quel_core::RenderEvent),
    VideoRenderFinished {
        ok: bool,
        message: String,
    },
    StudioModesListed {
        thread_id: String,
        text: String,
    },
}

/// Running backend jobs keyed by `turn_id` (storing `(thread_id, AbortHandle)`), so parallel
/// `@a @b` turns in the same thread never abort each other while `Esc` / `Ctrl+C` can still
/// abort every running turn for a thread (dropping `kill_on_drop` children + process groups).
#[derive(Default)]
struct ActiveJobs(HashMap<u64, (String, tokio::task::AbortHandle)>);

impl ActiveJobs {
    /// Track a job by unique `turn_id`; parallel turns in the same `thread_id` coexist cleanly.
    fn track(&mut self, turn_id: u64, thread_id: String, handle: tokio::task::AbortHandle) {
        self.0.retain(|_, (_, h)| !h.is_finished());
        if let Some((_, old)) = self.0.insert(turn_id, (thread_id, handle)) {
            old.abort();
        }
    }

    fn cancel(&mut self, thread_id: &str) -> bool {
        let matching: Vec<u64> = self
            .0
            .iter()
            .filter_map(|(id, (tid, _))| (tid == thread_id).then_some(*id))
            .collect();
        let mut aborted = false;
        for id in matching {
            if let Some((_, h)) = self.0.remove(&id) {
                h.abort();
                aborted = true;
            }
        }
        aborted
    }
}

struct AgentLoginJob {
    input_tx: mpsc::Sender<String>,
    cancel: CancellationToken,
}

fn clean_login_tail(raw: &str) -> String {
    let normalized = raw.replace('\r', "\n");
    let line = normalized
        .lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.contains('▰') && !l.contains('▱'))
        .unwrap_or("");
    let clean: String = line
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect();
    if clean.chars().count() > 180 {
        clean.chars().take(180).collect::<String>() + "…"
    } else {
        clean
    }
}

fn spawn_agent_login_reader<R: AsyncRead + Unpin + Send + 'static>(
    mut reader: R,
    agent: String,
    tx: mpsc::Sender<CoreEvent>,
    tail: Arc<Mutex<String>>,
) {
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        let mut text = String::new();
        let mut last_url: Option<String> = None;
        let mut last_code: Option<String> = None;
        loop {
            match reader.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let chunk = String::from_utf8_lossy(&buf[..n]);
                    text.push_str(&chunk);
                    if text.len() > 32_768 {
                        let mut cut = text.len() - 16_384;
                        while cut < text.len() && !text.is_char_boundary(cut) {
                            cut += 1;
                        }
                        text.drain(..cut);
                    }
                    if let Ok(mut tail_buf) = tail.lock() {
                        tail_buf.push_str(&chunk);
                        if tail_buf.len() > 2000 {
                            let mut cut = tail_buf.len() - 1000;
                            while cut < tail_buf.len() && !tail_buf.is_char_boundary(cut) {
                                cut += 1;
                            }
                            tail_buf.drain(..cut);
                        }
                    }
                    let parsed = quel_core::parse_agent_login_output(&agent, &text);
                    if parsed.url != last_url || parsed.code != last_code {
                        last_url = parsed.url.clone();
                        last_code = parsed.code.clone();
                        let status = match (&parsed.url, &parsed.code) {
                            (Some(_), Some(_)) => {
                                "Sign-in URL ready. Use the code in your browser."
                            }
                            (Some(_), None) => "Sign-in URL ready. Continue in your browser.",
                            (None, Some(_)) => "Waiting for browser sign-in...",
                            (None, None) => "Starting login...",
                        };
                        let _ = tx
                            .send(CoreEvent::AgentLoginUpdate {
                                agent: agent.clone(),
                                url: parsed.url,
                                code: parsed.code,
                                status: status.to_string(),
                            })
                            .await;
                    }
                }
            }
        }
    });
}

fn spawn_agent_login(
    agent: String,
    cancel: CancellationToken,
    tx_out: mpsc::Sender<CoreEvent>,
) -> Option<mpsc::Sender<String>> {
    let Some(spec) = quel_core::agent_login_spec(&agent) else {
        let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
            agent,
            ok: false,
            status: "In-app login is not available for this agent.".into(),
        });
        return None;
    };
    let program = quel_core::runtime::find_in_path(spec.program)
        .unwrap_or_else(|| PathBuf::from(spec.program));
    let mut cmd = tokio::process::Command::new(&program);
    cmd.args(spec.args)
        .env("BROWSER", "true")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
                agent: spec.agent.to_string(),
                ok: false,
                status: format!("Could not start {} login: {err}", spec.label),
            });
            return None;
        }
    };
    let child_pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (input_tx, mut input_rx) = mpsc::channel::<String>(64);
    let cancel_writer = cancel.clone();
    if let Some(mut stdin) = stdin {
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel_writer.cancelled() => break,
                    msg = input_rx.recv() => {
                        let Some(mut line) = msg else { break };
                        if !line.ends_with('\n') {
                            line.push('\n');
                        }
                        if stdin.write_all(line.as_bytes()).await.is_err() {
                            break;
                        }
                        let _ = stdin.flush().await;
                    }
                }
            }
        });
    }
    let tail = Arc::new(Mutex::new(String::new()));
    let agent_name = spec.agent.to_string();
    if let Some(out) = stdout {
        spawn_agent_login_reader(out, agent_name.clone(), tx_out.clone(), tail.clone());
    }
    if let Some(err) = stderr {
        spawn_agent_login_reader(err, agent_name, tx_out.clone(), tail.clone());
    }
    let label = spec.label.to_string();
    let cancel_wait = cancel.clone();
    tokio::spawn(async move {
        let status = tokio::select! {
            _ = cancel_wait.cancelled() => {
                if let Some(pid) = child_pid {
                    quel_mux::kill_process_group(pid);
                } else {
                    let _ = child.start_kill();
                }
                let _ = child.wait().await;
                None
            }
            res = child.wait() => Some(res),
        };
        cancel.cancel();
        match status {
            None => {
                let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status: "Login cancelled.".into(),
                });
            }
            Some(Ok(st)) if st.success() => {
                let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: true,
                    status: format!("✓ {label} is logged in. You can close this window and retry."),
                });
            }
            Some(Ok(st)) => {
                let detail = clean_login_tail(&tail.lock().map(|g| g.clone()).unwrap_or_default());
                let status = if detail.is_empty() {
                    format!("{label} login failed (exit {:?}).", st.code())
                } else {
                    format!("{label} login failed: {detail}")
                };
                let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status,
                });
            }
            Some(Err(err)) => {
                let _ = tx_out.try_send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status: format!("{label} login failed: {err}"),
                });
            }
        }
    });
    Some(input_tx)
}

/// `BackendDispatch::CancelTurn`: abort the thread's job (including any queued request)
/// and confirm with `CoreEvent::TurnCancelled`.
fn handle_cancel_turn(jobs: &mut ActiveJobs, thread_id: String, tx: &mpsc::Sender<CoreEvent>) {
    quel_core::global_agent_scheduler().cancel_queued_for_thread(&thread_id);
    jobs.cancel(&thread_id);
    let _ = tx.try_send(CoreEvent::TurnCancelled { thread_id });
}

fn send_models_report(
    tx: &mpsc::Sender<CoreEvent>,
    provider: String,
    request_id: u64,
    report: quel_core::ModelSyncReport,
) {
    let _ = tx.try_send(CoreEvent::ModelsSynced {
        provider,
        request_id,
        models: report.models,
        warning: report.warning,
        source_summary: report.source_summary,
    });
}

/// Configured/installed providers to refresh in parallel after startup, `[r]`, or key save.
fn all_syncable_provider_ids(extra: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |id: &str| {
        let key = quel_core::canonical_provider_key(id);
        if key != "unknown" && !out.iter().any(|x| x == &key) {
            out.push(key);
        }
    };
    for r in quel_core::probe_local_runtimes() {
        if r.detected {
            push(&r.name);
        }
    }
    let registry = quel_core::load_custom_registry();
    for p in &registry.providers {
        push(&p.id);
    }
    for a in &registry.agents {
        push(&a.id);
    }
    if let Some(extra) = extra {
        push(extra);
    }
    out
}

fn spawn_provider_syncs(
    tx_out: &mpsc::Sender<CoreEvent>,
    ks: &std::sync::Arc<quel_core::KeychainSecretStore>,
    requests: Vec<(String, u64)>,
) {
    for (provider, request_id) in requests {
        let ks = ks.clone();
        let tx = tx_out.clone();
        tokio::spawn(async move {
            let report =
                sync_models_for_provider_report_with_secrets(&provider, Some(ks.as_ref())).await;
            send_models_report(&tx, provider, request_id, report);
        });
    }
}

fn all_syncable_sync_requests(extra: Option<&str>) -> Vec<(String, u64)> {
    all_syncable_provider_ids(extra)
        .into_iter()
        .map(|provider| (provider, app::next_model_sync_request_id()))
        .collect()
}

/// Run the idle sweep; for workers that just went Cold fire the (Linux cgroup/zram) reclaim hook
/// off-thread and surface its status (or a clear no-op reason) as a toast.
fn run_pool_sweep(app: &mut App, core_tx: &mpsc::Sender<CoreEvent>) {
    if let Some((cold, caps)) = app.sweep_pool()
        && !cold.is_empty()
    {
        let tx = core_tx.clone();
        tokio::spawn(async move {
            let status = pool_tracker::reclaim_status(caps, cold).await;
            let _ = tx.send(CoreEvent::StatusToast(status)).await;
        });
    }
}

async fn image_credentials_from_store(ks: &dyn SecretStore) -> quel_core::ImageCredentials {
    async fn get(ks: &dyn SecretStore, alias: &str) -> Option<String> {
        ks.get(alias)
            .await
            .ok()
            .flatten()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    let keychain = quel_core::ImageCredentials {
        cloudflare_account_id: get(ks, "cloudflare_account_id").await,
        cloudflare_api_token: get(ks, "cloudflare_api_token").await,
        hf_token: get(ks, "hf_token").await,
        gemini_api_key: get(ks, "gemini_api_key").await,
        openai_api_key: get(ks, "openai_api_key").await,
        fal_api_key: get(ks, "fal_api_key").await,
        openrouter_api_key: get(ks, "openrouter_api_key").await,
    };
    let mut creds = keychain;
    creds.overlay(&quel_core::ImageCredentials::from_env());
    creds
}

async fn run_video_cli(args: &[String]) -> Result<()> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    match sub {
        "archetypes" | "list" | "modes" => {
            let value = quel_core::call_studio_tool_async(
                quel_core::STUDIO_TOOL_LIST_VIDEO_MODES,
                serde_json::json!({}),
            )
            .await
            .with_context(quel_core::missing_studio_hint)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        }
        "render" => {
            let mut prompt: Option<String> = None;
            let mut storyboard: Option<String> = None;
            let mut out_dir: Option<String> = None;
            let mut project_dir: Option<String> = None;
            let mut mode = "x-launch".to_string();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--prompt" => {
                        prompt = Some(
                            args.get(i + 1)
                                .context("--prompt needs a prompt string")?
                                .clone(),
                        );
                        i += 2;
                    }
                    "--out" => {
                        out_dir = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--project" => {
                        project_dir = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--mode" => {
                        let raw = args.get(i + 1).context(
                            "--mode needs one of auto|x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept",
                        )?;
                        let (canonical, _) = quel_core::resolve_video_mode_alias(raw);
                        if !quel_core::is_known_video_mode(&canonical) {
                            anyhow::bail!("unknown video mode `{raw}`");
                        }
                        mode = if canonical == "auto" {
                            "x-launch".into()
                        } else {
                            canonical
                        };
                        i += 2;
                    }
                    "--shots" | "--target-url" | "--capture-fps" => i += 2,
                    "--embed-subs" | "--keep-frames" | "--grain" => i += 1,
                    other
                        if !other.starts_with('-') && storyboard.is_none() && prompt.is_none() =>
                    {
                        storyboard = Some(other.to_string());
                        i += 1;
                    }
                    other => anyhow::bail!("unknown video render option `{other}`"),
                }
            }
            if prompt.is_none() && storyboard.is_none() {
                anyhow::bail!(
                    "usage: quel video render <storyboard.json> | --prompt <text> [--mode auto|x-launch|…] [--out <dir>] [--project <dir>]"
                );
            }
            let mut payload = serde_json::json!({ "mode": mode });
            if let Some(p) = prompt {
                payload["prompt"] = serde_json::json!(p);
            }
            if let Some(s) = storyboard {
                payload["storyboard"] = serde_json::json!(s);
            }
            if let Some(p) = project_dir {
                payload["project_dir"] = serde_json::json!(p);
            }
            if let Some(o) = out_dir {
                payload["out_dir"] = serde_json::json!(o);
            }
            let value =
                quel_core::call_studio_tool_async(quel_core::STUDIO_TOOL_GENERATE_VIDEO, payload)
                    .await
                    .with_context(quel_core::missing_studio_hint)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        }
        "capture" => {
            use std::io::{IsTerminal, Write};
            let plan_path = args
                .get(1)
                .context("usage: quel video capture <plan.json> [--approve] [--manual-guided] [--shots <dir>]")?;
            let mut approved = false;
            let mut manual_guided = false;
            let mut shots_override: Option<std::path::PathBuf> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--approve" => {
                        approved = true;
                        i += 1;
                    }
                    "--manual-guided" => {
                        manual_guided = true;
                        i += 1;
                    }
                    "--shots" => {
                        shots_override = args.get(i + 1).map(std::path::PathBuf::from);
                        i += 2;
                    }
                    other => anyhow::bail!("unknown video capture option `{other}`"),
                }
            }
            let mut plan = quel_core::CapturePlan::load(std::path::Path::new(plan_path))?;
            if manual_guided {
                plan.manual_guided = true;
            }
            if let Some(s) = shots_override {
                plan.shots_dir = s;
            }
            println!("--- CAPTURE PLAN ---");
            println!("{}", plan.describe());
            println!("--------------------");
            let approval = if approved {
                quel_core::CaptureApproval::grant(&plan)
            } else if std::io::stdin().is_terminal() {
                print!("Approve this exact capture plan? [y/N] ");
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                let _ = std::io::stdin().read_line(&mut line);
                if matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    quel_core::CaptureApproval::grant(&plan)
                } else {
                    anyhow::bail!(
                        "Capture not approved. Nothing was launched, clicked, typed, or recorded."
                    );
                }
            } else {
                anyhow::bail!(
                    "Capture requires explicit approval. Re-run with --approve after reviewing the plan above."
                );
            };
            if plan.manual_guided && !approved {
                println!(
                    "Manual-guided mode approved: you drive the app; Quel records only the target window."
                );
            }
            let abort = quel_core::AbortFlag::new();
            let ctrlc = quel_core::install_ctrl_c_abort(abort.clone());
            println!("[capture] Approved. Press Ctrl+C at any time for the immediate kill switch.");
            let result = quel_core::run_capture(&plan, &approval, &abort).await;
            ctrlc.abort();
            let entries = result?;
            println!("{}", serde_json::to_string_pretty(&entries)?);
            Ok(())
        }
        _ => {
            println!(
                "Quel Studio Video (via quel-studio MCP)\n\nUsage: quel video <command>\n  modes                              List auto + 8 blueprints (list_video_modes)\n  render <storyboard.json> [--mode auto|x-launch|…] [--out <dir>] [--project <dir>]\n  render --prompt <text> [--mode auto|x-launch|…] [--out <dir>] [--project <dir>]\n  capture <plan.json> [--approve] [--manual-guided] [--shots <dir>]"
            );
            Ok(())
        }
    }
}

fn print_cli_help() {
    println!(
        "Quel — multi-bot terminal coding studio\n\n\
Usage: quel [OPTIONS]\n\n\
Options:\n  \
  --demo                 Start with demo workspace data\n  \
  --allow-unsandboxed    Deprecated (CLI turns require Warden)\n  \
  --render-check         Headless TUI render check\n  \
  --run-job <id>         Run one scheduled job and exit\n  \
  quel preflight --cargo-check   Offline Rust snapshot in Warden (requires running Quel build gate)\n  \
  status --json          Print Omarchy/Waybar status JSON\n  \
  box cloud-init         Print Oracle Cloud init script\n  \
  -h, --help             Show this help\n  \
  -V, --version          Show version\n\n\
Inside the TUI: /dev-studio browses media ([o] opener), /imggen <prompt> generates images via quel-studio, /videogen:<auto|x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept> <prompt|storyboard.json> renders a video (aliases: marketing, presenter). /videogen --modes lists studio modes.\n\n\
Video (headless, lazy quel-studio MCP):\n  \
  quel video modes\n  \
  quel video render <storyboard.json> [--mode auto|x-launch|…] [--out <dir>] [--project <dir>]\n  \
  quel video render --prompt <text> [--mode auto|x-launch|…] [--out <dir>] [--project <dir>]\n  \
  quel video capture <plan.json> [--approve] [--manual-guided]"
    );
}

fn main() -> Result<()> {
    // Cold-start diet: --version / --help must not construct a Tokio runtime.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_cli_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("quel {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let worker_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .min(4);
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads)
        .enable_all()
        .build()
        .context("tokio runtime")?
        .block_on(async_main(args))
}

async fn async_main(args: Vec<String>) -> Result<()> {
    // Hidden mode 0: stdio-to-Unix-socket MCP bridge (`quel mcp-bridge --bot <handle>`).
    if let Some(code) = quel_core::maybe_run_mcp_bridge().await {
        std::process::exit(code);
    }

    // Hidden mode 1: `$PATH` heavy-build gate shim (when invoked via cargo/tsc/npm/docker symlink).
    if let Some(code) = quel_core::maybe_run_build_gate_shim().await {
        std::process::exit(code);
    }

    // Hidden mode 2: in-sandbox Unix-socket bridge for the shared `opencode serve` daemon pool.
    if let Some(code) = quel_core::maybe_run_pool_bridge().await {
        std::process::exit(code);
    }

    if args.get(1).is_some_and(|a| a == "preflight") {
        if args[2..] != ["--cargo-check"] {
            anyhow::bail!("usage: quel preflight --cargo-check");
        }
        #[cfg(target_os = "linux")]
        std::process::exit(quel_core::abilities::cargo_check::run_cli().await);
        #[cfg(not(target_os = "linux"))]
        anyhow::bail!("Sandboxed check blocked. Linux Warden required.");
    }

    // Headless video CLI (`quel video modes|render|capture`) via lazy quel-studio MCP.
    if args.get(1).map(|s| s.as_str()) == Some("video") {
        return run_video_cli(&args[2..]).await;
    }

    // Fast headless smoke verification
    if args.iter().any(|a| a == "--render-check") {
        return run_headless_render_check();
    }

    // Idle RSS diagnostic (`quel --mem-check`)
    if args.iter().any(|a| a == "--mem-check") {
        run_headless_render_check()?;
        match quel_mux::read_self_and_children_rss() {
            Some(snap) => println!("{}", snap.format_compact()),
            None => println!("Memory: /proc/self/statm unavailable"),
        }
        return Ok(());
    }

    // Omarchy / Waybar JSON status (`quel status --json`)
    if args.get(1).map(|s| s.as_str()) == Some("status") && args.iter().any(|a| a == "--json") {
        return print_omarchy_status_json();
    }

    // 1-Command Quel Box Oracle Free / VPS cloud-init generator (`quel box cloud-init`)
    if args.get(1).map(|s| s.as_str()) == Some("box")
        && args.get(2).map(|s| s.as_str()) == Some("cloud-init")
    {
        let spec = quel_core::QuelBoxSpec::default();
        println!("{}", quel_core::generate_oracle_cloud_init(&spec));
        return Ok(());
    }

    // Zero-RAM oneshot scheduled job runner (`quel --run-job <id>`)
    if let Some(pos) = args.iter().position(|a| a == "--run-job") {
        let job_id = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("unknown");
        return run_scheduled_job_oneshot(job_id).await;
    }

    let demo_mode = args.iter().any(|a| a == "--demo");
    if args.iter().any(|a| a == "--allow-unsandboxed")
        || std::env::var("QUEL_ALLOW_UNSANDBOXED").is_ok_and(|v| v == "1")
    {
        eprintln!("CLI turns require Warden. Ignoring legacy unsandboxed setting.");
    }

    // Install panic hook so terminal raw mode / alt-screen / paste mode are always restored on panic
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        quel_core::shutdown_shared_studio();
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableBracketedPaste
        );
        prev_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let _ = Osc7501State::Idle.emit(&mut stdout);

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    // Core orchestration channels (bounded for backpressure & low-RAM stability)
    let (core_tx, mut core_rx) = mpsc::channel::<CoreEvent>(256);
    let (dispatch_tx, mut dispatch_rx) = mpsc::channel::<BackendDispatch>(128);

    // Shared Zero-Idle Unix-socket MCP multiplexer (Tier-0 Native Rust + HTTP + Lazy Stdio).
    let shared_mcp_mux = quel_core::QuelMcpMux::new();
    let secret_store_shared = std::sync::Arc::new(quel_core::KeychainSecretStore::new());

    let mut app = if demo_mode {
        App::new_demo()
    } else {
        match QuelStore::open_default() {
            Ok(store) => {
                let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                shared_mcp_mux.attach_runtime(store.clone(), secret_store_shared.clone(), cwd);
                App::new_live(store, dispatch_tx)
            }
            Err(err) => {
                let mut fallback = App::new_demo();
                fallback.state.status_toast = Some(format!("SQLite fallback (demo): {err}"));
                fallback
            }
        }
    };

    // Start shared Unix-socket MCP multiplexer + Build Gate Daemon + PSI guard.
    // quel-studio is never registered here; QuelStudioClient spawns it only
    // when /videogen, /imggen, or a studio tool is invoked.
    if !demo_mode {
        let mux_sock = quel_core::QuelMcpMux::default_socket_path();
        let mux = shared_mcp_mux.clone();
        tokio::spawn(async move {
            if let Ok(listener) = quel_core::QuelMcpMux::bind_listener(&mux_sock).await {
                let idle_ttl =
                    std::time::Duration::from_secs(quel_core::mcp_mux::DEFAULT_MCP_IDLE_TTL_SECS);
                let _ = mux.serve_listener(listener, idle_ttl).await;
            }
        });

        let build_sock = quel_core::default_build_gate_socket_path();
        let shim_dir = quel_core::default_build_shim_dir();
        if let Some(bridge_bin) = quel_core::find_bridge_bin() {
            let _ = quel_core::install_build_shims_into(&shim_dir, &bridge_bin);
        }
        let build_gate = quel_core::BuildGateDaemon::new();
        tokio::spawn(async move {
            if let Ok(listener) = quel_core::BuildGateDaemon::bind_listener(&build_sock).await {
                let _ = build_gate.serve_listener(listener).await;
            }
        });

        // Reactive 3-level Linux PSI guard (L1 throttle, L2 freeze/spill, L3 preempt) at calm 2s cadence.
        // When agents are active or queued, also refreshes the scheduler's off-thread pressure telemetry
        // so queued turns wake promptly on recovery without polling from the TUI thread.
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            interval.tick().await;
            loop {
                interval.tick().await;
                let snap = quel_core::PsiSnapshot::read_host();
                let _ = quel_core::global_psi_guard().enforce_snapshot(snap);
                let sched = quel_core::global_agent_scheduler();
                let s = sched.snapshot();
                if s.active_local > 0 || s.queued_count > 0 {
                    let host = quel_mux::MemoryPressure::read_host();
                    sched.update_telemetry(host, None, std::time::Instant::now());
                }
            }
        });
    }

    // Auto-import watcher for local drop folders (.quel/media_inbox/ and shots/).
    // $0 Manual Shots users download media, drop it in the folder, and Quel
    // imports it into the project without any scraping or DOM auto-pasting.
    {
        let mut watch_dirs: Vec<PathBuf> = app
            .state
            .projects
            .iter()
            .map(|p| PathBuf::from(&p.path))
            .filter(|p| p.is_dir())
            .collect();
        if let Ok(cwd) = std::env::current_dir() {
            watch_dirs.push(cwd);
        }
        watch_dirs.sort();
        watch_dirs.dedup();
        if !watch_dirs.is_empty() {
            let tx_inbox = core_tx.clone();
            tokio::spawn(async move {
                // O2: Run synchronous inbox FS scan inside `spawn_blocking` at a calm 15s cadence
                // (never blocking Tokio worker threads every 2s).
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
                interval.tick().await; // skip immediate duplicate scan on startup
                loop {
                    interval.tick().await;
                    let dirs_clone = watch_dirs.clone();
                    let imported = tokio::task::spawn_blocking(move || {
                        let mut out = Vec::new();
                        for dir in &dirs_clone {
                            for item in quel_core::import_media_inbox(dir) {
                                out.push(item.destination.to_string_lossy().to_string());
                            }
                        }
                        out
                    })
                    .await
                    .unwrap_or_default();
                    if !imported.is_empty() {
                        let _ = tx_inbox.send(CoreEvent::MediaInboxImported(imported)).await;
                    }
                }
            });
        }
    }

    app.allow_unsandboxed = false;
    quel_core::protect_tui_oom_score();
    let mem_health = quel_core::detect_host_memory_health();
    if !demo_mode
        && !mem_health.zram_present
        && mem_health.total_ram_mib > 0
        && mem_health.total_ram_mib <= 9000
    {
        let _ = core_tx.try_send(CoreEvent::StatusToast(
            "Tip: enable zram (zstd, swappiness=180) for 2.5x agent RAM headroom on <=8 GiB".into(),
        ));
    }
    match install_quel_slice() {
        Ok(report) => {
            if report.degraded {
                let reason = report
                    .reason
                    .unwrap_or_else(|| "quel.slice limits not active".into());
                let _ =
                    core_tx.try_send(CoreEvent::StatusToast(format!("cgroup degraded: {reason}")));
            }
        }
        Err(err) => {
            let _ = core_tx.try_send(CoreEvent::StatusToast(format!("cgroup degraded: {err}")));
        }
    }
    if !demo_mode {
        // One-shot Warden probe so the top bar never claims a sandbox it does not have.
        let tx = core_tx.clone();
        tokio::spawn(async move {
            let ready = WardenRunner::default_runner().preflight().await.is_ok();
            let _ = tx.send(CoreEvent::SandboxStatus { ready }).await;
        });
        app.reconcile_pool();
    }

    let (pty_tx, mut pty_rx) = mpsc::channel::<String>(64);
    app.pty_manager.set_redraw_tx(pty_tx);

    // Kick off initial async live model sync + OS Keychain cloud key status probe!
    if !demo_mode {
        app.sync_all_detected_providers();
        if let Some(tx) = &app.dispatch_tx {
            let _ = tx.try_send(BackendDispatch::ProbeCloudKeyStatuses);
        }
    }

    // Spawn async backend dispatcher for real CLI + Tier-1 Ollama turns & model syncing
    let worker_core_tx = core_tx.clone();
    let worker_mcp_mux = shared_mcp_mux.clone();
    let secret_store = secret_store_shared.clone();
    tokio::spawn(async move {
        let ollama = Tier1OllamaClient::localhost();
        let mut active_jobs = ActiveJobs::default();
        let mut agent_login_jobs: HashMap<String, AgentLoginJob> = HashMap::new();
        while let Some(cmd) = dispatch_rx.recv().await {
            match cmd {
                BackendDispatch::CancelTurn { thread_id } => {
                    handle_cancel_turn(&mut active_jobs, thread_id, &worker_core_tx);
                }
                BackendDispatch::ReadClipboard {
                    attach_dir,
                    try_image,
                } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::task::spawn_blocking(move || {
                        if try_image
                            && let Some(path) = clipboard::save_clipboard_image_to(&attach_dir)
                        {
                            let _ = tx_out.try_send(CoreEvent::ClipboardImage(path));
                            return;
                        }
                        if let Some(text) = clipboard::read_clipboard_text() {
                            let _ = tx_out.try_send(CoreEvent::ClipboardText(text));
                        }
                    });
                }
                BackendDispatch::SyncModels {
                    provider,
                    request_id,
                } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let report = sync_models_for_provider_report_with_secrets(
                            &provider,
                            Some(ks.as_ref()),
                        )
                        .await;
                        send_models_report(&tx_out, provider, request_id, report);
                    });
                }
                BackendDispatch::SyncAllModels { requests } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    spawn_provider_syncs(&tx_out, &ks, requests);
                }
                BackendDispatch::DiscoverTailscale => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let peers = discover_tailscale_linux_peers().await;
                        let _ = tx_out.try_send(CoreEvent::TailscaleDiscovered(peers));
                    });
                }
                BackendDispatch::StartMcpOAuth {
                    server_id,
                    endpoint_url,
                    cancel,
                } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    let mux = worker_mcp_mux.clone();
                    tokio::spawn(async move {
                        match quel_core::run_mcp_oauth_flow(
                            &server_id,
                            endpoint_url.as_deref(),
                            ks.as_ref(),
                            cancel,
                        )
                        .await
                        {
                            Ok((
                                quel_core::McpOAuthOutcome::Connected {
                                    server_id: sid,
                                    tools_cached,
                                    via,
                                },
                                tools,
                            )) => {
                                mux.register_lazy_server(&sid);
                                if !tools.is_empty() {
                                    mux.cache_server_tools(&sid, &tools);
                                }
                                let _ = tx_out.try_send(CoreEvent::McpOAuthFinished {
                                    server_id: sid.clone(),
                                    connected: true,
                                    tools_cached,
                                    message: format!(
                                        "✓ Connected `{sid}` via {via} ({tools_cached} tools cached · OS Keychain)"
                                    ),
                                });
                            }
                            Ok((
                                quel_core::McpOAuthOutcome::OpenedTokenPage {
                                    server_id: sid,
                                    reason,
                                    ..
                                },
                                _,
                            )) => {
                                let _ = tx_out.try_send(CoreEvent::McpOAuthFinished {
                                    server_id: sid,
                                    connected: false,
                                    tools_cached: 0,
                                    message: reason,
                                });
                            }
                            Ok((
                                quel_core::McpOAuthOutcome::HeadlessFallback {
                                    server_id: sid,
                                    auth_url,
                                    ..
                                },
                                _,
                            )) => {
                                let _ = tx_out.try_send(CoreEvent::McpOAuthFinished {
                                    server_id: sid,
                                    connected: false,
                                    tools_cached: 0,
                                    message: format!("SSH headless OAuth URL: {auth_url}"),
                                });
                            }
                            Ok((quel_core::McpOAuthOutcome::Cancelled, _)) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(
                                    "Cancelled MCP OAuth flow".into(),
                                ));
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::McpOAuthFinished {
                                    server_id,
                                    connected: false,
                                    tools_cached: 0,
                                    message: format!("MCP OAuth failed: {e}"),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::TestRemoteBoxWarden {
                    box_id,
                    ssh_target,
                    key_path,
                } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        use quel_core::CoreExecutionBackend;
                        let ssh_box = quel_core::SshQuelBox::new(ssh_target.clone());
                        let ssh_key_path = key_path.unwrap_or_default();
                        match ssh_box.preflight().await {
                            Ok(()) => {
                                let _ = tx_out.try_send(CoreEvent::RemoteBoxTested {
                                    box_id,
                                    ssh_target: ssh_target.clone(),
                                    ssh_key_path,
                                    warden_ready: true,
                                    message: format!("✓ Warden READY on {ssh_target}"),
                                });
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::RemoteBoxTested {
                                    box_id,
                                    ssh_target,
                                    ssh_key_path,
                                    warden_ready: false,
                                    message: format!("Remote Warden preflight failed: {e}"),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::EnsureQuelSshKey => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let res = tokio::task::spawn_blocking(quel_core::ensure_quel_ssh_key).await;
                        match res {
                            Ok(Ok((path, pub_key))) => {
                                let _ = tx_out.try_send(CoreEvent::QuelSshKeyReady {
                                    pub_key,
                                    path: path.to_string_lossy().into_owned(),
                                });
                            }
                            Ok(Err(e)) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "Ed25519 keygen failed: {e}"
                                )));
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "Ed25519 keygen task failed: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::SaveSecret { alias, value } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        use quel_core::SecretStore;
                        match ks.set(&alias, value.into()).await {
                            Ok(()) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "Saved secret `{alias}` ({:?})",
                                    ks.backend_kind()
                                )));
                                let native_keys = probe_native_keychain_keys(ks.as_ref()).await;
                                let _ = tx_out.try_send(CoreEvent::NativeKeysDetected(native_keys));
                                if let Some(sync_key) = provider_key_for_secret_alias(&alias) {
                                    // Immediately refresh ALL configured/installed providers in parallel.
                                    let requests = all_syncable_sync_requests(Some(&sync_key));
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                }
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "Failed saving secret `{alias}`: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::StartOpenRouterPkce { cancel } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        match quel_core::run_openrouter_pkce_flow(ks.as_ref(), cancel).await {
                            Ok(quel_core::OpenRouterAuthOutcome::Connected { key_prefix }) => {
                                let connected = probe_connected_cloud_providers(ks.as_ref()).await;
                                let _ = tx_out.try_send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "✓ OpenRouter connected ({key_prefix}...) & saved to OS keychain"
                                )));
                                let requests = all_syncable_sync_requests(Some("openrouter"));
                                spawn_provider_syncs(&tx_out, &ks, requests);
                            }
                            Ok(quel_core::OpenRouterAuthOutcome::HeadlessFallback {
                                auth_url,
                                verifier,
                                ..
                            }) => {
                                let _ = tx_out.try_send(CoreEvent::OpenRouterHeadlessRequired {
                                    auth_url,
                                    verifier,
                                });
                            }
                            Ok(quel_core::OpenRouterAuthOutcome::Cancelled) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(
                                    "OpenRouter OAuth cancelled".into(),
                                ));
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "OpenRouter OAuth error: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::CompleteHeadlessOpenRouter { code, verifier } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        match quel_core::complete_headless_openrouter_exchange(
                            &code,
                            &verifier,
                            ks.as_ref(),
                        )
                        .await
                        {
                            Ok(prefix) => {
                                let connected = probe_connected_cloud_providers(ks.as_ref()).await;
                                let _ = tx_out.try_send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "✓ OpenRouter connected ({prefix}...) & saved to OS keychain"
                                )));
                                let requests = all_syncable_sync_requests(Some("openrouter"));
                                spawn_provider_syncs(&tx_out, &ks, requests);
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "OpenRouter code exchange failed: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::ValidateAndSaveProviderKey {
                    provider,
                    secret,
                    secondary,
                    cancel,
                } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        match quel_core::validate_and_save_provider_key(
                            provider,
                            secret.into(),
                            secondary,
                            ks.as_ref(),
                            cancel,
                        )
                        .await
                        {
                            Ok(msg) => {
                                let connected = probe_connected_cloud_providers(ks.as_ref()).await;
                                let _ = tx_out.try_send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!("✓ {msg}")));
                                if let Some(sync_key) = provider_key_for_cloud_provider(provider) {
                                    let requests = all_syncable_sync_requests(Some(sync_key));
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                } else {
                                    let requests = all_syncable_sync_requests(None);
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                }
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "Provider validation failed: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::StartAgentLogin { agent, cancel } => {
                    if let Some(old) = agent_login_jobs.remove(&agent) {
                        old.cancel.cancel();
                    }
                    if let Some(input_tx) =
                        spawn_agent_login(agent.clone(), cancel.clone(), worker_core_tx.clone())
                    {
                        agent_login_jobs.insert(agent, AgentLoginJob { input_tx, cancel });
                    }
                }
                BackendDispatch::SubmitAgentLogin { agent, input } => {
                    if let Some(job) = agent_login_jobs.get(&agent) {
                        let _ = job.input_tx.try_send(input);
                    }
                }
                BackendDispatch::CancelAgentLogin { agent } => {
                    if let Some(job) = agent_login_jobs.remove(&agent) {
                        job.cancel.cancel();
                    }
                }
                BackendDispatch::RunCapture {
                    plan,
                    approval,
                    abort,
                } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let ctrlc = quel_core::install_ctrl_c_abort(abort.clone());
                        let result = quel_core::run_capture(&plan, &approval, &abort).await;
                        ctrlc.abort();
                        match result {
                            Ok(entries) => {
                                let _ = tx_out.try_send(CoreEvent::CaptureFinished {
                                    ok: true,
                                    message: format!(
                                        "✓ Capture complete: {} shot(s) written to {}",
                                        entries.len(),
                                        plan.shots_dir.display()
                                    ),
                                });
                            }
                            Err(e) => {
                                let _ = tx_out.try_send(CoreEvent::CaptureFinished {
                                    ok: false,
                                    message: format!("Capture failed or aborted: {e:#}"),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::ListVideoModes { thread_id } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        match quel_core::call_studio_tool_async(
                            quel_core::STUDIO_TOOL_LIST_VIDEO_MODES,
                            serde_json::json!({}),
                        )
                        .await
                        {
                            Ok(value) => {
                                let mut lines = vec![
                                    "Video modes (auto + 8 blueprints):".to_string(),
                                    "- auto".to_string(),
                                ];
                                if let Some(arr) = value.get("modes").and_then(|v| v.as_array()) {
                                    for mode in arr {
                                        let id =
                                            mode.get("id").and_then(|v| v.as_str()).unwrap_or("?");
                                        let title = mode
                                            .get("title")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("");
                                        if id != "auto" {
                                            lines.push(format!("- {id}  {title}"));
                                        }
                                    }
                                }
                                let _ = tx_out.try_send(CoreEvent::StudioModesListed {
                                    thread_id,
                                    text: lines.join("\n"),
                                });
                            }
                            Err(err) => {
                                let _ = tx_out.try_send(CoreEvent::StatusToast(format!(
                                    "list_video_modes failed: {err:#}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::GenerateVideo {
                    mode,
                    prompt,
                    storyboard,
                    project_dir,
                    out_dir,
                } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::ToolStarted {
                                name: "generate_video".into(),
                                detail: format!("{mode} · quel-studio"),
                            },
                        ));
                        let mut payload = serde_json::json!({
                            "mode": mode,
                            "project_dir": project_dir.to_string_lossy(),
                            "out_dir": out_dir.to_string_lossy(),
                        });
                        if let Some(p) = prompt {
                            payload["prompt"] = serde_json::json!(p);
                        }
                        if let Some(path) = storyboard {
                            payload["storyboard"] = serde_json::json!(path.to_string_lossy());
                        }
                        let t0 = std::time::Instant::now();
                        match quel_core::call_studio_tool_async(
                            quel_core::STUDIO_TOOL_GENERATE_VIDEO,
                            payload,
                        )
                        .await
                        {
                            Ok(value) => {
                                let output =
                                    value.get("output").and_then(|v| v.as_str()).unwrap_or("ok");
                                let elapsed_ms = t0.elapsed().as_millis() as u64;
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::ToolFinished {
                                        name: "generate_video".into(),
                                        detail: output.to_string(),
                                        ok: true,
                                        elapsed_ms,
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::VideoRenderFinished {
                                    ok: true,
                                    message: format!("✓ {mode} video saved to {output}"),
                                });
                            }
                            Err(e) => {
                                let elapsed_ms = t0.elapsed().as_millis() as u64;
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::ToolFinished {
                                        name: "generate_video".into(),
                                        detail: format!("{e:#}"),
                                        ok: false,
                                        elapsed_ms,
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::VideoRenderFinished {
                                    ok: false,
                                    message: format!("Video render failed: {e:#}"),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::ProbeCloudKeyStatuses => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let connected = probe_connected_cloud_providers(ks.as_ref()).await;
                        let _ = tx_out.try_send(CoreEvent::CloudKeyStatuses(connected));
                        let native_keys = probe_native_keychain_keys(ks.as_ref()).await;
                        let _ = tx_out.try_send(CoreEvent::NativeKeysDetected(native_keys));
                    });
                }
                BackendDispatch::DetectWranglerAccountId => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        if let Some(acct_id) =
                            quel_core::detect_cloudflare_account_id_via_wrangler().await
                        {
                            let _ = tx_out.try_send(CoreEvent::WranglerAccountDetected(acct_id));
                        }
                    });
                }
                BackendDispatch::GenerateImage {
                    turn_id,
                    cancel,
                    thread_id,
                    prompt,
                    provider,
                    out_dir,
                    project_dir,
                    reference_images,
                    aspect_ratio,
                } => {
                    let tx_out = worker_core_tx.clone();
                    let ks = secret_store.clone();
                    let job_thread_id = thread_id.clone();
                    let job = tokio::spawn(async move {
                        if cancel.is_cancelled() {
                            return;
                        }
                        // Step 1: Load brand kit
                        let t1 = std::time::Instant::now();
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::StageStarted {
                                stage: 1,
                                total: 4,
                                label: "Load brand kit".into(),
                            },
                        ));
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::ToolStarted {
                                name: "brand_kit".into(),
                                detail: "read .quel/media/brand_kit.json".into(),
                            },
                        ));
                        let brand_kit_path = project_dir.join(".quel/media/brand_kit.json");
                        let brand_ok = brand_kit_path.is_file();
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::ToolFinished {
                                name: "brand_kit".into(),
                                detail: if brand_ok {
                                    "loaded".into()
                                } else {
                                    "using defaults".into()
                                },
                                ok: true,
                                elapsed_ms: t1.elapsed().as_millis() as u64,
                            },
                        ));
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::StageCompleted {
                                stage: 1,
                                summary: if brand_ok {
                                    "brand kit loaded".into()
                                } else {
                                    "default palette".into()
                                },
                                elapsed_ms: t1.elapsed().as_millis() as u64,
                            },
                        ));

                        // Step 2: Validate prompt & cliché guard
                        let t2 = std::time::Instant::now();
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::StageStarted {
                                stage: 2,
                                total: 4,
                                label: "Validate prompt & cliché guard".into(),
                            },
                        ));
                        let cliche = quel_core::editorial_prompt_violation(&prompt);
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::StageCompleted {
                                stage: 2,
                                summary: cliche
                                    .map(|c| format!("warn: {c}"))
                                    .unwrap_or_else(|| "clean".into()),
                                elapsed_ms: t2.elapsed().as_millis() as u64,
                            },
                        ));

                        let creds = image_credentials_from_store(ks.as_ref()).await;
                        let prefers_vector = quel_core::prompt_prefers_vector_template(&prompt);
                        let mut route_note: Option<String> = None;
                        let effective = if provider != quel_core::ImageGenProvider::LocalSvg
                            && provider.is_remote()
                            && prefers_vector
                        {
                            route_note = Some(format!(
                                "Prompt requests a text/data/social template, so Quel routed it to the local vector engine instead of `{}` (exact text, deterministic layout, $0).",
                                provider.label()
                            ));
                            quel_core::ImageGenProvider::LocalSvg
                        } else {
                            provider
                        };

                        // Step 3: Generate via <provider>
                        let t3 = std::time::Instant::now();
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::StageStarted {
                                stage: 3,
                                total: 4,
                                label: format!("Generate via {}", effective.label()),
                            },
                        ));
                        let _ = tx_out.try_send(CoreEvent::StudioEvent(
                            quel_core::RenderEvent::ToolStarted {
                                name: "imagegen".into(),
                                detail: format!(
                                    "{} · {}",
                                    effective.label(),
                                    prompt.chars().take(48).collect::<String>()
                                ),
                            },
                        ));
                        let req = quel_core::ImageGenRequest {
                            prompt: prompt.clone(),
                            out_dir: out_dir.clone(),
                            width: 0,
                            height: 0,
                            options: quel_core::ImageGenOptions {
                                aspect_ratio: aspect_ratio.clone(),
                                reference_images: reference_images.clone(),
                                project_dir: Some(project_dir.clone()),
                                web_pack_open_url: std::env::var("QUEL_WEB_PACK_URL").ok(),
                                ..Default::default()
                            },
                        };
                        let result = quel_core::generate_image(effective, &req, &creds).await;
                        if cancel.is_cancelled() {
                            return;
                        }
                        let gen_ms = t3.elapsed().as_millis() as u64;
                        match result {
                            Ok(res) => {
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::ToolFinished {
                                        name: "imagegen".into(),
                                        detail: format!(
                                            "{} ({:.1} KiB)",
                                            res.model,
                                            res.bytes_written as f64 / 1024.0
                                        ),
                                        ok: true,
                                        elapsed_ms: gen_ms,
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::StageCompleted {
                                        stage: 3,
                                        summary: format!(
                                            "{:.1} KiB",
                                            res.bytes_written as f64 / 1024.0
                                        ),
                                        elapsed_ms: gen_ms,
                                    },
                                ));
                                // Step 4: Save & inspect dimensions
                                let t4 = std::time::Instant::now();
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::StageStarted {
                                        stage: 4,
                                        total: 4,
                                        label: "Save & inspect dimensions".into(),
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::StageCompleted {
                                        stage: 4,
                                        summary: res
                                            .path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("saved")
                                            .to_string(),
                                        elapsed_ms: t4.elapsed().as_millis() as u64,
                                    },
                                ));
                                let mut res = res;
                                let mut notes: Vec<String> = Vec::new();
                                if let Some(note) = route_note {
                                    notes.push(note);
                                }
                                if !reference_images.is_empty()
                                    && !matches!(
                                        effective,
                                        quel_core::ImageGenProvider::GeminiNanoBanana3
                                            | quel_core::ImageGenProvider::ManualShots
                                    )
                                {
                                    notes.push(format!(
                                        "{} reference image(s) were not sent because the selected provider does not support image conditioning.",
                                        reference_images.len()
                                    ));
                                }
                                if !notes.is_empty() {
                                    res.caption = Some(match res.caption.take() {
                                        Some(base) if !base.trim().is_empty() => {
                                            format!("{base}\n{}", notes.join("\n"))
                                        }
                                        _ => notes.join("\n"),
                                    });
                                }
                                let _ = tx_out.try_send(CoreEvent::ImageGenerated {
                                    turn_id,
                                    thread_id,
                                    path: res.path.to_string_lossy().to_string(),
                                    model: res.model,
                                    bytes: res.bytes_written,
                                    caption: res.caption,
                                });
                            }
                            Err(err) => {
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::ToolFinished {
                                        name: "imagegen".into(),
                                        detail: format!("{err:#}"),
                                        ok: false,
                                        elapsed_ms: gen_ms,
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::StageFailed {
                                        stage: 3,
                                        error: format!("{err:#}"),
                                    },
                                ));
                                let _ = tx_out.try_send(CoreEvent::ImageError {
                                    turn_id,
                                    thread_id,
                                    message: format!("{} error: {err:#}", provider.label()),
                                });
                            }
                        }
                    });
                    active_jobs.track(turn_id, job_thread_id, job.abort_handle());
                }
                BackendDispatch::ChatTurn {
                    turn_id,
                    cancel,
                    thread_id,
                    bot_handle,
                    runtime,
                    model,
                    effort,
                    worktree,
                    warden_policy,
                    allow_unsandboxed,
                    sandbox_network_mode,
                    permission_mode,
                    system_prompt,
                    user_prompt,
                    resume_session,
                } => {
                    let tx_out = worker_core_tx.clone();
                    let client = ollama.clone();
                    let ks = secret_store.clone();
                    let job_thread_id = thread_id.clone();
                    let job = tokio::spawn(async move {
                        // Single bounded admission gate (Issue #10): acquire a race-safe RAII
                        // permit BEFORE spawning any local CLI or pooled daemon turn.
                        let run_id = format!("turn-{turn_id}");
                        let admission_req = quel_core::AdmissionRequest::new(
                            run_id,
                            thread_id.clone(),
                            bot_handle.clone(),
                            runtime.clone(),
                        );
                        let tx_queue = tx_out.clone();
                        let tid_queue = thread_id.clone();
                        let _admission_permit = match quel_core::global_agent_scheduler()
                            .acquire_or_queue(admission_req, &cancel, move |ticket| {
                                let _ = tx_queue.try_send(CoreEvent::TurnQueued {
                                    turn_id,
                                    thread_id: tid_queue,
                                    position: ticket.position,
                                    reason: ticket.reason.short_label(),
                                });
                            })
                            .await
                        {
                            Ok(permit) => {
                                let _ = tx_out.try_send(CoreEvent::TurnAdmitted {
                                    turn_id,
                                    thread_id: thread_id.clone(),
                                });
                                permit
                            }
                            Err(quel_core::AdmissionError::Cancelled) => {
                                let _ = tx_out.try_send(CoreEvent::TurnCancelled { thread_id });
                                return;
                            }
                            Err(err) => {
                                let _ = tx_out.try_send(CoreEvent::TurnFailed {
                                    turn_id,
                                    thread_id,
                                    error: format!("[{bot_handle}] {err}"),
                                });
                                return;
                            }
                        };

                        let (turn_tx, mut turn_rx) = mpsc::channel::<TurnEvent>(64);
                        let tid_stream = thread_id.clone();
                        let tx_stream = tx_out.clone();
                        let forwarder = tokio::spawn(async move {
                            while let Some(ev) = turn_rx.recv().await {
                                let core_ev = match ev {
                                    TurnEvent::Delta(d) => CoreEvent::TurnDelta {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        delta: d,
                                    },
                                    TurnEvent::Finished { full_text, model } => {
                                        CoreEvent::TurnFinished {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            full_text,
                                            model,
                                        }
                                    }
                                    TurnEvent::Cancelled { .. } => CoreEvent::TurnCancelled {
                                        thread_id: tid_stream.clone(),
                                    },
                                    TurnEvent::Error(e) => CoreEvent::TurnFailed {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        error: e,
                                    },
                                    TurnEvent::Spawned { pid } => CoreEvent::TurnSpawned {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        pid,
                                    },
                                    TurnEvent::Thinking(t) => CoreEvent::ThinkingDelta {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        text: t,
                                    },
                                    TurnEvent::ToolStarted { name, summary } => {
                                        CoreEvent::ToolStarted {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            name,
                                            summary,
                                        }
                                    }
                                    TurnEvent::ToolFinished { name, ok, summary } => {
                                        CoreEvent::ToolFinished {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            name,
                                            ok,
                                            summary,
                                        }
                                    }
                                    TurnEvent::WardenEgressBlocked { host } => {
                                        CoreEvent::WardenEgressBlocked {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            host,
                                        }
                                    }
                                    TurnEvent::AskQuestion(card) => CoreEvent::AskQuestion {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        card,
                                    },
                                    TurnEvent::SessionId(session_id) => CoreEvent::SessionId {
                                        turn_id,
                                        thread_id: tid_stream.clone(),
                                        session_id,
                                    },
                                    TurnEvent::CgroupDegraded { reason } => {
                                        CoreEvent::StatusToast(format!("cgroup degraded: {reason}"))
                                    }
                                    TurnEvent::OomKilled { pid } => CoreEvent::StatusToast(
                                        format!("NeedsYou · OOM killed pid {pid}"),
                                    ),
                                    TurnEvent::Usage {
                                        input_tokens,
                                        output_tokens,
                                        cache_read_tokens,
                                        cache_write_tokens,
                                        cost_usd,
                                    } => CoreEvent::TurnUsage {
                                        thread_id: tid_stream.clone(),
                                        input_tokens,
                                        output_tokens,
                                        cache_read_tokens,
                                        cache_write_tokens,
                                        cost_usd,
                                    },
                                };
                                let _ = tx_stream.send(core_ev).await;
                            }
                        });

                        let native_provider = native_http_provider_from_runtime(&runtime);
                        let failure: Option<String> = if let Some(provider) = native_provider {
                            let chosen = if model.trim().is_empty()
                                || model.eq_ignore_ascii_case("default")
                            {
                                if provider == NativeHttpProvider::Ollama {
                                    "qwen2.5-coder".to_string()
                                } else {
                                    model.clone()
                                }
                            } else {
                                model.clone()
                            };
                            let key_alias: Option<String> = match &provider {
                                NativeHttpProvider::OpenAi => Some("openai_api_key".into()),
                                NativeHttpProvider::Anthropic => Some("anthropic_api_key".into()),
                                NativeHttpProvider::Gemini => Some("gemini_api_key".into()),
                                NativeHttpProvider::OpenRouter => Some("openrouter_api_key".into()),
                                NativeHttpProvider::Ollama => None,
                                NativeHttpProvider::Custom(id) => {
                                    Some(format!("custom_provider:{id}"))
                                }
                            };
                            let key_override = match key_alias {
                                Some(alias) => ks
                                    .get(&alias)
                                    .await
                                    .ok()
                                    .flatten()
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty()),
                                None => None,
                            };
                            match stream_native_http_cancellable_with_key(
                                provider.clone(),
                                &chosen,
                                &system_prompt,
                                &user_prompt,
                                key_override.as_deref(),
                                turn_tx.clone(),
                                cancel.clone(),
                            )
                            .await
                            {
                                Ok(_) => None,
                                Err(err)
                                    if provider == NativeHttpProvider::Ollama
                                        && err.to_string().contains("404") =>
                                {
                                    // Fall back to the first installed local model on HTTP 404.
                                    match client.list_models().await {
                                        Ok(models) if !models.is_empty() => {
                                            let fallback_model = models[0].clone();
                                            match client
                                                .stream_chat_cancellable(
                                                    &fallback_model,
                                                    &system_prompt,
                                                    &user_prompt,
                                                    turn_tx,
                                                    cancel.clone(),
                                                )
                                                .await
                                            {
                                                Ok(_) => None,
                                                Err(retry_err) => {
                                                    Some(format!("Ollama error: {retry_err}"))
                                                }
                                            }
                                        }
                                        _ => {
                                            drop(turn_tx);
                                            Some(format!(
                                                "[{bot_handle}] Ollama model `{chosen}` not found at 127.0.0.1:11434. Type @provider to switch to claude/gemini/codex/kiro/opencode."
                                            ))
                                        }
                                    }
                                }
                                Err(err) => {
                                    drop(turn_tx);
                                    Some(format!(
                                        "[{bot_handle}] {} error ({chosen}): {err}",
                                        provider.label()
                                    ))
                                }
                            }
                        } else {
                            let mut sandbox = CliSandbox::new(worktree, warden_policy)
                                .allow_unsandboxed(allow_unsandboxed)
                                .with_network_mode(sandbox_network_mode);
                            sandbox.pool_owner = format!("{thread_id:?}:{bot_handle:?}");
                            match dispatch_cli_turn_with_mode_and_session(
                                &runtime,
                                &model,
                                &effort,
                                &system_prompt,
                                &user_prompt,
                                &sandbox,
                                permission_mode,
                                resume_session.as_deref(),
                                turn_tx,
                                cancel.clone(),
                            )
                            .await
                            {
                                Ok(_) => None,
                                Err(err) => {
                                    let mut msg =
                                        format!("[{bot_handle}] `{runtime}` failed: {err}");
                                    if quel_core::agent_login_spec(&runtime).is_some()
                                        && quel_core::is_agent_login_error(&msg)
                                    {
                                        msg.push_str(&format!(
                                            "\nRun `/{runtime} login` in Quel to sign in in your browser."
                                        ));
                                    }
                                    Some(msg)
                                }
                            }
                        };

                        // Always drain forwarder BEFORE reporting a failure
                        let _ = forwarder.await;
                        if !cancel.is_cancelled()
                            && let Some(error) = failure
                        {
                            let _ = tx_out.try_send(CoreEvent::TurnFailed {
                                turn_id,
                                thread_id,
                                error,
                            });
                        }
                    });
                    active_jobs.track(turn_id, job_thread_id, job.abort_handle());
                }
            }
        }
    });

    // Dedicated OS-blocking crossterm reader thread -> zero idle CPU (no 60 FPS spin loop)
    let (term_tx, mut term_rx) = mpsc::channel::<Event>(256);
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if term_tx.blocking_send(ev).is_err() {
                break;
            }
        }
    });

    // Initial render
    terminal.draw(|f| ui::render(f, &app))?;

    // 30 FPS streaming redraw throttle state (key/mouse/tool/finish events still redraw immediately)
    let mut stream_dirty = false;
    let mut next_stream_draw: Option<tokio::time::Instant> = None;
    // Single-flight gate preventing overlapping `/proc` sampling jobs on slow hosts.
    let rss_sampling_gate = quel_mux::SamplingGate::new();

    // Strictly event-driven tokio::select! loop:
    // Sleeps at 0.0% CPU when idle; arms a 100ms spinner tick ONLY while a bot turn is actively running,
    // or a one-shot timer when a timed status toast (e.g. 2s "Copied to clipboard") is active.
    loop {
        let busy = app.is_busy();
        let drag_edge_scroll = app.drag_edge_scroll_active();
        let toast_wait = app
            .toast_expires_at
            .map(|dl| dl.saturating_duration_since(std::time::Instant::now()));
        let pool_wait = app
            .pool_next_deadline()
            .map(|dl| dl.saturating_duration_since(std::time::Instant::now()));
        tokio::select! {
            Some(ev) = term_rx.recv() => {
                match ev {
                    Event::Key(key) => {
                        app.handle_key(key);
                        // Apply native text-select mouse capture toggle (Alt+M / F2)
                        if let Some(enable_mouse) = app.pending_mouse_capture_toggle.take() {
                            if enable_mouse {
                                let _ = execute!(terminal.backend_mut(), EnableMouseCapture);
                            } else {
                                let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
                            }
                        }
                        // Emit OSC 52 + arboard + wl-copy/xclip for instant copy
                        if let Some(clip) = app.pending_clipboard_copy.take() {
                            clipboard::copy_to_clipboard(&clip);
                        }
                        // Emit OSC 7501 status updates (e.g. Idle on Esc cancel)
                        if let Some(osc) = app.pending_osc_7501.take() {
                            let _ = osc.emit(&mut io::stdout());
                        }
                        if app.should_quit {
                            break;
                        }
                        if app.reconcile_pool() {
                            run_pool_sweep(&mut app, &core_tx);
                        }
                        app.sync_pty_focus();
                        terminal.draw(|f| ui::render(f, &app))?;
                    }
                    Event::Paste(text) => {
                        app.handle_paste(&text);
                        terminal.draw(|f| ui::render(f, &app))?;
                    }
                    Event::Mouse(mouse) => match mouse.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            if app.handle_mouse_click(mouse.column, mouse.row) {
                                terminal.draw(|f| ui::render(f, &app))?;
                            }
                        }
                        MouseEventKind::Drag(MouseButton::Left) => {
                            let mut changed = app.handle_mouse_drag(mouse.column, mouse.row);
                            // Coalesce burst drag events queued in `term_rx` before redrawing once.
                            while let Ok(next_ev) = term_rx.try_recv() {
                                match next_ev {
                                    Event::Mouse(m)
                                        if matches!(m.kind, MouseEventKind::Drag(MouseButton::Left)) =>
                                    {
                                        changed |= app.handle_mouse_drag(m.column, m.row);
                                    }
                                    Event::Mouse(m)
                                        if matches!(m.kind, MouseEventKind::Up(MouseButton::Left)) =>
                                    {
                                        if app.handle_mouse_up(m.column, m.row) {
                                            if let Some(clip) = app.pending_clipboard_copy.take() {
                                                clipboard::copy_to_clipboard(&clip);
                                            }
                                            changed = true;
                                        }
                                        break;
                                    }
                                    _ => break,
                                }
                            }
                            if changed {
                                terminal.draw(|f| ui::render(f, &app))?;
                            }
                        }
                        MouseEventKind::Up(MouseButton::Left) => {
                            if app.handle_mouse_up(mouse.column, mouse.row) {
                                if let Some(clip) = app.pending_clipboard_copy.take() {
                                    clipboard::copy_to_clipboard(&clip);
                                }
                                terminal.draw(|f| ui::render(f, &app))?;
                            }
                        }
                        MouseEventKind::ScrollUp => {
                            app.scroll_chat_up(3);
                            terminal.draw(|f| ui::render(f, &app))?;
                        }
                        MouseEventKind::ScrollDown => {
                            app.scroll_chat_down(3);
                            terminal.draw(|f| ui::render(f, &app))?;
                        }
                        _ => {}
                    },
                    Event::Resize(_, _) => {
                        terminal.draw(|f| ui::render(f, &app))?;
                        if let Some(r) = app.main_rect.get() {
                            let rows = r.height.saturating_sub(2).max(8);
                            let cols = r.width.saturating_sub(2).max(40);
                            app.pty_manager.resize_all(rows, cols);
                        }
                    }
                    _ => {}
                }
            }
            Some(_pty_id) = pty_rx.recv() => {
                // Drain burst PTY redraw pings before a single frame draw
                while pty_rx.try_recv().is_ok() {}
                terminal.draw(|f| ui::render(f, &app))?;
            }
            Some(first_ev) = core_rx.recv() => {
                // Coalesce burst streaming deltas before a single terminal.draw()
                let mut batch = vec![first_ev];
                while batch.len() < 64 {
                    match core_rx.try_recv() {
                        Ok(ev) => batch.push(ev),
                        Err(_) => break,
                    }
                }
                let only_stream_deltas = batch.iter().all(|ev| {
                    matches!(
                        ev,
                        CoreEvent::TurnDelta { .. } | CoreEvent::ThinkingDelta { .. }
                    )
                });
                for core_ev in batch {
                    match core_ev {
                        CoreEvent::TurnDelta { turn_id, thread_id, delta } => {
                            if app.is_turn_active(turn_id) {
                                app.append_stream_delta_for_turn(turn_id, &thread_id, &delta);
                            }
                        }
                        CoreEvent::ThinkingDelta { turn_id, thread_id, text } => {
                            if app.is_turn_active(turn_id) {
                                app.append_thinking_delta_for_turn(turn_id, &thread_id, &text);
                            }
                        }
                        CoreEvent::ToolStarted { turn_id, thread_id, name, summary } => {
                            if app.is_turn_active(turn_id) {
                                app.record_tool_started_for_turn(turn_id, &thread_id, name, summary);
                            }
                        }
                        CoreEvent::ToolFinished { turn_id, thread_id, name, ok, summary } => {
                            if app.is_turn_active(turn_id) {
                                app.record_tool_finished_for_turn(turn_id, &thread_id, name, ok, summary);
                            }
                        }
                        CoreEvent::ImageGenerated { turn_id, thread_id, path, model, bytes, caption } => {
                            if !app.is_turn_active(turn_id) {
                                continue;
                            }
                            app.complete_turn_id(turn_id);
                            let kb = (bytes as f64) / 1024.0;
                            let cap = caption.map(|c| format!("\n\n{c}")).unwrap_or_default();
                            let elapsed = app
                                .thread_runs
                                .get(&turn_id)
                                .map(|r| r.started_at.elapsed().as_millis() as u64);
                            let msg = quel_core::ChatMessage {
                                sender: "Image Studio".into(),
                                handle: "@studio".into(),
                                timestamp: "just now".into(),
                                body: format!(
                                    "Generated real raster image via **`{model}`** ({kb:.1} KiB):\n- Saved to `{path}`\n- File: `{path}`{cap}"
                                ),
                                thinking: None,
                                thinking_expanded: false,
                                tool_calls: vec![quel_core::ToolCallRecord {
                                    name: "imagegen".into(),
                                    summary: path.clone(),
                                    ok: Some(true),
                                    duration_ms: elapsed,
                                }],
                                duration_ms: elapsed,
                                ask_card: None,
                                is_user: false,
                            };
                            // Only the focused thread's visible list is touched; always persisted per thread.
                            app.complete_image_turn_for_turn(turn_id, &thread_id, msg);
                            if let Some(job) = &mut app.active_studio_job
                                && job.kind == crate::app::StudioJobKind::Image
                            {
                                job.finished = true;
                                job.ok = true;
                                job.output_path = Some(path.clone());
                            }
                            app.record_generated_thread_artifact(&thread_id, &path, &model);
                            app.refresh_studio_images();
                            app.state.status_toast = Some(format!(
                                "✓ {model} saved {}",
                                crate::app::sanitize_footer_paths(&path)
                            ));
                        }
                        CoreEvent::ImageError { turn_id, thread_id, message } => {
                            if !app.is_turn_active(turn_id) {
                                continue;
                            }
                            app.complete_turn_id(turn_id);
                            let elapsed = app
                                .thread_runs
                                .get(&turn_id)
                                .map(|r| r.started_at.elapsed().as_millis() as u64);
                            let msg = quel_core::ChatMessage {
                                sender: "Image Studio".into(),
                                handle: "@studio".into(),
                                timestamp: "just now".into(),
                                body: format!(
                                    "Image generation failed:\n- `{message}`\n- Tip: try again, or run `/imggen --local` for an offline SVG render."
                                ),
                                thinking: None,
                                thinking_expanded: false,
                                tool_calls: vec![quel_core::ToolCallRecord {
                                    name: "imagegen".into(),
                                    summary: message.clone(),
                                    ok: Some(false),
                                    duration_ms: elapsed,
                                }],
                                duration_ms: elapsed,
                                ask_card: None,
                                is_user: false,
                            };
                            app.complete_image_turn_for_turn(turn_id, &thread_id, msg);
                            if let Some(job) = &mut app.active_studio_job
                                && job.kind == crate::app::StudioJobKind::Image
                            {
                                job.finished = true;
                                job.ok = false;
                            }
                            app.state.status_toast = Some(crate::app::sanitize_footer_paths(&message));
                        }
                        CoreEvent::TurnFinished { turn_id, thread_id, full_text, model } => {
                            if !app.is_turn_active(turn_id) {
                                continue;
                            }
                            app.complete_turn_id(turn_id);
                            app.finish_stream_turn_for_turn(turn_id, &thread_id, full_text, &model);
                        }
                        CoreEvent::TurnCancelled { thread_id } => {
                            app.clear_pending_video_plan(&thread_id);
                            app.handle_turn_cancelled(&thread_id);
                        }
                        CoreEvent::TurnFailed { turn_id, thread_id, error } => {
                            if app.is_turn_active(turn_id) {
                                // Graceful Checkpoint-on-429: preserve in-flight progress in SQLite
                                // instead of losing multi-agent work on opaque rate limits.
                                if quel_core::is_rate_limit_error(&error)
                                    && let Some(store) = &app.store
                                {
                                    let now_unix = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_secs() as i64)
                                        .unwrap_or(0);
                                    let cp = quel_core::build_rate_limit_checkpoint(
                                        &thread_id,
                                        "",
                                        &error,
                                        "",
                                        now_unix,
                                    );
                                    let _ = store.save_mission_checkpoint(&cp);
                                    app.state.status_toast = Some(format!(
                                        "⏸ Rate-limited (429) — saved checkpoint `{}` (retry in {}s)",
                                        cp.id,
                                        quel_core::parse_retry_after_secs(&error)
                                    ));
                                }
                                app.complete_turn_id(turn_id);
                                app.clear_pending_video_plan(&thread_id);
                                app.fail_thread_turn_for_turn(turn_id, &thread_id, &error);
                            }
                        }
                        CoreEvent::TurnSpawned { turn_id, thread_id, pid } => {
                            if app.is_turn_active(turn_id) {
                                app.record_turn_pid(turn_id, &thread_id, pid);
                            }
                        }
                        CoreEvent::TurnQueued { turn_id, thread_id, position, reason } => {
                            if app.is_turn_active(turn_id) {
                                app.mark_turn_queued(turn_id, &thread_id, position, reason);
                            }
                        }
                        CoreEvent::TurnAdmitted { turn_id, thread_id } => {
                            if app.is_turn_active(turn_id) {
                                app.mark_turn_admitted(turn_id, &thread_id);
                            }
                        }
                        CoreEvent::TurnUsage {
                            thread_id,
                            input_tokens,
                            output_tokens,
                            cache_read_tokens,
                            cache_write_tokens,
                            cost_usd,
                        } => {
                            let usage = quel_core::TokenUsage {
                                input_tokens,
                                output_tokens,
                                cache_read_tokens,
                                cache_write_tokens,
                                cost_usd,
                            };
                            app.session_tokens_used =
                                app.session_tokens_used.saturating_add(usage.total_tokens());
                            app.session_cost_usd += cost_usd;
                            if let Some(pct) = usage.cache_hit_pct() {
                                app.cache_hit_pct = Some(pct);
                            }
                            let verdict = app.budget_guard.check_and_record(&usage, "");
                            match verdict {
                                quel_core::BudgetVerdict::Warning { message, .. } => {
                                    app.state.status_toast = Some(format!("⚠ {message}"));
                                }
                                quel_core::BudgetVerdict::Exceeded { reason } => {
                                    app.state.status_toast = Some(format!("⛔ {reason}"));
                                }
                                quel_core::BudgetVerdict::Allow => {}
                            }
                            if let Some(store) = &app.store {
                                let now_unix = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs() as i64)
                                    .unwrap_or(0);
                                let _ = store.record_usage(&quel_core::UsageLedgerEntry {
                                    id: format!("u-{}-{}", now_unix, app.session_tokens_used),
                                    thread_id,
                                    bot_handle: String::new(),
                                    provider: String::new(),
                                    model: String::new(),
                                    input_tokens,
                                    output_tokens,
                                    cache_read_tokens,
                                    cache_write_tokens,
                                    cost_usd,
                                    created_at: now_unix,
                                });
                            }
                        }
                        CoreEvent::SessionId {
                            turn_id,
                            thread_id,
                            session_id,
                        } => {
                            app.record_cli_session_id_for_turn(turn_id, &thread_id, session_id);
                        }
                        CoreEvent::SandboxStatus { ready } => {
                            app.warden_ready = Some(ready);
                        }
                        CoreEvent::ModelsSynced {
                            provider,
                            request_id,
                            models,
                            warning,
                            source_summary,
                        } => {
                            app.apply_synced_models_report(
                                provider,
                                request_id,
                                models,
                                warning,
                                source_summary,
                            );
                        }
                        CoreEvent::TailscaleDiscovered(peers) => {
                            let n = peers.len();
                            app.connect.tailscale_peers = peers;
                            if n > 0 {
                                app.state.status_toast =
                                    Some(format!("Discovered {n} Tailscale Linux peer(s)"));
                            }
                        }
                        CoreEvent::McpOAuthFinished {
                            server_id,
                            connected,
                            tools_cached,
                            message,
                        } => {
                            if connected {
                                if let Some(entry) = quel_core::find_mcp_catalog_entry(&server_id) {
                                    if let Some(store) = &app.store {
                                        let alias = quel_core::mcp_oauth_keychain_alias(&server_id);
                                        let _ = store.upsert_mcp_server(
                                            entry.id,
                                            entry.name,
                                            entry.transport,
                                            entry.command_or_url,
                                            Some(&alias),
                                            true,
                                        );
                                    }
                                    if !app.connect.connected_mcps.iter().any(|id| id == entry.id) {
                                        app.connect.connected_mcps.push(entry.id.to_string());
                                    }
                                    if let Some(p) =
                                        app.state.plugins.iter_mut().find(|p| p.name == entry.name)
                                    {
                                        p.enabled = true;
                                        p.memory_mib = 0.0;
                                        if tools_cached > 0 {
                                            p.tools_count = tools_cached;
                                        }
                                    }
                                }
                                app.mcp_connect_modal = None;
                            }
                            app.state.status_toast = Some(message);
                        }
                        CoreEvent::RemoteBoxTested {
                            box_id,
                            ssh_target,
                            ssh_key_path,
                            warden_ready,
                            message,
                        } => {
                            let now_unix = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            let rec = quel_core::RemoteBoxRecord {
                                id: box_id.clone(),
                                name: box_id.clone(),
                                provider_id: "ssh".into(),
                                kind: "vps".into(),
                                ssh_target,
                                tailscale_ip: String::new(),
                                ssh_key_path,
                                ollama_url: String::new(),
                                warden_ready,
                                last_checked_at: now_unix,
                            };
                            if let Some(store) = &app.store {
                                let _ = store.upsert_remote_box(&rec);
                            }
                            if let Some(existing) =
                                app.connect.remote_boxes.iter_mut().find(|b| b.id == box_id)
                            {
                                existing.warden_ready = warden_ready;
                                existing.last_checked_at = rec.last_checked_at;
                            } else {
                                app.connect.remote_boxes.push(rec);
                            }
                            app.state.status_toast = Some(message);
                        }
                        CoreEvent::QuelSshKeyReady { pub_key, path } => {
                            clipboard::copy_to_clipboard(&pub_key);
                            app.connect.quel_ssh_pubkey = Some(pub_key);
                            app.state.status_toast = Some(format!(
                                "✓ Dedicated Ed25519 key ready ({path}) & public key copied!"
                            ));
                        }
                        CoreEvent::OpenRouterHeadlessRequired { auth_url, verifier } => {
                            app.provider_auth_prompt = Some(app::ProviderAuthPrompt {
                                provider: quel_core::CloudProviderId::OpenRouter,
                                masked_input: String::new(),
                                secondary_input: String::new(),
                                editing_secondary: false,
                                headless_pkce_verifier: Some(verifier),
                                status_line: format!(
                                    "SSH detected — open {auth_url} locally & paste returned `code` below:"
                                ),
                            });
                        }
                        CoreEvent::WranglerAccountDetected(acct_id) => {
                            if let Some(prompt) = &mut app.provider_auth_prompt
                                && prompt.provider == quel_core::CloudProviderId::CloudflareWorkersAi
                                && prompt.secondary_input.is_empty()
                            {
                                prompt.secondary_input = acct_id;
                                prompt.status_line =
                                    "Auto-detected Cloudflare Account ID via `wrangler whoami`!".into();
                            }
                        }
                        CoreEvent::CloudKeyStatuses(connected) => {
                            let newly_connected: Vec<quel_core::CloudProviderId> = connected
                                .iter()
                                .copied()
                                .filter(|id| !app.connected_cloud_providers.contains(id))
                                .collect();
                            app.connected_cloud_providers = connected.into_iter().collect();
                            for id in newly_connected {
                                if let Some(sync_key) = provider_key_for_cloud_provider(id) {
                                    app.request_model_sync(sync_key);
                                }
                            }
                        }
                        CoreEvent::NativeKeysDetected(keys) => {
                            app.native_keychain_providers = keys.into_iter().collect();
                        }
                        CoreEvent::ClipboardImage(path) => {
                            let label = app.attach_composer_image(path);
                            app.state.status_toast = Some(format!("Attached image {label}"));
                        }
                        CoreEvent::ClipboardText(text) => {
                            app.handle_paste(&text);
                        }
                        CoreEvent::MediaInboxImported(paths) => {
                            app.refresh_studio_images();
                            if !paths.is_empty() {
                                app.state.status_toast = Some(format!(
                                    "Imported {} dropped media file(s) into the project",
                                    paths.len()
                                ));
                            }
                        }
                        CoreEvent::PoolRssSampled { epoch, samples, host_pressure } => {
                            app.update_pool_host_pressure(host_pressure);
                            app.apply_pool_rss_samples(epoch, &samples);
                        }
                        CoreEvent::StatusToast(msg) => {
                            if msg.contains("OOM") {
                                app.needs_you_reason = Some("OOM".into());
                            }
                            app.state.status_toast = Some(msg);
                        }
                        CoreEvent::AgentLoginUpdate { agent, url, code, status } => {
                            app.apply_agent_login_update(&agent, url, code, status);
                        }
                        CoreEvent::AgentLoginFinished { agent, ok, status } => {
                            app.apply_agent_login_finished(&agent, ok, &status);
                        }
                        CoreEvent::CaptureFinished { ok, message } => {
                            app.capture_abort = None;
                            app.state.status_toast = Some(message);
                            if ok {
                                app.refresh_studio_images();
                            }
                        }
                        CoreEvent::VideoRenderProgress(message) => {
                            app.state.status_toast = Some(format!(
                                "Video: {}",
                                crate::app::sanitize_footer_paths(&message)
                            ));
                        }
                        CoreEvent::StudioEvent(event) => {
                            app.apply_studio_event(event);
                        }
                        CoreEvent::VideoRenderFinished { ok, message } => {
                            app.on_video_render_finished(ok, message);
                        }
                        CoreEvent::StudioModesListed { thread_id, text } => {
                            app.push_video_modes_message(&thread_id, text);
                        }
                        CoreEvent::WardenEgressBlocked {
                            turn_id,
                            thread_id,
                            host,
                        } => {
                            app.record_warden_egress_blocked(turn_id, &thread_id, host);
                        }
                        CoreEvent::AskQuestion {
                            turn_id,
                            thread_id,
                            card,
                        } => {
                            app.record_turn_ask_card(turn_id, &thread_id, card);
                        }
                    }
                }
                if app.reconcile_pool() {
                    run_pool_sweep(&mut app, &core_tx);
                }
                if let Some(osc) = app.pending_osc_7501.take() {
                    let _ = osc.emit(&mut io::stdout());
                }
                if only_stream_deltas {
                    stream_dirty = true;
                    if next_stream_draw.is_none() {
                        next_stream_draw = Some(
                            tokio::time::Instant::now() + std::time::Duration::from_millis(33),
                        );
                    }
                } else {
                    stream_dirty = false;
                    next_stream_draw = None;
                    terminal.draw(|f| ui::render(f, &app))?;
                }
            }
            _ = tokio::time::sleep_until(
                next_stream_draw.unwrap_or_else(tokio::time::Instant::now),
            ), if stream_dirty && next_stream_draw.is_some() => {
                stream_dirty = false;
                next_stream_draw = None;
                terminal.draw(|f| ui::render(f, &app))?;
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(60)), if drag_edge_scroll => {
                if app.tick_drag_auto_scroll() {
                    terminal.draw(|f| ui::render(f, &app))?;
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)), if busy => {
                app.advance_spinner();
                // O3: ~1 Hz single-pass `/proc` RSS/PSS sampling across all in-flight agents.
                // Guarded by `rss_sampling_gate` so slow `/proc` scans never overlap.
                if app.spinner_tick % 8 == 0
                    && let Some(permit) = rss_sampling_gate.try_acquire()
                    && let Some((epoch, pids)) = app.begin_pool_rss_sample()
                {
                    let tx_rss = core_tx.clone();
                    tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        let raw_pids: Vec<u32> = pids.iter().map(|(_, p)| *p).collect();
                        let accounting = quel_mux::process_trees_accounting(&raw_pids);
                        let host_pressure = quel_mux::MemoryPressure::read_host();
                        quel_core::global_agent_scheduler().update_telemetry(
                            host_pressure.clone(),
                            Some(accounting.clone()),
                            std::time::Instant::now(),
                        );
                        let samples: Vec<(String, u32, quel_mux::ProcessTreeMemory)> = pids
                            .into_iter()
                            .map(|(h, pid)| {
                                let reading = accounting
                                    .per_root
                                    .get(&pid)
                                    .copied()
                                    .unwrap_or_else(quel_mux::ProcessTreeMemory::unknown);
                                (h, pid, reading)
                            })
                            .collect();
                        let _ = tx_rss.try_send(CoreEvent::PoolRssSampled {
                            epoch,
                            samples,
                            host_pressure,
                        });
                    });
                }
                app.expire_toast_if_needed();
                stream_dirty = false;
                next_stream_draw = None;
                terminal.draw(|f| ui::render(f, &app))?;
            }
            _ = tokio::time::sleep(pool_wait.unwrap_or_default()), if pool_wait.is_some() => {
                // One-shot: next Warm -> Cold deadline (no polling; no timer at all when nothing is warm)
                run_pool_sweep(&mut app, &core_tx);
                terminal.draw(|f| ui::render(f, &app))?;
            }
            _ = tokio::time::sleep(toast_wait.unwrap_or_default()), if toast_wait.is_some() && !busy => {
                if app.expire_toast_if_needed() {
                    terminal.draw(|f| ui::render(f, &app))?;
                }
            }
            else => break,
        }
    }

    // Cancel all active turns and reap child process groups before leaving the alternate screen.
    app.cancel_active_turns();
    // Reap lazy quel-studio MCP (no-op if never spawned) and pooled daemons.
    quel_core::shutdown_shared_studio();
    quel_core::global_workspace_pool().shutdown_all().await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()?;
    Ok(())
}

async fn probe_native_keychain_keys(ks: &dyn quel_core::SecretStore) -> Vec<String> {
    let mut keys = Vec::new();
    for (provider, alias) in [
        ("openai", "openai_api_key"),
        ("anthropic", "anthropic_api_key"),
    ] {
        let has_key = ks
            .get(alias)
            .await
            .ok()
            .flatten()
            .is_some_and(|s| !s.trim().is_empty());
        if has_key {
            keys.push(provider.to_string());
        }
    }
    keys
}

async fn probe_connected_cloud_providers(
    ks: &dyn quel_core::SecretStore,
) -> Vec<quel_core::CloudProviderId> {
    let mut connected = Vec::new();
    for spec in quel_core::CLOUD_PROVIDER_SPECS {
        let has_key = ks
            .get(spec.keychain_alias)
            .await
            .ok()
            .flatten()
            .is_some_and(|s| !s.trim().is_empty());
        if has_key {
            connected.push(spec.id);
        }
    }
    connected
}

fn print_omarchy_status_json() -> Result<()> {
    let caps = CgroupCaps::detect();
    let pressure = MemoryPressure::read_host();
    let pool = WorkerPool::new(&caps);
    let snap = pool.snapshot(0, 4, &pressure);
    let status = OmarchyStatus::from_pool(&snap, 0);
    println!("{}", serde_json::to_string(&status)?);
    Ok(())
}

async fn run_scheduled_job_oneshot(job_id: &str) -> Result<()> {
    let store = QuelStore::open_default()?;
    let jobs = store.list_scheduled_jobs()?;
    if let Some(job) = jobs.into_iter().find(|j| j.id == job_id && j.enabled) {
        println!(
            "Running scheduled job `{}` for {}...",
            job.name, job.bot_handle
        );
    } else {
        println!("Scheduled job `{job_id}` not found or disabled.");
    }
    Ok(())
}

fn run_headless_render_check() -> Result<()> {
    use ratatui::backend::TestBackend;
    let backend = TestBackend::new(120, 36);
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new_demo();

    let commands = [
        "/home",
        "/team",
        "/chat @builder",
        "/create-bot @growth",
        "/approve",
        "/pty",
        "/board",
        "/vault",
        "/plugins",
        "/skills",
        "/workflows",
        "/imggen --local demo",
        "/lab",
        "/providers",
        "/settings",
        "/connect vps",
        "/connect mcp",
        "/create-skill demo-skill",
        "/schedule @growth weekdays at 9am",
        "/lessons",
    ];

    for cmd in commands {
        app.wizard = None;
        app.skill_wizard = None;
        app.schedule_wizard = None;
        app.folder_picker = None;
        app.execute_slash_command(cmd);
        terminal.draw(|f| ui::render(f, &app))?;
    }
    println!(
        "Rendered all {} Quel TUI screens cleanly (120x36).",
        commands.len()
    );
    Ok(())
}

fn provider_key_for_cloud_provider(provider: quel_core::CloudProviderId) -> Option<&'static str> {
    match provider {
        quel_core::CloudProviderId::OpenRouter => Some("openrouter"),
        quel_core::CloudProviderId::GoogleAiStudio => Some("gemini"),
        quel_core::CloudProviderId::CloudflareWorkersAi => Some("cloudflare"),
        quel_core::CloudProviderId::Higgsfield => Some("higgsfield"),
        _ => None,
    }
}

fn provider_key_for_secret_alias(alias: &str) -> Option<String> {
    let lower = alias.trim().to_lowercase();
    if let Some(id) = lower.strip_prefix("custom_provider:") {
        let id = id.trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    match lower.as_str() {
        "openrouter_api_key" => Some("openrouter".into()),
        "openai_api_key" => Some("openai".into()),
        "anthropic_api_key" => Some("anthropic".into()),
        "gemini_api_key" => Some("gemini".into()),
        "groq_api_key" => Some("groq".into()),
        "deepseek_api_key" => Some("deepseek".into()),
        "cloudflare_api_token" | "cloudflare_account_id" => Some("cloudflare".into()),
        "higgsfield_api_key" => Some("higgsfield".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_turn_aborts_active_job_and_emits_turn_cancelled() {
        struct DropFlag(std::sync::Arc<std::sync::atomic::AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = DropFlag(dropped.clone());
        let job = tokio::spawn(async move {
            let _held = flag; // stands in for the `kill_on_drop` Child
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        });
        let (tx, mut rx) = mpsc::channel(64);
        let mut jobs = ActiveJobs::default();
        jobs.track(1, "direct:@a".into(), job.abort_handle());

        // Parallel turns in the same thread must NOT abort each other
        let parallel_a = tokio::spawn(std::future::pending::<()>());
        jobs.track(2, "team".into(), parallel_a.abort_handle());
        let parallel_b = tokio::spawn(std::future::pending::<()>());
        jobs.track(3, "team".into(), parallel_b.abort_handle());
        tokio::task::yield_now().await;
        assert!(
            !parallel_a.is_finished(),
            "turn 2 must not be aborted by turn 3 in same thread"
        );
        assert!(!parallel_b.is_finished(), "turn 3 must stay alive");

        // Cancelling the thread aborts all turns belonging to that thread
        assert!(jobs.cancel("team"));
        assert!(parallel_a.await.unwrap_err().is_cancelled());
        assert!(parallel_b.await.unwrap_err().is_cancelled());

        handle_cancel_turn(&mut jobs, "direct:@a".into(), &tx);
        assert!(job.await.unwrap_err().is_cancelled());
        assert!(
            dropped.load(std::sync::atomic::Ordering::SeqCst),
            "child owner must be dropped"
        );
        assert!(matches!(
            rx.recv().await,
            Some(CoreEvent::TurnCancelled { thread_id }) if thread_id == "direct:@a"
        ));
        assert!(!jobs.cancel("direct:@a"), "already removed");
    }

    #[test]
    fn renders_all_phases_without_panic() {
        run_headless_render_check().expect("headless render check should succeed");
    }

    #[test]
    fn tui_queued_turn_is_not_hot_shows_reason_and_cancels_cleanly() {
        let mut app = App::new_demo();
        let (tx, mut rx) = mpsc::channel::<BackendDispatch>(16);
        app.dispatch_tx = Some(tx);
        app.pool = Some(pool_tracker::PoolTracker::new());

        let (turn_id, cancel) = app.allocate_turn_token();
        app.thread_runs.insert(
            turn_id,
            app::ThreadRunState::new("@builder · opencode [auto]".into(), None, false)
                .with_target("direct:@builder", "@builder", None)
                .bind_turn(turn_id, cancel.clone()),
        );
        app.mark_turn_queued(turn_id, "direct:@builder", 1, "slots 2/2".into());

        // Queued turn must NOT be counted as Hot/running in PoolTracker.
        assert!(!app.running_bot_handles().contains("@builder"));
        assert_eq!(app.queued_bot_status("@builder"), Some((1, "slots 2/2")));
        let run = app.thread_runs.get(&turn_id).unwrap();
        let label = ui::phase1::live_phase_label(run, "");
        assert!(
            label.contains("Queued #1") && label.contains("slots 2/2"),
            "unexpected queued label: {label}"
        );

        // Transitioning to admitted moves out of Queued state.
        app.mark_turn_admitted(turn_id, "direct:@builder");
        assert!(app.queued_bot_status("@builder").is_none());
        assert!(app.running_bot_handles().contains("@builder"));

        // Re-queue and cancel via TUI cancel path: cancels token and emits CancelTurn.
        app.mark_turn_queued(turn_id, "direct:@builder", 2, "low RAM 400/1024 MiB".into());
        assert!(app.cancel_thread_turn("direct:@builder"));
        assert!(cancel.is_cancelled());
        assert!(app.thread_runs.is_empty());
        assert!(matches!(
            rx.try_recv(),
            Ok(BackendDispatch::CancelTurn { thread_id }) if thread_id == "direct:@builder"
        ));
    }
}
