//! Unified low-memory agent admission controller and bounded fair queue (Issue #10).
//!
//! Coordinates every active local agent workload (direct chat, shared threads, missions,
//! pooled daemons, and local Ollama inference) through one race-safe reservation model:
//! - Separates local runtime processes from remote HTTP inference.
//! - Uses `#11` deduplicated [`ProcessTreesAccounting`] plus host `MemAvailable`, swap, and PSI
//!   with hysteresis so threshold flapping never occurs.
//! - Treats missing/stale telemetry conservatively (`TelemetryUnknown`), never as `0 MiB` or `0%`.
//! - Guarantees zero slot leaks via RAII [`AdmissionPermit`] (`Drop` releases on completion,
//!   cancellation, error, spawn failure, or panic).
//! - Queues denied requests in deterministic FIFO order with explicit [`QueueReason`], bounded
//!   queue capacity, duplicate `run_id` rejection, and event-driven wakeup (zero busy polling).

use quel_mux::{
    CgroupCaps, MemoryPressure, MemorySource, PressureBand, PressureHysteresis,
    PressureHysteresisConfig, ProcessTreesAccounting,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub const MAX_ACTIVE_LOCAL_ENV: &str = "QUEL_MAX_ACTIVE_LOCAL_AGENTS";
pub const MAX_ACTIVE_REMOTE_ENV: &str = "QUEL_MAX_ACTIVE_REMOTE_AGENTS";
pub const MAX_QUEUE_LEN_ENV: &str = "QUEL_MAX_AGENT_QUEUE";
pub const MIN_HEADROOM_MIB_ENV: &str = "QUEL_MIN_HEADROOM_MIB";
pub const LOCAL_TREE_BUDGET_MIB_ENV: &str = "QUEL_LOCAL_TREE_BUDGET_MIB";

/// Classification of an agent turn for admission control and parking policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkloadClass {
    /// Local CLI subprocess or pooled daemon (`opencode`, `devin`, `claude`, `gemini`, `codex`, ...).
    LocalAgent,
    /// Local model inference server (`ollama`). Uses local RAM/VRAM; never parked/killed by Quel.
    LocalInference,
    /// Remote cloud HTTP inference (`anthropic`, `openai`, `gemini`, `openrouter`, custom HTTP).
    RemoteHttp,
}

impl WorkloadClass {
    pub fn for_runtime(runtime: &str) -> Self {
        let lower = runtime.trim().to_ascii_lowercase();
        if let Some(native) = super::native_http_provider_from_runtime(&lower) {
            if native == super::NativeHttpProvider::Ollama {
                Self::LocalInference
            } else {
                Self::RemoteHttp
            }
        } else if lower.contains("ollama") {
            Self::LocalInference
        } else {
            Self::LocalAgent
        }
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::LocalAgent | Self::LocalInference)
    }
}

/// Whether a provider/session can resume after being parked to Cold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResumeCapability {
    /// Session state is persisted on disk and can resume seamlessly after Cold park.
    Resumable,
    /// Process can cold-start in the same working directory, but prior in-memory session is lost.
    ColdStartOnly,
    /// Resume/auto-restart is not supported for this runtime.
    Unavailable,
}

impl ResumeCapability {
    pub fn for_runtime(runtime: &str, read_only: bool, has_session_id: bool) -> Self {
        let lower = runtime.trim().to_ascii_lowercase();
        if lower == "opencode" {
            if read_only {
                // Read-only opencode uses `:memory:` DB (`opencode_pool.rs`), so Cold park drops session state.
                Self::ColdStartOnly
            } else {
                Self::Resumable
            }
        } else if matches!(
            lower.as_str(),
            "devin" | "devin acp" | "gemini" | "claude" | "codex" | "kiro"
        ) {
            if has_session_id {
                Self::Resumable
            } else {
                Self::ColdStartOnly
            }
        } else if WorkloadClass::for_runtime(&lower) == WorkloadClass::RemoteHttp {
            Self::Resumable
        } else if lower.contains("ollama") {
            Self::ColdStartOnly
        } else if has_session_id {
            Self::Resumable
        } else {
            Self::Unavailable
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Resumable => "resumable",
            Self::ColdStartOnly => "cold-start only",
            Self::Unavailable => "resume unavailable",
        }
    }
}

/// Authoritative user-facing lifecycle state of an agent run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentRunState {
    Queued {
        position: usize,
        reason: QueueReason,
    },
    Starting,
    Running,
    WarmIdle,
    Parked {
        resume: ResumeCapability,
    },
    Failed {
        reason: String,
    },
    Cancelled,
}

impl AgentRunState {
    pub fn badge(&self) -> String {
        match self {
            Self::Queued { position, reason } => {
                format!("Queued #{position} ({})", reason.short_label())
            }
            Self::Starting => "Starting".to_string(),
            Self::Running => "Running".to_string(),
            Self::WarmIdle => "Warm idle".to_string(),
            Self::Parked { resume } => format!("Parked ({})", resume.label()),
            Self::Failed { .. } => "Failed".to_string(),
            Self::Cancelled => "Cancelled".to_string(),
        }
    }
}

