use quel_core::{
    APPROVAL_POLICY_SCHEMA_VERSION, ApprovalExecutionState, ApprovalGrantKind, ApprovalOperation,
    ApprovalScopeContext, Bot, BotRole, DEFAULT_ONCE_GRANT_TTL_SECS, DEFAULT_SCOPED_GRANT_TTL_SECS,
    GrantCheckOutcome, PermissionMode, PoolState, QuelStore, ThreadApprovalAllowlist,
    Tier1ToolCall, Tier1ToolPolicy, approval_policy_digest, claim_thread_approval_grant,
    execute_tier1_tool_with_store, load_thread_approval_allowlist, normalize_approval_workspace,
    save_thread_approval_allowlist, thread_approval_allowlist_kv_key,
};
use serde_json::json;
use std::path::Path;
use std::sync::Arc;

fn test_bot(wt: &Path, handle: &str, role: BotRole) -> Bot {
    Bot {
        name: handle.trim_start_matches('@').into(),
        handle: handle.into(),
        role,
        pool: PoolState::Cold,
        runtime: "anthropic/native".into(),
        provider: "anthropic".into(),
        model: "claude-sonnet-4-6".into(),
        effort: "high".into(),
        worktree: wt.to_string_lossy().into_owned(),
        rss_mib: 3.0,
        status_text: "Ready".into(),
        instructions: String::new(),
        powers: role.default_powers(),
        avatar: "🤖".into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn scope_ctx(
    ws: &Path,
    thread_id: &str,
    bot_handle: &str,
    mode: PermissionMode,
    op: ApprovalOperation,
    target: &str,
    allow_edits: bool,
    allow_shell: bool,
) -> ApprovalScopeContext {
    ApprovalScopeContext {
        operation: op,
        normalized_target: target.to_string(),
        workspace_root: normalize_approval_workspace(&ws.to_string_lossy()),
        thread_id: thread_id.to_string(),
        bot_handle: bot_handle.to_string(),
        permission_mode: mode,
        policy_digest: approval_policy_digest(ws, bot_handle, mode, allow_edits, allow_shell, &[]),
    }
}

#[tokio::test]
async fn durable_grant_enforces_exact_scope_and_executes_only_when_authorized() {
    let dir = tempfile::tempdir().unwrap();
    let ws_a = dir.path().join("ws_a");
    let ws_b = dir.path().join("ws_b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let file_a = ws_a.join("allowed.txt");
    let file_b = ws_a.join("other.txt");
    let canary_b = ws_b.join("allowed.txt");
    std::fs::write(&file_a, "v0\n").unwrap();
    std::fs::write(&file_b, "untouched_other\n").unwrap();
    std::fs::write(&canary_b, "untouched_ws_b\n").unwrap();

    let store = QuelStore::open(dir.path().join("quel.db")).unwrap();
    let bot = test_bot(&ws_a, "@builder", BotRole::CodingBuilder);
    let now = 1_700_000_000i64;

    // 1. Without a grant in Manual mode, edit_patch is denied with zero side effects.
    let mut policy =
        Tier1ToolPolicy::for_bot(ws_a.clone(), &bot).with_permission_mode(PermissionMode::Manual);
    let edit_a = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({ "path": "allowed.txt", "target": "v0", "replacement": "v1" }),
    };
    let denied =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_a, now).await;
    assert!(!denied.ok);
    assert!(denied.blocked_by_approval);
    assert_eq!(denied.approval_state, ApprovalExecutionState::Denied);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v0\n");

    // 2. Persist a ScopedPersistent grant for file_a on (ws_a, thread-a, @builder, Manual).
    let ctx_a = scope_ctx(
        &ws_a,
        "thread-a",
        "@builder",
        PermissionMode::Manual,
        ApprovalOperation::FileEdit,
        &file_a.to_string_lossy(),
        true,
        true,
    );
    let mut list = ThreadApprovalAllowlist::new("thread-a");
    let grant = list
        .grant_scoped(
            &ctx_a,
            "approved edit (redacts sk-ant-api03-FAKEKEY12345678901234567890)",
            DEFAULT_SCOPED_GRANT_TTL_SECS,
            now,
        )
        .unwrap();
    assert!(!grant.reason.contains("FAKEKEY"));
    save_thread_approval_allowlist(&store, &list).unwrap();

    // Exact matching scope succeeds!
    let ok = execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_a, now + 1)
        .await;
    assert!(ok.ok, "expected authorized edit to succeed: {}", ok.output);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v1\n");

    // Repeated matching edit on same scope succeeds without re-prompting.
    let edit_a2 = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({ "path": "allowed.txt", "target": "v1", "replacement": "v2" }),
    };
    let ok2 =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_a2, now + 2)
            .await;
    assert!(ok2.ok);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2\n");

    // Different target file in same workspace is denied.
    let edit_other = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({ "path": "other.txt", "target": "untouched_other", "replacement": "x" }),
    };
    let denied_other =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_other, now + 3)
            .await;
    assert!(!denied_other.ok);
    assert_eq!(
        std::fs::read_to_string(&file_b).unwrap(),
        "untouched_other\n"
    );

    // Different thread (sibling thread-b) is denied.
    let edit_a3 = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({ "path": "allowed.txt", "target": "v2", "replacement": "v3" }),
    };
    let denied_thread =
        execute_tier1_tool_with_store(&store, "thread-b", &bot, &mut policy, &edit_a3, now + 4)
            .await;
    assert!(!denied_thread.ok);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2\n");

    // Different bot (@other) is denied.
    let other_bot = test_bot(&ws_a, "@other", BotRole::CodingBuilder);
    let denied_bot = execute_tier1_tool_with_store(
        &store,
        "thread-a",
        &other_bot,
        &mut policy,
        &edit_a3,
        now + 5,
    )
    .await;
    assert!(!denied_bot.ok);

    // Different workspace (ws_b) is denied; canary_b stays untouched.
    let mut policy_b =
        Tier1ToolPolicy::for_bot(ws_b.clone(), &bot).with_permission_mode(PermissionMode::Manual);
    let edit_ws_b = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({ "path": "allowed.txt", "target": "untouched_ws_b", "replacement": "x" }),
    };
    let denied_ws =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy_b, &edit_ws_b, now + 6)
            .await;
    assert!(!denied_ws.ok);
    assert_eq!(
        std::fs::read_to_string(&canary_b).unwrap(),
        "untouched_ws_b\n"
    );

    // Plan mode ceiling overrides any persisted grant.
    let mut plan_policy =
        Tier1ToolPolicy::for_bot(ws_a.clone(), &bot).with_permission_mode(PermissionMode::Plan);
    let denied_plan = execute_tier1_tool_with_store(
        &store,
        "thread-a",
        &bot,
        &mut plan_policy,
        &edit_a3,
        now + 7,
    )
    .await;
    assert!(!denied_plan.ok);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2\n");

    // Expiry blocks execution with zero side effects.
    let expired_at = now + DEFAULT_SCOPED_GRANT_TTL_SECS + 1;
    let denied_expired =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_a3, expired_at)
            .await;
    assert!(!denied_expired.ok);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2\n");

    // Revocation blocks execution immediately even before expiry.
    let mut loaded = load_thread_approval_allowlist(&store, "thread-a");
    assert!(loaded.revoke_grant(&grant.approval_id));
    save_thread_approval_allowlist(&store, &loaded).unwrap();
    let denied_revoked =
        execute_tier1_tool_with_store(&store, "thread-a", &bot, &mut policy, &edit_a3, now + 10)
            .await;
    assert!(!denied_revoked.ok);
    assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "v2\n");
}

