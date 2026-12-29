use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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

/// Snapshot of Linux PSI `/proc/pressure/memory` + `/proc/meminfo`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryPressure {
    pub some_avg10: f32,
    pub full_avg10: f32,
    pub mem_available_pct: f32,
    pub mem_available_mib: u64,
}

impl MemoryPressure {
    pub fn read_host() -> Self {
        let mut p = Self::default();
        if let Ok(psi) = std::fs::read_to_string("/proc/pressure/memory") {
            for line in psi.lines() {
                if line.starts_with("some ") {
                    p.some_avg10 = parse_psi_avg10(line).unwrap_or(0.0);
                } else if line.starts_with("full ") {
                    p.full_avg10 = parse_psi_avg10(line).unwrap_or(0.0);
                }
            }
        }
        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
            let mut total_kib = 0u64;
            let mut avail_kib = 0u64;
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kib = parse_kib(rest);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kib = parse_kib(rest);
                }
            }
            p.mem_available_mib = avail_kib / 1024;
            if total_kib > 0 {
                p.mem_available_pct = (avail_kib as f32 / total_kib as f32) * 100.0;
            }
        }
        p
    }

    /// Returns true if host memory is under pressure and Quel should evict or offload.
    pub fn is_high_pressure(&self) -> bool {
        self.some_avg10 > 12.0
            || self.full_avg10 > 2.0
            || (self.mem_available_pct > 0.0 && self.mem_available_pct < 15.0)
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

/// Real memory (MiB) of `root_pid` plus all of its descendants, summing `Pss` from
/// `/proc/<pid>/smaps_rollup` (falling back to `VmRSS`). `None` on non-Linux or if `root_pid` is gone.
pub fn process_tree_mem_mib(root_pid: u32) -> Option<f32> {
    process_trees_mem_mib(&[root_pid]).remove(&root_pid)
}

/// Batch version of [`process_tree_mem_mib`]: scans `/proc` ONCE for all requested `root_pids`
/// (O(P) instead of O(N × P) when monitoring 10–20 concurrent agents).
pub fn process_trees_mem_mib(root_pids: &[u32]) -> std::collections::HashMap<u32, f32> {
    let mut results = std::collections::HashMap::new();
    if root_pids.is_empty() {
        return results;
    }
    #[cfg(target_os = "linux")]
    {
        use std::collections::{HashMap, HashSet};
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut alive: HashSet<u32> = HashSet::new();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return results;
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
        let mut mem_cache: HashMap<u32, u64> = HashMap::new();
        for &root_pid in root_pids {
            if !alive.contains(&root_pid) {
                continue;
            }
            let mut total_kib = 0u64;
            let mut stack = vec![root_pid];
            while let Some(pid) = stack.pop() {
                let kib = *mem_cache.entry(pid).or_insert_with(|| proc_mem_kib(pid));
                total_kib += kib;
                if let Some(kids) = children.get(&pid) {
                    stack.extend(kids.iter().copied());
                }
            }
            results.insert(root_pid, total_kib as f32 / 1024.0);
        }
    }
    results
}

#[cfg(target_os = "linux")]
fn proc_mem_kib(pid: u32) -> u64 {
    let field = |path: String, key: &str| -> Option<u64> {
        std::fs::read_to_string(path)
            .ok()?
            .lines()
            .find_map(|l| l.strip_prefix(key).map(parse_kib))
    };
    field(format!("/proc/{pid}/smaps_rollup"), "Pss:")
        .or_else(|| field(format!("/proc/{pid}/status"), "VmRSS:"))
        .unwrap_or(0)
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
}
