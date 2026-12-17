use crate::models::{Bot, BotRole};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum WardenError {
    #[error("sandbox unavailable (fail-closed): {0}")]
    SandboxUnavailable(String),
    #[error("sensitive file detected inside worktree (blocked before launch): {0}")]
    SensitiveFileInWorktree(String),
    #[error("policy write error: {0}")]
    PolicyError(String),
    #[error("execution failed: {0}")]
    ExecFailed(String),
}

/// Per-run Warden sandbox policy (allowlist-only; `~/.ssh`, `~/.gnupg`, `~/.aws` never mounted).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WardenPolicySpec {
    pub command: Vec<String>,
    pub read_paths: Vec<PathBuf>,
    pub write_paths: Vec<PathBuf>,
    pub allow_hosts: Vec<String>,
    pub allow_env: Vec<String>,
    #[serde(default)]
    pub run_shell: bool,
    pub memory_mb: u32,
    pub timeout_s: u32,
}

impl WardenPolicySpec {
    pub fn for_worktree(command: Vec<String>, worktree: PathBuf) -> Self {
        Self {
            command,
            read_paths: vec![
                PathBuf::from("/usr"),
                PathBuf::from("/lib"),
                PathBuf::from("/lib64"),
                PathBuf::from("/etc/ssl/certs"),
                worktree.clone(),
            ],
            write_paths: vec![worktree],
            allow_hosts: Vec::new(), // default: total egress block
            allow_env: vec!["PATH".into(), "HOME".into(), "TERM".into()],
            run_shell: true,
            memory_mb: 1024,
            timeout_s: 300,
        }
    }

    /// Least-privilege role-based Warden policy for a specific `Bot`:
    /// - Coding / Builder (`CodingBuilder` or `edit_worktree == true` on coding/custom): read+write worktree, `run_shell` respects `bot.powers.run_shell`.
    /// - Marketing / Growth / Studio (`GrowthBot` or non-edit media role): read-only worktree, write ONLY `<worktree>/studio/<handle>`, `run_shell = false`.
    /// - Research / Analyst (`ResearchRea`): read-only worktree, write ONLY `<worktree>/docs/research/<handle>`, `run_shell = false`.
    /// - Reviewer / other non-edit roles: read-only worktree, no write paths, `run_shell = false`.
    pub fn for_bot(command: Vec<String>, bot: &Bot) -> Self {
        let worktree = PathBuf::from(&bot.worktree);
        let slug = bot
            .handle
            .trim()
            .trim_start_matches('@')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>();
        let slug = if slug.is_empty() {
            "bot".to_string()
        } else {
            slug
        };

        let read_paths = vec![
            PathBuf::from("/usr"),
            PathBuf::from("/lib"),
            PathBuf::from("/lib64"),
            PathBuf::from("/etc/ssl/certs"),
            worktree.clone(),
        ];

        let (write_paths, run_shell) = match bot.role {
            BotRole::GrowthBot => (vec![worktree.join("studio").join(&slug)], false),
            BotRole::ResearchRea => (
                vec![worktree.join("docs").join("research").join(&slug)],
                false,
            ),
            BotRole::Reviewer => (Vec::new(), false),
            BotRole::CodingBuilder => {
                if bot.powers.edit_worktree {
                    (vec![worktree], bot.powers.run_shell)
                } else {
                    (Vec::new(), false)
                }
            }
            BotRole::Custom => {
                if bot.powers.edit_worktree {
                    (vec![worktree], bot.powers.run_shell)
                } else if bot.powers.imagegen || bot.powers.videogen || bot.powers.videocreator {
                    (vec![worktree.join("studio").join(&slug)], false)
                } else {
                    (Vec::new(), false)
                }
            }
        };

        Self {
            command,
            read_paths,
            write_paths,
            allow_hosts: Vec::new(),
            allow_env: vec!["PATH".into(), "HOME".into(), "TERM".into()],
            run_shell,
            memory_mb: 1024,
            timeout_s: 300,
        }
    }

    /// Default for `require_warden`: bots that can write the worktree or run a shell must be sandboxed.
    pub fn requires_warden(&self) -> bool {
        self.run_shell || !self.write_paths.is_empty()
    }

    /// Check whether writing to `target` is permitted under this policy's `write_paths`.
    pub fn is_write_path_allowed(&self, target: &Path) -> bool {
        if self.write_paths.is_empty() {
            return false;
        }
        // Reject parent-dir traversal or sensitive filenames immediately
        for comp in target.components() {
            if matches!(comp, std::path::Component::ParentDir) {
                return false;
            }
            let s = comp.as_os_str().to_string_lossy();
            if is_sensitive_filename(&s) || s == ".ssh" || s == ".gnupg" {
                return false;
            }
        }
        let target_norm = normalize_path(target);
        self.write_paths.iter().any(|allowed| {
            let allowed_norm = normalize_path(allowed);
            target_norm == allowed_norm || target_norm.starts_with(&allowed_norm)
        })
    }