#[tokio::test]
async fn once_only_grant_atomic_claim_prevents_concurrent_double_consumption_and_replay_after_restart()
 {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("quel.db");
    let store = Arc::new(QuelStore::open(&db_path).unwrap());
    let now = 1_700_000_000i64;

    let ctx = scope_ctx(
        &ws,
        "thread-once",
        "@builder",
        PermissionMode::Manual,
        ApprovalOperation::ShellCommand,
        "cargo test -p quel-core",
        true,
        true,
    );
    let mut list = ThreadApprovalAllowlist::new("thread-once");
    list.grant_once(&ctx, "single run", DEFAULT_ONCE_GRANT_TTL_SECS, now)
        .unwrap();
    save_thread_approval_allowlist(&store, &list).unwrap();

    // 8 concurrent claimers race for the single-use grant: strictly 1 wins!
    let mut handles = Vec::new();
    for _ in 0..8 {
        let store_c = Arc::clone(&store);
        let ctx_c = ctx.clone();
        handles.push(tokio::spawn(async move {
            claim_thread_approval_grant(&store_c, &ctx_c, now + 1).unwrap()
        }));
    }
    let mut wins = 0usize;
    let mut already_consumed = 0usize;
    for h in handles {
        match h.await.unwrap() {
            GrantCheckOutcome::Authorized {
                kind: ApprovalGrantKind::Once,
                ..
            } => wins += 1,
            GrantCheckOutcome::AlreadyConsumed => already_consumed += 1,
            other => panic!("unexpected concurrent claim outcome: {other:?}"),
        }
    }
    assert_eq!(wins, 1, "strictly one caller may consume a Once grant");
    assert_eq!(already_consumed, 7);

    // Reopen SQLite (simulated restart): replay MUST still fail with AlreadyConsumed!
    drop(store);
    let reopened = QuelStore::open(&db_path).unwrap();
    let replay = claim_thread_approval_grant(&reopened, &ctx, now + 2).unwrap();
    assert_eq!(replay, GrantCheckOutcome::AlreadyConsumed);
}

