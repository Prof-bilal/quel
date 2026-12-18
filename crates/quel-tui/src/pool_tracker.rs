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
use quel_mux::{CgroupCaps, MemoryPressure, WorkerEntry, WorkerPool, WorkerTier};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub struct PoolTracker {
    pool: WorkerPool,
    caps: CgroupCaps,
    pids: HashMap<String, u32>,
}

impl PoolTracker {
    pub fn new() -> Self {
        let caps = CgroupCaps::detect();
        Self {
            pool: WorkerPool::new(&caps),
            caps,
            pids: HashMap::new(),
        }
    }

    pub fn caps(&self) -> &CgroupCaps {
        &self.caps
    }

    pub fn set_pid(&mut self, handle: &str, pid: u32) {
        self.pids.insert(handle.to_string(), pid);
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
            .map(|(h, p)| (h.clone(), *p))
            .collect()
    }

    /// Apply pre-sampled `(bot_handle, mib)` RSS readings back into the pool. Returns `true` if changed.
    pub fn apply_rss_samples(&mut self, samples: &[(String, f32)]) -> bool {
        let mut changed = false;
        for (handle, mib) in samples {
            if !self.pool.is_in_flight(handle) {
                continue;
            }
            if (mib - self.pool.rss_of(handle)).abs() > 0.05 {
                changed = true;
            }
            self.pool.set_rss(handle, *mib);
        }
        changed
    }

    /// Sample real RSS/PSS for every in-flight bot with a known pid. Returns `true` if any changed.
    #[cfg(test)]
    pub fn sample_rss(&mut self) -> bool {
        let mut changed = false;
        let live: Vec<(String, u32)> = self.pids.iter().map(|(h, p)| (h.clone(), *p)).collect();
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

    /// `(hot, warm, cold, total_rss_mib)`.
    pub fn summary(&self, bots: &[Bot]) -> (usize, usize, usize, f32) {
        let (mut h, mut w, mut c, mut rss) = (0, 0, 0, 0.0);
        for b in bots {
            match self.state_of(b) {
                PoolState::Hot => h += 1,
                PoolState::Warm => w += 1,
                PoolState::Cold => c += 1,
                PoolState::Tier1 => {}
            }
            rss += self.rss_of(&b.handle);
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
}
