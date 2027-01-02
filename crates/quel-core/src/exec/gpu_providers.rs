//! 10-Provider GPU & Notebook Catalog (Free · Free Credits · Paid Spot · Enterprise)
//! plus 1-click Google Colab / Kaggle Ollama+Tailscale bridge `.ipynb` generator.

use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuProviderTier {
    Free,
    FreeCredits,
    PaidSpot,
    PaidEnterprise,
}

impl GpuProviderTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::FreeCredits => "Free Credits",
            Self::PaidSpot => "Paid Spot",
            Self::PaidEnterprise => "Enterprise",
        }
    }

    pub fn next_filter(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::Free),
            Some(Self::Free) => Some(Self::FreeCredits),
            Some(Self::FreeCredits) => Some(Self::PaidSpot),
            Some(Self::PaidSpot) => Some(Self::PaidEnterprise),
            Some(Self::PaidEnterprise) => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GpuProviderSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: GpuProviderTier,
    pub gpu_summary: &'static str,
    pub connect_flow: &'static str,
    pub launch_url: &'static str,
    pub generates_notebook: bool,
}

/// 10 curated GPU & Notebook providers for 1-click burst inference, builds, and media generation.
pub const GPU_PROVIDER_CATALOG: &[GpuProviderSpec] = &[
    GpuProviderSpec {
        id: "google-colab",
        name: "Google Colab",
        tier: GpuProviderTier::Free,
        gpu_summary: "Free T4 / L4 (Pro: A100) · Zero card needed",
        connect_flow: "Export 1-click `quel-gpu-bridge.ipynb` -> ▶ Run -> Ollama + Tailscale",
        launch_url: "https://colab.research.google.com/#create=true",
        generates_notebook: true,
    },
    GpuProviderSpec {
        id: "kaggle",
        name: "Kaggle Notebooks",
        tier: GpuProviderTier::Free,
        gpu_summary: "~30 hrs/wk free T4×2 or P100",
        connect_flow: "Export `quel-gpu-bridge.ipynb` -> Upload & Run -> Tunnel to Quel",
        launch_url: "https://www.kaggle.com/code",
        generates_notebook: true,
    },
    GpuProviderSpec {
        id: "hf-zerogpu",
        name: "Hugging Face Spaces / ZeroGPU",
        tier: GpuProviderTier::Free,
        gpu_summary: "Dynamic shared NVIDIA H200 / A100 slices on demand",
        connect_flow: "Browser token (`hf_...`) -> HTTPS endpoints (0 MiB local)",
        launch_url: "https://huggingface.co/settings/tokens/new?preset=inference&displayName=quel-dev-studio",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "lightning-ai",
        name: "Lightning AI Studios",
        tier: GpuProviderTier::Free,
        gpu_summary: "Monthly free compute credits · Persistent T4 / L4 / A10G Studio",
        connect_flow: "Browser login / `lightning` CLI -> Direct SSH or Tailscale",
        launch_url: "https://lightning.ai/sign-in",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "modal",
        name: "Modal Serverless GPU",
        tier: GpuProviderTier::FreeCredits,
        gpu_summary: "$30/mo free credits · Scale-to-zero T4 / L4 / A100 / H100",
        connect_flow: "`modal token new` 1-click browser auth -> Remote vLLM/Python jobs",
        launch_url: "https://modal.com/settings/tokens",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "paperspace-gradient",
        name: "Paperspace / DO Gradient",
        tier: GpuProviderTier::FreeCredits,
        gpu_summary: "Free notebooks + DigitalOcean GPU Droplets (A100 / H100)",
        connect_flow: "DO browser login -> Auto-upload `quel_ed25519` key",
        launch_url: "https://console.paperspace.com/",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "runpod",
        name: "RunPod",
        tier: GpuProviderTier::PaidSpot,
        gpu_summary: "Per-sec RTX 4090 (~$0.34/hr), Secure H100 / B200",
        connect_flow: "API key deep-link -> Auto-upload `quel_ed25519` + Pod SSH",
        launch_url: "https://www.runpod.io/console/user/settings",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "vast-ai",
        name: "Vast.ai",
        tier: GpuProviderTier::PaidSpot,
        gpu_summary: "Decentralized RTX 3090 / 4090 (<$0.30/hr), A100",
        connect_flow: "API key deep-link -> Auto-inject `quel_ed25519` on Secure Cloud",
        launch_url: "https://cloud.vast.ai/account/",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "lambda-labs",
        name: "Lambda Labs",
        tier: GpuProviderTier::PaidEnterprise,
        gpu_summary: "Clean bare-metal & VM A100 / H100 / B200 (Lambda Stack)",
        connect_flow: "API key deep-link -> Auto-inject `quel_ed25519` + Ollama tunnel",
        launch_url: "https://cloud.lambdalabs.com/api-keys",
        generates_notebook: false,
    },
    GpuProviderSpec {
        id: "salad-cloud",
        name: "SaladCloud",
        tier: GpuProviderTier::PaidSpot,
        gpu_summary: "Ultra-cheap distributed GPUs (~$0.015–$0.05/hr) for inference",
        connect_flow: "API key deep-link -> HTTPS batch inference & media endpoints",
        launch_url: "https://portal.salad.com/",
        generates_notebook: false,
    },
];

