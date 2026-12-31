use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

/// Detected Linux cgroup v2 & swap capabilities for the current user session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CgroupCaps {
    pub memory: bool,
    pub cpu: bool,
    pub pids: bool,
    pub io: bool,
    pub has_zram: bool,
    pub zram_headroom_pct: f32,
    pub reclaim_swappiness_supported: bool,
    pub total_ram_mib: u64,
}

impl CgroupCaps {
    /// Detect host cgroup v2 delegation (`cpu memory pids`, omitting undelegated `io`)
    /// and swap/zram topology without failing on non-systemd or container hosts.
    pub fn detect() -> Self {
        let mut caps = Self {
            memory: false,
            cpu: false,
            pids: false,
            io: false,
            has_zram: false,
            zram_headroom_pct: 0.0,
            reclaim_swappiness_supported: kernel_major_minor()
                .is_some_and(|(maj, min)| maj > 6 || (maj == 6 && min >= 8)),
            total_ram_mib: read_total_ram_mib().unwrap_or(8192),
        };

        if let Some(ctrl_path) = user_cgroup_controllers_path()
            && let Ok(text) = std::fs::read_to_string(ctrl_path)
        {
            for tok in text.split_whitespace() {
                match tok {
                    "memory" => caps.memory = true,
                    "cpu" => caps.cpu = true,
                    "pids" => caps.pids = true,
                    "io" => caps.io = true,
                    _ => {}
                }
            }
        }

        if let Ok(mm_stat) = std::fs::read_to_string("/sys/block/zram0/mm_stat") {
            let nums: Vec<u64> = mm_stat
                .split_whitespace()
                .filter_map(|s| s.parse::<u64>().ok())
                .collect();
            if nums.len() >= 4 {
                caps.has_zram = true;
                let mem_used_total = nums[2] as f32;
                let mem_limit = nums[3] as f32;
                caps.zram_headroom_pct = if mem_limit > 0.0 {
                    ((1.0 - (mem_used_total / mem_limit)).clamp(0.0, 1.0)) * 100.0
                } else {
                    50.0
                };
            }
        }

        caps
    }

    /// Recommended Hot worker cap based on detected host RAM (2 on <= 8 GiB, 3 on > 8 GiB).
    pub fn recommended_hot_cap(&self) -> usize {
        if self.total_ram_mib <= 8_704 { 2 } else { 3 }
    }

    /// Build the safe payload for cgroup v2 `memory.reclaim` based on swap topology.
    /// - If zram is active with >25% headroom: `swappiness=180` (compress anon pages to zram).
    /// - If only disk swapfile/partition exists: `swappiness=0` on Linux >= 6.8 (page cache only).
    pub fn reclaim_payload(&self, chunk_bytes: u64) -> Option<String> {
        if self.has_zram && self.zram_headroom_pct > 25.0 {
            if self.reclaim_swappiness_supported {
                Some(format!("{chunk_bytes} swappiness=180"))
            } else {
                Some(chunk_bytes.to_string())
            }
        } else if self.reclaim_swappiness_supported {
            Some(format!("{chunk_bytes} swappiness=0"))
        } else {
            // Avoid aggressive disk swap thrash on pre-6.8 kernels without zram
            None
        }
    }
}

/// Snapshot of Linux PSI `/proc/pressure/memory` + `/proc/meminfo` (including swap).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryPressure {
    pub some_avg10: f32,
    pub full_avg10: f32,
    pub mem_available_pct: f32,
    pub mem_available_mib: u64,
    #[serde(default)]
    pub mem_total_mib: u64,
    #[serde(default)]
    pub swap_total_mib: u64,
    #[serde(default)]
    pub swap_free_mib: u64,
    #[serde(default)]
    pub meminfo_available: bool,
    #[serde(default)]
    pub psi_available: bool,
}

impl MemoryPressure {
    pub fn read_host() -> Self {
        Self::read_from_proc(Path::new("/proc"))
    }

    /// Read memory, swap, and PSI telemetry from a `/proc`-compatible root directory.
    /// Explicitly records `meminfo_available` and `psi_available` so missing or unreadable
    /// telemetry is never misread as zero pressure.
    pub fn read_from_proc(proc_root: &Path) -> Self {
        let mut p = Self::default();
        if let Ok(psi) = std::fs::read_to_string(proc_root.join("pressure/memory")) {
            let mut saw_some = false;
            let mut saw_full = false;
            for line in psi.lines() {
                if line.starts_with("some ") {
                    if let Some(v) = parse_psi_avg10(line) {
                        p.some_avg10 = v;
                        saw_some = true;
                    }
                } else if line.starts_with("full ")
                    && let Some(v) = parse_psi_avg10(line)
                {
                    p.full_avg10 = v;
                    saw_full = true;
                }
            }
            p.psi_available = saw_some || saw_full;
        }
        if let Ok(meminfo) = std::fs::read_to_string(proc_root.join("meminfo")) {
            let mut total_kib = 0u64;
            let mut avail_kib = 0u64;
            let mut saw_avail = false;
            let mut swap_total_kib = 0u64;
            let mut swap_free_kib = 0u64;
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kib = parse_kib(rest);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kib = parse_kib(rest);
                    saw_avail = true;
                } else if let Some(rest) = line.strip_prefix("SwapTotal:") {
                    swap_total_kib = parse_kib(rest);
                } else if let Some(rest) = line.strip_prefix("SwapFree:") {
                    swap_free_kib = parse_kib(rest);
                }
            }
            p.mem_total_mib = total_kib / 1024;
            p.mem_available_mib = avail_kib / 1024;
            p.swap_total_mib = swap_total_kib / 1024;
            p.swap_free_mib = swap_free_kib / 1024;
            if total_kib > 0 && saw_avail {
                p.mem_available_pct = (avail_kib as f32 / total_kib as f32) * 100.0;
                p.meminfo_available = true;
            }
        }
        p
    }

    /// Fraction of configured swap currently used (`0.0..=100.0`), or `None` if no swap is
    /// configured or `/proc/meminfo` was unavailable.
    pub fn swap_used_pct(&self) -> Option<f32> {
        if !self.meminfo_available || self.swap_total_mib == 0 {
            return None;
        }
        let used = self.swap_total_mib.saturating_sub(self.swap_free_mib);
        Some((used as f32 / self.swap_total_mib as f32) * 100.0)
    }

    /// True when host `/proc/meminfo` was readable with a non-zero `MemTotal`.
    pub fn is_telemetry_available(&self) -> bool {
        self.meminfo_available && self.mem_total_mib > 0
    }

    /// Returns true if host memory is under pressure and Quel should evict or offload.
    pub fn is_high_pressure(&self) -> bool {
        self.some_avg10 > 12.0
            || self.full_avg10 > 2.0
            || (self.mem_available_pct > 0.0 && self.mem_available_pct < 15.0)
            || self.swap_used_pct().is_some_and(|pct| pct > 80.0)
    }
}

