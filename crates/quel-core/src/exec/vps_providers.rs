//! 20-Provider Categorized VPS Catalog (Always Free · Free Trial · Budget Paid · Dev Cloud)
//! with zero-manual-SSH setup flows (`cloud-init`, `quel pair`, browser CLI login, API auto-SSH).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpsProviderCategory {
    AlwaysFree,
    FreeTrial,
    BudgetPaid,
    DevCloud,
}

impl VpsProviderCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::AlwaysFree => "Always Free ($0)",
            Self::FreeTrial => "Free Trial / Credits",
            Self::BudgetPaid => "Budget Paid ($1-$7)",
            Self::DevCloud => "Dev Cloud",
        }
    }

    pub fn next_filter(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::AlwaysFree),
            Some(Self::AlwaysFree) => Some(Self::FreeTrial),
            Some(Self::FreeTrial) => Some(Self::BudgetPaid),
            Some(Self::BudgetPaid) => Some(Self::DevCloud),
            Some(Self::DevCloud) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VpsConnectPath {
    CloudInitOrPair,
    ProviderApiAutoSsh,
    BrowserCliLogin,
    QuelPairOneLiner,
}

impl VpsConnectPath {
    pub fn badge(self) -> &'static str {
        match self {
            Self::CloudInitOrPair => "cloud-init / pair",
            Self::ProviderApiAutoSsh => "API + auto-SSH",
            Self::BrowserCliLogin => "CLI browser login",
            Self::QuelPairOneLiner => "1-line `quel pair`",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VpsProviderSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: VpsProviderCategory,
    pub specs_and_price: &'static str,
    pub connect_path: VpsConnectPath,
    pub console_url: &'static str,
}

/// 20 curated VPS providers categorized by Always Free (4), Free Trial (6), Budget Paid (7),
/// and Dev Cloud (3).
pub const VPS_PROVIDER_CATALOG: &[VpsProviderSpec] = &[
    // ── A. Always Free ($0/mo Forever) (4) ──────────────────────────────────
    VpsProviderSpec {
        id: "oracle-oci",
        name: "Oracle Cloud (OCI)",
        category: VpsProviderCategory::AlwaysFree,
        specs_and_price: "2-4 ARM OCPUs · 12-24 GB RAM · 200 GB NVMe ($0 forever)",
        connect_path: VpsConnectPath::CloudInitOrPair,
        console_url: "https://cloud.oracle.com/compute/instances",
    },
    VpsProviderSpec {
        id: "gcp-free",
        name: "Google Cloud (GCP)",
        category: VpsProviderCategory::AlwaysFree,
        specs_and_price: "1 e2-micro (US) · 30 GB PD (watch IPv4 fee)",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://console.cloud.google.com/compute/instances",
    },
    VpsProviderSpec {
        id: "fly-io",
        name: "Fly.io",
        category: VpsProviderCategory::AlwaysFree,
        specs_and_price: "Lightweight micro-VMs · `flyctl auth login` + `fly ssh`",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://fly.io/dashboard",
    },
    VpsProviderSpec {
        id: "koyeb",
        name: "Koyeb",
        category: VpsProviderCategory::AlwaysFree,
        specs_and_price: "Free scale-to-zero container & worker tier",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://app.koyeb.com/",
    },
    // ── B. Free Trial & Generous Credits (6) ────────────────────────────────
    VpsProviderSpec {
        id: "aws",
        name: "AWS (EC2 / Lightsail)",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "Up to $200 onboarding credits (6 mo) + Lightsail 3-mo trial",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://console.aws.amazon.com/ec2/",
    },
    VpsProviderSpec {
        id: "azure",
        name: "Microsoft Azure",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "$200 / 30d credit + 12-mo B1s Linux VM",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://portal.azure.com/",
    },
    VpsProviderSpec {
        id: "digitalocean",
        name: "DigitalOcean",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "$200 / 60-day trial credit · Droplets from $4/mo",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://cloud.digitalocean.com/account/api/tokens",
    },
    VpsProviderSpec {
        id: "vultr",
        name: "Vultr",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "Trial credits · 32 global regions from $5/mo",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://my.vultr.com/settings/#settingsapi",
    },
    VpsProviderSpec {
        id: "linode",
        name: "Akamai Cloud (Linode)",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "$100 / 60-day trial credit · Nanodes from $5/mo",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://cloud.linode.com/profile/tokens",
    },
    VpsProviderSpec {
        id: "kamatera",
        name: "Kamatera",
        category: VpsProviderCategory::FreeTrial,
        specs_and_price: "30-day free trial · Custom vCPU/RAM blocks",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://console.kamatera.com/",
    },
    // ── C. Best Value / Ultra-Cheap Paid ($1-$7/mo) (7) ─────────────────────
    VpsProviderSpec {
        id: "hetzner",
        name: "Hetzner Cloud",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~€3.79/mo · 20 TB traffic · EU/US/SG (Best perf/€)",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://console.hetzner.cloud/",
    },
    VpsProviderSpec {
        id: "netcup",
        name: "Netcup",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~€3-€4/mo · Large RAM & NVMe bundles in EU",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://www.servercontrolpanel.de/",
    },
    VpsProviderSpec {
        id: "racknerd",
        name: "RackNerd",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~$11-$15/yr promotional KVM Linux VPS",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://my.racknerd.com/",
    },
    VpsProviderSpec {
        id: "contabo",
        name: "Contabo",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~$6-$7/mo · High RAM & NVMe per dollar",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://new.contabo.com/",
    },
    VpsProviderSpec {
        id: "ovhcloud",
        name: "OVHcloud",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~$4/mo · Anti-DDoS + global footprint",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://www.ovh.com/manager/",
    },
    VpsProviderSpec {
        id: "ionos",
        name: "IONOS",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~$1-$4/mo intro KVM in EU/US",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://my.ionos.com/",
    },
    VpsProviderSpec {
        id: "hostinger",
        name: "Hostinger KVM",
        category: VpsProviderCategory::BudgetPaid,
        specs_and_price: "~$5/mo · Beginner-friendly panel + Ubuntu KVM",
        connect_path: VpsConnectPath::QuelPairOneLiner,
        console_url: "https://hpanel.hostinger.com/",
    },
    // ── D. Developer & High-Performance Paid Clouds (3) ─────────────────────
    VpsProviderSpec {
        id: "scaleway",
        name: "Scaleway",
        category: VpsProviderCategory::DevCloud,
        specs_and_price: "EU hourly ARM/x86/GPU instances + clean REST API",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://console.scaleway.com/",
    },
    VpsProviderSpec {
        id: "upcloud",
        name: "UpCloud",
        category: VpsProviderCategory::DevCloud,
        specs_and_price: "MaxIOPS NVMe storage · Fast EU/US/SG",
        connect_path: VpsConnectPath::ProviderApiAutoSsh,
        console_url: "https://hub.upcloud.com/",
    },
    VpsProviderSpec {
        id: "railway-render",
        name: "Railway / Render",
        category: VpsProviderCategory::DevCloud,
        specs_and_price: "Git-native dev compute & background workers",
        connect_path: VpsConnectPath::BrowserCliLogin,
        console_url: "https://railway.app/dashboard",
    },
];

pub fn filter_vps_providers(
    category: Option<VpsProviderCategory>,
) -> Vec<&'static VpsProviderSpec> {
    VPS_PROVIDER_CATALOG
        .iter()
        .filter(|v| category.is_none_or(|c| v.category == c))
        .collect()
}

pub fn find_vps_provider(id: &str) -> Option<&'static VpsProviderSpec> {
    VPS_PROVIDER_CATALOG
        .iter()
        .find(|v| v.id.eq_ignore_ascii_case(id.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vps_catalog_has_twenty_providers_in_four_categories() {
        assert_eq!(VPS_PROVIDER_CATALOG.len(), 20);
        assert_eq!(
            filter_vps_providers(Some(VpsProviderCategory::AlwaysFree)).len(),
            4
        );
        assert_eq!(
            filter_vps_providers(Some(VpsProviderCategory::FreeTrial)).len(),
            6
        );
        assert_eq!(
            filter_vps_providers(Some(VpsProviderCategory::BudgetPaid)).len(),
            7
        );
        assert_eq!(
            filter_vps_providers(Some(VpsProviderCategory::DevCloud)).len(),
            3
        );
        assert!(find_vps_provider("oracle-oci").is_some());
        assert!(find_vps_provider("hetzner").is_some());
    }
}
