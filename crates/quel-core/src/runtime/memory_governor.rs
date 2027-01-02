//! Universal Linux cgroup v2 idle memory reclaim governor.
//!
//! Every agent process Quel spawns (a pooled daemon or a Tier-2 CLI turn) registers its PID with
//! this governor. When the process has had 0 active turns for longer than `QUEL_IDLE_RECLAIM_S`
//! (default 30 s), the governor makes one best-effort write to the process cgroup's
//! `memory.reclaim` file so cold pages can be dropped or compressed into zram. Every failure
//! (missing delegation, unwritable cgroup, permission denied, short reclaim/EAGAIN) is treated as
//! a silent no-op so callers never see an error and non-Linux hosts keep working unchanged.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use quel_mux::CgroupCaps;

/// Preferred environment variable for the idle reclaim threshold in seconds.
pub const IDLE_RECLAIM_ENV: &str = "QUEL_IDLE_RECLAIM_S";
/// Backwards-compatible variable used by the original opencode-only pool.
pub const LEGACY_RECLAIM_ENV: &str = "QUEL_OPENCODE_RECLAIM_IDLE_S";
pub const DEFAULT_IDLE_RECLAIM_S: u64 = 30;
const DEFAULT_RECLAIM_BYTES: u64 = 64 * 1024 * 1024;

/// Kind of agent process registered with the governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    PooledDaemon,
    CliProcess,
}

/// One successful (or best-effort) idle reclaim attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimEvent {
    pub pid: u32,
    pub label: String,
    pub freed_bytes: u64,
    pub cgroup: Option<PathBuf>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn env_secs(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
}

/// Idle threshold in seconds: `QUEL_IDLE_RECLAIM_S`, then the legacy opencode variable, then 30 s.
pub fn idle_reclaim_secs() -> u64 {
    env_secs(IDLE_RECLAIM_ENV)
        .or_else(|| env_secs(LEGACY_RECLAIM_ENV))
        .unwrap_or(DEFAULT_IDLE_RECLAIM_S)
}

#[derive(Debug, Clone)]
struct AgentMemoryEntry {
    pid: u32,
    start_time: Option<u64>,
    label: String,
    kind: AgentKind,
    active_turns: usize,
    last_activity_ms: u64,
    reclaim_attempted: bool,
    freed_bytes: u64,
    cgroup: Option<PathBuf>,
}

fn read_proc_start_time(proc_root: &Path, pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(proc_root.join(pid.to_string()).join("stat")).ok()?;
    let rest = stat.rsplit_once(')').map(|(_, r)| r)?;
    // After ')': 0=state, 1=ppid, ..., 19=starttime (field 22 of /proc/<pid>/stat).
    rest.split_whitespace().nth(19)?.parse::<u64>().ok()
}

struct GovernorInner {
    /// `Some(n)` pins the idle threshold (tests); `None` reads the environment dynamically.
    idle_secs_override: Option<u64>,
    cgroup_root: PathBuf,
    proc_root: PathBuf,
    reclaim_bytes: u64,
    entries: Mutex<HashMap<u32, AgentMemoryEntry>>,
    reaper_started: AtomicBool,
    wake: tokio::sync::Notify,
}

/// Process-wide (and testable) idle memory reclaim governor. Cheap to clone (`Arc` inside).
#[derive(Clone)]
pub struct MemoryGovernor {
    inner: Arc<GovernorInner>,
}

static GLOBAL_GOVERNOR: LazyLock<MemoryGovernor> = LazyLock::new(MemoryGovernor::new);

/// Process-wide governor used by the pool and by Tier-2 CLI spawns.
pub fn global_memory_governor() -> &'static MemoryGovernor {
    &GLOBAL_GOVERNOR
}

impl Default for MemoryGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryGovernor {
    pub fn new() -> Self {
        Self::with_config(
            None,
            PathBuf::from("/sys/fs/cgroup"),
            PathBuf::from("/proc"),
            DEFAULT_RECLAIM_BYTES,
        )
    }

    /// Build a governor with an explicit idle threshold (seconds) and roots (used by tests).
    pub fn with_config(
        idle_secs_override: Option<u64>,
        cgroup_root: PathBuf,
        proc_root: PathBuf,
        reclaim_bytes: u64,
    ) -> Self {
        Self {
            inner: Arc::new(GovernorInner {
                idle_secs_override,
                cgroup_root,
                proc_root,
                reclaim_bytes,
                entries: Mutex::new(HashMap::new()),
                reaper_started: AtomicBool::new(false),
                wake: tokio::sync::Notify::new(),
            }),
        }
    }

