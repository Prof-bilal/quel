use crate::studio::backend::{
    LicenseClass, MediaBackend, MediaBackendError, MediaKind, MediaOutput, MediaRequest,
    StudioModelEntry, StudioTier,
};
use async_trait::async_trait;

pub const COLAB_STUDIO_CATALOG: &[StudioModelEntry] = &[
    StudioModelEntry {
        id: "black-forest-labs/FLUX.2-klein-4B",
        provider: "colab-cli",
        kind: MediaKind::CharacterConsistentImage,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0",
        quota_note: "Free Colab T4 · multi-reference character consistency",
    },
    StudioModelEntry {
        id: "Tongyi-MAI/Z-Image-Turbo",
        provider: "colab-cli",
        kind: MediaKind::Image,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0",
        quota_note: "Free Colab T4 · fast photorealistic imagegen",
    },
    StudioModelEntry {
        id: "Wan-AI/Wan2.1-T2V-1.3B",
        provider: "colab-cli",
        kind: MediaKind::Video,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0",
        quota_note: "Free Colab T4 · text-to-video",
    },
    StudioModelEntry {
        id: "Wan-AI/Wan2.2-TI2V-5B",
        provider: "colab-cli",
        kind: MediaKind::Video,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0",
        quota_note: "Colab L4 · text+image-to-video",
    },
    StudioModelEntry {
        id: "MuseTalk-1.5",
        provider: "colab-cli",
        kind: MediaKind::AvatarLipSync,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "MIT",
        quota_note: "Free Colab T4 · 30fps+ real-time lip-sync",
    },
    StudioModelEntry {
        id: "LatentSync-1.5",
        provider: "colab-cli",
        kind: MediaKind::AvatarLipSync,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0/OpenRAIL++",
        quota_note: "Free Colab T4 · diffusion avatar lip-sync",
    },
    StudioModelEntry {
        id: "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
        provider: "colab-cli",
        kind: MediaKind::VoiceoverTts,
        tier: StudioTier::FreeTier,
        license: LicenseClass::CommercialSafe,
        license_spdx: "Apache-2.0",
        quota_note: "Free Colab T4 · 3s voice cloning",
    },
    StudioModelEntry {
        id: "Lightricks/LTX-2.5",
        provider: "colab-cli",
        kind: MediaKind::Video,
        tier: StudioTier::FreeTier,
        license: LicenseClass::ConditionalCommercial,
        license_spdx: "LTX-Community-Conditional",
        quota_note: "Gated behind explicit ConditionalCommercial opt-in",
    },
];

#[derive(Default)]
pub struct ColabCliStudioBackend;

impl ColabCliStudioBackend {
    pub fn default_model_for_kind(kind: MediaKind) -> &'static str {
        match kind {
            MediaKind::CharacterConsistentImage => "black-forest-labs/FLUX.2-klein-4B",
            MediaKind::Image => "Tongyi-MAI/Z-Image-Turbo",
            MediaKind::Video => "Wan-AI/Wan2.1-T2V-1.3B",
            MediaKind::AvatarLipSync => "MuseTalk-1.5",
            MediaKind::VoiceoverTts => "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice",
            MediaKind::Captions => "openai/whisper-large-v3-turbo",
        }
    }
}

#[async_trait]
impl MediaBackend for ColabCliStudioBackend {
    fn name(&self) -> &'static str {
        "colab-cli"
    }

    fn tier(&self) -> StudioTier {
        StudioTier::FreeTier
    }

    fn supported_kinds(&self) -> &'static [MediaKind] {
        &[
            MediaKind::Image,
            MediaKind::CharacterConsistentImage,
            MediaKind::Video,
            MediaKind::AvatarLipSync,
            MediaKind::VoiceoverTts,
        ]
    }

    fn catalog(&self) -> &'static [StudioModelEntry] {
        COLAB_STUDIO_CATALOG
    }

    async fn generate(&self, req: &MediaRequest) -> Result<MediaOutput, MediaBackendError> {
        if !self.supported_kinds().contains(&req.kind) {
            return Err(MediaBackendError::UnsupportedCapability {
                provider: self.name().into(),
                kind: req.kind,
            });
        }
        let Some(bin) = crate::runtime::find_in_path("colab") else {
            return Err(MediaBackendError::AuthMissing {
                provider: self.name().into(),
                hint: "Install `google-colab-cli` & run `colab login` in `/connect`".into(),
            });
        };
        let model = req
            .model
            .clone()
            .unwrap_or_else(|| Self::default_model_for_kind(req.kind).to_string());

        let out = tokio::process::Command::new(bin)
            .args([
                "run",
                "--model",
                &model,
                "--prompt",
                &req.prompt,
                "--output",
                &req.output_path.to_string_lossy(),
            ])
            .output()
            .await
            .map_err(|e| MediaBackendError::ProviderFailure(e.to_string()))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if stderr.contains("429") || stderr.contains("quota") || stderr.contains("GPU limit") {
                return Err(MediaBackendError::QuotaExhausted {
                    provider: self.name().into(),
                    status: 429,
                    detail: stderr.trim().to_string(),
                });
            }
            return Err(MediaBackendError::ProviderFailure(stderr.trim().to_string()));
        }

        Ok(MediaOutput {
            path: req.output_path.clone(),
            provider: self.name().into(),
            model,
            tier: StudioTier::FreeTier,
            license: LicenseClass::CommercialSafe,
            est_cost_usd: 0.0,
            notes: "Generated at $0 via BYO Colab CLI GPU".into(),
        })
    }
}
