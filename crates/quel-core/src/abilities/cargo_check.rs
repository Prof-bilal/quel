//! Explicit CLI only. Never called by discovery, Mission, or model dispatch.
use crate::runtime::build_gate::{default_build_gate_socket_path, run_admitted};
use crate::security::{WardenPolicySpec, WardenRunner};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

// CI release v0.2.0-beta.13. Never execute a project-provided PATH shim, even for doctor.
const WARDEN_AMD64: &str = "5d8a74766581584cfdc67ad5fabb4166136a6db4f5493f4e3e6951565d10837e";
pub(crate) fn pinned_runner(private: &Path) -> Result<WardenRunner> {
    let binary = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join("warden"))
        .find(|p| p.is_file())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let mut image = Vec::new();
    fs::File::open(binary)?
        .take(16 << 20)
        .read_to_end(&mut image)?;
    ensure!(
        cfg!(target_arch = "x86_64") && format!("{:x}", Sha256::digest(&image)) == WARDEN_AMD64
    );
    let copy = private.join("warden");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&copy)?;
    io::Write::write_all(&mut file, &image)?;
    Ok(WardenRunner::new(copy, private.join("policies")))
}

// Export only Rust inputs. Never bind the actual workspace, user Cargo state or VCS metadata.
fn snapshot(root: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir(dest)?;
    let mut left = 16 << 20;
    super::source::visit(root, &mut 4096, |dir, name, relative| {
        if name.ends_with(".rs") || matches!(name, "Cargo.toml" | "Cargo.lock") {
            let bytes = super::source::read_file(dir, name, left + 1)?;
            if bytes.len() > left {
                return Err(io::ErrorKind::InvalidData.into());
            }
            left -= bytes.len();
            let path = dest.join(relative);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
        Ok(true)
    })?;
    if !dest.join("Cargo.toml").is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(())
}

fn prepare(private: &Path) -> Result<tokio::process::Command> {
    let runner = pinned_runner(private)?;
    let source = private.join("source");
    snapshot(Path::new("."), &source)?;
    let toolchain = dirs::home_dir()
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?
        .join(format!(
            ".rustup/toolchains/stable-{}-unknown-linux-gnu",
            std::env::consts::ARCH
        ));
    let mut reads: Vec<PathBuf> = ["/usr/bin", "/usr/lib", "/bin", "/lib", "/lib64"]
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let mut path = "/usr/bin".to_owned();
    if toolchain.join("bin/cargo").is_file() {
        ensure!(toolchain.canonicalize()? == toolchain);
        for name in ["bin", "lib"] {
            let dir = toolchain.join(name);
            ensure!(dir.canonicalize()? == dir);
            reads.push(dir);
        }
        path = format!("{}/bin:/usr/bin", toolchain.display());
    } else {
        ensure!(Path::new("/usr/bin/cargo").is_file());
    }
    reads.push(source.clone());
    // Copy in the sandbox so Cargo can create a lockfile. All writes share Warden's tmpfs.
    const CHECK: &str = r#"mkdir /tmp/check
cp -R "$1"/. /tmp/check
cd /tmp/check
export HOME=/tmp CARGO_HOME=/tmp/cargo CARGO_TARGET_DIR=/tmp/target
exec cargo check --offline -j1"#;
    let spec = WardenPolicySpec {
        command: vec![
            "/usr/bin/sh".into(),
            "-ec".into(),
            CHECK.into(),
            "preflight".into(),
            source
                .to_str()
                .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?
                .into(),
        ],
        read_paths: reads,
        write_paths: vec![],
        allow_hosts: vec![],
        allow_env: vec!["PATH".into()],
        run_shell: false,
        mask_secrets: true,
        mask_paths: vec![],
        memory_mb: 1024,
        timeout_s: 60,
        pids_max: Some(128),
        cpu_quota_pct: None,
        tmpfs_mb: Some(128),
    };
    let (mut cmd, _) = runner.build_run_command("preflight", &spec)?;
    cmd.current_dir(private)
        .env_clear()
        .env("PATH", path)
        .env("HOME", private)
        .env("XDG_STATE_HOME", private.join("state"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

/// Only for a standalone CLI process. The build shim becomes a Linux child subreaper.
pub async fn run_cli() -> i32 {
    let socket = default_build_gate_socket_path();
    let Some(state) = socket
        .parent()
        .filter(|path| path.is_absolute() && path.is_dir())
    else {
        eprintln!("Check blocked. Start Quel to enable the shared build gate.");
        return 125;
    };
    let Ok(private) = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(state)
    else {
        eprintln!("Check blocked. Private scratch unavailable.");
        return 125;
    };
    let Ok(cmd) = prepare(private.path()) else {
        eprintln!(
            "Check blocked. Requires Warden beta.13 (Linux amd64), Cargo and a bounded Rust snapshot."
        );
        return 125;
    };
    eprintln!("Requesting build slot for sandboxed Cargo check (offline Rust snapshot).");
    match run_admitted(cmd, &socket, Some(Duration::from_secs(65))).await {
        Ok(code) => {
            match code {
                0 | 101 => eprintln!("Sandboxed Cargo check completed (exit {code})."),
                _ => eprintln!("Sandboxed check blocked or interrupted (exit {code})."),
            }
            code
        }
        Err(_) => {
            eprintln!(
                "Check blocked or interrupted. Verify the running Quel build gate and Warden."
            );
            125
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_excludes_credentials_links_and_artifacts() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("project");
        fs::create_dir(&root).unwrap();
        for name in [
            "Cargo.toml",
            "Cargo.lock",
            "build.rs",
            ".env",
            "credentials.json",
        ] {
            fs::write(root.join(name), "dummy").unwrap();
        }
        for name in [".cargo", ".git", "target"] {
            fs::create_dir(root.join(name)).unwrap();
            fs::write(root.join(name).join("ignored.rs"), "dummy").unwrap();
        }
        std::os::unix::fs::symlink(root.join(".env"), root.join("linked.rs")).unwrap();
        let dest = fixture.path().join("snapshot");
        snapshot(&root, &dest).unwrap();
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 3);
        for name in ["Cargo.toml", "Cargo.lock", "build.rs"] {
            assert!(dest.join(name).is_file());
        }
        fs::File::create(root.join("large.rs"))
            .unwrap()
            .set_len(17 << 20)
            .unwrap();
        assert!(snapshot(&root, &fixture.path().join("oversize")).is_err());
    }
}
