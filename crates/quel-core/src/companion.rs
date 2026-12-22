//! Lazy companion discovery for `quel-studio`.
//! Nothing here runs on startup. Callers invoke it only for an explicit studio action.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Find `quel-studio` on demand: `$PATH`, `~/.local/bin`, then sibling release build.
pub fn discover_quel_studio() -> Option<PathBuf> {
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join("quel-studio");
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let p = home.join(".local/bin/quel-studio");
        if is_executable(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(6) {
            let p = dir.join("../quel-studio/target/release/quel-studio");
            if is_executable(&p) {
                return Some(std::fs::canonicalize(&p).unwrap_or(p));
            }
        }
    }
    let cwd = std::env::current_dir().ok()?;
    for dir in cwd.ancestors().take(4) {
        let p = dir.join("../quel-studio/target/release/quel-studio");
        if is_executable(&p) {
            return Some(p);
        }
    }
    None
}

pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn missing_studio_hint() -> String {
    "quel-studio is not installed. Install it in PATH or ~/.local/bin, or build it in ../quel-studio/target/release/quel-studio.".into()
}

/// Dispatch one launch pack to `quel-studio run`. Returns stdout JSON manifest.
pub fn run_launch_pack(spec: &Path, out: &Path) -> Result<String> {
    let Some(bin) = discover_quel_studio() else {
        bail!("{}", missing_studio_hint());
    };
    let output = Command::new(&bin)
        .arg("run")
        .arg("--spec")
        .arg(spec)
        .arg("--out")
        .arg(out)
        .output()
        .with_context(|| format!("failed to start {}", bin.display()))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        bail!("quel-studio failed: {}", err.trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Connection hint for `/connect mcp`. No process starts unless the caller opens it.
pub fn mcp_connect_hint() -> String {
    match discover_quel_studio() {
        Some(bin) => format!(
            "quel-studio found at {}. MCP command: `{} mcp` (stdio, auto-exits after 60s idle).",
            bin.display(),
            bin.display()
        ),
        None => missing_studio_hint(),
    }
}
