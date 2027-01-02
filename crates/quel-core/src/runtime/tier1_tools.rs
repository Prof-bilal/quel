//! Tier-1 Native Rust 6-Tool Agentic Loop (~2-4 MiB/agent, 0 Node/Python overhead).
//!
//! Provides the 6 core coding tools with **real F1 pre-execution approval gates** (blocking
//! BEFORE execution), Ask-on-Boundary `ro_allow_paths` for external read grants, scoped directory
//! edit allowlists, and fail-closed `WardenLocal` + `HeavyExecGate` shell execution:
//! 1. `read_file`
//! 2. `edit_patch`
//! 3. `glob`
//! 4. `rg_search`
//! 5. `run_shell`
//! 6. `repo_outline`

use crate::context::{RepoSpineReader, redact_secrets};
use crate::exec::{ExecPolicy, ExecRequest, ExecutionBackend, WardenLocal};
use crate::models::{ApprovalExecutionState, Bot, PermissionMode};
use crate::runtime::{ToolGuardDecision, guard_tool_call_for_bot};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const MAX_TOOL_READ_BYTES: usize = 64 * 1024;
const MAX_GLOB_RESULTS: usize = 100;
const MAX_RG_MATCHES: usize = 60;

/// Real F1 pre-execution approval decision returned BEFORE any mutating or boundary-crossing tool runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreExecApproval {
    Allow,
    AllowAndGrantReadRoot(PathBuf),
    Deny(String),
    Cancel,
}

/// Policy governing a Tier-1 native Rust agent's 6-tool execution loop.
#[derive(Debug, Clone)]
pub struct Tier1ToolPolicy {
    pub worktree_root: PathBuf,
    /// Ask-on-Boundary external read-only paths explicitly approved by the user for this session.
    pub ro_allow_paths: Vec<PathBuf>,
    /// Optional scoped directory allowlist for `edit_patch` (empty = anywhere inside worktree).
    pub edit_allow_dirs: Vec<PathBuf>,
    pub allow_shell: bool,
    pub allow_edits: bool,
    /// Effective permission mode enforced BEFORE any mutating or shell tool runs.
    pub permission_mode: PermissionMode,
}

impl Tier1ToolPolicy {
    pub fn for_bot(worktree_root: PathBuf, bot: &Bot) -> Self {
        Self {
            worktree_root,
            ro_allow_paths: Vec::new(),
            edit_allow_dirs: Vec::new(),
            allow_shell: bot.powers.run_shell,
            allow_edits: bot.powers.edit_worktree,
            permission_mode: PermissionMode::Manual,
        }
    }

    pub fn with_permission_mode(mut self, mode: PermissionMode) -> Self {
        self.permission_mode = mode;
        self
    }

    pub fn grant_ro_path(&mut self, path: PathBuf) {
        if let Ok(canon) = std::fs::canonicalize(&path)
            && !self.ro_allow_paths.contains(&canon)
        {
            self.ro_allow_paths.push(canon);
        }
    }
}

