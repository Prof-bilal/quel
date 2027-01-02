use quel_core::{
    ApprovalExecutionState, Bot, BotRole, CliSandbox, PermissionMode, PoolState, PreExecApproval,
    ProviderApprovalCapability, Tier1ToolCall, Tier1ToolPolicy, WardenPolicySpec, WardenRunner,
    approval_capability_for_runtime, dispatch_cli_turn_with_runner_and_session, execute_tier1_tool,
    provider_approval_capability_matrix,
};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn test_bot(wt: &Path, role: BotRole) -> Bot {
    Bot {
        name: "Builder".into(),
        handle: "@builder".into(),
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

#[test]
fn approval_execution_state_labels_and_blocking_gate_semantics() {
    assert!(ApprovalExecutionState::PendingApproval.is_blocking_gate());
    for non_blocking in [
        ApprovalExecutionState::Approved,
        ApprovalExecutionState::Denied,
        ApprovalExecutionState::Running,
        ApprovalExecutionState::Cancelled,
        ApprovalExecutionState::Unsupported,
    ] {
        assert!(
            !non_blocking.is_blocking_gate(),
            "{non_blocking:?} must not be treated as a blocking gate"
        );
    }
    assert_eq!(
        ApprovalExecutionState::PendingApproval.label(),
        "pending_approval"
    );
    assert_eq!(ApprovalExecutionState::Approved.label(), "approved");
    assert_eq!(ApprovalExecutionState::Denied.label(), "denied");
    assert_eq!(ApprovalExecutionState::Running.label(), "running");
    assert_eq!(ApprovalExecutionState::Cancelled.label(), "cancelled");
    assert_eq!(ApprovalExecutionState::Unsupported.label(), "unsupported");
}

#[test]
fn provider_capability_matrix_never_claims_external_cli_is_genuinely_gated() {
    let matrix = provider_approval_capability_matrix();
    assert!(!matrix.is_empty());

    let tier1 = approval_capability_for_runtime("tier1-tools");
    assert_eq!(tier1.capability, ProviderApprovalCapability::GenuinelyGated);
    assert!(tier1.supports_cancel);
    assert!(tier1.pre_exec_policy_enforced);

    // External CLIs and pooled daemons must never claim GenuinelyGated UI tool approval.
    for obs in ["claude", "codex", "gemini", "devin", "opencode", "cline"] {
        let rep = approval_capability_for_runtime(obs);
        assert_eq!(
            rep.capability,
            ProviderApprovalCapability::Observational,
            "{obs} must be classified as Observational"
        );
        assert!(rep.supports_cancel);
    }

    // Plain-stream CLIs without structured tool events are Unsupported for per-tool UI approval.
    for plain in [
        "agy", "kiro", "qwen", "grok", "crush", "aider", "goose", "amp",
    ] {
        let rep = approval_capability_for_runtime(plain);
        assert_eq!(
            rep.capability,
            ProviderApprovalCapability::Unsupported,
            "{plain} must be classified as Unsupported"
        );
        assert!(rep.supports_cancel);
    }

    // Non-dispatchable CLIs are Unsupported and non-cancellable.
    for disabled in ["copilot", "cursor-agent", "kimi", "deepseek", "freebuff"] {
        let rep = approval_capability_for_runtime(disabled);
        assert_eq!(rep.capability, ProviderApprovalCapability::Unsupported);
        assert!(!rep.supports_cancel);
    }

    // Native HTTP streams execute no local tools; Unsupported for tool gating, cancellable.
    for native in [
        "openai/native",
        "anthropic/native",
        "gemini/native",
        "openrouter/native",
        "ollama",
    ] {
        let rep = approval_capability_for_runtime(native);
        assert_eq!(rep.capability, ProviderApprovalCapability::Unsupported);
        assert!(rep.supports_cancel);
    }
}

#[tokio::test]
async fn tier1_enforces_all_permission_modes_and_zero_exec_on_deny_or_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let target_file = dir.path().join("fixture.txt");
    std::fs::write(&target_file, "alpha\n").unwrap();

    let builder = test_bot(dir.path(), BotRole::CodingBuilder);
    let edit_call = Tier1ToolCall {
        name: "edit_patch".into(),
        arguments: json!({
            "path": "fixture.txt",
            "target": "alpha",
            "replacement": "beta"
        }),
    };
    let shell_call = Tier1ToolCall {
        name: "run_shell".into(),
        arguments: json!({ "command": "echo should_not_run > sentinel.txt" }),
    };

    // 1. Plan mode: denies edits and shell before calling approve_fn or touching disk.
    let mut plan_policy = Tier1ToolPolicy::for_bot(dir.path().to_path_buf(), &builder)
        .with_permission_mode(PermissionMode::Plan);
    let prompts = AtomicUsize::new(0);
    let out = execute_tier1_tool(&builder, &mut plan_policy, &edit_call, |_, _| {
        prompts.fetch_add(1, Ordering::SeqCst);
        PreExecApproval::Allow
    })
    .await;
    assert!(!out.ok);
    assert!(out.blocked_by_approval);
    assert_eq!(out.approval_state, ApprovalExecutionState::Denied);
    assert_eq!(prompts.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), "alpha\n");

    let out_shell = execute_tier1_tool(&builder, &mut plan_policy, &shell_call, |_, _| {
        prompts.fetch_add(1, Ordering::SeqCst);
        PreExecApproval::Allow
    })
    .await;
    assert!(!out_shell.ok);
    assert!(out_shell.blocked_by_approval);
    assert_eq!(out_shell.approval_state, ApprovalExecutionState::Denied);
    assert!(!dir.path().join("sentinel.txt").exists());

    // 2. Manual mode: Deny and Cancel both prevent execution completely.
    let mut manual_policy = Tier1ToolPolicy::for_bot(dir.path().to_path_buf(), &builder)
        .with_permission_mode(PermissionMode::Manual);
    let denied = execute_tier1_tool(&builder, &mut manual_policy, &edit_call, |_, _| {
        PreExecApproval::Deny("not authorized".into())
    })
    .await;
    assert!(!denied.ok);
    assert!(denied.blocked_by_approval);
    assert_eq!(denied.approval_state, ApprovalExecutionState::Denied);
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), "alpha\n");

    let cancelled = execute_tier1_tool(&builder, &mut manual_policy, &edit_call, |_, _| {
        PreExecApproval::Cancel
    })
    .await;
    assert!(!cancelled.ok);
    assert!(cancelled.blocked_by_approval);
    assert_eq!(cancelled.approval_state, ApprovalExecutionState::Cancelled);
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), "alpha\n");

    let cancelled_shell = execute_tier1_tool(&builder, &mut manual_policy, &shell_call, |_, _| {
        PreExecApproval::Cancel
    })
    .await;
    assert!(!cancelled_shell.ok);
    assert!(cancelled_shell.blocked_by_approval);
    assert_eq!(
        cancelled_shell.approval_state,
        ApprovalExecutionState::Cancelled
    );
    assert!(!dir.path().join("sentinel.txt").exists());

    // 3. AutoAcceptEdits: authorized Builder edits execute without prompt, but shell still gates.
    let mut auto_policy = Tier1ToolPolicy::for_bot(dir.path().to_path_buf(), &builder)
        .with_permission_mode(PermissionMode::AutoAcceptEdits);
    let shell_denied = execute_tier1_tool(&builder, &mut auto_policy, &shell_call, |_, _| {
        PreExecApproval::Deny("shell requires approval".into())
    })
    .await;
    assert!(!shell_denied.ok);
    assert_eq!(shell_denied.approval_state, ApprovalExecutionState::Denied);
    assert!(!dir.path().join("sentinel.txt").exists());

    let auto_edit = execute_tier1_tool(&builder, &mut auto_policy, &edit_call, |_, _| {
        panic!("AutoAcceptEdits should not prompt for authorized in-worktree edit");
    })
    .await;
    assert!(auto_edit.ok);
    assert_eq!(auto_edit.approval_state, ApprovalExecutionState::Approved);
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), "beta\n");

    // 4. Read-only Reviewer bot ceiling holds even in FullAccess mode.
    let reviewer = test_bot(dir.path(), BotRole::Reviewer);
    let mut ro_policy = Tier1ToolPolicy::for_bot(dir.path().to_path_buf(), &reviewer)
        .with_permission_mode(PermissionMode::FullAccess);
    let ro_edit = execute_tier1_tool(&reviewer, &mut ro_policy, &edit_call, |_, _| {
        PreExecApproval::Allow
    })
    .await;
    assert!(!ro_edit.ok);
    assert!(ro_edit.blocked_by_approval);
    assert_eq!(ro_edit.approval_state, ApprovalExecutionState::Denied);
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), "beta\n");

    // 5. External read Ask-on-Boundary still gates even in FullAccess mode.
    let ext = tempfile::tempdir().unwrap();
    let ext_file = ext.path().join("secret.txt");
    std::fs::write(&ext_file, "external").unwrap();
    let ext_read = Tier1ToolCall {
        name: "read_file".into(),
        arguments: json!({ "path": ext_file.to_string_lossy() }),
    };
    let mut full_policy = Tier1ToolPolicy::for_bot(dir.path().to_path_buf(), &builder)
        .with_permission_mode(PermissionMode::FullAccess);
    let ext_cancelled = execute_tier1_tool(&builder, &mut full_policy, &ext_read, |_, _| {
        PreExecApproval::Cancel
    })
    .await;
    assert!(!ext_cancelled.ok);
    assert!(ext_cancelled.blocked_by_approval);
    assert_eq!(
        ext_cancelled.approval_state,
        ApprovalExecutionState::Cancelled
    );
}

