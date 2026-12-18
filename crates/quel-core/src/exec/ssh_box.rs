use crate::exec::{BackendError, ExecOutput, ExecRequest, ExecutionBackend, posix_single_quote};
use crate::security::{WardenPolicySpec, strip_ansi_escapes};
use async_trait::async_trait;
use std::process::Stdio;
use std::time::Instant;
use tokio::io::AsyncWriteExt;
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
    /// Every path and host argument is POSIX single-quoted to prevent shell injection.
    pub fn git_bundle_sync_command(&self, bundle_path: &str, remote_dir: &str) -> String {
        let q_bundle = posix_single_quote(bundle_path);
        let q_host = posix_single_quote(&self.user_host);
        let q_rdir = posix_single_quote(remote_dir);
        let scp_target = posix_single_quote(&format!("{}:{}/quel-sync.bundle", self.user_host, remote_dir));
        let inner = format!(
            "mkdir -p {q_rdir} && cd {q_rdir} && (git rev-parse --is-inside-work-tree >/dev/null 2>&1 || git init) && git pull ./quel-sync.bundle HEAD"
        );
        let q_inner = posix_single_quote(&inner);
        format!(
            "git bundle create {q_bundle} HEAD && scp -o BatchMode=yes {q_bundle} {scp_target} && ssh -o BatchMode=yes {q_host} {q_inner}"
        )
    }

    /// Build the remote `warden run` shell command with every user argument POSIX single-quoted,
    /// reading the per-run policy YAML from stdin into a private temp file cleaned up on exit.
    pub fn build_remote_exec_command(command: &[String]) -> String {
        let quoted_args = command
            .iter()
            .map(|a| posix_single_quote(a))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "POL=$(mktemp /tmp/quel-policy-XXXXXX.yaml) && chmod 600 \"$POL\" && trap 'rm -f \"$POL\"' EXIT && cat > \"$POL\" && warden run --policy \"$POL\" -- {quoted_args}"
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

        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let clean = strip_ansi_escapes(&combined);
        if !out.status.success() || !clean.contains("Status: READY") {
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
        let policy_spec = WardenPolicySpec {
            command: req.command.clone(),
            read_paths: req.policy.read_only_paths.clone(),
            write_paths: vec![req.policy.worktree.clone()],
            mask_secrets: true,
            mask_paths: Vec::new(),
            allow_hosts: req.policy.allow_hosts.clone(),
            allow_env: req.policy.allow_env.clone(),
            run_shell: false,
            memory_mb: req.policy.memory_mb,
            timeout_s: req.policy.timeout_secs.min(u32::MAX as u64) as u32,
        };
        let policy_yaml = policy_spec.to_yaml();
        let remote_cmd = Self::build_remote_exec_command(&req.command);
        let mut args = self.base_ssh_args();
        args.push(remote_cmd);
        let mut child = Command::new("ssh")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| BackendError::ExecFailed(e.to_string()))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(policy_yaml.as_bytes())
                .await
                .map_err(|e| BackendError::ExecFailed(e.to_string()))?;
            let _ = stdin.shutdown().await;
        }
        let out = child
            .wait_with_output()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_box_posix_quotes_bundle_and_exec_arguments() {
        let box_cli = SshQuelBox::new("ubuntu@quel-box");
        let sync = box_cli.git_bundle_sync_command("/tmp/a;rm -rf /", "/srv/$(id)/repo");
        assert!(sync.contains("'/tmp/a;rm -rf /'"));
        assert!(sync.contains("'/srv/$(id)/repo'"));

        let exec = SshQuelBox::build_remote_exec_command(&[
            "echo".into(),
            "hello; $(whoami) 'quoted'".into(),
        ]);
        assert!(exec.contains("'echo' 'hello; $(whoami) '\\''quoted'\\'''"));
        assert!(exec.contains("mktemp /tmp/quel-policy-XXXXXX.yaml"));
    }
}
