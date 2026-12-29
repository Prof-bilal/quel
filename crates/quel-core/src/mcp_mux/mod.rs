pub mod catalog;

pub use catalog::{
    CURATED_MCP_CATALOG, McpCatalogCategory, McpCatalogEntry, RECOMMENDED_MAX_ACTIVE_MCPS,
    catalog_entry_to_plugin, check_mcp_bloat_warning, filter_mcp_catalog, find_mcp_catalog_entry,
};

use crate::models::Bot;
use crate::runtime::{ToolGuardDecision, guard_tool_call_for_bot};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

/// Compact capability metadata (~25-40 tokens per entry) matching `Prof-bilal/aisskills`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityMeta {
    pub id: String,
    pub kind: String, // "skill" | "mcp_tool"
    pub summary: String,
    pub sha256: Option<String>,
    pub content: Option<String>,
    pub server_id: Option<String>,
}

/// Default idle TTL for lazily spawned MCP servers (120s; `0` disables reaping).
pub const DEFAULT_MCP_IDLE_TTL_SECS: u64 = 120;

#[derive(Debug, Clone)]
pub struct McpServerProcessState {
    pub server_id: String,
    pub pid: Option<u32>,
    pub spawned: bool,
    pub last_used: std::time::Instant,
}

/// Shared Unix-socket MCP & `aisskills` 4-tool Progressive-Disclosure Multiplexer:
/// 1. `discover_capabilities`
/// 2. `load_skill` (SHA-256 verified)
/// 3. `search_tools` (names + 1-line summaries, no full schema dump)
/// 4. `call_capability` (default-deny per-bot allowlist)
#[derive(Clone)]
pub struct QuelMcpMux {
    catalog: Arc<RwLock<Vec<CapabilityMeta>>>,
    bot_allowlist: Arc<RwLock<HashMap<String, Vec<String>>>>,
    /// Per-bot transport bearer tokens (`token -> bot_handle`) preventing cross-bot impersonation (N3).
    bot_tokens: Arc<RwLock<HashMap<String, String>>>,
    /// Registered bot manifests used to enforce `guard_tool_call_for_bot` inside `handle_rpc` (N3).
    registered_bots: Arc<RwLock<HashMap<String, Bot>>>,
    servers: Arc<RwLock<HashMap<String, McpServerProcessState>>>,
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
        self.servers
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id.clone())
            .or_insert_with(|| McpServerProcessState {
                server_id: id,
                pid: None,
                spawned: false,
                last_used: std::time::Instant::now(),
            });
    }

    /// Mark an MCP server as spawned/active on tool call and refresh its `last_used` timestamp.
    pub fn mark_server_used(&self, server_id: &str, pid: Option<u32>, now: std::time::Instant) {
        let mut guard = self.servers.write().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry(server_id.to_string())
            .or_insert_with(|| McpServerProcessState {
                server_id: server_id.to_string(),
                pid,
                spawned: true,
                last_used: now,
            });
        entry.spawned = true;
        if pid.is_some() {
            entry.pid = pid;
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
                    quel_mux::kill_process_group(pid);
                }
                state.spawned = false;
                reaped.push(state.server_id.clone());
            }
        }
        reaped
    }

    /// Spawn a background task that periodically reaps spawned MCP servers idle
    /// for at least `idle_ttl`. Disabled when `idle_ttl.is_zero()`.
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
            let mut ticker = tokio::time::interval(interval);
            ticker.tick().await; // skip immediate tick
            loop {
                ticker.tick().await;
                let _reaped = mux.reap_idle_servers(std::time::Instant::now(), idle_ttl);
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
        let authenticated_bot = conn_bot
            .map(str::to_string)
            .or(token_bot);

        match method {
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        { "name": "discover_capabilities", "description": "Compact lookup of installed aisskills & approved MCP tools" },
                        { "name": "load_skill", "description": "SHA-256 verified on-demand skill hydration" },
                        { "name": "search_tools", "description": "Search approved MCP tool names before hydrating schemas" },
                        { "name": "call_capability", "description": "Execute an allowlisted, Warden-gated tool call" }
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

    fn dispatch_tool(&self, tool: &str, args: &Value, authenticated_bot: Option<&str>) -> Value {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let catalog = self.catalog.read().unwrap_or_else(|e| e.into_inner());
        let registered = self.registered_bots.read().unwrap_or_else(|e| e.into_inner());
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
                let target_path = args.get("target_path").and_then(|v| v.as_str()).map(Path::new);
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
                    self.handle_rpc_for_bot(conn_bot.as_deref(), &req)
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
        });
        mux.register_capability(CapabilityMeta {
            id: "repo.outline".into(),
            kind: "mcp_tool".into(),
            summary: "Skeleton-first AST outline".into(),
            sha256: None,
            content: None,
            server_id: Some("repo-spine".into()),
        });

        // 1. tools/list returns ONLY the 4 progressive-disclosure tools
        let list = mux.handle_rpc(&json!({"id": 1, "method": "tools/list"}));
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 4);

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