#[tokio::test]
async fn unsupported_providers_fail_closed_in_manual_mode_across_resume_retry_and_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let canary = dir.path().join("canary.txt");
    std::fs::write(&canary, "untouched\n").unwrap();

    // Builder policy with full write + shell powers: Manual mode MUST still strip them
    // and refuse providers without a verified read-only planning adapter or ACP gate.
    let mut policy = WardenPolicySpec::for_worktree(Vec::new(), dir.path().to_path_buf());
    policy.run_shell = true;
    let sandbox = CliSandbox::new(dir.path().to_path_buf(), policy);
    let runner = WardenRunner::new("/nonexistent/warden-fail-closed-check", dir.path());

    for runtime in [
        "codex", "kiro", "qwen", "grok", "crush", "aider", "goose", "amp", "devin",
    ] {
        for (mode, resume) in [
            (PermissionMode::Manual, None),
            (PermissionMode::Manual, Some("stale-session-id")),
            (PermissionMode::Plan, Some("stale-session-id")),
            // Second retry turn in Manual mode after refusal: must still fail closed.
            (PermissionMode::Manual, None),
        ] {
            let (tx, _rx) = mpsc::channel(8);
            let err = dispatch_cli_turn_with_runner_and_session(
                &runner,
                runtime,
                "default",
                "low",
                "",
                "modify canary.txt",
                &sandbox,
                mode,
                resume,
                tx,
                CancellationToken::new(),
            )
            .await
            .expect_err("unsupported provider must fail closed in Manual/Plan mode");
            let msg = err.to_string();
            assert!(
                msg.contains("Unsupported read-only CLI turn")
                    || msg.contains("Unsupported read-only HTTP daemon turn"),
                "{runtime} ({mode:?}, resume={resume:?}) must fail closed before spawn, got: {msg}"
            );
        }
    }

    assert_eq!(std::fs::read_to_string(&canary).unwrap(), "untouched\n");
}