pub fn filter_gpu_providers(tier: Option<GpuProviderTier>) -> Vec<&'static GpuProviderSpec> {
    GPU_PROVIDER_CATALOG
        .iter()
        .filter(|g| tier.is_none_or(|t| g.tier == t))
        .collect()
}

pub fn find_gpu_provider(id: &str) -> Option<&'static GpuProviderSpec> {
    GPU_PROVIDER_CATALOG
        .iter()
        .find(|g| g.id.eq_ignore_ascii_case(id.trim()))
}

/// Generate a valid 1-click `.ipynb` notebook for Google Colab / Kaggle that installs Ollama,
/// pulls a coding model (`qwen2.5-coder:7b`), and exposes it via Cloudflare Quick Tunnel
/// (zero account required) or Tailscale so Quel connects immediately.
pub fn generate_colab_gpu_bridge_notebook(model: &str) -> String {
    let model = if model.trim().is_empty() {
        "qwen2.5-coder:7b"
    } else {
        model.trim()
    };
    let nb = json!({
        "nbformat": 4,
        "nbformat_minor": 5,
        "metadata": {
            "kernelspec": { "display_name": "Python 3", "language": "python", "name": "python3" },
            "accelerator": "GPU"
        },
        "cells": [
            {
                "cell_type": "markdown",
                "metadata": {},
                "source": [
                    "# Quel 1-Click GPU Bridge (Ollama + Tunnel)\n",
                    "Press **Runtime -> Run all** (▶). Copy the printed `https://...trycloudflare.com` URL into Quel (`/connect` -> GPU) to run fast GPU models with 0 local VRAM."
                ]
            },
            {
                "cell_type": "code",
                "execution_count": null,
                "metadata": {},
                "outputs": [],
                "source": [
                    "!curl -fsSL https://ollama.com/install.sh | sh\n",
                    "!curl -fsSL https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64 -o /usr/local/bin/cloudflared && chmod +x /usr/local/bin/cloudflared\n",
                    "import subprocess, time, re\n",
                    "subprocess.Popen(['ollama', 'serve'])\n",
                    "time.sleep(3)\n",
                    format!("subprocess.run(['ollama', 'pull', '{model}'], check=True)\n"),
                    "proc = subprocess.Popen(['cloudflared', 'tunnel', '--url', 'http://127.0.0.1:11434'], stderr=subprocess.PIPE, text=True)\n",
                    "for line in proc.stderr:\n",
                    "    m = re.search(r'https://[a-z0-9-]+\\.trycloudflare\\.com', line)\n",
                    "    if m:\n",
                    "        print('QUEL_OLLAMA_URL=' + m.group(0), flush=True)\n"
                ]
            }
        ]
    });
    serde_json::to_string_pretty(&nb).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_catalog_has_ten_providers_across_tiers() {
        assert_eq!(GPU_PROVIDER_CATALOG.len(), 10);
        assert_eq!(filter_gpu_providers(Some(GpuProviderTier::Free)).len(), 4);
        assert!(find_gpu_provider("google-colab").is_some());
        assert!(find_gpu_provider("runpod").is_some());
    }

    #[test]
    fn colab_notebook_is_valid_ipynb_json() {
        let raw = generate_colab_gpu_bridge_notebook("qwen2.5-coder:7b");
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["nbformat"], 4);
        assert!(raw.contains("qwen2.5-coder:7b"));
        assert!(raw.contains("QUEL_OLLAMA_URL="));
    }
}
