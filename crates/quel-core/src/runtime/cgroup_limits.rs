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
    let already_current = std::fs::read_to_string(&path)
        .ok()
        .is_some_and(|existing| existing == QUEL_SLICE_UNIT);
    if !already_current {
        std::fs::write(&path, QUEL_SLICE_UNIT)
            .with_context(|| format!("write {}", path.display()))?;
    }

    let mut degraded = false;
    let mut reason = None;

    if !cgroup_pids_controller_delegated() {
        degraded = true;
        reason = Some("cgroup v2 pids controller is not delegated to the user slice".into());
    }

    // O6: Skip synchronous `systemctl --user daemon-reload` (50–300ms startup stall) when
    // `quel.slice` on disk already matches `QUEL_SLICE_UNIT`.
    if !already_current {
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
