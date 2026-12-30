//! Live `quel-mux` worker-pool tracking for the TUI.
//!
//! Truthful state machine (derived from `thread_runs`, never from placeholders):
//! - `Hot`  — the bot's `direct:<handle>` thread is running; RSS/PSS is sampled from the real CLI process tree.
//! - `Warm` — idle grace window right after a turn completes (live RSS is 0: the process is gone).
//! - `Cold` — idle past the cold threshold, or host memory pressure; triggers a best-effort
//!   cgroup-v2 `memory.reclaim` (zram-aware) that no-ops with a clear status elsewhere.
//!
//! No polling: the only timer is a one-shot deadline for the next Warm -> Cold transition.

use quel_core::{Bot, PoolState};
use quel_mux::{
    CgroupCaps, MemoryPressure, MemorySource, ProcessTreeMemory, WorkerEntry, WorkerPool,
    WorkerTier,
};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TrackedPid {
    pid: u32,
    start_time: Option<u64>,
}

pub struct PoolTracker {
    pool: WorkerPool,
    caps: CgroupCaps,
    pids: HashMap<String, TrackedPid>,
    mem_readings: HashMap<String, ProcessTreeMemory>,
    next_sample_epoch: u64,
    last_applied_epoch: u64,
}

impl PoolTracker {
    pub fn new() -> Self {
        let caps = CgroupCaps::detect();
        Self {
            pool: WorkerPool::new(&caps),
            caps,
            pids: HashMap::new(),
            mem_readings: HashMap::new(),
            next_sample_epoch: 0,
            last_applied_epoch: 0,
        }
    }

    pub fn caps(&self) -> &CgroupCaps {
        &self.caps
    }

    pub fn set_pid(&mut self, handle: &str, pid: u32) {
        self.set_pid_with_start_time(handle, pid, quel_mux::read_pid_start_time(pid));
    }

    pub fn set_pid_with_start_time(&mut self, handle: &str, pid: u32, start_time: Option<u64>) {
        let next = TrackedPid { pid, start_time };
        let changed = self.pids.insert(handle.to_string(), next) != Some(next);
        if changed {
            // Clear any stale memory reading from an earlier PID / process instance on this handle.
            self.mem_readings.remove(handle);
            self.pool.set_rss(handle, 0.0);
        }
    }

    fn ensure_registered(&mut self, bot: &Bot, now: Instant) {
        if self.pool.is_registered(&bot.handle) {
            return;
        }
        let tier1 = bot.runtime.contains("ollama");
        self.pool.register(WorkerEntry {
            bot_handle: bot.handle.clone(),
            runtime: bot.runtime.clone(),
            tier: if tier1 {
                WorkerTier::Tier1
            } else {
                WorkerTier::Cold
            },
            in_flight: false,
            is_acp: false,
            acp_session_id: None,
            cgroup_unit: None,
            rss_mib: 0.0,
            last_active: now,
        });
    }

    /// Reconcile pool tiers with the set of bot handles whose thread is currently running.
    /// Returns `true` if any visible tier changed.
    pub fn reconcile(&mut self, bots: &[Bot], running: &HashSet<String>, now: Instant) -> bool {
        let before = self.snapshot_tiers(bots);
        for bot in bots {
            self.ensure_registered(bot, now);
            let is_running = running.contains(&bot.handle);
            let in_flight = self.pool.is_in_flight(&bot.handle);
            if is_running && !in_flight {
                self.pool.mark_started(&bot.handle, now);
            } else if !is_running && in_flight {
                self.pool.mark_idle(&bot.handle, now);
                self.pids.remove(&bot.handle);
                self.mem_readings.remove(&bot.handle);
            }
        }
        self.snapshot_tiers(bots) != before
    }

    /// Snapshot `(bot_handle, pid)` for every in-flight worker so `/proc` RSS sampling can run
    /// off the TUI thread via `tokio::task::spawn_blocking`.
    pub fn in_flight_pids(&self) -> Vec<(String, u32)> {
        self.pids
            .iter()
            .filter(|(h, _)| self.pool.is_in_flight(h))
            .map(|(h, tracked)| (h.clone(), tracked.pid))
            .collect()
    }

    /// Start a new off-thread sampling epoch. Returns `None` if no in-flight workers have a PID.
    pub fn begin_sample_batch(&mut self) -> Option<(u64, Vec<(String, u32)>)> {
        let pids = self.in_flight_pids();
        if pids.is_empty() {
            return None;
        }
        self.next_sample_epoch = self.next_sample_epoch.saturating_add(1);
        Some((self.next_sample_epoch, pids))
    }

