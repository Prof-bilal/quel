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
                PathBuf::from("/bin"),
                PathBuf::from("/lib"),
                PathBuf::from("/lib64"),
                PathBuf::from("/etc/ssl/certs"),
                PathBuf::from("/etc/ca-certificates"),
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
            PathBuf::from("/bin"),
            PathBuf::from("/lib"),
            PathBuf::from("/lib64"),
            PathBuf::from("/etc/ssl/certs"),
            PathBuf::from("/etc/ca-certificates"),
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

    /// Canonicalize and deduplicate all `read_paths` and `write_paths` (preserving order) so no
    /// symlink destination, `/`, `$HOME`, or secret directory can ever be emitted to `warden`/`bwrap`.
    pub fn sanitize_mount_paths(&mut self) {
        self.read_paths = sanitize_path_list(&self.read_paths);
        self.write_paths = sanitize_path_list(&self.write_paths);
    }

    /// Render YAML compatible with `Prof-bilal/Warden` v0.1.16+ (allowlist-only).
    /// Uses JSON string quoting (a strict YAML 1.2 subset) so non-ASCII Unicode characters
    /// (e.g. `—`, `·`, emojis) are always valid YAML rather than Rust `{:?}` `\u{...}` escapes.
    pub fn to_yaml(&self) -> String {
        let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| format!("{s:?}"));
        let mut out = String::new();
        out.push_str("# Auto-generated by Quel WardenRunner (deny-by-default)\n");
        if self.command.is_empty() {
            out.push_str("command: []\n");
        } else {
            out.push_str("command:\n");
            for arg in &self.command {
                out.push_str(&format!("  - {}\n", q(arg)));
            }
        }
        out.push_str("filesystem:\n");
        if self.read_paths.is_empty() {
            out.push_str("  read: []\n");
        } else {
            out.push_str("  read:\n");
            for p in &self.read_paths {
                out.push_str(&format!("    - {}\n", q(&p.to_string_lossy())));
            }
        }
        if self.write_paths.is_empty() {
            out.push_str("  write: []\n");
        } else {
            out.push_str("  write:\n");
            for p in &self.write_paths {
                out.push_str(&format!("    - {}\n", q(&p.to_string_lossy())));
            }
        }
        out.push_str("network:\n");
        if self.allow_hosts.is_empty() {
            out.push_str("  allow: []\n");
        } else {
            out.push_str("  allow:\n");
            for h in &self.allow_hosts {
                out.push_str(&format!("    - {}\n", q(h)));
            }
        }
        out.push_str("env:\n");
        if self.allow_env.is_empty() {
            out.push_str("  allow: []\n");
        } else {
            out.push_str("  allow:\n");
            for e in &self.allow_env {
                out.push_str(&format!("    - {}\n", q(e)));
            }
        }
        out.push_str(&format!(
            "# run_shell: {}\nlimits:\n  memory_mb: {}\n  timeout_s: {}\n",
            self.run_shell, self.memory_mb, self.timeout_s
        ));
        out
    }
}

/// Top-level system mountpoints whose literal path must be preserved inside `bwrap` on merged-usr
/// / systemd-resolved distros (Arch/Omarchy: `/bin -> /usr/bin`, `/etc/resolv.conf -> /run/...`).
/// `bwrap --ro-bind /bin /bin` follows the host symlink and binds `/usr/bin` at `/bin` inside the
/// empty sandbox rootfs so `#!/bin/sh` wrapper scripts (`mise`/`npm`) and DNS resolution work.
pub fn is_preserved_system_mount(path: &Path) -> bool {
    matches!(
        path.to_str(),
        Some("/bin" | "/sbin" | "/lib" | "/lib64" | "/etc/resolv.conf")
    )
}