/// Compact JSON Schema definitions for the 6 Tier-1 native Rust tools (sent to OpenAI/Anthropic/Ollama).
pub fn tier1_tool_definitions() -> Value {
    json!([
        {
            "name": "read_file",
            "description": "Read a UTF-8 file inside the worktree (or Ask-on-Boundary approved external read path).",
            "input_schema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "integer", "minimum": 1 },
                    "end_line": { "type": "integer", "minimum": 1 }
                }
            }
        },
        {
            "name": "edit_patch",
            "description": "Apply an exact search-and-replace edit to a file strictly inside the worktree.",
            "input_schema": {
                "type": "object",
                "required": ["path", "target", "replacement"],
                "properties": {
                    "path": { "type": "string" },
                    "target": { "type": "string" },
                    "replacement": { "type": "string" }
                }
            }
        },
        {
            "name": "glob",
            "description": "Find files inside the worktree matching a substring or extension pattern.",
            "input_schema": {
                "type": "object",
                "required": ["pattern"],
                "properties": { "pattern": { "type": "string" } }
            }
        },
        {
            "name": "rg_search",
            "description": "Search UTF-8 text files inside the worktree for a case-insensitive query.",
            "input_schema": {
                "type": "object",
                "required": ["query"],
                "properties": { "query": { "type": "string" } }
            }
        },
        {
            "name": "run_shell",
            "description": "Execute a shell command inside fail-closed WardenLocal + global heavy build gate.",
            "input_schema": {
                "type": "object",
                "required": ["command"],
                "properties": { "command": { "type": "string" } }
            }
        },
        {
            "name": "repo_outline",
            "description": "Skeleton-first repository symbol outline via RepoSpine.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "filter": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 10, "maximum": 200 }
                }
            }
        }
    ])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tier1ToolCall {
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tier1ToolOutput {
    pub ok: bool,
    pub output: String,
    pub blocked_by_approval: bool,
    pub approval_state: ApprovalExecutionState,
}

/// Resolve a path for reading: returns `(canon_path, is_outside_worktree)`.
fn resolve_read_path(policy: &Tier1ToolPolicy, raw: &str) -> Result<(PathBuf, bool), String> {
    let root = std::fs::canonicalize(&policy.worktree_root)
        .map_err(|e| format!("invalid worktree root: {e}"))?;
    let p = Path::new(raw.trim());
    let cand = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let canon = std::fs::canonicalize(&cand)
        .map_err(|e| format!("file not found `{}`: {e}", raw.trim()))?;
    let in_worktree = canon.starts_with(&root);
    let in_ro_grants = policy.ro_allow_paths.iter().any(|g| canon.starts_with(g));
    Ok((canon, !(in_worktree || in_ro_grants)))
}

/// Resolve a path for editing: strictly confined inside `worktree_root` AND `edit_allow_dirs`.
fn resolve_edit_path(policy: &Tier1ToolPolicy, raw: &str) -> Result<PathBuf, String> {
    let root = std::fs::canonicalize(&policy.worktree_root)
        .map_err(|e| format!("invalid worktree root: {e}"))?;
    let p = Path::new(raw.trim());
    let cand = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let canon = std::fs::canonicalize(&cand)
        .map_err(|e| format!("edit target not found `{}`: {e}", raw.trim()))?;
    if !canon.starts_with(&root) {
        return Err(format!(
            "Warden worktree boundary denied edit outside `{}`: {}",
            root.display(),
            canon.display()
        ));
    }
    if !policy.edit_allow_dirs.is_empty() {
        let allowed = policy
            .edit_allow_dirs
            .iter()
            .filter_map(|d| std::fs::canonicalize(d).ok())
            .any(|d| canon.starts_with(&d));
        if !allowed {
            return Err(format!(
                "Scoped edit allowlist denied edit to `{}`",
                canon.display()
            ));
        }
    }
    Ok(canon)
}

/// Execute one Tier-1 native Rust tool call with **real F1 pre-execution approval gating**.
/// `approve_fn(tool_name, resolved_summary)` is called BEFORE any mutating or boundary-crossing
/// tool executes.
pub async fn execute_tier1_tool<F>(
    bot: &Bot,
    policy: &mut Tier1ToolPolicy,
    call: &Tier1ToolCall,
    mut approve_fn: F,
) -> Tier1ToolOutput
where
    F: FnMut(&str, &str) -> PreExecApproval,
{
    if let ToolGuardDecision::PermissionDenied { tool, reason } =
        guard_tool_call_for_bot(bot, &call.name, None)
    {
        return Tier1ToolOutput {
            ok: false,
            output: format!("PermissionDenied ({tool}): {reason}"),
            blocked_by_approval: true,
            approval_state: ApprovalExecutionState::Denied,
        };
    }

    match call.name.as_str() {
        "read_file" => {
            let raw = call
                .arguments
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let (canon, outside) = match resolve_read_path(policy, raw) {
                Ok(v) => v,
                Err(msg) => {
                    return Tier1ToolOutput {
                        ok: false,
                        output: msg,
                        blocked_by_approval: false,
                        approval_state: ApprovalExecutionState::Approved,
                    };
                }
            };
            if outside {
                match approve_fn(
                    "read_file (Ask-on-Boundary)",
                    &format!("External read outside worktree: {}", canon.display()),
                ) {
                    PreExecApproval::Allow => {}
                    PreExecApproval::AllowAndGrantReadRoot(grant) => {
                        policy.grant_ro_path(grant);
                    }
                    PreExecApproval::Deny(reason) => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: format!("External read denied: {reason}"),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Denied,
                        };
                    }
                    PreExecApproval::Cancel => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: "External read cancelled before execution".into(),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Cancelled,
                        };
                    }
                }
            }
            match std::fs::read(&canon) {
                Ok(bytes) => {
                    let slice = &bytes[..bytes.len().min(MAX_TOOL_READ_BYTES)];
                    let text = String::from_utf8_lossy(slice);
                    let start = call
                        .arguments
                        .get("start_line")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1)
                        .max(1) as usize;
                    let end = call
                        .arguments
                        .get("end_line")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as usize);
                    let body: String = text
                        .lines()
                        .enumerate()
                        .filter(|(i, _)| {
                            let ln = i + 1;
                            ln >= start && end.is_none_or(|e| ln <= e)
                        })
                        .map(|(i, l)| format!("{}: {l}", i + 1))
                        .collect::<Vec<_>>()
                        .join("\n");
                    Tier1ToolOutput {
                        ok: true,
                        output: redact_secrets(&body),
                        blocked_by_approval: false,
                        approval_state: ApprovalExecutionState::Approved,
                    }
                }
                Err(e) => Tier1ToolOutput {
                    ok: false,
                    output: e.to_string(),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
            }
        }
        "edit_patch" => {
            if !policy.allow_edits {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Bot lacks `edit_worktree` power".into(),
                    blocked_by_approval: true,
                    approval_state: ApprovalExecutionState::Denied,
                };
            }
            if policy.permission_mode == PermissionMode::Plan {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Edit denied before execution: Plan mode is read-only".into(),
                    blocked_by_approval: true,
                    approval_state: ApprovalExecutionState::Denied,
                };
            }
            let raw = call
                .arguments
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target = call
                .arguments
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let replacement = call
                .arguments
                .get("replacement")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let canon = match resolve_edit_path(policy, raw) {
                Ok(p) => p,
                Err(msg) => {
                    return Tier1ToolOutput {
                        ok: false,
                        output: msg,
                        blocked_by_approval: true,
                        approval_state: ApprovalExecutionState::Denied,
                    };
                }
            };
            // Real F1 pre-execution approval BEFORE writing to disk!
            if policy.permission_mode == PermissionMode::Manual {
                match approve_fn("edit_patch", &format!("Edit {}", canon.display())) {
                    PreExecApproval::Allow | PreExecApproval::AllowAndGrantReadRoot(_) => {}
                    PreExecApproval::Deny(reason) => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: format!("Edit denied before execution: {reason}"),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Denied,
                        };
                    }
                    PreExecApproval::Cancel => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: "Edit cancelled before execution".into(),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Cancelled,
                        };
                    }
                }
            }
            let Ok(existing) = std::fs::read_to_string(&canon) else {
                return Tier1ToolOutput {
                    ok: false,
                    output: format!("Could not read UTF-8 file `{}`", canon.display()),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                };
            };
            if target.is_empty() || !existing.contains(target) {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Target text not found in file (0 lines applied)".into(),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                };
            }
            let updated = existing.replacen(target, replacement, 1);
            match std::fs::write(&canon, updated) {
                Ok(()) => Tier1ToolOutput {
                    ok: true,
                    output: format!("Applied edit_patch to {}", canon.display()),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
                Err(e) => Tier1ToolOutput {
                    ok: false,
                    output: e.to_string(),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
            }
        }
        "glob" => {
            let pattern = call
                .arguments
                .get("pattern")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let mut hits = Vec::new();
            walk_worktree(&policy.worktree_root, &policy.worktree_root, &mut |rel| {
                if hits.len() >= MAX_GLOB_RESULTS {
                    return;
                }
                let lower = rel.to_ascii_lowercase();
                if pattern.is_empty() || lower.contains(pattern.trim_matches('*')) {
                    hits.push(rel.to_string());
                }
            });
            Tier1ToolOutput {
                ok: true,
                output: hits.join("\n"),
                blocked_by_approval: false,
                approval_state: ApprovalExecutionState::Approved,
            }
        }
        "rg_search" => {
            let query = call
                .arguments
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if query.is_empty() {
                return Tier1ToolOutput {
                    ok: false,
                    output: "empty search query".into(),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                };
            }
            let mut hits = Vec::new();
            let root = policy.worktree_root.clone();
            walk_worktree(&root, &root, &mut |rel| {
                if hits.len() >= MAX_RG_MATCHES {
                    return;
                }
                let full = root.join(rel);
                if let Ok(meta) = std::fs::metadata(&full)
                    && meta.len() > 256 * 1024
                {
                    return;
                }
                if let Ok(text) = std::fs::read_to_string(&full) {
                    for (idx, line) in text.lines().enumerate() {
                        if line.to_ascii_lowercase().contains(&query) {
                            hits.push(format!("{}:{}: {}", rel, idx + 1, line.trim()));
                            if hits.len() >= MAX_RG_MATCHES {
                                break;
                            }
                        }
                    }
                }
            });
            Tier1ToolOutput {
                ok: true,
                output: redact_secrets(&hits.join("\n")),
                blocked_by_approval: false,
                approval_state: ApprovalExecutionState::Approved,
            }
        }
        "run_shell" => {
            if !policy.allow_shell {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Bot lacks `run_shell` power".into(),
                    blocked_by_approval: true,
                    approval_state: ApprovalExecutionState::Denied,
                };
            }
            if policy.permission_mode == PermissionMode::Plan {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Shell command denied before execution: Plan mode is read-only".into(),
                    blocked_by_approval: true,
                    approval_state: ApprovalExecutionState::Denied,
                };
            }
            let cmd_str = call
                .arguments
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if cmd_str.is_empty() {
                return Tier1ToolOutput {
                    ok: false,
                    output: "empty shell command".into(),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                };
            }
            // Real F1 pre-execution approval BEFORE invoking WardenLocal!
            if matches!(
                policy.permission_mode,
                PermissionMode::Manual | PermissionMode::AutoAcceptEdits
            ) {
                match approve_fn("run_shell", cmd_str) {
                    PreExecApproval::Allow | PreExecApproval::AllowAndGrantReadRoot(_) => {}
                    PreExecApproval::Deny(reason) => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: format!("Shell command denied before execution: {reason}"),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Denied,
                        };
                    }
                    PreExecApproval::Cancel => {
                        return Tier1ToolOutput {
                            ok: false,
                            output: "Shell command cancelled before execution".into(),
                            blocked_by_approval: true,
                            approval_state: ApprovalExecutionState::Cancelled,
                        };
                    }
                }
            }
            let warden = WardenLocal::default_local();
            let req = ExecRequest {
                run_id: format!("tier1-{}", uuid::Uuid::new_v4().simple()),
                command: vec!["sh".into(), "-lc".into(), cmd_str.to_string()],
                policy: ExecPolicy::for_worktree(policy.worktree_root.clone()),
                requires_gpu: false,
                heavy_burst: false,
            };
            match warden.execute(req).await {
                Ok(out) => Tier1ToolOutput {
                    ok: out.exit_code == 0,
                    output: redact_secrets(&format!(
                        "exit={}\n{}{}",
                        out.exit_code, out.stdout, out.stderr
                    )),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
                Err(e) => Tier1ToolOutput {
                    ok: false,
                    output: format!("WardenLocal execution blocked/failed: {e}"),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
            }
        }
        "repo_outline" => {
            if !bot.powers.read_repo {
                return Tier1ToolOutput {
                    ok: false,
                    output: "Bot lacks `read_repo` power".into(),
                    blocked_by_approval: true,
                    approval_state: ApprovalExecutionState::Denied,
                };
            }
            let filter = call
                .arguments
                .get("filter")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let limit = call
                .arguments
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(60)
                .clamp(10, 200) as usize;
            match RepoSpineReader::new(&policy.worktree_root).query_skeleton(filter, limit) {
                Ok(rep) => Tier1ToolOutput {
                    ok: true,
                    output: redact_secrets(&rep.format_outline()),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
                Err(e) => Tier1ToolOutput {
                    ok: false,
                    output: redact_secrets(&e.to_string()),
                    blocked_by_approval: false,
                    approval_state: ApprovalExecutionState::Approved,
                },
            }
        }
        other => Tier1ToolOutput {
            ok: false,
            output: format!("unknown Tier-1 tool `{other}`"),
            blocked_by_approval: false,
            approval_state: ApprovalExecutionState::Unsupported,
        },
    }
}

