//! Host inputs are immutable. Only a fresh per-process directory survives profile expansion
//! as writable runtime state. The trusted host user owns HOME and the launcher. A malicious
//! host process running as that user could replace mounts before Warden binds them.
use super::*;
use std::fs;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};

fn blocked(e: impl std::fmt::Display) -> WardenError {
    WardenError::SandboxUnavailable(format!("runtime isolation blocked: {e}"))
}

pub(super) fn custom_config_allowed(id: &str, path: &Path) -> bool {
    !matches!(
        id,
        "ssh"
            | "aws"
            | "gnupg"
            | "config"
            | "local"
            | "cache"
            | "quel"
            | "gcloud"
            | "docker"
            | "kube"
            | "cargo"
    ) && dirs::home_dir()
        .is_some_and(|h| path == h.join(format!(".{id}")) || path == h.join(".config").join(id))
        && (!path.exists() || (path.is_dir() && path.canonicalize().ok().as_deref() == Some(path)))
}

pub(super) struct LaunchState(tempfile::TempDir);

impl LaunchState {
    pub(super) fn new(runtime: &str) -> Result<Self, WardenError> {
        if !runtime_descriptor(runtime).is_some_and(|d| d.dispatchable) {
            return Err(blocked("unknown runtime"));
        }
        if let Some(cfg) = custom_registry::custom_agent_config(runtime)
            && cfg
                .config_dirs
                .iter()
                .any(|d| !custom_config_allowed(&cfg.id, &custom_registry::resolve_config_dir(d)))
        {
            return Err(blocked(
                "custom configuration must use the runtime's own directory",
            ));
        }
        let dir = tempfile::Builder::new()
            .prefix("quel-runtime-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")
            .map_err(blocked)?;
        let state = Self(dir);
        state.prepare(runtime).map_err(blocked)?;
        Ok(state)
    }

    pub(super) fn path(&self) -> &Path {
        self.0.path()
    }

