use crate::pool::PoolSnapshot;
use serde::{Deserialize, Serialize};

/// Waybar / Omarchy Quickshell custom module JSON payload (`quel status --json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OmarchyStatus {
    pub text: String,
    pub alt: String,
    pub tooltip: String,
    pub class: Vec<String>,
}

impl OmarchyStatus {
    pub fn from_pool(snap: &PoolSnapshot, pending_approvals: usize) -> Self {
        let (alt, class_name) = if pending_approvals > 0 {
            ("approval", "quel-approval")
        } else if snap.hot_count > 0 || snap.heavy_active > 0 {
            ("running", "quel-active")
        } else {
            ("idle", "quel-idle")
        };

        let text = if pending_approvals > 0 {
            format!(
                "󰚩 {}H·{}W !{}",
                snap.hot_count, snap.warm_count, pending_approvals
            )
        } else {
            format!(
                "󰚩 {}H·{}W {:.0}M",
                snap.hot_count, snap.warm_count, snap.total_rss_mib
            )
        };

        let tooltip = format!(
            "Hot: {}/{}\nWarm: {}\nCold: {}\nTier-1: {}\nHeavy slots: {}/{}\nPending approvals: {}\nPSI mem some10: {:.2}%",
            snap.hot_count,
            snap.hot_cap,
            snap.warm_count,
            snap.cold_count,
            snap.tier1_count,
            snap.heavy_active,
            snap.heavy_max,
            pending_approvals,
            snap.psi_some_avg10,
        );

        Self {
            text,
            alt: alt.into(),
            tooltip,
            class: vec![class_name.into()],
        }
    }
}
