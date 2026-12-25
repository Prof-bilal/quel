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
    CliSandbox, NativeHttpProvider, QuelStore, SecretStore, TailscalePeer,
    Tier1OllamaClient, TurnEvent, WardenRunner, discover_tailscale_linux_peers,
    dispatch_cli_turn_with_mode_and_session, native_http_provider_from_runtime,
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
    PoolRssSampled(Vec<(String, f32)>),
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
    VideoRenderProgress(String),
    StudioEvent(quel_core::RenderEvent),
    VideoRenderFinished {
        ok: bool,
        message: String,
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
    input_tx: mpsc::UnboundedSender<String>,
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
    tx: mpsc::UnboundedSender<CoreEvent>,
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
                            (Some(_), Some(_)) => "Sign-in URL ready. Use the code in your browser.",
                            (Some(_), None) => "Sign-in URL ready. Continue in your browser.",
                            (None, Some(_)) => "Waiting for browser sign-in...",
                            (None, None) => "Starting login...",
                        };
                        let _ = tx.send(CoreEvent::AgentLoginUpdate {
                            agent: agent.clone(),
                            url: parsed.url,
                            code: parsed.code,
                            status: status.to_string(),
                        });
                    }
                }
            }
        }
    });
}

fn spawn_agent_login(
    agent: String,
    cancel: CancellationToken,
    tx_out: mpsc::UnboundedSender<CoreEvent>,
) -> Option<mpsc::UnboundedSender<String>> {
    let Some(spec) = quel_core::agent_login_spec(&agent) else {
        let _ = tx_out.send(CoreEvent::AgentLoginFinished {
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
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            let _ = tx_out.send(CoreEvent::AgentLoginFinished {
                agent: spec.agent.to_string(),
                ok: false,
                status: format!("Could not start {} login: {err}", spec.label),
            });
            return None;
        }
    };
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (input_tx, mut input_rx) = mpsc::unbounded_channel::<String>();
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
                let _ = child.start_kill();
                let _ = child.wait().await;
                None
            }
            res = child.wait() => Some(res),
        };
        cancel.cancel();
        match status {
            None => {
                let _ = tx_out.send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status: "Login cancelled.".into(),
                });
            }
            Some(Ok(st)) if st.success() => {
                let _ = tx_out.send(CoreEvent::AgentLoginFinished {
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
                let _ = tx_out.send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status,
                });
            }
            Some(Err(err)) => {
                let _ = tx_out.send(CoreEvent::AgentLoginFinished {
                    agent: spec.agent.to_string(),
                    ok: false,
                    status: format!("{label} login failed: {err}"),
                });
            }
        }
    });
    Some(input_tx)
}

/// `BackendDispatch::CancelTurn`: abort the thread's job and confirm with `CoreEvent::TurnCancelled`.
fn handle_cancel_turn(
    jobs: &mut ActiveJobs,
    thread_id: String,
    tx: &mpsc::UnboundedSender<CoreEvent>,
) {
    jobs.cancel(&thread_id);
    let _ = tx.send(CoreEvent::TurnCancelled { thread_id });
}