    fn effective_idle_ms(&self) -> u64 {
        self.inner
            .idle_secs_override
            .unwrap_or_else(idle_reclaim_secs)
            .saturating_mul(1000)
    }

    fn proc_alive(&self, pid: u32) -> bool {
        pid > 0 && self.inner.proc_root.join(pid.to_string()).exists()
    }

    /// Verify that `pid` is still the same process instance (not a kernel-reused PID).
    fn proc_matches_identity(&self, pid: u32, expected_start_time: Option<u64>) -> bool {
        if !self.proc_alive(pid) {
            return false;
        }
        if let Some(expected) = expected_start_time {
            read_proc_start_time(&self.inner.proc_root, pid) == Some(expected)
        } else {
            true
        }
    }

    fn self_cgroup_dir(&self) -> Option<PathBuf> {
        let raw = std::fs::read_to_string(self.inner.proc_root.join("self/cgroup")).ok()?;
        let rel = raw
            .lines()
            .find_map(|l| l.strip_prefix("0::"))
            .map(str::trim)?;
        if rel.is_empty() || rel == "/" {
            return None;
        }
        Some(self.inner.cgroup_root.join(rel.trim_start_matches('/')))
    }

    /// Resolve the cgroup v2 leaf directory for `pid`. NEVER falls back to `/proc/self/cgroup`
    /// and refuses to target Quel's own cgroup so the TUI is never reclaimed alongside idle agents.
    fn resolve_cgroup_dir(&self, pid: u32) -> Option<PathBuf> {
        if pid == 0 || !self.proc_alive(pid) {
            return None;
        }
        let self_cg = self.self_cgroup_dir();
        let path = format!("{}/{}/cgroup", self.inner.proc_root.display(), pid);
        let raw = std::fs::read_to_string(&path).ok()?;
        let rel = raw
            .lines()
            .find_map(|l| l.strip_prefix("0::"))
            .map(str::trim)?;
        if rel.is_empty() || rel == "/" {
            return None;
        }
        let dir = self.inner.cgroup_root.join(rel.trim_start_matches('/'));
        if self_cg.as_ref().is_some_and(|sc| sc == &dir) {
            return None;
        }
        if dir.join("memory.reclaim").is_file() {
            return Some(dir);
        }
        let mut cur = dir.parent();
        for _ in 0..4 {
            let Some(c) = cur else { break };
            if self_cg.as_ref().is_some_and(|sc| sc == c) {
                return None;
            }
            if c.join("memory.reclaim").is_file() {
                return Some(c.to_path_buf());
            }
            cur = c.parent();
        }
        None
    }

    /// Register a newly spawned agent process. `active_turns` is 1 for a CLI turn process and 0
    /// for a pooled daemon that starts idle until its first turn begins.
    /// Never registers external host services such as `ollama`.
    pub fn register_agent(&self, pid: u32, label: &str, kind: AgentKind, active_turns: usize) {
        if pid == 0 || label.to_ascii_lowercase().contains("ollama") {
            return;
        }
        let start_time = read_proc_start_time(&self.inner.proc_root, pid);
        let cgroup = self.resolve_cgroup_dir(pid);
        let entry = AgentMemoryEntry {
            pid,
            start_time,
            label: label.to_string(),
            kind,
            active_turns,
            last_activity_ms: now_ms(),
            reclaim_attempted: false,
            freed_bytes: 0,
            cgroup,
        };
        if let Ok(mut entries) = self.inner.entries.lock() {
            entries.insert(pid, entry);
        }
        self.inner.wake.notify_one();
        self.ensure_reaper();
    }

    /// Kind of a registered agent process, if still tracked.
    pub fn agent_kind(&self, pid: u32) -> Option<AgentKind> {
        self.inner
            .entries
            .lock()
            .ok()
            .and_then(|entries| entries.get(&pid).map(|e| e.kind))
    }

    pub fn unregister(&self, pid: u32) {
        if let Ok(mut entries) = self.inner.entries.lock() {
            entries.remove(&pid);
        }
    }

    /// A turn started: mark active, refresh activity, and allow a later idle reclaim.
    pub fn turn_started(&self, pid: u32) {
        if let Ok(mut entries) = self.inner.entries.lock()
            && let Some(e) = entries.get_mut(&pid)
        {
            e.active_turns = e.active_turns.saturating_add(1);
            e.last_activity_ms = now_ms();
            e.reclaim_attempted = false;
        }
    }

    /// A turn finished: drop the active count and start the idle timer.
    pub fn turn_finished(&self, pid: u32) {
        if let Ok(mut entries) = self.inner.entries.lock()
            && let Some(e) = entries.get_mut(&pid)
        {
            e.active_turns = e.active_turns.saturating_sub(1);
            e.last_activity_ms = now_ms();
        }
        self.inner.wake.notify_one();
    }