/// Execute one Tier-1 native Rust tool call against a durable `QuelStore` approval ledger.
/// Atomically claims matching `Once` or `ScopedPersistent` grants bound to `(operation, target,
/// workspace_root, thread_id, bot.handle, policy.permission_mode, policy_digest)` BEFORE any
/// mutating or boundary-crossing tool executes. Fails closed on missing/expired/revoked/consumed/
/// mismatched grants or store errors.
pub async fn execute_tier1_tool_with_store(
    store: &crate::store::QuelStore,
    thread_id: &str,
    bot: &Bot,
    policy: &mut Tier1ToolPolicy,
    call: &Tier1ToolCall,
    now_unix: i64,
) -> Tier1ToolOutput {
    let permission_mode = policy.permission_mode;
    let ws = crate::security::normalize_approval_workspace(&policy.worktree_root.to_string_lossy());
    let policy_digest = crate::security::approval_policy_digest(
        &policy.worktree_root,
        &bot.handle,
        permission_mode,
        policy.allow_edits,
        policy.allow_shell,
        &[],
    );
    execute_tier1_tool(bot, policy, call, |tool_label, summary| {
        let (operation, target) = if tool_label.starts_with("read_file") {
            let path = summary
                .strip_prefix("External read outside worktree: ")
                .unwrap_or(summary)
                .trim()
                .to_string();
            (crate::security::ApprovalOperation::ExternalRead, path)
        } else if tool_label == "edit_patch" {
            let path = summary
                .strip_prefix("Edit ")
                .unwrap_or(summary)
                .trim()
                .to_string();
            (crate::security::ApprovalOperation::FileEdit, path)
        } else if tool_label == "run_shell" {
            (
                crate::security::ApprovalOperation::ShellCommand,
                summary.trim().to_string(),
            )
        } else {
            return PreExecApproval::Deny(format!("unsupported gated tool `{tool_label}`"));
        };
        let ctx = crate::security::ApprovalScopeContext {
            operation,
            normalized_target: target,
            workspace_root: ws.clone(),
            thread_id: thread_id.to_string(),
            bot_handle: bot.handle.clone(),
            permission_mode,
            policy_digest: policy_digest.clone(),
        };
        match crate::security::claim_thread_approval_grant(store, &ctx, now_unix) {
            Ok(crate::security::GrantCheckOutcome::Authorized { .. }) => PreExecApproval::Allow,
            Ok(other) => PreExecApproval::Deny(format!("durable approval required ({other:?})")),
            Err(err) => PreExecApproval::Deny(format!("approval store unavailable: {err}")),
        }
    })
    .await
}

