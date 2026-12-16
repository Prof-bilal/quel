use crate::exec::{BackendError, ExecOutput, ExecRequest, ExecutionBackend};
use async_trait::async_trait;
use std::time::Instant;
use tokio::process::Command;

/// Fail-closed remote execution backend over Tailscale / SSH ("Quel Box").
/// Runs `warden doctor` on the remote host before executing; never runs unsandboxed remotely.
#[derive(Debug, Clone)]
pub struct SshQuelBox {
    pub user_host: String, // e.g. "ubuntu@quel-oracle-box" (Tailscale MagicDNS)
    pub remote_policy_path: String,
}

impl SshQuelBox {
    pub fn new(user_host: impl Into<String>) -> Self {
        Self {
            user_host: user_host.into(),
            remote_policy_path: "/run/user/1000/quel/bot-policy.yaml".into(),
        }
    }

    /// Generate a safe git-bundle sync command (only tracked commits, never untracked `.env*` or `~/.ssh`).
    pub fn git_bundle_sync_command(&self, bundle_path: &str, remote_dir: &str) -> String {
        format!(
            "git bundle create {bundle_path} HEAD && scp -o BatchMode=yes {bundle_path} {}:{remote_dir}/quel-sync.bundle && ssh -o BatchMode=yes {} 'mkdir -p {remote_dir} && cd {remote_dir} && (git rev-parse --is-inside-work-tree >/dev/null 2>&1 || git init) && git pull ./quel-sync.bundle HEAD'",
            self.user_host, self.user_host
        )
    }

    fn base_ssh_args(&self) -> Vec<String> {
        vec![
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "ConnectTimeout=10".into(),
            self.user_host.clone(),
        ]
    }
}

#[async_trait]
impl ExecutionBackend for SshQuelBox {
    fn id(&self) -> &'static str {
        "ssh-quel-box"
    }

    async fn preflight(&self) -> Result<(), BackendError> {
        let mut args = self.base_ssh_args();
        args.push("warden doctor".into());
        let out = Command::new("ssh")
            .args(&args)
            .output()
            .await
            .map_err(|e| BackendError::SandboxUnavailable(format!("ssh failed: {e}")))?;

        let stdout = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || !stdout.contains("Status: READY") {
            return Err(BackendError::SandboxUnavailable(format!(
                "remote Quel Box `{}` failed `warden doctor` (fail-closed)",
                self.user_host
            )));
        }
        Ok(())
    }

    async fn execute(&self, req: ExecRequest) -> Result<ExecOutput, BackendError> {
        self.preflight().await?;
        let t0 = Instant::now();
        let remote_cmd = format!(
            "warden run --policy {} -- {}",
            self.remote_policy_path,
            req.command.join(" ")
        );
        let mut args = self.base_ssh_args();
        args.push(remote_cmd);
        let out = Command::new("ssh")
            .args(&args)
            .output()
            .await
            .map_err(|e| BackendError::ExecFailed(e.to_string()))?;

        Ok(ExecOutput {
            exit_code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            duration: t0.elapsed(),
            backend_id: self.id(),
        })
    }

    async fn shutdown(&self) -> Result<(), BackendError> {
        Ok(())
    }
}
