//! Global `$PATH` build-gate shim + `BuildGateDaemon` with build coalescing,
//! 60-second pure-check caching, single-slot heavy-build serialization, PSI throttling,
//! and Docker build memory/CPU caps.
//!
//! External agent CLIs (`claude`, `codex`, `opencode`, `devin`) invoke `cargo`, `tsc`, `npm`,
//! `pytest`, and `docker` inside their own shell loops. Prepending `$XDG_STATE_HOME/quel/shims`
//! to `PATH` inside Warden routes heavy builds through this daemon so 15 concurrent agents
//! cannot trigger overlapping compilers that hang an 8 GiB laptop.

use super::exec_gate::{HeavyExecGate, global_heavy_exec_gate};
use super::psi_guard::{
    BUILD_PREEMPTED_EXIT_CODE, PressureLevel, PsiSnapshot, recommended_build_jobs,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Tools symlinked into Quel's `$PATH` shim directory.
pub const SHIMMED_BUILD_TOOLS: &[&str] = &[
    "cargo", "rustc", "npm", "pnpm", "yarn", "bun", "tsc", "pytest", "go", "make", "ninja",
    "cmake", "docker", "uv", "ffmpeg",
];

pub const BUILD_GATE_SOCK_ENV: &str = "QUEL_BUILD_GATE_SOCK";
pub const BUILD_GATE_SHIM_DIR_ENV: &str = "QUEL_BUILD_SHIM_DIR";
const PURE_CHECK_CACHE_TTL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildGateAcquireReq {
    pub tool: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub git_head: String,
    pub dirty_hash: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BuildGateDecision {
    Run {
        max_jobs: usize,
        pressure: String,
    },
    Cached {
        exit_code: i32,
        stdout: String,
        stderr: String,
    },
    Coalesced {
        exit_code: i32,
        stdout: String,
        stderr: String,
    },
    Preempted {
        exit_code: i32,
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildGateFinishReq {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BuildCoalesceKey {
    cwd: String,
    git_head: String,
    dirty_hash: String,
    tool: String,
    args: Vec<String>,
}

#[derive(Debug, Clone)]
struct CachedCheckResult {
    exit_code: i32,
    stdout: String,
    stderr: String,
    recorded_at: Instant,
}

#[derive(Default)]
struct DaemonState {
    in_flight: HashMap<BuildCoalesceKey, broadcast::Sender<BuildGateFinishReq>>,
    pure_check_cache: HashMap<BuildCoalesceKey, CachedCheckResult>,
}

/// Returns `true` when `(tool, args)` is a pure read-only check/lint/test command safe to cache
/// for 60 seconds when `(cwd, git_head, dirty_hash)` is unchanged.
pub fn is_cacheable_pure_check(tool: &str, args: &[String]) -> bool {
    let first = args.first().map(String::as_str).unwrap_or("");
    match tool {
        "cargo" => matches!(first, "check" | "clippy"),
        "tsc" => args.iter().any(|a| a == "--noEmit"),
        "pytest" => true,
        _ => false,
    }
}

/// Inject hard `--memory=2g --cpus=1.5` bounds on `docker build` / `docker compose build`
/// so root `dockerd` cannot bypass user cgroup limits and OOM an 8 GiB laptop.
pub fn harden_docker_build_args(tool: &str, args: &[String]) -> Vec<String> {
    if tool != "docker" {
        return args.to_vec();
    }
    let is_build = args.first().map(String::as_str) == Some("build")
        || (args.first().map(String::as_str) == Some("compose")
            && args.get(1).map(String::as_str) == Some("build"));
    if !is_build {
        return args.to_vec();
    }
    let has_mem = args
        .iter()
        .any(|a| a == "--memory" || a == "-m" || a.starts_with("--memory="));
    let has_cpus = args
        .iter()
        .any(|a| a == "--cpus" || a.starts_with("--cpus="));
    let mut out = args.to_vec();
    let insert_at = if args.first().map(String::as_str) == Some("compose") {
        2
    } else {
        1
    };
    if !has_cpus && insert_at <= out.len() {
        out.insert(insert_at, "--cpus=1.5".to_string());
    }
    if !has_mem && insert_at <= out.len() {
        out.insert(insert_at, "--memory=2g".to_string());
    }
    out
}

pub fn default_build_gate_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
        .unwrap_or_else(|| std::env::temp_dir().join("quel-state"));
    base.join("quel").join("build-gate.sock")
}

pub fn default_build_shim_dir() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
        .unwrap_or_else(|| std::env::temp_dir().join("quel-state"));
    base.join("quel").join("shims")
}

/// Populate `shim_dir` with symlinks for [`SHIMMED_BUILD_TOOLS`] pointing at `bridge_bin`.
pub fn install_build_shims_into(shim_dir: &Path, bridge_bin: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(shim_dir)
        .with_context(|| format!("create build shim dir {}", shim_dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(shim_dir, std::fs::Permissions::from_mode(0o700));
    }
    let canon_bridge =
        std::fs::canonicalize(bridge_bin).unwrap_or_else(|_| bridge_bin.to_path_buf());
    for tool in SHIMMED_BUILD_TOOLS {
        let link = shim_dir.join(tool);
        let already_points = std::fs::read_link(&link)
            .ok()
            .is_some_and(|target| target == canon_bridge);
        if already_points {
            continue;
        }
        if std::fs::symlink_metadata(&link).is_ok() {
            let _ = std::fs::remove_file(&link);
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&canon_bridge, &link)
            .with_context(|| format!("symlink {} -> {}", link.display(), canon_bridge.display()))?;
    }
    Ok(shim_dir.to_path_buf())
}

/// Shared Unix-socket Build Gate Daemon (coalesces identical in-flight builds, caches 60s
/// pure checks, serializes distinct heavy builds behind `HeavyExecGate`, and applies PSI caps).
#[derive(Clone)]
pub struct BuildGateDaemon {
    state: Arc<Mutex<DaemonState>>,
    gate: HeavyExecGate,
}

impl Default for BuildGateDaemon {
    fn default() -> Self {
        Self::new()
    }
}

impl BuildGateDaemon {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(DaemonState::default())),
            gate: global_heavy_exec_gate().clone(),
        }
    }

    pub fn with_gate(gate: HeavyExecGate) -> Self {
        Self {
            state: Arc::new(Mutex::new(DaemonState::default())),
            gate,
        }
    }

    pub async fn bind_listener(socket_path: &Path) -> Result<UnixListener> {
        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        if let Ok(meta) = std::fs::symlink_metadata(socket_path) {
            if meta.file_type().is_symlink() {
                anyhow::bail!("refusing to follow symlink at {}", socket_path.display());
            }
            let _ = std::fs::remove_file(socket_path);
        }
        let listener = UnixListener::bind(socket_path)
            .with_context(|| format!("bind build-gate socket {}", socket_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(listener)
    }

    pub async fn serve_listener(self, listener: UnixListener) -> Result<()> {
        loop {
            let (stream, _) = listener.accept().await?;
            let daemon = self.clone();
            tokio::spawn(async move {
                let _ = daemon.serve_connection(stream).await;
            });
        }
    }

    pub async fn serve_connection(self, stream: UnixStream) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            let cred = stream.peer_cred()?;
            let my_uid = current_euid();
            if let Some(uid) = my_uid
                && cred.uid() != uid
            {
                anyhow::bail!(
                    "rejected build-gate peer uid {} (expected {})",
                    cred.uid(),
                    uid
                );
            }
        }

        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();
        let Some(first_line) = lines.next_line().await? else {
            return Ok(());
        };
        if first_line.len() > 256 * 1024 {
            return Ok(());
        }
        let req: BuildGateAcquireReq = serde_json::from_str(&first_line)?;
        let key = BuildCoalesceKey {
            cwd: req.cwd.clone(),
            git_head: req.git_head.clone(),
            dirty_hash: req.dirty_hash.clone(),
            tool: req.tool.clone(),
            args: req.args.clone(),
        };
        let cacheable = is_cacheable_pure_check(&req.tool, &req.args) && !req.git_head.is_empty();

        // 1. Check 60s content-addressed pure-check cache + in-flight coalescing.
        let mut cached_resp: Option<BuildGateDecision> = None;
        let mut waiter_rx: Option<broadcast::Receiver<BuildGateFinishReq>> = None;
        let mut leader_tx: Option<broadcast::Sender<BuildGateFinishReq>> = None;
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if cacheable
                && let Some(hit) = st.pure_check_cache.get(&key)
                && hit.recorded_at.elapsed() < PURE_CHECK_CACHE_TTL
            {
                cached_resp = Some(BuildGateDecision::Cached {
                    exit_code: hit.exit_code,
                    stdout: hit.stdout.clone(),
                    stderr: hit.stderr.clone(),
                });
            } else if !req.git_head.is_empty()
                && let Some(tx) = st.in_flight.get(&key)
            {
                waiter_rx = Some(tx.subscribe());
            } else {
                let (tx, _rx) = broadcast::channel(1);
                if !req.git_head.is_empty() {
                    st.in_flight.insert(key.clone(), tx.clone());
                }
                leader_tx = Some(tx);
            }
        }

        if let Some(resp) = cached_resp {
            write_json_line(&mut writer, &resp).await?;
            return Ok(());
        }

        // 2. Coalesced follower: wait for leader's completion instead of spawning a 2nd compiler!
        if let Some(mut rx) = waiter_rx {
            let decision = match rx.recv().await {
                Ok(done) => BuildGateDecision::Coalesced {
                    exit_code: done.exit_code,
                    stdout: done.stdout,
                    stderr: done.stderr,
                },
                Err(_) => BuildGateDecision::Run {
                    max_jobs: 1,
                    pressure: PressureLevel::Normal.label().into(),
                },
            };
            write_json_line(&mut writer, &decision).await?;
            return Ok(());
        }

        // 3. Leader path: check PSI pressure and acquire global 1-slot heavy-exec permit.
        struct CleanupLeader {
            state: Arc<Mutex<DaemonState>>,
            key: BuildCoalesceKey,
        }
        impl Drop for CleanupLeader {
            fn drop(&mut self) {
                if let Ok(mut st) = self.state.lock() {
                    st.in_flight.remove(&self.key);
                }
            }
        }
        let _cleanup = CleanupLeader {
            state: self.state.clone(),
            key: key.clone(),
        };

        let psi = PsiSnapshot::read_host();
        let level = psi.classify();
        if level == PressureLevel::Level3Preempt {
            let resp = BuildGateDecision::Preempted {
                exit_code: BUILD_PREEMPTED_EXIT_CODE,
                reason: format!(
                    "Host under PSI Level 3 memory pressure ({:.1}% avail); build deferred to protect desktop",
                    psi.mem_avail_pct()
                ),
            };
            write_json_line(&mut writer, &resp).await?;
            return Ok(());
        }

        let cmd_str = format!("{} {}", req.tool, req.args.join(" "));
        let cancel = CancellationToken::new();
        let _permit = self
            .gate
            .acquire_for_command("build-shim", &cmd_str, &cancel, |_| {})
            .await;

        let total_ram_mib = psi.mem_total_kib / 1024;
        let max_jobs = recommended_build_jobs(level, super::safe_build_jobs(), total_ram_mib);
        let run_resp = BuildGateDecision::Run {
            max_jobs,
            pressure: level.label().into(),
        };
        write_json_line(&mut writer, &run_resp).await?;

        // 4. Wait for the leader shim to report completion so followers & cache receive it.
        if let Ok(Some(done_line)) = lines.next_line().await
            && let Ok(done) = serde_json::from_str::<BuildGateFinishReq>(&done_line)
        {
            if cacheable && let Ok(mut st) = self.state.lock() {
                st.pure_check_cache.insert(
                    key.clone(),
                    CachedCheckResult {
                        exit_code: done.exit_code,
                        stdout: done.stdout.clone(),
                        stderr: done.stderr.clone(),
                        recorded_at: Instant::now(),
                    },
                );
            }
            if let Some(tx) = leader_tx {
                let _ = tx.send(done);
            }
        }
        Ok(())
    }
}

