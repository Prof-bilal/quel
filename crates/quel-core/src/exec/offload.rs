use quel_mux::MemoryPressure;
use serde::{Deserialize, Serialize};

/// Per-project opt-in policy for automatic memory-pressure spillover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffloadPolicy {
    /// Never send work off the local PC (strictest privacy default).
    LocalOnly,
    /// Run locally when healthy; auto-spill to Quel Box VPS or Colab GPU when local RAM is tight.
    PreferLocalSpillRemote,
    /// Always run on remote Quel Box VPS (24/7 offload).
    AlwaysRemote,
}

#[derive(Debug, Clone)]
pub struct PlacementRequest {
    pub policy: OffloadPolicy,
    pub requires_gpu: bool,
    pub heavy_burst: bool,
    pub local_hot_full: bool,
    pub quel_box_available: bool,
    pub quel_box_host: Option<String>,
    pub colab_available: bool,
    pub colab_busy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementDecision {
    Local { reason: String },
    SpillToQuelBox { host: String, reason: String },
    BurstToColab { reason: String },
}

impl PlacementDecision {
    pub fn top_bar_badge(&self) -> String {
        match self {
            PlacementDecision::Local { .. } => "[LOCAL]".into(),
            PlacementDecision::SpillToQuelBox { host, .. } => format!("[SPILL → {host}]"),
            PlacementDecision::BurstToColab { .. } => "[BURST → colab-T4]".into(),
        }
    }
}

/// Automatic Memory-Pressure Spillover Router:
/// Keeps the user's local PC fast by checking host `MemAvailable` (< 20%) and PSI (`some avg10 > 12%`
/// or `full avg10 > 2%`) and spilling eligible work to Quel Box VPS or BYO Colab (`Semaphore(1)`).
pub fn route_placement(req: &PlacementRequest, pressure: &MemoryPressure) -> PlacementDecision {
    if req.policy == OffloadPolicy::LocalOnly {
        return PlacementDecision::Local {
            reason: "Project policy is LocalOnly".into(),
        };
    }

    if req.policy == OffloadPolicy::AlwaysRemote && req.quel_box_available {
        return PlacementDecision::SpillToQuelBox {
            host: req
                .quel_box_host
                .clone()
                .unwrap_or_else(|| "quel-box".into()),
            reason: "Project policy is AlwaysRemote".into(),
        };
    }

    let local_tight = pressure.is_high_pressure()
        || (pressure.mem_available_pct > 0.0 && pressure.mem_available_pct < 20.0)
        || req.local_hot_full;

    // GPU or heavy single-VM burst prefers BYO Colab (if free), falling back to Quel Box
    if (req.requires_gpu || (req.heavy_burst && local_tight))
        && req.colab_available
        && !req.colab_busy
    {
        return PlacementDecision::BurstToColab {
            reason: if req.requires_gpu {
                "GPU requested -> BYO ColabBurst (5m auto-stop)".into()
            } else {
                "Local RAM tight + heavy burst -> BYO ColabBurst".into()
            },
        };
    }

    // General multi-agent spillover under local RAM pressure goes to Quel Box VPS (never 20-agent Colab)
    if local_tight && req.quel_box_available {
        return PlacementDecision::SpillToQuelBox {
            host: req
                .quel_box_host
                .clone()
                .unwrap_or_else(|| "quel-box".into()),
            reason: format!(
                "Local memory tight (avail {:.0}%, PSI {:.1}%) -> auto-spilled to Quel Box",
                pressure.mem_available_pct, pressure.some_avg10
            ),
        };
    }

    PlacementDecision::Local {
        reason: "Local host healthy".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spills_to_quel_box_under_memory_pressure_and_respects_local_only() {
        let high_pressure = MemoryPressure {
            some_avg10: 18.0,
            full_avg10: 3.0,
            mem_available_pct: 11.0,
            mem_available_mib: 880,
            mem_total_mib: 8192,
            meminfo_available: true,
            psi_available: true,
            ..Default::default()
        };

        // Strict LocalOnly never offloads
        let local_req = PlacementRequest {
            policy: OffloadPolicy::LocalOnly,
            requires_gpu: false,
            heavy_burst: false,
            local_hot_full: true,
            quel_box_available: true,
            quel_box_host: Some("oracle-box".into()),
            colab_available: true,
            colab_busy: false,
        };
        assert!(matches!(
            route_placement(&local_req, &high_pressure),
            PlacementDecision::Local { .. }
        ));

        // PreferLocalSpillRemote spills general agents to Quel Box VPS under RAM pressure
        let spill_req = PlacementRequest {
            policy: OffloadPolicy::PreferLocalSpillRemote,
            ..local_req.clone()
        };
        let dec = route_placement(&spill_req, &high_pressure);
        assert_eq!(dec.top_bar_badge(), "[SPILL → oracle-box]");

        // GPU burst routes to Colab when available
        let gpu_req = PlacementRequest {
            requires_gpu: true,
            ..spill_req
        };
        assert_eq!(
            route_placement(&gpu_req, &high_pressure).top_bar_badge(),
            "[BURST → colab-T4]"
        );
    }
}