/// Resolve `path` to a symlink-free mount path suitable for `bwrap` / `warden`:
/// - Preserves literal top-level system mountpoints (`/bin`, `/sbin`, `/lib`, `/lib64`, `/etc/resolv.conf`)
///   when they exist on the host so `#!/bin/sh` and DNS work on merged-usr Linux.
/// - If `path.exists()`, returns `std::fs::canonicalize(path)`.
/// - If `path` does not exist yet (e.g. a per-bot write dir `<worktree>/studio/<slug>`), walks up
///   to the deepest existing ancestor, canonicalizes it, and re-appends the remaining components.
/// - Rejects `/`, `$HOME` itself, and any path containing `.ssh`, `.gnupg`, or `.aws`.
pub fn canonicalize_mount_path(path: &Path) -> Option<PathBuf> {
    if contains_forbidden_mount_component(path) {
        return None;
    }

    if is_preserved_system_mount(path) {
        return path.exists().then(|| path.to_path_buf());
    }

    let resolved = if path.exists() {
        std::fs::canonicalize(path).ok()?
    } else {
        let norm = normalize_path(path);
        let mut suffix: Vec<std::ffi::OsString> = Vec::new();
        let mut cur = norm.as_path();
        loop {
            if cur.exists() {
                let mut base = std::fs::canonicalize(cur).ok()?;
                for comp in suffix.into_iter().rev() {
                    base.push(comp);
                }
                break base;
            }
            let Some(name) = cur.file_name() else {
                break norm;
            };
            suffix.push(name.to_os_string());
            match cur.parent() {
                Some(p) => cur = p,
                None => break norm,
            }
        }
    };

    if resolved == Path::new("/") {
        return None;
    }
    if dirs::home_dir().as_deref() == Some(resolved.as_path()) {
        return None;
    }
    if contains_forbidden_mount_component(&resolved) {
        return None;
    }
    Some(resolved)
}

fn contains_forbidden_mount_component(path: &Path) -> bool {
    path.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        matches!(s.as_ref(), ".ssh" | ".gnupg" | ".aws" | ".env") || s.starts_with(".env.")
    })
}

fn sanitize_path_list(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        if let Some(clean) = canonicalize_mount_path(p)
            && !out.contains(&clean)
        {
            out.push(clean);
        }
    }
    out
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
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join("quel").join("policies"))
            .unwrap_or_else(|| std::env::temp_dir().join("quel-policies"));
        let warden_bin =
            crate::runtime::find_in_path("warden").unwrap_or_else(|| PathBuf::from("warden"));
        Self::new(warden_bin, policy_dir)
    }

    /// Fail-closed preflight: requires `warden doctor` exit 0 AND `Status: READY` on stdout or stderr.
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
        let combined = strip_ansi_escapes(&format!("{stdout}\n{stderr}"));
        if !out.status.success() || !combined.contains("Status: READY") {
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
        let mut sanitized = spec.clone();
        sanitized.sanitize_mount_paths();
        // Warden v0.1.16 uses strict `--ro-bind` (no `--ro-bind-try`); drop non-existent read paths.
        sanitized.read_paths.retain(|p| p.exists());
        // Ensure scoped bot write directories (e.g. `<worktree>/studio/<slug>`) exist before
        // bwrap attempts to bind-mount them, otherwise bwrap fails with "Can't find source path".
        for wp in &sanitized.write_paths {
            if !wp.exists() {
                let _ = std::fs::create_dir_all(wp);
            }
        }
        let policy_path = self.write_policy_file(run_id, &sanitized)?;
        let mut cmd = Command::new(&self.warden_bin);
        cmd.arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--")
            .args(&sanitized.command);
        Ok((cmd, policy_path))
    }

    /// Execute a command strictly inside Warden. Always runs preflight + worktree secret scan first.
    pub async fn run_sandboxed(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<WardenExecResult, WardenError> {
        self.preflight().await?;
        let mut sanitized = spec.clone();
        sanitized.sanitize_mount_paths();
        sanitized.read_paths.retain(|p| p.exists());
        for wp in &sanitized.write_paths {
            if !wp.exists() {
                let _ = std::fs::create_dir_all(wp);
            }
        }
        for wt in &sanitized.write_paths {
            Self::scan_worktree_for_secrets(wt)?;
        }
        if sanitized.command.is_empty() {
            return Err(WardenError::PolicyError("empty command".into()));
        }

        let policy_path = self.write_policy_file(run_id, &sanitized)?;
        struct DropCleanup(PathBuf);
        impl Drop for DropCleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let _cleanup = DropCleanup(policy_path.clone());
        let t0 = Instant::now();
        let mut cmd = Command::new(&self.warden_bin);
        cmd.arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--")
            .args(&sanitized.command)
            .kill_on_drop(true);
        if let Some(cwd) = sanitized.write_paths.first()
            && cwd.is_dir()
        {
            cmd.current_dir(cwd);
        }
        let out = cmd
            .output()
            .await
            .map_err(|e| WardenError::ExecFailed(e.to_string()))?;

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
        if matches!(
            name.as_str(),
            ".git"
                | "target"
                | "node_modules"
                | "build"
                | "dist"
                | "out"
                | "airootfs"
                | ".next"
                | ".nuxt"
                | ".svelte-kit"
                | ".turbo"
                | ".venv"
                | "venv"
                | "__pycache__"
                | ".cache"
                | ".cargo"
                | ".quel"
                | "vendor"
                | "coverage"
                | "_build"
                | "deps"
                | "Pods"
        ) {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            scan_dir_recursive(&path, depth + 1)?;
        } else if is_sensitive_filename(&name) {
            return Err(WardenError::SensitiveFileInWorktree(
                path.to_string_lossy().into_owned(),
            ));
        }
    }
    Ok(())
}

