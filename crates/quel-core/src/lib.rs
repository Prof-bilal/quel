pub mod auth;
pub mod commands;
pub mod context;
pub mod exec;
pub mod growth;
pub mod http;
pub mod lab;
pub mod lessons;
pub mod mcp_mux;
pub mod mock;
pub mod models;
pub mod orchestrator;
pub mod runtime;
pub mod scheduler;
pub mod secrets;
pub mod security;
pub mod skills;
pub mod store;
pub mod studio;
pub mod traits;
pub mod workflows;

pub use auth::{
    CLOUD_PROVIDER_SPECS, CloudProviderId, GEMINI_401_BACKOFF_SECS, OPENROUTER_KEYCHAIN_ALIAS,
    OpenRouterAuthOutcome, PkceChallenge, ProviderAuthKind, ProviderAuthSpec,
    build_openrouter_auth_url, complete_headless_openrouter_exchange,
    detect_cloudflare_account_id_via_wrangler, is_ssh_session, is_valid_cloudflare_account_id,
    open_provider_key_page, parse_wrangler_account_id, provider_auth_spec,
    run_openrouter_pkce_flow, validate_and_save_provider_key,
};
pub use commands::{
    SLASH_COMMANDS, SlashCommand, command_match_rank, filter_commands, find_command_exact,
};
pub use context::{
    AisSkillsLoader, CacheProvider, CompiledPrompt, CreateBotActionSpec, CreateBotPowersSpec,
    ExtractedCreateBots, ExtractedImageGen, QuelImageGenRequest, RepoSpineReader, SkillLoadOutcome,
    ToolObservation, build_creative_director_system_rule, build_role_boundary_prompt,
    build_attenuated_bot_from_spec, build_role_boundary_prompt_for_turn,
    build_validated_bot_from_spec, compile_cache_safe_prompt, compress_tool_output,
    extract_quel_create_bot_actions, extract_quel_image_gen_blocks, redact_secrets,
};
pub use exec::box_init::{
    TailscalePeer, discover_tailscale_linux_peers, parse_tailscale_status_json,
};
pub use exec::colab::{
    ColabBootstrapPlan, ColabStatus, bootstrap_install_colab_cli, colab_auth_command,
    colab_install_command, probe_colab_status,
};
pub use exec::{
    BackendError, COLAB_IDLE_STOP_SECS, ColabBurst, ExecOutput, ExecPolicy, ExecRequest,
    ExecutionBackend as CoreExecutionBackend, OffloadPolicy, PlacementDecision, PlacementRequest,
    QuelBoxSpec, SshQuelBox, WardenLocal, generate_oracle_cloud_init, generate_ssh_bootstrap_cmd,
    route_placement,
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
    CURATED_MCP_CATALOG, CapabilityMeta, McpCatalogCategory, McpCatalogEntry, QuelMcpMux,
    RECOMMENDED_MAX_ACTIVE_MCPS, catalog_entry_to_plugin, check_mcp_bloat_warning,
    filter_mcp_catalog, find_mcp_catalog_entry,
};
pub use models::*;
pub use orchestrator::{
    DelegationError, DelegationHandoff, MAX_DELEGATION_DEPTH, ProjectScanSummary,
    build_charter_status_context, build_delegation_handoff, build_kickoff_prompt,
    build_proactive_first_message, extract_completion_summary, extract_mentioned_bots,
    parse_ask_card_from_reply, scan_project_readonly, scan_project_readonly_light,
};
pub use runtime::custom_registry::{
    CustomAgentConfig, CustomApiFormat, CustomOutputMode, CustomProviderConfig, CustomRegistry,
    agents_path, custom_agent_allow_hosts, custom_agent_config, custom_provider_config,
    expand_agent_launch_args, expand_agent_template, load_custom_registry,
    load_custom_registry_from_dir, load_custom_registry_from_paths, providers_path,
    refresh_custom_registry_cache, render_agent_block, render_provider_block,
    upsert_custom_agent, upsert_custom_provider, validate_http_url, infer_api_format,
};
pub use runtime::model_sync::{
    ModelSyncReport, canonical_provider_key, fetch_remote_models_from_endpoint_result,
    sync_custom_provider_report, sync_models_for_provider_report_live,
    sync_models_for_provider_report_with_secrets,
};
pub use runtime::opencode_pool::{
    OpencodeEventState, SseParser, dispatch_opencode_pooled, find_bridge_bin,
    map_opencode_event, maybe_run_pool_bridge, parse_sse_text, pool_enabled, run_pool_bridge,
};
pub use runtime::memory_governor::{
    AgentKind, AgentMemoryGuard, MemoryGovernor, ReclaimEvent, global_memory_governor,
    idle_reclaim_secs, try_reclaim_pid_cgroup,
};
pub use runtime::pool::{
    ActiveTurnGuard, DaemonProtocol, LaunchFn, PoolDispatchOutcome, PoolKey, PooledDaemon,
    WorkspaceDaemonPool, daemon_pool_enabled, dispatch_acp_pooled_with_pool,
    dispatch_openai_compat_pooled_with_pool, global_workspace_pool,
};
pub use runtime::slm_boost::{boost_prompt_for_model, is_small_model, should_escalate_to_frontier};
pub use runtime::{
    CliSandbox, NativeHttpProvider, PermissionFlagStyle, PromptDelivery, RUNTIME_DESCRIPTORS,
    RuntimeDescriptor, STANDARD_TOOL_MANIFEST, StreamMode, ToolCategory, ToolGuardDecision,
    ToolSpec, UNSANDBOXED_BANNER, append_model_flag, append_permission_flags,
    apply_protective_child_env, build_launch_command,
    build_live_providers, build_live_providers_with_registry, default_model_for_provider,
    dispatch_cli_turn,
    dispatch_cli_turn_with_mode, dispatch_cli_turn_with_mode_and_session,
    dispatch_cli_turn_with_runner, dispatch_cli_turn_with_runner_and_session,
    filter_tool_manifest_for_bot, filter_tool_names_for_bot, find_in_path,
    format_runtime_model, guard_tool_call_for_bot, is_expired_session_error, is_non_coding_bot,
    load_local_skill_content, models_for_provider, native_http_provider_from_runtime,
    parse_warden_egress_blocked_line, probe_local_runtimes, protective_child_env_with,
    resolve_non_coding_native_route, resolve_non_coding_native_route_with, runtime_descriptor,
    safe_build_jobs, scan_local_skills,
    strip_runtime_prefix, sync_models_for_provider, sync_models_for_provider_with_secrets,
    tier1_http::{
        Tier1OllamaClient, stream_native_http_cancellable,
        stream_native_http_cancellable_with_key,
    },
};
pub use scheduler::SystemdUserScheduler;
pub use secrets::KeychainSecretStore;
pub use security::{
    DEV_NETWORK_ALLOW_HOSTS, GitHookSnapshot, SANDBOX_NETWORK_MODE_KV_KEY, SandboxNetworkMode,
    WardenError, WardenExecResult, WardenPolicySpec, WardenRunner,
    clear_workspace_warden_allow_hosts, is_valid_egress_host, list_workspace_warden_allow_hosts,
    load_sandbox_network_mode, load_workspace_warden_allow_hosts, persist_workspace_warden_allow_host,
    remove_workspace_warden_allow_host, save_sandbox_network_mode, warden_allow_hosts_kv_key,
};
pub use skills::{
    CreatedSkill, SkillDraft, create_skill_on_disk, render_skill_markdown, slugify_skill_name,
};
pub use store::QuelStore;
pub use studio::{
    AspectPreset, CLOUDFLARE_STUDIO_CATALOG, COLAB_STUDIO_CATALOG, CaptionBeat,
    CloudflareStudioBackend, ColabCliStudioBackend, CreativePowerKind,
    DEFAULT_HIGGSFIELD_REFERRAL_URL, ExportArtifact, FollowUpImageRoute, GEMINI_NANO_BANANA_3_ID,
    GEMINI_STUDIO_CATALOG, GeminiStudioBackend, HIGGSFIELD_CATALOG, HIGGSFIELD_CLI_PACKAGE,
    HIGGSFIELD_KEYCHAIN_ALIAS, HIGGSFIELD_MCP_URL, HiggsfieldAuthMode, HiggsfieldBackend,
    HostStudioRunner, ImageGenProvider, ImageStyleArchetype, LOCAL_STUDIO_CATALOG, LicenseClass,
    LocalStudioBackend, MediaBackend, MediaBackendError, MediaCostEstimate, MediaKind, MediaOutput,
    MediaRequest, NanoBananaModel, NanoBananaResult, PixelEditOp, PositioningBrief,
    REFERENCE_IMAGE_LOCK, ResolutionPreset, SafeZone, ShotKind, StoryboardScene, StoryboardShot,
    StudioBible, StudioModelEntry, StudioProject, StudioRouter, StudioRouterConfig, StudioTier,
    TtsEngine, VideoCreatorPlan, VideoGenProvider, VideoStylePreset, VisualAnchor, VoiceProfile,
    apply_pixel_edits_to_file, build_creative_director_prompt, build_dual_export_ffmpeg_args,
    build_keyframe_ffmpeg_args, build_videocreator_plan, classify_follow_up_image_edit,
    classify_image_archetype, classify_model_license, compile_karaoke_ass, detect_best_tts_engine,
    detect_video_style_preset, dimensions_for_aspect_ratio, direct_image_prompt,
    direct_image_prompt_with_refs, estimate_imagegen_cost, estimate_videogen_cost, format_ass_time,
    full_studio_catalog,
    generate_agnes_image_with_key,
    generate_cloudflare_flux_image, generate_cloudflare_flux_image_with_creds,
    generate_huggingface_flux_image, generate_huggingface_flux_image_with_token,
    generate_local_brand_svg_image, generate_nano_banana_image,
    generate_pollinations_flux_image, higgsfield_referral_url, is_svg_vector_request,
    parse_image_command_args, parse_vtt_to_beats, render_local_imagegen_svg,
    render_svg_string_to_png,
    resolve_gemini_api_key, resolve_image_aspect_ratio, sanitize_segment, scan_local_media_assets,
    scan_watch_folders_for_new_images, studio_project_root, validate_studio_path,
};
pub use traits::{ScheduledJob, SecretBackendKind, SecretError, SecretStore, TurnEvent};
pub use workflows::{
    STARTER_WORKFLOW_TEMPLATES, WorkflowTemplate, build_scheduled_job_from_nl,
    parse_natural_schedule,
};
