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
#[derive(Debug)]
enum PeerContainment {
    /// Dedicated per-sandbox Warden cgroup v2 (`warden-*.scope`, distinct from daemon cgroup).
    WardenCgroup(std::fs::File),
    /// Dedicated PID namespace distinct from the daemon's PID namespace (e.g. Warden without systemd scope).
    PidNamespace {
        namespace: std::fs::File,
        init: std::os::fd::OwnedFd,
    },
    /// No verified container boundary separates the peer from the host/daemon.
    Uncontained,
}

#[cfg(target_os = "linux")]
impl PeerContainment {
    fn capture(stream: &UnixStream, peer_pid: Option<i32>) -> Self {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        let Some(pid) = peer_pid.filter(|&p| p > 0) else {
            return Self::Uncontained;
        };
        let Some(scope) = Self::verified_scope(pid) else {
            return Self::Uncontained;
        };
        // SO_PEERPIDFD (Linux 6.5+) names the socket's actual peer even
        // if its numeric PID has since been reused. Require it still alive.
        const SO_PEERPIDFD: libc::c_int = 77;
        let mut fd: libc::c_int = -1;
        let mut len = std::mem::size_of_val(&fd) as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                SO_PEERPIDFD,
                (&raw mut fd).cast(),
                &mut len,
            )
        };
        if rc != 0 || fd < 0 {
            return Self::Uncontained;
        }
        let peer = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut poll = libc::pollfd {
            fd: peer.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut poll, 1, 0) } == 0 {
            scope
        } else {
            Self::Uncontained
        }
    }

    fn verified_scope(pid: i32) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let uid = unsafe { libc::geteuid() };
        let namespace = std::fs::File::open(format!("/proc/{pid}/ns/pid")).ok()?;
        let daemon_ns = std::fs::metadata("/proc/self/ns/pid").ok()?.ino();
        let peer_ns = namespace.metadata().ok()?.ino();
        if peer_ns == daemon_ns || proc_euid(pid) != Some(uid) {
            return None;
        }
        // A different namespace alone does not establish Warden ownership.
        // Walk out through the sandbox init to the configured host runner.
        let warden = super::find_in_path("warden")?.canonicalize().ok()?;
        let mut ancestor = pid;
        let mut init = None;
        for _ in 0..64 {
            let status = std::fs::read_to_string(format!("/proc/{ancestor}/status")).ok()?;
            if status
                .lines()
                .find_map(|l| l.strip_prefix("NSpid:"))?
                .split_whitespace()
                .last()
                == Some("1")
            {
                use std::os::fd::{FromRawFd, OwnedFd};
                let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, ancestor, 0u32) } as i32;
                if fd < 0 {
                    return None;
                }
                let task = unsafe { OwnedFd::from_raw_fd(fd) };
                if std::fs::metadata(format!("/proc/{ancestor}/ns/pid"))
                    .ok()?
                    .ino()
                    == peer_ns
                {
                    init = Some(task);
                }
            }
            ancestor = status
                .lines()
                .find_map(|l| l.strip_prefix("PPid:"))?
                .trim()
                .parse()
                .ok()?;
            if ancestor <= 1 || proc_euid(ancestor) != Some(uid) {
                return None;
            }
            if std::fs::read_link(format!("/proc/{ancestor}/exe")).ok()? == warden
                && std::fs::metadata(format!("/proc/{ancestor}/ns/pid"))
                    .ok()?
                    .ino()
                    == daemon_ns
            {
                if let Some(dir) = Self::verified_warden_cgroup(pid, uid, ancestor) {
                    return Some(Self::WardenCgroup(dir));
                }
                // Holding the namespace FD prevents inode recycling during cleanup.
                return Some(Self::PidNamespace {
                    namespace,
                    init: init?,
                });
            }
        }
        None
    }

    fn verified_warden_cgroup(
        peer_pid: i32,
        expected_uid: u32,
        runner: i32,
    ) -> Option<std::fs::File> {
        use std::os::unix::fs::MetadataExt;
        let peer_raw = std::fs::read_to_string(format!("/proc/{peer_pid}/cgroup")).ok()?;
        let self_raw = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let peer_rel = peer_raw.trim().strip_prefix("0::")?;
        let self_rel = self_raw.trim().strip_prefix("0::")?;
        if !peer_rel.starts_with('/')
            || peer_rel.contains("..")
            || Path::new(self_rel).starts_with(peer_rel)
        {
            return None;
        }
        let cg_dir = PathBuf::from(format!("/sys/fs/cgroup{peer_rel}"));
        let name = cg_dir.file_name()?.to_str()?;
        if !(name.starts_with(&format!("warden-{runner}-")) && name.ends_with(".scope")) {
            return None;
        }
        let dir = std::fs::File::open(cg_dir).ok()?;
        let kill_path = pinned_path(&dir).join("cgroup.kill");
        let meta = std::fs::metadata(&kill_path).ok()?;
        if meta.uid() != expected_uid {
            return None;
        }
        Some(dir)
    }

    async fn terminate_and_verify_empty(&self) -> Result<()> {
        match self {
            Self::WardenCgroup(dir) => {
                use std::os::unix::fs::MetadataExt;
                // Never reopen a scope by name. A replacement at the same path is unrelated.
                let scope = pinned_path(dir);
                for _ in 0..250 {
                    let result = (|| -> std::io::Result<bool> {
                        std::fs::write(scope.join("cgroup.kill"), b"1\n")?;
                        let events = std::fs::read_to_string(scope.join("cgroup.events"))?;
                        let procs = std::fs::read_to_string(scope.join("cgroup.procs"))?;
                        Ok(events.lines().any(|l| l.trim() == "populated 0")
                            && procs.trim().is_empty())
                    })();
                    // A removed cgroup cannot still contain live tasks.
                    if dir.metadata()?.nlink() == 0 || result? {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                anyhow::bail!("Warden cgroup remained populated after cleanup")
            }
            Self::PidNamespace { namespace, init } => {
                let target = std::fs::read_link(pinned_path(namespace))?;
                anyhow::ensure!(
                    target != std::fs::read_link("/proc/self/ns/pid")?,
                    "refusing daemon namespace"
                );
                let target_ns = target.to_str().context("invalid PID namespace")?;
                let expected_uid = unsafe { libc::geteuid() };
                for _ in 0..250 {
                    let matching =
                        collect_pid_ns_members(Path::new("/proc"), target_ns, expected_uid)?;
                    if matching.is_empty() {
                        // Even a readable procfs may filter tasks. Require kernel
                        // confirmation that this namespace's original init exited.
                        use std::os::fd::AsRawFd;
                        let mut poll = libc::pollfd {
                            fd: init.as_raw_fd(),
                            events: libc::POLLIN,
                            revents: 0,
                        };
                        anyhow::ensure!(
                            unsafe { libc::poll(&mut poll, 1, 0) } == 1
                                && poll.revents & libc::POLLIN != 0,
                            "namespace init exit unverified"
                        );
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
fn pinned_path(file: &std::fs::File) -> PathBuf {
    use std::os::fd::AsRawFd;
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

#[cfg(target_os = "linux")]
fn collect_pid_ns_members(root: &Path, target_ns: &str, expected_uid: u32) -> Result<Vec<i32>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let dir = entry.path();
        let status = match std::fs::read_to_string(dir.join("status")) {
            Err(_) if !dir.try_exists()? => continue,
            result => result?,
        };
        // Host tasks cannot belong to the nested namespace. Their ns links
        // are normally inaccessible to an unprivileged observer.
        let ids = status
            .lines()
            .find_map(|l| l.strip_prefix("NSpid:"))
            .context("missing NSpid")?;
        let mut ids = ids.split_whitespace();
        anyhow::ensure!(
            ids.next().and_then(|v| v.parse().ok()) == Some(pid),
            "invalid NSpid"
        );
        if ids.next().is_none() {
            continue;
        }
        let ns = match std::fs::read_link(dir.join("ns/pid")) {
            Err(_) if !dir.try_exists()? => continue,
            result => result?,
        };
        if ns == Path::new(target_ns) {
            let uid = status
                .lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|v| v.split_whitespace().nth(1)?.parse().ok());
            anyhow::ensure!(uid == Some(expected_uid), "unverified namespace member");
            out.push(pid);
        }
    }
    Ok(out)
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
        // Only the daemon writes these markers. Never infer clean shutdown
        // from a stale socket, a missing peer PID or the passage of time.
        let socket = listener.local_addr()?;
        let pending = socket
            .as_pathname()
            .context("expected named build socket")?
            .with_added_extension("pending");
        let clean = std::fs::create_dir_all(&pending)
            .and_then(|_| std::fs::read_dir(&pending))
            .is_ok_and(|mut entries| entries.next().is_none());
        if !clean {
            self.gate.disable_after_restart();
        }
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
            PeerContainment::capture(&stream, cred.pid())
        };
        let mut stream = stream;
        let mut header = [0; REQUEST.len()];
        timeout(Duration::from_secs(5), stream.read_exact(&mut header)).await??;
        anyhow::ensure!(header == REQUEST, "unsupported build protocol");

        if self.gate.disabled() {
            let reason = "build admission disabled: previous cleanup unverified";
            let mut frame = serde_json::to_vec(&BuildGateDecision::Preempted {
                exit_code: BUILD_PREEMPTED_EXIT_CODE,
                reason: reason.into(),
            })?;
            frame.push(b'\n');
            stream.write_all(&frame).await?;
            return Ok(());
        }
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
        if !matches!(decision, BuildGateDecision::Run { .. }) {
            stream.write_all(&frame).await?;
            return Ok(());
        }
        // Record before granting, including the crash window before EOF.
        // Unnamed socket pairs are only used by in-process tests.
        let marker = stream.local_addr()?.as_pathname().map(|path| {
            path.with_added_extension("pending")
                .join(uuid::Uuid::new_v4().to_string())
        });
        if let Some(path) = &marker {
            std::fs::File::create_new(path)?;
        }
        if let Err(error) = stream.write_all(&frame).await {
            // The protocol requires the final newline before the shim can run.
            if let Some(path) = marker {
                std::fs::remove_file(path)?;
            }
            return Err(error.into());
        }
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
        if let Some(path) = marker {
            std::fs::remove_file(path)?;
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

// Dedicated CLI/shim processes only. This takes ownership of all child processes.
pub(crate) async fn run_admitted(
    mut cmd: tokio::process::Command,
    socket: &Path,
    deadline: Option<Duration>,
) -> Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hup = signal(SignalKind::hangup())?;
    let (mut lease, jobs) = tokio::select! {
        biased;
        result = timeout(Duration::from_secs(310), request_slot(socket)) => result??,
        _ = term.recv() => anyhow::bail!("build interrupted while queued"),
        _ = interrupt.recv() => anyhow::bail!("build interrupted while queued"),
        _ = hup.recv() => anyhow::bail!("build interrupted while queued"),
    };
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
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) => {
            // Nothing launched and no descendants exist.
            let _ = lease.write_u8(ACK_CLEAN_INTERRUPTED).await;
            return Err(error.into());
        }
    };
    let pid = child.id().context("missing child pid")?;
    let expiry = async {
        match deadline {
            Some(limit) => tokio::time::sleep(limit).await,
            None => std::future::pending().await,
        }
    };
    let status = tokio::select! {
        biased;
        status = child.wait() => Some(status?),
        _ = lease.read_u8() => None,
        _ = expiry => None,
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
    Some(
        run_admitted(cmd, &socket, None)
            .await
            .unwrap_or_else(|error| {
                eprintln!("quel-build-shim: {error}");
                BUILD_PREEMPTED_EXIT_CODE
            }),
    )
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

    #[cfg(target_os = "linux")]
    #[test]
    fn namespace_scan_distinguishes_empty_unknown_and_foreign_members() {
        use std::fs;
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let scan = || collect_pid_ns_members(&root, "pid:[123]", 42);
        assert!(scan().is_err());
        fs::create_dir(&root).unwrap();
        assert!(scan().unwrap().is_empty());
        let member = root.join("45");
        fs::create_dir_all(member.join("ns")).unwrap();
        assert!(scan().is_err());
        let status = member.join("status");
        fs::write(&status, "NSpid: 45 1\nUid: 42 42 42 42\n").unwrap();
        assert!(scan().is_err());
        let link = member.join("ns/pid");
        std::os::unix::fs::symlink("pid:[321]", &link).unwrap();
        assert!(scan().unwrap().is_empty());
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("pid:[123]", &link).unwrap();
        assert_eq!(scan().unwrap(), [45]);
        fs::write(&status, "NSpid: 45 1\nUid: 42 99 42 42\n").unwrap();
        assert!(scan().is_err());
        fs::write(&status, "NSpid: 45 1\n").unwrap();
        assert!(scan().is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn pinned_scope_never_targets_replacement() {
        use std::fs;
        assert!(PeerContainment::verified_scope(std::process::id() as i32).is_none());
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = root.join("warden-test.scope");
        fs::create_dir_all(&path).unwrap();
        let scope = PeerContainment::WardenCgroup(fs::File::open(&path).unwrap());
        fs::rename(&path, root.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        let canary = path.join("cgroup.kill");
        fs::write(&canary, "unchanged").unwrap();
        assert!(scope.terminate_and_verify_empty().await.is_err());
        assert_eq!(fs::read_to_string(canary).unwrap(), "unchanged");
        fs::remove_dir_all(root).unwrap();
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