/// Explicit, user-readable reason why an admission request was queued.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueueReason {
    ActiveCapReached {
        active: usize,
        max: usize,
    },
    MemoryPressure {
        available_mib: u64,
        required_mib: u64,
    },
    SwapPressure {
        swap_used_pct: u8,
    },
    PsiPressure {
        some_avg10_x10: u32,
        full_avg10_x10: u32,
    },
    ProcessTreeBudgetExceeded {
        accounted_mib: u64,
        budget_mib: u64,
    },
    TelemetryUnavailable,
    UnknownActiveTreeMemory,
}

impl QueueReason {
    pub fn short_label(&self) -> String {
        match self {
            Self::ActiveCapReached { active, max } => format!("slots {active}/{max}"),
            Self::MemoryPressure {
                available_mib,
                required_mib,
            } => format!("low RAM {available_mib}/{required_mib} MiB"),
            Self::SwapPressure { swap_used_pct } => format!("swap {swap_used_pct}%"),
            Self::PsiPressure {
                some_avg10_x10,
                full_avg10_x10,
            } => format!(
                "PSI {:.1}/{:.1}",
                *some_avg10_x10 as f32 / 10.0,
                *full_avg10_x10 as f32 / 10.0
            ),
            Self::ProcessTreeBudgetExceeded {
                accounted_mib,
                budget_mib,
            } => format!("agent RAM {accounted_mib}/{budget_mib} MiB"),
            Self::TelemetryUnavailable => "RAM telemetry unavailable".to_string(),
            Self::UnknownActiveTreeMemory => "active RAM unknown".to_string(),
        }
    }
}

/// Errors returned when a request cannot even be queued or is cancelled before admission.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdmissionError {
    #[error("duplicate run id `{0}` is already active or queued")]
    DuplicateRunId(String),
    #[error("agent queue full ({queued}/{max_queue})")]
    QueueFull { queued: usize, max_queue: usize },
    #[error("queued agent request cancelled before start")]
    Cancelled,
}

/// Request metadata submitted to [`AgentScheduler`].
#[derive(Debug, Clone)]
pub struct AdmissionRequest {
    pub run_id: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub runtime: String,
    pub workload: WorkloadClass,
}

impl AdmissionRequest {
    pub fn new(
        run_id: impl Into<String>,
        thread_id: impl Into<String>,
        bot_handle: impl Into<String>,
        runtime: impl Into<String>,
    ) -> Self {
        let rt = runtime.into();
        let workload = WorkloadClass::for_runtime(&rt);
        Self {
            run_id: run_id.into(),
            thread_id: thread_id.into(),
            bot_handle: bot_handle.into(),
            runtime: rt,
            workload,
        }
    }
}

/// Information emitted when a request enters the bounded queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueTicket {
    pub run_id: String,
    pub position: usize,
    pub reason: QueueReason,
}

/// Conservative configurable thresholds for [`AgentScheduler`].
#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    pub max_active_local: usize,
    pub max_active_remote: usize,
    pub max_queue_len: usize,
    pub min_headroom_mib: u64,
    pub local_tree_budget_mib: u64,
    pub max_telemetry_age: Duration,
    pub hysteresis: PressureHysteresisConfig,
}

fn parse_env_usize(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|v| *v > 0)
}

fn parse_env_u64(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
}

impl SchedulerConfig {
    /// Conservative host-aware defaults grounded in detected total RAM (e.g. 2 active local
    /// turns on <= 8 GiB laptops, 1 on <= 4.5 GiB, 3 on > 8 GiB).
    pub fn from_host_caps(caps: &CgroupCaps) -> Self {
        let default_local = if caps.total_ram_mib <= 4_608 {
            1
        } else if caps.total_ram_mib <= 8_704 {
            2
        } else {
            3
        };
        let env_local = parse_env_usize(MAX_ACTIVE_LOCAL_ENV)
            .or_else(|| parse_env_usize(crate::orchestrator::mission::MAX_PARALLEL_BOTS_ENV));
        let max_active_local = env_local.unwrap_or(default_local).clamp(1, 8);
        let max_active_remote = parse_env_usize(MAX_ACTIVE_REMOTE_ENV)
            .unwrap_or(4)
            .clamp(1, 16);
        let max_queue_len = parse_env_usize(MAX_QUEUE_LEN_ENV)
            .unwrap_or(16)
            .clamp(1, 128);
        let default_headroom = if caps.total_ram_mib <= 8_704 {
            1024
        } else {
            1536
        };
        let min_headroom_mib = parse_env_u64(MIN_HEADROOM_MIB_ENV).unwrap_or(default_headroom);
        let default_tree_budget = ((caps.total_ram_mib * 35) / 100).clamp(1024, 6144);
        let local_tree_budget_mib =
            parse_env_u64(LOCAL_TREE_BUDGET_MIB_ENV).unwrap_or(default_tree_budget);

        Self {
            max_active_local,
            max_active_remote,
            max_queue_len,
            min_headroom_mib,
            local_tree_budget_mib,
            max_telemetry_age: Duration::from_secs(30),
            hysteresis: PressureHysteresisConfig::default(),
        }
    }
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self::from_host_caps(&CgroupCaps::detect())
    }
}

/// Snapshot of one queued request for UI and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedItemSnapshot {
    pub run_id: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub runtime: String,
    pub workload: WorkloadClass,
    pub position: usize,
    pub reason: QueueReason,
}

