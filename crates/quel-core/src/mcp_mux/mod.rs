pub mod catalog;
pub mod native;
pub mod summarizer;

pub use catalog::{
    CURATED_MCP_CATALOG, McpAuthKind, McpCatalogCategory, McpCatalogEntry, McpRuntimeTier,
    RECOMMENDED_MAX_ACTIVE_MCPS, catalog_entry_to_plugin, check_mcp_bloat_warning,
    filter_mcp_catalog, find_mcp_catalog_entry,
};
pub use native::{NATIVE_RUST_MCP_IDS, is_native_rust_mcp, native_builtin_capabilities};
pub use summarizer::{
    McpBrand, McpCollectedCard, detect_mcp_server_from_tool_name,
    extract_mcp_cards_from_tool_calls, mcp_brand_for, summarize_mcp_result,
};

use crate::models::Bot;
use crate::runtime::{ToolGuardDecision, guard_tool_call_for_bot};
use crate::security::is_valid_egress_host;
use crate::store::{CachedMcpTool, QuelStore};
use crate::traits::SecretStore;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex as AsyncMutex, OnceCell};

/// Compact capability metadata (~25-40 tokens per entry) matching `Prof-bilal/aisskills`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityMeta {
    pub id: String,
    pub kind: String, // "skill" | "mcp_tool"
    pub summary: String,
    pub sha256: Option<String>,
    pub content: Option<String>,
    pub server_id: Option<String>,
    /// Cached JSON Schema for `describe_tool` (0 subprocess spawns to inspect arguments).
    #[serde(default)]
    pub input_schema: Option<Value>,
}

/// Default warm-freeze threshold for idle stdio MCP servers (45s -> `SIGSTOP` / `cgroup.freeze`).
pub const DEFAULT_MCP_FREEZE_TTL_SECS: u64 = 45;
/// Default idle TTL for lazily spawned MCP servers (120s -> kill/reap to 0 MiB; `0` disables).
pub const DEFAULT_MCP_IDLE_TTL_SECS: u64 = 120;
/// Env var carrying the per-bot bearer token for `quel mcp-bridge --bot <handle>`.
pub const MCP_AUTH_TOKEN_ENV: &str = "QUEL_MCP_AUTH_TOKEN";

#[derive(Debug, Clone)]
pub struct McpServerProcessState {
    pub server_id: String,
    pub pid: Option<u32>,
    pub spawned: bool,
    pub frozen: bool,
    pub last_used: std::time::Instant,
    pub transport: String,
    pub command_or_url: String,
    pub secret_alias: String,
}

/// Shared single upstream stdio child process coalesced across all 15 agents via `OnceCell`.
struct SharedStdioUpstream {
    pid: u32,
    stdin: tokio::process::ChildStdin,
    stdout_lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    next_id: u64,
    _child: tokio::process::Child,
}

/// Shared Unix-socket MCP & `aisskills` 5-tool Progressive-Disclosure Multiplexer:
/// 1. `discover_capabilities`
/// 2. `load_skill` (SHA-256 verified)
/// 3. `search_tools` (names + 1-line summaries, 0 spawns)
/// 4. `describe_tool` (full cached JSON Schema for ONE tool, 0 spawns)
/// 5. `call_capability` (default-deny per-bot allowlist + Tier-0 Rust / Tier-1 HTTP / Tier-2 Lazy Stdio)
type StdioUpstreamMap =
    Arc<RwLock<HashMap<String, Arc<OnceCell<Arc<AsyncMutex<SharedStdioUpstream>>>>>>>;

#[derive(Clone)]
pub struct QuelMcpMux {
    catalog: Arc<RwLock<Vec<CapabilityMeta>>>,
    bot_allowlist: Arc<RwLock<HashMap<String, Vec<String>>>>,
    /// Per-bot transport bearer tokens (`token -> bot_handle`) preventing cross-bot impersonation (N3).
    bot_tokens: Arc<RwLock<HashMap<String, String>>>,
    /// Registered bot manifests used to enforce `guard_tool_call_for_bot` inside `handle_rpc` (N3).
    registered_bots: Arc<RwLock<HashMap<String, Bot>>>,
    servers: Arc<RwLock<HashMap<String, McpServerProcessState>>>,
    /// Coalesced lazy stdio upstream handles keyed by `server_id` (max 1 process per MCP across 15 agents).
    stdio_upstreams: StdioUpstreamMap,
    store: Arc<RwLock<Option<QuelStore>>>,
    secrets: Arc<RwLock<Option<Arc<dyn SecretStore>>>>,
    worktree_root: Arc<RwLock<PathBuf>>,
    native_state: Arc<native::NativeMcpState>,
}

impl Default for QuelMcpMux {
    fn default() -> Self {
        Self::new()
    }
}

impl QuelMcpMux {
    pub fn new() -> Self {
        Self {
            catalog: Arc::new(RwLock::new(Vec::new())),
            bot_allowlist: Arc::new(RwLock::new(HashMap::new())),
            bot_tokens: Arc::new(RwLock::new(HashMap::new())),
            registered_bots: Arc::new(RwLock::new(HashMap::new())),
            servers: Arc::new(RwLock::new(HashMap::new())),
            stdio_upstreams: Arc::new(RwLock::new(HashMap::new())),
            store: Arc::new(RwLock::new(None)),
            secrets: Arc::new(RwLock::new(None)),
            worktree_root: Arc::new(RwLock::new(
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            )),
            native_state: Arc::new(native::NativeMcpState::new()),
        }
    }

    /// Attach SQLite store + OS keychain `SecretStore` + active worktree root and hydrate
    /// Tier-0 native Rust capabilities, cached `mcp_tool_catalog` schemas, and enabled servers
    /// lazily (0 subprocess spawns on startup!).
    pub fn attach_runtime(
        &self,
        store: QuelStore,
        secrets: Arc<dyn SecretStore>,
        worktree_root: PathBuf,
    ) {
        *self.store.write().unwrap_or_else(|e| e.into_inner()) = Some(store.clone());
        *self.secrets.write().unwrap_or_else(|e| e.into_inner()) = Some(secrets);
        *self
            .worktree_root
            .write()
            .unwrap_or_else(|e| e.into_inner()) = worktree_root;
        self.native_state.invalidate_outline_cache();
        self.hydrate_from_store(&store);
    }