    /// Render YAML compatible with `Prof-bilal/Warden` v0.1.16+ (allowlist-only).
    pub fn to_yaml(&self) -> String {
        let mut out = String::new();
        out.push_str("# Auto-generated by Quel WardenRunner (deny-by-default)\n");
        out.push_str("command:\n");
        for arg in &self.command {
            out.push_str(&format!("  - {:?}\n", arg));
        }
        out.push_str("filesystem:\n");
        out.push_str("  read:\n");
        for p in &self.read_paths {
            out.push_str(&format!("  - {:?}\n", p.to_string_lossy()));
        }
        out.push_str("  write:\n");
        for p in &self.write_paths {
            out.push_str(&format!("  - {:?}\n", p.to_string_lossy()));
        }
        out.push_str("network:\n");
        if self.allow_hosts.is_empty() {
            out.push_str("  allow: []\n");
        } else {
            out.push_str("  allow:\n");
            for h in &self.allow_hosts {
                out.push_str(&format!("    - {:?}\n", h));
            }
        }
        out.push_str("env:\n");
        out.push_str("  allow:\n");
        for e in &self.allow_env {
            out.push_str(&format!("    - {:?}\n", e));
        }
        out.push_str(&format!(
            "shell:\n  allow: {}\nlimits:\n  memory_mb: {}\n  timeout_s: {}\n",
            self.run_shell, self.memory_mb, self.timeout_s
        ));
        out
    }
}

fn normalize_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        if !matches!(c, std::path::Component::CurDir) {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct WardenExecResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
}

/// Fail-closed external subprocess driver for `Prof-bilal/Warden` (MIT, Go binary).
/// Never falls back to unsandboxed host execution.
#[derive(Debug, Clone)]
pub struct WardenRunner {
    warden_bin: PathBuf,
    policy_dir: PathBuf,
}

impl WardenRunner {
    pub fn new(warden_bin: impl Into<PathBuf>, policy_dir: impl Into<PathBuf>) -> Self {
        Self {
            warden_bin: warden_bin.into(),
            policy_dir: policy_dir.into(),
        }
    }

    pub fn default_runner() -> Self {
        let policy_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(|d| PathBuf::from(d).join("quel").join("policies"))
            .unwrap_or_else(|| std::env::temp_dir().join("quel-policies"));
        Self::new("warden", policy_dir)
    }

    /// Fail-closed preflight: requires `warden doctor` exit 0 AND `Status: READY`.
    pub async fn preflight(&self) -> Result<(), WardenError> {
        let out = Command::new(&self.warden_bin)
            .arg("doctor")
            .output()
            .await
            .map_err(|e| {
                WardenError::SandboxUnavailable(format!(
                    "failed to invoke `{}`: {e}",
                    self.warden_bin.display()
                ))
            })?;

        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() || !stdout.contains("Status: READY") {
            return Err(WardenError::SandboxUnavailable(format!(
                "warden doctor not READY (exit {:?}): {} {}",
                out.status.code(),
                stdout.trim(),
                stderr.trim()
            )));
        }
        Ok(())
    }

    /// Belt-and-suspenders worktree secret scan before launching Warden:
    /// rejects any `.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*` inside an allowed worktree.
    pub fn scan_worktree_for_secrets(worktree: &Path) -> Result<(), WardenError> {
        if !worktree.exists() {
            return Ok(());
        }
        scan_dir_recursive(worktree, 0)
    }

