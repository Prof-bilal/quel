pub mod abilities;
pub mod auth;
pub mod commands;
pub mod companion;
pub mod context;
pub mod exec;
pub mod http;
pub mod lab;
pub mod lessons;
pub mod mcp_mux;
pub mod mock;
pub mod models;
pub mod orchestrator;
pub mod runtime;
pub mod scheduler;
pub mod security;
pub mod skills;
pub mod store;
pub mod studio;
pub mod traits;
pub mod workflows;

pub use auth::agent_login::{
    AGENT_LOGIN_SPECS, AgentLoginParsed, AgentLoginSpec, agent_login_spec, is_agent_login_error,
    open_agent_login_url, parse_agent_login_output, supported_agent_login_names,
};
pub use auth::{
    CLOUD_PROVIDER_SPECS, CloudProviderId, GEMINI_401_BACKOFF_SECS, McpOAuthOutcome,
    OAuthAuthorizationServerMeta, OAuthProtectedResourceMeta, OAuthTokenBundle,
    OPENROUTER_KEYCHAIN_ALIAS, OpenRouterAuthOutcome, PkceChallenge, ProviderAuthKind,
    ProviderAuthSpec, QUEL_CIMD_CLIENT_ID, auth_server_metadata_url, build_mcp_authorize_url,
    build_openrouter_auth_url, complete_headless_openrouter_exchange,
    detect_cloudflare_account_id_via_wrangler, detect_existing_cli_token,
    discover_mcp_oauth_metadata, ensure_valid_mcp_token, fetch_remote_mcp_tools, is_ssh_session,
    is_valid_cloudflare_account_id, mcp_oauth_keychain_alias, open_provider_key_page,
    parse_wrangler_account_id, protected_resource_metadata_url, provider_auth_spec,
    run_mcp_oauth_flow, run_openrouter_pkce_flow, validate_and_save_provider_key,
    validate_oauth_endpoint_url,
};
pub use commands::{
    CommandGroup, SLASH_COMMANDS, SlashCommand, command_is_destructive, command_match_rank,
    command_opens_modal, command_stub_phase, filter_commands, find_command_exact, grouped_commands,
    resolve_command_alias, rewrite_slash_line,
};
pub use context::prompt_compiler::{
    ThreadPreludeInput, compile_thread_prelude, summarize_messages_deterministic,
};
pub use context::{
    AisSkillsLoader, CacheProvider, CompiledPrompt, CreateBotActionSpec, CreateBotPowersSpec,
    ExtractedCreateBots, ExtractedImageGen, MAX_CAPTURED_OUTPUT_BYTES, QuelImageGenRequest,
    RepoSpineReader, SkillLoadOutcome, ToolObservation, build_attenuated_bot_from_spec,
    build_creative_director_system_rule, build_role_boundary_prompt,
    build_role_boundary_prompt_for_turn, build_validated_bot_from_spec, compile_cache_safe_prompt,
    compress_tool_output, extract_quel_create_bot_actions, extract_quel_image_gen_blocks,
    redact_secrets, truncate_utf8_bytes,
};
pub use exec::box_init::{
    TailscalePeer, discover_tailscale_linux_peers, parse_tailscale_status_json,
};
pub use exec::{
    BackendError, ExecOutput, ExecPolicy, ExecRequest, ExecutionBackend as CoreExecutionBackend,
    GPU_PROVIDER_CATALOG, GpuProviderSpec, GpuProviderTier, OffloadPolicy, PlacementDecision,
    PlacementRequest, QuelBoxSpec, SshConfigHost, SshQuelBox, VPS_PROVIDER_CATALOG, VpsConnectPath,
    VpsProviderCategory, VpsProviderSpec, WardenLocal, build_ollama_port_forward_args,
    default_quel_ssh_key_path, detect_installed_cloud_clis, discover_ssh_config_hosts,
    ensure_quel_ssh_key, ensure_quel_ssh_key_at, filter_gpu_providers, filter_vps_providers,
    find_gpu_provider, find_vps_provider, generate_colab_gpu_bridge_notebook,
    generate_oracle_cloud_init, generate_quel_pair_command, generate_ssh_bootstrap_cmd,
    parse_ssh_config_str, route_placement,
};
pub use http::{send_with_transient_retry, shared_http_client};
pub use lab::{
    CandidateResult, ModelCheckVerdict, RouteTier, TaskComplexity, evaluate_ab_match,
    route_model_tier,
};
pub use lessons::{
    ErrorRecoveryRule, Qlesson, default_lessons_dir, distill_session_to_qlesson,
    lookup_error_recovery, match_lessons_for_query, starter_lessons,
};
pub use mcp_mux::{
    CURATED_MCP_CATALOG, CapabilityMeta, DEFAULT_MCP_FREEZE_TTL_SECS, DEFAULT_MCP_IDLE_TTL_SECS,
    MCP_AUTH_TOKEN_ENV, McpAuthKind, McpBrand, McpCatalogCategory, McpCatalogEntry,
    McpCollectedCard, McpRuntimeTier, NATIVE_RUST_MCP_IDS, QuelMcpMux, RECOMMENDED_MAX_ACTIVE_MCPS,
    catalog_entry_to_plugin, check_mcp_bloat_warning, detect_mcp_server_from_tool_name,
    extract_mcp_cards_from_tool_calls, filter_mcp_catalog, find_mcp_catalog_entry,
    is_native_rust_mcp, maybe_run_mcp_bridge, mcp_brand_for, native_builtin_capabilities,
    summarize_mcp_result,
};
pub use models::*;
pub use orchestrator::mission::{
    MissionMode, MissionRunner, build_repo_pulse, detect_file_scope_overlap, max_parallel_bots,
};
pub use orchestrator::{
    DelegationError, DelegationHandoff, MAX_DELEGATION_DEPTH, ProjectScanSummary,
    VerificationVerdict, audit_research_citations, build_charter_status_context,
    build_delegation_handoff, build_kickoff_prompt, build_ops_dry_run_plan,
    build_proactive_first_message, extract_completion_summary, extract_mentioned_bots,
    parse_ask_card_from_reply, scan_project_readonly, scan_project_readonly_light,
    verify_coding_turn,
};
pub use runtime::budget_guard::{
    BudgetGuard, BudgetVerdict, ModelCostTier, TokenUsage, build_ephemeral_subagent_capsule,
    build_handover_note, build_rate_limit_checkpoint, estimate_cost_usd, is_rate_limit_error,
    parse_retry_after_secs, should_trigger_handover_compaction,
};
pub use runtime::build_gate::{
    BUILD_GATE_SHIM_DIR_ENV, BUILD_GATE_SOCK_ENV, BuildGateDaemon, BuildGateDecision,
    SHIMMED_BUILD_TOOLS, default_build_gate_socket_path, default_build_shim_dir,
    harden_docker_build_args, install_build_shims_into, maybe_run_build_gate_shim,
    resolve_real_tool_binary,
};
pub use runtime::cgroup_limits::{
    HostMemoryHealth, PerBotCgroupLimits, QUEL_AGENTS_SLICE_UNIT, QUEL_BUILDS_SLICE_UNIT,
    QUEL_SLICE_MEMORY_MAX_MIB, QUEL_SLICE_TASKS_MAX, QUEL_SLICE_UNIT, QUEL_TUI_SLICE_UNIT,
    QuelSliceKind, SliceInstallReport, detect_host_memory_health, enable_ksm_memory_merge,
    exit_status_looks_like_oom, install_quel_slice, install_quel_slice_into, protect_tui_oom_score,
    quel_slice_unit_path, systemd_user_unit_dir,
};
pub use runtime::custom_registry::{
    CustomAgentConfig, CustomApiFormat, CustomOutputMode, CustomProviderConfig, CustomRegistry,
    agents_path, custom_agent_allow_hosts, custom_agent_config, custom_provider_config,
    expand_agent_launch_args, expand_agent_template, infer_api_format, load_custom_registry,
    load_custom_registry_from_dir, load_custom_registry_from_paths, providers_path,
    refresh_custom_registry_cache, render_agent_block, render_provider_block, upsert_custom_agent,
    upsert_custom_provider, validate_http_url,
};
pub use runtime::exec_gate::{
    HeavyExecAcquired, HeavyExecCancelled, HeavyExecGate, HeavyExecPermit, HeavyExecWaiting,
    configured_heavy_exec_slots, global_heavy_exec_gate,
};
pub use runtime::memory_governor::{
    AgentKind, AgentMemoryGuard, MemoryGovernor, ReclaimEvent, global_memory_governor,
    idle_reclaim_secs, try_reclaim_pid_cgroup,
};
pub use runtime::model_sync::{
    ModelSyncReport, canonical_provider_key, fetch_remote_models_from_endpoint_result,
    sync_custom_provider_report, sync_models_for_provider_report_live,
    sync_models_for_provider_report_with_secrets,
};
pub use runtime::opencode_pool::{
    OpencodeEventState, SseParser, dispatch_opencode_pooled, find_bridge_bin, map_opencode_event,
    maybe_run_pool_bridge, parse_sse_text, pool_enabled, resolve_git_common_root, run_pool_bridge,
};
pub use runtime::pool::{
    ActiveTurnGuard, DaemonProtocol, DaemonState, LaunchFn, PoolDispatchOutcome, PoolKey,
    PooledDaemon, WorkspaceDaemonPool, daemon_pool_enabled, dispatch_acp_pooled_with_pool,
    dispatch_openai_compat_pooled_with_pool, global_workspace_pool,
};
pub use runtime::psi_guard::{
    BUILD_PREEMPTED_EXIT_CODE, PressureLevel, PsiBuildGuard, PsiSnapshot, global_psi_guard,
    parse_psi_str, recommended_build_jobs,
};
pub use runtime::scheduler::{
    AdmissionError, AdmissionPermit, AdmissionRequest, AgentRunState, AgentScheduler,
    LOCAL_TREE_BUDGET_MIB_ENV, MAX_ACTIVE_LOCAL_ENV, MAX_ACTIVE_REMOTE_ENV, MAX_QUEUE_LEN_ENV,
    MIN_HEADROOM_MIB_ENV, QueueReason, QueueTicket, QueuedItemSnapshot, ResumeCapability,
    SchedulerConfig, SchedulerSnapshot, WorkloadClass, global_agent_scheduler,
};
pub use runtime::slm_boost::{boost_prompt_for_model, is_small_model, should_escalate_to_frontier};
pub use runtime::snapshots::{
    ChangedFileKind, ChangedFileStat, DenialLoopBreaker, DiffHunk, MAX_CONSECUTIVE_DENIALS,
    TurnFilesSummary, WorktreeConflict, capture_pre_turn_snapshot, compute_files_changed_since,
    detect_cross_worktree_conflicts, load_file_diff_hunks, parse_unified_diff_hunks,
    revert_single_file, undo_turn_snapshot,
};
pub use runtime::worktree_leases::{
    BASE_WORKTREE_PORT, MAX_WORKTREE_SLOTS, acquire_worktree_lease, reap_orphaned_worktree_leases,
    worktree_lease_env,
};
pub use runtime::{
    ApprovalCapabilityReport, CliSandbox, NativeHttpProvider, PermissionFlagStyle, PromptDelivery,
    ProviderApprovalCapability, RUNTIME_DESCRIPTORS, RuntimeDescriptor, STANDARD_TOOL_MANIFEST,
    StreamMode, ToolCategory, ToolGuardDecision, ToolSpec, UNSANDBOXED_BANNER, append_model_flag,
    append_permission_flags, apply_protective_child_env, apply_runtime_sandbox_profile,
    approval_capability_for_runtime, build_launch_command, build_live_providers,
    build_live_providers_with_registry, clear_runtime_mount_cache, default_model_for_provider,
    dispatch_cli_turn, dispatch_cli_turn_with_mode, dispatch_cli_turn_with_mode_and_session,
    dispatch_cli_turn_with_runner, dispatch_cli_turn_with_runner_and_session,
    filter_tool_manifest_for_bot, filter_tool_names_for_bot, find_in_path, format_runtime_model,
    guard_tool_call_for_bot, is_expired_session_error, is_non_coding_bot, load_local_skill_content,
    models_for_provider, native_http_provider_from_runtime, parse_warden_egress_blocked_line,
    probe_local_runtimes, protective_child_env_with, provider_approval_capability_matrix,
    resolve_non_coding_native_route, resolve_non_coding_native_route_with, runtime_descriptor,
    safe_build_jobs, scan_local_skills, strip_runtime_prefix, sync_models_for_provider,
    sync_models_for_provider_with_secrets,
    tier1_http::{
        Tier1OllamaClient, stream_native_http_cancellable, stream_native_http_cancellable_with_key,
    },
    tier1_tools::{
        PreExecApproval, Tier1ToolCall, Tier1ToolOutput, Tier1ToolPolicy, execute_tier1_tool,
        execute_tier1_tool_with_store, tier1_tool_definitions,
    },
};
pub use scheduler::SystemdUserScheduler;
pub use security::{
    APPROVAL_POLICY_SCHEMA_VERSION, ApprovalGrantKind, ApprovalOperation, ApprovalRiskCard,
    ApprovalScopeContext, BlastRadius, DEFAULT_ONCE_GRANT_TTL_SECS, DEFAULT_SCOPED_GRANT_TTL_SECS,
    DEV_NETWORK_ALLOW_HOSTS, DurableApprovalGrant, GitHookSnapshot, GrantCheckOutcome,
    KeychainSecretStore, SANDBOX_NETWORK_MODE_KV_KEY, SandboxNetworkMode, ThreadAllowRule,
    ThreadApprovalAllowlist, WardenError, WardenExecResult, WardenPolicySpec, WardenRunner,
    approval_now_unix, approval_policy_digest, claim_thread_approval_grant,
    clear_thread_approval_allowlist, clear_workspace_warden_allow_hosts,
    command_has_shell_injection, is_valid_egress_host, list_workspace_warden_allow_hosts,
    load_sandbox_network_mode, load_thread_approval_allowlist, load_workspace_warden_allow_hosts,
    normalize_approval_workspace, persist_workspace_warden_allow_host, redact_turn_event,
    remove_workspace_warden_allow_host, safe_command_prefix, safe_git_command,
    sanitize_tui_escapes, save_sandbox_network_mode, save_thread_approval_allowlist,
    thread_approval_allowlist_kv_key, warden_allow_hosts_kv_key,
};
pub use skills::{
    CreatedSkill, SkillDraft, create_skill_on_disk, render_skill_markdown, slugify_skill_name,
};
pub use store::thread_engine::ThreadExport;
pub use store::{
    BudgetPolicyRecord, CachedMcpTool, MissionCheckpoint, QuelStore, RemoteBoxRecord,
    UsageLedgerEntry, WorktreeLease,
};
pub use studio::capture::{
    AbortFlag, CaptureApproval, CaptureDriver, CapturePlan, CaptureStep, CaptureTargetType,
    FocusRect, ManualGuidedSession, ShotEntry, ShotManifest, ShotMediaKind, driver_for,
    install_ctrl_c_abort, plan_digest, require_approval, run_capture,
};
pub use studio::{
    GEMINI_NANO_BANANA_3_MODEL, ImageCredentials, ImageGenOptions, ImageGenProvider,
    ImageGenRequest, MediaInboxImport, NanoBananaResult, OPENAI_GPT_IMAGE_MODEL, QuelStudioClient,
    RenderEvent, RenderEventCallback, STUDIO_TOOL_GENERATE_IMAGE, STUDIO_TOOL_GENERATE_VIDEO,
    STUDIO_TOOL_LIST_VIDEO_MODES, STUDIO_TOOL_RUN_LAUNCH_PACK, StudioReview, VIDEO_MODE_IDS,
    call_studio_tool, call_studio_tool_async, editorial_prompt_violation, generate_image,
    image_dimensions_for_aspect, import_media_inbox, is_known_video_mode, mcp_connect_hint,
    prompt_prefers_vector_template, resolve_video_mode_alias, run_launch_pack,
    setup_error as missing_studio_hint, shutdown_shared_studio,
};
pub use traits::{ScheduledJob, SecretBackendKind, SecretError, SecretStore, TurnEvent};
pub use workflows::{
    STARTER_WORKFLOW_TEMPLATES, WorkflowTemplate, build_scheduled_job_from_nl,
    parse_natural_schedule,
};
