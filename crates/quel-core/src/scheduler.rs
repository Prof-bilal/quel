use crate::traits::ScheduledJob;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Generates zero-idle-RAM `systemd --user` `.service` and `.timer` units so scheduled bots
/// run automatically whenever the PC is on—even when `quel` TUI is closed (0.00 MiB idle).
pub struct SystemdUserScheduler {
    unit_dir: PathBuf,
    quel_bin: PathBuf,
}

impl SystemdUserScheduler {
    pub fn default_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("systemd")
            .join("user")
    }

    pub fn new(unit_dir: PathBuf, quel_bin: PathBuf) -> Self {
        Self { unit_dir, quel_bin }
    }

    pub fn render_service_unit(&self, job: &ScheduledJob) -> String {
        format!(
            "[Unit]\nDescription=Quel Scheduled Bot Job: {}\n\n[Service]\nType=oneshot\nExecStart={} --run-job {}\nMemoryHigh=512M\nMemoryMax=768M\nNice=10\n",
            job.name,
            self.quel_bin.display(),
            job.id,
        )
    }

    pub fn render_timer_unit(&self, job: &ScheduledJob) -> String {
        format!(
            "[Unit]\nDescription=Quel Timer for {}\n\n[Timer]\nOnCalendar={}\nPersistent={}\nRandomizedDelaySec=15\n\n[Install]\nWantedBy=timers.target\n",
            job.name,
            job.on_calendar,
            if job.persistent { "true" } else { "false" },
        )
    }

    pub fn write_units(&self, job: &ScheduledJob) -> Result<(PathBuf, PathBuf)> {
        std::fs::create_dir_all(&self.unit_dir)?;
        let safe_id: String = job
            .id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let svc_path = self.unit_dir.join(format!("quel-job-{safe_id}.service"));
        let tmr_path = self.unit_dir.join(format!("quel-job-{safe_id}.timer"));
        std::fs::write(&svc_path, self.render_service_unit(job))?;
        std::fs::write(&tmr_path, self.render_timer_unit(job))?;
        Ok((svc_path, tmr_path))
    }

    pub fn unit_dir(&self) -> &Path {
        &self.unit_dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_systemd_user_units() {
        let dir = std::env::temp_dir().join(format!("quel-systemd-{}", uuid::Uuid::new_v4()));
        let sched = SystemdUserScheduler::new(dir.clone(), PathBuf::from("/usr/local/bin/quel"));
        let job = ScheduledJob {
            id: "daily-trend".into(),
            name: "Daily Trend Radar".into(),
            bot_handle: "@x-growth".into(),
            on_calendar: "*-*-* 09:00:00".into(),
            prompt: "Scan trends".into(),
            persistent: true,
            enabled: true,
        };
        let (svc, tmr) = sched.write_units(&job).unwrap();
        let svc_txt = std::fs::read_to_string(&svc).unwrap();
        let tmr_txt = std::fs::read_to_string(&tmr).unwrap();
        assert!(svc_txt.contains("ExecStart=/usr/local/bin/quel --run-job daily-trend"));
        assert!(tmr_txt.contains("OnCalendar=*-*-* 09:00:00"));
        assert!(tmr_txt.contains("Persistent=true"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