async fn write_json_line<T: Serialize>(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    val: &T,
) -> Result<()> {
    let mut line = serde_json::to_string(val)?;
    line.push('\n');
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn current_euid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().nth(1)?.parse::<u32>().ok();
        }
    }
    None
}

/// Resolve the real binary for `tool` in `PATH`, skipping `shim_dir` so the shim never recurses.
pub fn resolve_real_tool_binary(
    tool: &str,
    path_env: &str,
    shim_dir: Option<&Path>,
) -> Option<PathBuf> {
    let shim_canon = shim_dir.and_then(|d| {
        std::fs::canonicalize(d)
            .ok()
            .or_else(|| Some(d.to_path_buf()))
    });
    for dir in std::env::split_paths(path_env) {
        let dir_canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if shim_canon.as_ref().is_some_and(|s| s == &dir_canon) {
            continue;
        }
        let cand = dir.join(tool);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn quick_git_state(cwd: &Path) -> (String, String) {
    let head = crate::security::safe_git_command()
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if head.is_empty() {
        return (String::new(), String::new());
    }
    let status = crate::security::safe_git_command()
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            use sha2::{Digest, Sha256};
            let digest = Sha256::digest(&o.stdout);
            format!("{:x}", digest)[..12].to_string()
        })
        .unwrap_or_default();
    (head, status)
}