fn walk_worktree(root: &Path, dir: &Path, visit: &mut impl FnMut(&str)) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".git" | "target" | "node_modules" | ".next" | "dist"
        ) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            walk_worktree(root, &path, visit);
        } else if let Ok(rel) = path.strip_prefix(root) {
            visit(&rel.to_string_lossy());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BotRole, PoolState};

    fn test_builder(wt: &Path) -> Bot {
        Bot {
            name: "Builder".into(),
            handle: "@builder".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Cold,
            runtime: "anthropic/native".into(),
            provider: "anthropic".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "high".into(),
            worktree: wt.to_string_lossy().into_owned(),
            rss_mib: 3.0,
            status_text: "Ready".into(),
            instructions: String::new(),
            powers: BotRole::CodingBuilder.default_powers(),
            avatar: "🤖".into(),
        }
    }

    #[tokio::test]
    async fn tier1_pre_exec_approval_blocks_edit_before_touching_disk() {
        let dir = std::env::temp_dir().join(format!("quel-t1-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.rs"), "fn main() {}\n").unwrap();

        let bot = test_builder(&dir);
        let mut policy = Tier1ToolPolicy::for_bot(dir.clone(), &bot);

        // 1. Denied pre-exec approval leaves disk untouched!
        let call = Tier1ToolCall {
            name: "edit_patch".into(),
            arguments: json!({
                "path": "main.rs",
                "target": "fn main() {}",
                "replacement": "fn main() { panic!(); }"
            }),
        };
        let denied = execute_tier1_tool(&bot, &mut policy, &call, |_, _| {
            PreExecApproval::Deny("user rejected".into())
        })
        .await;
        assert!(!denied.ok);
        assert!(denied.blocked_by_approval);
        assert_eq!(
            std::fs::read_to_string(dir.join("main.rs")).unwrap(),
            "fn main() {}\n"
        );

        // 2. Approved edit applies cleanly!
        let ok = execute_tier1_tool(&bot, &mut policy, &call, |_, _| PreExecApproval::Allow).await;
        assert!(ok.ok);
        assert!(
            std::fs::read_to_string(dir.join("main.rs"))
                .unwrap()
                .contains("panic!")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn tier1_ask_on_boundary_grants_external_ro_read() {
        let wt = std::env::temp_dir().join(format!("quel-t1-wt-{}", uuid::Uuid::new_v4()));
        let ext = std::env::temp_dir().join(format!("quel-t1-ext-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(ext.join("spec.md"), "External specification").unwrap();

        let bot = test_builder(&wt);
        let mut policy = Tier1ToolPolicy::for_bot(wt.clone(), &bot);
        let call = Tier1ToolCall {
            name: "read_file".into(),
            arguments: json!({ "path": ext.join("spec.md").to_string_lossy() }),
        };

        let denied = execute_tier1_tool(&bot, &mut policy, &call, |_, _| {
            PreExecApproval::Deny("outside worktree".into())
        })
        .await;
        assert!(!denied.ok);

        let granted = execute_tier1_tool(&bot, &mut policy, &call, |_, _| {
            PreExecApproval::AllowAndGrantReadRoot(ext.clone())
        })
        .await;
        assert!(granted.ok);
        assert!(granted.output.contains("External specification"));

        // Second read succeeds without needing approval because `ext` is now in `ro_allow_paths`.
        let cached = execute_tier1_tool(&bot, &mut policy, &call, |_, _| {
            panic!("should not prompt again after grant")
        })
        .await;
        assert!(cached.ok);

        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&ext);
    }
}
