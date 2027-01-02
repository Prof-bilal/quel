//! Event-driven Linux Pressure Stall Information (PSI) 3-level reactive throttler.
//!
//! Protects an 8 GiB desktop/TUI from freezing during concurrent heavy builds (`cargo build`,
//! `tsc`, `npm install`, `pytest`, `docker build`):
//! - **Level 1 (Throttle):** `memory.some avg10 > 10%` OR `io.some avg10 > 20%` OR `cpu.some avg10 > 50%`
//!   -> cap build parallelism to 1 job and reclaim idle agents immediately.
//! - **Level 2 (Freeze & Spill):** `memory.full avg10 > 2%` OR `io.full avg10 > 10%` OR `MemAvailable < 12%`
//!   -> pause active builds (`SIGSTOP` / `cgroup.freeze`) and spill queued builds to `SshQuelBox`.
//! - **Level 3 (Preempt):** `memory.full avg10 > 10%` OR `MemAvailable < 6%`
//!   -> kill newest build scope (exit code `125`) so the host never freezes or OOM-kills the TUI.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

/// Distinct exit code returned when a heavy build is preempted under PSI Level 3 pressure.
pub const BUILD_PREEMPTED_EXIT_CODE: i32 = 125;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PressureLevel {
    Normal,
    Level1Throttle,
    Level2FreezeSpill,
    Level3Preempt,
}

impl PressureLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Level1Throttle => "L1-throttle",
            Self::Level2FreezeSpill => "L2-freeze-spill",
            Self::Level3Preempt => "L3-preempt",
        }
    }

    /// Whether new heavy builds should spill to a configured remote `SshQuelBox`.
    pub fn should_spill_remote(self) -> bool {
        self >= Self::Level2FreezeSpill
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PsiSnapshot {
    pub mem_some_avg10: f32,
    pub mem_full_avg10: f32,
    pub io_some_avg10: f32,
    pub io_full_avg10: f32,
    pub cpu_some_avg10: f32,
    pub mem_total_kib: u64,
    pub mem_avail_kib: u64,
}

impl PsiSnapshot {
    pub fn complete(&self) -> bool {
        self.mem_total_kib > 0
            && [
                self.mem_some_avg10,
                self.mem_full_avg10,
                self.io_some_avg10,
                self.io_full_avg10,
                self.cpu_some_avg10,
            ]
            .iter()
            .all(|v| v.is_finite())
    }

    pub fn mem_avail_pct(&self) -> f32 {
        if self.mem_total_kib == 0 {
            return f32::NAN;
        }
        (self.mem_avail_kib as f32 / self.mem_total_kib as f32) * 100.0
    }

    pub fn classify(&self) -> PressureLevel {
        let avail_pct = self.mem_avail_pct();
        if self.mem_full_avg10 > 10.0 || (self.mem_total_kib > 0 && avail_pct < 6.0) {
            return PressureLevel::Level3Preempt;
        }
        if self.mem_full_avg10 > 2.0
            || self.io_full_avg10 > 10.0
            || (self.mem_total_kib > 0 && avail_pct < 12.0)
        {
            return PressureLevel::Level2FreezeSpill;
        }
        if self.mem_some_avg10 > 10.0 || self.io_some_avg10 > 20.0 || self.cpu_some_avg10 > 50.0 {
            return PressureLevel::Level1Throttle;
        }
        PressureLevel::Normal
    }

    /// Missing PSI fields are NaN. Check complete() before increasing concurrency.
    pub fn read_host() -> Self {
        Self::read_from_proc(Path::new("/proc"))
    }

    pub fn read_from_proc(proc_root: &Path) -> Self {
        let (mem_some_avg10, mem_full_avg10) =
            parse_psi_file(&proc_root.join("pressure/memory")).unwrap_or((f32::NAN, f32::NAN));
        let (io_some_avg10, io_full_avg10) =
            parse_psi_file(&proc_root.join("pressure/io")).unwrap_or((f32::NAN, f32::NAN));
        let (cpu_some_avg10, _) =
            parse_psi_file(&proc_root.join("pressure/cpu")).unwrap_or((f32::NAN, f32::NAN));
        let (mem_total_kib, mem_avail_kib) =
            parse_meminfo(&proc_root.join("meminfo")).unwrap_or((0, 0));
        Self {
            mem_some_avg10,
            mem_full_avg10,
            io_some_avg10,
            io_full_avg10,
            cpu_some_avg10,
            mem_total_kib,
            mem_avail_kib,
        }
    }
}

/// Recommended parallel job count (`CARGO_BUILD_JOBS`, `RAYON_NUM_THREADS`, `MAKEFLAGS -j`)
/// given current PSI pressure and host RAM.
pub fn recommended_build_jobs(level: PressureLevel, base_jobs: usize, total_ram_mib: u64) -> usize {
    match level {
        PressureLevel::Level2FreezeSpill | PressureLevel::Level3Preempt => 1,
        PressureLevel::Level1Throttle => 1,
        PressureLevel::Normal => {
            if total_ram_mib > 0 && total_ram_mib <= 9000 {
                base_jobs.clamp(1, 2)
            } else {
                base_jobs.max(1)
            }
        }
    }
}

fn parse_psi_file(path: &Path) -> Option<(f32, f32)> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_psi_str(&raw)
}

