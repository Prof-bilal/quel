use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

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
            reclaim_swappiness_supported: kernel_major_minor().is_some_and(|(maj, min)| {
                maj > 6 || (maj == 6 && min >= 8)
            }),
            total_ram_mib: read_total_ram_mib().unwrap_or(8192),
        };

        if let Some(ctrl_path) = user_cgroup_controllers_path() {
            if let Ok(text) = std::fs::read_to_string(ctrl_path) {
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
        if self.total_ram_mib <= 8_704 {
            2
        } else {
            3
        }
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
            "make ",
            "ninja",
        ]
        .iter()
        .any(|pat| lower.contains(pat))
    }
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
            if let Ok(conn) = zbus::Connection::system().await {
                if let Ok(reply) = conn
                    .call_method(
                        Some("org.freedesktop.login1"),
                        "/org/freedesktop/login1",
                        Some("org.freedesktop.login1.Manager"),
                        "Inhibit",
                        &("sleep:idle", "quel", reason, "block"),
                    )
                    .await
                {
                    if let Ok(fd) = reply.body().deserialize::<zbus::zvariant::OwnedFd>() {
                        self.guard_fd = Some(fd);
                    }
                }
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
    std::fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_host_caps_and_heavy_commands() {
        let caps = CgroupCaps::detect();
        assert!(caps.total_ram_mib > 0);
        assert!(HeavyCmdSemaphore::is_heavy_command("cargo test --workspace"));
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
}
