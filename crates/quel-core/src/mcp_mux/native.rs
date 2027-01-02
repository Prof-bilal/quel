//! Tier-0 Native Rust Built-in MCP implementations (0 MiB idle & active subprocess overhead).
//!
//! Replaces the 6 most common Node.js / Python MCP servers (`filesystem`, `git`, `fetch`,
//! `memory`, `sequential-thinking`, `repo-spine`) with in-process Rust handlers scoped to
//! the active worktree and protected by Warden path containment + SSRF egress checks.

use crate::context::{OutlineStats, RepoSpineReader, redact_secrets};
use crate::mcp_mux::CapabilityMeta;
use crate::security::{is_valid_egress_host, safe_git_command};
use crate::store::QuelStore;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

const MAX_FILE_READ_BYTES: usize = 64 * 1024;
const MAX_FETCH_BYTES: usize = 64 * 1024;
const REPO_SPINE_CACHE_TTL: Duration = Duration::from_secs(30);
const MAX_OUTLINE_CACHE_ENTRIES: usize = 32;

/// Built-in server IDs executed directly in-process in Rust (0 MiB subprocesses).
pub const NATIVE_RUST_MCP_IDS: &[&str] = &[
    "filesystem",
    "git",
    "fetch",
    "memory",
    "sequential-thinking",
    "repo-spine",
];

pub fn is_native_rust_mcp(server_id: &str) -> bool {
    NATIVE_RUST_MCP_IDS
        .iter()
        .any(|id| id.eq_ignore_ascii_case(server_id.trim()))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OutlineCacheKey {
    #[cfg(unix)]
    workspace_id: crate::abilities::source::WorkspaceIdentity,
    #[cfg(not(unix))]
    workspace_root: PathBuf,
    max_entries: usize,
    filter: String,
}

#[derive(Debug, Clone)]
struct CachedOutline {
    body: String,
    index_status: String,
    partial: bool,
    limit_reason: Option<String>,
    stats: OutlineStats,
    recorded_at: Instant,
    #[cfg(unix)]
    root_stamp: crate::abilities::source::FileStamp,
    #[cfg(unix)]
    db_stamp: Option<crate::abilities::source::FileStamp>,
    #[cfg(unix)]
    file_stamps: Vec<(String, crate::abilities::source::FileStamp)>,
}

/// Shared in-process state for Tier-0 native Rust MCPs (`memory`, `sequential-thinking`, `repo-spine`).
#[derive(Default)]
pub struct NativeMcpState {
    memory_fallback: RwLock<HashMap<String, String>>,
    thoughts: Mutex<Vec<Value>>,
    outline_cache: Mutex<HashMap<OutlineCacheKey, CachedOutline>>,
}

impl NativeMcpState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all cached RepoSpine outlines (e.g. on workspace switch or permission change).
    pub fn invalidate_outline_cache(&self) {
        if let Ok(mut guard) = self.outline_cache.lock() {
            guard.clear();
        }
    }
}

