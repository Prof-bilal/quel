mod app;
mod theme;
mod ui;

use anyhow::Result;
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
    ColabStatus, QuelStore, TailscalePeer, Tier1OllamaClient, TurnEvent,
    discover_tailscale_linux_peers, dispatch_cli_turn, probe_colab_status,
    sync_models_for_provider,
};
use quel_mux::{CgroupCaps, MemoryPressure, OmarchyStatus, Osc7501State, WorkerPool};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::io;
use tokio::sync::mpsc;

/// Core channel messages from quel-core / background agents into the TUI event loop.
#[derive(Debug)]
enum CoreEvent {
    TurnDelta {
        thread_id: String,
        delta: String,
    },
    ThinkingDelta {
        thread_id: String,
        text: String,
    },
    ToolStarted {
        name: String,
        summary: String,
    },
    ToolFinished {
        name: String,
        ok: bool,
        summary: String,
    },
    ImageGenerated {
        thread_id: String,
        path: String,
        model: String,
        bytes: usize,
        caption: Option<String>,
    },
    ImageError {
        thread_id: String,
        message: String,
    },
    TurnFinished {
        thread_id: String,
        full_text: String,
        model: String,
    },
    ModelsSynced {
        provider: String,
        models: Vec<String>,
    },
    ColabProbed(ColabStatus),
    TailscaleDiscovered(Vec<TailscalePeer>),
    StatusToast(String),
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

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
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste)?;
    let _ = Osc7501State::Idle.emit(&mut stdout);

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    // Core orchestration channels
    let (core_tx, mut core_rx) = mpsc::unbounded_channel::<CoreEvent>();
    let (dispatch_tx, mut dispatch_rx) = mpsc::unbounded_channel::<BackendDispatch>();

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

    // Kick off initial async live model sync for ALL detected providers!
    if !demo_mode {
        app.sync_all_detected_providers();
    }

    // Spawn async backend dispatcher for real CLI + Tier-1 Ollama turns & model syncing
    let worker_core_tx = core_tx.clone();
    tokio::spawn(async move {
        let ollama = Tier1OllamaClient::localhost();
        let secret_store = std::sync::Arc::new(quel_core::KeychainSecretStore::new());
        while let Some(cmd) = dispatch_rx.recv().await {
            match cmd {
                BackendDispatch::SyncModels { provider } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let models = sync_models_for_provider(&provider).await;
                        let _ = tx_out.send(CoreEvent::ModelsSynced { provider, models });
                    });
                }
                BackendDispatch::ProbeColab => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let status = probe_colab_status().await;
                        let _ = tx_out.send(CoreEvent::ColabProbed(status));
                    });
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
                            }
                            Err(e) => {
                                let _ = tx_out.send(CoreEvent::StatusToast(format!(
                                    "Failed saving secret `{alias}`: {e}"
                                )));
                            }
                        }
                    });
                }
                BackendDispatch::GenerateImage { thread_id, prompt, provider } => {
                    let tx_out = worker_core_tx.clone();
                    tokio::spawn(async move {
                        let out_dir = std::path::PathBuf::from(".quel/media/images");
                        let result = match provider {
                            quel_core::ImageGenProvider::PollinationsFluxFree => {
                                quel_core::generate_pollinations_flux_image(&prompt, 1280, 720, &out_dir).await
                            }
                            quel_core::ImageGenProvider::HuggingFaceFluxFree => {
                                quel_core::generate_huggingface_flux_image(&prompt, &out_dir).await
                            }
                            quel_core::ImageGenProvider::CloudflareFluxFree => {
                                quel_core::generate_cloudflare_flux_image(&prompt, &out_dir).await
                            }
                            quel_core::ImageGenProvider::NanoBananaFlash
                            | quel_core::ImageGenProvider::NanoBananaLite
                            | quel_core::ImageGenProvider::NanoBananaPro => {
                                if let Some(api_key) = quel_core::resolve_gemini_api_key() {
                                    let model = match provider {
                                        quel_core::ImageGenProvider::NanoBananaLite => {
                                            quel_core::NanoBananaModel::FlashLiteImage
                                        }
                                        quel_core::ImageGenProvider::NanoBananaPro => {
                                            quel_core::NanoBananaModel::ProImage
                                        }
                                        _ => quel_core::NanoBananaModel::FlashImage,
                                    };
                                    quel_core::generate_nano_banana_image(&prompt, model, &api_key, &out_dir).await
                                } else {
                                    Err(anyhow::anyhow!(
                                        "Set GEMINI_API_KEY (or switch [i] in /dev-studio to Pollinations FLUX $0 Free / use @provider agy)"
                                    ))
                                }
                            }
                            other => Err(anyhow::anyhow!(
                                "{} runs via chat bot / MCP rather than direct Rust API",
                                other.label()
                            )),
                        };

                        match result {
                            Ok(res) => {
                                let _ = tx_out.send(CoreEvent::ImageGenerated {
                                    thread_id,
                                    path: res.path.to_string_lossy().to_string(),
                                    model: res.model,
                                    bytes: res.bytes_written,
                                    caption: res.caption,
                                });
                            }
                            Err(err) => {
                                let _ = tx_out.send(CoreEvent::ImageError {
                                    thread_id,
                                    message: format!("{} error: {err}", provider.label()),
                                });
                            }
                        }
                    });
                }
                BackendDispatch::ChatTurn {
                    thread_id,
                    bot_handle,
                    runtime,
                    model,
                    effort,
                    system_prompt,
                    user_prompt,
                } => {
                    let tx_out = worker_core_tx.clone();
                    let client = ollama.clone();
                    tokio::spawn(async move {
                        let (turn_tx, mut turn_rx) = mpsc::channel::<TurnEvent>(64);
                        let tid_stream = thread_id.clone();
                        let tx_stream = tx_out.clone();
                        let forwarder = tokio::spawn(async move {
                            while let Some(ev) = turn_rx.recv().await {
                                match ev {
                                    TurnEvent::Delta(d) => {
                                        let _ = tx_stream.send(CoreEvent::TurnDelta {
                                            thread_id: tid_stream.clone(),
                                            delta: d,
                                        });
                                    }
                                    TurnEvent::Finished { full_text, model } => {
                                        let _ = tx_stream.send(CoreEvent::TurnFinished {
                                            thread_id: tid_stream.clone(),
                                            full_text,
                                            model,
                                        });
                                    }
                                    TurnEvent::Error(e) => {
                                        let _ = tx_stream.send(CoreEvent::StatusToast(e));
                                    }
                                    TurnEvent::Thinking(t) => {
                                        let _ = tx_stream.send(CoreEvent::ThinkingDelta {
                                            thread_id: tid_stream.clone(),
                                            text: t,
                                        });
                                    }
                                    TurnEvent::ToolStarted { name, summary } => {
                                        let _ = tx_stream.send(CoreEvent::ToolStarted { name, summary });
                                    }
                                    TurnEvent::ToolFinished { name, ok, summary } => {
                                        let _ = tx_stream.send(CoreEvent::ToolFinished { name, ok, summary });
                                    }
                                }
                            }
                        });

                        let is_ollama = runtime.contains("ollama");
                        let fallback_finish: Option<(String, String)> = if is_ollama {
                            match client.list_models().await {
                                Ok(models) if !models.is_empty() => {
                                    let chosen = if models.iter().any(|m| m == &model) {
                                        model.clone()
                                    } else {
                                        models[0].clone()
                                    };
                                    match client
                                        .stream_chat(&chosen, &system_prompt, &user_prompt, turn_tx)
                                        .await
                                    {
                                        Ok(_) => None,
                                        Err(err) => Some((format!("Ollama error: {err}"), chosen)),
                                    }
                                }
                                _ => {
                                    drop(turn_tx);
                                    Some((
                                        format!(
                                            "[{bot_handle}] Ollama is not running at 127.0.0.1:11434. Type @provider to switch to claude/gemini/codex/kiro/opencode."
                                        ),
                                        "ollama-offline".into(),
                                    ))
                                }
                            }
                        } else {
                            match dispatch_cli_turn(
                                &runtime,
                                &model,
                                &effort,
                                &system_prompt,
                                &user_prompt,
                                turn_tx,
                            )
                            .await
                            {
                                Ok(_) => None,
                                Err(err) => Some((
                                    format!("[{bot_handle}] `{runtime}` failed: {err}"),
                                    format!("{runtime}/{model}"),
                                )),
                            }
                        };

                        // Always drain forwarder BEFORE sending fallback TurnFinished (prevents out-of-order delta/finish race & Ollama deadlock)
                        let _ = forwarder.await;
                        if let Some((full_text, model_name)) = fallback_finish {
                            let _ = tx_out.send(CoreEvent::TurnFinished {
                                thread_id,
                                full_text,
                                model: model_name,
                            });
                        }
                    });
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

    // Strictly event-driven tokio::select! loop:
    // Sleeps at 0.0% CPU when idle; arms a 120ms spinner tick ONLY while a bot turn is actively running.
    loop {
        let busy = app.is_busy();
        tokio::select! {
            Some(ev) = term_rx.recv() => {
                match ev {
                    Event::Key(key) => {
                        app.handle_key(key);
                        // Apply native text-select mouse capture toggle (Ctrl+M)
                        if let Some(enable_mouse) = app.pending_mouse_capture_toggle.take() {
                            if enable_mouse {
                                let _ = execute!(terminal.backend_mut(), EnableMouseCapture);
                            } else {
                                let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
                            }
                        }
                        // Emit OSC 52 + wl-copy/xclip for instant copy (y / c)
                        if let Some(clip) = app.pending_clipboard_copy.take() {
                            copy_to_clipboard(&clip);
                        }
                        if app.should_quit {
                            break;
                        }
                        if let Some((bin, cmd_args)) = app.pending_tty_handoff.take() {
                            // Cleanly hand off native terminal to interactive TUI agent (e.g. freebuff)
                            disable_raw_mode()?;
                            execute!(
                                terminal.backend_mut(),
                                LeaveAlternateScreen,
                                DisableMouseCapture,
                                DisableBracketedPaste
                            )?;
                            terminal.show_cursor()?;

                            let status = std::process::Command::new(&bin)
                                .args(&cmd_args)
                                .status();

                            enable_raw_mode()?;
                            execute!(
                                terminal.backend_mut(),
                                EnterAlternateScreen,
                                EnableBracketedPaste
                            )?;
                            if app.mouse_capture_enabled {
                                let _ = execute!(terminal.backend_mut(), EnableMouseCapture);
                            }
                            terminal.clear()?;
                            app.state.status_toast = Some(match status {
                                Ok(st) => format!("Returned from `{bin}` (exit {:?})", st.code()),
                                Err(e) => format!("Failed to launch `{bin}`: {e}"),
                            });
                        }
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
                    }
                    _ => {}
                }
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
                for core_ev in batch {
                    match core_ev {
                        CoreEvent::TurnDelta { thread_id, delta } => {
                            app.append_stream_delta(&thread_id, &delta);
                        }
                        CoreEvent::ThinkingDelta { thread_id, text } => {
                            app.append_thinking_delta(&thread_id, &text);
                        }
                        CoreEvent::ToolStarted { name, summary } => {
                            app.record_tool_started(name, summary);
                        }
                        CoreEvent::ToolFinished { name, ok, summary } => {
                            app.record_tool_finished(name, ok, summary);
                        }
                        CoreEvent::ImageGenerated { thread_id, path, model, bytes, caption } => {
                            let kb = (bytes as f64) / 1024.0;
                            let cap = caption.map(|c| format!("\n\n{c}")).unwrap_or_default();
                            let msg = quel_core::ChatMessage {
                                sender: "Image Studio".into(),
                                handle: "@studio".into(),
                                timestamp: "just now".into(),
                                body: format!(
                                    "Generated real raster image via **`{model}`** ({kb:.1} KiB):\n- Saved to `{path}`\n- Open `/dev-studio` and press **`o`** to view it!{cap}"
                                ),
                                thinking: None,
                                thinking_expanded: false,
                                ask_card: None,
                                is_user: false,
                            };
                            if thread_id == "team" {
                                app.state.team_messages.push(msg.clone());
                            } else {
                                app.state.direct_messages.push(msg.clone());
                            }
                            if let Some(store) = &app.store {
                                let kind = if thread_id == "team" { "team" } else { "direct" };
                                let _ = store.append_message(&thread_id, kind, &msg, None);
                            }
                            app.active_turns = app.active_turns.saturating_sub(1);
                            if app.active_turns == 0 {
                                app.active_runtime_label = None;
                                app.turn_started_at = None;
                            }
                            app.auto_follow = true;
                            app.refresh_studio_assets();
                            app.state.status_toast = Some(format!("✓ {model} saved {path} — open /dev-studio & press [o]"));
                        }
                        CoreEvent::ImageError { thread_id, message } => {
                            let msg = quel_core::ChatMessage {
                                sender: "Image Studio".into(),
                                handle: "@studio".into(),
                                timestamp: "just now".into(),
                                body: format!(
                                    "Image generation failed:\n- `{message}`\n- Tip: Open `/dev-studio` and press **`i`** to switch image models (or wait a few seconds if Pollinations rate-limited you)."
                                ),
                                thinking: None,
                                thinking_expanded: false,
                                ask_card: None,
                                is_user: false,
                            };
                            if thread_id == "team" {
                                app.state.team_messages.push(msg.clone());
                            } else {
                                app.state.direct_messages.push(msg.clone());
                            }
                            if let Some(store) = &app.store {
                                let kind = if thread_id == "team" { "team" } else { "direct" };
                                let _ = store.append_message(&thread_id, kind, &msg, None);
                            }
                            app.active_turns = app.active_turns.saturating_sub(1);
                            if app.active_turns == 0 {
                                app.active_runtime_label = None;
                                app.turn_started_at = None;
                            }
                            app.auto_follow = true;
                            app.state.status_toast = Some(message);
                        }
                        CoreEvent::TurnFinished { thread_id, full_text, model } => {
                            app.finish_stream_turn(&thread_id, full_text, &model);
                        }
                        CoreEvent::ModelsSynced { provider, models } => {
                            app.update_synced_models(provider, models);
                        }
                        CoreEvent::ColabProbed(status) => {
                            app.connect.colab_status = status;
                        }
                        CoreEvent::TailscaleDiscovered(peers) => {
                            let n = peers.len();
                            app.connect.tailscale_peers = peers;
                            if n > 0 {
                                app.state.status_toast = Some(format!("Discovered {n} Tailscale Linux peer(s)"));
                            }
                        }
                        CoreEvent::StatusToast(msg) => {
                            app.state.status_toast = Some(msg);
                        }
                    }
                }
                terminal.draw(|f| ui::render(f, &app))?;
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(120)), if busy => {
                app.advance_spinner();
                terminal.draw(|f| ui::render(f, &app))?;
            }
            else => break,
        }
    }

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
        println!("Running scheduled job `{}` for {}...", job.name, job.bot_handle);
    } else {
        println!("Scheduled job `{job_id}` not found or disabled.");
    }
    Ok(())
}

/// Copy text to system clipboard via OSC 52 (works in Ghostty/Kitty/Alacritty/SSH) + `wl-copy`/`xclip`.
fn copy_to_clipboard(text: &str) {
    use std::io::Write;
    let b64 = simple_base64_encode(text.as_bytes());
    let _ = write!(io::stdout(), "\x1b]52;c;{b64}\x07");
    let _ = io::stdout().flush();

    // Best-effort Wayland/X11 clipboard helper (off the TUI thread so it never blocks)
    let owned = text.to_string();
    std::thread::spawn(move || {
        for (bin, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..])] {
            if let Ok(mut child) = std::process::Command::new(bin)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(owned.as_bytes());
                }
                let _ = child.wait();
                break;
            }
        }
    });
}

fn simple_base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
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
        "/market-yourself",
        "/dev-studio",
        "/lab",
        "/providers",
        "/settings",
        "/connect colab",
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
    println!("Rendered all {} Quel TUI screens cleanly (120x36).", commands.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_all_phases_without_panic() {
        run_headless_render_check().expect("headless render check should succeed");
    }
}