fn send_models_report(
    tx: &mpsc::UnboundedSender<CoreEvent>,
    provider: String,
    request_id: u64,
    report: quel_core::ModelSyncReport,
) {
    let _ = tx.send(CoreEvent::ModelsSynced {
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
    tx_out: &mpsc::UnboundedSender<CoreEvent>,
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
fn run_pool_sweep(app: &mut App, core_tx: &mpsc::UnboundedSender<CoreEvent>) {
    if let Some((cold, caps)) = app.sweep_pool()
        && !cold.is_empty()
    {
        let tx = core_tx.clone();
        tokio::spawn(async move {
            let status = pool_tracker::reclaim_status(caps, cold).await;
            let _ = tx.send(CoreEvent::StatusToast(status));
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
        "archetypes" | "list" => {
            for spec in quel_core::all_archetypes() {
                println!(
                    "{:<15} {:<18} {}",
                    spec.id, spec.label, spec.description
                );
                println!(
                    "  beat {:.1}–{:.1}s · hook max {:.1}s · end card >= {:.1}s · aspects: {}",
                    spec.motion.beat_sec.min,
                    spec.motion.beat_sec.max,
                    spec.motion.hook_max_sec,
                    spec.motion.end_card_min_sec,
                    spec.layout.aspects.keys().cloned().collect::<Vec<_>>().join(", ")
                );
            }
            Ok(())
        }
        "modes" => {
            for mode in quel_core::VideoMode::ALL {
                let (min, max) = mode.scene_duration_bounds(false);
                let (tmin, tmax) = mode.total_duration_bounds();
                println!(
                    "{:<10} scenes {:.0}–{:.0}s · total {:.0}–{:.0}s · grounded >= {:.0}% · editorial_art cap {}",
                    mode.as_str(),
                    min,
                    max,
                    tmin,
                    tmax,
                    mode.min_product_grounded_ratio() * 100.0,
                    mode.editorial_art_cap()
                );
            }
            Ok(())
        }
        "render" => {
            let prompt_brief: Option<String> = if args.get(1).map(String::as_str) == Some("--prompt") {
                Some(args.get(2).context("--prompt needs a prompt string")?.clone())
            } else {
                None
            };
            let storyboard_arg = if prompt_brief.is_some() {
                None
            } else {
                Some(
                    args.get(1)
                        .context("usage: quel video render <storyboard.json> [--out <dir>] [--project <dir>] [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--shots <dir>] [--target-url <url>] [--capture-fps <n>] [--embed-subs] [--keep-frames] [--grain]\n       quel video render --prompt <text> [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--out <dir>] [--project <dir>] [--embed-subs] [--keep-frames] [--grain]")?
                        .clone(),
                )
            };
            let mut out_dir: Option<std::path::PathBuf> = None;
            let mut project_dir: std::path::PathBuf = std::env::current_dir()?;
            let mut embed_subs = false;
            let mut keep_frames = false;
            let mut grain = false;
            let mut mode: Option<quel_core::VideoMode> = None;
            let mut blueprint_id: Option<String> = None;
            let mut shots_dir: Option<std::path::PathBuf> = None;
            let mut target_url: Option<String> = None;
            let mut capture_fps: Option<u32> = None;
            let mut i = if prompt_brief.is_some() { 3 } else { 2 };
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        out_dir = args.get(i + 1).map(std::path::PathBuf::from);
                        i += 2;
                    }
                    "--project" => {
                        if let Some(p) = args.get(i + 1) {
                            project_dir = std::path::PathBuf::from(p);
                        }
                        i += 2;
                    }
                    "--mode" => {
                        let raw = args.get(i + 1).context("--mode needs one of the 8 video modes (x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept)")?;
                        let (canonical, _) = quel_core::video::resolve_mode_alias(raw);
                        let bp = quel_core::video::load_blueprint(&canonical, None)?;
                        mode = Some(quel_core::video::video_mode_for_blueprint(&bp.id));
                        blueprint_id = Some(bp.id);
                        i += 2;
                    }
                    "--shots" => {
                        shots_dir = args.get(i + 1).map(std::path::PathBuf::from);
                        i += 2;
                    }
                    "--target-url" => {
                        target_url = args.get(i + 1).cloned();
                        i += 2;
                    }
                    "--capture-fps" => {
                        let raw = args.get(i + 1).context("--capture-fps needs a number")?;
                        capture_fps = Some(raw.parse().with_context(|| format!("invalid --capture-fps `{raw}`"))?);
                        i += 2;
                    }
                    "--embed-subs" => {
                        embed_subs = true;
                        i += 1;
                    }
                    "--keep-frames" => {
                        keep_frames = true;
                        i += 1;
                    }
                    "--grain" => {
                        grain = true;
                        i += 1;
                    }
                    other => anyhow::bail!("unknown video render option `{other}`"),
                }
            }
            let storyboard_path = if let Some(prompt) = prompt_brief {
                let board_mode = mode.unwrap_or(quel_core::VideoMode::Marketing);
                let mut ctx = quel_core::build_product_context(&quel_core::ProductContextInput {
                    project_dir: project_dir.clone(),
                    shots_dir: shots_dir
                        .clone()
                        .unwrap_or_else(|| project_dir.join(".quel/video/shots")),
                    brand_override: None,
                    target_url: target_url.clone(),
                    palette: None,
                    extra_metrics: Vec::new(),
                })?;
                if let Some(git_url) = quel_core::video::detect_git_origin_url(&project_dir) {
                    ctx.repo_url = Some(git_url);
                }
                let llm_cfg = if let Ok(key) = std::env::var("OPENAI_API_KEY")
                    && !key.trim().is_empty()
                {
                    Some(quel_core::DirectorLlmConfig {
                        endpoint: "https://api.openai.com/v1/chat/completions".into(),
                        api_key: Some(key),
                        model: std::env::var("QUEL_VIDEO_MODEL")
                            .unwrap_or_else(|_| "gpt-4o-mini".into()),
                    })
                } else if let Ok(key) = std::env::var("OPENROUTER_API_KEY")
                    && !key.trim().is_empty()
                {
                    Some(quel_core::DirectorLlmConfig {
                        endpoint: "https://openrouter.ai/api/v1/chat/completions".into(),
                        api_key: Some(key),
                        model: std::env::var("QUEL_VIDEO_MODEL")
                            .unwrap_or_else(|_| "openai/gpt-4o-mini".into()),
                    })
                } else if let Ok(host) = std::env::var("OLLAMA_HOST")
                    && !host.trim().is_empty()
                {
                    Some(quel_core::DirectorLlmConfig {
                        endpoint: format!("{}/v1/chat/completions", host.trim_end_matches('/')),
                        api_key: None,
                        model: std::env::var("QUEL_VIDEO_MODEL")
                            .unwrap_or_else(|_| "qwen2.5:7b".into()),
                    })
                } else {
                    None
                };
                let plan = quel_core::plan_video_with_llm(
                    &prompt,
                    board_mode,
                    &project_dir,
                    &ctx,
                    llm_cfg.as_ref(),
                )
                .await?;
                let dir = project_dir.join(".quel/video");
                std::fs::create_dir_all(&dir)?;
                let path = dir.join("storyboard.json");
                std::fs::write(&path, serde_json::to_string_pretty(&plan.storyboard)?)?;
                std::fs::write(
                    dir.join("capture_plan.json"),
                    serde_json::to_string_pretty(&plan.capture_plan)?,
                )?;
                if !plan.capture_plan.is_empty() {
                    let cap_dir = shots_dir
                        .clone()
                        .unwrap_or_else(|| project_dir.join(".quel/video/shots"));
                    std::fs::create_dir_all(&cap_dir)?;
                    let abort = quel_core::AbortFlag::new();
                    let timeout = std::time::Duration::from_secs(
                        quel_core::studio::capture::DEFAULT_SHOT_TIMEOUT_SECS,
                    );
                    for mut shot in plan.capture_plan {
                        if shot.target_type == quel_core::CaptureTargetType::Desktop {
                            continue;
                        }
                        shot.shots_dir = cap_dir.clone();
                        let (entries, warn) =
                            quel_core::studio::capture::capture_shot_with_timeout(
                                &shot, &abort, timeout,
                            )
                            .await;
                        if let Some(w) = warn {
                            eprintln!("[quel-video] {w}");
                        } else {
                            for entry in entries {
                                let _ = quel_core::ShotManifest::upsert(&cap_dir, entry);
                            }
                        }
                    }
                    shots_dir = Some(cap_dir);
                }
                path
            } else {
                std::path::PathBuf::from(storyboard_arg.context("missing storyboard path")?)
            };
            let ks = quel_core::KeychainSecretStore::new();
            let image_credentials = image_credentials_from_store(&ks).await;
            let options = quel_core::RenderOptions {
                project_dir,
                out_dir,
                embed_subtitles: embed_subs,
                keep_frames,
                image_credentials,
                mode,
                shots_dir,
                target_url,
                capture_fps,
                on_progress: None,
                grain,
                blueprint_id,
                style_kit: None,
                mascot_path: None,
            };
            let report = quel_core::render_storyboard(&storyboard_path, options).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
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
                println!("Manual-guided mode approved: you drive the app; Quel records only the target window.");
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
                "Quel Studio Video & Capture Engine\n\nUsage: quel video <command>\n  archetypes                         List the 5 playbooks and specs\n  modes                              List legacy marketing | technical | presenter pacing defaults\n  render <storyboard.json> [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--out <dir>] [--project <dir>] [--shots <dir>] [--target-url <url>] [--capture-fps <n>] [--embed-subs] [--keep-frames]\n  render --prompt <text> [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--out <dir>] [--project <dir>] [--embed-subs] [--keep-frames]\n  capture <plan.json> [--approve] [--manual-guided] [--shots <dir>]"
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
  --allow-unsandboxed    Allow turns without Warden sandboxing\n  \
  --render-check         Headless TUI render check\n  \
  --run-job <id>         Run one scheduled job and exit\n  \
  status --json          Print Omarchy/Waybar status JSON\n  \
  box cloud-init         Print Oracle Cloud init script\n  \
  -h, --help             Show this help\n  \
  -V, --version          Show version\n\n\
Inside the TUI: /dev-studio changes the image model and browses media, /imggen <prompt> generates images, /videogen:<x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept> <prompt|storyboard.json> renders a video (aliases: marketing, presenter).\n\n\
Video Direction Engine (headless):\n  \
  quel video archetypes\n  \
  quel video modes\n  \
  quel video render <storyboard.json> [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--out <dir>] [--project <dir>]\n  \
  quel video render --prompt <text> [--mode x-launch|reels-short|landing-loop|technical|youtube-explainer|changelog|documentary|concept] [--out <dir>] [--project <dir>]\n  \
  quel video capture <plan.json> [--approve] [--manual-guided]"
    );
}

#[tokio::main]
async fn main() -> Result<()> {
    // Hidden mode: in-sandbox Unix-socket bridge for the shared `opencode serve` daemon pool.
    if let Some(code) = quel_core::maybe_run_pool_bridge().await {
        std::process::exit(code);
    }
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_cli_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("quel {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // Headless video direction engine CLI (`quel video render|lint|archetypes`)
    if args.get(1).map(|s| s.as_str()) == Some("video") {
        return run_video_cli(&args[2..]).await;
    }

    // Fast headless smoke verification
    if args.iter().any(|a| a == "--render-check") {
        return run_headless_render_check();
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
    let allow_unsandboxed = args.iter().any(|a| a == "--allow-unsandboxed")
        || std::env::var("QUEL_ALLOW_UNSANDBOXED").is_ok_and(|v| v == "1");

    // Install panic hook so terminal raw mode / alt-screen / paste mode are always restored on panic
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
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

    // Core orchestration channels
    let (core_tx, mut core_rx) = mpsc::unbounded_channel::<CoreEvent>();
    let (dispatch_tx, mut dispatch_rx) = mpsc::unbounded_channel::<BackendDispatch>();

    // Start shared Unix-socket MCP multiplexer with periodic idle-server reaping.
    // quel-studio is registered lazily and is not spawned until /imggen or /videogen.
    if !demo_mode {
        let mux_sock = quel_core::QuelMcpMux::default_socket_path();
        let mux = quel_core::QuelMcpMux::new();
        quel_core::companion::set_mux(mux.clone());
        tokio::spawn(async move {
            if let Ok(listener) = quel_core::QuelMcpMux::bind_listener(&mux_sock).await {
                let idle_ttl = std::time::Duration::from_secs(
                    quel_core::mcp_mux::DEFAULT_MCP_IDLE_TTL_SECS,
                );
                let _ = mux.serve_listener(listener, idle_ttl).await;
            }
        });
    }

    let mut app = if demo_mode {
        App::new_demo()
    } else {
        match QuelStore::open_default() {
            Ok(store) => App::new_live(store, dispatch_tx),
            Err(err) => {
                let mut fallback = App::new_demo();
                fallback.state.status_toast = Some(format!("SQLite fallback (demo): {err}"));
                fallback
            }
        }
    };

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
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
                loop {
                    interval.tick().await;
                    let mut imported = Vec::new();
                    for dir in &watch_dirs {
                        for item in quel_core::import_media_inbox(dir) {
                            imported.push(item.destination.to_string_lossy().to_string());
                        }
                    }
                    if !imported.is_empty() {
                        let _ = tx_inbox.send(CoreEvent::MediaInboxImported(imported));
                    }
                }
            });
        }
    }

    app.allow_unsandboxed = allow_unsandboxed;
    if !demo_mode {
        // One-shot Warden probe so the top bar never claims a sandbox it does not have.
        let tx = core_tx.clone();
        tokio::spawn(async move {
            let ready = WardenRunner::default_runner().preflight().await.is_ok();
            let _ = tx.send(CoreEvent::SandboxStatus { ready });
        });
        app.reconcile_pool();
    }

    let (pty_tx, mut pty_rx) = mpsc::unbounded_channel::<String>();
    app.pty_manager.set_redraw_tx(pty_tx);

    // Kick off initial async live model sync + OS Keychain cloud key status probe!
    if !demo_mode {
        app.sync_all_detected_providers();
        if let Some(tx) = &app.dispatch_tx {
            let _ = tx.send(BackendDispatch::ProbeCloudKeyStatuses);
        }
    }

    // Spawn async backend dispatcher for real CLI + Tier-1 Ollama turns & model syncing
    let worker_core_tx = core_tx.clone();
    tokio::spawn(async move {
        let ollama = Tier1OllamaClient::localhost();
        let secret_store = std::sync::Arc::new(quel_core::KeychainSecretStore::new());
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
                            let _ = tx_out.send(CoreEvent::ClipboardImage(path));
                            return;
                        }
                        if let Some(text) = clipboard::read_clipboard_text() {
                            let _ = tx_out.send(CoreEvent::ClipboardText(text));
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
                        let _ = tx_out.send(CoreEvent::TailscaleDiscovered(peers));
                    });
                }
                BackendDispatch::SaveSecret { alias, value } => {
                    let ks = secret_store.clone();
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        use quel_core::SecretStore;
                        match ks.set(&alias, value.into()).await {
                            Ok(()) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
                                    "Saved secret `{alias}` ({:?})",
                                    ks.backend_kind()
                                )));
                                let native_keys = probe_native_keychain_keys(ks.as_ref()).await;
                                let _ = tx_out.send(CoreEvent::NativeKeysDetected(native_keys));
                                if let Some(sync_key) = provider_key_for_secret_alias(&alias) {
                                    // Immediately refresh ALL configured/installed providers in parallel.
                                    let requests = all_syncable_sync_requests(Some(&sync_key));
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                }
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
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
                                let _ = tx_out.send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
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
                                let _ = tx_out.send(CoreEvent::OpenRouterHeadlessRequired {
                                    auth_url,
                                    verifier,
                                });
                            }
                            Ok(quel_core::OpenRouterAuthOutcome::Cancelled) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(
                                    "OpenRouter OAuth cancelled".into(),
                                ));
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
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
                                let _ = tx_out.send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
                                    "✓ OpenRouter connected ({prefix}...) & saved to OS keychain"
                                )));
                                let requests = all_syncable_sync_requests(Some("openrouter"));
                                spawn_provider_syncs(&tx_out, &ks, requests);
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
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
                                let _ = tx_out.send(CoreEvent::CloudKeyStatuses(connected));
                                let _ = tx_out.send(CoreEvent::StatusToast(format!("✓ {msg}")));
                                if let Some(sync_key) = provider_key_for_cloud_provider(provider) {
                                    let requests = all_syncable_sync_requests(Some(sync_key));
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                } else {
                                    let requests = all_syncable_sync_requests(None);
                                    spawn_provider_syncs(&tx_out, &ks, requests);
                                }
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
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
                        let _ = job.input_tx.send(input);
                    }
                }
                BackendDispatch::CancelAgentLogin { agent } => {
                    if let Some(job) = agent_login_jobs.remove(&agent) {
                        job.cancel.cancel();
                    }
                }
                BackendDispatch::RunCapture { plan, approval, abort } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let ctrlc = quel_core::install_ctrl_c_abort(abort.clone());
                        let result = quel_core::run_capture(&plan, &approval, &abort).await;
                        ctrlc.abort();
                        match result {
                            Ok(entries) => {
                                let _ = tx_out.send(CoreEvent::CaptureFinished {
                                    ok: true,
                                    message: format!(
                                        "✓ Capture complete: {} shot(s) written to {}",
                                        entries.len(),
                                        plan.shots_dir.display()
                                    ),
                                });
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::CaptureFinished {
                                    ok: false,
                                    message: format!("Capture failed or aborted: {e:#}"),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::RenderVideo {
                    mode,
                    blueprint_id,
                    storyboard,
                    project_dir,
                    out_dir,
                    shots_dir,
                    capture_plan,
                    abort,
                } => {
                    let tx_out = worker_core_tx.clone();
                    let ks = secret_store.clone();
                    tokio::spawn(async move {
                        // Execute planned captures BEFORE rendering when capture_plan is non-empty.
                        let supports_capture = matches!(
                            blueprint_id.as_str(),
                            "x-launch"
                                | "reels-short"
                                | "landing-loop"
                                | "technical"
                                | "youtube-explainer"
                                | "changelog"
                        );
                        let effective_shots_dir = if !capture_plan.is_empty() && supports_capture {
                            let dir = shots_dir
                                .unwrap_or_else(|| project_dir.join(".quel/video/shots"));
                            let _ = std::fs::create_dir_all(&dir);
                            let total_shots = capture_plan.len();
                            let timeout = std::time::Duration::from_secs(
                                quel_core::studio::capture::DEFAULT_SHOT_TIMEOUT_SECS,
                            );
                            for (idx, mut shot) in capture_plan.into_iter().enumerate() {
                                if abort.is_triggered() {
                                    break;
                                }
                                if shot.target_type == quel_core::CaptureTargetType::Desktop {
                                    continue;
                                }
                                shot.shots_dir = dir.clone();
                                let cmd_preview = if !shot.app_command.is_empty() {
                                    shot.app_command.join(" ")
                                } else {
                                    shot.url.clone().unwrap_or_else(|| shot.id.clone())
                                };
                                let safe_cmd = crate::app::sanitize_footer_paths(&cmd_preview);
                                let start_msg = format!(
                                    "Capturing shot {}/{}: {safe_cmd}",
                                    idx + 1,
                                    total_shots
                                );
                                let _ = tx_out.send(CoreEvent::VideoRenderProgress(start_msg.clone()));
                                let _ = tx_out.send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::StageProgress {
                                        stage: 3,
                                        detail: start_msg.clone(),
                                        done: idx + 1,
                                        total: total_shots,
                                    },
                                ));
                                let _ = tx_out.send(CoreEvent::StudioEvent(
                                    quel_core::RenderEvent::ToolStarted {
                                        name: format!("capture:{}", shot.id),
                                        detail: start_msg,
                                    },
                                ));
                                let shot_t0 = std::time::Instant::now();
                                let (entries, warn) =
                                    quel_core::studio::capture::capture_shot_with_timeout(
                                        &shot, &abort, timeout,
                                    )
                                    .await;
                                let elapsed_ms = shot_t0.elapsed().as_millis() as u64;
                                if let Some(w) = warn {
                                    let skip_msg =
                                        format!("Shot {}/{} skipped: {w}", idx + 1, total_shots);
                                    let _ = tx_out.send(CoreEvent::VideoRenderProgress(skip_msg.clone()));
                                    let _ = tx_out.send(CoreEvent::StudioEvent(
                                        quel_core::RenderEvent::ToolFinished {
                                            name: format!("capture:{}", shot.id),
                                            detail: skip_msg,
                                            ok: false,
                                            elapsed_ms,
                                        },
                                    ));
                                } else {
                                    for entry in entries {
                                        let _ = quel_core::ShotManifest::upsert(&dir, entry);
                                    }
                                    let done_msg = format!(
                                        "Shot {}/{} done ({:.1}s)",
                                        idx + 1,
                                        total_shots,
                                        shot_t0.elapsed().as_secs_f32()
                                    );
                                    let _ = tx_out.send(CoreEvent::VideoRenderProgress(done_msg.clone()));
                                    let _ = tx_out.send(CoreEvent::StudioEvent(
                                        quel_core::RenderEvent::ToolFinished {
                                            name: format!("capture:{}", shot.id),
                                            detail: done_msg,
                                            ok: true,
                                            elapsed_ms,
                                        },
                                    ));
                                }
                            }
                            Some(dir)
                        } else {
                            shots_dir
                        };

                        let image_credentials = image_credentials_from_store(ks.as_ref()).await;
                        let tx_event = tx_out.clone();
                        let on_progress: quel_core::RenderEventCallback =
                            std::sync::Arc::new(move |ev| {
                                let _ = tx_event.send(CoreEvent::StudioEvent(ev));
                            });
                        let options = quel_core::RenderOptions {
                            project_dir,
                            out_dir: Some(out_dir),
                            embed_subtitles: true,
                            keep_frames: false,
                            image_credentials,
                            mode: Some(mode),
                            shots_dir: effective_shots_dir,
                            target_url: None,
                            capture_fps: None,
                            on_progress: Some(on_progress),
                            grain: blueprint_id == "documentary",
                            blueprint_id: Some(blueprint_id),
                            style_kit: None,
                            mascot_path: None,
                        };
                        let tx_progress = tx_out.clone();
                        let progress: quel_core::RenderProgress = std::sync::Arc::new(
                            move |_stage, detail| {
                                let _ = tx_progress
                                    .send(CoreEvent::VideoRenderProgress(detail));
                            },
                        );
                        match quel_core::render_storyboard_with_progress(
                            &storyboard,
                            options,
                            Some(progress),
                        )
                        .await
                        {
                            Ok(report) => {
                                let _ = tx_out.send(CoreEvent::VideoRenderFinished {
                                    ok: true,
                                    message: format!(
                                        "✓ {} video saved to {}",
                                        mode.label(),
                                        report.output_mp4
                                    ),
                                });
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::VideoRenderFinished {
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
                        let _ = tx_out.send(CoreEvent::CloudKeyStatuses(connected));
                        let native_keys = probe_native_keychain_keys(ks.as_ref()).await;
                        let _ = tx_out.send(CoreEvent::NativeKeysDetected(native_keys));
                    });
                }
                BackendDispatch::DetectWranglerAccountId => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        if let Some(acct_id) =
                            quel_core::detect_cloudflare_account_id_via_wrangler().await
                        {
                            let _ = tx_out.send(CoreEvent::WranglerAccountDetected(acct_id));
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
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageStarted {
                            stage: 1,
                            total: 4,
                            label: "Load brand kit".into(),
                        }));
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::ToolStarted {
                            name: "brand_kit".into(),
                            detail: "read .quel/media/brand_kit.json".into(),
                        }));
                        let brand_kit_path = project_dir.join(".quel/media/brand_kit.json");
                        let brand_ok = brand_kit_path.is_file();
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::ToolFinished {
                            name: "brand_kit".into(),
                            detail: if brand_ok { "loaded".into() } else { "using defaults".into() },
                            ok: true,
                            elapsed_ms: t1.elapsed().as_millis() as u64,
                        }));
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageCompleted {
                            stage: 1,
                            summary: if brand_ok { "brand kit loaded".into() } else { "default palette".into() },
                            elapsed_ms: t1.elapsed().as_millis() as u64,
                        }));

                        // Step 2: Validate prompt & cliché guard
                        let t2 = std::time::Instant::now();
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageStarted {
                            stage: 2,
                            total: 4,
                            label: "Validate prompt & cliché guard".into(),
                        }));
                        let cliche = quel_core::editorial_prompt_violation(&prompt);
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageCompleted {
                            stage: 2,
                            summary: cliche
                                .map(|c| format!("warn: {c}"))
                                .unwrap_or_else(|| "clean".into()),
                            elapsed_ms: t2.elapsed().as_millis() as u64,
                        }));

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
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageStarted {
                            stage: 3,
                            total: 4,
                            label: format!("Generate via {}", effective.label()),
                        }));
                        let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::ToolStarted {
                            name: "imagegen".into(),
                            detail: format!("{} · {}", effective.label(), prompt.chars().take(48).collect::<String>()),
                        }));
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
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::ToolFinished {
                                    name: "imagegen".into(),
                                    detail: format!("{} ({:.1} KiB)", res.model, res.bytes_written as f64 / 1024.0),
                                    ok: true,
                                    elapsed_ms: gen_ms,
                                }));
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageCompleted {
                                    stage: 3,
                                    summary: format!("{:.1} KiB", res.bytes_written as f64 / 1024.0),
                                    elapsed_ms: gen_ms,
                                }));
                                // Step 4: Save & inspect dimensions
                                let t4 = std::time::Instant::now();
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageStarted {
                                    stage: 4,
                                    total: 4,
                                    label: "Save & inspect dimensions".into(),
                                }));
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageCompleted {
                                    stage: 4,
                                    summary: res
                                        .path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("saved")
                                        .to_string(),
                                    elapsed_ms: t4.elapsed().as_millis() as u64,
                                }));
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
                                        Some(base) if !base.trim().is_empty() => format!("{base}\n{}", notes.join("\n")),
                                        _ => notes.join("\n"),
                                    });
                                }
                                let _ = tx_out.send(CoreEvent::ImageGenerated {
                                    turn_id,
                                    thread_id,
                                    path: res.path.to_string_lossy().to_string(),
                                    model: res.model,
                                    bytes: res.bytes_written,
                                    caption: res.caption,
                                });
                            }
                            Err(err) => {
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::ToolFinished {
                                    name: "imagegen".into(),
                                    detail: format!("{err:#}"),
                                    ok: false,
                                    elapsed_ms: gen_ms,
                                }));
                                let _ = tx_out.send(CoreEvent::StudioEvent(quel_core::RenderEvent::StageFailed {
                                    stage: 3,
                                    error: format!("{err:#}"),
                                }));
                                let _ = tx_out.send(CoreEvent::ImageError {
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
                        let (turn_tx, mut turn_rx) = mpsc::channel::<TurnEvent>(64);
                        let tid_stream = thread_id.clone();
                        let tx_stream = tx_out.clone();
                        let forwarder = tokio::spawn(async move {
                            while let Some(ev) = turn_rx.recv().await {
                                match ev {
                                    TurnEvent::Delta(d) => {
                                        let _ = tx_stream.send(CoreEvent::TurnDelta {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            delta: d,
                                        });
                                    }
                                    TurnEvent::Finished { full_text, model } => {
                                        let _ = tx_stream.send(CoreEvent::TurnFinished {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            full_text,
                                            model,
                                        });
                                    }
                                    TurnEvent::Cancelled { .. } => {
                                        let _ = tx_stream.send(CoreEvent::TurnCancelled {
                                            thread_id: tid_stream.clone(),
                                        });
                                    }
                                    TurnEvent::Error(e) => {
                                        let _ = tx_stream.send(CoreEvent::TurnFailed {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            error: e,
                                        });
                                    }
                                    TurnEvent::Spawned { pid } => {
                                        let _ = tx_stream.send(CoreEvent::TurnSpawned {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            pid,
                                        });
                                    }
                                    TurnEvent::Thinking(t) => {
                                        let _ = tx_stream.send(CoreEvent::ThinkingDelta {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            text: t,
                                        });
                                    }
                                    TurnEvent::ToolStarted { name, summary } => {
                                        let _ = tx_stream.send(CoreEvent::ToolStarted {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            name,
                                            summary,
                                        });
                                    }
                                    TurnEvent::ToolFinished { name, ok, summary } => {
                                        let _ = tx_stream.send(CoreEvent::ToolFinished {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            name,
                                            ok,
                                            summary,
                                        });
                                    }
                                    TurnEvent::WardenEgressBlocked { host } => {
                                        let _ = tx_stream.send(CoreEvent::WardenEgressBlocked {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            host,
                                        });
                                    }
                                    TurnEvent::AskQuestion(card) => {
                                        let _ = tx_stream.send(CoreEvent::AskQuestion {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            card,
                                        });
                                    }
                                    TurnEvent::SessionId(session_id) => {
                                        let _ = tx_stream.send(CoreEvent::SessionId {
                                            turn_id,
                                            thread_id: tid_stream.clone(),
                                            session_id,
                                        });
                                    }
                                }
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
                            let sandbox = CliSandbox::new(worktree, warden_policy)
                                .allow_unsandboxed(allow_unsandboxed)
                                .with_network_mode(sandbox_network_mode);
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
                                    let mut msg = format!("[{bot_handle}] `{runtime}` failed: {err}");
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
                            let _ = tx_out.send(CoreEvent::TurnFailed {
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
    let (term_tx, mut term_rx) = mpsc::unbounded_channel::<Event>();
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if term_tx.send(ev).is_err() {
                break;
            }
        }
    });

    // Initial render
    terminal.draw(|f| ui::render(f, &app))?;

    // 30 FPS streaming redraw throttle state (key/mouse/tool/finish events still redraw immediately)
    let mut stream_dirty = false;
    let mut next_stream_draw: Option<tokio::time::Instant> = None;

    // Strictly event-driven tokio::select! loop:
    // Sleeps at 0.0% CPU when idle; arms a 100ms spinner tick ONLY while a bot turn is actively running,
    // or a one-shot timer when a timed status toast (e.g. 2s "Copied to clipboard") is active.
    loop {
        let busy = app.is_busy();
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
                            if app.handle_mouse_drag(mouse.column, mouse.row) {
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
                                // Hide raw Director JSON deltas from main chat during planning.
                                let is_internal_plan = app
                                    .pending_video_plan
                                    .as_ref()
                                    .is_some_and(|p| p.thread_id == thread_id);
                                if !is_internal_plan {
                                    app.append_stream_delta_for_turn(turn_id, &thread_id, &delta);
                                }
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
                            let is_plan_turn = app
                                .pending_video_plan
                                .as_ref()
                                .is_some_and(|p| p.thread_id == thread_id);
                            let plan_reply = is_plan_turn.then(|| full_text.clone());
                            // Do NOT emit "Planning complete" until validation succeeds inside `on_video_plan_turn_finished`.
                            let visible_text = if is_plan_turn {
                                String::new()
                            } else {
                                full_text
                            };
                            app.finish_stream_turn_for_turn(turn_id, &thread_id, visible_text, &model);
                            if let Some(reply) = plan_reply {
                                app.on_video_plan_turn_finished(&thread_id, &reply);
                            }
                        }
                        CoreEvent::TurnCancelled { thread_id } => {
                            app.clear_pending_video_plan(&thread_id);
                            app.handle_turn_cancelled(&thread_id);
                        }
                        CoreEvent::TurnFailed { turn_id, thread_id, error } => {
                            if app.is_turn_active(turn_id) {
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
                                app.state.status_toast = Some(format!("Discovered {n} Tailscale Linux peer(s)"));
                            }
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
                        CoreEvent::PoolRssSampled(samples) => {
                            app.apply_pool_rss_samples(&samples);
                        }
                        CoreEvent::StatusToast(msg) => {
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
            _ = tokio::time::sleep(std::time::Duration::from_millis(100)), if busy => {
                app.advance_spinner();
                // ~1 Hz off-thread `/proc` RSS/PSS sampling, ONLY while a turn is running (no idle cost)
                if app.spinner_tick % 8 == 0 {
                    let pids = app.in_flight_pool_pids();
                    if !pids.is_empty() {
                        let tx_rss = core_tx.clone();
                        tokio::task::spawn_blocking(move || {
                            let samples: Vec<(String, f32)> = pids
                                .into_iter()
                                .filter_map(|(h, pid)| {
                                    quel_mux::process_tree_mem_mib(pid).map(|mib| (h, mib))
                                })
                                .collect();
                            if !samples.is_empty() {
                                let _ = tx_rss.send(CoreEvent::PoolRssSampled(samples));
                            }
                        });
                    }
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
    // Shut down any shared `opencode serve` daemons so zero orphan processes remain on exit.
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
        let (tx, mut rx) = mpsc::unbounded_channel();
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
}