/// Compact capability metadata + JSON input schemas for the 6 Tier-0 native Rust MCPs.
pub fn native_builtin_capabilities() -> Vec<CapabilityMeta> {
    vec![
        CapabilityMeta {
            id: "filesystem.read_file".into(),
            kind: "mcp_tool".into(),
            summary: "Read a UTF-8 file strictly inside the active worktree (64 KiB cap)".into(),
            sha256: None,
            content: None,
            server_id: Some("filesystem".into()),
            input_schema: Some(json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Relative or worktree-contained file path" }
                }
            })),
        },
        CapabilityMeta {
            id: "filesystem.list_dir".into(),
            kind: "mcp_tool".into(),
            summary: "List entries inside a worktree-contained directory".into(),
            sha256: None,
            content: None,
            server_id: Some("filesystem".into()),
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory relative to worktree (default '.')" }
                }
            })),
        },
        CapabilityMeta {
            id: "git.status".into(),
            kind: "mcp_tool".into(),
            summary: "Return concise `git status --short --branch` for the active worktree".into(),
            sha256: None,
            content: None,
            server_id: Some("git".into()),
            input_schema: Some(json!({ "type": "object", "properties": {} })),
        },
        CapabilityMeta {
            id: "git.diff".into(),
            kind: "mcp_tool".into(),
            summary: "Return `git diff --stat` (or staged diff) for the active worktree".into(),
            sha256: None,
            content: None,
            server_id: Some("git".into()),
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "staged": { "type": "boolean", "description": "Show staged diff (--cached)" }
                }
            })),
        },
        CapabilityMeta {
            id: "git.log".into(),
            kind: "mcp_tool".into(),
            summary: "Return recent commits (`git log --oneline -n N`)".into(),
            sha256: None,
            content: None,
            server_id: Some("git".into()),
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            })),
        },
        CapabilityMeta {
            id: "fetch.get".into(),
            kind: "mcp_tool".into(),
            summary: "Fetch a public HTTPS/HTTP URL with SSRF private-IP blocking (64 KiB cap)"
                .into(),
            sha256: None,
            content: None,
            server_id: Some("fetch".into()),
            input_schema: Some(json!({
                "type": "object",
                "required": ["url"],
                "properties": {
                    "url": { "type": "string", "description": "Public https:// or http:// URL" }
                }
            })),
        },
        CapabilityMeta {
            id: "memory.set".into(),
            kind: "mcp_tool".into(),
            summary: "Persist a key/value note in Quel's local SQLite memory store".into(),
            sha256: None,
            content: None,
            server_id: Some("memory".into()),
            input_schema: Some(json!({
                "type": "object",
                "required": ["key", "value"],
                "properties": {
                    "key": { "type": "string" },
                    "value": { "type": "string" }
                }
            })),
        },
        CapabilityMeta {
            id: "memory.get".into(),
            kind: "mcp_tool".into(),
            summary: "Retrieve a persisted note by key from Quel's local memory store".into(),
            sha256: None,
            content: None,
            server_id: Some("memory".into()),
            input_schema: Some(json!({
                "type": "object",
                "required": ["key"],
                "properties": { "key": { "type": "string" } }
            })),
        },
        CapabilityMeta {
            id: "sequential-thinking.step".into(),
            kind: "mcp_tool".into(),
            summary: "Record a structured reasoning step & branch without spawning Node.js".into(),
            sha256: None,
            content: None,
            server_id: Some("sequential-thinking".into()),
            input_schema: Some(json!({
                "type": "object",
                "required": ["thought"],
                "properties": {
                    "thought": { "type": "string" },
                    "step": { "type": "integer" },
                    "total_steps": { "type": "integer" },
                    "next_needed": { "type": "boolean" }
                }
            })),
        },
        CapabilityMeta {
            id: "repo-spine.outline".into(),
            kind: "mcp_tool".into(),
            summary: "Cached skeleton-first AST & repository structure outline (0 MiB, O8 cache)"
                .into(),
            sha256: None,
            content: None,
            server_id: Some("repo-spine".into()),
            input_schema: Some(json!({
                "type": "object",
                "properties": {
                    "max_entries": { "type": "integer", "minimum": 10, "maximum": 200 }
                }
            })),
        },
    ]
}

/// Resolve `rel_or_abs` strictly inside `worktree_root`, blocking `..` escapes and external symlinks.
fn resolve_contained_path(worktree_root: &Path, raw: &str) -> Result<PathBuf, String> {
    let root_canon =
        std::fs::canonicalize(worktree_root).map_err(|e| format!("invalid worktree root: {e}"))?;
    let trimmed = raw.trim();
    let candidate = if trimmed.is_empty() || trimmed == "." {
        root_canon.clone()
    } else {
        let p = Path::new(trimmed);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            root_canon.join(p)
        }
    };
    let canon = std::fs::canonicalize(&candidate)
        .map_err(|e| format!("path not found or unreadable ({trimmed}): {e}"))?;
    if !canon.starts_with(&root_canon) {
        return Err(format!(
            "Warden path containment denied `{trimmed}` (outside worktree `{}`)",
            root_canon.display()
        ));
    }
    Ok(canon)
}