    /// Apply pre-sampled `(bot_handle, sampled_pid, ProcessTreeMemory)` readings back into the pool.
    /// Discards stale epochs, non-in-flight handles, mismatched PIDs, and same-numeric-PID reuse
    /// (detected via `/proc/<pid>/stat` start time). Clears stale MiB and labels memory unknown
    /// when a reading becomes `MemorySource::Unknown`.
    /// Returns `true` if any visible memory reading changed.
    pub fn apply_accounting_samples(
        &mut self,
        epoch: u64,
        samples: &[(String, u32, ProcessTreeMemory)],
    ) -> bool {
        if epoch < self.last_applied_epoch {
            return false;
        }
        self.last_applied_epoch = epoch;

        let mut changed = false;
        for (handle, sampled_pid, reading) in samples {
            if !self.pool.is_in_flight(handle) {
                continue;
            }
            let Some(&tracked) = self.pids.get(handle) else {
                continue;
            };
            if tracked.pid != *sampled_pid {
                continue;
            }
            // Reject same-numeric-PID reuse when start time mismatches or cannot be verified on a live sample.
            if let Some(expected_st) = tracked.start_time {
                match reading.root_start_time {
                    Some(actual_st) if actual_st != expected_st => continue,
                    None if reading.source != MemorySource::Unknown => continue,
                    _ => {}
                }
            }
            let next_mib = if reading.source == MemorySource::Unknown {
                0.0
            } else {
                reading.mem_mib
            };
            if (next_mib - self.pool.rss_of(handle)).abs() > 0.05
                || self.mem_readings.get(handle).map(|r| r.source) != Some(reading.source)
            {
                changed = true;
            }
            self.pool.set_rss(handle, next_mib);
            self.mem_readings.insert(handle.clone(), *reading);
        }
        changed
    }

    /// Latest explicit process-tree accounting reading for `handle`, if sampled while in-flight.
    #[cfg(test)]
    pub fn memory_of(&self, handle: &str) -> Option<ProcessTreeMemory> {
        self.mem_readings.get(handle).copied()
    }

    /// Compact memory badge for the sidebar (e.g. `42 MiB`, `42 MiB rss`, `42 MiB mix`,
    /// `42 MiB part`, or `RAM ?` when unknown while in-flight).
    pub fn format_memory_badge(&self, handle: &str) -> Option<String> {
        if !self.pool.is_in_flight(handle) {
            return None;
        }
        let reading = self.mem_readings.get(handle)?;
        if reading.source == MemorySource::Unknown {
            return Some(reading.format_badge());
        }
        (reading.mem_mib > 0.0).then(|| reading.format_badge())
    }

    /// Sample real RSS/PSS for every in-flight bot with a known pid. Returns `true` if any changed.
    #[cfg(test)]
    pub fn sample_rss(&mut self) -> bool {
        let mut changed = false;
        let live: Vec<(String, u32)> = self
            .pids
            .iter()
            .map(|(h, tracked)| (h.clone(), tracked.pid))
            .collect();
        for (handle, pid) in live {
            if !self.pool.is_in_flight(&handle) {
                continue;
            }
            if let Some(mib) = quel_mux::process_tree_mem_mib(pid) {
                if (mib - self.pool.rss_of(&handle)).abs() > 0.05 {
                    changed = true;
                }
                self.pool.set_rss(&handle, mib);
            }
        }
        changed
    }

    /// Demote idle workers (Warm -> Cold on idle threshold or RAM pressure). Returns handles moved to Cold.
    pub fn sweep(&mut self, now: Instant) -> Vec<String> {
        let pressure = MemoryPressure::read_host();
        self.pool.sweep(now, &pressure).1
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pool.next_cold_deadline()
    }

    pub fn state_of(&self, bot: &Bot) -> PoolState {
        match self.pool.tier_of(&bot.handle) {
            Some(WorkerTier::Hot) => PoolState::Hot,
            Some(WorkerTier::Warm) => PoolState::Warm,
            Some(WorkerTier::Tier1) => PoolState::Tier1,
            Some(WorkerTier::Cold) | None => {
                if bot.runtime.contains("ollama") {
                    PoolState::Tier1
                } else {
                    PoolState::Cold
                }
            }
        }
    }

    pub fn rss_of(&self, handle: &str) -> f32 {
        self.pool.rss_of(handle)
    }

    /// `(hot, warm, cold, total_rss_mib)` with duplicate-PID deduplication so shared roots
    /// are never double-counted in the aggregate total.
    pub fn summary(&self, bots: &[Bot]) -> (usize, usize, usize, f32) {
        let (mut h, mut w, mut c, mut rss) = (0, 0, 0, 0.0);
        let mut seen_pids: HashSet<u32> = HashSet::new();
        for b in bots {
            match self.state_of(b) {
                PoolState::Hot => h += 1,
                PoolState::Warm => w += 1,
                PoolState::Cold => c += 1,
                PoolState::Tier1 => {}
            }
            if let Some(tracked) = self.pids.get(&b.handle) {
                if seen_pids.insert(tracked.pid) {
                    rss += self.rss_of(&b.handle);
                }
            } else {
                rss += self.rss_of(&b.handle);
            }
        }
        (h, w, c, rss)
    }

