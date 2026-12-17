use crate::governor::{CgroupCaps, MemoryPressure};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkerTier {
    Hot,
    Warm,
    Cold,
    Tier1,
}

#[derive(Debug, Clone)]
pub struct WorkerEntry {
    pub bot_handle: String,
    pub runtime: String,
    pub tier: WorkerTier,
    pub in_flight: bool,
    pub is_acp: bool,
    pub acp_session_id: Option<String>,
    pub cgroup_unit: Option<String>,
    pub rss_mib: f32,
    pub last_active: Instant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolSnapshot {
    pub hot_count: usize,
    pub warm_count: usize,
    pub cold_count: usize,
    pub tier1_count: usize,
    pub hot_cap: usize,
    pub total_rss_mib: f32,
    pub heavy_active: usize,
    pub heavy_max: usize,
    pub psi_some_avg10: f32,
}

/// Hot (cap 2-3) -> Warm (>30s idle) -> Cold (>10m idle or PSI spike, 0 MiB) worker pool.
pub struct WorkerPool {
    workers: HashMap<String, WorkerEntry>,
    hot_cap: usize,
    warm_after: Duration,
    cold_after: Duration,
}

impl WorkerPool {
    pub fn new(caps: &CgroupCaps) -> Self {
        Self {
            workers: HashMap::new(),
            hot_cap: caps.recommended_hot_cap(),
            warm_after: Duration::from_secs(30),
            cold_after: Duration::from_secs(600),
        }
    }

    pub fn with_thresholds(hot_cap: usize, warm_after: Duration, cold_after: Duration) -> Self {
        Self {
            workers: HashMap::new(),
            hot_cap: hot_cap.max(1),
            warm_after,
            cold_after,
        }
    }

    pub fn register(&mut self, entry: WorkerEntry) {
        self.workers.insert(entry.bot_handle.clone(), entry);
    }

    pub fn tier_of(&self, bot_handle: &str) -> Option<WorkerTier> {
        self.workers.get(bot_handle).map(|w| w.tier)
    }

    pub fn rss_of(&self, bot_handle: &str) -> f32 {
        self.workers.get(bot_handle).map_or(0.0, |w| w.rss_mib)
    }

    pub fn is_in_flight(&self, bot_handle: &str) -> bool {
        self.workers.get(bot_handle).is_some_and(|w| w.in_flight)
    }

    pub fn is_registered(&self, bot_handle: &str) -> bool {
        self.workers.contains_key(bot_handle)
    }

    /// Record a real measured RSS/PSS (MiB) for a worker.
    pub fn set_rss(&mut self, bot_handle: &str, rss_mib: f32) {
        if let Some(w) = self.workers.get_mut(bot_handle) {
            w.rss_mib = rss_mib;
        }
    }

    /// A turn started: mark in-flight and promote to `Hot`. Returns any LRU worker evicted to `Warm`.
    pub fn mark_started(&mut self, bot_handle: &str, now: Instant) -> Option<String> {
        if let Some(w) = self.workers.get_mut(bot_handle) {
            w.in_flight = true;
        }
        self.acquire_hot(bot_handle, now)
    }

    /// A turn ended: clear in-flight, start the `Warm` grace window (process is gone => 0 MiB live).
    pub fn mark_idle(&mut self, bot_handle: &str, now: Instant) {
        if let Some(w) = self.workers.get_mut(bot_handle) {
            w.in_flight = false;
            if w.tier != WorkerTier::Tier1 {
                w.tier = WorkerTier::Warm;
            }
            w.rss_mib = 0.0;
            w.last_active = now;
        }
    }

    /// Earliest instant at which an idle `Warm` worker becomes `Cold` (None => nothing to wait for,
    /// so the event loop needs no timer and stays at 0.0% idle CPU).
    pub fn next_cold_deadline(&self) -> Option<Instant> {
        self.workers
            .values()
            .filter(|w| !w.in_flight && matches!(w.tier, WorkerTier::Warm | WorkerTier::Hot))
            .map(|w| w.last_active + self.cold_after)
            .min()
    }

    /// Promote a bot to `Hot`, evicting the LRU idle `Hot` worker to `Warm` if at `hot_cap`.
    /// Returns the handle of any evicted worker so the caller can trigger `memory.reclaim`.
    pub fn acquire_hot(&mut self, bot_handle: &str, now: Instant) -> Option<String> {
        let already_hot = self
            .workers
            .get(bot_handle)
            .is_some_and(|w| w.tier == WorkerTier::Hot);

        let mut evicted = None;
        if !already_hot {
            let current_hot = self
                .workers
                .values()
                .filter(|w| w.tier == WorkerTier::Hot)
                .count();
            if current_hot >= self.hot_cap
                && let Some(lru_handle) = self
                    .workers
                    .values()
                    .filter(|w| {
                        w.tier == WorkerTier::Hot && !w.in_flight && w.bot_handle != bot_handle
                    })
                    .min_by_key(|w| w.last_active)
                    .map(|w| w.bot_handle.clone())
            {
                if let Some(w) = self.workers.get_mut(&lru_handle) {
                    w.tier = WorkerTier::Warm;
                    w.rss_mib *= 0.45;
                }
                evicted = Some(lru_handle);
            }
        }

        if let Some(w) = self.workers.get_mut(bot_handle) {
            w.tier = WorkerTier::Hot;
            w.last_active = now;
        }
        evicted
    }