/// Hysteresis-stabilized memory pressure band used for admission control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PressureBand {
    /// Ample RAM/swap headroom and low PSI stalls.
    Normal,
    /// Tight RAM/swap or elevated PSI `some` stalls — cap admission conservatively.
    Constrained,
    /// Severe RAM/swap or PSI `full` stalls — deny new local agent starts until recovery.
    Critical,
    /// Host memory telemetry is missing or stale — fail conservative (never treat as 0 pressure).
    TelemetryUnknown,
}

/// Enter/exit thresholds and minimum dwell for [`PressureHysteresis`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressureHysteresisConfig {
    pub constrained_enter_avail_mib: u64,
    pub constrained_exit_avail_mib: u64,
    pub constrained_enter_avail_pct: f32,
    pub constrained_exit_avail_pct: f32,
    pub constrained_enter_psi_some: f32,
    pub constrained_exit_psi_some: f32,
    pub constrained_enter_swap_pct: f32,
    pub constrained_exit_swap_pct: f32,
    pub critical_enter_avail_mib: u64,
    pub critical_exit_avail_mib: u64,
    pub critical_enter_avail_pct: f32,
    pub critical_exit_avail_pct: f32,
    pub critical_enter_psi_full: f32,
    pub critical_exit_psi_full: f32,
    pub critical_enter_swap_pct: f32,
    pub critical_exit_swap_pct: f32,
    pub recovery_dwell: Duration,
}

impl Default for PressureHysteresisConfig {
    fn default() -> Self {
        // Conservative defaults for ordinary 8 GiB Linux laptops.
        Self {
            constrained_enter_avail_mib: 1024,
            constrained_exit_avail_mib: 1280,
            constrained_enter_avail_pct: 16.0,
            constrained_exit_avail_pct: 20.0,
            constrained_enter_psi_some: 12.0,
            constrained_exit_psi_some: 6.0,
            constrained_enter_swap_pct: 70.0,
            constrained_exit_swap_pct: 60.0,
            critical_enter_avail_mib: 512,
            critical_exit_avail_mib: 768,
            critical_enter_avail_pct: 8.0,
            critical_exit_avail_pct: 12.0,
            critical_enter_psi_full: 3.0,
            critical_exit_psi_full: 1.0,
            critical_enter_swap_pct: 85.0,
            critical_exit_swap_pct: 75.0,
            recovery_dwell: Duration::from_secs(5),
        }
    }
}

/// Stateful hysteresis filter that escalates immediately on pressure spikes and requires
/// both exit-threshold clearance and a minimum dwell window before recovering.
#[derive(Debug, Clone)]
pub struct PressureHysteresis {
    cfg: PressureHysteresisConfig,
    band: PressureBand,
    recovery_candidate_since: Option<std::time::Instant>,
}

impl PressureHysteresis {
    pub fn new(cfg: PressureHysteresisConfig) -> Self {
        Self {
            cfg,
            band: PressureBand::Normal,
            recovery_candidate_since: None,
        }
    }

    pub fn band(&self) -> PressureBand {
        self.band
    }

    pub fn config(&self) -> PressureHysteresisConfig {
        self.cfg
    }

    pub fn update(&mut self, pressure: &MemoryPressure, now: std::time::Instant) -> PressureBand {
        if !pressure.is_telemetry_available() {
            self.band = PressureBand::TelemetryUnknown;
            self.recovery_candidate_since = None;
            return self.band;
        }
        let swap_pct = pressure.swap_used_pct().unwrap_or(0.0);
        let enters_critical = pressure.mem_available_mib < self.cfg.critical_enter_avail_mib
            || pressure.mem_available_pct < self.cfg.critical_enter_avail_pct
            || (pressure.psi_available && pressure.full_avg10 > self.cfg.critical_enter_psi_full)
            || swap_pct > self.cfg.critical_enter_swap_pct;
        let clears_critical = pressure.mem_available_mib >= self.cfg.critical_exit_avail_mib
            && pressure.mem_available_pct >= self.cfg.critical_exit_avail_pct
            && (!pressure.psi_available || pressure.full_avg10 <= self.cfg.critical_exit_psi_full)
            && swap_pct <= self.cfg.critical_exit_swap_pct;

        let enters_constrained = pressure.mem_available_mib < self.cfg.constrained_enter_avail_mib
            || pressure.mem_available_pct < self.cfg.constrained_enter_avail_pct
            || (pressure.psi_available
                && pressure.some_avg10 > self.cfg.constrained_enter_psi_some)
            || swap_pct > self.cfg.constrained_enter_swap_pct;
        let clears_constrained = pressure.mem_available_mib >= self.cfg.constrained_exit_avail_mib
            && pressure.mem_available_pct >= self.cfg.constrained_exit_avail_pct
            && (!pressure.psi_available
                || pressure.some_avg10 <= self.cfg.constrained_exit_psi_some)
            && swap_pct <= self.cfg.constrained_exit_swap_pct;

        // Escalations happen immediately.
        if enters_critical {
            self.band = PressureBand::Critical;
            self.recovery_candidate_since = None;
            return self.band;
        }

        match self.band {
            PressureBand::TelemetryUnknown => {
                self.band = if enters_constrained {
                    PressureBand::Constrained
                } else {
                    PressureBand::Normal
                };
                self.recovery_candidate_since = None;
            }
            PressureBand::Normal => {
                if enters_constrained {
                    self.band = PressureBand::Constrained;
                }
                self.recovery_candidate_since = None;
            }
            PressureBand::Constrained => {
                if clears_constrained {
                    let since = *self.recovery_candidate_since.get_or_insert(now);
                    if now.saturating_duration_since(since) >= self.cfg.recovery_dwell {
                        self.band = PressureBand::Normal;
                        self.recovery_candidate_since = None;
                    }
                } else {
                    self.recovery_candidate_since = None;
                }
            }
            PressureBand::Critical => {
                if clears_critical {
                    let since = *self.recovery_candidate_since.get_or_insert(now);
                    if now.saturating_duration_since(since) >= self.cfg.recovery_dwell {
                        self.band = if clears_constrained {
                            PressureBand::Normal
                        } else {
                            PressureBand::Constrained
                        };
                        self.recovery_candidate_since = None;
                    }
                } else {
                    self.recovery_candidate_since = None;
                }
            }
        }
        self.band
    }
}

/// 4-slot semaphore gating heavy build/test commands so 20 bots never spawn 20 `cargo build`s.
#[derive(Debug, Clone)]
pub struct HeavyCmdSemaphore {
    sem: Arc<Semaphore>,
    max_slots: usize,
}