/// Execute a synchronous Tier-0 native Rust MCP tool call (`filesystem`, `git`, `memory`,
/// `sequential-thinking`, `repo-spine`). Returns `None` if `cap_id` is not handled synchronously
/// (e.g. async `fetch.get` or external MCPs).
pub fn execute_native_sync(
    cap_id: &str,
    args: &Value,
    worktree_root: &Path,
    store: Option<&QuelStore>,
    state: &NativeMcpState,
) -> Option<Value> {
    match cap_id {
        "filesystem.read_file" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let path = match resolve_contained_path(worktree_root, rel) {
                Ok(p) => p,
                Err(msg) => return Some(json!({ "error": "path_denied", "message": msg })),
            };
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let truncated = bytes.len() > MAX_FILE_READ_BYTES;
                    let slice = if truncated {
                        &bytes[..MAX_FILE_READ_BYTES]
                    } else {
                        &bytes
                    };
                    let text = String::from_utf8_lossy(slice).into_owned();
                    Some(json!({
                        "ok": true,
                        "runtime": "native_rust",
                        "path": path.to_string_lossy(),
                        "bytes": bytes.len(),
                        "truncated": truncated,
                        "content": text
                    }))
                }
                Err(e) => Some(json!({ "error": "io_error", "message": e.to_string() })),
            }
        }
        "filesystem.list_dir" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            let path = match resolve_contained_path(worktree_root, rel) {
                Ok(p) => p,
                Err(msg) => return Some(json!({ "error": "path_denied", "message": msg })),
            };
            let Ok(rd) = std::fs::read_dir(&path) else {
                return Some(json!({ "error": "not_a_directory", "path": rel }));
            };
            let mut entries = Vec::new();
            for entry in rd.flatten().take(200) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                entries.push(if is_dir { format!("{name}/") } else { name });
            }
            entries.sort();
            Some(json!({
                "ok": true,
                "runtime": "native_rust",
                "path": path.to_string_lossy(),
                "entries": entries
            }))
        }
        "git.status" => {
            let out = safe_git_command()
                .args(["status", "--short", "--branch"])
                .current_dir(worktree_root)
                .output();
            Some(format_git_output("status", out))
        }
        "git.diff" => {
            let staged = args
                .get("staged")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut cmd = safe_git_command();
            cmd.arg("diff").arg("--stat");
            if staged {
                cmd.arg("--cached");
            }
            let out = cmd.current_dir(worktree_root).output();
            Some(format_git_output("diff", out))
        }
        "git.log" => {
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10)
                .clamp(1, 50);
            let out = safe_git_command()
                .args(["log", "--oneline", "-n", &limit.to_string()])
                .current_dir(worktree_root)
                .output();
            Some(format_git_output("log", out))
        }
        "memory.set" => {
            let key = args
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let val = args.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() || key.len() > 128 {
                return Some(
                    json!({ "error": "invalid_key", "message": "key must be 1..=128 chars" }),
                );
            }
            let kv_key = format!("mcp_mem:{key}");
            if let Some(st) = store {
                if let Err(e) = st.set_setting(&kv_key, val) {
                    return Some(json!({ "error": "store_error", "message": e.to_string() }));
                }
            } else {
                state
                    .memory_fallback
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(kv_key, val.to_string());
            }
            Some(json!({ "ok": true, "runtime": "native_rust", "key": key, "stored": true }))
        }
        "memory.get" => {
            let key = args
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let kv_key = format!("mcp_mem:{key}");
            let found = if let Some(st) = store {
                st.get_setting(&kv_key).ok().flatten()
            } else {
                state
                    .memory_fallback
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&kv_key)
                    .cloned()
            };
            Some(json!({ "ok": true, "runtime": "native_rust", "key": key, "value": found }))
        }
        "sequential-thinking.step" => {
            let thought = args.get("thought").and_then(|v| v.as_str()).unwrap_or("");
            let step = args.get("step").and_then(|v| v.as_u64()).unwrap_or(1);
            let total = args
                .get("total_steps")
                .and_then(|v| v.as_u64())
                .unwrap_or(step);
            let next_needed = args
                .get("next_needed")
                .and_then(|v| v.as_bool())
                .unwrap_or(step < total);
            let mut history = state.thoughts.lock().unwrap_or_else(|e| e.into_inner());
            if history.len() >= 64 {
                history.remove(0);
            }
            history.push(json!({ "step": step, "thought": thought }));
            Some(json!({
                "ok": true,
                "runtime": "native_rust",
                "step": step,
                "total_steps": total,
                "next_needed": next_needed,
                "history_len": history.len()
            }))
        }
        "repo-spine.outline" => {
            let max_entries = args
                .get("max_entries")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .clamp(10, 200) as usize;
            let filter = args
                .get("filter")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();

            #[cfg(unix)]
            let (confined, cache_key) =
                match crate::abilities::source::ConfinedRoot::open(worktree_root) {
                    Ok(confined) => {
                        let key = OutlineCacheKey {
                            workspace_id: confined.identity(),
                            max_entries,
                            filter: filter.to_ascii_lowercase(),
                        };
                        (confined, key)
                    }
                    Err(e) => {
                        return Some(json!({
                            "ok": false,
                            "runtime": "native_rust",
                            "error": "invalid_workspace",
                            "message": redact_secrets(&e.to_string())
                        }));
                    }
                };
            #[cfg(not(unix))]
            let cache_key = OutlineCacheKey {
                workspace_root: worktree_root.to_path_buf(),
                max_entries,
                filter: filter.to_ascii_lowercase(),
            };

            if filter.is_empty()
                && let Ok(mut guard) = state.outline_cache.lock()
            {
                let cached_hit = guard.get(&cache_key).cloned();
                if let Some(hit) = cached_hit {
                    #[cfg(unix)]
                    let still_valid = hit.recorded_at.elapsed() < REPO_SPINE_CACHE_TTL
                        && confined.root_stamp().ok() == Some(hit.root_stamp)
                        && confined.stat_codeatlas_db() == hit.db_stamp
                        && hit.file_stamps.iter().all(|(rel, stamp)| {
                            confined.stat_relative_regular_file(rel, 6) == Some(*stamp)
                        });
                    #[cfg(not(unix))]
                    let still_valid = hit.recorded_at.elapsed() < REPO_SPINE_CACHE_TTL;

                    if still_valid {
                        return Some(json!({
                            "ok": true,
                            "runtime": "native_rust",
                            "cached": true,
                            "index_status": hit.index_status,
                            "partial": hit.partial,
                            "limit_reason": hit.limit_reason,
                            "stats": hit.stats,
                            "outline": hit.body
                        }));
                    }
                    guard.remove(&cache_key);
                }
            }

            #[cfg(unix)]
            let rep = match RepoSpineReader::new(worktree_root).query_skeleton_in_root(
                &confined,
                filter,
                max_entries,
                None,
            ) {
                Ok(rep) => rep,
                Err(e) => {
                    return Some(json!({
                        "ok": false,
                        "runtime": "native_rust",
                        "error": "outline_failed",
                        "message": redact_secrets(&e.to_string())
                    }));
                }
            };
            #[cfg(not(unix))]
            let rep = match RepoSpineReader::new(worktree_root).query_skeleton(filter, max_entries)
            {
                Ok(rep) => rep,
                Err(e) => {
                    return Some(json!({
                        "ok": false,
                        "runtime": "native_rust",
                        "error": "outline_failed",
                        "message": redact_secrets(&e.to_string())
                    }));
                }
            };
            let body = rep.format_outline();
            let cacheable = filter.is_empty() && rep.limit_reason.as_deref() != Some("cancelled");
            if cacheable {
                #[cfg(unix)]
                let validation = (|| {
                    let root_stamp = confined.root_stamp().ok()?;
                    let db_stamp = confined.stat_codeatlas_db();
                    let mut seen = std::collections::HashSet::new();
                    let mut file_stamps = Vec::new();
                    for sym in &rep.symbols {
                        if seen.insert(sym.file_path.as_str()) {
                            let stamp = confined.stat_relative_regular_file(&sym.file_path, 6)?;
                            file_stamps.push((sym.file_path.clone(), stamp));
                        }
                    }
                    Some((root_stamp, db_stamp, file_stamps))
                })();

                #[cfg(unix)]
                let can_insert = validation.is_some();
                #[cfg(not(unix))]
                let can_insert = true;

                if can_insert && let Ok(mut guard) = state.outline_cache.lock() {
                    guard.retain(|_, v| v.recorded_at.elapsed() < REPO_SPINE_CACHE_TTL);
                    if guard.len() >= MAX_OUTLINE_CACHE_ENTRIES
                        && let Some(oldest_key) = guard
                            .iter()
                            .min_by_key(|(_, v)| v.recorded_at)
                            .map(|(k, _)| k.clone())
                    {
                        guard.remove(&oldest_key);
                    }
                    #[cfg(unix)]
                    let (root_stamp, db_stamp, file_stamps) = validation.unwrap();
                    guard.insert(
                        cache_key,
                        CachedOutline {
                            body: body.clone(),
                            index_status: rep.index_status.clone(),
                            partial: rep.partial,
                            limit_reason: rep.limit_reason.clone(),
                            stats: rep.stats.clone(),
                            recorded_at: Instant::now(),
                            #[cfg(unix)]
                            root_stamp,
                            #[cfg(unix)]
                            db_stamp,
                            #[cfg(unix)]
                            file_stamps,
                        },
                    );
                }
            }
            Some(json!({
                "ok": true,
                "runtime": "native_rust",
                "cached": false,
                "index_status": rep.index_status,
                "partial": rep.partial,
                "limit_reason": rep.limit_reason,
                "stats": rep.stats,
                "outline": body
            }))
        }
        _ => None,
    }
}

