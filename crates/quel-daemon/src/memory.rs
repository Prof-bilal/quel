//! Lightweight Linux `/proc` PSS/RSS memory sampling (zero polling, read on demand).

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct MemorySnapshot {
    pub pid: u32,
    pub pss_kb: u64,
    pub rss_kb: u64,
    pub pss_mb: f64,
    pub rss_mb: f64,
    pub source: &'static str,
}

/// Sample current process PSS/RSS on demand (never spawns a polling loop).
pub fn sample_self_memory() -> MemorySnapshot {
    let pid = std::process::id();
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/self/smaps_rollup") {
            let pss_kb = parse_kb_field(&text, "Pss:").unwrap_or(0);
            let rss_kb = parse_kb_field(&text, "Rss:").unwrap_or(0);
            if pss_kb > 0 || rss_kb > 0 {
                return MemorySnapshot {
                    pid,
                    pss_kb,
                    rss_kb,
                    pss_mb: (pss_kb as f64 / 1024.0 * 100.0).round() / 100.0,
                    rss_mb: (rss_kb as f64 / 1024.0 * 100.0).round() / 100.0,
                    source: "smaps_rollup",
                };
            }
        }
        if let Ok(text) = std::fs::read_to_string("/proc/self/status") {
            let rss_kb = parse_kb_field(&text, "VmRSS:").unwrap_or(0);
            return MemorySnapshot {
                pid,
                pss_kb: rss_kb,
                rss_kb,
                pss_mb: (rss_kb as f64 / 1024.0 * 100.0).round() / 100.0,
                rss_mb: (rss_kb as f64 / 1024.0 * 100.0).round() / 100.0,
                source: "status_vmrss",
            };
        }
    }
    MemorySnapshot {
        pid,
        pss_kb: 0,
        rss_kb: 0,
        pss_mb: 0.0,
        rss_mb: 0.0,
        source: "unavailable",
    }
}

#[cfg(target_os = "linux")]
fn parse_kb_field(text: &str, prefix: &str) -> Option<u64> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}