/// Authoritative scheduler snapshot for UI status bars and telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulerSnapshot {
    pub active_local: usize,
    pub max_active_local: usize,
    pub effective_local_cap: usize,
    pub active_remote: usize,
    pub max_active_remote: usize,
    pub queued_count: usize,
    pub max_queue_len: usize,
    pub pressure_band: PressureBand,
    pub host_avail_mib: Option<u64>,
    pub swap_used_pct: Option<u8>,
    pub queued_items: Vec<QueuedItemSnapshot>,
}

struct ActiveRun {
    workload: WorkloadClass,
}

struct QueuedEntry {
    req: AdmissionRequest,
    reason: QueueReason,
    enqueued_at: Instant,
    grant_tx: oneshot::Sender<AdmissionPermit>,
}

struct SchedulerState {
    cfg: SchedulerConfig,
    hysteresis: PressureHysteresis,
    last_host_pressure: Option<(MemoryPressure, Instant)>,
    last_tree_accounting: Option<(ProcessTreesAccounting, Instant)>,
    active_runs: HashMap<String, ActiveRun>,
    queue: VecDeque<QueuedEntry>,
}

impl SchedulerState {
    fn active_local(&self) -> usize {
        self.active_runs
            .values()
            .filter(|r| r.workload.is_local())
            .count()
    }

    fn active_remote(&self) -> usize {
        self.active_runs
            .values()
            .filter(|r| !r.workload.is_local())
            .count()
    }

    fn current_band(&self, now: Instant) -> PressureBand {
        match &self.last_host_pressure {
            Some((p, at))
                if p.is_telemetry_available()
                    && now.saturating_duration_since(*at) <= self.cfg.max_telemetry_age =>
            {
                self.hysteresis.band()
            }
            _ => PressureBand::TelemetryUnknown,
        }
    }

    fn effective_local_cap(&self, band: PressureBand) -> usize {
        match band {
            PressureBand::Normal => self.cfg.max_active_local,
            PressureBand::Constrained => self.cfg.max_active_local.min(1),
            PressureBand::Critical => 0,
            // Unknown/stale telemetry fails conservative (at most 1 local turn, never blind burst).
            PressureBand::TelemetryUnknown => self.cfg.max_active_local.min(1),
        }
    }

    fn check_admission(&self, workload: WorkloadClass, now: Instant) -> Result<(), QueueReason> {
        if !workload.is_local() {
            let active_r = self.active_remote();
            if active_r >= self.cfg.max_active_remote {
                return Err(QueueReason::ActiveCapReached {
                    active: active_r,
                    max: self.cfg.max_active_remote,
                });
            }
            return Ok(());
        }

        let active_l = self.active_local();
        let band = self.current_band(now);

        if band == PressureBand::TelemetryUnknown {
            // Allow at most 1 conservative local turn when telemetry is missing/stale; deny >= 1.
            if active_l >= self.effective_local_cap(band) {
                return Err(QueueReason::TelemetryUnavailable);
            }
        }

        if band == PressureBand::Critical {
            if let Some((p, _)) = &self.last_host_pressure {
                if p.psi_available && p.full_avg10 > self.cfg.hysteresis.critical_exit_psi_full {
                    return Err(QueueReason::PsiPressure {
                        some_avg10_x10: (p.some_avg10 * 10.0).round() as u32,
                        full_avg10_x10: (p.full_avg10 * 10.0).round() as u32,
                    });
                }
                if let Some(swap) = p.swap_used_pct()
                    && swap > self.cfg.hysteresis.critical_exit_swap_pct
                {
                    return Err(QueueReason::SwapPressure {
                        swap_used_pct: swap.round().clamp(0.0, 100.0) as u8,
                    });
                }
                return Err(QueueReason::MemoryPressure {
                    available_mib: p.mem_available_mib,
                    required_mib: self.cfg.min_headroom_mib,
                });
            }
            return Err(QueueReason::TelemetryUnavailable);
        }

        let eff_cap = self.effective_local_cap(band);
        if active_l >= eff_cap {
            if band == PressureBand::Constrained
                && active_l < self.cfg.max_active_local
                && let Some((p, _)) = &self.last_host_pressure
            {
                if p.psi_available && p.some_avg10 > self.cfg.hysteresis.constrained_exit_psi_some {
                    return Err(QueueReason::PsiPressure {
                        some_avg10_x10: (p.some_avg10 * 10.0).round() as u32,
                        full_avg10_x10: (p.full_avg10 * 10.0).round() as u32,
                    });
                }
                if let Some(swap) = p.swap_used_pct()
                    && swap > self.cfg.hysteresis.constrained_exit_swap_pct
                {
                    return Err(QueueReason::SwapPressure {
                        swap_used_pct: swap.round().clamp(0.0, 100.0) as u8,
                    });
                }
                return Err(QueueReason::MemoryPressure {
                    available_mib: p.mem_available_mib,
                    required_mib: self.cfg.min_headroom_mib,
                });
            }
            return Err(QueueReason::ActiveCapReached {
                active: active_l,
                max: eff_cap,
            });
        }

        // Check host MemAvailable headroom if we have fresh telemetry.
        if let Some((p, at)) = &self.last_host_pressure
            && p.is_telemetry_available()
            && now.saturating_duration_since(*at) <= self.cfg.max_telemetry_age
            && p.mem_available_mib < self.cfg.min_headroom_mib
        {
            return Err(QueueReason::MemoryPressure {
                available_mib: p.mem_available_mib,
                required_mib: self.cfg.min_headroom_mib,
            });
        }

        // Check #11 deduplicated process-tree accounting when at least one local agent is active.
        if active_l > 0
            && let Some((trees, at)) = &self.last_tree_accounting
            && now.saturating_duration_since(*at) <= self.cfg.max_telemetry_age
        {
            // Never interpret Unknown active-tree memory as 0 MiB when deciding whether to add more load.
            if trees.source == MemorySource::Unknown && !trees.per_root.is_empty() {
                return Err(QueueReason::UnknownActiveTreeMemory);
            }
            let accounted_mib = trees.total_mem_mib.ceil() as u64;
            if accounted_mib >= self.cfg.local_tree_budget_mib {
                return Err(QueueReason::ProcessTreeBudgetExceeded {
                    accounted_mib,
                    budget_mib: self.cfg.local_tree_budget_mib,
                });
            }
        }

        Ok(())
    }