/// Async Tier-0 native Rust HTTP fetch with strict HTTPS/HTTP + private-IP SSRF blocking.
pub async fn execute_native_fetch(args: &Value) -> Value {
    let raw_url = args
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return json!({ "error": "invalid_url", "message": "URL must be valid http:// or https://" });
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return json!({ "error": "invalid_scheme", "message": "Only http:// and https:// URLs are permitted" });
    }
    let Some(host) = parsed.host_str() else {
        return json!({ "error": "missing_host", "message": "URL has no hostname" });
    };
    if !is_valid_egress_host(host) {
        return json!({
            "error": "ssrf_blocked",
            "message": format!("Blocked private, loopback, or invalid host `{host}`")
        });
    }
    let client = crate::http::shared_http_client();
    let resp = match client
        .get(parsed.as_str())
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return json!({ "error": "fetch_failed", "message": e.to_string() }),
    };
    let status = resp.status().as_u16();
    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(e) => return json!({ "error": "read_failed", "message": e.to_string() }),
    };
    let truncated = bytes.len() > MAX_FETCH_BYTES;
    let slice = if truncated {
        &bytes[..MAX_FETCH_BYTES]
    } else {
        &bytes
    };
    let text = String::from_utf8_lossy(slice).into_owned();
    json!({
        "ok": (200..400).contains(&status),
        "runtime": "native_rust",
        "status": status,
        "truncated": truncated,
        "body": text
    })
}

