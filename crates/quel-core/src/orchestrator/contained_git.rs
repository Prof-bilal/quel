//! Synchronous, bounded Git transactions. Scripts are constants and all inputs
//! are positional parameters. No project cwd or inherited Git environment on host.
use crate::{abilities::cargo_check::pinned_runner, security::WardenPolicySpec};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    process::Stdio,
};

pub(super) fn identity(path: &Path) -> Result<(u64, u64)> {
    ensure!(
        path.is_absolute() && path.canonicalize()?.as_os_str() == path.as_os_str(),
        "unexpected path"
    );
    let m = path.symlink_metadata()?;
    Ok((m.dev(), m.ino()))
}

pub(super) fn repo(root: &Path) -> Result<[(u64, u64); 2]> {
    let dot = root.join(".git");
    ensure!(
        root.parent().is_some() && dot.is_dir() && !dot.join("commondir").try_exists()?,
        "expected primary repository"
    );
    Ok([identity(root)?, identity(&dot)?])
}

const INIT: &str = r#"
export HOME=/tmp GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_OPTIONAL_LOCKS=0 GIT_NO_REPLACE_OBJECTS=1 GIT_TERMINAL_PROMPT=0 GIT_ALLOW_PROTOCOL=''
cd "$1"
root=$1
shift
git() {
 /usr/bin/git -c core.hooksPath=/dev/null -c core.fsmonitor=false -c core.untrackedCache=false -c core.worktree="$PWD" -c commit.gpgSign=false -c gc.auto=0 -c submodule.recurse=false "$@"
}
test "$(git rev-parse --show-toplevel)" = "$root"
"#;

pub(super) fn run(
    root: &Path,
    write: bool,
    script: &'static str,
    args: &[&str],
    input: Option<&str>,
) -> Result<String> {
    let before = repo(root)?;
    let private = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")?;
    ensure!(!private.path().starts_with(root));
    let runner = pinned_runner(private.path()).context("requires verified Warden beta.13")?;
    let mut reads: Vec<_> = [
        "/usr/bin",
        "/usr/lib",
        "/bin",
        "/lib",
        "/lib64",
        "/usr/share/git-core",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    let mut command = vec![
        "/usr/bin/sh".into(),
        "-eu".into(),
        "-c".into(),
        format!("{INIT}\n{script}"),
        "quel-git".into(),
        root.to_str().context("invalid root")?.into(),
    ];
    command.extend(args.iter().map(|s| s.to_string()));
    if let Some(patch) = input {
        let path = private.path().join("patch");
        fs::write(&path, patch)?;
        command.push(path.to_string_lossy().into_owned());
        reads.push(path);
    }
    if !write {
        reads.push(root.to_owned());
    }
    let spec = WardenPolicySpec {
        command,
        read_paths: reads,
        write_paths: if write { vec![root.to_owned()] } else { vec![] },
        allow_hosts: vec![],
        allow_env: vec!["PATH".into()],
        run_shell: false,
        mask_secrets: true,
        mask_paths: vec![],
        memory_mb: 512,
        timeout_s: 30,
        pids_max: Some(64),
        cpu_quota_pct: None,
        tmpfs_mb: Some(128),
    };
    let (cmd, _) = runner.build_run_command_presanitized("git", &mut spec.clone())?;
    ensure!(repo(root)? == before);
    let mut child = cmd
        .into_std()
        .env_clear()
        .env("PATH", "/usr/bin")
        .env("HOME", private.path())
        .env("XDG_STATE_HOME", private.path().join("state"))
        .current_dir(private.path())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()
        .unwrap()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes);
    let status = child.wait()?;
    ensure!(
        result? <= 8 * 1024 * 1024 && status.success(),
        "contained Git operation failed"
    );
    ensure!(repo(root)? == before);
    Ok(String::from_utf8(bytes)?)
}

pub(super) fn read(root: &Path, args: &[&str]) -> Result<String> {
    run(root, false, r#"git "$@""#, args, None)
}
