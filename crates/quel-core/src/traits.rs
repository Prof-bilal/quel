use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecretBackendKind {
    OsKeychain,
    SessionRamOnly,
}

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("credential store unavailable: {0}")]
    Unavailable(String),
    #[error("secret storage error: {0}")]
    Storage(String),
}

/// UI-agnostic OS Keychain secret store (never writes secrets to SQLite or logs).
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, alias: &str) -> Result<Option<Zeroizing<String>>, SecretError>;
    async fn set(&self, alias: &str, secret: Zeroizing<String>) -> Result<(), SecretError>;
    async fn delete(&self, alias: &str) -> Result<(), SecretError>;
    fn backend_kind(&self) -> SecretBackendKind;
}

/// Event emitted by a Tier-1 or Tier-2 bot runtime during a turn.
#[derive(Debug, Clone)]
pub enum TurnEvent {
    Delta(String),
    Thinking(String),
    ToolStarted {
        name: String,
        summary: String,
    },
    ToolFinished {
        name: String,
        ok: bool,
        summary: String,
    },
    Finished {
        full_text: String,
        model: String,
    },
    Cancelled {
        partial_text: String,
    },
    Error(String),
    /// OS pid of the spawned CLI (or its `warden` wrapper) so the host can measure real RSS/PSS.
    Spawned {
        pid: u32,
    },
    /// Warden blocked an outbound connection to `host` during this turn.
    WardenEgressBlocked {
        host: String,
    },
    /// Captured interactive question from a headless CLI `question` / `AskUserQuestion` tool call.
    AskQuestion(crate::models::AskQuestionCard),
    /// Session ID emitted by a CLI runtime (`opencode` / `claude`). Empty clears a saved ID.
    SessionId(String),
    /// systemd/cgroup v2 limits could not be applied (missing controller, slice, or reload).
    CgroupDegraded {
        reason: String,
    },
    /// Child was killed by the cgroup OOM killer (SIGKILL / exit 137 / memory.events).
    OomKilled {
        pid: u32,
    },
    /// Real token & cost telemetry emitted by native HTTP or CLI runtimes (Phase 6 Usage Binding).
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        cache_read_tokens: u64,
        cache_write_tokens: u64,
        cost_usd: f64,
    },
}

/// Scheduled background job persisted in SQLite and driven by `systemd --user` timers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: String,
    pub name: String,
    pub bot_handle: String,
    pub on_calendar: String, // e.g. "*-*-* 09:00:00"
    pub prompt: String,
    pub persistent: bool,
    pub enabled: bool,
}