    fn is_duplicate_run_id(&self, run_id: &str) -> bool {
        self.active_runs.contains_key(run_id) || self.queue.iter().any(|q| q.req.run_id == run_id)
    }

    fn snapshot(&self, now: Instant) -> SchedulerSnapshot {
        let band = self.current_band(now);
        let eff_cap = self.effective_local_cap(band);
        let (host_avail_mib, swap_used_pct) = match &self.last_host_pressure {
            Some((p, at))
                if p.is_telemetry_available()
                    && now.saturating_duration_since(*at) <= self.cfg.max_telemetry_age =>
            {
                (
                    Some(p.mem_available_mib),
                    p.swap_used_pct()
                        .map(|pct| pct.round().clamp(0.0, 100.0) as u8),
                )
            }
            _ => (None, None),
        };
        let queued_items = self
            .queue
            .iter()
            .enumerate()
            .map(|(idx, q)| QueuedItemSnapshot {
                run_id: q.req.run_id.clone(),
                thread_id: q.req.thread_id.clone(),
                bot_handle: q.req.bot_handle.clone(),
                runtime: q.req.runtime.clone(),
                workload: q.req.workload,
                position: idx + 1,
                reason: q.reason.clone(),
            })
            .collect();
        SchedulerSnapshot {
            active_local: self.active_local(),
            max_active_local: self.cfg.max_active_local,
            effective_local_cap: eff_cap,
            active_remote: self.active_remote(),
            max_active_remote: self.cfg.max_active_remote,
            queued_count: self.queue.len(),
            max_queue_len: self.cfg.max_queue_len,
            pressure_band: band,
            host_avail_mib,
            swap_used_pct,
            queued_items,
        }
    }
}

struct SchedulerInner {
    state: Mutex<SchedulerState>,
}

/// RAII reservation permit guaranteeing that active slots are released on completion, error,
/// cancellation, spawn failure, or unwind.
pub struct AdmissionPermit {
    run_id: String,
    workload: WorkloadClass,
    inner: Arc<SchedulerInner>,
    released: bool,
}

impl std::fmt::Debug for AdmissionPermit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmissionPermit")
            .field("run_id", &self.run_id)
            .field("workload", &self.workload)
            .finish()
    }
}

impl AdmissionPermit {
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    pub fn workload(&self) -> WorkloadClass {
        self.workload
    }
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        release_and_drain(&self.inner, &self.run_id, Instant::now());
    }
}

fn release_and_drain(inner: &Arc<SchedulerInner>, run_id: &str, now: Instant) {
    let wakeups = {
        let Ok(mut st) = inner.state.lock() else {
            return;
        };
        st.active_runs.remove(run_id);
        drain_eligible_locked(&mut st, inner, now)
    };
    for (tx, permit) in wakeups {
        if tx.send(permit).is_err() {
            // Receiver was already dropped (cancelled); `permit` drops here and re-drains cleanly.
        }
    }
}

fn drain_eligible_locked(
    st: &mut SchedulerState,
    inner: &Arc<SchedulerInner>,
    now: Instant,
) -> Vec<(oneshot::Sender<AdmissionPermit>, AdmissionPermit)> {
    // Drop entries whose waiters already cancelled/dropped their receiver.
    st.queue.retain(|entry| !entry.grant_tx.is_closed());

    let mut wakeups = Vec::new();
    let mut local_blocked = false;
    let mut remote_blocked = false;
    let mut idx = 0;

    while idx < st.queue.len() {
        let workload = st.queue[idx].req.workload;
        // Preserve strict FIFO ordering within each workload class (no local starvation),
        // while allowing remote HTTP turns to proceed if local RAM slots are full.
        if (workload.is_local() && local_blocked) || (!workload.is_local() && remote_blocked) {
            idx += 1;
            continue;
        }
        match st.check_admission(workload, now) {
            Ok(()) => {
                if let Some(entry) = st.queue.remove(idx) {
                    st.active_runs.insert(
                        entry.req.run_id.clone(),
                        ActiveRun {
                            workload: entry.req.workload,
                        },
                    );
                    let permit = AdmissionPermit {
                        run_id: entry.req.run_id,
                        workload: entry.req.workload,
                        inner: Arc::clone(inner),
                        released: false,
                    };
                    wakeups.push((entry.grant_tx, permit));
                }
            }
            Err(reason) => {
                st.queue[idx].reason = reason;
                if workload.is_local() {
                    local_blocked = true;
                } else {
                    remote_blocked = true;
                }
                idx += 1;
            }
        }
    }
    wakeups
}

