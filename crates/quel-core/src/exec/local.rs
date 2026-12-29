use crate::exec::{BackendError, ExecOutput, ExecPolicy, ExecRequest, ExecutionBackend};
use crate::runtime::exec_gate::{HeavyExecCancelled, HeavyExecGate};
use crate::runtime::find_in_path;
use crate::security::{WardenError, WardenPolicySpec, WardenRunner};
use async_trait::async_trait;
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

/// Local fail-closed execution backend wrapping `WardenRunner` + `HeavyExecGate` (default 1 slot).
pub struct WardenLocal {
    warden: WardenRunner,
    heavy_gate: HeavyExecGate,
}

impl WardenLocal {
    pub fn new(warden: WardenRunner, heavy_slots: usize) -> Self {
        Self {
            warden,
            heavy_gate: HeavyExecGate::new(heavy_slots),
        }
    }

    pub fn default_local() -> Self {
        Self {
            warden: WardenRunner::default_runner(),
            heavy_gate: crate::runtime::exec_gate::global_heavy_exec_gate().clone(),
        }
    }

    pub fn heavy_gate(&self) -> &HeavyExecGate {
        &self.heavy_gate
    }

    async fn acquire_heavy_slot(
        &self,
        cmd_str: &str,
        heavy_burst: bool,
        cancel: &CancellationToken,
    ) -> Result<Option<crate::runtime::exec_gate::HeavyExecPermit>, BackendError> {
        let classified = HeavyExecGate::is_heavy_command(cmd_str);
        if !classified && !heavy_burst {
            return Ok(None);
        }
        // `heavy_burst` jobs that the classifier misses still take the global slot.
        let acquire_cmd = if classified {
            cmd_str
        } else {
            "cargo build --release"
        };
        self.heavy_gate
            .acquire_for_command("local-exec", acquire_cmd, cancel, |_| {})
            .await
            .map_err(|HeavyExecCancelled| BackendError::ExecFailed("cancelled".into()))
    }

    /// Execute a command with immediate `CancellationToken` support, ensuring any acquired
    /// heavy-exec permit is dropped and released immediately upon cancellation.
    pub async fn execute_cancellable(
        &self,
        req: ExecRequest,
        cancel: CancellationToken,
    ) -> Result<ExecOutput, BackendError> {
        let mut req = req;
        req.command = wrap_heavy_command_for_priority(req.command);
        let cmd_str = req.command.join(" ");
        let _permit = self
            .acquire_heavy_slot(&cmd_str, req.heavy_burst, &cancel)
            .await?;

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
            stdout: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&res.stdout),
                crate::context::MAX_CAPTURED_OUTPUT_BYTES,
            ),
            stderr: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&res.stderr),
                crate::context::MAX_CAPTURED_OUTPUT_BYTES,
            ),
            duration: res.duration,
            backend_id: self.id(),
        })
    }
}

/// Wrap heavy build/test commands with `nice -n 10` and `ionice -c 3` when available so the
/// desktop compositor and Quel TUI stay responsive on low-memory laptops.
fn wrap_heavy_command_for_priority(command: Vec<String>) -> Vec<String> {
    let cmd_str = command.join(" ");
    if !HeavyExecGate::is_heavy_command(&cmd_str) {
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
        let cancel = CancellationToken::new();
        let _permit = self
            .acquire_heavy_slot(&cmd_str, req.heavy_burst, &cancel)
            .await?;

        let spec = build_warden_policy(&req.command, &req.policy);

        let res = self
            .warden
            .run_sandboxed(&req.run_id, &spec)
            .await
            .map_err(map_warden_err)?;

        Ok(ExecOutput {
            exit_code: res.exit_code,
            stdout: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&res.stdout),
                crate::context::MAX_CAPTURED_OUTPUT_BYTES,
            ),
            stderr: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&res.stderr),
                crate::context::MAX_CAPTURED_OUTPUT_BYTES,
            ),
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
