//! Core Unix-domain-socket NDJSON server wired directly to `quel-core`.

use crate::memory::sample_self_memory;
use crate::pin_http::{PinHttpInfo, start_pin_http_server};
use crate::protocol::{API_VERSION, Request, Response, StreamEvent};
use anyhow::{Context, Result};
use quel_core::{
    AGENT_LOGIN_SPECS, ApprovalItem, ApprovalStatus, Bot, CURATED_MCP_CATALOG, ChatMessage,
    KeychainSecretStore, OPENROUTER_KEYCHAIN_ALIAS, PkceChallenge, QuelMcpMux, QuelStore,
    SandboxNetworkMode, ScheduledJob, SecretStore, ThreadArtifact, build_delegation_handoff,
    build_openrouter_auth_url, companion::discover_quel_studio, extract_mentioned_bots,
    global_memory_governor, global_workspace_pool, list_workspace_warden_allow_hosts,
    load_custom_registry, load_sandbox_network_mode, persist_workspace_warden_allow_host,
    remove_workspace_warden_allow_host, save_sandbox_network_mode,
    sync_models_for_provider_report_with_secrets,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub socket_path: PathBuf,
    pub db_path: Option<PathBuf>,
    pub enable_pin_http: bool,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            socket_path: quel_core::daemon_client::default_daemon_socket_path(),
            db_path: None,
            enable_pin_http: false,
        }
    }
}

struct DaemonState {
    store: QuelStore,
    mcp_mux: QuelMcpMux,
    socket_path: PathBuf,
    active_runs: Mutex<HashMap<String, (String, CancellationToken)>>,
    pin_http: Option<PinHttpInfo>,
}

impl DaemonState {
    fn new(store: QuelStore, socket_path: PathBuf, pin_http: Option<PinHttpInfo>) -> Arc<Self> {
        let mcp_mux = QuelMcpMux::new();
        // Keep quel-studio strictly lazy (registered, never spawned on boot).
        mcp_mux.register_lazy_server("quel-studio");
        quel_core::companion::set_mux(mcp_mux.clone());
        Arc::new(Self {
            store,
            mcp_mux,
            socket_path,
            active_runs: Mutex::new(HashMap::new()),
            pin_http,
        })
    }
}

/// Run the headless `quel-daemon` server until `shutdown` is notified.
pub async fn run_daemon(config: DaemonConfig, shutdown: Arc<Notify>) -> Result<()> {
    let store = match &config.db_path {
        Some(path) => QuelStore::open(path)?,
        None => QuelStore::open_default()?,
    };

    if let Some(parent) = config.socket_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create socket dir {}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    if config.socket_path.exists() {
        let _ = std::fs::remove_file(&config.socket_path);
    }

    let listener = UnixListener::bind(&config.socket_path)
        .with_context(|| format!("failed to bind {}", config.socket_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&config.socket_path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("failed to chmod 0600 {}", config.socket_path.display()))?;
    }

    let (pin_info, pin_task) = if config.enable_pin_http {
        let (info, task) = start_pin_http_server(shutdown.clone()).await?;
        (Some(info), Some(task))
    } else {
        (None, None)
    };

    let state = DaemonState::new(store, config.socket_path.clone(), pin_info);

    loop {
        tokio::select! {
            _ = shutdown.notified() => break,
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let st = state.clone();
                        tokio::spawn(async move {
                            let _ = handle_client(stream, st).await;
                        });
                    }
                    Err(_) => break,
                }
            }
        }
    }

    let _ = std::fs::remove_file(&config.socket_path);
    if let Some(task) = pin_task {
        task.abort();
    }
    Ok(())
}

async fn handle_client(stream: UnixStream, state: Arc<DaemonState>) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut lines = BufReader::new(read_half).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Request = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                let resp = Response::err(Value::Null, "parse_error", err.to_string());
                write_json_line(&mut write_half, &resp).await?;
                continue;
            }
        };

        let resp = dispatch(&state, &mut write_half, req).await;
        write_json_line(&mut write_half, &resp).await?;
    }
    Ok(())
}

