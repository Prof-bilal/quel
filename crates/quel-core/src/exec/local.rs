use crate::exec::{BackendError, ExecOutput, ExecRequest, ExecutionBackend};
use crate::security::{WardenError, WardenPolicySpec, WardenRunner};
use async_trait::async_trait;
use quel_mux::HeavyCmdSemaphore;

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

        let mut spec = WardenPolicySpec::for_worktree(req.command, req.policy.worktree);
        spec.read_paths = req.policy.read_only_paths;
        spec.allow_hosts = req.policy.allow_hosts;
        spec.allow_env = req.policy.allow_env;
        spec.memory_mb = req.policy.memory_mb;
        spec.timeout_s = req.policy.timeout_secs as u32;

        let res = self
            .warden
            .run_sandboxed(&req.run_id, &spec)
            .await
            .map_err(map_warden_err)?;

        Ok(ExecOutput {
            exit_code: res.exit_code,
            stdout: res.stdout,
            stderr: res.stderr,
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