impl HeavyCmdSemaphore {
    pub fn new(max_slots: usize) -> Self {
        let slots = max_slots.max(1);
        Self {
            sem: Arc::new(Semaphore::new(slots)),
            max_slots: slots,
        }
    }

    pub async fn acquire(&self) -> Result<OwnedSemaphorePermit> {
        Ok(self.sem.clone().acquire_owned().await?)
    }

    /// Acquire a heavy command slot, aborting immediately and returning `Ok(None)` if `cancel` fires.
    pub async fn acquire_cancellable(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Option<OwnedSemaphorePermit>> {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        tokio::select! {
            biased;
            _ = cancel.cancelled() => Ok(None),
            res = self.sem.clone().acquire_owned() => Ok(Some(res?)),
        }
    }

    pub fn active_slots(&self) -> usize {
        self.max_slots.saturating_sub(self.sem.available_permits())
    }

    pub fn max_slots(&self) -> usize {
        self.max_slots
    }

    /// Classify whether a shell command should acquire a heavy slot.
    pub fn is_heavy_command(cmd: &str) -> bool {
        let lower = cmd.to_lowercase();
        [
            "cargo build",
            "cargo test",
            "cargo check",
            "cargo clippy",
            "npm test",
            "npm run build",
            "pnpm build",
            "pnpm test",
            "yarn build",
            "pytest",
            "docker build",
            "ffmpeg",
            "colab",
            "make ",
            "ninja",
        ]
        .iter()
        .any(|pat| lower.contains(pat))
    }
}

/// Immediately `SIGKILL` the process group led by `pid` (children spawned with `process_group(0)`).
/// Used when a turn task is aborted or a pooled daemon shuts down so grandchildren
/// (e.g. `warden` -> `strace` -> `bwrap` -> CLI) never linger.
///
/// Warden launches its sandbox under strace in a separate process group, so killing only
/// `-pid` can leave the traced sandbox reparented and alive. Snapshot and kill all descendants too.
pub fn kill_process_group(pid: u32) {
    #[cfg(unix)]
    {
        let descendants = descendant_pids(pid);
        // SAFETY: signalling a process group we created via `process_group(0)`; ESRCH is harmless.
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
            for child in descendants {
                if child != pid {
                    libc::kill(child as libc::pid_t, libc::SIGKILL);
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

#[cfg(target_os = "linux")]
fn descendant_pids(root_pid: u32) -> Vec<u32> {
    use std::collections::HashMap;
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else {
                continue;
            };
            if let Some(ppid) = rest
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<u32>().ok())
            {
                children.entry(ppid).or_default().push(pid);
            }
        }
    }
    let mut out = Vec::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children.get(&pid) {
            for kid in kids {
                if *kid != root_pid && !out.contains(kid) {
                    out.push(*kid);
                    stack.push(*kid);
                }
            }
        }
    }
    out
}

#[cfg(all(unix, not(target_os = "linux")))]
fn descendant_pids(_root_pid: u32) -> Vec<u32> {
    Vec::new()
}

/// How a process-tree memory reading was obtained from `/proc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemorySource {
    /// Every accounted process in the tree was read via `/proc/<pid>/smaps_rollup` (`Pss:`).
    Pss,
    /// Every accounted process in the tree fell back to `/proc/<pid>/status` (`VmRSS:`).
    RssFallback,
    /// Some processes in the tree used `Pss:` and others fell back to `VmRSS:`.
    Mixed,
    /// At least one process in the tree had a readable reading (`Pss:` or `VmRSS:`),
    /// while at least one other process in the tree was unreadable or disappeared mid-scan.
    Partial,
    /// No process in the tree could be read (missing root, unreadable `/proc`, or non-Linux).
    Unknown,
}

impl MemorySource {
    pub fn from_counts(
        pss_count: usize,
        rss_fallback_count: usize,
        unreadable_count: usize,
    ) -> Self {
        let readable = pss_count + rss_fallback_count;
        if readable == 0 {
            Self::Unknown
        } else if unreadable_count > 0 {
            Self::Partial
        } else if pss_count > 0 && rss_fallback_count > 0 {
            Self::Mixed
        } else if pss_count > 0 {
            Self::Pss
        } else {
            Self::RssFallback
        }
    }
}

/// Explicit process-tree memory accounting for one root PID.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProcessTreeMemory {
    /// Summed memory (MiB) across processes attributed to this root.
    pub mem_mib: f32,
    /// Provenance / completeness of `mem_mib`.
    pub source: MemorySource,
    /// Number of live processes attributed to this root (0 when root is missing).
    pub process_count: usize,
    /// Number of attributed processes read via `Pss:`.
    pub pss_count: usize,
    /// Number of attributed processes read via `VmRSS:` fallback.
    pub rss_fallback_count: usize,
    /// Number of attributed processes whose memory could not be read.
    pub unreadable_count: usize,
    /// Linux `/proc/<pid>/stat` field 22 (`starttime`, clock ticks since boot) of the root PID,
    /// used by callers to detect same-numeric-PID reuse.
    #[serde(default)]
    pub root_start_time: Option<u64>,
}

impl ProcessTreeMemory {
    pub const fn unknown() -> Self {
        Self {
            mem_mib: 0.0,
            source: MemorySource::Unknown,
            process_count: 0,
            pss_count: 0,
            rss_fallback_count: 0,
            unreadable_count: 0,
            root_start_time: None,
        }
    }

    /// Compact, human-readable memory badge distinguishing `Pss`, `RssFallback`, `Mixed`,
    /// `Partial`, and `Unknown` without cluttering the TUI.
    pub fn format_badge(&self) -> String {
        match self.source {
            MemorySource::Unknown => "RAM ?".to_string(),
            MemorySource::Pss => format!("{:.0} MiB", self.mem_mib),
            MemorySource::RssFallback => format!("{:.0} MiB rss", self.mem_mib),
            MemorySource::Mixed => format!("{:.0} MiB mix", self.mem_mib),
            MemorySource::Partial => format!("{:.0} MiB part", self.mem_mib),
        }
    }
}

/// Result of a single-pass `/proc` accounting scan across one or more root PIDs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessTreesAccounting {
    /// Per-root accounting keyed by root PID. Overlapping roots use nearest-root
    /// attribution and shared descendants are claimed at most once, preventing double-counting.
    pub per_root: std::collections::HashMap<u32, ProcessTreeMemory>,
    /// Deduplicated total memory (MiB) across all requested roots.
    pub total_mem_mib: f32,
    /// Deduplicated total live process count across all requested roots.
    pub total_process_count: usize,
    /// Aggregate provenance across all attributed processes.
    pub source: MemorySource,
}