    fn snapshot_tiers(&self, bots: &[Bot]) -> Vec<PoolState> {
        bots.iter().map(|b| self.state_of(b)).collect()
    }

    /// Copy truthful tiers + measured RSS onto the `Bot` rows rendered in the sidebar.
    pub fn apply_to_bots(&self, bots: &mut [Bot]) {
        for b in bots {
            b.pool = self.state_of(b);
            b.rss_mib = self.rss_of(&b.handle);
        }
    }
}

/// Best-effort cgroup-v2 `memory.reclaim` of Quel's own scope (zram-aware via `CgroupCaps`).
/// Always returns a human-readable status; never panics or errors on non-Linux / non-delegated hosts.
pub async fn reclaim_status(caps: CgroupCaps, cold_handles: Vec<String>) -> String {
    let label = cold_handles.join(", ");
    if !cfg!(target_os = "linux") {
        return format!("{label} → cold (memory reclaim skipped: non-Linux host)");
    }
    if !caps.memory {
        return format!(
            "{label} → cold (reclaim skipped: cgroup v2 `memory` controller not delegated)"
        );
    }
    let Some(dir) = self_cgroup_dir() else {
        return format!("{label} → cold (reclaim skipped: own cgroup scope not found)");
    };
    let freed = quel_mux::reclaim_scope_memory(&caps, dir, 64 * 1024 * 1024).await;
    let mode = if caps.has_zram { "zram" } else { "page-cache" };
    format!(
        "{label} → cold · {mode} reclaim freed {:.1} MiB",
        freed as f64 / (1024.0 * 1024.0)
    )
}

#[cfg(target_os = "linux")]
fn self_cgroup_dir() -> Option<std::path::PathBuf> {
    let text = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let rel = text.lines().find_map(|l| l.strip_prefix("0::"))?;
    let dir = std::path::Path::new("/sys/fs/cgroup").join(rel.trim_start_matches('/'));
    dir.join("memory.reclaim").exists().then_some(dir)
}

