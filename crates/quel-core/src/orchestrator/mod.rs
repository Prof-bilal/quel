pub mod delegation;
pub mod mission;
pub mod onboarding;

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