/// Process-wide (and unit-testable) bounded agent admission scheduler.
#[derive(Clone)]
pub struct AgentScheduler {
    inner: Arc<SchedulerInner>,
}

static GLOBAL_AGENT_SCHEDULER: LazyLock<AgentScheduler> = LazyLock::new(|| {
    let sched = AgentScheduler::new(SchedulerConfig::default());
    // Seed initial host telemetry once so cold startup doesn't look stale.
    sched.update_telemetry(MemoryPressure::read_host(), None, Instant::now());
    sched
});

pub fn global_agent_scheduler() -> &'static AgentScheduler {
    &GLOBAL_AGENT_SCHEDULER
}

impl AgentScheduler {
    pub fn new(cfg: SchedulerConfig) -> Self {
        let hysteresis = PressureHysteresis::new(cfg.hysteresis);
        Self {
            inner: Arc::new(SchedulerInner {
                state: Mutex::new(SchedulerState {
                    cfg,
                    hysteresis,
                    last_host_pressure: None,
                    last_tree_accounting: None,
                    active_runs: HashMap::new(),
                    queue: VecDeque::new(),
                }),
            }),
        }
    }

    /// Update host memory/swap/PSI pressure and optional `#11` process-tree accounting,
    /// then immediately wake any queued requests that are now eligible to run.
    pub fn update_telemetry(
        &self,
        host: MemoryPressure,
        trees: Option<ProcessTreesAccounting>,
        now: Instant,
    ) -> PressureBand {
        let (band, wakeups) = {
            let Ok(mut st) = self.inner.state.lock() else {
                return PressureBand::TelemetryUnknown;
            };
            let band = st.hysteresis.update(&host, now);
            st.last_host_pressure = Some((host, now));
            if let Some(t) = trees {
                st.last_tree_accounting = Some((t, now));
            }
            let wakeups = drain_eligible_locked(&mut st, &self.inner, now);
            (band, wakeups)
        };
        for (tx, permit) in wakeups {
            let _ = tx.send(permit);
        }
        band
    }

    /// Non-blocking admission attempt (never queues). Useful for synchronous checks and tests.
    pub fn try_admit(
        &self,
        req: &AdmissionRequest,
        now: Instant,
    ) -> Result<Result<AdmissionPermit, QueueReason>, AdmissionError> {
        let Ok(mut st) = self.inner.state.lock() else {
            return Ok(Err(QueueReason::TelemetryUnavailable));
        };
        if st.is_duplicate_run_id(&req.run_id) {
            return Err(AdmissionError::DuplicateRunId(req.run_id.clone()));
        }
        // If another request of the same workload class is already waiting in FIFO order,
        // do not jump ahead of it.
        let has_queued_same_class = st
            .queue
            .iter()
            .any(|q| q.req.workload.is_local() == req.workload.is_local());
        if has_queued_same_class {
            let active = if req.workload.is_local() {
                st.active_local()
            } else {
                st.active_remote()
            };
            let max = if req.workload.is_local() {
                st.effective_local_cap(st.current_band(now))
            } else {
                st.cfg.max_active_remote
            };
            return Ok(Err(QueueReason::ActiveCapReached { active, max }));
        }
        match st.check_admission(req.workload, now) {
            Ok(()) => {
                st.active_runs.insert(
                    req.run_id.clone(),
                    ActiveRun {
                        workload: req.workload,
                    },
                );
                Ok(Ok(AdmissionPermit {
                    run_id: req.run_id.clone(),
                    workload: req.workload,
                    inner: Arc::clone(&self.inner),
                    released: false,
                }))
            }
            Err(reason) => Ok(Err(reason)),
        }
    }