    /// Update the active worktree root used by Tier-0 native Rust `filesystem`, `git`, and `repo-spine`.
    pub fn set_worktree_root(&self, root: PathBuf) {
        *self
            .worktree_root
            .write()
            .unwrap_or_else(|e| e.into_inner()) = root;
        self.native_state.invalidate_outline_cache();
    }

    /// Hot-reload capabilities from `QuelStore` (`mcp_tool_catalog` + native Rust built-ins)
    /// with zero subprocess spawns.
    pub fn hydrate_from_store(&self, store: &QuelStore) {
        // 1. Register the 6 Tier-0 native Rust built-in MCP servers & tools (0 MiB).
        for id in NATIVE_RUST_MCP_IDS {
            self.register_lazy_server_config(id, "native_rust", &format!("builtin://{id}"), "");
        }
        let mut catalog = self.catalog.write().unwrap_or_else(|e| e.into_inner());
        for cap in native_builtin_capabilities() {
            if !catalog.iter().any(|c| c.id == cap.id) {
                catalog.push(cap);
            }
        }
        // 2. Hydrate cached tool schemas from SQLite `mcp_tool_catalog` (0 spawns!).
        if let Ok(cached) = store.load_mcp_tool_catalog(None) {
            for row in cached {
                let schema = serde_json::from_str::<Value>(&row.input_schema_json).ok();
                if let Some(existing) = catalog.iter_mut().find(|c| c.id == row.tool_name) {
                    existing.summary = row.summary;
                    existing.server_id = Some(row.server_id);
                    existing.input_schema = schema;
                } else {
                    catalog.push(CapabilityMeta {
                        id: row.tool_name,
                        kind: "mcp_tool".into(),
                        summary: row.summary,
                        sha256: None,
                        content: None,
                        server_id: Some(row.server_id),
                        input_schema: schema,
                    });
                }
            }
        }
        drop(catalog);
        // 3. Register persisted enabled MCP servers lazily from catalog metadata.
        if let Ok(enabled_ids) = store.list_enabled_mcp_ids() {
            for id in enabled_ids {
                if let Some(entry) = find_mcp_catalog_entry(&id) {
                    let alias = if entry.secret_env_hint.is_empty() {
                        format!("mcp_oauth_{}", entry.id)
                    } else {
                        format!("mcp_{}", entry.id)
                    };
                    self.register_lazy_server_config(
                        entry.id,
                        entry.transport,
                        entry.command_or_url,
                        &alias,
                    );
                }
            }
        }
    }

