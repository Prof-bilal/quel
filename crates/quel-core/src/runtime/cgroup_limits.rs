//! Phase 1B cgroup v2 limits: aggregate `quel.slice` plus per-bot MemoryHigh/MemoryMax/TasksMax.
//!
//! systemd uses `TasksMax` (not `PidsMax`, which is not a valid unit property). Warden's policy
//! schema v2 still names the same cgroup pids controller `pids_max` in YAML.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Aggregate Quel user-slice memory ceiling (MiB).
pub const QUEL_SLICE_MEMORY_MAX_MIB: u32 = 1536;
/// Aggregate Quel user-slice task ceiling. systemd property is `TasksMax`, never `PidsMax`.
pub const QUEL_SLICE_TASKS_MAX: u32 = 128;

/// Canonical `quel.slice` unit body installed into the systemd user unit dir.
pub const QUEL_SLICE_UNIT: &str = "\
[Slice]\n\
Description=Quel aggregate memory and task cap\n\
MemoryAccounting=yes\n\
TasksAccounting=yes\n\
MemoryMax=1536M\n\
TasksMax=128\n";

/// Protected TUI/mux/build-gate slice (`MemoryMin=128M`, `CPUWeight=1000`, `IOWeight=1000`).
pub const QUEL_TUI_SLICE_UNIT: &str = include_str!("../../../../packaging/systemd/quel-tui.slice");
/// Concurrent agent pool slice (`MemoryHigh=2048M`, `MemoryMax=2560M`, `TasksMax=512`).
pub const QUEL_AGENTS_SLICE_UNIT: &str =
    include_str!("../../../../packaging/systemd/quel-agents.slice");
/// Heavy build/test slice (`MemoryHigh=2560M`, `MemoryMax=3072M`, `CPUWeight=10`, `IOWeight=10`).
pub const QUEL_BUILDS_SLICE_UNIT: &str =
    include_str!("../../../../packaging/systemd/quel-builds.slice");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuelSliceKind {
    Tui,
    Agents,
    Builds,
}

impl QuelSliceKind {
    pub fn slice_name(self) -> &'static str {
        match self {
            Self::Tui => "quel-tui.slice",
            Self::Agents => "quel-agents.slice",
            Self::Builds => "quel-builds.slice",
        }
    }
}

/// Host memory/swap/scheduler health diagnostics (zram, swappiness, `sched_ext`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostMemoryHealth {
    pub total_ram_mib: u64,
    pub zram_present: bool,
    pub zram_comp_algorithm: Option<String>,
    pub swappiness: Option<u32>,
    pub sched_ext_enabled: bool,
    pub recommendations: Vec<String>,
}

/// Inspect Linux host RAM, zram, `vm.swappiness`, and `sched_ext` status for 8 GiB tuning.
pub fn detect_host_memory_health() -> HostMemoryHealth {
    let total_ram_mib = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .map(|kib| kib / 1024)
        .unwrap_or(0);
    let zram_present = Path::new("/sys/block/zram0").exists();
    let zram_comp_algorithm = std::fs::read_to_string("/sys/block/zram0/comp_algorithm")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .find(|tok| tok.starts_with('[') && tok.ends_with(']'))
                .map(|tok| tok.trim_matches(|c| c == '[' || c == ']').to_string())
        });
    let swappiness = std::fs::read_to_string("/proc/sys/vm/swappiness")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok());
    let sched_ext_enabled = std::fs::read_to_string("/sys/kernel/sched_ext/state")
        .ok()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("enabled"));

    let mut recommendations = Vec::new();
    if !zram_present {
        recommendations.push(
            "Enable zram (zstd, 50-100% RAM) with `vm.swappiness=180` to compress warm agents 2.5-3x in RAM instead of disk swap thrashing."
                .into(),
        );
    } else {
        if zram_comp_algorithm.as_deref() != Some("zstd") {
            recommendations.push(
                "Switch zram compression algorithm to `zstd` for higher compression on JS/JSON agent heaps."
                    .into(),
            );
        }
        if swappiness.is_some_and(|s| s < 150) {
            recommendations.push(
                "Set `vm.swappiness=180` so idle agent pages move into zram ahead of heavy build spikes."
                    .into(),
            );
        }
    }
    if sched_ext_enabled && !zram_present && total_ram_mib > 0 && total_ram_mib <= 9000 {
        recommendations.push(
            "`sched_ext` is enabled without zram on <=8 GiB RAM: heavy disk-swap thrashing during cargo builds can hit BPF watchdog stalls; enable zram or temporarily stop scx_loader during huge builds."
                .into(),
        );
    }
    HostMemoryHealth {
        total_ram_mib,
        zram_present,
        zram_comp_algorithm,
        swappiness,
        sched_ext_enabled,
        recommendations,
    }
}