pub fn parse_psi_str(raw: &str) -> Option<(f32, f32)> {
    let mut some = f32::NAN;
    let mut full = f32::NAN;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let kind = parts.next().unwrap_or("");
        let avg10 = parts
            .find_map(|tok| tok.strip_prefix("avg10="))
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| (0.0..=100.0).contains(v))
            .unwrap_or(f32::NAN);
        match kind {
            "some" => some = avg10,
            "full" => full = avg10,
            _ => {}
        }
    }
    Some((some, full))
}

fn parse_meminfo(path: &Path) -> Option<(u64, u64)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut total = 0u64;
    let mut avail = None;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok());
        }
    }
    Some((total, avail?))
}

#[derive(Debug, Clone)]
struct ActiveBuildEntry {
    pgid: u32,
    frozen: bool,
}

/// Coordinates active build process groups under PSI pressure (freeze on L2, preempt newest on L3).
pub struct PsiBuildGuard {
    active_builds: Mutex<VecDeque<ActiveBuildEntry>>,
}

static GLOBAL_PSI_GUARD: LazyLock<PsiBuildGuard> = LazyLock::new(PsiBuildGuard::new);

pub fn global_psi_guard() -> &'static PsiBuildGuard {
    &GLOBAL_PSI_GUARD
}

impl Default for PsiBuildGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl PsiBuildGuard {
    pub fn new() -> Self {
        Self {
            active_builds: Mutex::new(VecDeque::new()),
        }
    }

    pub fn register_build(&self, pgid: u32) {
        if pgid == 0 {
            return;
        }
        if let Ok(mut guard) = self.active_builds.lock()
            && !guard.iter().any(|e| e.pgid == pgid)
        {
            guard.push_back(ActiveBuildEntry {
                pgid,
                frozen: false,
            });
        }
    }

    pub fn unregister_build(&self, pgid: u32) {
        if let Ok(mut guard) = self.active_builds.lock() {
            guard.retain(|e| e.pgid != pgid);
        }
    }

    /// React to a live PSI snapshot: reclaim idle agents at L1, freeze builds at L2,
    /// preempt newest build at L3, and unfreeze builds once back to Normal/L1.
    pub fn enforce_snapshot(&self, snap: PsiSnapshot) -> PressureLevel {
        let level = snap.classify();
        match level {
            PressureLevel::Normal => {
                self.resume_frozen_builds();
            }
            PressureLevel::Level1Throttle => {
                self.resume_frozen_builds();
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let _ = super::memory_governor::global_memory_governor().reap_once(now_ms);
            }
            PressureLevel::Level2FreezeSpill => {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let _ = super::memory_governor::global_memory_governor().reap_once(now_ms);
                self.freeze_active_builds();
            }
            PressureLevel::Level3Preempt => {
                self.preempt_newest_build();
            }
        }
        level
    }

    fn freeze_active_builds(&self) {
        #[cfg(unix)]
        if let Ok(mut guard) = self.active_builds.lock() {
            for entry in guard.iter_mut() {
                if !entry.frozen {
                    unsafe {
                        let _ = libc::kill(-(entry.pgid as libc::pid_t), libc::SIGSTOP);
                    }
                    entry.frozen = true;
                }
            }
        }
    }

    fn resume_frozen_builds(&self) {
        #[cfg(unix)]
        if let Ok(mut guard) = self.active_builds.lock() {
            for entry in guard.iter_mut() {
                if entry.frozen {
                    unsafe {
                        let _ = libc::kill(-(entry.pgid as libc::pid_t), libc::SIGCONT);
                    }
                    entry.frozen = false;
                }
            }
        }
    }

    /// Preempt the most recently started heavy build to protect desktop/TUI responsiveness.
    pub fn preempt_newest_build(&self) -> Option<u32> {
        let entry = self.active_builds.lock().ok()?.pop_back()?;
        quel_mux::kill_process_group(entry.pgid);
        Some(entry.pgid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psi_classifier_maps_normal_l1_l2_l3_thresholds() {
        let normal = PsiSnapshot {
            mem_some_avg10: 2.0,
            mem_full_avg10: 0.0,
            io_some_avg10: 5.0,
            io_full_avg10: 0.5,
            cpu_some_avg10: 15.0,
            mem_total_kib: 8 * 1024 * 1024,
            mem_avail_kib: 4 * 1024 * 1024,
        };
        assert_eq!(normal.classify(), PressureLevel::Normal);

        let l1_io = PsiSnapshot {
            io_some_avg10: 25.0,
            ..normal
        };
        assert_eq!(l1_io.classify(), PressureLevel::Level1Throttle);
        assert_eq!(recommended_build_jobs(l1_io.classify(), 4, 8192), 1);

        let l2_mem = PsiSnapshot {
            mem_full_avg10: 3.5,
            ..normal
        };
        assert_eq!(l2_mem.classify(), PressureLevel::Level2FreezeSpill);
        assert!(l2_mem.classify().should_spill_remote());

        let l3_oom = PsiSnapshot {
            mem_avail_kib: 300 * 1024, // ~3.6% of 8 GiB
            ..normal
        };
        assert_eq!(l3_oom.classify(), PressureLevel::Level3Preempt);
    }

    #[test]
    fn parses_linux_psi_text_format() {
        let sample = "some avg10=14.25 avg60=5.00 avg300=1.20 total=123456\n\
                      full avg10=2.75 avg60=1.10 avg300=0.40 total=45678\n";
        let (some, full) = parse_psi_str(sample).unwrap();
        assert!((some - 14.25).abs() < 0.01);
        assert!((full - 2.75).abs() < 0.01);
    }
}