    /// Compute the next wakeup duration so the reaper sleeps at 0.0% idle CPU (O2).
    fn next_reap_wait(&self, now: u64) -> Option<std::time::Duration> {
        let idle_ms = self.effective_idle_ms();
        let entries = self.inner.entries.lock().ok()?;
        if entries.is_empty() {
            return None;
        }
        let mut min_wait_ms: Option<u64> = None;
        for e in entries.values() {
            if e.active_turns == 0 && !e.reclaim_attempted {
                let due = e.last_activity_ms.saturating_add(idle_ms);
                let rem = due.saturating_sub(now).max(100);
                min_wait_ms = Some(min_wait_ms.map_or(rem, |m| m.min(rem)));
            }
        }
        // When all tracked entries are active or already reclaimed, only sweep dead PIDs every 10s.
        Some(std::time::Duration::from_millis(
            min_wait_ms.unwrap_or(10_000),
        ))
    }

    /// Snapshot `(pid, freed_bytes, active_turns)` for live/known agents.
    pub fn reclaim_stats(&self) -> Vec<(u32, u64, usize)> {
        let Ok(entries) = self.inner.entries.lock() else {
            return Vec::new();
        };
        let mut out: Vec<(u32, u64, usize)> = entries
            .values()
            .map(|e| (e.pid, e.freed_bytes, e.active_turns))
            .collect();
        out.sort_unstable_by_key(|(pid, _, _)| *pid);
        out
    }

    /// Read the current `memory.current` and try one reclaim on `dir`. Returns bytes released;
    /// missing/unwritable files return 0 so callers can treat this as a silent no-op.
    pub fn reclaim_in_dir(&self, dir: &Path) -> u64 {
        reclaim_cgroup_dir(dir, self.inner.reclaim_bytes).unwrap_or(0)
    }

    /// Resolve the cgroup for `pid` and try one reclaim immediately; returns 0 on any failure.
    pub fn reclaim_pid(&self, pid: u32) -> u64 {
        let Some(dir) = self.resolve_cgroup_dir(pid) else {
            return 0;
        };
        self.reclaim_in_dir(&dir)
    }

    /// If `pid` is idle past the threshold and has not yet been reclaimed since its last turn,
    /// attempt `memory.reclaim` once after verifying PID identity (`starttime`).
    /// Returns `Some(freed_bytes)` when an attempt was made, or `None` if active, not yet idle,
    /// or if the PID was reused/exited.
    pub fn reclaim_if_idle(&self, pid: u32, at_ms: u64) -> Option<u64> {
        let idle_ms = self.effective_idle_ms();
        let (dir, expected_start_time) = {
            let mut entries = self.inner.entries.lock().ok()?;
            let e = entries.get_mut(&pid)?;
            if e.active_turns != 0 || e.reclaim_attempted {
                return None;
            }
            if at_ms.saturating_sub(e.last_activity_ms) < idle_ms {
                return None;
            }
            if !self.proc_matches_identity(pid, e.start_time) {
                entries.remove(&pid);
                return None;
            }
            e.reclaim_attempted = true;
            if e.cgroup.is_none() {
                e.cgroup = self.resolve_cgroup_dir(pid);
            }
            (e.cgroup.clone(), e.start_time)
        };
        if !self.proc_matches_identity(pid, expected_start_time) {
            self.unregister(pid);
            return None;
        }
        let freed = dir.as_deref().map(|d| self.reclaim_in_dir(d)).unwrap_or(0);
        if let Ok(mut entries) = self.inner.entries.lock()
            && let Some(e) = entries.get_mut(&pid)
        {
            e.freed_bytes = freed;
        }
        Some(freed)
    }

    /// Remove dead or PID-reused entries and reclaim every live idle agent past the threshold.
    pub fn reap_once(&self, at_ms: u64) -> Vec<ReclaimEvent> {
        let pids: Vec<u32> = {
            let Ok(mut entries) = self.inner.entries.lock() else {
                return Vec::new();
            };
            entries.retain(|pid, e| self.proc_matches_identity(*pid, e.start_time));
            entries.keys().copied().collect()
        };
        let mut events = Vec::new();
        for pid in pids {
            if let Some(freed) = self.reclaim_if_idle(pid, at_ms) {
                let (label, cgroup) = {
                    let entries = self.inner.entries.lock().ok();
                    entries
                        .and_then(|g| g.get(&pid).map(|e| (e.label.clone(), e.cgroup.clone())))
                        .unwrap_or_default()
                };
                events.push(ReclaimEvent {
                    pid,
                    label,
                    freed_bytes: freed,
                    cgroup,
                });
            }
        }
        events
    }