async fn write_json_line<T: serde::Serialize>(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    value: &T,
) -> Result<()> {
    let mut buf = serde_json::to_string(value)?;
    buf.push('\n');
    writer.write_all(buf.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

async fn dispatch(
    state: &Arc<DaemonState>,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    req: Request,
) -> Response {
    let id = req.id.clone();
    let params = &req.params;

    let result: Result<Value, (String, String)> = match req.method.as_str() {
        "daemon.ping" => Ok(json!({ "pong": true, "api_version": API_VERSION })),
        "daemon.status" => {
            let mem = sample_self_memory();
            let active_runs = state
                .active_runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len();
            let studio_bin = discover_quel_studio();
            let studio_spawned = state.mcp_mux.is_server_spawned("quel-studio");
            Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "api_version": API_VERSION,
                "mode": "daemon",
                "socket_path": state.socket_path.to_string_lossy(),
                "db_path": state.store.db_path().to_string_lossy(),
                "memory": mem,
                "active_runs": active_runs,
                "quel_studio": {
                    "installed": studio_bin.is_some(),
                    "path": studio_bin.map(|p| p.to_string_lossy().into_owned()),
                    "spawned": studio_spawned,
                    "lazy": true,
                },
                "pin_http": {
                    "enabled": state.pin_http.is_some(),
                    "addr": state.pin_http.as_ref().map(|p| p.addr.to_string()),
                },
            }))
        }

        // ── Store: Threads ──────────────────────────────────────────────────
        "threads.list" => {
            let project_path = str_param(params, "project_path").unwrap_or("");
            state
                .store
                .list_workspace_threads(project_path)
                .map(|threads| json!({ "threads": threads }))
                .map_err(store_err)
        }
        "threads.create" => {
            let project_path = str_param(params, "project_path").unwrap_or("");
            let bot = str_param(params, "default_bot_handle").unwrap_or("@lead");
            let title = str_param(params, "title");
            state
                .store
                .create_workspace_thread(project_path, bot, title)
                .map(|thread| json!({ "thread": thread }))
                .map_err(store_err)
        }
        "threads.rename" => {
            let Some(thread_id) = str_param(params, "thread_id") else {
                return Response::err(id, "invalid_params", "missing thread_id");
            };
            let Some(title) = str_param(params, "title") else {
                return Response::err(id, "invalid_params", "missing title");
            };
            state
                .store
                .rename_workspace_thread(thread_id, title)
                .map(|updated| json!({ "updated": updated }))
                .map_err(store_err)
        }
        "threads.ensure_default" => {
            let project_path = str_param(params, "project_path").unwrap_or("");
            let bot = str_param(params, "default_bot_handle").unwrap_or("@lead");
            state
                .store
                .ensure_default_workspace_thread(project_path, bot)
                .map(|thread| json!({ "thread": thread }))
                .map_err(store_err)
        }

        // ── Store: Messages ─────────────────────────────────────────────────
        "messages.list" => {
            let Some(thread_id) = str_param(params, "thread_id") else {
                return Response::err(id, "invalid_params", "missing thread_id");
            };
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
            state
                .store
                .list_messages(thread_id, limit)
                .map(|messages| {
                    let out: Vec<Value> = messages.iter().map(chat_message_to_json).collect();
                    json!({ "messages": out })
                })
                .map_err(store_err)
        }
        "messages.append" => {
            let Some(thread_id) = str_param(params, "thread_id") else {
                return Response::err(id, "invalid_params", "missing thread_id");
            };
            let kind = str_param(params, "kind").unwrap_or("direct");
            let sender = str_param(params, "sender").unwrap_or("You");
            let handle = str_param(params, "handle").unwrap_or("@you");
            let body = str_param(params, "body")
                .or_else(|| str_param(params, "content"))
                .unwrap_or("");
            let is_user = params
                .get("is_user")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let msg = ChatMessage {
                sender: sender.to_string(),
                handle: handle.to_string(),
                timestamp: chrono::Utc::now().format("%H:%M").to_string(),
                body: body.to_string(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user,
            };
            let sub_key = str_param(params, "submission_key");
            state
                .store
                .append_message(thread_id, kind, &msg, sub_key)
                .map(|_| json!({ "appended": true }))
                .map_err(store_err)
        }

        // ── Store: Artifacts ────────────────────────────────────────────────
        "artifacts.list" => {
            let Some(thread_id) = str_param(params, "thread_id") else {
                return Response::err(id, "invalid_params", "missing thread_id");
            };
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
            state
                .store
                .list_latest_thread_artifacts(thread_id, limit)
                .map(|artifacts| json!({ "artifacts": artifacts }))
                .map_err(store_err)
        }
        "artifacts.save" => match serde_json::from_value::<ThreadArtifact>(
            params
                .get("artifact")
                .cloned()
                .unwrap_or_else(|| params.clone()),
        ) {
            Ok(artifact) => state
                .store
                .save_thread_artifact(&artifact)
                .map(|_| json!({ "saved": true, "id": artifact.id }))
                .map_err(store_err),
            Err(e) => Err(("invalid_params".into(), format!("invalid artifact: {e}"))),
        },

        // ── Store: Board queue (scheduled jobs) ─────────────────────────────
        "board.list" => state
            .store
            .list_scheduled_jobs()
            .map(|jobs| json!({ "jobs": jobs }))
            .map_err(store_err),
        "board.upsert" => match serde_json::from_value::<ScheduledJob>(
            params.get("job").cloned().unwrap_or_else(|| params.clone()),
        ) {
            Ok(job) => state
                .store
                .upsert_scheduled_job(&job)
                .map(|_| json!({ "saved": true, "id": job.id }))
                .map_err(store_err),
            Err(e) => Err(("invalid_params".into(), format!("invalid job: {e}"))),
        },

        // ── Store: Bots & KV ────────────────────────────────────────────────
        "bots.list" => state
            .store
            .list_bots()
            .map(|bots| json!({ "bots": bots }))
            .map_err(store_err),
        "bots.save" => match serde_json::from_value::<Bot>(
            params.get("bot").cloned().unwrap_or_else(|| params.clone()),
        ) {
            Ok(bot) => {
                let yaml = str_param(params, "warden_yaml").unwrap_or("");
                state
                    .store
                    .save_bot(&bot, yaml)
                    .map(|bot_id| json!({ "id": bot_id }))
                    .map_err(store_err)
            }
            Err(e) => Err(("invalid_params".into(), format!("invalid bot: {e}"))),
        },
        "bots.delete" => {
            let Some(handle) = str_param(params, "handle") else {
                return Response::err(id, "invalid_params", "missing handle");
            };
            state
                .store
                .delete_bot(handle)
                .map(|deleted| json!({ "deleted": deleted }))
                .map_err(store_err)
        }
        "kv.get" => {
            let Some(key) = str_param(params, "key") else {
                return Response::err(id, "invalid_params", "missing key");
            };
            state
                .store
                .get_setting(key)
                .map(|value| json!({ "key": key, "value": value }))
                .map_err(store_err)
        }
        "kv.set" => {
            let Some(key) = str_param(params, "key") else {
                return Response::err(id, "invalid_params", "missing key");
            };
            let value = str_param(params, "value").unwrap_or("");
            state
                .store
                .set_setting(key, value)
                .map(|_| json!({ "saved": true }))
                .map_err(store_err)
        }

        // ── Orchestrator: send / cancel / split ─────────────────────────────
        "orchestrator.send" => {
            let Some(thread_id) = str_param(params, "thread_id") else {
                return Response::err(id, "invalid_params", "missing thread_id");
            };
            let prompt = str_param(params, "prompt").unwrap_or("").trim();
            if prompt.is_empty() {
                return Response::err(id, "invalid_params", "prompt must not be empty");
            }
            let author = str_param(params, "author").unwrap_or("you");
            let run_id = Uuid::new_v4().to_string();
            let cancel = CancellationToken::new();
            state
                .active_runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(run_id.clone(), (thread_id.to_string(), cancel.clone()));

            let user_msg = ChatMessage {
                sender: author.to_string(),
                handle: "@you".to_string(),
                timestamp: chrono::Utc::now().format("%H:%M").to_string(),
                body: prompt.to_string(),
                thinking: None,
                thinking_expanded: false,
                tool_calls: Vec::new(),
                duration_ms: None,
                ask_card: None,
                is_user: true,
            };
            let _ = state
                .store
                .append_message(thread_id, "direct", &user_msg, Some(&run_id));

            let _ = write_json_line(
                writer,
                &StreamEvent::new(
                    "turn.started",
                    Some(id.clone()),
                    json!({ "run_id": run_id, "thread_id": thread_id }),
                ),
            )
            .await;

            let bots = state.store.list_bots().unwrap_or_default();
            let mentioned = extract_mentioned_bots(prompt, &bots, None);
            let status_note = if cancel.is_cancelled() {
                "cancelled"
            } else {
                "queued"
            };

            let _ = write_json_line(
                writer,
                &StreamEvent::new(
                    "turn.finished",
                    Some(id.clone()),
                    json!({
                        "run_id": run_id,
                        "thread_id": thread_id,
                        "status": status_note,
                        "mentioned_bots": mentioned,
                    }),
                ),
            )
            .await;

            state
                .active_runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&run_id);

            Ok(json!({
                "run_id": run_id,
                "thread_id": thread_id,
                "status": status_note,
                "mentioned_bots": mentioned,
            }))
        }
        "orchestrator.cancel" => {
            let run_id = str_param(params, "run_id");
            let thread_id = str_param(params, "thread_id");
            let mut cancelled = 0usize;
            let guard = state.active_runs.lock().unwrap_or_else(|e| e.into_inner());
            for (rid, (tid, token)) in guard.iter() {
                if run_id == Some(rid.as_str()) || thread_id == Some(tid.as_str()) {
                    token.cancel();
                    cancelled += 1;
                }
            }
            drop(guard);
            Ok(json!({ "cancelled": cancelled }))
        }
        "orchestrator.split" => {
            let from = str_param(params, "from_handle").unwrap_or("@lead");
            let Some(to) = str_param(params, "to_handle") else {
                return Response::err(id, "invalid_params", "missing to_handle");
            };
            let brief = str_param(params, "task_brief").unwrap_or("");
            let prior_chain: Vec<String> = params
                .get("prior_chain")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            match state.store.list_bots() {
                Ok(bots) => match build_delegation_handoff(from, to, brief, &prior_chain, &bots) {
                    Ok(h) => Ok(json!({
                        "id": h.id,
                        "from_handle": h.from_handle,
                        "to_handle": h.to_handle,
                        "capsule_prompt": h.capsule_prompt,
                        "chain": h.chain,
                    })),
                    Err(e) => Err(("delegation_error".into(), e.to_string())),
                },
                Err(e) => Err(store_err(e)),
            }
        }

        // ── Runtime: pool, memory governor, custom registry, model sync ─────
        "runtime.status" => {
            let pool = global_workspace_pool();
            let gov = global_memory_governor();
            let mem = sample_self_memory();
            let stats: Vec<Value> = gov
                .reclaim_stats()
                .into_iter()
                .map(|(pid, freed_bytes, attempts)| {
                    json!({ "pid": pid, "freed_bytes": freed_bytes, "attempts": attempts })
                })
                .collect();
            Ok(json!({
                "daemon_memory": mem,
                "pool": {
                    "active_daemons": pool.active_daemon_count(),
                    "spawn_count": pool.spawn_count(),
                    "max_daemons": pool.max_daemons(),
                    "pids": pool.pids(),
                },
                "memory_governor": {
                    "reclaim_stats": stats,
                },
            }))
        }
        "runtime.reclaim" => {
            let gov = global_memory_governor();
            if let Some(pid) = params.get("pid").and_then(Value::as_u64) {
                let freed = gov.reclaim_pid(pid as u32);
                Ok(json!({ "pid": pid, "freed_bytes": freed }))
            } else {
                let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
                let events = gov.reap_once(now_ms);
                Ok(json!({ "reaped_count": events.len() }))
            }
        }
        "runtime.custom_registry" => {
            let reg = load_custom_registry();
            Ok(json!({
                "providers": reg.providers.iter().map(|p| json!({
                    "id": p.id,
                    "name": p.name,
                    "base_url": p.base_url,
                })).collect::<Vec<_>>(),
                "agents": reg.agents.iter().map(|a| json!({
                    "id": a.id,
                    "name": a.name,
                    "binary": a.binary,
                })).collect::<Vec<_>>(),
            }))
        }
        "runtime.sync_models" => {
            let Some(provider) = str_param(params, "provider") else {
                return Response::err(id, "invalid_params", "missing provider");
            };
            let secrets = KeychainSecretStore::new();
            let report =
                sync_models_for_provider_report_with_secrets(provider, Some(&secrets)).await;
            Ok(json!({
                "provider": provider,
                "models": report.models,
                "warning": report.warning,
            }))
        }

        // ── Security: fail-closed approvals & Warden policy ─────────────────
        "security.approvals.list" => state
            .store
            .list_approvals()
            .map(|items| {
                let out: Vec<Value> = items.iter().map(approval_item_to_json).collect();
                json!({ "approvals": out })
            })
            .map_err(store_err),
        "security.approvals.request" => {
            let src = params.get("approval").unwrap_or(params);
            let id_val = str_param(src, "id")
                .map(str::to_string)
                .unwrap_or_else(|| format!("APR-{}", &Uuid::new_v4().to_string()[..8]));
            // Fail-closed: newly requested approvals ALWAYS start Pending.
            let item = ApprovalItem {
                id: id_val.clone(),
                bot_handle: str_param(src, "bot_handle").unwrap_or("@bot").to_string(),
                kind: str_param(src, "kind").unwrap_or("command").to_string(),
                title: str_param(src, "title")
                    .unwrap_or("Approval required")
                    .to_string(),
                summary: str_param(src, "summary").unwrap_or("").to_string(),
                command_or_path: str_param(src, "command_or_path").unwrap_or("").to_string(),
                diff_lines: Vec::new(),
                warden_policy: Vec::new(),
                status: ApprovalStatus::Pending,
            };
            state
                .store
                .upsert_approval(&item)
                .map(|_| json!({ "saved": true, "id": id_val, "status": "pending" }))
                .map_err(store_err)
        }
        "security.approvals.decide" => {
            let Some(approval_id) = str_param(params, "approval_id") else {
                return Response::err(id, "invalid_params", "missing approval_id");
            };
            let Some(decision) = str_param(params, "status") else {
                return Response::err(id, "invalid_params", "missing status");
            };
            // Fail-closed: only explicit valid tokens are accepted.
            let status = match decision {
                "approved" => ApprovalStatus::Approved,
                "denied" | "rejected" => ApprovalStatus::Rejected,
                "pending" => ApprovalStatus::Pending,
                _ => {
                    return Response::err(
                        id,
                        "fail_closed",
                        format!("rejected invalid approval status `{decision}`"),
                    );
                }
            };
            state
                .store
                .decide_approval(approval_id, status)
                .map(|_| json!({ "updated": true, "approval_id": approval_id, "status": decision }))
                .map_err(store_err)
        }
        "security.sandbox_mode.get" => {
            let mode = load_sandbox_network_mode(&state.store);
            Ok(json!({ "mode": mode.as_str(), "label": mode.label() }))
        }
        "security.sandbox_mode.set" => {
            let Some(raw) = str_param(params, "mode") else {
                return Response::err(id, "invalid_params", "missing mode");
            };
            let Some(mode) = SandboxNetworkMode::from_str_loose(raw) else {
                return Response::err(
                    id,
                    "invalid_params",
                    format!("unknown sandbox mode `{raw}`"),
                );
            };
            save_sandbox_network_mode(&state.store, mode)
                .map(|_| json!({ "mode": mode.as_str(), "label": mode.label() }))
                .map_err(store_err)
        }
        "security.egress_hosts.list" => {
            let project = str_param(params, "project").unwrap_or("");
            let hosts = list_workspace_warden_allow_hosts(&state.store, project);
            Ok(json!({ "hosts": hosts }))
        }
        "security.egress_hosts.allow" => {
            let project = str_param(params, "project").unwrap_or("");
            let runtime = str_param(params, "runtime").unwrap_or("");
            let Some(host) = str_param(params, "host") else {
                return Response::err(id, "invalid_params", "missing host");
            };
            persist_workspace_warden_allow_host(&state.store, project, runtime, host)
                .map(|_| json!({ "allowed": host }))
                .map_err(store_err)
        }
        "security.egress_hosts.remove" => {
            let project = str_param(params, "project").unwrap_or("");
            let runtime = str_param(params, "runtime").unwrap_or("");
            let Some(host) = str_param(params, "host") else {
                return Response::err(id, "invalid_params", "missing host");
            };
            remove_workspace_warden_allow_host(&state.store, project, runtime, host)
                .map(|_| json!({ "removed": host }))
                .map_err(store_err)
        }

        // ── MCP Mux & lazy quel-studio ──────────────────────────────────────
        "mcp.catalog" => {
            let entries: Vec<Value> = CURATED_MCP_CATALOG
                .iter()
                .map(|e| {
                    json!({
                        "id": e.id,
                        "name": e.name,
                        "namespace": e.namespace,
                        "category": e.category.label(),
                        "transport": e.transport,
                        "description": e.description,
                        "est_tools": e.est_tools,
                        "requires_secret": e.requires_secret,
                    })
                })
                .collect();
            Ok(json!({ "catalog": entries }))
        }
        "mcp.enabled" => state
            .store
            .list_enabled_mcp_ids()
            .map(|ids| json!({ "enabled": ids }))
            .map_err(store_err),
        "mcp.toggle" => {
            let Some(server_id) = str_param(params, "id") else {
                return Response::err(id, "invalid_params", "missing id");
            };
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let name = str_param(params, "name").unwrap_or(server_id);
            let transport = str_param(params, "transport").unwrap_or("stdio");
            let command_or_url = str_param(params, "command_or_url").unwrap_or("");
            if enabled {
                state.mcp_mux.register_lazy_server(server_id);
            }
            state
                .store
                .upsert_mcp_server(server_id, name, transport, command_or_url, None, enabled)
                .map(|_| json!({ "id": server_id, "enabled": enabled, "lazy": true }))
                .map_err(store_err)
        }
        "mcp.studio.status" => {
            let bin = discover_quel_studio();
            let spawned = state.mcp_mux.is_server_spawned("quel-studio");
            let enabled = state
                .store
                .list_enabled_mcp_ids()
                .map(|ids| ids.iter().any(|s| s == "quel-studio"))
                .unwrap_or(false);
            Ok(json!({
                "installed": bin.is_some(),
                "path": bin.map(|p| p.to_string_lossy().into_owned()),
                "enabled": enabled,
                "spawned": spawned,
                "lazy": true,
            }))
        }
        "mcp.studio.toggle" => {
            let enabled = params
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if enabled {
                state.mcp_mux.register_lazy_server("quel-studio");
            }
            let cmd = discover_quel_studio()
                .map(|p| format!("{} mcp", p.display()))
                .unwrap_or_else(|| "quel-studio mcp".into());
            state
                .store
                .upsert_mcp_server(
                    "quel-studio",
                    "Quel Studio (lazy MCP)",
                    "stdio",
                    &cmd,
                    None,
                    enabled,
                )
                .map(|_| {
                    json!({
                        "id": "quel-studio",
                        "enabled": enabled,
                        "spawned": state.mcp_mux.is_server_spawned("quel-studio"),
                        "lazy": true,
                    })
                })
                .map_err(store_err)
        }

        // ── Auth: OpenRouter PKCE & agent login specs (no raw secrets!) ─────
        "auth.status" => {
            let secrets = KeychainSecretStore::new();
            let openrouter_connected = secrets
                .get(OPENROUTER_KEYCHAIN_ALIAS)
                .await
                .ok()
                .flatten()
                .is_some();
            let agents: Vec<Value> = AGENT_LOGIN_SPECS
                .iter()
                .map(|spec| {
                    json!({
                        "id": spec.agent,
                        "label": spec.label,
                        "program": spec.program,
                        "args": spec.args,
                    })
                })
                .collect();
            Ok(json!({
                "openrouter_connected": openrouter_connected,
                "agents": agents,
            }))
        }
        "auth.openrouter.start_url" => {
            let port = params
                .get("callback_port")
                .and_then(Value::as_u64)
                .unwrap_or(3000) as u16;
            let state_token = str_param(params, "state")
                .map(str::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let pkce = PkceChallenge::generate();
            let url = build_openrouter_auth_url(port, &pkce.challenge, &state_token);
            Ok(json!({
                "auth_url": url,
                "state": state_token,
            }))
        }

        other => Err((
            "method_not_found".into(),
            format!("unknown method `{other}`"),
        )),
    };

    match result {
        Ok(val) => Response::ok(id, val),
        Err((code, msg)) => Response::err(id, code, msg),
    }
}

fn str_param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn store_err(e: anyhow::Error) -> (String, String) {
    ("internal_error".into(), e.to_string())
}

fn chat_message_to_json(m: &ChatMessage) -> Value {
    json!({
        "sender": m.sender,
        "handle": m.handle,
        "timestamp": m.timestamp,
        "body": m.body,
        "thinking": m.thinking,
        "tool_calls": m.tool_calls,
        "duration_ms": m.duration_ms,
        "is_user": m.is_user,
    })
}

fn approval_item_to_json(a: &ApprovalItem) -> Value {
    let status = match a.status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Rejected => "rejected",
    };
    json!({
        "id": a.id,
        "bot_handle": a.bot_handle,
        "kind": a.kind,
        "title": a.title,
        "summary": a.summary,
        "command_or_path": a.command_or_path,
        "diff_lines": a.diff_lines,
        "warden_policy": a.warden_policy,
        "status": status,
    })
}

/// Helper to construct a temporary socket path inside a test dir.
pub fn test_socket_path(dir: &Path) -> PathBuf {
    dir.join("daemon.sock")
}