    /// Sweep idle workers according to `warm_after` (30s), `cold_after` (10m), and host PSI.
    /// Returns `(demoted_to_warm, evicted_to_cold)` handle lists.
    pub fn sweep(&mut self, now: Instant, pressure: &MemoryPressure) -> (Vec<String>, Vec<String>) {
        let mut to_warm = Vec::new();
        let mut to_cold = Vec::new();
        let emergency = pressure.is_high_pressure();

        for w in self.workers.values_mut() {
            if w.in_flight || w.tier == WorkerTier::Tier1 || w.tier == WorkerTier::Cold {
                continue;
            }
            let idle = now.saturating_duration_since(w.last_active);
            if idle >= self.cold_after || (emergency && w.tier == WorkerTier::Warm) {
                w.tier = WorkerTier::Cold;
                w.rss_mib = 0.0;
                to_cold.push(w.bot_handle.clone());
            } else if w.tier == WorkerTier::Hot && (idle >= self.warm_after || emergency) {
                w.tier = WorkerTier::Warm;
                to_warm.push(w.bot_handle.clone());
            }
        }
        (to_warm, to_cold)
    }

    pub fn snapshot(
        &self,
        heavy_active: usize,
        heavy_max: usize,
        pressure: &MemoryPressure,
    ) -> PoolSnapshot {
        let mut snap = PoolSnapshot {
            hot_count: 0,
            warm_count: 0,
            cold_count: 0,
            tier1_count: 0,
            hot_cap: self.hot_cap,
            total_rss_mib: 0.0,
            heavy_active,
            heavy_max,
            psi_some_avg10: pressure.some_avg10,
        };
        for w in self.workers.values() {
            snap.total_rss_mib += w.rss_mib;
            match w.tier {
                WorkerTier::Hot => snap.hot_count += 1,
                WorkerTier::Warm => snap.warm_count += 1,
                WorkerTier::Cold => snap.cold_count += 1,
                WorkerTier::Tier1 => snap.tier1_count += 1,
            }
        }
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn started_is_hot_idle_is_warm_then_cold_after_grace() {
        let t0 = Instant::now();
        let mut pool =
            WorkerPool::with_thresholds(2, Duration::from_secs(30), Duration::from_secs(600));
        pool.register(WorkerEntry {
            bot_handle: "@b".into(),
            runtime: "claude".into(),
            tier: WorkerTier::Cold,
            in_flight: false,
            is_acp: false,
            acp_session_id: None,
            cgroup_unit: None,
            rss_mib: 0.0,
            last_active: t0,
        });
        assert_eq!(pool.next_cold_deadline(), None);
        pool.mark_started("@b", t0);
        pool.set_rss("@b", 120.5);
        assert_eq!(pool.tier_of("@b"), Some(WorkerTier::Hot));
        assert_eq!(pool.rss_of("@b"), 120.5);
        // in-flight workers never demote
        let (w, c) = pool.sweep(t0 + Duration::from_secs(9999), &MemoryPressure::default());
        assert!(w.is_empty() && c.is_empty());
        pool.mark_idle("@b", t0 + Duration::from_secs(10));
        assert_eq!(pool.tier_of("@b"), Some(WorkerTier::Warm));
        assert_eq!(pool.rss_of("@b"), 0.0);
        assert_eq!(
            pool.next_cold_deadline(),
            Some(t0 + Duration::from_secs(610))
        );
        let (_w, c) = pool.sweep(t0 + Duration::from_secs(611), &MemoryPressure::default());
        assert_eq!(c, vec!["@b".to_string()]);
        assert_eq!(pool.tier_of("@b"), Some(WorkerTier::Cold));
        assert_eq!(pool.next_cold_deadline(), None);
    }

    #[test]
    fn hot_cap_evicts_lru_and_cold_reclaims_to_zero() {
        let t0 = Instant::now();
        let mut pool =
            WorkerPool::with_thresholds(2, Duration::from_secs(30), Duration::from_secs(600));
        for (h, offset) in [("@b1", 0), ("@b2", 5), ("@b3", 10)] {
            pool.register(WorkerEntry {
                bot_handle: h.into(),
                runtime: "claude".into(),
                tier: WorkerTier::Cold,
                in_flight: false,
                is_acp: true,
                acp_session_id: Some(format!("sid-{h}")),
                cgroup_unit: None,
                rss_mib: 40.0,
                last_active: t0 + Duration::from_secs(offset),
            });
        }

        assert_eq!(pool.acquire_hot("@b1", t0), None);
        assert_eq!(pool.acquire_hot("@b2", t0 + Duration::from_secs(5)), None);
        // 3rd Hot worker evicts LRU (@b1) to Warm
        assert_eq!(
            pool.acquire_hot("@b3", t0 + Duration::from_secs(10)),
            Some("@b1".into())
        );

        // After 11 minutes idle, all idle workers move to Cold (0 MiB)
        let (_warm, cold) = pool.sweep(t0 + Duration::from_secs(700), &MemoryPressure::default());
        assert_eq!(cold.len(), 3);
        let snap = pool.snapshot(0, 4, &MemoryPressure::default());
        assert_eq!(snap.cold_count, 3);
        assert_eq!(snap.total_rss_mib, 0.0);
    }
}