    fn ensure_reaper(&self) {
        if self
            .inner
            .reaper_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let governor = self.clone();
        let started = self.inner.clone();
        let spawned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let rt = tokio::runtime::Handle::try_current()?;
            rt.spawn(async move {
                // Reset the flag even if the runtime aborts this task (e.g. test teardown).
                struct ResetOnDrop(Arc<GovernorInner>);
                impl Drop for ResetOnDrop {
                    fn drop(&mut self) {
                        self.0.reaper_started.store(false, Ordering::SeqCst);
                    }
                }
                let _reset = ResetOnDrop(started);
                loop {
                    let wait = governor.next_reap_wait(now_ms());
                    match wait {
                        None => governor.inner.wake.notified().await,
                        Some(dur) => {
                            tokio::select! {
                                _ = tokio::time::sleep(dur) => {}
                                _ = governor.inner.wake.notified() => {}
                            }
                        }
                    }
                    let _ = governor.reap_once(now_ms());
                }
            });
            Ok::<(), tokio::runtime::TryCurrentError>(())
        }));
        if !matches!(spawned, Ok(Ok(()))) {
            self.inner.reaper_started.store(false, Ordering::SeqCst);
        }
    }
}

/// RAII registration for a Tier-2 CLI process. The turn is active while the guard lives; on drop
/// the active count reaches 0 and the idle timer starts. Dead entries are removed by the reaper.
pub struct AgentMemoryGuard {
    pid: u32,
}

impl AgentMemoryGuard {
    pub fn start(pid: u32, label: &str, kind: AgentKind) -> Self {
        global_memory_governor().register_agent(pid, label, kind, 1);
        Self { pid }
    }
}

impl Drop for AgentMemoryGuard {
    fn drop(&mut self) {
        if self.pid != 0 {
            global_memory_governor().turn_finished(self.pid);
        }
    }
}

static CGROUP_CAPS: LazyLock<CgroupCaps> = LazyLock::new(CgroupCaps::detect);

fn reclaim_payload(target_bytes: u64) -> String {
    // zram-aware payload when supported (`swappiness=180` compresses anon pages into zram;
    // `swappiness=0` reclaims page cache only on disk-swap systems). Fall back to a plain byte
    // count so old kernels still get best-effort page-cache reclaim.
    CGROUP_CAPS
        .reclaim_payload(target_bytes)
        .unwrap_or_else(|| target_bytes.to_string())
}

fn read_memory_current(dir: &Path) -> Option<u64> {
    std::fs::read_to_string(dir.join("memory.current"))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
}

/// Best-effort cgroup v2 `memory.reclaim` inside `dir`. Returns the bytes released from
/// `memory.current`; `EAGAIN` (partial reclaim) is treated as success.
pub fn reclaim_cgroup_dir(dir: &Path, target_bytes: u64) -> Result<u64, String> {
    let reclaim = dir.join("memory.reclaim");
    if !reclaim.is_file() {
        return Err(format!("{} not found", reclaim.display()));
    }
    let before = read_memory_current(dir);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&reclaim)
        .map_err(|e| format!("open memory.reclaim: {e}"))?;
    let payload = reclaim_payload(target_bytes);
    let write_res = file.write_all(payload.as_bytes());
    if let Err(e) = &write_res
        && e.raw_os_error() != Some(11)
    {
        return Err(format!("write memory.reclaim: {e}"));
    }
    let after = read_memory_current(dir);
    Ok(match (before, after) {
        (Some(b), Some(a)) => b.saturating_sub(a),
        _ => 0,
    })
}

