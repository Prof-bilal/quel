use quel_mux::PtySessionSnapshot;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Read-only planning & analysis (no file writes or shell mutations).
    Plan,
    /// Ask on every file edit or shell command.
    Manual,
    /// Auto-accept file edits inside worktree; ask only on shell commands / risky tools.
    #[default]
    AutoAcceptEdits,
    /// Auto-accept edits + shell inside Warden sandbox.
    FullAccess,
}

impl PermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Manual => "manual",
            Self::AutoAcceptEdits => "auto-accept-edits",
            Self::FullAccess => "full-access",
        }
    }

    pub fn badge_label(self) -> &'static str {
        match self {
            Self::Plan => "⏸ plan",
            Self::Manual => "✋ manual",
            Self::AutoAcceptEdits => "⏵⏵ accept edits",
            Self::FullAccess => "⚡ full access",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Plan => Self::Manual,
            Self::Manual => Self::AutoAcceptEdits,
            Self::AutoAcceptEdits => Self::FullAccess,
            Self::FullAccess => Self::Plan,
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "plan" | "readonly" | "read-only" => Some(Self::Plan),
            "manual" | "approve" | "approve-edits" | "ask" => Some(Self::Manual),
            "auto" | "auto-edit" | "auto-edits" | "auto-accept" | "auto-accept-edits"
            | "auto_accept_edits" | "autoacceptedits" => Some(Self::AutoAcceptEdits),
            "full" | "full-access" | "full_access" | "fullaccess" | "yolo" | "bypass" => {
                Some(Self::FullAccess)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Entry,
    TeamChat,
    DirectChat { bot_handle: String },
    Approve,
    Pty { bot_handle: String },
    Playground { session_id: String },
    Board,
    Vault,
    Plugins,
    Skills,
    Workflows,
    Lab,
    Providers,
    Settings,
    Connect,
    Lessons,
    DevStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComputeTarget {
    Local,
    VpsQuelBox,
    ColabBurst,
    AutoOffload,
}

impl ComputeTarget {
    pub const ALL: &'static [ComputeTarget] = &[
        ComputeTarget::Local,
        ComputeTarget::VpsQuelBox,
        ComputeTarget::ColabBurst,
        ComputeTarget::AutoOffload,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ComputeTarget::Local => "Local (Warden)",
            ComputeTarget::VpsQuelBox => "VPS (quel-box · 24/7)",
            ComputeTarget::ColabBurst => "Colab (GPU Burst · 5m auto-stop)",
            ComputeTarget::AutoOffload => "Auto (Local -> VPS / Colab)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ComputeTarget::Local => ComputeTarget::VpsQuelBox,
            ComputeTarget::VpsQuelBox => ComputeTarget::ColabBurst,
            ComputeTarget::ColabBurst => ComputeTarget::AutoOffload,
            ComputeTarget::AutoOffload => ComputeTarget::Local,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoolState {
    Hot,
    Warm,
    Cold,
    Tier1,
}

impl PoolState {
    pub fn label(self) -> &'static str {
        match self {
            PoolState::Hot => "Hot",
            PoolState::Warm => "Warm",
            PoolState::Cold => "Cold",
            PoolState::Tier1 => "Tier-1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotRole {
    CodingBuilder,
    Reviewer,
    ResearchRea,
    GrowthBot,
    OpsEngineer,
    Custom,
}

pub const AVATAR_PRESETS: &[(&str, &str)] = &[
    ("⚡", "Builder · Lightning"),
    ("🎨", "Studio / Design · Palette"),
    ("🔬", "Research · Microscope"),
    ("🛡", "Reviewer / Security · Shield"),
    ("◈", "Lead / Coordinator · Diamond"),
    ("🤖", "Custom · Robot"),
    ("🚀", "Launch · Rocket"),
    ("🧠", "Architect · Brain"),
    ("🦊", "Agile · Fox"),
    ("🦉", "Auditor · Owl"),
    ("⚙", "Systems · Gear"),
    ("✦", "Creative · Spark"),
];

impl BotRole {
    pub const ALL: &'static [BotRole] = &[
        BotRole::CodingBuilder,
        BotRole::Reviewer,
        BotRole::ResearchRea,
        BotRole::GrowthBot,
        BotRole::OpsEngineer,
        BotRole::Custom,
    ];

    pub fn default_avatar(self) -> &'static str {
        match self {
            BotRole::CodingBuilder => "⚡",
            BotRole::Reviewer => "🛡",
            BotRole::ResearchRea => "🔬",
            BotRole::GrowthBot => "🎨",
            BotRole::OpsEngineer => "⚙",
            BotRole::Custom => "🤖",
        }
    }

    pub fn default_avatar_for_bot(self, handle: &str) -> &'static str {
        let lower = handle.to_lowercase();
        if lower.contains("lead")
            || lower.contains("coord")
            || lower.contains("ceo")
            || lower.contains("cto")
            || lower.contains("arch")
        {
            "◈"
        } else {
            self.default_avatar()
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BotRole::CodingBuilder => "Coding Builder",
            BotRole::Reviewer => "Reviewer & Security",
            BotRole::ResearchRea => "Research / REA",
            BotRole::GrowthBot => "/market-yourself Growth Bot",
            BotRole::OpsEngineer => "VPS / DevOps Engineer",
            BotRole::Custom => "Custom Specialist",
        }
    }

    pub fn default_rules(self) -> &'static str {
        match self {
            BotRole::CodingBuilder => {
                "Keep diffs minimal, run cargo check + tests before reporting done.\nFollow taste.rs: flat crisp UI, zero idle CPU, no telemetry."
            }
            BotRole::Reviewer => {
                "Audit diffs for correctness, license compliance (MIT/Apache-2.0 only), and Warden policy violations."
            }
            BotRole::ResearchRea => {
                "Tag every finding as Observed, Inferred, or Unknown with exact file/line or source citations."
            }
            BotRole::GrowthBot => {
                "Draft crisp developer-first posts from real shipped diffs. Never invent metrics. Respect daily drip cap."
            }
            BotRole::OpsEngineer => {
                "Follow strict VPS protocol: dry-run -> diff -> Warden HITL approval -> execute -> health-check over SshQuelBox."
            }
            BotRole::Custom => "Follow project conventions and ask before destructive actions.",
        }
    }

    pub fn default_powers(self) -> BotPowers {
        match self {
            BotRole::CodingBuilder => BotPowers {
                read_repo: true,
                edit_worktree: true,
                run_shell: true,
                shared_mcp: true,
                web_trend_radar: false,
                social_mode: SocialPublishMode::DraftAndApprove,
                daily_publish_cap: 3,
                imagegen: false,
                videogen: false,
                videocreator: false,
            },
            BotRole::Reviewer => BotPowers {
                read_repo: true,
                edit_worktree: false,
                run_shell: false,
                shared_mcp: true,
                web_trend_radar: false,
                social_mode: SocialPublishMode::ReadOnly,
                daily_publish_cap: 0,
                imagegen: false,
                videogen: false,
                videocreator: false,
            },
            BotRole::ResearchRea => BotPowers {
                read_repo: true,
                edit_worktree: false,
                run_shell: false,
                shared_mcp: true,
                web_trend_radar: true,
                social_mode: SocialPublishMode::ReadOnly,
                daily_publish_cap: 0,
                imagegen: false,
                videogen: false,
                videocreator: false,
            },
            BotRole::GrowthBot => BotPowers {
                read_repo: true,
                edit_worktree: false,
                run_shell: false,
                shared_mcp: true,
                web_trend_radar: true,
                social_mode: SocialPublishMode::DraftAndApprove,
                daily_publish_cap: 3,
                imagegen: true,
                videogen: true,
                videocreator: true,
            },
            BotRole::OpsEngineer => BotPowers {
                read_repo: true,
                edit_worktree: false,
                run_shell: true,
                shared_mcp: true,
                web_trend_radar: false,
                social_mode: SocialPublishMode::ReadOnly,
                daily_publish_cap: 0,
                imagegen: false,
                videogen: false,
                videocreator: false,
            },
            BotRole::Custom => BotPowers::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrainTier {
    Tier1Native,
    Tier2Claude,
    Tier2Codex,
    Tier2Devin,
    Tier2Gemini,
}

impl BrainTier {
    pub const ALL: &'static [BrainTier] = &[
        BrainTier::Tier1Native,
        BrainTier::Tier2Claude,
        BrainTier::Tier2Codex,
        BrainTier::Tier2Devin,
        BrainTier::Tier2Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BrainTier::Tier1Native => "Tier-1 Native Rust API / Ollama (~4 MiB)",
            BrainTier::Tier2Claude => "Tier-2 External PTY: claude (Hot/Warm/Cold pool)",
            BrainTier::Tier2Codex => "Tier-2 External PTY: codex (Hot/Warm/Cold pool)",
            BrainTier::Tier2Devin => "Tier-2 External ACP: devin acp",
            BrainTier::Tier2Gemini => "Tier-2 External PTY: gemini",
        }
    }

    pub fn short_runtime(self) -> &'static str {
        match self {
            BrainTier::Tier1Native => "ollama/native",
            BrainTier::Tier2Claude => "claude",
            BrainTier::Tier2Codex => "codex",
            BrainTier::Tier2Devin => "devin acp",
            BrainTier::Tier2Gemini => "gemini",
        }
    }

    pub fn default_pool(self) -> PoolState {
        match self {
            BrainTier::Tier1Native => PoolState::Tier1,
            _ => PoolState::Hot,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocialPublishMode {
    ReadOnly,
    DraftAndApprove,
    ScopedAuto,
}

impl SocialPublishMode {
    pub fn label(self) -> &'static str {
        match self {
            SocialPublishMode::ReadOnly => "ReadOnly",
            SocialPublishMode::DraftAndApprove => "Draft & Approve",
            SocialPublishMode::ScopedAuto => "Scoped Auto (cap: 3/day)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            SocialPublishMode::ReadOnly => SocialPublishMode::DraftAndApprove,
            SocialPublishMode::DraftAndApprove => SocialPublishMode::ScopedAuto,
            SocialPublishMode::ScopedAuto => SocialPublishMode::ReadOnly,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotPowers {
    pub read_repo: bool,
    pub edit_worktree: bool,
    pub run_shell: bool,
    pub shared_mcp: bool,
    pub web_trend_radar: bool,
    pub social_mode: SocialPublishMode,
    pub daily_publish_cap: u8,
    #[serde(default)]
    pub imagegen: bool,
    #[serde(default)]
    pub videogen: bool,
    #[serde(default)]
    pub videocreator: bool,
}

impl Default for BotPowers {
    fn default() -> Self {
        Self {
            read_repo: true,
            edit_worktree: true,
            run_shell: true,
            shared_mcp: true,
            web_trend_radar: false,
            social_mode: SocialPublishMode::DraftAndApprove,
            daily_publish_cap: 3,
            imagegen: false,
            videogen: false,
            videocreator: false,
        }
    }
}

fn default_effort() -> String {
    "high".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bot {
    pub name: String,
    pub handle: String,
    pub role: BotRole,
    pub pool: PoolState,
    pub runtime: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_effort")]
    pub effort: String,
    pub worktree: String,
    pub rss_mib: f32,
    pub status_text: String,
    pub instructions: String,
    pub powers: BotPowers,
    #[serde(default)]
    pub avatar: String,
}

impl Bot {
    pub fn resolved_avatar(&self) -> &str {
        if self.avatar.trim().is_empty() {
            self.role.default_avatar_for_bot(&self.handle)
        } else {
            self.avatar.trim()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadArtifact {
    pub id: String,
    pub thread_id: String,
    pub path: String,
    pub kind: String,
    pub prompt: String,
    pub style_type: String,
    pub provider: String,
    pub parent_artifact_id: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceThread {
    pub id: String,
    pub project_path: String,
    pub default_bot_handle: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub owner_bot_id: String,
    #[serde(default)]
    pub parent_thread_id: String,
    #[serde(default)]
    pub mission_task_id: String,
    #[serde(default)]
    pub compacted_summary: String,
    #[serde(default)]
    pub compacted_through_seq: i64,
    #[serde(default)]
    pub rewind_seq: i64,
    #[serde(default = "default_thread_kind")]
    pub thread_kind: String,
    #[serde(default)]
    pub pin_count: usize,
}

fn default_thread_kind() -> String {
    "main".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mission {
    pub id: String,
    pub project_path: String,
    pub owner_bot_id: String,
    pub mode: String,
    pub goal: String,
    pub status: String,
    pub brief: String,
    pub repo_pulse: String,
    #[serde(default)]
    pub done_checks: Vec<String>,
    #[serde(default)]
    pub non_goals: Vec<String>,
    pub locked: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionTask {
    pub id: String,
    pub mission_id: String,
    pub title: String,
    pub bot_handle: String,
    pub thread_id: String,
    pub worktree_path: String,
    pub file_scope: String,
    pub status: String,
    pub race_group: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for WorkspaceThread {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_path: String::new(),
            default_bot_handle: String::new(),
            title: String::new(),
            created_at: 0,
            updated_at: 0,
            owner_bot_id: String::new(),
            parent_thread_id: String::new(),
            mission_task_id: String::new(),
            compacted_summary: String::new(),
            compacted_through_seq: 0,
            rewind_seq: 0,
            thread_kind: default_thread_kind(),
            pin_count: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Project {
    pub name: String,
    pub path: String,
    pub branch: String,
    pub active_bots: usize,
}

#[derive(Debug, Clone)]
pub struct RuntimeStatus {
    pub name: String,
    pub version: String,
    pub detected: bool,
    pub latency_ms: u32,
    pub tier: String,
}

#[derive(Debug, Clone)]
pub struct AskQuestionCard {
    pub id: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub selected: usize,
    pub answered: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallRecord {
    pub name: String,
    pub summary: String,
    pub ok: Option<bool>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub sender: String,
    pub handle: String,
    pub timestamp: String,
    pub body: String,
    pub thinking: Option<String>,
    pub thinking_expanded: bool,
    pub tool_calls: Vec<ToolCallRecord>,
    pub duration_ms: Option<u64>,
    pub ask_card: Option<AskQuestionCard>,
    pub is_user: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalExecutionState {
    /// Execution is genuinely blocked before starting until explicit user authorization.
    PendingApproval,
    /// User explicitly approved the held operation.
    Approved,
    /// User explicitly denied the held operation; execution did not occur.
    Denied,
    /// Observational: provider started execution before Quel received the event (not held by UI).
    Running,
    /// Execution or pending approval was cancelled before or during execution.
    Cancelled,
    /// Provider or transport does not support pre-execution interactive approval gating.
    Unsupported,
}

impl ApprovalExecutionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::PendingApproval => "pending_approval",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::Running => "running",
            Self::Cancelled => "cancelled",
            Self::Unsupported => "unsupported",
        }
    }

    /// Returns `true` only when execution is genuinely blocked waiting for user authorization.
    pub fn is_blocking_gate(self) -> bool {
        matches!(self, Self::PendingApproval)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone)]
pub struct ApprovalItem {
    pub id: String,
    pub bot_handle: String,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub command_or_path: String,
    pub diff_lines: Vec<String>,
    pub warden_policy: Vec<String>,
    pub status: ApprovalStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KanbanLane {
    Backlog,
    InProgress,
    Review,
    Done,
}

#[derive(Debug, Clone)]
pub struct KanbanTask {
    pub id: String,
    pub title: String,
    pub owner: String,
    pub lane: KanbanLane,
    pub wip_lease: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VaultDoc {
    pub path: String,
    pub chunks: usize,
    pub indexed: bool,
    pub updated: String,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct McpPlugin {
    pub name: String,
    pub transport: String,
    pub tools_count: usize,
    pub enabled: bool,
    pub memory_mib: f32,
}

#[derive(Debug, Clone)]
pub struct SkillItem {
    pub name: String,
    pub pack: String,
    pub tokens_on_load: usize,
    pub enabled: bool,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionBackend {
    Local,
    ByoColabCli,
    SshRemote,
}

impl ExecutionBackend {
    pub fn label(self) -> &'static str {
        match self {
            ExecutionBackend::Local => "Local (Direct OS / Warden)",
            ExecutionBackend::ByoColabCli => "BYO Colab CLI (GPU Offload)",
            ExecutionBackend::SshRemote => "SSH Remote Host",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ExecutionBackend::Local => ExecutionBackend::ByoColabCli,
            ExecutionBackend::ByoColabCli => ExecutionBackend::SshRemote,
            ExecutionBackend::SshRemote => ExecutionBackend::Local,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderEntry {
    pub name: String,
    pub key_status: String,
    pub storage: String,
    pub default_model: String,
    pub healthy: bool,
}

#[derive(Debug, Clone)]
pub struct WorkflowLoop {
    pub name: String,
    pub schedule: String,
    pub owner: String,
    pub active: bool,
    pub last_run: String,
    pub objective: String,
}

#[derive(Debug, Clone)]
pub struct TrendHit {
    pub source: String,
    pub topic: String,
    pub score: u8,
    pub angle: String,
}

#[derive(Debug, Clone)]
pub struct TasteRule {
    pub rule: String,
    pub confidence: u8,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct ArenaMatch {
    pub prompt: String,
    pub model_a: String,
    pub model_b: String,
    pub cost_a: String,
    pub cost_b: String,
    pub latency_a_ms: u32,
    pub latency_b_ms: u32,
    pub verdict: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaCertainty {
    Observed,
    Inferred,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct ReaNode {
    pub subject: String,
    pub certainty: ReaCertainty,
    pub evidence: String,
}

pub const EFFORT_LEVELS: &[&str] = &["low", "medium", "high", "max"];

#[derive(Debug, Clone)]
pub struct CreateBotWizard {
    /// Step index: in streamlined 3-step mode: 0 = Name, 1 = Avatar, 2 = Warden & Spawn.
    pub step: usize,
    pub role_idx: usize,
    pub name: String,
    pub handle: String,
    pub worktree: String,
    pub instructions: String,
    pub available_runtimes: Vec<String>,
    pub brain_idx: usize,
    pub available_models_by_provider: std::collections::HashMap<String, Vec<String>>,
    pub model_idx: usize,
    pub effort_idx: usize,
    pub available_skills: Vec<String>,
    pub selected_skills: Vec<String>,
    pub skill_cursor: usize,
    pub powers: BotPowers,
    pub power_cursor: usize,
    pub compute_target: ComputeTarget,
    pub avatar: String,
    pub avatar_cursor: usize,
    pub field_focus: usize, // used on step 1 (name/handle/worktree)
    pub spawned_handle: Option<String>,
    /// When set, the wizard updates this existing bot instead of spawning a new one.
    pub editing_handle: Option<String>,
}

impl CreateBotWizard {
    pub fn new(prefill_handle: Option<&str>) -> Self {
        Self::new_with_catalog(
            prefill_handle,
            vec![
                "ollama/native".into(),
                "claude".into(),
                "codex".into(),
                "devin acp".into(),
                "gemini".into(),
            ],
            vec![
                "rust-tui-perf".into(),
                "warden-sandbox-audit".into(),
                "market-yourself-drip".into(),
            ],
        )
    }

    pub fn new_with_catalog(
        prefill_handle: Option<&str>,
        mut available_runtimes: Vec<String>,
        available_skills: Vec<String>,
    ) -> Self {
        if available_runtimes.is_empty() {
            available_runtimes = vec![
                "ollama/native".into(),
                "claude".into(),
                "codex".into(),
                "gemini".into(),
                "devin acp".into(),
            ];
        }
        let raw = prefill_handle
            .unwrap_or("@builder-2")
            .trim()
            .trim_start_matches('@');
        let handle = if raw.is_empty() {
            "@builder-2".to_string()
        } else {
            format!("@{raw}")
        };
        let mut chars = raw.chars();
        let name = match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => "Builder-2".to_string(),
        };
        let role_idx = if raw.contains("growth") || raw.contains("market") {
            3
        } else if raw.contains("rev") {
            1
        } else if raw.contains("rea") || raw.contains("res") {
            2
        } else {
            0
        };
        let role = BotRole::ALL[role_idx];
        let default_av = role.default_avatar_for_bot(&handle).to_string();
        let avatar_cursor = AVATAR_PRESETS
            .iter()
            .position(|(glyph, _)| *glyph == default_av)
            .unwrap_or(0);

        Self {
            step: 0,
            role_idx,
            name,
            handle,
            worktree: std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".into()),
            instructions: role.default_rules().to_string(),
            available_runtimes,
            brain_idx: 0,
            available_models_by_provider: std::collections::HashMap::new(),
            model_idx: 0,
            effort_idx: 2, // "high"
            available_skills,
            selected_skills: Vec::new(),
            skill_cursor: 0,
            powers: role.default_powers(),
            power_cursor: 0,
            compute_target: ComputeTarget::Local,
            avatar: default_av,
            avatar_cursor,
            field_focus: 0,
            spawned_handle: None,
            editing_handle: None,
        }
    }

    pub fn role(&self) -> BotRole {
        BotRole::ALL[self.role_idx]
    }

    pub fn selected_runtime(&self) -> String {
        self.available_runtimes
            .get(self.brain_idx)
            .cloned()
            .unwrap_or_else(|| "ollama/native".into())
    }

    pub fn models_for_selected_runtime(&self) -> Vec<String> {
        let rt = self.selected_runtime();
        let key = crate::runtime::model_sync::canonical_provider_key(&rt);
        if let Some(synced) = self.available_models_by_provider.get(&key)
            && !synced.is_empty()
        {
            return synced.clone();
        }
        crate::runtime::models_for_provider(&rt)
            .into_iter()
            .map(String::from)
            .collect()
    }

    pub fn selected_model(&self) -> String {
        let models = self.models_for_selected_runtime();
        models
            .get(self.model_idx)
            .or_else(|| models.first())
            .cloned()
            .unwrap_or_else(|| {
                crate::runtime::default_model_for_provider(&self.selected_runtime()).into()
            })
    }

    pub fn selected_effort(&self) -> &'static str {
        EFFORT_LEVELS[self.effort_idx % EFFORT_LEVELS.len()]
    }

    pub fn generate_warden_yaml(&self) -> String {
        format!(
            "bot: {}\nworktree: {}\nruntime: {}\nmodel: {}\neffort: {}\nskills: [{}]\ndeny_paths:\n  - \"**/.env*\"\n  - \"~/.ssh/**\"\n  - \"~/.gnupg/**\"\nallow:\n  repo_spine_read: {}\n  worktree_edit: {}\n  shell_semaphore: {}\n  mcp_mux: {}\n  trend_radar: {}\n  social_publish: \"{}\"\n  daily_cap: {}",
            self.handle,
            self.worktree,
            self.selected_runtime(),
            self.selected_model(),
            self.selected_effort(),
            self.selected_skills.join(", "),
            self.powers.read_repo,
            self.powers.edit_worktree,
            self.powers.run_shell,
            self.powers.shared_mcp,
            self.powers.web_trend_radar,
            self.powers.social_mode.label(),
            self.powers.daily_publish_cap,
        )
    }

    pub fn to_bot(&self) -> Bot {
        let rt = self.selected_runtime();
        let model = self.selected_model();
        let effort = self.selected_effort().to_string();
        let is_tier1 = rt.contains("ollama");
        let mut instructions = self.instructions.clone();
        if !self.selected_skills.is_empty() {
            instructions.push_str(&format!(
                "\nEnabled skills: {}",
                self.selected_skills
                    .iter()
                    .map(|s| format!("${s}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        Bot {
            name: self.name.clone(),
            handle: self.handle.clone(),
            role: self.role(),
            pool: if is_tier1 {
                PoolState::Tier1
            } else {
                PoolState::Hot
            },
            runtime: rt.clone(),
            provider: rt.clone(),
            model: model.clone(),
            effort: effort.clone(),
            worktree: self.worktree.clone(),
            rss_mib: 0.0,
            status_text: format!(
                "Ready ({rt}/{model} · {effort} · {})",
                self.compute_target.label()
            ),
            instructions,
            powers: self.powers.clone(),
            avatar: if self.avatar.trim().is_empty() {
                self.role().default_avatar_for_bot(&self.handle).to_string()
            } else {
                self.avatar.trim().to_string()
            },
        }
    }
}

/// Interactive 4-step `/create-skill` modal state.
#[derive(Debug, Clone)]
pub struct CreateSkillWizard {
    pub step: usize, // 0: Name & Goal, 1: Triggers & Tools, 2: Steps & Check, 3: Preview & Save
    pub field_focus: usize,
    pub name: String,
    pub description: String,
    pub triggers: String,
    pub tools: String,
    pub steps_text: String,
    pub verification_check: String,
    pub save_global: bool,
    pub created_path: Option<String>,
    pub created_sha256: Option<String>,
}

impl CreateSkillWizard {
    pub fn new(prefill_name: Option<&str>) -> Self {
        let name = prefill_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("my-new-skill")
            .to_string();
        Self {
            step: 0,
            field_focus: 0,
            name,
            description: "Repeatable workflow with deterministic verification.".into(),
            triggers: "when asked to run this workflow".into(),
            tools: "read_file, run_command".into(),
            steps_text: "Inspect context; Apply minimal change; Run verification check".into(),
            verification_check: "cargo test passes with zero errors".into(),
            save_global: true,
            created_path: None,
            created_sha256: None,
        }
    }

    pub fn to_draft(&self) -> crate::skills::SkillDraft {
        let steps = self
            .steps_text
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        crate::skills::SkillDraft {
            name: self.name.clone(),
            description: self.description.clone(),
            triggers: self.triggers.clone(),
            tools: self.tools.clone(),
            steps: if steps.is_empty() {
                vec!["Execute task and verify output.".into()]
            } else {
                steps
            },
            verification_check: self.verification_check.clone(),
            save_global: self.save_global,
        }
    }
}

/// Interactive `/schedule` modal state (natural language -> systemd / VPS timer).
#[derive(Debug, Clone)]
pub struct ScheduleWizard {
    pub field_focus: usize, // 0: bot, 1: when, 2: prompt, 3: target
    pub bot_handle: String,
    pub when_text: String,
    pub prompt: String,
    pub target: ComputeTarget,
    pub persistent: bool,
    pub saved_summary: Option<String>,
}

impl ScheduleWizard {
    pub fn new(bot: Option<&str>, when: Option<&str>) -> Self {
        Self {
            field_focus: 0,
            bot_handle: bot.unwrap_or("@growth").to_string(),
            when_text: when.unwrap_or("every weekday at 9am").to_string(),
            prompt: "Scan project updates and draft a concise status report.".into(),
            target: ComputeTarget::Local,
            persistent: true,
            saved_summary: None,
        }
    }
}

/// Interactive 4-tab `/connect` Hub (VPS Boxes, MCP & Plugins OAuth, GPU & Colab, Brains & CLIs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectTab {
    VpsQuelBox,
    McpMarketplace,
    GpuColab,
    BrainsClis,
}

#[derive(Debug, Clone)]
pub struct ConnectState {
    pub tab: ConnectTab,
    pub vps_mode: usize, // 0: Auto-Discover + 20 VPS Catalog, 1: Fresh cloud-init, 2: Existing user@ip
    pub vps_user_host: String,
    pub vps_hostname: String,
    pub vps_authkey: String,
    pub tailscale_peers: Vec<crate::exec::box_init::TailscalePeer>,
    pub ssh_config_hosts: Vec<crate::exec::SshConfigHost>,
    pub remote_boxes: Vec<crate::store::RemoteBoxRecord>,
    pub detected_cloud_clis: Vec<String>,
    pub vps_category_filter: Option<crate::exec::VpsProviderCategory>,
    pub vps_catalog_cursor: usize,
    pub gpu_tier_filter: Option<crate::exec::GpuProviderTier>,
    pub gpu_cursor: usize,
    pub brains_cursor: usize,
    pub quel_ssh_pubkey: Option<String>,
    pub mcp_category_filter: Option<crate::mcp_mux::McpCatalogCategory>,
    pub mcp_search: String,
    pub mcp_search_active: bool,
    pub mcp_cursor: usize,
    pub connected_mcps: Vec<String>,
}

/// Interactive floating modal to really connect an MCP server (1-Click Browser OAuth or Keychain -> quel.db).
#[derive(Debug, Clone)]
pub struct McpConnectModal {
    pub id: String,
    pub name: String,
    pub category: String,
    pub transport: String,
    pub command_or_url: String,
    pub secret_env_hint: String,
    pub requires_secret: bool,
    pub secret_input: String,
    pub field_focus: usize, // 0: command_or_url, 1: secret_input
    pub already_connected: bool,
    pub auth_kind_label: String,
    pub supports_oauth: bool,
    pub ram_badge: String,
    pub oauth_or_token_url: String,
}

impl McpConnectModal {
    pub fn from_entry(entry: &crate::mcp_mux::McpCatalogEntry, already_connected: bool) -> Self {
        let auth_kind = entry.auth_kind();
        Self {
            id: entry.id.to_string(),
            name: entry.name.to_string(),
            category: entry.category.label().to_string(),
            transport: entry.transport.to_string(),
            command_or_url: entry.command_or_url.to_string(),
            secret_env_hint: entry.secret_env_hint.to_string(),
            requires_secret: entry.requires_secret,
            secret_input: String::new(),
            field_focus: if entry.requires_secret { 1 } else { 0 },
            already_connected,
            auth_kind_label: auth_kind.label().to_string(),
            supports_oauth: auth_kind.supports_browser_flow(),
            ram_badge: entry.ram_badge(None),
            oauth_or_token_url: entry.oauth_or_token_url().to_string(),
        }
    }
}

impl Default for ConnectState {
    fn default() -> Self {
        Self {
            tab: ConnectTab::VpsQuelBox,
            vps_mode: 0,
            vps_user_host: "ubuntu@quel-box".into(),
            vps_hostname: "quel-box".into(),
            vps_authkey: "tskey-auth-REPLACE_WITH_EPHEMERAL_KEY".into(),
            tailscale_peers: Vec::new(),
            ssh_config_hosts: Vec::new(),
            remote_boxes: Vec::new(),
            detected_cloud_clis: Vec::new(),
            vps_category_filter: None,
            vps_catalog_cursor: 0,
            gpu_tier_filter: None,
            gpu_cursor: 0,
            brains_cursor: 0,
            quel_ssh_pubkey: None,
            mcp_category_filter: None,
            mcp_search: String::new(),
            mcp_search_active: false,
            mcp_cursor: 0,
            connected_mcps: Vec::new(),
        }
    }
}

/// Target that receives the selected folder from the `[+]` Folder Picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderPickerTarget {
    CreateBotWorktree,
    AddProject,
}

/// Fast keyboard-driven `[+]` Folder Picker modal state.
#[derive(Debug, Clone)]
pub struct FolderPickerState {
    pub target: FolderPickerTarget,
    pub current_dir: std::path::PathBuf,
    pub entries: Vec<std::path::PathBuf>,
    pub cursor: usize,
    pub filter: String,
}

impl FolderPickerState {
    pub fn open(target: FolderPickerTarget, start_dir: std::path::PathBuf) -> Self {
        let dir = if start_dir.is_dir() {
            start_dir
        } else {
            dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."))
        };
        let mut s = Self {
            target,
            current_dir: dir,
            entries: Vec::new(),
            cursor: 0,
            filter: String::new(),
        };
        s.refresh();
        s
    }

    pub fn refresh(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let mut dirs_found = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.current_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if name.starts_with('.') && needle.is_empty() {
                        continue;
                    }
                    if needle.is_empty() || name.to_lowercase().contains(&needle) {
                        dirs_found.push(p);
                    }
                }
            }
        }
        dirs_found.sort();
        self.entries = dirs_found;
        self.cursor = 0;
    }

    pub fn go_parent(&mut self) {
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.filter.clear();
            self.refresh();
        }
    }

    pub fn enter_selected(&mut self) {
        if let Some(next) = self.entries.get(self.cursor).cloned() {
            self.current_dir = next;
            self.filter.clear();
            self.refresh();
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuelState {
    pub screen: Screen,
    pub projects: Vec<Project>,
    pub runtimes: Vec<RuntimeStatus>,
    pub bots: Vec<Bot>,
    pub team_messages: Vec<ChatMessage>,
    pub direct_messages: Vec<ChatMessage>,
    pub approvals: Vec<ApprovalItem>,
    pub selected_approval: usize,
    pub pty_sessions: Vec<PtySessionSnapshot>,
    pub kanban_tasks: Vec<KanbanTask>,
    pub vault_docs: Vec<VaultDoc>,
    pub plugins: Vec<McpPlugin>,
    pub skills: Vec<SkillItem>,
    pub providers: Vec<ProviderEntry>,
    pub execution_backend: ExecutionBackend,
    pub workflows: Vec<WorkflowLoop>,
    pub trend_hits: Vec<TrendHit>,
    pub taste_rules: Vec<TasteRule>,
    pub arena_matches: Vec<ArenaMatch>,
    pub rea_nodes: Vec<ReaNode>,
    pub osc_log: Vec<String>,
    pub status_toast: Option<String>,
}

impl QuelState {
    /// Honest empty state for Live Mode (zero fake bots, zero fake chats, zero fake approvals).
    /// Populated strictly from `quel.db` and real host probes.
    pub fn empty_live() -> Self {
        let cwd = std::env::current_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| ".".into());
        let proj_name = std::path::Path::new(&cwd)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "workspace".into());

        Self {
            screen: Screen::Entry,
            projects: vec![Project {
                name: proj_name,
                path: cwd,
                branch: "main".into(),
                active_bots: 0,
            }],
            runtimes: Vec::new(),
            bots: Vec::new(),
            team_messages: Vec::new(),
            direct_messages: Vec::new(),
            approvals: Vec::new(),
            selected_approval: 0,
            pty_sessions: Vec::new(),
            kanban_tasks: Vec::new(),
            vault_docs: Vec::new(),
            plugins: Vec::new(),
            skills: Vec::new(),
            providers: Vec::new(),
            execution_backend: ExecutionBackend::Local,
            workflows: Vec::new(),
            trend_hits: Vec::new(),
            taste_rules: Vec::new(),
            arena_matches: Vec::new(),
            rea_nodes: Vec::new(),
            osc_log: vec!["OSC 7501: {\"idle\":null}".into()],
            status_toast: Some(
                "Live mode (quel.db) · Run /create-bot to create your first bot".into(),
            ),
        }
    }
}
