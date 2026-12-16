pub mod delegation;
pub mod onboarding;

pub use delegation::{
    DelegationError, DelegationHandoff, MAX_DELEGATION_DEPTH, build_delegation_handoff,
    extract_mentioned_bots,
};
pub use onboarding::{
    ProjectScanSummary, build_charter_status_context, build_proactive_first_message,
    scan_project_readonly,
};