/// Best-effort cgroup v2 `memory.reclaim` for a process PID. Kept as a convenience/diagnostic
/// API; all missing-delegation cases return an error string that callers may ignore.
pub fn try_reclaim_pid_cgroup(pid: u32) -> Result<u64, String> {
    if pid == 0 {
        return Err("no pid".into());
    }
    let governor = global_memory_governor();
    let Some(dir) = governor.resolve_cgroup_dir(pid) else {
        return Err("cgroup v2 memory.reclaim not delegated".into());
    };
    reclaim_cgroup_dir(&dir, DEFAULT_RECLAIM_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_secs_defaults_to_30_when_env_unset_or_invalid() {
        let any_valid = env_secs(IDLE_RECLAIM_ENV).or_else(|| env_secs(LEGACY_RECLAIM_ENV));
        assert_eq!(
            any_valid.unwrap_or(DEFAULT_IDLE_RECLAIM_S),
            idle_reclaim_secs()
        );
        const { assert!(DEFAULT_IDLE_RECLAIM_S >= 30) };
    }

    #[cfg(unix)]
    #[test]
    fn noops_when_cgroup_v2_is_missing_or_not_writable() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("quel-mem-gov-test-{}", uuid::Uuid::new_v4()));
        let proc_root = base.join("proc");
        let cgroup_root = base.join("cg");
        std::fs::create_dir_all(proc_root.join("4242")).unwrap();
        std::fs::write(
            proc_root.join("4242/cgroup"),
            "0::/user.slice/user-1000.slice/session-test.scope\n",
        )
        .unwrap();
        let scope = cgroup_root.join("user.slice/user-1000.slice/session-test.scope");
        std::fs::create_dir_all(&scope).unwrap();
        // A read-only memory.reclaim file simulates missing write delegation.
        let reclaim = scope.join("memory.reclaim");
        std::fs::write(&reclaim, "").unwrap();
        std::fs::set_permissions(&reclaim, std::fs::Permissions::from_mode(0o444)).unwrap();
        std::fs::write(scope.join("memory.current"), "1000000").unwrap();

        let gov = MemoryGovernor::with_config(
            Some(1),
            cgroup_root.clone(),
            proc_root.clone(),
            DEFAULT_RECLAIM_BYTES,
        );
        gov.register_agent(4242, "claude", AgentKind::CliProcess, 0);
        // Never errors or panics; returns 0 (or whatever an owned writable file allows).
        let freed = gov.reclaim_pid(4242);
        assert_eq!(freed, 0, "no memory.current delta => 0");
        let events = gov.reap_once(now_ms() + 5_000);
        assert!(
            events.len() <= 1,
            "reaper must not fail on an unwritable cgroup"
        );

        // A completely missing cgroup file is also a silent no-op.
        let gov2 = MemoryGovernor::with_config(
            Some(1),
            base.join("missing-cgroup-root"),
            proc_root,
            DEFAULT_RECLAIM_BYTES,
        );
        gov2.register_agent(4242, "opencode", AgentKind::PooledDaemon, 0);
        assert_eq!(gov2.reclaim_pid(4242), 0);
        assert_eq!(gov2.reclaim_if_idle(4242, now_ms() + 5_000), Some(0));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn active_turns_block_idle_reclaim_until_finished() {
        let gov = MemoryGovernor::with_config(
            Some(1),
            std::env::temp_dir().join(format!("quel-no-cgroup-{}", uuid::Uuid::new_v4())),
            PathBuf::from("/proc"),
            DEFAULT_RECLAIM_BYTES,
        );
        gov.register_agent(1, "cli", AgentKind::CliProcess, 1);
        assert_eq!(gov.reclaim_if_idle(1, now_ms() + 60_000), None);
        gov.turn_finished(1);
        assert_eq!(gov.reclaim_if_idle(1, now_ms() + 60_000), Some(0));
    }

    #[test]
    fn pid_reuse_detected_by_starttime_and_ollama_never_registered() {
        let base = std::env::temp_dir().join(format!("quel-gov-reuse-{}", uuid::Uuid::new_v4()));
        let proc_root = base.join("proc");
        let cgroup_root = base.join("cg");
        std::fs::create_dir_all(proc_root.join("5151")).unwrap();
        std::fs::write(
            proc_root.join("5151/stat"),
            "5151 (opencode) S 1 1 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 90001 0 0\n",
        )
        .unwrap();

        let gov = MemoryGovernor::with_config(
            Some(1),
            cgroup_root,
            proc_root.clone(),
            DEFAULT_RECLAIM_BYTES,
        );
        // External ollama service must never be registered for reclaim/parking.
        gov.register_agent(5151, "ollama", AgentKind::PooledDaemon, 0);
        assert_eq!(gov.agent_kind(5151), None);

        gov.register_agent(5151, "opencode", AgentKind::PooledDaemon, 0);
        assert_eq!(gov.agent_kind(5151), Some(AgentKind::PooledDaemon));

        // Simulate kernel PID reuse: same PID 5151, new starttime 99999.
        std::fs::write(
            proc_root.join("5151/stat"),
            "5151 (unrelated) S 1 1 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 99999 0 0\n",
        )
        .unwrap();
        assert_eq!(
            gov.reclaim_if_idle(5151, now_ms() + 60_000),
            None,
            "reused PID must never be reclaimed"
        );
        assert_eq!(
            gov.agent_kind(5151),
            None,
            "stale reused PID must be evicted from governor"
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
