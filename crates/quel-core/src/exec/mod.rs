pub mod box_init;
pub mod gpu_providers;
pub mod local;
pub mod offload;
pub mod ssh_box;
pub mod ssh_config;
pub mod vps_providers;

/// POSIX-safe single-quote escaping for shell arguments (`'foo'\''bar'`).
pub fn posix_single_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

fn default_mask_secrets() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecPolicy {
    pub worktree: PathBuf,
    pub read_only_paths: Vec<PathBuf>,
    #[serde(default)]
    pub write_paths: Vec<PathBuf>,
    #[serde(default)]
    pub mask_paths: Vec<PathBuf>,
    #[serde(default = "default_mask_secrets")]
    pub mask_secrets: bool,
    #[serde(default)]
    pub run_shell: bool,
    pub allow_hosts: Vec<String>, // empty => total egress block
    pub allow_env: Vec<String>,   // never includes secrets
    pub memory_mb: u32,
    pub timeout_secs: u64,
}

impl ExecPolicy {
    pub fn for_worktree(worktree: PathBuf) -> Self {
        let write_paths = vec![worktree.clone()];
        Self {
            worktree,
            read_only_paths: vec![
                PathBuf::from("/usr"),
                PathBuf::from("/bin"),
                PathBuf::from("/lib"),
                PathBuf::from("/lib64"),
                PathBuf::from("/etc/ssl/certs"),
                PathBuf::from("/etc/ca-certificates"),
            ],
            write_paths,
            mask_paths: Vec::new(),
            mask_secrets: true,
            run_shell: true,
            allow_hosts: Vec::new(),
            allow_env: vec!["PATH".into(), "HOME".into(), "TERM".into()],
            memory_mb: 1024,
            timeout_secs: 3600,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExecRequest {
    pub run_id: String,
    pub command: Vec<String>,
    pub policy: ExecPolicy,
    pub requires_gpu: bool,
    pub heavy_burst: bool,
}

#[derive(Debug, Clone)]
pub struct ExecOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
    pub backend_id: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    #[error("sandbox unavailable (fail-closed): {0}")]
    SandboxUnavailable(String),
    #[error("auth required (BYO user action): {0}")]
    AuthRequired(String),
    #[error("quota/concurrency exhausted: {0}")]
    QuotaExhausted(String),
    #[error("timeout after {0:?}")]
    Timeout(Duration),
    #[error("execution failed: {0}")]
    ExecFailed(String),
}

#[async_trait]
pub trait ExecutionBackend: Send + Sync {
    fn id(&self) -> &'static str;
    async fn preflight(&self) -> Result<(), BackendError>;
    async fn execute(&self, req: ExecRequest) -> Result<ExecOutput, BackendError>;
    async fn shutdown(&self) -> Result<(), BackendError>;
}

pub use box_init::{QuelBoxSpec, generate_oracle_cloud_init, generate_ssh_bootstrap_cmd};
pub use gpu_providers::{
    GPU_PROVIDER_CATALOG, GpuProviderSpec, GpuProviderTier, filter_gpu_providers,
    find_gpu_provider, generate_colab_gpu_bridge_notebook,
};
pub use local::WardenLocal;
pub use offload::{OffloadPolicy, PlacementDecision, PlacementRequest, route_placement};
pub use ssh_box::SshQuelBox;
pub use ssh_config::{
    SshConfigHost, build_ollama_port_forward_args, default_quel_ssh_key_path,
    detect_installed_cloud_clis, discover_ssh_config_hosts, ensure_quel_ssh_key,
    ensure_quel_ssh_key_at, generate_quel_pair_command, parse_ssh_config_str,
};
pub use vps_providers::{
    VPS_PROVIDER_CATALOG, VpsConnectPath, VpsProviderCategory, VpsProviderSpec,
    filter_vps_providers, find_vps_provider,
};