    /// Persist a batch of discovered `tools/list` schemas into SQLite `mcp_tool_catalog`
    /// and hot-load them into RAM immediately.
    pub fn cache_server_tools(&self, server_id: &str, tools: &[CachedMcpTool]) {
        if let Some(st) = self
            .store
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = st.upsert_mcp_tool_catalog(tools);
        }
        let mut catalog = self.catalog.write().unwrap_or_else(|e| e.into_inner());
        catalog.retain(|c| c.server_id.as_deref() != Some(server_id));
        for row in tools {
            catalog.push(CapabilityMeta {
                id: row.tool_name.clone(),
                kind: "mcp_tool".into(),
                summary: row.summary.clone(),
                sha256: None,
                content: None,
                server_id: Some(server_id.to_string()),
                input_schema: serde_json::from_str::<Value>(&row.input_schema_json).ok(),
            });
        }
    }

    /// Issue a per-bot secret bearer token and register the bot's least-privilege policy.
    /// Pass this token only in that bot's Warden `allow_env` so sibling bots cannot impersonate it.
    pub fn issue_bot_token(&self, bot: &Bot) -> String {
        let token = format!(
            "qmcp_{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        self.bot_tokens
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(token.clone(), bot.handle.clone());
        self.registered_bots
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(bot.handle.clone(), bot.clone());
        token
    }

    /// Register a bot's least-privilege policy so `handle_rpc` enforces `guard_tool_call_for_bot`.
    pub fn register_bot_policy(&self, bot: &Bot) {
        self.registered_bots
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(bot.handle.clone(), bot.clone());
    }

    /// Resolve a bearer token to its authenticated bot handle.
    pub fn authenticate_token(&self, token: &str) -> Option<String> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.bot_tokens
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(trimmed)
            .cloned()
    }

    /// Register an MCP server lazily (does NOT spawn on startup; spawns on first tool call).
    pub fn register_lazy_server(&self, server_id: impl Into<String>) {
        let id = server_id.into();
        let (tr, cmd, hint) = find_mcp_catalog_entry(&id)
            .map(|e| (e.transport, e.command_or_url, e.secret_env_hint))
            .unwrap_or(("stdio", "", ""));
        self.register_lazy_server_config(&id, tr, cmd, hint);
    }

    pub fn register_lazy_server_config(
        &self,
        server_id: &str,
        transport: &str,
        command_or_url: &str,
        secret_alias: &str,
    ) {
        self.servers
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .entry(server_id.to_string())
            .and_modify(|s| {
                if !transport.is_empty() {
                    s.transport = transport.to_string();
                }
                if !command_or_url.is_empty() {
                    s.command_or_url = command_or_url.to_string();
                }
                if !secret_alias.is_empty() {
                    s.secret_alias = secret_alias.to_string();
                }
            })
            .or_insert_with(|| McpServerProcessState {
                server_id: server_id.to_string(),
                pid: None,
                spawned: false,
                frozen: false,
                last_used: std::time::Instant::now(),
                transport: transport.to_string(),
                command_or_url: command_or_url.to_string(),
                secret_alias: secret_alias.to_string(),
            });
    }

    /// Mark an MCP server as spawned/active on tool call, wake if frozen, and refresh `last_used`.
    pub fn mark_server_used(&self, server_id: &str, pid: Option<u32>, now: std::time::Instant) {
        let mut guard = self.servers.write().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry(server_id.to_string())
            .or_insert_with(|| McpServerProcessState {
                server_id: server_id.to_string(),
                pid,
                spawned: true,
                frozen: false,
                last_used: now,
                transport: "stdio".into(),
                command_or_url: String::new(),
                secret_alias: String::new(),
            });
        entry.spawned = true;
        if pid.is_some() {
            entry.pid = pid;
        }
        if entry.frozen {
            if let Some(p) = entry.pid {
                send_pgrp_signal(p, false);
            }
            entry.frozen = false;
        }
        entry.last_used = now;
    }

    pub fn is_server_spawned(&self, server_id: &str) -> bool {
        self.servers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(server_id)
            .is_some_and(|s| s.spawned)
    }

    pub fn is_server_frozen(&self, server_id: &str) -> bool {
        self.servers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(server_id)
            .is_some_and(|s| s.spawned && s.frozen)
    }

    /// Snapshot of currently spawned server PIDs for honest live RAM badges in `/connect`.
    pub fn spawned_server_pids(&self) -> HashMap<String, u32> {
        self.servers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter_map(|(id, st)| {
                (st.spawned)
                    .then_some(st.pid.map(|p| (id.clone(), p)))
                    .flatten()
            })
            .collect()
    }

    /// Warm-freeze spawned stdio MCP servers idle for at least `freeze_ttl` (45s default) via `SIGSTOP`.
    pub fn freeze_idle_servers(
        &self,
        now: std::time::Instant,
        freeze_ttl: std::time::Duration,
    ) -> Vec<String> {
        if freeze_ttl.is_zero() {
            return Vec::new();
        }
        let mut guard = self.servers.write().unwrap_or_else(|e| e.into_inner());
        let mut frozen = Vec::new();
        for state in guard.values_mut() {
            if state.spawned
                && !state.frozen
                && now.saturating_duration_since(state.last_used) >= freeze_ttl
            {
                if let Some(pid) = state.pid {
                    send_pgrp_signal(pid, true);
                }
                state.frozen = true;
                frozen.push(state.server_id.clone());
            }
        }
        frozen
    }

    /// Reap spawned MCP servers idle for at least `idle_ttl` (disabled when `idle_ttl.is_zero()`).
    /// Returns the list of reaped server IDs.
    pub fn reap_idle_servers(
        &self,
        now: std::time::Instant,
        idle_ttl: std::time::Duration,
    ) -> Vec<String> {
        if idle_ttl.is_zero() {
            return Vec::new();
        }
        let mut guard = self.servers.write().unwrap_or_else(|e| e.into_inner());
        let mut reaped = Vec::new();
        for state in guard.values_mut() {
            if state.spawned && now.saturating_duration_since(state.last_used) >= idle_ttl {
                if let Some(pid) = state.pid.take() {
                    if state.frozen {
                        send_pgrp_signal(pid, false);
                    }
                    quel_mux::kill_process_group(pid);
                }
                state.spawned = false;
                state.frozen = false;
                reaped.push(state.server_id.clone());
            }
        }
        drop(guard);
        if !reaped.is_empty() {
            let mut up = self
                .stdio_upstreams
                .write()
                .unwrap_or_else(|e| e.into_inner());
            for id in &reaped {
                up.remove(id);
            }
        }
        reaped
    }

    /// Spawn a background task that freezes idle stdio servers at 45s and reaps them at `idle_ttl`.
    pub fn spawn_idle_reaper(
        &self,
        interval: std::time::Duration,
        idle_ttl: std::time::Duration,
    ) -> tokio::task::JoinHandle<()> {
        let mux = self.clone();
        tokio::spawn(async move {
            if idle_ttl.is_zero() || interval.is_zero() {
                return;
            }
            let freeze_ttl =
                std::time::Duration::from_secs(DEFAULT_MCP_FREEZE_TTL_SECS).min(idle_ttl / 2);
            let mut ticker = tokio::time::interval(interval);
            ticker.tick().await; // skip immediate tick
            loop {
                ticker.tick().await;
                let now = std::time::Instant::now();
                let _frozen = mux.freeze_idle_servers(now, freeze_ttl);
                let _reaped = mux.reap_idle_servers(now, idle_ttl);
            }
        })
    }

    /// Run the Unix-socket accept loop with periodic idle MCP server reaping.
    pub async fn serve_listener(
        self,
        listener: UnixListener,
        idle_ttl: std::time::Duration,
    ) -> Result<()> {
        let reaper_interval = std::time::Duration::from_secs(30);
        let reaper = self.spawn_idle_reaper(reaper_interval, idle_ttl);
        let res = loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let mux = self.clone();
                    tokio::spawn(async move {
                        let _ = mux.serve_connection(stream).await;
                    });
                }
                Err(err) => break Err(err.into()),
            }
        };
        reaper.abort();
        res
    }

    pub fn default_socket_path() -> PathBuf {
        if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            return PathBuf::from(runtime_dir).join("quel").join("mcp-mux.sock");
        }
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("quel")
            .join("mcp-mux.sock")
    }

    pub fn register_capability(&self, cap: CapabilityMeta) {
        self.catalog
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push(cap);
    }

    pub fn allow_bot_capability(&self, bot_handle: &str, capability_id: &str) {
        self.bot_allowlist
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .entry(bot_handle.to_string())
            .or_default()
            .push(capability_id.to_string());
    }

    /// Filter registered capabilities against a bot's least-privilege role & powers.
    pub fn filter_capabilities_for_bot(&self, bot: &Bot) -> Vec<CapabilityMeta> {
        let catalog = self.catalog.read().unwrap_or_else(|e| e.into_inner());
        catalog
            .iter()
            .filter(|cap| {
                matches!(
                    guard_tool_call_for_bot(bot, &cap.id, None),
                    ToolGuardDecision::Allowed
                )
            })
            .cloned()
            .collect()
    }

    /// Runtime-guarded capability invocation for a bot, returning a structured `PermissionDenied`
    /// JSON error if the tool or target path violates the bot's role policy.
    pub fn call_capability_for_bot(
        &self,
        bot: &Bot,
        capability_id: &str,
        target_path: Option<&Path>,
    ) -> Value {
        if let ToolGuardDecision::PermissionDenied { tool, reason } =
            guard_tool_call_for_bot(bot, capability_id, target_path)
        {
            return json!({
                "error": "PermissionDenied",
                "tool": tool,
                "bot_handle": bot.handle,
                "message": reason
            });
        }
        self.dispatch_tool(
            "call_capability",
            &json!({
                "bot_handle": bot.handle,
                "capability_id": capability_id
            }),
            Some(&bot.handle),
        )
    }

    /// Handle a single JSON-RPC 2.0 request using the 4-tool progressive-disclosure contract.
    pub fn handle_rpc(&self, req: &Value) -> Value {
        self.handle_rpc_for_bot(None, req)
    }

    /// Handle a single JSON-RPC 2.0 request with optional transport-authenticated bot identity.
    pub fn handle_rpc_for_bot(&self, conn_bot: Option<&str>, req: &Value) -> Value {
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = req.get("params").unwrap_or(&Value::Null);

        // Resolve authenticated caller identity: connection-bound identity > bearer token.
        let token_bot = params
            .get("auth_token")
            .or_else(|| params.pointer("/arguments/_auth_token"))
            .and_then(|v| v.as_str())
            .and_then(|tok| self.authenticate_token(tok));
        let authenticated_bot = conn_bot.map(str::to_string).or(token_bot);

        match method {
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        { "name": "discover_capabilities", "description": "Compact lookup of installed aisskills & approved MCP tools" },
                        { "name": "load_skill", "description": "SHA-256 verified on-demand skill hydration" },
                        { "name": "search_tools", "description": "Search approved MCP tool names before hydrating schemas (0 spawns)" },
                        { "name": "describe_tool", "description": "Fetch cached JSON input schema for ONE named MCP tool (0 spawns)" },
                        { "name": "call_capability", "description": "Execute an allowlisted, Warden-gated tool call (Tier-0 Rust / HTTP / Lazy Stdio)" }
                    ]
                }
            }),
            "tools/call" => {
                let tool = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);
                let result = self.dispatch_tool(tool, args, authenticated_bot.as_deref());
                json!({ "jsonrpc": "2.0", "id": id, "result": result })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        }
    }

    /// Async JSON-RPC handler used by `serve_connection` so `call_capability` can execute
    /// Tier-0 async `fetch.get`, Tier-1 `streamable_http` endpoints, and Tier-2 coalesced stdio MCPs.
    pub async fn handle_rpc_for_bot_async(&self, conn_bot: Option<&str>, req: &Value) -> Value {
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        if method != "tools/call" {
            return self.handle_rpc_for_bot(conn_bot, req);
        }
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let params = req.get("params").unwrap_or(&Value::Null);
        let tool = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if tool != "call_capability" {
            return self.handle_rpc_for_bot(conn_bot, req);
        }
        let args = params.get("arguments").unwrap_or(&Value::Null);
        let token_bot = params
            .get("auth_token")
            .or_else(|| params.pointer("/arguments/_auth_token"))
            .and_then(|v| v.as_str())
            .and_then(|tok| self.authenticate_token(tok));
        let authenticated_bot = conn_bot.map(str::to_string).or(token_bot);

        // First run the exact synchronous auth/allowlist/Warden policy gate + sync native dispatch.
        let gate_res = self.dispatch_tool(tool, args, authenticated_bot.as_deref());
        if gate_res.get("error").is_some() || gate_res.get("runtime").is_some() {
            return json!({ "jsonrpc": "2.0", "id": id, "result": gate_res });
        }

        let cap_id = args
            .get("capability_id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let tool_args = args.get("arguments").unwrap_or(args);

        // Tier-0 async native Rust `fetch.get` (0 MiB subprocess).
        if cap_id == "fetch.get" {
            let res = native::execute_native_fetch(tool_args).await;
            return json!({ "jsonrpc": "2.0", "id": id, "result": res });
        }

        // Resolve server metadata for Tier-1 HTTP or Tier-2 Lazy Stdio routing.
        let server_id = self
            .catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|c| c.id == cap_id)
            .and_then(|c| c.server_id.clone());
        let Some(sid) = server_id else {
            return json!({ "jsonrpc": "2.0", "id": id, "result": gate_res });
        };
        let server_cfg = self
            .servers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&sid)
            .cloned();
        let Some(cfg) = server_cfg else {
            return json!({ "jsonrpc": "2.0", "id": id, "result": gate_res });
        };

        if cfg.transport == "streamable_http" && cfg.command_or_url.starts_with("http") {
            let res = self.call_streamable_http(&cfg, cap_id, tool_args).await;
            return json!({ "jsonrpc": "2.0", "id": id, "result": res });
        }
        if cfg.transport == "stdio" && !cfg.command_or_url.trim().is_empty() {
            let res = self.call_coalesced_stdio(&cfg, cap_id, tool_args).await;
            return json!({ "jsonrpc": "2.0", "id": id, "result": res });
        }

        json!({ "jsonrpc": "2.0", "id": id, "result": gate_res })
    }

    async fn call_streamable_http(
        &self,
        cfg: &McpServerProcessState,
        cap_id: &str,
        tool_args: &Value,
    ) -> Value {
        let Ok(parsed) = reqwest::Url::parse(&cfg.command_or_url) else {
            return json!({ "error": "invalid_mcp_url", "server_id": cfg.server_id });
        };
        if !matches!(parsed.scheme(), "https" | "http")
            || parsed.host_str().is_none_or(|h| !is_valid_egress_host(h))
        {
            return json!({ "error": "ssrf_blocked", "server_id": cfg.server_id });
        }
        let mut req = crate::http::shared_http_client()
            .post(parsed.as_str())
            .timeout(std::time::Duration::from_secs(30))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": cap_id, "arguments": tool_args }
            }));
        // Lazily load Bearer token from OS Keychain (never persisted in SQLite).
        let secrets = self
            .secrets
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(sec) = secrets {
            let oauth_alias = format!("mcp_oauth_{}", cfg.server_id);
            let direct_alias = if cfg.secret_alias.is_empty() {
                format!("mcp_{}", cfg.server_id)
            } else {
                cfg.secret_alias.clone()
            };
            if let Ok(Some(raw)) = sec.get(&oauth_alias).await {
                let token = serde_json::from_str::<Value>(&raw)
                    .ok()
                    .and_then(|v| {
                        v.get("access_token")
                            .and_then(|t| t.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| raw.to_string());
                req = req.bearer_auth(token);
            } else if let Ok(Some(tok)) = sec.get(&direct_alias).await {
                req = req.bearer_auth(tok.as_str());
            }
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                match resp.json::<Value>().await {
                    Ok(body) => json!({
                        "ok": (200..300).contains(&status),
                        "runtime": "streamable_http",
                        "server_id": cfg.server_id,
                        "status": status,
                        "response": body
                    }),
                    Err(e) => json!({ "error": "invalid_json", "message": e.to_string() }),
                }
            }
            Err(e) => json!({ "error": "http_mcp_failed", "message": e.to_string() }),
        }
    }

    async fn call_coalesced_stdio(
        &self,
        cfg: &McpServerProcessState,
        cap_id: &str,
        tool_args: &Value,
    ) -> Value {
        let cell = {
            let mut map = self
                .stdio_upstreams
                .write()
                .unwrap_or_else(|e| e.into_inner());
            map.entry(cfg.server_id.clone())
                .or_insert_with(|| Arc::new(OnceCell::new()))
                .clone()
        };
        let cmd_str = cfg.command_or_url.clone();
        let server_id = cfg.server_id.clone();
        let upstream_res = cell
            .get_or_try_init(|| async move { spawn_shared_stdio_upstream(&cmd_str).await })
            .await;
        let Ok(upstream) = upstream_res else {
            return json!({
                "error": "stdio_spawn_failed",
                "server_id": server_id,
                "message": upstream_res.err().map(|e| e.to_string()).unwrap_or_default()
            });
        };
        let mut guard = upstream.lock().await;
        self.mark_server_used(&server_id, Some(guard.pid), std::time::Instant::now());
        guard.next_id += 1;
        let req_id = guard.next_id;
        let payload = json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": "tools/call",
            "params": { "name": cap_id, "arguments": tool_args }
        });
        let mut line = match serde_json::to_string(&payload) {
            Ok(s) => s,
            Err(e) => return json!({ "error": "encode_failed", "message": e.to_string() }),
        };
        line.push('\n');
        if let Err(e) = guard.stdin.write_all(line.as_bytes()).await {
            return json!({ "error": "stdio_write_failed", "message": e.to_string() });
        }
        let _ = guard.stdin.flush().await;
        match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            guard.stdout_lines.next_line(),
        )
        .await
        {
            Ok(Ok(Some(resp_line))) => {
                let parsed = serde_json::from_str::<Value>(&resp_line)
                    .unwrap_or_else(|_| json!({ "raw": resp_line }));
                json!({
                    "ok": true,
                    "runtime": "lazy_stdio",
                    "server_id": server_id,
                    "response": parsed
                })
            }
            Ok(Ok(None)) => json!({ "error": "stdio_eof", "server_id": server_id }),
            Ok(Err(e)) => json!({ "error": "stdio_read_failed", "message": e.to_string() }),
            Err(_) => json!({ "error": "stdio_timeout", "server_id": server_id }),
        }
    }

    fn dispatch_tool(&self, tool: &str, args: &Value, authenticated_bot: Option<&str>) -> Value {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let catalog = self.catalog.read().unwrap_or_else(|e| e.into_inner());
        let registered = self
            .registered_bots
            .read()
            .unwrap_or_else(|e| e.into_inner());
        let caller_bot_obj = authenticated_bot.and_then(|h| registered.get(h));

        match tool {
            "discover_capabilities" => {
                let hits: Vec<Value> = catalog
                    .iter()
                    .filter(|c| {
                        caller_bot_obj.is_none_or(|b| {
                            matches!(
                                guard_tool_call_for_bot(b, &c.id, None),
                                ToolGuardDecision::Allowed
                            )
                        })
                    })
                    .filter(|c| {
                        query.is_empty()
                            || c.id.to_lowercase().contains(&query)
                            || c.summary.to_lowercase().contains(&query)
                    })
                    .take(12)
                    .map(|c| json!({ "id": c.id, "kind": c.kind, "summary": c.summary }))
                    .collect();
                json!({ "matches": hits })
            }
            "load_skill" => {
                let skill_id = args.get("skill_id").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(cap) = catalog
                    .iter()
                    .find(|c| c.kind == "skill" && c.id == skill_id)
                {
                    let content = cap.content.as_deref().unwrap_or("");
                    // N3: Fail closed — skills MUST carry a non-empty lockfile SHA-256.
                    let Some(expected_sha) = cap.sha256.as_deref().filter(|s| !s.trim().is_empty())
                    else {
                        return json!({
                            "error": "missing_sha256",
                            "quarantined": true,
                            "skill_id": skill_id
                        });
                    };
                    let actual = format!("{:x}", Sha256::digest(content.as_bytes()));
                    if actual != expected_sha {
                        return json!({
                            "error": "sha256_mismatch",
                            "quarantined": true,
                            "skill_id": skill_id
                        });
                    }
                    json!({ "skill_id": cap.id, "content": content, "verified": true })
                } else {
                    json!({ "error": "skill_not_found", "skill_id": skill_id })
                }
            }
            "search_tools" => {
                let hits: Vec<Value> = catalog
                    .iter()
                    .filter(|c| c.kind == "mcp_tool")
                    .filter(|c| {
                        caller_bot_obj.is_none_or(|b| {
                            matches!(
                                guard_tool_call_for_bot(b, &c.id, None),
                                ToolGuardDecision::Allowed
                            )
                        })
                    })
                    .filter(|c| {
                        query.is_empty()
                            || c.id.to_lowercase().contains(&query)
                            || c.summary.to_lowercase().contains(&query)
                    })
                    .take(12)
                    .map(|c| {
                        json!({
                            "tool": c.id,
                            "server": c.server_id,
                            "summary": c.summary
                        })
                    })
                    .collect();
                json!({ "tools": hits })
            }
            "describe_tool" => {
                let tool_name = args
                    .get("tool_name")
                    .or_else(|| args.get("tool"))
                    .or_else(|| args.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(cap) = catalog
                    .iter()
                    .find(|c| c.kind == "mcp_tool" && c.id == tool_name)
                {
                    if let Some(b) = caller_bot_obj
                        && let ToolGuardDecision::PermissionDenied { tool, reason } =
                            guard_tool_call_for_bot(b, &cap.id, None)
                    {
                        return json!({
                            "error": "PermissionDenied",
                            "tool": tool,
                            "message": reason
                        });
                    }
                    json!({
                        "tool": cap.id,
                        "server": cap.server_id,
                        "summary": cap.summary,
                        "input_schema": cap.input_schema.clone().unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
                        "spawned": false
                    })
                } else {
                    json!({ "error": "tool_not_found", "tool_name": tool_name })
                }
            }
            "call_capability" => {
                let tokens_enforced = !self
                    .bot_tokens
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_empty();
                let claimed_bot = args
                    .get("bot_handle")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                // N3: When per-bot tokens are active, never trust caller-supplied `bot_handle`
                // from JSON-RPC arguments; bind strictly to the authenticated token/connection.
                let bot = match authenticated_bot {
                    Some(auth_handle) => {
                        if !claimed_bot.is_empty() && claimed_bot != auth_handle {
                            return json!({
                                "error": "bot_impersonation_blocked",
                                "message": format!("Authenticated caller `{auth_handle}` cannot impersonate `{claimed_bot}`")
                            });
                        }
                        auth_handle
                    }
                    None if tokens_enforced => {
                        return json!({
                            "error": "unauthorized_bot",
                            "message": "Missing or invalid per-bot MCP auth token"
                        });
                    }
                    None => claimed_bot,
                };
                let cap_id = args
                    .get("capability_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let target_path = args
                    .get("target_path")
                    .and_then(|v| v.as_str())
                    .map(Path::new);
                // N3: Always enforce `guard_tool_call_for_bot` when bot policy is registered.
                if let Some(bot_policy) = registered.get(bot)
                    && let ToolGuardDecision::PermissionDenied { tool, reason } =
                        guard_tool_call_for_bot(bot_policy, cap_id, target_path)
                {
                    return json!({
                        "error": "PermissionDenied",
                        "tool": tool,
                        "bot_handle": bot,
                        "message": reason
                    });
                }
                let allowed = self
                    .bot_allowlist
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(bot)
                    .is_some_and(|list| list.iter().any(|x| x == cap_id || x == "*"));
                if !allowed {
                    return json!({
                        "error": "warden_default_deny",
                        "message": format!("Bot `{bot}` is not allowlisted for `{cap_id}`")
                    });
                }
                // Tier-0 Native Rust built-ins execute synchronously in-process at 0 MiB!
                let worktree = self
                    .worktree_root
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                let store_opt = self.store.read().unwrap_or_else(|e| e.into_inner()).clone();
                let tool_args = args.get("arguments").unwrap_or(args);
                if let Some(native_res) = native::execute_native_sync(
                    cap_id,
                    tool_args,
                    &worktree,
                    store_opt.as_ref(),
                    &self.native_state,
                ) {
                    return native_res;
                }
                json!({ "ok": true, "capability_id": cap_id, "bot_handle": bot })
            }
            _ => json!({ "error": format!("unknown_tool: {tool}") }),
        }
    }

    /// Bind the Unix domain socket with `0700` dir, `0600` socket, stale-symlink check,
    /// and `SO_PEERCRED` UID verification on every accepted peer.
    pub async fn bind_listener(socket_path: &Path) -> Result<UnixListener> {
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        if let Ok(meta) = std::fs::symlink_metadata(socket_path) {
            if meta.file_type().is_symlink() {
                anyhow::bail!("refusing to follow symlink at {}", socket_path.display());
            }
            let _ = std::fs::remove_file(socket_path);
        }
        let listener = UnixListener::bind(socket_path)
            .with_context(|| format!("failed to bind {}", socket_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(listener)
    }

    /// Verify peer UID matches current process UID (`SO_PEERCRED`) and serve NDJSON RPC.
    pub async fn serve_connection(self, stream: UnixStream) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            let cred = stream.peer_cred()?;
            let my_uid = current_euid();
            if let Some(uid) = my_uid
                && cred.uid() != uid
            {
                anyhow::bail!("rejected peer with uid {} (expected {})", cred.uid(), uid);
            }
        }

        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();
        let mut conn_bot: Option<String> = None;
        while let Ok(Some(line)) = lines.next_line().await {
            if line.len() > 256 * 1024 {
                break;
            }
            if let Ok(req) = serde_json::from_str::<Value>(&line) {
                let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
                let resp = if method == "quel/authenticate" {
                    let id = req.get("id").cloned().unwrap_or(Value::Null);
                    let tok = req
                        .pointer("/params/token")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    match self.authenticate_token(tok) {
                        Some(handle) => {
                            conn_bot = Some(handle.clone());
                            json!({ "jsonrpc": "2.0", "id": id, "result": { "ok": true, "bot_handle": handle } })
                        }
                        None => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32001, "message": "Invalid bot auth token" }
                        }),
                    }
                } else {
                    self.handle_rpc_for_bot_async(conn_bot.as_deref(), &req)
                        .await
                };
                let mut out = serde_json::to_string(&resp)?;
                out.push('\n');
                writer.write_all(out.as_bytes()).await?;
                writer.flush().await?;
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn send_pgrp_signal(pid: u32, stop: bool) {
    let sig = if stop { libc::SIGSTOP } else { libc::SIGCONT };
    unsafe {
        let _ = libc::kill(-(pid as libc::pid_t), sig);
    }
}

#[cfg(not(target_os = "linux"))]
fn send_pgrp_signal(_pid: u32, _stop: bool) {}

async fn spawn_shared_stdio_upstream(
    cmd_str: &str,
) -> Result<Arc<AsyncMutex<SharedStdioUpstream>>> {
    let parts: Vec<&str> = cmd_str.split_whitespace().collect();
    let Some((bin, args)) = parts.split_first() else {
        anyhow::bail!("empty stdio MCP command");
    };
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    crate::runtime::apply_protective_child_env(&mut cmd);
    // Kernel lease: place child in its own process group AND set PR_SET_PDEATHSIG(SIGKILL)
    // so if Quel is SIGKILLed, zero orphaned MCP Node/Python zombies can survive.
    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            let _ = libc::setsid();
            let _ = libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn lazy MCP server `{bin}`"))?;
    let pid = child.id().unwrap_or(0);
    let stdin = child.stdin.take().context("missing child stdin")?;
    let stdout = child.stdout.take().context("missing child stdout")?;
    let stdout_lines = BufReader::new(stdout).lines();
    Ok(Arc::new(AsyncMutex::new(SharedStdioUpstream {
        pid,
        stdin,
        stdout_lines,
        next_id: 0,
        _child: child,
    })))
}

/// Stdio-to-Unix-socket MCP bridge mode (`quel mcp-bridge [--socket <path>] [--bot <handle>]`).
/// External CLIs (`claude`, `codex`, `opencode`) launch this lightweight bridge (~2 MiB) instead
/// of spawning their own copies of MCP servers, sharing one zero-idle `QuelMcpMux` across 15 agents.
pub async fn maybe_run_mcp_bridge() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("mcp-bridge") {
        return None;
    }
    let mut sock_path = QuelMcpMux::default_socket_path();
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--socket"
            && let Some(p) = args.get(i + 1)
        {
            sock_path = PathBuf::from(p);
            i += 2;
            continue;
        }
        i += 1;
    }
    let Ok(stream) = UnixStream::connect(&sock_path).await else {
        eprintln!(
            "quel mcp-bridge: failed to connect to {}",
            sock_path.display()
        );
        return Some(1);
    };
    let (sock_r, mut sock_w) = stream.into_split();
    let mut sock_lines = BufReader::new(sock_r).lines();

    // Authenticate transport connection with per-bot bearer token if present in env.
    if let Ok(tok) = std::env::var(MCP_AUTH_TOKEN_ENV)
        && !tok.trim().is_empty()
    {
        let auth_req = json!({
            "jsonrpc": "2.0",
            "id": "__quel_auth__",
            "method": "quel/authenticate",
            "params": { "token": tok.trim() }
        });
        if let Ok(mut line) = serde_json::to_string(&auth_req) {
            line.push('\n');
            let _ = sock_w.write_all(line.as_bytes()).await;
            let _ = sock_w.flush().await;
            let _ = sock_lines.next_line().await;
        }
    }

    // Read stdin lines on a dedicated blocking thread so Tokio stays lean without `io-std`.
    let (in_tx, mut in_rx) = tokio::sync::mpsc::channel::<String>(16);
    std::thread::spawn(move || {
        use std::io::BufRead;
        let stdin = std::io::stdin();
        for line in stdin.lock().lines().map_while(Result::ok) {
            if in_tx.blocking_send(line).is_err() {
                break;
            }
        }
    });

    while let Some(line) = in_rx.recv().await {
        if line.trim().is_empty() {
            continue;
        }
        let mut out_line = line;
        out_line.push('\n');
        if sock_w.write_all(out_line.as_bytes()).await.is_err() {
            break;
        }
        let _ = sock_w.flush().await;
        match sock_lines.next_line().await {
            Ok(Some(mut resp)) => {
                resp.push('\n');
                use std::io::Write;
                let mut out = std::io::stdout().lock();
                if out.write_all(resp.as_bytes()).is_err() || out.flush().is_err() {
                    break;
                }
            }
            _ => break,
        }
    }
    Some(0)
}

