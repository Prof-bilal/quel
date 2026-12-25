use crate::exec::{BackendError, ExecOutput, ExecPolicy, ExecRequest, ExecutionBackend};
use crate::runtime::find_in_path;
use crate::security::{WardenError, WardenPolicySpec, WardenRunner};
use async_trait::async_trait;
use quel_mux::HeavyCmdSemaphore;
use tokio_util::sync::CancellationToken;

/// Translate an `ExecPolicy` into the per-run Warden policy without dropping
/// read-only/run_shell/mask restrictions or truncating `timeout_secs`.
fn build_warden_policy(command: &[String], policy: &ExecPolicy) -> WardenPolicySpec {
    let mut spec = WardenPolicySpec::for_worktree(command.to_vec(), policy.worktree.clone());
    for p in &policy.read_only_paths {
        if !spec.read_paths.contains(p) {
            spec.read_paths.push(p.clone());
        }
    }
    spec.write_paths = policy.write_paths.clone();
    spec.mask_paths = policy.mask_paths.clone();
    spec.mask_secrets = policy.mask_secrets;
    spec.run_shell = policy.run_shell;
    spec.allow_hosts = policy.allow_hosts.clone();
    spec.allow_env = policy.allow_env.clone();
    spec.memory_mb = policy.memory_mb;
    spec.timeout_s = policy.timeout_secs.min(u32::MAX as u64) as u32;
    spec
}

/// Local fail-closed execution backend wrapping `WardenRunner` + `HeavyCmdSemaphore(4)`.
pub struct WardenLocal {
    warden: WardenRunner,
    heavy_sem: HeavyCmdSemaphore,
}

impl WardenLocal {
    pub fn new(warden: WardenRunner, heavy_slots: usize) -> Self {
        Self {
            warden,
            heavy_sem: HeavyCmdSemaphore::new(heavy_slots),
        }
    }

    pub fn default_local() -> Self {
        Self::new(WardenRunner::default_runner(), 4)
    }

    pub fn heavy_semaphore(&self) -> &HeavyCmdSemaphore {
        &self.heavy_sem
    }

    /// Execute a command with immediate `CancellationToken` support, ensuring any acquired
    /// `HeavyCmdSemaphore` permit is dropped and released immediately upon cancellation.
    pub async fn execute_cancellable(
        &self,
        req: ExecRequest,
        cancel: CancellationToken,
    ) -> Result<ExecOutput, BackendError> {
        let mut req = req;
        req.command = wrap_heavy_command_for_priority(req.command);
        let cmd_str = req.command.join(" ");
        let _permit = if req.heavy_burst || HeavyCmdSemaphore::is_heavy_command(&cmd_str) {
            match self
                .heavy_sem
                .acquire_cancellable(&cancel)
                .await
                .map_err(|e| BackendError::ExecFailed(e.to_string()))?
            {
                Some(p) => Some(p),
                None => return Err(BackendError::ExecFailed("cancelled".into())),
            }
        } else {
            None
        };

        let spec = build_warden_policy(&req.command, &req.policy);

        let res = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(BackendError::ExecFailed("cancelled".into()));
            }
            out = self.warden.run_sandboxed(&req.run_id, &spec) => out.map_err(map_warden_err)?,
        };

        Ok(ExecOutput {
            exit_code: res.exit_code,
            stdout: crate::context::redact_secrets(&res.stdout),
            stderr: crate::context::redact_secrets(&res.stderr),
            duration: res.duration,
            backend_id: self.id(),
        })
    }
}

/// Wrap heavy build/test commands with `nice -n 10` and `ionice -c 3` when available so the
/// desktop compositor and Quel TUI stay responsive on low-memory laptops.
fn wrap_heavy_command_for_priority(command: Vec<String>) -> Vec<String> {
    let cmd_str = command.join(" ");
    if !HeavyCmdSemaphore::is_heavy_command(&cmd_str) {
        return command;
    }
    let first = command.first().map(|s| s.as_str()).unwrap_or_default();
    if matches!(first, "nice" | "ionice") {
        return command;
    }
    let mut out = command;
    if find_in_path("ionice").is_some() {
        out.splice(
            0..0,
            ["ionice".to_string(), "-c".to_string(), "3".to_string()],
        );
    }
    if find_in_path("nice").is_some() {
        out.splice(
            0..0,
            ["nice".to_string(), "-n".to_string(), "10".to_string()],
        );
    }
    out
}