#[cfg(not(target_os = "linux"))]
fn self_cgroup_dir() -> Option<std::path::PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use quel_core::BotRole;

    fn bot(handle: &str, runtime: &str) -> Bot {
        Bot {
            name: handle.into(),
            handle: handle.into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Hot,
            runtime: runtime.into(),
            provider: runtime.into(),
            model: String::new(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 99.0,
            status_text: String::new(),
            instructions: String::new(),
            powers: BotRole::CodingBuilder.default_powers(),
            avatar: BotRole::CodingBuilder.default_avatar().into(),
        }
    }

    #[test]
    fn hot_while_running_warm_after_then_truthful_cold_start() {
        let mut t = PoolTracker::new();
        let mut bots = vec![bot("@a", "claude"), bot("@o", "ollama")];
        let now = Instant::now();
        // Startup: nothing runs => Cold / Tier1 with 0 MiB (no fake placeholders)
        t.reconcile(&bots, &HashSet::new(), now);
        t.apply_to_bots(&mut bots);
        assert_eq!(bots[0].pool, PoolState::Cold);
        assert_eq!(bots[0].rss_mib, 0.0);
        assert_eq!(bots[1].pool, PoolState::Tier1);

        let running: HashSet<String> = ["@a".to_string()].into();
        assert!(t.reconcile(&bots, &running, now));
        t.apply_to_bots(&mut bots);
        assert_eq!(bots[0].pool, PoolState::Hot);

        // Real RSS of this very test process tree
        t.set_pid("@a", std::process::id());
        t.sample_rss();
        if cfg!(target_os = "linux") {
            assert!(t.rss_of("@a") > 1.0);
        }

        assert!(t.reconcile(&bots, &HashSet::new(), now));
        t.apply_to_bots(&mut bots);
        assert_eq!(bots[0].pool, PoolState::Warm);
        assert_eq!(bots[0].rss_mib, 0.0);
        assert!(t.next_deadline().is_some());
    }

    #[test]
    fn rejects_stale_pid_and_out_of_order_epochs_and_clears_unknown() {
        let mut t = PoolTracker::new();
        let bots = vec![bot("@a", "claude"), bot("@b", "codex")];
        let now = Instant::now();
        let running: HashSet<String> = ["@a".to_string(), "@b".to_string()].into();
        t.reconcile(&bots, &running, now);

        t.set_pid_with_start_time("@a", 1001, Some(50_000));
        let (ep1, batch1) = t.begin_sample_batch().expect("batch 1");
        assert_eq!(ep1, 1);
        assert_eq!(batch1, vec![("@a".to_string(), 1001)]);

        let pss_42 = ProcessTreeMemory {
            mem_mib: 42.0,
            source: MemorySource::Pss,
            process_count: 2,
            pss_count: 2,
            rss_fallback_count: 0,
            unreadable_count: 0,
            root_start_time: Some(50_000),
        };
        assert!(t.apply_accounting_samples(ep1, &[("@a".into(), 1001, pss_42)]));
        assert_eq!(t.rss_of("@a"), 42.0);
        assert_eq!(t.memory_of("@a"), Some(pss_42));
        assert_eq!(t.format_memory_badge("@a").as_deref(), Some("42 MiB"));

        // New turn/PID on @a clears stale 42.0 MiB immediately.
        t.set_pid_with_start_time("@a", 2002, Some(60_000));
        assert_eq!(t.rss_of("@a"), 0.0);
        assert_eq!(t.memory_of("@a"), None);

        let (ep2, _) = t.begin_sample_batch().expect("batch 2");
        assert_eq!(ep2, 2);

        // Stale PID 1001 arriving under epoch 2 is rejected.
        assert!(!t.apply_accounting_samples(ep2, &[("@a".into(), 1001, pss_42)]));
        assert_eq!(t.rss_of("@a"), 0.0);

        // Same numeric PID 2002 but different start_time (kernel PID reuse!) is rejected.
        let recycled_pid_sample = ProcessTreeMemory {
            mem_mib: 99.0,
            source: MemorySource::Pss,
            process_count: 1,
            pss_count: 1,
            rss_fallback_count: 0,
            unreadable_count: 0,
            root_start_time: Some(77_777),
        };
        assert!(!t.apply_accounting_samples(ep2, &[("@a".into(), 2002, recycled_pid_sample)]));
        assert_eq!(t.rss_of("@a"), 0.0);

        // Live sample with missing start_time when tracked start_time is known is also rejected.
        let unverified_sample = ProcessTreeMemory {
            root_start_time: None,
            ..recycled_pid_sample
        };
        assert!(!t.apply_accounting_samples(ep2, &[("@a".into(), 2002, unverified_sample)]));
        assert_eq!(t.rss_of("@a"), 0.0);

        // Valid PID 2002 + matching start_time reading is applied.
        let rss_18 = ProcessTreeMemory {
            mem_mib: 18.0,
            source: MemorySource::RssFallback,
            process_count: 1,
            pss_count: 0,
            rss_fallback_count: 1,
            unreadable_count: 0,
            root_start_time: Some(60_000),
        };
        assert!(t.apply_accounting_samples(ep2, &[("@a".into(), 2002, rss_18)]));
        assert_eq!(t.rss_of("@a"), 18.0);
        assert_eq!(
            t.memory_of("@a").map(|m| m.source),
            Some(MemorySource::RssFallback)
        );
        assert_eq!(t.format_memory_badge("@a").as_deref(), Some("18 MiB rss"));

        // Out-of-order older epoch 1 for current PID 2002 is rejected.
        let pss_42_same_st = ProcessTreeMemory {
            root_start_time: Some(60_000),
            ..pss_42
        };
        assert!(!t.apply_accounting_samples(ep1, &[("@a".into(), 2002, pss_42_same_st)]));
        assert_eq!(t.rss_of("@a"), 18.0);

        // Duplicate root PID across @a and @b must not double-count in summary().
        t.set_pid_with_start_time("@b", 2002, Some(60_000));
        let (ep3, _) = t.begin_sample_batch().expect("batch 3");
        t.apply_accounting_samples(
            ep3,
            &[("@a".into(), 2002, rss_18), ("@b".into(), 2002, rss_18)],
        );
        let (_, _, _, total_mib) = t.summary(&bots);
        assert_eq!(total_mib, 18.0);

        // Unknown reading clears stale MiB and labels memory unknown ("RAM ?"), never "0 MiB".
        let (ep4, _) = t.begin_sample_batch().expect("batch 4");
        assert!(
            t.apply_accounting_samples(ep4, &[("@a".into(), 2002, ProcessTreeMemory::unknown())],)
        );
        assert_eq!(t.rss_of("@a"), 0.0);
        assert_eq!(
            t.memory_of("@a").map(|m| m.source),
            Some(MemorySource::Unknown)
        );
        assert_eq!(t.format_memory_badge("@a").as_deref(), Some("RAM ?"));
    }
}