/// Entry point for `quel-pool-bridge` (or `quel`) when invoked via a build-tool symlink
/// (`cargo`, `tsc`, `npm`, `docker`, etc.) or `__build_gate_shim <tool> <args...>`.
pub async fn maybe_run_build_gate_shim() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let argv0 = args.first()?.as_str();
    let argv0_base = Path::new(argv0)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    let (tool, tool_args): (String, Vec<String>) =
        if args.get(1).map(String::as_str) == Some("__build_gate_shim") {
            let t = args.get(2)?.clone();
            (t, args.get(3..).unwrap_or(&[]).to_vec())
        } else if SHIMMED_BUILD_TOOLS.contains(&argv0_base) {
            (
                argv0_base.to_string(),
                args.get(1..).unwrap_or(&[]).to_vec(),
            )
        } else {
            return None;
        };

    let path_env = std::env::var("PATH").unwrap_or_default();
    let shim_dir = std::env::var_os(BUILD_GATE_SHIM_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| Path::new(argv0).parent().map(Path::to_path_buf));
    let Some(real_bin) = resolve_real_tool_binary(&tool, &path_env, shim_dir.as_deref()) else {
        eprintln!("quel-build-shim: real `{tool}` binary not found in PATH");
        return Some(127);
    };

    let effective_args = harden_docker_build_args(&tool, &tool_args);
    let full_cmd = format!("{tool} {}", effective_args.join(" "));

    // Fast path (<1ms): non-heavy commands bypass the daemon socket completely.
    if !HeavyExecGate::is_heavy_command(&full_cmd) {
        let status = tokio::process::Command::new(&real_bin)
            .args(&effective_args)
            .status()
            .await;
        return Some(status.ok().and_then(|s| s.code()).unwrap_or(1));
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let sock_path = std::env::var_os(BUILD_GATE_SOCK_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(default_build_gate_socket_path);

    let mut max_jobs = super::safe_build_jobs().min(2);
    let mut daemon_writer: Option<tokio::net::unix::OwnedWriteHalf> = None;

    if let Ok(stream) = UnixStream::connect(&sock_path).await {
        let (git_head, dirty_hash) = quick_git_state(&cwd);
        let req = BuildGateAcquireReq {
            tool: tool.clone(),
            args: effective_args.clone(),
            cwd: cwd.to_string_lossy().into_owned(),
            git_head,
            dirty_hash,
            pid: std::process::id(),
        };
        let (reader, mut writer) = stream.into_split();
        if write_json_line(&mut writer, &req).await.is_ok() {
            let mut lines = BufReader::new(reader).lines();
            if let Ok(Some(resp_line)) = lines.next_line().await
                && let Ok(decision) = serde_json::from_str::<BuildGateDecision>(&resp_line)
            {
                match decision {
                    BuildGateDecision::Cached {
                        exit_code,
                        stdout,
                        stderr,
                    }
                    | BuildGateDecision::Coalesced {
                        exit_code,
                        stdout,
                        stderr,
                    } => {
                        print!("{stdout}");
                        eprint!("{stderr}");
                        return Some(exit_code);
                    }
                    BuildGateDecision::Preempted { exit_code, reason } => {
                        eprintln!("quel-build-shim: {reason}");
                        return Some(exit_code);
                    }
                    BuildGateDecision::Run { max_jobs: mj, .. } => {
                        max_jobs = mj.max(1);
                        daemon_writer = Some(writer);
                    }
                }
            }
        }
    }

    let jobs_str = max_jobs.to_string();
    let mut cmd = tokio::process::Command::new(&real_bin);
    cmd.args(&effective_args)
        .env("CARGO_BUILD_JOBS", &jobs_str)
        .env("RAYON_NUM_THREADS", &jobs_str)
        .env("GOMAXPROCS", &jobs_str)
        .env("OMP_NUM_THREADS", &jobs_str)
        .env("UV_CONCURRENT_INSTALLS", &jobs_str)
        .env("MAKEFLAGS", format!("-j{max_jobs}"));
    if std::env::var_os("NODE_OPTIONS").is_none() {
        cmd.env(
            "NODE_OPTIONS",
            "--max-old-space-size=512 --optimize-for-size",
        );
    }

    let out = cmd.output().await;
    match out {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
            print!("{stdout}");
            eprint!("{stderr}");
            if let Some(mut w) = daemon_writer {
                let done = BuildGateFinishReq {
                    exit_code: code,
                    stdout: stdout.chars().take(16 * 1024).collect(),
                    stderr: stderr.chars().take(16 * 1024).collect(),
                };
                let _ = write_json_line(&mut w, &done).await;
            }
            Some(code)
        }
        Err(e) => {
            eprintln!("quel-build-shim: exec `{}` failed: {e}", real_bin.display());
            Some(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_build_gets_memory_and_cpu_bounds_without_duplicating_user_flags() {
        let hardened = harden_docker_build_args("docker", &["build".into(), ".".into()]);
        assert!(hardened.contains(&"--memory=2g".to_string()));
        assert!(hardened.contains(&"--cpus=1.5".to_string()));

        let custom = harden_docker_build_args(
            "docker",
            &["build".into(), "--memory=4g".into(), ".".into()],
        );
        assert!(custom.contains(&"--memory=4g".to_string()));
        assert!(!custom.contains(&"--memory=2g".to_string()));
        assert!(custom.contains(&"--cpus=1.5".to_string()));

        let non_build = harden_docker_build_args("docker", &["ps".into()]);
        assert_eq!(non_build, vec!["ps".to_string()]);
    }

    #[tokio::test]
    async fn build_gate_daemon_coalesces_identical_check_and_serves_60s_cache() {
        let sock = std::env::temp_dir().join(format!("quel-bg-{}.sock", uuid::Uuid::new_v4()));
        let daemon = BuildGateDaemon::with_gate(HeavyExecGate::new(1));
        let listener = BuildGateDaemon::bind_listener(&sock).await.unwrap();
        let srv = tokio::spawn(daemon.serve_listener(listener));

        let req = BuildGateAcquireReq {
            tool: "cargo".into(),
            args: vec!["check".into(), "--offline".into()],
            cwd: "/tmp/demo".into(),
            git_head: "abc1234".into(),
            dirty_hash: "000000000000".into(),
            pid: 1001,
        };

        // 1. Leader acquires Run slot.
        let s1 = UnixStream::connect(&sock).await.unwrap();
        let (r1, mut w1) = s1.into_split();
        let mut l1 = BufReader::new(r1).lines();
        write_json_line(&mut w1, &req).await.unwrap();
        let d1: BuildGateDecision =
            serde_json::from_str(&l1.next_line().await.unwrap().unwrap()).unwrap();
        assert!(matches!(d1, BuildGateDecision::Run { .. }));

        // 2. Follower with identical key coalesces onto leader!
        let sock2 = sock.clone();
        let req2 = req.clone();
        let follower = tokio::spawn(async move {
            let s2 = UnixStream::connect(&sock2).await.unwrap();
            let (r2, mut w2) = s2.into_split();
            let mut l2 = BufReader::new(r2).lines();
            write_json_line(&mut w2, &req2).await.unwrap();
            serde_json::from_str::<BuildGateDecision>(&l2.next_line().await.unwrap().unwrap())
                .unwrap()
        });
        tokio::time::sleep(Duration::from_millis(40)).await;

        // Leader finishes -> follower immediately receives Coalesced result!
        write_json_line(
            &mut w1,
            &BuildGateFinishReq {
                exit_code: 0,
                stdout: "check ok".into(),
                stderr: String::new(),
            },
        )
        .await
        .unwrap();
        let d2 = follower.await.unwrap();
        assert!(
            matches!(d2, BuildGateDecision::Coalesced { exit_code: 0, ref stdout, .. } if stdout == "check ok"),
            "expected Coalesced, got {d2:?}"
        );

        // 3. Subsequent identical check hits the 60s pure-check cache with 0 compilers spawned!
        let s3 = UnixStream::connect(&sock).await.unwrap();
        let (r3, mut w3) = s3.into_split();
        let mut l3 = BufReader::new(r3).lines();
        write_json_line(&mut w3, &req).await.unwrap();
        let d3: BuildGateDecision =
            serde_json::from_str(&l3.next_line().await.unwrap().unwrap()).unwrap();
        assert!(
            matches!(d3, BuildGateDecision::Cached { exit_code: 0, ref stdout, .. } if stdout == "check ok"),
            "expected Cached, got {d3:?}"
        );

        srv.abort();
        let _ = std::fs::remove_file(&sock);
    }
}