#[async_trait]
impl ExecutionBackend for WardenLocal {
    fn id(&self) -> &'static str {
        "warden-local"
    }

    async fn preflight(&self) -> Result<(), BackendError> {
        self.warden.preflight().await.map_err(map_warden_err)
    }

    async fn execute(&self, req: ExecRequest) -> Result<ExecOutput, BackendError> {
        let mut req = req;
        req.command = wrap_heavy_command_for_priority(req.command);
        let cmd_str = req.command.join(" ");
        let _permit = if req.heavy_burst || HeavyCmdSemaphore::is_heavy_command(&cmd_str) {
            Some(
                self.heavy_sem
                    .acquire()
                    .await
                    .map_err(|e| BackendError::ExecFailed(e.to_string()))?,
            )
        } else {
            None
        };

        let spec = build_warden_policy(&req.command, &req.policy);

        let res = self
            .warden
            .run_sandboxed(&req.run_id, &spec)
            .await
            .map_err(map_warden_err)?;

        Ok(ExecOutput {
            exit_code: res.exit_code,
            stdout: crate::context::redact_secrets(&res.stdout),
            stderr: crate::context::redact_secrets(&res.stderr),
            duration: res.duration,
            backend_id: self.id(),
        })
    }

    async fn shutdown(&self) -> Result<(), BackendError> {
        Ok(())
    }
}

fn map_warden_err(e: WardenError) -> BackendError {
    match e {
        WardenError::SandboxUnavailable(m) => BackendError::SandboxUnavailable(m),
        WardenError::SensitiveFileInWorktree(m) => BackendError::SandboxUnavailable(m),
        WardenError::PolicyError(m) | WardenError::ExecFailed(m) => BackendError::ExecFailed(m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn policy() -> ExecPolicy {
        ExecPolicy {
            worktree: PathBuf::from("/tmp/wt"),
            read_only_paths: vec![PathBuf::from("/tmp/wt")],
            write_paths: Vec::new(),
            mask_paths: vec![PathBuf::from("/tmp/wt/.env")],
            mask_secrets: false,
            run_shell: false,
            allow_hosts: Vec::new(),
            allow_env: vec!["PATH".into()],
            memory_mb: 128,
            timeout_secs: u64::MAX,
        }
    }

    #[test]
    fn exec_policy_preserves_read_only_and_clamps_timeout() {
        let policy = policy();
        let spec = build_warden_policy(&["/bin/true".into()], &policy);
        assert!(
            spec.write_paths.is_empty(),
            "read-only write_paths were dropped: {:?}",
            spec.write_paths
        );
        assert!(!spec.run_shell);
        assert!(!spec.mask_secrets);
        assert_eq!(spec.mask_paths, policy.mask_paths);
        assert_eq!(spec.timeout_s, u32::MAX);
        assert_eq!(spec.allow_env, policy.allow_env);
        assert_eq!(spec.memory_mb, policy.memory_mb);
    }

    #[test]
    fn exec_policy_preserves_write_paths_and_shell_opt_in() {
        let mut policy = ExecPolicy::for_worktree(PathBuf::from("/tmp/wt"));
        policy.write_paths.push(PathBuf::from("/tmp/out"));
        policy.mask_paths.push(PathBuf::from("/tmp/wt/.env.local"));
        policy.timeout_secs = (u32::MAX as u64) + 99;
        let spec = build_warden_policy(&["/bin/true".into()], &policy);
        assert_eq!(
            spec.write_paths,
            vec![PathBuf::from("/tmp/wt"), PathBuf::from("/tmp/out")]
        );
        assert!(spec.run_shell);
        assert!(spec.mask_secrets);
        assert_eq!(spec.mask_paths, policy.mask_paths);
        assert_eq!(spec.timeout_s, u32::MAX);
    }
}