    /// Write per-run `bot-policy.yaml` with `0600` permissions.
    pub fn write_policy_file(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<PathBuf, WardenError> {
        std::fs::create_dir_all(&self.policy_dir)
            .map_err(|e| WardenError::PolicyError(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.policy_dir, std::fs::Permissions::from_mode(0o700));
        }
        let path = self.policy_dir.join(format!("{run_id}.yaml"));
        std::fs::write(&path, spec.to_yaml())
            .map_err(|e| WardenError::PolicyError(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(path)
    }

    /// Build (without spawning) `warden run --policy <per-run yaml> -- <spec.command…>`.
    /// Callers should run [`Self::scan_worktree_for_secrets`] on the project worktree first.
    /// Returns the command and the policy file path (caller deletes it).
    pub fn build_run_command(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<(Command, PathBuf), WardenError> {
        if spec.command.is_empty() {
            return Err(WardenError::PolicyError("empty command".into()));
        }
        let policy_path = self.write_policy_file(run_id, spec)?;
        let mut cmd = Command::new(&self.warden_bin);
        cmd.arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--")
            .args(&spec.command);
        Ok((cmd, policy_path))
    }

    /// Execute a command strictly inside Warden. Always runs preflight + worktree secret scan first.
    pub async fn run_sandboxed(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<WardenExecResult, WardenError> {
        self.preflight().await?;
        for wt in &spec.write_paths {
            Self::scan_worktree_for_secrets(wt)?;
        }
        if spec.command.is_empty() {
            return Err(WardenError::PolicyError("empty command".into()));
        }

        let policy_path = self.write_policy_file(run_id, spec)?;
        let t0 = Instant::now();
        let out = Command::new(&self.warden_bin)
            .arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--")
            .args(&spec.command)
            .output()
            .await
            .map_err(|e| WardenError::ExecFailed(e.to_string()))?;

        let _ = std::fs::remove_file(&policy_path);
        Ok(WardenExecResult {
            exit_code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            duration: t0.elapsed(),
        })
    }
}

fn scan_dir_recursive(dir: &Path, depth: usize) -> Result<(), WardenError> {
    if depth > 6 {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" || name == "target" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            scan_dir_recursive(&path, depth + 1)?;
        } else if is_sensitive_filename(&name) {
            return Err(WardenError::SensitiveFileInWorktree(
                path.to_string_lossy().into_owned(),
            ));
        }
    }
    Ok(())
}

fn is_sensitive_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fails_closed_when_warden_binary_missing() {
        let runner = WardenRunner::new("/nonexistent/warden-missing", std::env::temp_dir());
        let err = runner.preflight().await.unwrap_err();
        assert!(matches!(err, WardenError::SandboxUnavailable(_)));
    }

    #[test]
    fn blocks_dotenv_and_ssh_keys_inside_worktree() {
        let dir = std::env::temp_dir().join(format!("quel-wt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".env.local"), "SECRET=123").unwrap();
        let err = WardenRunner::scan_worktree_for_secrets(&dir).unwrap_err();
        assert!(matches!(err, WardenError::SensitiveFileInWorktree(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generates_allowlist_policy_without_ssh_or_secrets() {
        let spec = WardenPolicySpec::for_worktree(
            vec!["cargo".into(), "test".into()],
            PathBuf::from("/tmp/quel-wt"),
        );
        let yaml = spec.to_yaml();
        assert!(yaml.contains("allow: []"));
        assert!(!yaml.contains(".ssh"));
        assert!(!yaml.contains("API_KEY"));
    }

    #[test]
    fn marketing_bot_has_readonly_worktree_studio_write_only_and_filtered_tools() {
        use crate::context::build_role_boundary_prompt;
        use crate::runtime::{
            ToolGuardDecision, filter_tool_manifest_for_bot, guard_tool_call_for_bot,
        };

        let mkt = Bot {
            name: "Marketing".into(),
            handle: "@marketing".into(),
            role: BotRole::GrowthBot,
            pool: crate::models::PoolState::Hot,
            runtime: "gemini".into(),
            provider: "gemini".into(),
            model: "gemini-2.5-pro".into(),
            effort: "high".into(),
            worktree: "/tmp/my-app".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own launch assets".into(),
            powers: BotRole::GrowthBot.default_powers(),
        };

        let spec = WardenPolicySpec::for_bot(vec!["gemini".into()], &mkt);
        assert!(spec.read_paths.contains(&PathBuf::from("/tmp/my-app")));
        assert_eq!(
            spec.write_paths,
            vec![PathBuf::from("/tmp/my-app/studio/marketing")]
        );
        assert!(!spec.run_shell);
        assert!(!spec.is_write_path_allowed(Path::new("/tmp/my-app/src/main.rs")));
        assert!(!spec.is_write_path_allowed(Path::new("/tmp/my-app/Cargo.toml")));
        assert!(spec.is_write_path_allowed(Path::new("/tmp/my-app/studio/marketing/hero.png")));

        let manifest: Vec<&str> = filter_tool_manifest_for_bot(&mkt)
            .into_iter()
            .map(|t| t.name)
            .collect();
        assert!(!manifest.contains(&"edit_file"));
        assert!(!manifest.contains(&"write_code"));
        assert!(!manifest.contains(&"apply_patch"));
        assert!(!manifest.contains(&"run_shell"));
        assert!(!manifest.contains(&"bash"));
        assert!(manifest.contains(&"read_file"));
        assert!(manifest.contains(&"imagegen"));

        assert!(matches!(
            guard_tool_call_for_bot(&mkt, "edit_file", Some(Path::new("/tmp/my-app/src/lib.rs"))),
            ToolGuardDecision::PermissionDenied { .. }
        ));
        assert!(matches!(
            guard_tool_call_for_bot(&mkt, "run_shell", None),
            ToolGuardDecision::PermissionDenied { .. }
        ));

        let boundary = build_role_boundary_prompt(&mkt);
        assert!(boundary.contains("/tmp/my-app/studio/marketing"));
        assert!(boundary.contains("Shell Execution (run_shell): DISABLED"));
    }
}