    /// Acquire a reservation permit immediately if admitted, or wait in the bounded FIFO queue
    /// until a slot/headroom opens or `cancel` fires. Calls `on_queued` synchronously if queued.
    pub async fn acquire_or_queue<F>(
        &self,
        req: AdmissionRequest,
        cancel: &CancellationToken,
        on_queued: F,
    ) -> Result<AdmissionPermit, AdmissionError>
    where
        F: FnOnce(QueueTicket),
    {
        if cancel.is_cancelled() {
            return Err(AdmissionError::Cancelled);
        }
        let now = Instant::now();
        let wait_rx = {
            let Ok(mut st) = self.inner.state.lock() else {
                return Err(AdmissionError::Cancelled);
            };
            if st.is_duplicate_run_id(&req.run_id) {
                return Err(AdmissionError::DuplicateRunId(req.run_id.clone()));
            }
            let has_queued_same_class = st
                .queue
                .iter()
                .any(|q| q.req.workload.is_local() == req.workload.is_local());
            let admit_res = if has_queued_same_class {
                let active = if req.workload.is_local() {
                    st.active_local()
                } else {
                    st.active_remote()
                };
                let max = if req.workload.is_local() {
                    st.effective_local_cap(st.current_band(now))
                } else {
                    st.cfg.max_active_remote
                };
                Err(QueueReason::ActiveCapReached { active, max })
            } else {
                st.check_admission(req.workload, now)
            };

            match admit_res {
                Ok(()) => {
                    st.active_runs.insert(
                        req.run_id.clone(),
                        ActiveRun {
                            workload: req.workload,
                        },
                    );
                    return Ok(AdmissionPermit {
                        run_id: req.run_id,
                        workload: req.workload,
                        inner: Arc::clone(&self.inner),
                        released: false,
                    });
                }
                Err(reason) => {
                    // Clean up any dropped waiters before enforcing max_queue_len.
                    st.queue.retain(|entry| !entry.grant_tx.is_closed());
                    if st.queue.len() >= st.cfg.max_queue_len {
                        return Err(AdmissionError::QueueFull {
                            queued: st.queue.len(),
                            max_queue: st.cfg.max_queue_len,
                        });
                    }
                    let (grant_tx, grant_rx) = oneshot::channel();
                    let position = st.queue.len() + 1;
                    let ticket = QueueTicket {
                        run_id: req.run_id.clone(),
                        position,
                        reason: reason.clone(),
                    };
                    st.queue.push_back(QueuedEntry {
                        req: req.clone(),
                        reason,
                        enqueued_at: now,
                        grant_tx,
                    });
                    on_queued(ticket);
                    grant_rx
                }
            }
        };

        let run_id = req.run_id;
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                self.cancel_queued(&run_id);
                Err(AdmissionError::Cancelled)
            }
            res = wait_rx => {
                match res {
                    Ok(permit) => {
                        if cancel.is_cancelled() {
                            drop(permit);
                            Err(AdmissionError::Cancelled)
                        } else {
                            Ok(permit)
                        }
                    }
                    Err(_) => Err(AdmissionError::Cancelled),
                }
            }
        }
    }

    /// Cancel a queued request by `run_id` without ever launching a process.
    /// Returns `true` if a queued entry was found and removed.
    pub fn cancel_queued(&self, run_id: &str) -> bool {
        let wakeups = {
            let Ok(mut st) = self.inner.state.lock() else {
                return false;
            };
            let before = st.queue.len();
            st.queue.retain(|q| q.req.run_id != run_id);
            if st.queue.len() == before {
                return false;
            }
            drain_eligible_locked(&mut st, &self.inner, Instant::now())
        };
        for (tx, permit) in wakeups {
            let _ = tx.send(permit);
        }
        true
    }

    /// Cancel all queued requests belonging to `thread_id`. Returns the cancelled `run_id`s.
    pub fn cancel_queued_for_thread(&self, thread_id: &str) -> Vec<String> {
        let (cancelled, wakeups) = {
            let Ok(mut st) = self.inner.state.lock() else {
                return Vec::new();
            };
            let mut removed = Vec::new();
            st.queue.retain(|q| {
                if q.req.thread_id == thread_id {
                    removed.push(q.req.run_id.clone());
                    false
                } else {
                    true
                }
            });
            let wakeups = if removed.is_empty() {
                Vec::new()
            } else {
                drain_eligible_locked(&mut st, &self.inner, Instant::now())
            };
            (removed, wakeups)
        };
        for (tx, permit) in wakeups {
            let _ = tx.send(permit);
        }
        cancelled
    }

    pub fn snapshot(&self) -> SchedulerSnapshot {
        self.snapshot_at(Instant::now())
    }

    pub fn snapshot_at(&self, now: Instant) -> SchedulerSnapshot {
        self.inner
            .state
            .lock()
            .map(|st| st.snapshot(now))
            .unwrap_or(SchedulerSnapshot {
                active_local: 0,
                max_active_local: 1,
                effective_local_cap: 0,
                active_remote: 0,
                max_active_remote: 1,
                queued_count: 0,
                max_queue_len: 1,
                pressure_band: PressureBand::TelemetryUnknown,
                host_avail_mib: None,
                swap_used_pct: None,
                queued_items: Vec::new(),
            })
    }

    /// Longest wait duration of any currently queued item (for diagnostics/metrics).
    pub fn max_queue_wait(&self, now: Instant) -> Option<Duration> {
        let st = self.inner.state.lock().ok()?;
        st.queue
            .iter()
            .map(|q| now.saturating_duration_since(q.enqueued_at))
            .max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy_pressure(avail_mib: u64) -> MemoryPressure {
        MemoryPressure {
            some_avg10: 0.5,
            full_avg10: 0.0,
            mem_available_pct: (avail_mib as f32 / 8192.0) * 100.0,
            mem_available_mib: avail_mib,
            mem_total_mib: 8192,
            swap_total_mib: 8192,
            swap_free_mib: 7600,
            meminfo_available: true,
            psi_available: true,
        }
    }

    fn test_config(max_local: usize, max_queue: usize) -> SchedulerConfig {
        SchedulerConfig {
            max_active_local: max_local,
            max_active_remote: 3,
            max_queue_len: max_queue,
            min_headroom_mib: 1024,
            local_tree_budget_mib: 2048,
            max_telemetry_age: Duration::from_secs(30),
            hysteresis: PressureHysteresisConfig {
                recovery_dwell: Duration::from_secs(5),
                ..PressureHysteresisConfig::default()
            },
        }
    }

    #[test]
    fn admission_enforces_local_cap_and_separates_remote_http() {
        let t0 = Instant::now();
        let sched = AgentScheduler::new(test_config(2, 8));
        sched.update_telemetry(healthy_pressure(4096), None, t0);

        let p1 = sched
            .try_admit(&AdmissionRequest::new("r1", "t1", "@a", "opencode"), t0)
            .unwrap()
            .expect("slot 1");
        let p2 = sched
            .try_admit(&AdmissionRequest::new("r2", "t2", "@b", "devin"), t0)
            .unwrap()
            .expect("slot 2");

        // 3rd local agent denied at cap.
        let denied = sched
            .try_admit(&AdmissionRequest::new("r3", "t3", "@c", "opencode"), t0)
            .unwrap();
        assert_eq!(
            denied.unwrap_err(),
            QueueReason::ActiveCapReached { active: 2, max: 2 }
        );

        // Remote HTTP turn is separated from local agent slots and admitted.
        let remote = sched
            .try_admit(
                &AdmissionRequest::new("r-remote", "t4", "@d", "anthropic/native"),
                t0,
            )
            .unwrap()
            .expect("remote slot");

        assert_eq!(sched.snapshot_at(t0).active_local, 2);
        assert_eq!(sched.snapshot_at(t0).active_remote, 1);

        // Dropping p1 immediately frees a local slot.
        drop(p1);
        let p3 = sched
            .try_admit(&AdmissionRequest::new("r3", "t3", "@c", "opencode"), t0)
            .unwrap()
            .expect("slot freed");
        drop((p2, p3, remote));
        assert_eq!(sched.snapshot_at(t0).active_local, 0);
        assert_eq!(sched.snapshot_at(t0).active_remote, 0);
    }

    #[test]
    fn pressure_hysteresis_unknown_and_stale_metrics_fail_conservative() {
        let t0 = Instant::now();
        let sched = AgentScheduler::new(test_config(2, 8));

        // Before any telemetry: TelemetryUnknown allows at most 1 conservative local turn.
        let p1 = sched
            .try_admit(&AdmissionRequest::new("u1", "t1", "@a", "opencode"), t0)
            .unwrap()
            .expect("1 conservative slot");
        let u2 = sched
            .try_admit(&AdmissionRequest::new("u2", "t2", "@b", "opencode"), t0)
            .unwrap();
        assert_eq!(u2.unwrap_err(), QueueReason::TelemetryUnavailable);
        drop(p1);

        // Enter Critical pressure -> 0 local slots.
        let critical = MemoryPressure {
            mem_available_mib: 384,
            mem_available_pct: 4.7,
            ..healthy_pressure(384)
        };
        assert_eq!(
            sched.update_telemetry(critical, None, t0),
            PressureBand::Critical
        );
        let denied = sched
            .try_admit(&AdmissionRequest::new("c1", "t1", "@a", "opencode"), t0)
            .unwrap();
        assert!(matches!(denied, Err(QueueReason::MemoryPressure { .. })));

        // Recovery requires both threshold clearance AND recovery_dwell (5s).
        let recovered = healthy_pressure(4096);
        assert_eq!(
            sched.update_telemetry(recovered.clone(), None, t0 + Duration::from_secs(2)),
            PressureBand::Critical,
            "must stay Critical during dwell window"
        );
        assert_eq!(
            sched.update_telemetry(recovered.clone(), None, t0 + Duration::from_secs(8)),
            PressureBand::Normal,
            "recovers after dwell window"
        );

        // Stale telemetry (> 30s old) reverts to TelemetryUnknown.
        let stale_t = t0 + Duration::from_secs(45);
        assert_eq!(
            sched.snapshot_at(stale_t).pressure_band,
            PressureBand::TelemetryUnknown
        );
    }

    #[test]
    fn unknown_active_tree_memory_never_treated_as_zero() {
        let t0 = Instant::now();
        let sched = AgentScheduler::new(test_config(2, 8));
        let mut per_root = HashMap::new();
        per_root.insert(4242, quel_mux::ProcessTreeMemory::unknown());
        let unknown_trees = ProcessTreesAccounting {
            per_root,
            total_mem_mib: 0.0,
            total_process_count: 0,
            source: MemorySource::Unknown,
        };
        sched.update_telemetry(healthy_pressure(4096), Some(unknown_trees), t0);

        let p1 = sched
            .try_admit(&AdmissionRequest::new("t1", "th1", "@a", "opencode"), t0)
            .unwrap()
            .expect("first local slot");
        let denied = sched
            .try_admit(&AdmissionRequest::new("t2", "th2", "@b", "devin"), t0)
            .unwrap();
        assert_eq!(denied.unwrap_err(), QueueReason::UnknownActiveTreeMemory);
        drop(p1);
    }

    #[tokio::test]
    async fn fifo_queue_fairness_bounds_duplicates_and_cancellation() {
        let t0 = Instant::now();
        let sched = AgentScheduler::new(test_config(1, 2));
        sched.update_telemetry(healthy_pressure(4096), None, t0);

        let cancel_all = CancellationToken::new();
        let p1 = sched
            .acquire_or_queue(
                AdmissionRequest::new("run-1", "t1", "@a", "opencode"),
                &cancel_all,
                |_| {},
            )
            .await
            .expect("run-1 admitted");

        // Duplicate active run_id is rejected immediately.
        let dup = sched
            .acquire_or_queue(
                AdmissionRequest::new("run-1", "t1", "@a", "opencode"),
                &cancel_all,
                |_| {},
            )
            .await;
        assert_eq!(
            dup.unwrap_err(),
            AdmissionError::DuplicateRunId("run-1".into())
        );

        // Enqueue run-2 (position 1) and run-3 (position 2).
        let sched2 = sched.clone();
        let c2 = CancellationToken::new();
        let c2_child = c2.clone();
        let order = Arc::new(Mutex::new(Vec::<String>::new()));
        let order2 = order.clone();
        let h2 = tokio::spawn(async move {
            let permit = sched2
                .acquire_or_queue(
                    AdmissionRequest::new("run-2", "t2", "@b", "opencode"),
                    &c2_child,
                    |_| {},
                )
                .await?;
            order2.lock().unwrap().push("run-2".into());
            drop(permit);
            Ok::<_, AdmissionError>(())
        });

        let sched3 = sched.clone();
        let c3 = CancellationToken::new();
        let c3_child = c3.clone();
        let order3 = order.clone();
        let h3 = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(15)).await;
            let permit = sched3
                .acquire_or_queue(
                    AdmissionRequest::new("run-3", "t3", "@c", "devin"),
                    &c3_child,
                    |_| {},
                )
                .await?;
            order3.lock().unwrap().push("run-3".into());
            drop(permit);
            Ok::<_, AdmissionError>(())
        });

        // Wait until both are queued.
        for _ in 0..50 {
            if sched.snapshot().queued_count == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(sched.snapshot().queued_count, 2);

        // Queue bound (max_queue = 2) rejects run-4 immediately.
        let overflow = sched
            .acquire_or_queue(
                AdmissionRequest::new("run-4", "t4", "@d", "opencode"),
                &cancel_all,
                |_| {},
            )
            .await;
        assert_eq!(
            overflow.unwrap_err(),
            AdmissionError::QueueFull {
                queued: 2,
                max_queue: 2
            }
        );

        // Cancel run-2 while queued -> must return Cancelled without ever running.
        c2.cancel();
        assert_eq!(h2.await.unwrap().unwrap_err(), AdmissionError::Cancelled);

        // Release run-1 -> run-3 immediately wakes and runs.
        drop(p1);
        h3.await.unwrap().expect("run-3 runs cleanly");
        assert_eq!(*order.lock().unwrap(), vec!["run-3".to_string()]);
        assert_eq!(sched.snapshot().active_local, 0);
        assert_eq!(sched.snapshot().queued_count, 0);
    }

    #[tokio::test]
    async fn simultaneous_reservations_never_oversubscribe_and_panic_releases_slot() {
        let sched = AgentScheduler::new(test_config(2, 16));
        sched.update_telemetry(healthy_pressure(4096), None, Instant::now());

        let active_peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let active_now = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut handles = Vec::new();
        for i in 0..8 {
            let s = sched.clone();
            let peak = active_peak.clone();
            let now_cnt = active_now.clone();
            handles.push(tokio::spawn(async move {
                let cancel = CancellationToken::new();
                let _permit = s
                    .acquire_or_queue(
                        AdmissionRequest::new(format!("sim-{i}"), format!("t-{i}"), "@a", "devin"),
                        &cancel,
                        |_| {},
                    )
                    .await
                    .unwrap();
                let cur = now_cnt.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                peak.fetch_max(cur, std::sync::atomic::Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(10)).await;
                now_cnt.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                if i == 0 {
                    panic!("simulated task panic while holding permit");
                }
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        assert!(
            active_peak.load(std::sync::atomic::Ordering::SeqCst) <= 2,
            "must never oversubscribe max_active_local=2"
        );
        assert_eq!(
            sched.snapshot().active_local,
            0,
            "panic must not leak admission slot"
        );
    }

    #[tokio::test]
    async fn spawn_failure_releases_slot_and_wakes_queued_waiter() {
        let sched = AgentScheduler::new(test_config(1, 4));
        sched.update_telemetry(healthy_pressure(4096), None, Instant::now());
        let cancel = CancellationToken::new();

        let p1 = sched
            .acquire_or_queue(
                AdmissionRequest::new("spawn-fail", "t1", "@a", "opencode"),
                &cancel,
                |_| {},
            )
            .await
            .unwrap();

        let s2 = sched.clone();
        let c2 = cancel.clone();
        let waiter = tokio::spawn(async move {
            let permit = s2
                .acquire_or_queue(
                    AdmissionRequest::new("next-ok", "t2", "@b", "devin"),
                    &c2,
                    |_| {},
                )
                .await
                .unwrap();
            permit.run_id().to_string()
        });

        for _ in 0..50 {
            if sched.snapshot().queued_count == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(sched.snapshot().queued_count, 1);

        // Simulate process launch error dropping p1 early.
        let spawn_result: Result<(), &str> = {
            let _held = p1;
            Err("simulated spawn failure")
        };
        assert!(spawn_result.is_err());

        let woken_id = tokio::time::timeout(Duration::from_secs(2), waiter)
            .await
            .expect("queued waiter must wake immediately")
            .unwrap();
        assert_eq!(woken_id, "next-ok");
        assert_eq!(sched.snapshot().active_local, 0);
    }

    #[test]
    fn resume_capability_distinguishes_resumable_cold_start_and_unavailable() {
        assert_eq!(
            ResumeCapability::for_runtime("opencode", false, false),
            ResumeCapability::Resumable
        );
        assert_eq!(
            ResumeCapability::for_runtime("opencode", true, false),
            ResumeCapability::ColdStartOnly
        );
        assert_eq!(
            ResumeCapability::for_runtime("devin", false, true),
            ResumeCapability::Resumable
        );
        assert_eq!(
            ResumeCapability::for_runtime("devin", false, false),
            ResumeCapability::ColdStartOnly
        );
        assert_eq!(
            ResumeCapability::for_runtime("custom-unknown-cli", false, false),
            ResumeCapability::Unavailable
        );
    }
}