#[test]
fn legacy_corrupted_malformed_and_policy_changed_grants_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let store = QuelStore::open(dir.path().join("quel.db")).unwrap();
    let now = 1_700_000_000i64;

    // 1. Legacy v0/v1 untyped record (no schema_version, no workspace/bot/expiry/policy_digest).
    let legacy_key = thread_approval_allowlist_kv_key("legacy-thread");
    store
        .set_setting(
            &legacy_key,
            r#"{"thread_id":"legacy-thread","rules":[{"CommandPrefix":{"prefix":"cargo test"}}]}"#,
        )
        .unwrap();
    let migrated = load_thread_approval_allowlist(&store, "legacy-thread");
    assert_eq!(migrated.schema_version, APPROVAL_POLICY_SCHEMA_VERSION);
    assert!(
        migrated.rules.is_empty() && migrated.grants.is_empty(),
        "legacy untyped record must be invalidated conservatively on load"
    );

    // 2. Corrupted JSON fails closed.
    let corrupt_key = thread_approval_allowlist_kv_key("corrupt-thread");
    store
        .set_setting(&corrupt_key, "{not valid json!!!")
        .unwrap();
    let corrupt = load_thread_approval_allowlist(&store, "corrupt-thread");
    assert!(corrupt.grants.is_empty());

    // 3. Policy digest change invalidates previously valid durable grant.
    let ctx_v1 = scope_ctx(
        &ws,
        "policy-thread",
        "@builder",
        PermissionMode::Manual,
        ApprovalOperation::ShellCommand,
        "cargo test",
        true,
        true,
    );
    let mut list = ThreadApprovalAllowlist::new("policy-thread");
    list.grant_scoped(&ctx_v1, "test", DEFAULT_SCOPED_GRANT_TTL_SECS, now)
        .unwrap();
    save_thread_approval_allowlist(&store, &list).unwrap();

    // Bot loses edit_worktree power -> policy digest changes -> PolicyChanged denial!
    let ctx_changed = scope_ctx(
        &ws,
        "policy-thread",
        "@builder",
        PermissionMode::Manual,
        ApprovalOperation::ShellCommand,
        "cargo test",
        false,
        true,
    );
    let outcome = claim_thread_approval_grant(&store, &ctx_changed, now + 5).unwrap();
    assert_eq!(outcome, GrantCheckOutcome::PolicyChanged);

    // Chained/injected shell command can never match a persisted prefix grant.
    let ctx_injected = scope_ctx(
        &ws,
        "policy-thread",
        "@builder",
        PermissionMode::Manual,
        ApprovalOperation::ShellCommand,
        "cargo test && echo injected",
        true,
        true,
    );
    let injected_outcome = claim_thread_approval_grant(&store, &ctx_injected, now + 5).unwrap();
    assert_eq!(injected_outcome, GrantCheckOutcome::NoMatchingGrant);
}