/// Best-effort protect the Quel TUI/mux process from the Linux OOM killer (`oom_score_adj = -500`).
/// Silently ignores `EACCES` when running unprivileged without `CAP_SYS_RESOURCE`.
pub fn protect_tui_oom_score() {
    #[cfg(target_os = "linux")]
    {
        // Try negative protection first; if EACCES (unprivileged), fall back to 0 (never positive).
        if std::fs::write("/proc/self/oom_score_adj", "-500\n").is_err() {
            let _ = std::fs::write("/proc/self/oom_score_adj", "0\n");
        }
    }
}

/// Best-effort opt-in to Linux 6.4+ process-wide Kernel Samepage Merging (`PR_SET_MEMORY_MERGE = 67`)
/// so identical anonymous pages across concurrent agent processes can be deduplicated by `ksmd`.
pub fn enable_ksm_memory_merge() -> bool {
    #[cfg(target_os = "linux")]
    {
        const PR_SET_MEMORY_MERGE: libc::c_int = 67;
        unsafe { libc::prctl(PR_SET_MEMORY_MERGE, 1, 0, 0, 0) == 0 }
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Per-bot cgroup v2 limits applied to Warden sandboxes and systemd scopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerBotCgroupLimits {
    /// Soft memory throttle (`MemoryHigh`).
    pub memory_high_mb: u32,
    /// Hard memory kill (`MemoryMax` / Warden `memory_mb`).
    pub memory_max_mb: u32,
    /// Task ceiling (`TasksMax` / Warden `pids_max`).
    pub tasks_max: u32,
}

impl PerBotCgroupLimits {
    pub const DEFAULT: Self = Self {
        memory_high_mb: 768,
        memory_max_mb: 1024,
        tasks_max: 128,
    };

    pub fn apply(self, spec: &mut crate::security::WardenPolicySpec) {
        spec.memory_mb = self.memory_max_mb;
        spec.pids_max = Some(self.tasks_max);
    }
}

impl Default for PerBotCgroupLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Result of installing `quel.slice` into the systemd --user unit directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliceInstallReport {
    pub path: PathBuf,
    pub degraded: bool,
    pub reason: Option<String>,
}

/// Default systemd --user unit directory (`$XDG_CONFIG_HOME/systemd/user`).
pub fn systemd_user_unit_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("systemd")
        .join("user")
}

pub fn quel_slice_unit_path() -> PathBuf {
    systemd_user_unit_dir().join("quel.slice")
}

/// Write `quel.slice` (1536 MiB / TasksMax=128) and best-effort `daemon-reload`.
///
/// Missing systemd, a missing pids controller, or reload failure marks the report `degraded`
/// rather than failing closed — the TUI still starts and emits `TurnEvent::CgroupDegraded`.
pub fn install_quel_slice() -> Result<SliceInstallReport> {
    install_quel_slice_into(&systemd_user_unit_dir())
}

pub fn install_quel_slice_into(unit_dir: &Path) -> Result<SliceInstallReport> {
    std::fs::create_dir_all(unit_dir)
        .with_context(|| format!("create systemd user unit dir {}", unit_dir.display()))?;
    let path = unit_dir.join("quel.slice");
    let units = [
        ("quel.slice", QUEL_SLICE_UNIT),
        ("quel-tui.slice", QUEL_TUI_SLICE_UNIT),
        ("quel-agents.slice", QUEL_AGENTS_SLICE_UNIT),
        ("quel-builds.slice", QUEL_BUILDS_SLICE_UNIT),
    ];
    let mut any_changed = false;
    for (filename, content) in units {
        let p = unit_dir.join(filename);
        let matches = std::fs::read_to_string(&p)
            .ok()
            .is_some_and(|existing| existing == content);
        if !matches {
            std::fs::write(&p, content).with_context(|| format!("write {}", p.display()))?;
            any_changed = true;
        }
    }

    let mut degraded = false;
    let mut reason = None;

    if !cgroup_pids_controller_delegated() {
        degraded = true;
        reason = Some("cgroup v2 pids controller is not delegated to the user slice".into());
    }

    // O6: Skip synchronous `systemctl --user daemon-reload` (50–300ms startup stall) when
    // all slice units on disk already match.
    if any_changed {
        match Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output()
        {
            Ok(out) if out.status.success() => {}
            Ok(out) => {
                degraded = true;
                let stderr = String::from_utf8_lossy(&out.stderr);
                reason = Some(format!(
                    "systemctl --user daemon-reload failed: {}",
                    stderr.trim()
                ));
            }
            Err(e) => {
                degraded = true;
                reason = Some(format!("systemctl --user unavailable: {e}"));
            }
        }
    }

    Ok(SliceInstallReport {
        path,
        degraded,
        reason,
    })
}

fn cgroup_pids_controller_delegated() -> bool {
    let candidates = [
        PathBuf::from("/sys/fs/cgroup/user.slice/user.controllers"),
        PathBuf::from("/sys/fs/cgroup/user.slice/cgroup.controllers"),
        PathBuf::from("/sys/fs/cgroup/cgroup.controllers"),
    ];
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.split_whitespace().any(|t| t == "pids")
        {
            return true;
        }
    }
    // Non-Linux / container hosts: treat as degraded only when /sys/fs/cgroup exists.
    !Path::new("/sys/fs/cgroup").exists()
}