fn strip_ansi_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn is_sensitive_filename(name: &str) -> bool {
    let lower = name.to_lowercase();
    if matches!(
        lower.as_str(),
        ".env.example" | ".env.sample" | ".env.template" | ".env.dist" | ".env.defaults"
    ) || lower.ends_with(".pub")
    {
        return false;
    }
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
    fn strip_ansi_handles_colored_status_ready() {
        let raw = "\x1b[1mStatus:\x1b[0m \x1b[32mREADY\x1b[0m\n";
        assert!(strip_ansi_escapes(raw).contains("Status: READY"));
    }

    #[cfg(unix)]
    #[test]
    fn canonicalize_and_sanitize_mount_paths_resolves_symlinks_and_rejects_forbidden() {
        let base = std::env::temp_dir().join(format!("quel-mount-{}", uuid::Uuid::new_v4()));
        let real_dir = base.join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let link_dir = base.join("link");
        std::os::unix::fs::symlink(&real_dir, &link_dir).unwrap();

        let canonical_real = std::fs::canonicalize(&real_dir).unwrap();
        // Existing symlink resolves to canonical target
        assert_eq!(canonicalize_mount_path(&link_dir), Some(canonical_real.clone()));
        // Non-existent child under symlinked ancestor resolves ancestor + re-appends tail
        assert_eq!(
            canonicalize_mount_path(&link_dir.join("studio/marketing")),
            Some(canonical_real.join("studio/marketing"))
        );
        // Rejects `/`, `$HOME`, and secret dirs
        assert_eq!(canonicalize_mount_path(Path::new("/")), None);
        if let Some(h) = dirs::home_dir() {
            assert_eq!(canonicalize_mount_path(&h), None);
            assert_eq!(canonicalize_mount_path(&h.join(".ssh")), None);
            assert_eq!(canonicalize_mount_path(&h.join(".gnupg")), None);
            assert_eq!(canonicalize_mount_path(&h.join(".aws")), None);
        }

        // Deduplicates while preserving order
        let mut spec = WardenPolicySpec::for_worktree(vec!["echo".into()], link_dir.clone());
        spec.read_paths = vec![
            PathBuf::from("/"),
            link_dir.clone(),
            real_dir.clone(),
            link_dir.join(".ssh"),
        ];
        spec.write_paths = vec![link_dir.join("studio/bot"), real_dir.join("studio/bot")];
        spec.sanitize_mount_paths();
        assert_eq!(spec.read_paths, vec![canonical_real.clone()]);
        assert_eq!(spec.write_paths, vec![canonical_real.join("studio/bot")]);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn blocks_dotenv_and_ssh_keys_inside_worktree() {
        let dir = std::env::temp_dir().join(format!("quel-wt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("build/x86_64/airootfs/etc")).unwrap();
        // Build output / rootfs artifacts (e.g. DNSSEC trusted-key.key) are skipped like target/
        std::fs::write(dir.join("build/x86_64/airootfs/etc/trusted-key.key"), "PUBLIC").unwrap();
        assert!(WardenRunner::scan_worktree_for_secrets(&dir).is_ok());

        // Real secrets in the worktree are still blocked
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
            avatar: BotRole::GrowthBot.default_avatar().into(),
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