fn format_git_output(op: &str, result: std::io::Result<std::process::Output>) -> Value {
    match result {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            json!({
                "ok": out.status.success(),
                "runtime": "native_rust",
                "op": op,
                "exit_code": out.status.code().unwrap_or(-1),
                "stdout": stdout,
                "stderr": stderr
            })
        }
        Err(e) => json!({ "error": "git_exec_failed", "op": op, "message": e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filesystem_blocks_parent_traversal_and_reads_inside_worktree() {
        let dir = std::env::temp_dir().join(format!("quel-native-mcp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hello.txt"), "hello native rust mcp").unwrap();

        let state = NativeMcpState::new();
        let ok = execute_native_sync(
            "filesystem.read_file",
            &json!({ "path": "hello.txt" }),
            &dir,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["content"], "hello native rust mcp");

        let escape = execute_native_sync(
            "filesystem.read_file",
            &json!({ "path": "../../etc/passwd" }),
            &dir,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(escape["error"], "path_denied");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_and_repo_spine_cache_run_in_process() {
        let dir = std::env::temp_dir().join(format!("quel-native-spine-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = QuelStore::open_in_memory().unwrap();
        let state = NativeMcpState::new();

        let set_res = execute_native_sync(
            "memory.set",
            &json!({ "key": "arch", "value": "zero-idle-rust" }),
            &dir,
            Some(&store),
            &state,
        )
        .unwrap();
        assert_eq!(set_res["ok"], true);

        let get_res = execute_native_sync(
            "memory.get",
            &json!({ "key": "arch" }),
            &dir,
            Some(&store),
            &state,
        )
        .unwrap();
        assert_eq!(get_res["value"], "zero-idle-rust");

        let first = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &dir,
            Some(&store),
            &state,
        )
        .unwrap();
        assert_eq!(first["cached"], false);
        let second = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &dir,
            Some(&store),
            &state,
        )
        .unwrap();
        assert_eq!(second["cached"], true);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn native_fetch_blocks_loopback_and_private_ssrf() {
        let blocked = execute_native_fetch(&json!({ "url": "http://127.0.0.1:8080/admin" })).await;
        assert_eq!(blocked["error"], "ssrf_blocked");

        let blocked_rfc1918 =
            execute_native_fetch(&json!({ "url": "http://169.254.169.254/latest/meta-data" }))
                .await;
        assert_eq!(blocked_rfc1918["error"], "ssrf_blocked");
    }
}
