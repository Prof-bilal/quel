mod contained_git;
pub mod delegation;
pub mod merge;
pub mod mission;
pub mod onboarding;
pub mod review;
pub mod split;
pub mod verifier;

pub use merge::{MergePreview, execute_merge, preview_merge};
pub use review::{
    JourneyVerdict, ReviewReport, check_prereq_verdict, check_verifier_write_path,
    run_review_preflight, validate_e2e_script_anti_cheat,
};
pub use split::{
    ConvergenceMode, MAX_READ_ONLY_WORKERS, MAX_RECEIPT_LINES, MAX_WRITE_WORKTREE_WORKERS,
    SplitKind, SplitMode, SplitPlan, SplitStep, SubAgentIsolation, black_box_verify_step,
    build_context_pack, build_default_roster, detect_natural_language_split_intent,
    resolve_worker_prompt_slots, synthesize_receipts, validate_and_normalize_plan,
    write_step_receipt,
};

pub use delegation::{
    DelegationError, DelegationHandoff, MAX_DELEGATION_DEPTH, build_delegation_handoff,
    extract_completion_summary, extract_mentioned_bots,
};
pub use mission::{
    MissionMode, MissionRunner, build_repo_pulse, detect_file_scope_overlap, max_parallel_bots,
};
pub use onboarding::{
    ProjectScanSummary, build_charter_status_context, build_kickoff_prompt,
    build_proactive_first_message, parse_ask_card_from_reply, scan_project_readonly,
    scan_project_readonly_light,
};
pub use verifier::{
    VerificationVerdict, audit_research_citations, build_ops_dry_run_plan, verify_coding_turn,
};