/// True when a child exit looks like a cgroup OOM kill (SIGKILL / 137, or memory.events).
pub fn exit_status_looks_like_oom(status: &std::process::ExitStatus, pid: Option<u32>) -> bool {
    if pid.is_some_and(pid_cgroup_oom_killed) {
        return true;
    }
    if status.code() == Some(137) {
        return true;
    }
    let _ = pid;
    false
}

fn pid_cgroup_oom_killed(pid: u32) -> bool {
    let rel = match std::fs::read_to_string(format!("/proc/{pid}/cgroup")) {
        Ok(text) => text,
        Err(_) => return false,
    };
    // cgroup v2: `0::/user.slice/user-1000.slice/quel.slice/...`
    let rel = rel
        .lines()
        .find_map(|line| line.split_once("::").map(|(_, rest)| rest.trim()))
        .unwrap_or("")
        .trim_start_matches('/');
    if rel.is_empty() {
        return false;
    }
    let events = PathBuf::from("/sys/fs/cgroup")
        .join(rel)
        .join("memory.events");
    let Ok(text) = std::fs::read_to_string(events) else {
        return false;
    };
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        let val = parts
            .next()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        if matches!(key, "oom_kill" | "oom_group_kill") && val > 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_per_bot_limits_are_768_1024_128() {
        let limits = PerBotCgroupLimits::DEFAULT;
        assert_eq!(limits.memory_high_mb, 768);
        assert_eq!(limits.memory_max_mb, 1024);
        assert_eq!(limits.tasks_max, 128);
        assert_eq!(QUEL_SLICE_MEMORY_MAX_MIB, 1536);
        assert_eq!(QUEL_SLICE_TASKS_MAX, 128);
    }

    #[test]
    fn slice_unit_uses_tasksmax_not_pidsmax_and_1536m() {
        assert!(QUEL_SLICE_UNIT.contains("MemoryMax=1536M"));
        assert!(QUEL_SLICE_UNIT.contains("TasksMax=128"));
        assert!(
            !QUEL_SLICE_UNIT.contains("PidsMax"),
            "systemd has no PidsMax property; use TasksMax"
        );
        let packaged = include_str!("../../../../packaging/systemd/quel.slice");
        assert_eq!(packaged, QUEL_SLICE_UNIT);
    }

    #[test]
    fn apply_caps_warden_memory_and_tasks() {
        let mut spec = crate::security::WardenPolicySpec::for_worktree(
            vec!["echo".into()],
            PathBuf::from("/tmp"),
        );
        assert_eq!(spec.memory_mb, 1024);
        assert_eq!(spec.pids_max, Some(128));
        PerBotCgroupLimits::DEFAULT.apply(&mut spec);
        let yaml = spec.to_yaml();
        assert!(yaml.contains("memory_mb: 1024"));
        assert!(yaml.contains("pids_max: 128"));
        assert!(!yaml.contains("PidsMax"));
    }

    #[test]
    fn install_writes_slice_without_pidsmax() {
        let dir = std::env::temp_dir().join(format!("quel-slice-{}", uuid::Uuid::new_v4()));
        let report = install_quel_slice_into(&dir).expect("install slice");
        let body = std::fs::read_to_string(&report.path).unwrap();
        assert!(body.contains("MemoryMax=1536M"));
        assert!(body.contains("TasksMax=128"));
        assert!(!body.contains("PidsMax"));
        // Verify all 3 Phase 3 slices were installed cleanly too.
        assert!(
            std::fs::read_to_string(dir.join("quel-tui.slice"))
                .unwrap()
                .contains("CPUWeight=1000")
        );
        assert!(
            std::fs::read_to_string(dir.join("quel-agents.slice"))
                .unwrap()
                .contains("TasksMax=512")
        );
        assert!(
            std::fs::read_to_string(dir.join("quel-builds.slice"))
                .unwrap()
                .contains("CPUWeight=10")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
