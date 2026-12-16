use crate::models::WorkflowLoop;
use crate::traits::ScheduledJob;

#[derive(Debug, Clone, Copy)]
pub struct WorkflowTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub owner: &'static str,
    pub schedule: &'static str,
    pub on_calendar: &'static str,
    pub objective: &'static str,
}

pub const STARTER_WORKFLOW_TEMPLATES: &[WorkflowTemplate] = &[
    WorkflowTemplate {
        id: "nightly-audit",
        name: "Nightly Warden & License Audit",
        owner: "@reviewer",
        schedule: "Daily 02:00",
        on_calendar: "*-*-* 02:00:00",
        objective: "Run cargo test, cargo deny check licenses, and verify Warden denies .env/ssh.",
    },
    WorkflowTemplate {
        id: "daily-growth-radar",
        name: "Daily Market-Yourself Radar",
        owner: "@growth",
        schedule: "Weekdays 09:00",
        on_calendar: "Mon..Fri *-*-* 09:00:00",
        objective: "Scan HN/GitHub trends, apply taste.rs rules, and queue 2 drafts for /approve.",
    },
    WorkflowTemplate {
        id: "pr-reviewer",
        name: "PR Diff & Regression Guard",
        owner: "@reviewer",
        schedule: "Hourly",
        on_calendar: "hourly",
        objective: "Inspect new git commits/PRs, flag regressions, and summarize fixes on /board.",
    },
    WorkflowTemplate {
        id: "competitor-rea",
        name: "Competitor REA Tracker",
        owner: "@researcher",
        schedule: "Weekly Mon 08:00",
        on_calendar: "Mon *-*-* 08:00:00",
        objective: "Capture sandboxed REA snapshots of tracked targets and emit evidence-locked diffs.",
    },
];

impl WorkflowTemplate {
    pub fn to_loop(&self) -> WorkflowLoop {
        WorkflowLoop {
            name: self.name.to_string(),
            owner: self.owner.to_string(),
            schedule: self.schedule.to_string(),
            objective: self.objective.to_string(),
            last_run: "Never (just created)".to_string(),
            active: true,
        }
    }
}

/// Convert friendly natural-language schedule text into a systemd `OnCalendar=` spec.
pub fn parse_natural_schedule(input: &str) -> String {
    let s = input.trim().to_lowercase();
    if s.is_empty() {
        return "*-*-* 09:00:00".into();
    }
    if s.contains("hourly") || s.contains("every hour") {
        return "hourly".into();
    }
    if s.contains("every 15") {
        return "*:0/15".into();
    }
    if s.contains("every 30") {
        return "*:0/30".into();
    }
    if s.contains("daily") && !s.contains("at ") {
        return "daily".into();
    }
    if s.contains("weekly") && !s.contains("at ") {
        return "weekly".into();
    }

    // Extract optional HH:MM or HHam/pm
    let time_part = extract_time_hhmm(&s).unwrap_or_else(|| "09:00:00".into());

    if s.contains("weekday") || s.contains("mon-fri") || s.contains("mon..fri") {
        format!("Mon..Fri *-*-* {time_part}")
    } else if s.contains("monday") || s.contains("mon ") {
        format!("Mon *-*-* {time_part}")
    } else if s.contains("friday") || s.contains("fri ") {
        format!("Fri *-*-* {time_part}")
    } else if s.contains("sunday") || s.contains("sun ") {
        format!("Sun *-*-* {time_part}")
    } else if s.contains('*') || s.contains("..") {
        // Already looks like a systemd OnCalendar expression
        input.trim().to_string()
    } else {
        format!("*-*-* {time_part}")
    }
}

fn extract_time_hhmm(s: &str) -> Option<String> {
    for tok in s.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != ':');
        if let Some((h_str, m_str)) = clean.split_once(':') {
            let is_pm = m_str.ends_with("pm");
            let is_am = m_str.ends_with("am");
            let m_digits = m_str.trim_end_matches("am").trim_end_matches("pm");
            if let (Ok(mut h), Ok(m)) = (h_str.parse::<u32>(), m_digits.parse::<u32>()) {
                if is_pm && h < 12 {
                    h += 12;
                } else if is_am && h == 12 {
                    h = 0;
                }
                if h < 24 && m < 60 {
                    return Some(format!("{h:02}:{m:02}:00"));
                }
            }
        } else if clean.ends_with("am") || clean.ends_with("pm") {
            let is_pm = clean.ends_with("pm");
            let h_digits = clean.trim_end_matches("am").trim_end_matches("pm");
            if let Ok(mut h) = h_digits.parse::<u32>() {
                if is_pm && h < 12 {
                    h += 12;
                } else if !is_pm && h == 12 {
                    h = 0;
                }
                if h < 24 {
                    return Some(format!("{h:02}:00:00"));
                }
            }
        }
    }
    None
}

pub fn build_scheduled_job_from_nl(
    bot_handle: &str,
    when_text: &str,
    prompt: &str,
    persistent: bool,
) -> ScheduledJob {
    let handle = if bot_handle.starts_with('@') {
        bot_handle.to_string()
    } else {
        format!("@{bot_handle}")
    };
    let on_calendar = parse_natural_schedule(when_text);
    let slug = handle.trim_start_matches('@');
    let id = format!(
        "job-{slug}-{}",
        &uuid::Uuid::new_v4().to_string()[..6]
    );
    ScheduledJob {
        id,
        name: format!("Scheduled: {handle} ({when_text})"),
        bot_handle: handle,
        on_calendar,
        prompt: prompt.trim().to_string(),
        persistent,
        enabled: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_natural_schedules_to_systemd_calendar() {
        assert_eq!(
            parse_natural_schedule("every weekday at 9am"),
            "Mon..Fri *-*-* 09:00:00"
        );
        assert_eq!(
            parse_natural_schedule("daily at 14:30"),
            "*-*-* 14:30:00"
        );
        assert_eq!(parse_natural_schedule("every hour"), "hourly");
        assert_eq!(parse_natural_schedule("every 30m"), "*:0/30");
    }

    #[test]
    fn builds_scheduled_job_with_handle() {
        let job = build_scheduled_job_from_nl("growth", "weekdays at 8:30am", "scan HN", true);
        assert_eq!(job.bot_handle, "@growth");
        assert_eq!(job.on_calendar, "Mon..Fri *-*-* 08:30:00");
        assert!(job.enabled);
    }
}
