//! Cooperative admission for PATH shims. The daemon owns only the permit.
//! Commands, compiler artifacts and byte streams stay in the caller's sandbox.

use super::exec_gate::{HeavyExecGate, global_heavy_exec_gate};
use super::psi_guard::{
    BUILD_PREEMPTED_EXIT_CODE, PressureLevel, PsiSnapshot, recommended_build_jobs,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// Tools symlinked into Quel's `$PATH` shim directory.
pub const SHIMMED_BUILD_TOOLS: &[&str] = &[
    "cargo", "rustc", "npm", "pnpm", "yarn", "bun", "tsc", "pytest", "go", "make", "ninja",
    "cmake", "docker", "uv", "ffmpeg",
];

pub const BUILD_GATE_SOCK_ENV: &str = "QUEL_BUILD_GATE_SOCK";
pub const BUILD_GATE_SHIM_DIR_ENV: &str = "QUEL_BUILD_SHIM_DIR";
const REQUEST: &[u8] = b"quel-build-v2\n";
const ACK_CLEAN_EXIT: u8 = 1;
const ACK_CLEAN_INTERRUPTED: u8 = 2;
const CONNECTION_LIMIT: usize = 32;

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
enum PeerContainment {
    /// Dedicated per-sandbox Warden cgroup v2 (`warden-*.scope`, distinct from daemon cgroup).
    WardenCgroup(PathBuf),
    /// Dedicated PID namespace distinct from the daemon's PID namespace (e.g. Warden without systemd scope).
    PidNamespace(String),
    /// No verified container boundary separates the peer from the host/daemon.
    Uncontained,
}

#[cfg(target_os = "linux")]
impl PeerContainment {
    fn capture(peer_pid: Option<i32>) -> Self {
        let Some(pid) = peer_pid.filter(|&p| p > 0) else {
            return Self::Uncontained;
        };
        let self_uid = unsafe { libc::geteuid() };
        if let Some(cg_dir) = Self::verified_warden_cgroup(pid, self_uid) {
            return Self::WardenCgroup(cg_dir);
        }
        if let (Ok(peer_ns), Ok(self_ns)) = (
            std::fs::read_link(format!("/proc/{pid}/ns/pid")),
            std::fs::read_link("/proc/self/ns/pid"),
        ) && peer_ns != self_ns
        {
            return Self::PidNamespace(peer_ns.to_string_lossy().into_owned());
        }
        Self::Uncontained
    }

    fn verified_warden_cgroup(peer_pid: i32, expected_uid: u32) -> Option<PathBuf> {
        use std::os::unix::fs::MetadataExt;
        let peer_raw = std::fs::read_to_string(format!("/proc/{peer_pid}/cgroup")).ok()?;
        let self_raw = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let peer_rel = peer_raw.trim().rsplit("::").next()?;
        let self_rel = self_raw.trim().rsplit("::").next()?;
        if peer_rel.is_empty() || peer_rel == self_rel {
            return None;
        }
        let cg_dir = PathBuf::from(format!("/sys/fs/cgroup{peer_rel}"));
        let name = cg_dir.file_name()?.to_str()?;
        if !(name.starts_with("warden-") && name.ends_with(".scope")) {
            return None;
        }
        let kill_path = cg_dir.join("cgroup.kill");
        let meta = std::fs::metadata(&kill_path).ok()?;
        if meta.uid() != expected_uid {
            return None;
        }
        Some(cg_dir)
    }

    async fn terminate_and_verify_empty(&self) -> Result<()> {
        match self {
            Self::WardenCgroup(cg_dir) => {
                let kill_path = cg_dir.join("cgroup.kill");
                let events_path = cg_dir.join("cgroup.events");
                let procs_path = cg_dir.join("cgroup.procs");
                for _ in 0..250 {
                    match std::fs::write(&kill_path, b"1\n") {
                        Ok(()) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                        Err(e) => {
                            return Err(anyhow::anyhow!(
                                "failed to kill Warden cgroup {}: {e}",
                                cg_dir.display()
                            ));
                        }
                    }
                    let populated_zero = match std::fs::read_to_string(&events_path) {
                        Ok(raw) => raw.lines().any(|l| l.trim() == "populated 0"),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                        Err(_) => false,
                    };
                    let procs_empty = match std::fs::read_to_string(&procs_path) {
                        Ok(raw) => raw.trim().is_empty(),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                        Err(_) => false,
                    };
                    if populated_zero && procs_empty {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                anyhow::bail!(
                    "Warden cgroup {} remained populated after cleanup",
                    cg_dir.display()
                )
            }
            Self::PidNamespace(target_ns) => {
                let expected_uid = unsafe { libc::geteuid() };
                for _ in 0..250 {
                    let matching = collect_pid_ns_members(target_ns, expected_uid);
                    if matching.is_empty() {
                        return Ok(());
                    }
                    for pid in matching {
                        kill_verified_pid_ns_member(pid, target_ns, expected_uid);
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                anyhow::bail!("PID namespace {target_ns} remained populated after cleanup")
            }
            Self::Uncontained => {
                anyhow::bail!(
                    "abrupt shim death without verified containment; build slot quarantined"
                )
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn proc_euid(pid: i32) -> Option<u32> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            // Fields: real, effective, saved, fs
            return rest.split_whitespace().nth(1)?.parse::<u32>().ok();
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn collect_pid_ns_members(target_ns: &str, expected_uid: u32) -> Vec<i32> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return out;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<i32>() else {
            continue;
        };
        if pid <= 0 {
            continue;
        }
        if let Ok(ns) = std::fs::read_link(format!("/proc/{pid}/ns/pid"))
            && ns.to_string_lossy() == target_ns
            && proc_euid(pid) == Some(expected_uid)
        {
            out.push(pid);
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn kill_verified_pid_ns_member(pid: i32, target_ns: &str, expected_uid: u32) {
    let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::c_int, 0u32) as i32 };
    if pidfd < 0 {
        return;
    }
    // Re-verify ownership and namespace membership after opening pidfd to close PID-reuse races.
    let still_owned = std::fs::read_link(format!("/proc/{pid}/ns/pid"))
        .ok()
        .is_some_and(|ns| ns.to_string_lossy() == target_ns)
        && proc_euid(pid) == Some(expected_uid);
    if still_owned {
        unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                pidfd,
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                0u32,
            );
        }
    }
    unsafe {
        libc::close(pidfd);
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BuildGateDecision {
    Run { max_jobs: usize, pressure: String },
    Preempted { exit_code: i32, reason: String },
}

pub(crate) fn admission(psi: PsiSnapshot, band: quel_mux::PressureBand) -> BuildGateDecision {
    use quel_mux::PressureBand;
    let level = psi.classify();
    if level >= PressureLevel::Level2FreezeSpill || band == PressureBand::Critical {
        return BuildGateDecision::Preempted {
            exit_code: BUILD_PREEMPTED_EXIT_CODE,
            reason: "build deferred under resource pressure".into(),
        };
    }
    let unknown = !psi.complete() || band == PressureBand::TelemetryUnknown;
    let max_jobs = if unknown || band == PressureBand::Constrained {
        1
    } else {
        recommended_build_jobs(level, super::safe_build_jobs(), psi.mem_total_kib / 1024)
    };
    BuildGateDecision::Run {
        max_jobs,
        pressure: if unknown { "unknown" } else { level.label() }.into(),
    }
}

pub(crate) fn host_admission() -> BuildGateDecision {
    admission(
        PsiSnapshot::read_host(),
        super::scheduler::global_agent_scheduler()
            .snapshot()
            .pressure_band,
    )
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

/// One outstanding build per connection. No result or input cache.
#[derive(Clone)]
pub struct BuildGateDaemon {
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
            gate: global_heavy_exec_gate().clone(),
        }
    }

    pub fn with_gate(gate: HeavyExecGate) -> Self {
        Self { gate }
    }

    pub async fn bind_listener(socket_path: &Path) -> Result<UnixListener> {
        if let Some(parent) = socket_path.parent() {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        if let Ok(meta) = std::fs::symlink_metadata(socket_path) {
            use std::os::unix::fs::FileTypeExt;
            anyhow::ensure!(meta.file_type().is_socket(), "expected socket");
            match UnixStream::connect(socket_path).await {
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    std::fs::remove_file(socket_path)?
                }
                _ => anyhow::bail!("build gate already active"),
            }
        }
        let listener = UnixListener::bind(socket_path)
            .with_context(|| format!("bind build-gate socket {}", socket_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(listener)
    }

    pub async fn serve_listener(self, listener: UnixListener) -> Result<()> {
        let connections = Arc::new(Semaphore::new(CONNECTION_LIMIT));
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            while tasks.try_join_next().is_some() {}
            let (stream, _) = listener.accept().await?;
            let daemon = self.clone();
            let Ok(slot) = connections.clone().try_acquire_owned() else {
                continue;
            };
            tasks.spawn(async move {
                let _slot = slot;
                let _ = daemon.serve_connection(stream).await;
            });
        }
    }

    pub async fn serve_connection(self, stream: UnixStream) -> Result<()> {
        self.handle(stream, host_admission).await
    }

    async fn handle(
        self,
        stream: UnixStream,
        decide: impl FnOnce() -> BuildGateDecision,
    ) -> Result<()> {
        #[cfg(target_os = "linux")]
        let containment = {
            let cred = stream.peer_cred()?;
            anyhow::ensure!(
                cred.uid() == unsafe { libc::geteuid() },
                "unexpected build peer"
            );
            PeerContainment::capture(cred.pid())
        };
        let mut stream = stream;
        let mut header = [0; REQUEST.len()];
        timeout(Duration::from_secs(5), stream.read_exact(&mut header)).await??;
        anyhow::ensure!(header == REQUEST, "unsupported build protocol");

        let cancel = CancellationToken::new();
        let permit = tokio::select! {
            biased;
            _ = stream.read_u8() => return Ok(()),
            result = self.gate.acquire_heavy("build-shim","sandbox build",&cancel, |_| {}) => result?,
        };
        // Pressure can change during a long queue wait.
        let decision = decide();
        let mut frame = serde_json::to_vec(&decision)?;
        frame.push(b'\n');
        stream.write_all(&frame).await?;
        if matches!(decision, BuildGateDecision::Run { .. }) {
            // 1 = clean exit (descendants verified gone), 2 = clean interrupt (descendants verified gone).
            // Raw EOF / error = abrupt shim death; retain permit until containment cleanup is confirmed.
            match stream.read_u8().await {
                Ok(ACK_CLEAN_EXIT) => {}
                Ok(ACK_CLEAN_INTERRUPTED) => {
                    self.gate.record_interruption();
                }
                _ => {
                    self.gate.record_interruption();
                    #[cfg(target_os = "linux")]
                    if let Err(err) = containment.terminate_and_verify_empty().await {
                        self.gate.quarantine_permit(permit);
                        return Err(err);
                    }
                }
            }
        }
        drop(permit);
        Ok(())
    }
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

async fn request_slot(socket: &Path) -> Result<(UnixStream, usize)> {
    let mut stream = UnixStream::connect(socket).await?;
    stream.write_all(REQUEST).await?;
    let mut frame = Vec::new();
    loop {
        let b = stream.read_u8().await?;
        if b == b'\n' {
            break;
        }
        anyhow::ensure!(frame.len() < 512, "oversized gate response");
        frame.push(b);
    }
    match serde_json::from_slice(&frame)? {
        BuildGateDecision::Run { max_jobs, .. } => Ok((stream, max_jobs.max(1))),
        BuildGateDecision::Preempted { reason, .. } => anyhow::bail!("{reason}"),
    }
}

#[cfg(target_os = "linux")]
fn collect_owned_descendants(root_pid: u32) -> Vec<i32> {
    use std::collections::{HashSet, VecDeque};
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut descendants = Vec::new();
    visited.insert(root_pid);
    queue.push_back(root_pid);
    while let Some(pid) = queue.pop_front() {
        let task_dir = PathBuf::from(format!("/proc/{pid}/task"));
        let Ok(entries) = std::fs::read_dir(&task_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(raw) = std::fs::read_to_string(entry.path().join("children")) else {
                continue;
            };
            for tok in raw.split_whitespace() {
                if let Ok(child_pid) = tok.parse::<u32>()
                    && visited.insert(child_pid)
                {
                    descendants.push(child_pid as i32);
                    queue.push_back(child_pid);
                }
            }
        }
    }
    descendants
}

#[cfg(target_os = "linux")]
async fn kill_and_reap_owned_descendants() -> Result<()> {
    let self_pid = std::process::id();
    for _ in 0..200 {
        let descendants = collect_owned_descendants(self_pid);
        for &dpid in descendants.iter().rev() {
            unsafe {
                libc::kill(dpid, libc::SIGKILL);
            }
        }
        let mut all_reaped = false;
        loop {
            let mut status: libc::c_int = 0;
            let rc = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
            if rc > 0 {
                continue;
            }
            if rc == 0 {
                break;
            }
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) {
                all_reaped = true;
            }
            break;
        }
        if all_reaped && collect_owned_descendants(self_pid).is_empty() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    anyhow::bail!("owned build descendants remained active after cleanup")
}

async fn run_admitted(mut cmd: tokio::process::Command, socket: &Path) -> Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    use tokio::signal::unix::{SignalKind, signal};
    let (mut lease, jobs) = timeout(Duration::from_secs(310), request_slot(socket)).await??;
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hup = signal(SignalKind::hangup())?;
    #[cfg(target_os = "linux")]
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } != 0 {
        anyhow::bail!("failed to enable verified child subreaper containment");
    }
    for key in [
        "CARGO_BUILD_JOBS",
        "RAYON_NUM_THREADS",
        "GOMAXPROCS",
        "OMP_NUM_THREADS",
        "UV_CONCURRENT_INSTALLS",
    ] {
        cmd.env(key, jobs.to_string());
    }
    if std::env::var_os("MAKEFLAGS").is_none() {
        cmd.env("MAKEFLAGS", format!("-j{jobs}"));
    }
    if std::env::var_os("NODE_OPTIONS").is_none() {
        cmd.env("NODE_OPTIONS", "--max-old-space-size=512");
    }
    cmd.process_group(0).kill_on_drop(true);
    #[cfg(target_os = "linux")]
    unsafe {
        // Close the fork/parent-death race before exec. No peer-supplied PID is signalled.
        let parent = libc::getpid();
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 || libc::getppid() != parent
            {
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            Ok(())
        });
    }
    // Inherited descriptors preserve binary output, backpressure and ordering.
    let mut child = cmd.spawn()?;
    let pid = child.id().context("missing child pid")?;
    let status = tokio::select! {
        biased;
        status = child.wait() => Some(status?),
        _ = lease.read_u8() => None,
        _ = term.recv() => None,
        _ = interrupt.recv() => None,
        _ = hup.recv() => None,
    };
    if let Some(status) = status {
        #[cfg(target_os = "linux")]
        kill_and_reap_owned_descendants().await?;
        let _ = lease.write_u8(ACK_CLEAN_EXIT).await;
        return Ok(status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)));
    }
    // The group leader is our unreaped child, so its PID cannot have been recycled.
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
    }
    let _ = child.kill().await;
    #[cfg(target_os = "linux")]
    kill_and_reap_owned_descendants().await?;
    let _ = lease.write_u8(ACK_CLEAN_INTERRUPTED).await;
    anyhow::bail!("build interrupted")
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

    let socket = std::env::var_os(BUILD_GATE_SOCK_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(default_build_gate_socket_path);
    // Descendant compilers are covered by this slot. Do not recursively queue
    // rustc under cargo or make under npm behind their own parent.
    let shim = shim_dir.and_then(|d| d.canonicalize().ok());
    let paths = std::env::split_paths(&path_env)
        .filter(|p| shim.is_none() || p.canonicalize().ok() != shim);
    let mut cmd = tokio::process::Command::new(real_bin);
    cmd.args(effective_args)
        .env("PATH", std::env::join_paths(paths).ok()?);
    Some(run_admitted(cmd, &socket).await.unwrap_or_else(|error| {
        eprintln!("quel-build-shim: {error}");
        BUILD_PREEMPTED_EXIT_CODE
    }))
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

    #[test]
    fn unknown_is_single_job_and_critical_defers() {
        use quel_mux::PressureBand;
        let missing = PsiSnapshot::read_from_proc(Path::new("/nonexistent"));
        assert!(
            matches!(admission(missing, PressureBand::Normal), BuildGateDecision::Run {max_jobs:1,pressure} if pressure=="unknown")
        );
        assert!(matches!(
            admission(missing, PressureBand::Critical),
            BuildGateDecision::Preempted { .. }
        ));
        let low = PsiSnapshot {
            mem_total_kib: 100,
            mem_avail_kib: 4,
            ..missing
        };
        assert!(matches!(
            admission(low, PressureBand::Normal),
            BuildGateDecision::Preempted { .. }
        ));
    }

    #[tokio::test]
    async fn disconnect_cancels_queue_and_releases_live_lease() {
        let gate = HeavyExecGate::new(1);
        let daemon = BuildGateDaemon::with_gate(gate.clone());
        let connect = || {
            let (client, server) = UnixStream::pair().unwrap();
            let task = tokio::spawn(daemon.clone().handle(server, || BuildGateDecision::Run {
                max_jobs: 1,
                pressure: "unknown".into(),
            }));
            (client, task)
        };
        let (mut first, handler) = connect();
        first.write_all(REQUEST).await.unwrap();
        assert_eq!(first.read_u8().await.unwrap(), b'{');
        assert_eq!(gate.active_slots(), 1);
        let (mut second, queued) = connect();
        second.write_all(REQUEST).await.unwrap();
        drop(second);
        timeout(Duration::from_secs(1), queued)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(gate.active_slots(), 1);
        // Clean verified interruption (ACK_CLEAN_INTERRUPTED) releases the live lease.
        first.write_u8(ACK_CLEAN_INTERRUPTED).await.unwrap();
        handler.await.unwrap().unwrap();
        assert_eq!(gate.active_slots(), 0);
        let (mut third, next) = connect();
        third.write_all(REQUEST).await.unwrap();
        third.read_u8().await.unwrap();
        third.write_u8(ACK_CLEAN_EXIT).await.unwrap();
        next.await.unwrap().unwrap();
        assert_eq!(gate.active_slots(), 0);

        // Abrupt uncontained disconnect (raw EOF without 1 or 2) fails closed and quarantines the slot.
        let (mut fourth, abrupt) = connect();
        fourth.write_all(REQUEST).await.unwrap();
        fourth.read_u8().await.unwrap();
        drop(fourth);
        let res = abrupt.await.unwrap();
        #[cfg(target_os = "linux")]
        {
            assert!(res.is_err());
            assert_eq!(gate.active_slots(), 1);
        }
        #[cfg(not(target_os = "linux"))]
        {
            res.unwrap();
            assert_eq!(gate.active_slots(), 0);
        }
    }
}