    fn prepare(&self, runtime: &str) -> std::io::Result<()> {
        let root = self.path();
        let meta = root.symlink_metadata()?;
        if !meta.is_dir()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.mode() & 0o777 != 0o700
            || root.canonicalize()? != root
        {
            return Err(std::io::Error::other("unsafe runtime directory"));
        }
        for name in ["cache", "agent-status", "opencode", "sessions"] {
            fs::create_dir(root.join(name))?;
        }
        let Some(home) = dirs::home_dir() else {
            return Ok(());
        };
        let files: &[&str] = match runtime {
            "claude" => &[".credentials.json", "settings.json"],
            "codex" => &["auth.json", "config.toml", "AGENTS.md"],
            "qwen" => &[
                "settings.json",
                "subscription_credentials.json",
                "model-registry.json",
                "installation_id",
                "output-language.md",
                "tip_history.json",
                "extensions/extension-enablement.json",
                "extension-store/state.json",
            ],
            _ => &[],
        };
        let source = home.join(format!(".{runtime}"));
        for file in files {
            seed(&source.join(file), &root.join(file))?;
        }
        if runtime == "cline" {
            let settings = source.join("data/settings");
            if settings.try_exists()? {
                if settings.canonicalize()? != settings {
                    return Err(std::io::Error::other("unsafe settings directory"));
                }
                for item in fs::read_dir(settings)? {
                    let item = item?;
                    if item.path().extension().is_some_and(|ext| ext == "json") {
                        seed(&item.path(), &root.join("settings").join(item.file_name()))?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn configure(&self, cmd: &mut Command, runtime: &str, policy: &WardenPolicySpec) {
        cmd.env("XDG_CACHE_HOME", self.path().join("cache"))
            .env("XDG_STATE_HOME", self.path());
        match runtime {
            "opencode" => {
                cmd.env(
                    "OPENCODE_DB",
                    if policy.write_paths.is_empty() {
                        PathBuf::from(":memory:")
                    } else {
                        self.path().join("opencode/opencode.db")
                    },
                );
            }
            "claude" => {
                cmd.env("CLAUDE_CONFIG_DIR", self.path());
            }
            "codex" => {
                cmd.env("CODEX_HOME", self.path());
            }
            "qwen" => {
                cmd.env("QWEN_HOME", self.path());
            }
            "devin" => {
                cmd.env("DEVIN_SESSIONS_DIR", self.path().join("sessions"));
            }
            _ => {}
        }
        if policy.run_shell {
            apply_build_gate_to_command(cmd);
        }
    }

    pub(super) fn finish(
        &self,
        sandbox: &CliSandbox,
        spec: &mut WardenPolicySpec,
        runtime: &str,
    ) -> Result<(), WardenError> {
        sandbox.verify_workspace()?;
        let original = &sandbox.policy;
        let workspace = sandbox.worktree.canonicalize().map_err(blocked)?;
        // Warden binds by path. Never reinterpret a swapped worktree symlink as a new root.
        if workspace != sandbox.worktree
            || !original.read_paths.contains(&workspace)
            || self.path().starts_with(&workspace)
            || dirs::home_dir().is_some_and(|home| {
                home.starts_with(&workspace)
                    || [".config", ".local", ".cache", ".ssh", ".gnupg", ".aws"]
                        .iter()
                        .any(|rel| workspace.starts_with(home.join(rel)))
                    || RUNTIME_DESCRIPTORS
                        .iter()
                        .flat_map(|d| d.home_dirs)
                        .any(|rel| workspace.starts_with(home.join(rel)))
            })
        {
            return Err(blocked("unsafe workspace root"));
        }
        if spec.write_paths != original.write_paths
            || spec.run_shell != original.run_shell
            || !spec.mask_secrets
        {
            return Err(blocked("profile changed role permissions"));
        }
        for grant in &original.write_paths {
            if !grant.starts_with(&workspace)
                || canonicalize_mount_path(grant).as_ref() != Some(grant)
                || spec.read_paths.iter().any(|p| {
                    !original.read_paths.contains(p)
                        && p.starts_with(grant)
                        && dirs::home_dir().is_some_and(|h| p.starts_with(h))
                })
            {
                return Err(blocked("unsafe workspace grant"));
            }
        }
        if original.run_shell {
            apply_build_gate_to_warden_spec(spec);
        }
        if let Some(key) = match runtime {
            "opencode" => Some("OPENCODE_DB"),
            "claude" => Some("CLAUDE_CONFIG_DIR"),
            "devin" => Some("DEVIN_SESSIONS_DIR"),
            _ => None,
        } && !spec.allow_env.iter().any(|e| e == key)
        {
            spec.allow_env.push(key.into());
        }
        spec.write_paths.push(self.path().to_owned());
        spec.sanitize_mount_paths();
        if !spec.write_paths.iter().any(|p| p == self.path())
            || !spec.read_paths.contains(&workspace)
        {
            return Err(blocked("required mount unavailable"));
        }
        for path in &spec.write_paths {
            if original.write_paths.contains(path) || path == self.path() {
                continue;
            }
            if !original.run_shell
                || *path != build_gate::default_build_gate_socket_path()
                || !path
                    .symlink_metadata()
                    .map_err(blocked)?
                    .file_type()
                    .is_socket()
            {
                return Err(blocked("unexpected writable mount"));
            }
        }
        Ok(())
    }
}

fn seed(src: &Path, dst: &Path) -> std::io::Result<()> {
    use fs::OpenOptions;
    if !src.try_exists()? {
        return Ok(());
    }
    if src.canonicalize()? != src {
        return Err(std::io::Error::other("unsafe provider seed path"));
    }
    let mut input = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(src)?;
    let meta = input.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.len() > 8 * 1024 * 1024
    {
        return Err(std::io::Error::other("unsafe provider seed"));
    }
    fs::create_dir_all(dst.parent().unwrap())?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dst)?;
    std::io::copy(&mut input, &mut output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_scope_seed_rejects_links_and_existing_destination() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("fake");
        let link = d.path().join("link");
        let dst = d.path().join("copy");
        fs::write(&src, "synthetic").unwrap();
        std::os::unix::fs::symlink(&src, &link).unwrap();
        assert!(seed(&link, &dst).is_err());
        assert!(seed(&src, &link).is_err());
        seed(&src, &dst).unwrap();
        assert_eq!(dst.metadata().unwrap().mode() & 0o777, 0o600);
        assert!(seed(&src, &dst).is_err());
        assert_eq!(fs::read(src).unwrap(), b"synthetic");
    }
    #[test]
    fn runtime_scope_final_grants_are_bounded() {
        let d = tempfile::tempdir().unwrap();
        let ws = d.path().join("project");
        fs::create_dir(&ws).unwrap();
        let policy = WardenPolicySpec::for_worktree(vec![], ws.clone());
        let sb = CliSandbox::new(ws, policy).for_mode(PermissionMode::Plan).0;
        assert!(!sb.policy.run_shell && sb.policy.write_paths.is_empty());
        assert!(LaunchState::new("unknown-fixture").is_err());
        let state = LaunchState::new("opencode").unwrap();
        let mut spec = sb.policy.clone();
        spec.write_paths.push(d.path().to_owned());
        assert!(state.finish(&sb, &mut spec, "opencode").is_err());
        let mut spec = sb.policy.clone();
        state.finish(&sb, &mut spec, "opencode").unwrap();
        assert_eq!(spec.write_paths, [state.path()]);
        assert!(
            !spec
                .allow_env
                .iter()
                .any(|v| v == build_gate::BUILD_GATE_SOCK_ENV)
        );
        assert!(!custom_config_allowed("fixture", d.path()));
        let moved = d.path().join("moved");
        fs::rename(&sb.worktree, &moved).unwrap();
        fs::create_dir(&sb.worktree).unwrap();
        assert!(
            state
                .finish(&sb, &mut sb.policy.clone(), "opencode")
                .is_err()
        );
        fs::remove_dir(&sb.worktree).unwrap();
        std::os::unix::fs::symlink(moved, &sb.worktree).unwrap();
        assert!(
            state
                .finish(&sb, &mut sb.policy.clone(), "opencode")
                .is_err()
        );
    }
}