/// Non-blocking single-flight gate preventing overlapping `/proc` sampling jobs.
#[derive(Debug, Clone, Default)]
pub struct SamplingGate {
    in_flight: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// RAII permit released automatically when a sampling job finishes or unwinds.
#[derive(Debug)]
pub struct SamplingPermit {
    in_flight: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SamplingGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Try to acquire the single sampling slot. Returns `None` if a job is already running.
    pub fn try_acquire(&self) -> Option<SamplingPermit> {
        self.in_flight
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .ok()
            .map(|_| SamplingPermit {
                in_flight: std::sync::Arc::clone(&self.in_flight),
            })
    }

    pub fn is_in_flight(&self) -> bool {
        self.in_flight.load(std::sync::atomic::Ordering::Acquire)
    }
}

impl Drop for SamplingPermit {
    fn drop(&mut self) {
        self.in_flight
            .store(false, std::sync::atomic::Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PidMemKind {
    Pss,
    RssFallback,
    Unreadable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PidMemReading {
    kib: u64,
    kind: PidMemKind,
}

/// Real memory (MiB) of `root_pid` plus all of its descendants, summing `Pss` from
/// `/proc/<pid>/smaps_rollup` (falling back to `VmRSS`). `None` on non-Linux or if `root_pid` is gone.
pub fn process_tree_mem_mib(root_pid: u32) -> Option<f32> {
    process_trees_mem_mib(&[root_pid]).remove(&root_pid)
}

/// Explicit accounting for a single `root_pid` and its descendants.
pub fn process_tree_accounting(root_pid: u32) -> ProcessTreeMemory {
    process_trees_accounting(&[root_pid])
        .per_root
        .remove(&root_pid)
        .unwrap_or_else(ProcessTreeMemory::unknown)
}

/// Batch version of [`process_tree_mem_mib`]: scans `/proc` ONCE for all requested `root_pids`
/// (O(P) instead of O(N × P) when monitoring 10–20 concurrent agents).
pub fn process_trees_mem_mib(root_pids: &[u32]) -> std::collections::HashMap<u32, f32> {
    let accounting = process_trees_accounting(root_pids);
    accounting
        .per_root
        .into_iter()
        .filter(|(_, m)| m.process_count > 0)
        .map(|(pid, m)| (pid, m.mem_mib))
        .collect()
}

/// Batch explicit process-tree accounting: scans `/proc` ONCE for all requested `root_pids`,
/// caches per-PID memory readings, attributes overlapping roots to their nearest root, and
/// claims shared descendants at most once so totals never double-count.
pub fn process_trees_accounting(root_pids: &[u32]) -> ProcessTreesAccounting {
    #[cfg(target_os = "linux")]
    {
        sample_process_trees_from(Path::new("/proc"), root_pids)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut per_root = std::collections::HashMap::new();
        for &pid in root_pids {
            per_root.insert(pid, ProcessTreeMemory::unknown());
        }
        ProcessTreesAccounting {
            per_root,
            total_mem_mib: 0.0,
            total_process_count: 0,
            source: MemorySource::Unknown,
        }
    }
}

/// Read `/proc/<pid>/stat` field 22 (`starttime`, clock ticks since boot) on Linux.
/// Used together with `pid` to detect same-numeric-PID reuse across turns.
pub fn read_pid_start_time(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        read_pid_start_time_from(Path::new("/proc"), pid)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

fn read_pid_start_time_from(proc_root: &Path, pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(proc_root.join(pid.to_string()).join("stat")).ok()?;
    parse_stat_ppid_and_starttime(&stat)?.1
}

/// Parse `(ppid, starttime)` from a `/proc/<pid>/stat` line.
/// Format: `pid (comm) S ppid ... starttime ...` where `comm` may contain spaces/parens.
fn parse_stat_ppid_and_starttime(stat: &str) -> Option<(u32, Option<u64>)> {
    let rest = stat.rsplit_once(')').map(|(_, r)| r)?;
    let mut fields = rest.split_whitespace();
    // After ')': 0=state, 1=ppid, ..., 19=starttime (field 22 of /proc/<pid>/stat).
    let ppid = fields.nth(1)?.parse::<u32>().ok()?;
    let start_time = fields.nth(17).and_then(|v| v.parse::<u64>().ok());
    Some((ppid, start_time))
}

/// Core single-pass `/proc` accounting engine parameterized by `proc_root` for deterministic tests.
pub(crate) fn sample_process_trees_from(
    proc_root: &Path,
    root_pids: &[u32],
) -> ProcessTreesAccounting {
    use std::collections::{HashMap, HashSet};

    let mut per_root: HashMap<u32, ProcessTreeMemory> = HashMap::new();
    if root_pids.is_empty() {
        return ProcessTreesAccounting {
            per_root,
            total_mem_mib: 0.0,
            total_process_count: 0,
            source: MemorySource::Unknown,
        };
    }

    let mut unique_roots: Vec<u32> = Vec::with_capacity(root_pids.len());
    let mut root_set: HashSet<u32> = HashSet::with_capacity(root_pids.len());
    for &pid in root_pids {
        if root_set.insert(pid) {
            unique_roots.push(pid);
        }
    }

    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut alive: HashSet<u32> = HashSet::new();
    let mut root_start_times: HashMap<u32, u64> = HashMap::with_capacity(root_set.len());
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        for pid in unique_roots {
            per_root.insert(pid, ProcessTreeMemory::unknown());
        }
        return ProcessTreesAccounting {
            per_root,
            total_mem_mib: 0.0,
            total_process_count: 0,
            source: MemorySource::Unknown,
        };
    };

    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        alive.insert(pid);
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some((ppid, start_time)) = parse_stat_ppid_and_starttime(&stat) else {
            continue;
        };
        if root_set.contains(&pid)
            && let Some(st) = start_time
        {
            root_start_times.insert(pid, st);
        }
        if ppid != pid {
            children.entry(ppid).or_default().push(pid);
        }
    }

    let mut res = account_process_graph(&alive, &children, root_pids, |pid| {
        read_pid_mem_from(proc_root, pid)
    });
    for (pid, mem) in &mut res.per_root {
        mem.root_start_time = root_start_times.get(pid).copied();
    }
    res
}

/// Pure graph-accounting kernel shared by `/proc` sampling and deterministic unit tests.
/// Uses per-PID memoization, nearest-root attribution for overlapping roots, and single-claim
/// visitation to prevent cycles and shared-descendant double-counting.
fn account_process_graph<F>(
    alive: &std::collections::HashSet<u32>,
    children: &std::collections::HashMap<u32, Vec<u32>>,
    root_pids: &[u32],
    mut read_mem: F,
) -> ProcessTreesAccounting
where
    F: FnMut(u32) -> PidMemReading,
{
    use std::collections::{HashMap, HashSet};

    let mut per_root: HashMap<u32, ProcessTreeMemory> = HashMap::new();
    if root_pids.is_empty() {
        return ProcessTreesAccounting {
            per_root,
            total_mem_mib: 0.0,
            total_process_count: 0,
            source: MemorySource::Unknown,
        };
    }

    let mut unique_roots: Vec<u32> = Vec::with_capacity(root_pids.len());
    let mut root_set: HashSet<u32> = HashSet::with_capacity(root_pids.len());
    for &pid in root_pids {
        if root_set.insert(pid) {
            unique_roots.push(pid);
        }
    }

    // Only keep requested roots that are actually alive when guarding against overlapping roots.
    let alive_roots: HashSet<u32> = unique_roots
        .iter()
        .copied()
        .filter(|pid| alive.contains(pid))
        .collect();

    let mut mem_cache: HashMap<u32, PidMemReading> = HashMap::new();
    let mut claimed: HashSet<u32> = HashSet::new();
    let mut total_kib = 0u64;
    let mut total_process_count = 0usize;
    let mut total_pss = 0usize;
    let mut total_rss_fallback = 0usize;
    let mut total_unreadable = 0usize;

    for root_pid in unique_roots {
        if !alive_roots.contains(&root_pid) {
            per_root.insert(root_pid, ProcessTreeMemory::unknown());
            continue;
        }
        if !claimed.insert(root_pid) {
            per_root.insert(root_pid, ProcessTreeMemory::unknown());
            continue;
        }

        let mut tree_kib = 0u64;
        let mut process_count = 0usize;
        let mut pss_count = 0usize;
        let mut rss_fallback_count = 0usize;
        let mut unreadable_count = 0usize;

        let mut stack = vec![root_pid];
        while let Some(pid) = stack.pop() {
            let reading = *mem_cache.entry(pid).or_insert_with(|| read_mem(pid));
            process_count += 1;
            match reading.kind {
                PidMemKind::Pss => {
                    pss_count += 1;
                    tree_kib = tree_kib.saturating_add(reading.kib);
                }
                PidMemKind::RssFallback => {
                    rss_fallback_count += 1;
                    tree_kib = tree_kib.saturating_add(reading.kib);
                }
                PidMemKind::Unreadable => {
                    unreadable_count += 1;
                }
            }
            if let Some(kids) = children.get(&pid) {
                for &kid in kids {
                    // Nearest-root attribution: never absorb another requested root's subtree.
                    if alive_roots.contains(&kid) {
                        continue;
                    }
                    // Claim each descendant at most once (prevents cycles and shared double-counting).
                    if claimed.insert(kid) {
                        stack.push(kid);
                    }
                }
            }
        }

        let source = MemorySource::from_counts(pss_count, rss_fallback_count, unreadable_count);
        per_root.insert(
            root_pid,
            ProcessTreeMemory {
                mem_mib: tree_kib as f32 / 1024.0,
                source,
                process_count,
                pss_count,
                rss_fallback_count,
                unreadable_count,
                root_start_time: None,
            },
        );

        total_kib = total_kib.saturating_add(tree_kib);
        total_process_count += process_count;
        total_pss += pss_count;
        total_rss_fallback += rss_fallback_count;
        total_unreadable += unreadable_count;
    }

    ProcessTreesAccounting {
        per_root,
        total_mem_mib: total_kib as f32 / 1024.0,
        total_process_count,
        source: MemorySource::from_counts(total_pss, total_rss_fallback, total_unreadable),
    }
}

fn read_pid_mem_from(proc_root: &Path, pid: u32) -> PidMemReading {
    let field = |filename: &str, key: &str| -> Option<u64> {
        let path = proc_root.join(pid.to_string()).join(filename);
        std::fs::read_to_string(path)
            .ok()?
            .lines()
            .find_map(|l| l.strip_prefix(key).map(parse_kib))
    };
    if let Some(pss_kib) = field("smaps_rollup", "Pss:") {
        PidMemReading {
            kib: pss_kib,
            kind: PidMemKind::Pss,
        }
    } else if let Some(rss_kib) = field("status", "VmRSS:") {
        PidMemReading {
            kib: rss_kib,
            kind: PidMemKind::RssFallback,
        }
    } else {
        PidMemReading {
            kib: 0,
            kind: PidMemKind::Unreadable,
        }
    }
}

/// Snapshot of resident memory (MiB) for the current process and its descendants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemorySnapshot {
    pub self_rss_mib: f64,
    pub children_rss_mib: f64,
    pub total_rss_mib: f64,
    pub child_count: usize,
}

impl MemorySnapshot {
    pub fn format_compact(&self) -> String {
        format!(
            "Memory: self {:.1} MiB · children {:.1} MiB ({}) · total {:.1} MiB",
            self.self_rss_mib, self.children_rss_mib, self.child_count, self.total_rss_mib
        )
    }
}

/// Read current process RSS from `/proc/self/statm` plus the sum of descendant processes'
/// RSS from `/proc/<pid>/statm` on Linux. Returns `None` on non-Linux platforms.
pub fn read_self_and_children_rss() -> Option<MemorySnapshot> {
    #[cfg(target_os = "linux")]
    {
        let page_bytes = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_size = if page_bytes > 0 {
            page_bytes as u64
        } else {
            4096
        };
        let self_pages = parse_statm_resident_pages("/proc/self/statm")?;
        let self_rss_mib = (self_pages * page_size) as f64 / (1024.0 * 1024.0);

        let kids = descendant_pids(std::process::id());
        let mut child_pages = 0u64;
        for pid in &kids {
            if let Some(p) = parse_statm_resident_pages(&format!("/proc/{pid}/statm")) {
                child_pages = child_pages.saturating_add(p);
            }
        }
        let children_rss_mib = (child_pages * page_size) as f64 / (1024.0 * 1024.0);
        Some(MemorySnapshot {
            self_rss_mib,
            children_rss_mib,
            total_rss_mib: self_rss_mib + children_rss_mib,
            child_count: kids.len(),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn parse_statm_resident_pages(path: &str) -> Option<u64> {
    let raw = std::fs::read_to_string(path).ok()?;
    raw.split_whitespace().nth(1)?.parse::<u64>().ok()
}

/// Send `SIGINT` to the spawned child's process group (`killpg`), wait up to `grace`
/// (e.g. 500 ms), and escalate to `SIGKILL` on the entire process group if it ignores `SIGINT`.
pub async fn terminate_process_group(child: &mut tokio::process::Child, grace: Duration) {
    #[cfg(unix)]
    {
        if let Some(pid) = child.id() {
            let pgid = -(pid as libc::pid_t);
            // SAFETY: sending SIGINT to the child's own process group (spawned with process_group(0)).
            unsafe {
                libc::kill(pgid, libc::SIGINT);
            }
            if tokio::time::timeout(grace, child.wait()).await.is_ok() {
                return;
            }
            // Escalate to SIGKILL on the entire process group
            unsafe {
                libc::kill(pgid, libc::SIGKILL);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = grace;
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Run best-effort cgroup v2 `memory.reclaim` on a blocking thread (never blocks Tokio reactor).
/// Handles `EAGAIN` cleanly as normal partial reclaim.
pub async fn reclaim_scope_memory(
    caps: &CgroupCaps,
    scope_cgroup_dir: PathBuf,
    target_bytes: u64,
) -> u64 {
    let Some(payload) = caps.reclaim_payload(target_bytes.min(64 * 1024 * 1024)) else {
        return 0;
    };
    tokio::task::spawn_blocking(move || {
        let current_path = scope_cgroup_dir.join("memory.current");
        let reclaim_path = scope_cgroup_dir.join("memory.reclaim");
        let before = read_u64(&current_path).unwrap_or(0);
        if let Err(err) = std::fs::write(&reclaim_path, payload.as_bytes()) {
            // EAGAIN (os error 11) is expected on partial reclaim
            if err.raw_os_error() != Some(11) {
                return 0;
            }
        }
        let after = read_u64(&current_path).unwrap_or(before);
        before.saturating_sub(after)
    })
    .await
    .unwrap_or(0)
}

/// Linux `org.freedesktop.login1.Manager.Inhibit` sleep inhibitor (holds an `OwnedFd`
/// ONLY while active agent tasks or heavy commands are running).
pub struct SleepInhibitor {
    #[cfg(target_os = "linux")]
    guard_fd: Option<zbus::zvariant::OwnedFd>,
    #[cfg(not(target_os = "linux"))]
    _unused: (),
}

impl Default for SleepInhibitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SleepInhibitor {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            guard_fd: None,
            #[cfg(not(target_os = "linux"))]
            _unused: (),
        }
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.guard_fd.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    pub async fn set_active(&mut self, active: bool, reason: &str) {
        #[cfg(target_os = "linux")]
        {
            if !active {
                self.guard_fd = None;
                return;
            }
            if self.guard_fd.is_some() {
                return;
            }
            if let Ok(conn) = zbus::Connection::system().await
                && let Ok(reply) = conn
                    .call_method(
                        Some("org.freedesktop.login1"),
                        "/org/freedesktop/login1",
                        Some("org.freedesktop.login1.Manager"),
                        "Inhibit",
                        &("sleep:idle", "quel", reason, "block"),
                    )
                    .await
                && let Ok(fd) = reply.body().deserialize::<zbus::zvariant::OwnedFd>()
            {
                self.guard_fd = Some(fd);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (active, reason);
        }
    }
}

fn user_cgroup_controllers_path() -> Option<PathBuf> {
    let raw = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let rel = raw.lines().next()?.split(':').nth(2)?.trim();
    // Walk up to user@<uid>.service if inside a child scope
    let mut path = PathBuf::from("/sys/fs/cgroup").join(rel.trim_start_matches('/'));
    for _ in 0..4 {
        let candidate = path.join("cgroup.controllers");
        if candidate.exists() {
            return Some(candidate);
        }
        if !path.pop() {
            break;
        }
    }
    None
}

fn kernel_major_minor() -> Option<(u32, u32)> {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?;
    let mut parts = release.trim().split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next()?.parse::<u32>().ok()?;
    Some((maj, min))
}

fn read_total_ram_mib() -> Option<u64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            return Some(parse_kib(rest) / 1024);
        }
    }
    None
}

fn parse_psi_avg10(line: &str) -> Option<f32> {
    for tok in line.split_whitespace() {
        if let Some(v) = tok.strip_prefix("avg10=") {
            return v.parse::<f32>().ok();
        }
    }
    None
}

fn parse_kib(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}

fn read_u64(path: &PathBuf) -> Option<u64> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_host_caps_and_heavy_commands() {
        let caps = CgroupCaps::detect();
        assert!(caps.total_ram_mib > 0);
        assert!(HeavyCmdSemaphore::is_heavy_command(
            "cargo test --workspace"
        ));
        assert!(!HeavyCmdSemaphore::is_heavy_command("git status"));
    }

    #[test]
    fn selects_safe_reclaim_swappiness() {
        let disk_only = CgroupCaps {
            memory: true,
            cpu: true,
            pids: true,
            io: false,
            has_zram: false,
            zram_headroom_pct: 0.0,
            reclaim_swappiness_supported: true,
            total_ram_mib: 8192,
        };
        assert_eq!(
            disk_only.reclaim_payload(33_554_432).as_deref(),
            Some("33554432 swappiness=0")
        );

        let with_zram = CgroupCaps {
            has_zram: true,
            zram_headroom_pct: 60.0,
            ..disk_only
        };
        assert_eq!(
            with_zram.reclaim_payload(33_554_432).as_deref(),
            Some("33554432 swappiness=180")
        );
    }

    #[tokio::test]
    async fn heavy_semaphore_acquire_cancellable_aborts_cleanly() {
        let sem = HeavyCmdSemaphore::new(1);
        let permit = sem.acquire().await.unwrap();
        assert_eq!(sem.active_slots(), 1);

        let token = CancellationToken::new();
        let cancel_clone = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            cancel_clone.cancel();
        });

        let res = sem.acquire_cancellable(&token).await.unwrap();
        assert!(res.is_none());
        drop(permit);
        assert_eq!(sem.active_slots(), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_process_group_escalates_sigint_to_sigkill() {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c")
            .arg("trap '' INT; sleep 30")
            .process_group(0)
            .kill_on_drop(true);
        let mut child = cmd.spawn().expect("spawn sh");
        let start = std::time::Instant::now();
        terminate_process_group(&mut child, Duration::from_millis(120)).await;
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "process group should be SIGKILLed promptly after grace period"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn read_self_and_children_rss_returns_positive_self_mib() {
        let snap = read_self_and_children_rss().expect("linux /proc/self/statm should be readable");
        assert!(snap.self_rss_mib > 0.0, "self RSS must be > 0 MiB");
        assert!(snap.total_rss_mib >= snap.self_rss_mib);
        assert!(snap.format_compact().contains("MiB"));
    }

    fn write_fake_proc_pid(
        proc_root: &Path,
        pid: u32,
        ppid: u32,
        pss_kib: Option<u64>,
        vm_rss_kib: Option<u64>,
    ) {
        write_fake_proc_pid_with_start(
            proc_root,
            pid,
            ppid,
            10_000 + u64::from(pid),
            pss_kib,
            vm_rss_kib,
        );
    }

    fn write_fake_proc_pid_with_start(
        proc_root: &Path,
        pid: u32,
        ppid: u32,
        start_time: u64,
        pss_kib: Option<u64>,
        vm_rss_kib: Option<u64>,
    ) {
        let dir = proc_root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        // Include spaces and parens in comm to exercise the rsplit_once(')') parser,
        // and full fields up through field 22 (starttime).
        std::fs::write(
            dir.join("stat"),
            format!(
                "{pid} (agent (worker) 1) S {ppid} 1 1 0 -1 4194304 0 0 0 0 0 0 0 0 20 0 1 0 {start_time} 0 0\n"
            ),
        )
        .unwrap();
        if let Some(pss) = pss_kib {
            std::fs::write(
                dir.join("smaps_rollup"),
                format!("0000-ffff ---p 0000 00:00 0 [rollup]\nRss:            {pss} kB\nPss:            {pss} kB\n"),
            )
            .unwrap();
        }
        if let Some(rss) = vm_rss_kib {
            std::fs::write(
                dir.join("status"),
                format!("Name:\tagent\nPid:\t{pid}\nVmRSS:\t{rss} kB\n"),
            )
            .unwrap();
        }
    }

    fn temp_proc_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quel-mux-proc-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn accounting_explicit_sources_pss_fallback_mixed_partial_unknown() {
        let proc_root = temp_proc_dir("sources");
        // Pure PSS tree: 100 (1 MiB) -> 101 (2 MiB)
        write_fake_proc_pid(&proc_root, 100, 1, Some(1024), Some(4096));
        write_fake_proc_pid(&proc_root, 101, 100, Some(2048), Some(4096));
        // Pure RSS fallback: 200 (no smaps_rollup, VmRSS 3 MiB)
        write_fake_proc_pid(&proc_root, 200, 1, None, Some(3072));
        // Mixed: 300 (PSS 1 MiB) -> 301 (VmRSS 2 MiB)
        write_fake_proc_pid(&proc_root, 300, 1, Some(1024), None);
        write_fake_proc_pid(&proc_root, 301, 300, None, Some(2048));
        // Partial: 400 (PSS 4 MiB) -> 401 (unreadable)
        write_fake_proc_pid(&proc_root, 400, 1, Some(4096), None);
        write_fake_proc_pid(&proc_root, 401, 400, None, None);
        // Unknown (alive but unreadable): 500
        write_fake_proc_pid(&proc_root, 500, 1, None, None);

        let res = sample_process_trees_from(&proc_root, &[100, 200, 300, 400, 500, 9999]);

        let pss = res.per_root[&100];
        assert_eq!(pss.source, MemorySource::Pss);
        assert_eq!(pss.mem_mib, 3.0);
        assert_eq!(pss.process_count, 2);
        assert_eq!(pss.pss_count, 2);
        assert_eq!(pss.rss_fallback_count, 0);
        assert_eq!(pss.unreadable_count, 0);
        assert_eq!(pss.root_start_time, Some(10_100));
        assert_eq!(pss.format_badge(), "3 MiB");
        assert_eq!(read_pid_start_time_from(&proc_root, 100), Some(10_100));

        let rss = res.per_root[&200];
        assert_eq!(rss.source, MemorySource::RssFallback);
        assert_eq!(rss.mem_mib, 3.0);
        assert_eq!(rss.process_count, 1);
        assert_eq!(rss.rss_fallback_count, 1);
        assert_eq!(rss.format_badge(), "3 MiB rss");

        let mixed = res.per_root[&300];
        assert_eq!(mixed.source, MemorySource::Mixed);
        assert_eq!(mixed.mem_mib, 3.0);
        assert_eq!(mixed.process_count, 2);
        assert_eq!(mixed.pss_count, 1);
        assert_eq!(mixed.rss_fallback_count, 1);
        assert_eq!(mixed.format_badge(), "3 MiB mix");

        let partial = res.per_root[&400];
        assert_eq!(partial.source, MemorySource::Partial);
        assert_eq!(partial.mem_mib, 4.0);
        assert_eq!(partial.process_count, 2);
        assert_eq!(partial.pss_count, 1);
        assert_eq!(partial.unreadable_count, 1);
        assert_eq!(partial.format_badge(), "4 MiB part");

        let unreadable = res.per_root[&500];
        assert_eq!(unreadable.source, MemorySource::Unknown);
        assert_eq!(unreadable.mem_mib, 0.0);
        assert_eq!(unreadable.process_count, 1);
        assert_eq!(unreadable.unreadable_count, 1);
        assert_eq!(unreadable.format_badge(), "RAM ?");

        let missing = res.per_root[&9999];
        assert_eq!(missing.source, MemorySource::Unknown);
        assert_eq!(missing.mem_mib, 0.0);
        assert_eq!(missing.process_count, 0);
        assert_eq!(missing.root_start_time, None);
        assert_eq!(missing.format_badge(), "RAM ?");

        assert_eq!(res.total_mem_mib, 13.0);
        assert_eq!(res.total_process_count, 8);
        assert_eq!(res.source, MemorySource::Partial);

        let _ = std::fs::remove_dir_all(&proc_root);
    }

    #[test]
    fn accounting_overlapping_and_duplicate_roots_never_double_count() {
        let proc_root = temp_proc_dir("overlap");
        write_fake_proc_pid(&proc_root, 100, 1, Some(1024), None);
        write_fake_proc_pid(&proc_root, 101, 100, Some(2048), None);
        write_fake_proc_pid(&proc_root, 102, 101, Some(4096), None);

        for roots in [&[100u32, 101][..], &[101, 100][..], &[100, 101, 100][..]] {
            let res = sample_process_trees_from(&proc_root, roots);
            assert_eq!(res.per_root[&100].mem_mib, 1.0);
            assert_eq!(res.per_root[&100].process_count, 1);
            assert_eq!(res.per_root[&101].mem_mib, 6.0);
            assert_eq!(res.per_root[&101].process_count, 2);
            assert_eq!(res.total_mem_mib, 7.0);
            assert_eq!(res.total_process_count, 3);
            assert_eq!(res.source, MemorySource::Pss);
        }

        let _ = std::fs::remove_dir_all(&proc_root);
    }

    #[test]
    fn accounting_shared_descendants_and_cycles_counted_once() {
        use std::collections::{HashMap, HashSet};

        let alive: HashSet<u32> = [100, 101, 200, 201, 300].into_iter().collect();
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        // Shared descendant 300 reachable from both 100 and 200; plus cycles 101->100 and 300->300.
        children.insert(100, vec![101, 300]);
        children.insert(101, vec![100]);
        children.insert(200, vec![201, 300]);
        children.insert(300, vec![300]);

        let mut read_counts: HashMap<u32, usize> = HashMap::new();
        let res = account_process_graph(&alive, &children, &[100, 200], |pid| {
            *read_counts.entry(pid).or_default() += 1;
            PidMemReading {
                kib: 1024,
                kind: PidMemKind::Pss,
            }
        });

        // Every PID read at most once.
        for (&pid, &count) in &read_counts {
            assert_eq!(count, 1, "PID {pid} was read {count} times");
        }
        // Root 100 claims {100, 101, 300} = 3 MiB; root 200 claims {200, 201} = 2 MiB.
        assert_eq!(res.per_root[&100].process_count, 3);
        assert_eq!(res.per_root[&200].process_count, 2);
        assert_eq!(res.total_process_count, 5);
        assert_eq!(res.total_mem_mib, 5.0);
        assert_eq!(
            res.per_root[&100].mem_mib + res.per_root[&200].mem_mib,
            res.total_mem_mib
        );
    }

    #[test]
    fn accounting_repeated_sampling_tracks_updates_and_exits() {
        let proc_root = temp_proc_dir("repeated");
        write_fake_proc_pid(&proc_root, 100, 1, Some(2048), None);
        write_fake_proc_pid(&proc_root, 101, 100, Some(3072), None);

        let s1 = sample_process_trees_from(&proc_root, &[100]);
        assert_eq!(s1.per_root[&100].mem_mib, 5.0);
        assert_eq!(s1.per_root[&100].process_count, 2);
        assert_eq!(s1.per_root[&100].source, MemorySource::Pss);

        // Child grows to 6 MiB on next sample.
        write_fake_proc_pid(&proc_root, 101, 100, Some(6144), None);
        let s2 = sample_process_trees_from(&proc_root, &[100]);
        assert_eq!(s2.per_root[&100].mem_mib, 8.0);
        assert_eq!(s2.per_root[&100].process_count, 2);

        // Child exits.
        std::fs::remove_dir_all(proc_root.join("101")).unwrap();
        let s3 = sample_process_trees_from(&proc_root, &[100]);
        assert_eq!(s3.per_root[&100].mem_mib, 2.0);
        assert_eq!(s3.per_root[&100].process_count, 1);

        // Root exits -> explicit Unknown.
        std::fs::remove_dir_all(proc_root.join("100")).unwrap();
        let s4 = sample_process_trees_from(&proc_root, &[100]);
        assert_eq!(s4.per_root[&100].mem_mib, 0.0);
        assert_eq!(s4.per_root[&100].process_count, 0);
        assert_eq!(s4.per_root[&100].source, MemorySource::Unknown);

        let _ = std::fs::remove_dir_all(&proc_root);
    }

    #[test]
    fn sampling_gate_prevents_overlapping_jobs_and_releases_on_drop() {
        let gate = SamplingGate::new();
        assert!(!gate.is_in_flight());

        let permit1 = gate.try_acquire().expect("first acquire succeeds");
        assert!(gate.is_in_flight());
        assert!(
            gate.try_acquire().is_none(),
            "overlapping acquire must be rejected"
        );

        drop(permit1);
        assert!(!gate.is_in_flight());

        let permit2 = gate.try_acquire().expect("acquire succeeds after drop");
        assert!(gate.is_in_flight());
        drop(permit2);
        assert!(!gate.is_in_flight());
    }

    #[test]
    fn memory_pressure_reads_swap_and_marks_missing_telemetry_unknown() {
        let missing = temp_proc_dir("missing-meminfo");
        let p_missing = MemoryPressure::read_from_proc(&missing);
        assert!(!p_missing.is_telemetry_available());
        assert!(!p_missing.psi_available);
        assert_eq!(p_missing.swap_used_pct(), None);

        std::fs::write(
            missing.join("meminfo"),
            "MemTotal:        8388608 kB\nMemAvailable:    2097152 kB\nSwapTotal:       4194304 kB\nSwapFree:        1048576 kB\n",
        )
        .unwrap();
        std::fs::create_dir_all(missing.join("pressure")).unwrap();
        std::fs::write(
            missing.join("pressure/memory"),
            "some avg10=14.50 avg60=4.00 avg300=1.00 total=100\nfull avg10=1.25 avg60=0.50 avg300=0.10 total=10\n",
        )
        .unwrap();
        let p_ok = MemoryPressure::read_from_proc(&missing);
        assert!(p_ok.is_telemetry_available());
        assert!(p_ok.psi_available);
        assert_eq!(p_ok.mem_total_mib, 8192);
        assert_eq!(p_ok.mem_available_mib, 2048);
        assert!((p_ok.swap_used_pct().unwrap() - 75.0).abs() < 0.1);
        assert!((p_ok.some_avg10 - 14.5).abs() < 0.01);
        assert!((p_ok.full_avg10 - 1.25).abs() < 0.01);

        let _ = std::fs::remove_dir_all(&missing);
    }

    #[test]
    fn pressure_hysteresis_transitions_and_prevents_flapping() {
        let t0 = std::time::Instant::now();
        let cfg = PressureHysteresisConfig {
            recovery_dwell: Duration::from_secs(5),
            ..PressureHysteresisConfig::default()
        };
        let mut h = PressureHysteresis::new(cfg);

        assert_eq!(
            h.update(&MemoryPressure::default(), t0),
            PressureBand::TelemetryUnknown
        );

        let normal = MemoryPressure {
            mem_total_mib: 8192,
            mem_available_mib: 4096,
            mem_available_pct: 50.0,
            swap_total_mib: 8192,
            swap_free_mib: 7600,
            some_avg10: 1.0,
            full_avg10: 0.0,
            meminfo_available: true,
            psi_available: true,
        };
        assert_eq!(h.update(&normal, t0), PressureBand::Normal);

        let constrained = MemoryPressure {
            mem_available_mib: 900,
            mem_available_pct: 11.0,
            ..normal.clone()
        };
        assert_eq!(
            h.update(&constrained, t0 + Duration::from_secs(1)),
            PressureBand::Constrained
        );

        let middle = MemoryPressure {
            mem_available_mib: 1150,
            mem_available_pct: 18.0,
            ..normal.clone()
        };
        assert_eq!(
            h.update(&middle, t0 + Duration::from_secs(20)),
            PressureBand::Constrained
        );

        assert_eq!(
            h.update(&normal, t0 + Duration::from_secs(21)),
            PressureBand::Constrained
        );
        assert_eq!(
            h.update(&normal, t0 + Duration::from_secs(27)),
            PressureBand::Normal
        );
    }
}