#[cfg(target_os = "linux")]
fn current_euid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            // Format: Real Effective Saved FS
            return rest.split_whitespace().nth(1)?.parse::<u32>().ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_tool_progressive_disclosure_and_default_deny() {
        let mux = QuelMcpMux::new();
        let skill_body = "# Rust TUI Perf\nZero idle CPU.";
        let sha = format!("{:x}", Sha256::digest(skill_body.as_bytes()));
        mux.register_capability(CapabilityMeta {
            id: "rust-tui-perf".into(),
            kind: "skill".into(),
            summary: "Zero-idle ratatui guide".into(),
            sha256: Some(sha),
            content: Some(skill_body.into()),
            server_id: None,
            input_schema: None,
        });
        mux.register_capability(CapabilityMeta {
            id: "repo.outline".into(),
            kind: "mcp_tool".into(),
            summary: "Skeleton-first AST outline".into(),
            sha256: None,
            content: None,
            server_id: Some("repo-spine".into()),
            input_schema: Some(
                json!({"type": "object", "properties": {"max": {"type": "integer"}}}),
            ),
        });

        // 1. tools/list returns ONLY the 5 progressive-disclosure tools (~350 tokens total)
        let list = mux.handle_rpc(&json!({"id": 1, "method": "tools/list"}));
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 5);

        // 1b. describe_tool hydrates ONE tool's cached schema with 0 spawns
        let described = mux.handle_rpc(&json!({
            "id": 11,
            "method": "tools/call",
            "params": { "name": "describe_tool", "arguments": { "tool_name": "repo.outline" } }
        }));
        assert_eq!(described["result"]["spawned"], false);
        assert_eq!(described["result"]["input_schema"]["type"], "object");

        // 2. load_skill verifies SHA-256
        let loaded = mux.handle_rpc(&json!({
            "id": 2,
            "method": "tools/call",
            "params": { "name": "load_skill", "arguments": { "skill_id": "rust-tui-perf" } }
        }));
        assert_eq!(loaded["result"]["verified"], true);

        // 3. call_capability is default-deny until explicitly allowlisted
        let denied = mux.handle_rpc(&json!({
            "id": 3,
            "method": "tools/call",
            "params": { "name": "call_capability", "arguments": { "bot_handle": "@builder", "capability_id": "repo.outline" } }
        }));
        assert_eq!(denied["result"]["error"], "warden_default_deny");

        mux.allow_bot_capability("@builder", "repo.outline");
        let allowed = mux.handle_rpc(&json!({
            "id": 4,
            "method": "tools/call",
            "params": { "name": "call_capability", "arguments": { "bot_handle": "@builder", "capability_id": "repo.outline" } }
        }));
        assert_eq!(allowed["result"]["ok"], true);
    }

    #[test]
    fn freeze_then_reap_lifecycle_and_hydrate_from_store_spawn_zero_processes() {
        let store = QuelStore::open_in_memory().unwrap();
        let mux = QuelMcpMux::new();
        mux.hydrate_from_store(&store);
        assert!(!mux.is_server_spawned("filesystem"));

        let t0 = std::time::Instant::now();
        mux.mark_server_used("postgres", None, t0);
        let frozen = mux.freeze_idle_servers(
            t0 + std::time::Duration::from_secs(DEFAULT_MCP_FREEZE_TTL_SECS),
            std::time::Duration::from_secs(DEFAULT_MCP_FREEZE_TTL_SECS),
        );
        assert_eq!(frozen, vec!["postgres".to_string()]);
        assert!(mux.is_server_frozen("postgres"));

        // Touch wakes it back up
        mux.mark_server_used(
            "postgres",
            None,
            t0 + std::time::Duration::from_secs(DEFAULT_MCP_FREEZE_TTL_SECS + 1),
        );
        assert!(!mux.is_server_frozen("postgres"));
    }

    #[tokio::test]
    async fn unix_socket_peercred_roundtrip() {
        let mux = QuelMcpMux::new();
        let sock = std::env::temp_dir().join(format!("quel-mux-{}.sock", uuid::Uuid::new_v4()));
        let listener = QuelMcpMux::bind_listener(&sock).await.unwrap();

        let srv_mux = mux.clone();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            srv_mux.serve_connection(stream).await.unwrap();
        });

        let mut client = UnixStream::connect(&sock).await.unwrap();
        client
            .write_all(b"{\"id\":1,\"method\":\"tools/list\"}\n")
            .await
            .unwrap();
        let mut reader = BufReader::new(client);
        let mut line = String::new();
        reader.read_line(&mut line).await.unwrap();
        assert!(line.contains("discover_capabilities"));

        drop(reader);
        let _ = server.await;
        let _ = std::fs::remove_file(&sock);
    }

    #[test]
    fn lazy_mcp_spawn_and_idle_ttl_reaper_keep_active_and_reap_expired() {
        let mux = QuelMcpMux::new();
        mux.register_lazy_server("github");
        mux.register_lazy_server("postgres");
        assert!(
            !mux.is_server_spawned("github"),
            "must not spawn eagerly on startup"
        );

        let t0 = std::time::Instant::now();
        mux.mark_server_used("github", None, t0);
        mux.mark_server_used("postgres", None, t0 + std::time::Duration::from_secs(100));
        assert!(mux.is_server_spawned("github"));
        assert!(mux.is_server_spawned("postgres"));

        // Disabled TTL (0s) reaps nothing.
        assert!(
            mux.reap_idle_servers(
                t0 + std::time::Duration::from_secs(500),
                std::time::Duration::ZERO
            )
            .is_empty()
        );

        // At t0 + 130s with 120s TTL: `github` (idle 130s) is reaped; `postgres` (idle 30s) stays alive.
        let reaped = mux.reap_idle_servers(
            t0 + std::time::Duration::from_secs(130),
            std::time::Duration::from_secs(DEFAULT_MCP_IDLE_TTL_SECS),
        );
        assert_eq!(reaped, vec!["github".to_string()]);
        assert!(!mux.is_server_spawned("github"));
        assert!(mux.is_server_spawned("postgres"));
    }

    #[test]
    fn mcp_mux_blocks_bot_impersonation_and_unhashed_skills() {
        let mux = QuelMcpMux::new();
        mux.register_capability(CapabilityMeta {
            id: "unhashed-skill".into(),
            kind: "skill".into(),
            summary: "Missing hash".into(),
            sha256: None,
            content: Some("body".into()),
            server_id: None,
            input_schema: None,
        });
        let unhashed = mux.handle_rpc(&json!({
            "id": 1,
            "method": "tools/call",
            "params": { "name": "load_skill", "arguments": { "skill_id": "unhashed-skill" } }
        }));
        assert_eq!(unhashed["result"]["error"], "missing_sha256");
        assert_eq!(unhashed["result"]["quarantined"], true);

        let make_bot = |name: &str, handle: &str, role: crate::models::BotRole| Bot {
            name: name.into(),
            handle: handle.into(),
            role,
            pool: crate::models::PoolState::Cold,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: String::new(),
            powers: role.default_powers(),
            avatar: role.default_avatar().into(),
        };
        let builder = make_bot("Builder", "@builder", crate::models::BotRole::CodingBuilder);
        let reviewer = make_bot("Reviewer", "@reviewer", crate::models::BotRole::Reviewer);
        let _builder_tok = mux.issue_bot_token(&builder);
        let reviewer_tok = mux.issue_bot_token(&reviewer);
        mux.allow_bot_capability("@builder", "run_shell");

        // Unauthenticated call is rejected once tokens are issued.
        let no_tok = mux.handle_rpc(&json!({
            "id": 2,
            "method": "tools/call",
            "params": { "name": "call_capability", "arguments": { "bot_handle": "@builder", "capability_id": "run_shell" } }
        }));
        assert_eq!(no_tok["result"]["error"], "unauthorized_bot");

        // Reviewer cannot impersonate @builder using its own token.
        let spoof = mux.handle_rpc(&json!({
            "id": 3,
            "method": "tools/call",
            "params": {
                "auth_token": reviewer_tok,
                "name": "call_capability",
                "arguments": { "bot_handle": "@builder", "capability_id": "run_shell" }
            }
        }));
        assert_eq!(spoof["result"]["error"], "bot_impersonation_blocked");
    }
}
