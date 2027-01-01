//! Runtime-agnostic shared Warden-sandboxed daemon pool.
//!
//! The pool owns the common daemon lifecycle for every agent CLI that can run as a long-lived
//! server or ACP process:
//! - isolation key = `(runtime_id, canonical workspace root, sandbox network mode, policy hash)`
//! - coalesced single startup per key (parallel first turns wait on one startup lock)
//! - idle cgroup v2 `memory.reclaim` through [`crate::runtime::memory_governor::MemoryGovernor`]
//! - idle TTL shutdown and `shutdown_all()` cleanup on TUI/CLI exit
//!
//! `DaemonProtocol::OpenCodeHttpSse` is the first full implementation (HTTP/SSE client in
//! `opencode_pool.rs`). `AcpJsonRpc` and `OpenAiCompatHttp` share the exact same lifecycle and
//! can be plugged in for current/future CLIs through the built-in protocol launchers or
//! [`WorkspaceDaemonPool::register_launcher`].

use super::memory_governor::{AgentKind, global_memory_governor};
use super::*;
use rand::Rng;
use rand::distributions::Alphanumeric;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::{Mutex as AsyncMutex, broadcast, mpsc, oneshot};

/// Idle TTL before a pooled daemon is shut down. `QUEL_IDLE_TTL_S` is the generic variable;
/// the old opencode-specific variable remains accepted for compatibility.
pub const IDLE_TTL_ENV: &str = "QUEL_IDLE_TTL_S";
pub const LEGACY_IDLE_TTL_ENV: &str = "QUEL_OPENCODE_IDLE_TTL_S";
pub const DEFAULT_IDLE_TTL_S: u64 = 600;
pub const MAX_DAEMONS_ENV: &str = "QUEL_POOL_MAX_DAEMONS";
pub const DEFAULT_MAX_DAEMONS: usize = 8;

fn env_secs(name: &str) -> Option<u64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
}

fn env_max_daemons() -> usize {
    env_secs(MAX_DAEMONS_ENV)
        .map(|v| v as usize)
        .unwrap_or(DEFAULT_MAX_DAEMONS)
        .max(1)
}

/// Append a pool/daemon lifecycle message to Quel's log file. Never write to stdout/stderr:
/// the TUI owns the alternate screen and raw prints corrupt its borders.
pub(crate) fn pool_log(message: impl AsRef<str>) {
    let line = crate::context::output_compressor::redact_secrets(message.as_ref());
    #[cfg(not(test))]
    {
        use std::io::Write;
        let base = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
            .unwrap_or_else(|| std::env::temp_dir().join("quel-state"));
        let dir = base.join("quel").join("logs");
        if std::fs::create_dir_all(&dir).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
            }
            let path = dir.join("pool.log");
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).append(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            if let Ok(mut file) = opts.open(&path) {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
                let _ = writeln!(
                    file,
                    "{} {line}",
                    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z")
                );
            }
        }
    }
    #[cfg(test)]
    {
        let _ = line;
    }
}

pub(crate) fn env_flag_disabled(name: &str) -> Option<bool> {
    std::env::var(name).ok().map(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        )
    })
}

/// Generic daemon pool switch. `QUEL_DAEMON_POOL` overrides the legacy
/// `QUEL_OPENCODE_POOL` switch so existing opencode opt-outs still work.
pub fn daemon_pool_enabled() -> bool {
    match env_flag_disabled("QUEL_DAEMON_POOL") {
        Some(disabled) => !disabled,
        None => !env_flag_disabled(super::opencode_pool::POOL_ENV).unwrap_or(false),
    }
}

fn env_runtime_key(runtime_id: &str) -> String {
    runtime_id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Result of routing a turn through the shared daemon pool.
pub enum PoolDispatchOutcome {
    Done(String),
    /// Pool could not start/healthcheck; caller falls back to standalone CLI.
    Unavailable(String),
}

/// Wire protocol spoken by a pooled daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DaemonProtocol {
    /// OpenCode v2 HTTP API + `/api/event` Server-Sent Events (first full implementation).
    OpenCodeHttpSse,
    /// Agent Client Protocol JSON-RPC over stdio (`gemini --acp`, `devin acp`, custom ACP CLIs).
    AcpJsonRpc,
    /// OpenAI-compatible HTTP server (for CLIs that expose a local `/v1/*` daemon).
    OpenAiCompatHttp,
}

impl DaemonProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenCodeHttpSse => "opencode-http-sse",
            Self::AcpJsonRpc => "acp-jsonrpc",
            Self::OpenAiCompatHttp => "openai-compat-http",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "opencode-http-sse" | "opencode" | "http-sse" => Some(Self::OpenCodeHttpSse),
            "acp-jsonrpc" | "acp" | "jsonrpc" => Some(Self::AcpJsonRpc),
            "openai-compat-http" | "openai-compat" | "openai" => Some(Self::OpenAiCompatHttp),
            _ => None,
        }
    }

    /// Resolve the daemon protocol for `runtime_id`.
    ///
    /// Built-ins: `opencode` => OpenCode HTTP+SSE; `gemini`/`devin` => ACP JSON-RPC.
    /// Any current/future/custom CLI can opt in without code changes with
    /// `QUEL_DAEMON_PROTOCOL_<RUNTIME>=acp-jsonrpc|openai-compat-http|opencode-http-sse`
    /// (per-runtime variable, or global `QUEL_DAEMON_PROTOCOL` fallback).
    pub fn for_runtime(runtime_id: &str) -> Option<Self> {
        let lower = runtime_id.trim().to_ascii_lowercase();
        let env_key = format!("QUEL_DAEMON_PROTOCOL_{}", env_runtime_key(&lower));
        if let Ok(v) = std::env::var(&env_key)
            && let Some(p) = Self::parse(&v)
        {
            return Some(p);
        }
        match lower.as_str() {
            "opencode" => Some(Self::OpenCodeHttpSse),
            "gemini" | "devin" | "devin acp" => Some(Self::AcpJsonRpc),
            _ => {
                if let Some(cfg) = super::custom_registry::custom_agent_config(&lower)
                    && cfg.output_mode == super::custom_registry::CustomOutputMode::Acp
                {
                    return Some(Self::AcpJsonRpc);
                }
                std::env::var("QUEL_DAEMON_PROTOCOL")
                    .ok()
                    .and_then(|v| Self::parse(&v))
            }
        }
    }
}

/// Stable hash of the policy fields that affect sandbox isolation (command and run-id excluded).
fn policy_fingerprint(policy: &WardenPolicySpec) -> String {
    use sha2::{Digest, Sha256};
    let mut clone = policy.clone();
    clone.command.clear();
    let yaml = format!("{}:{}", policy.run_shell, clone.to_yaml());
    format!("{:x}", Sha256::digest(yaml.as_bytes()))
}

/// Strict isolation key for a pooled daemon.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PoolKey {
    pub runtime_id: String,
    pub workspace_root: PathBuf,
    pub network_mode: SandboxNetworkMode,
    pub policy_fingerprint: String,
}

impl PoolKey {
    pub(super) fn scoped(mut self, sandbox: &CliSandbox) -> Self {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::MetadataExt;
        let identity = self
            .workspace_root
            .metadata()
            .ok()
            .map(|m| (m.dev(), m.ino(), m.uid()));
        let scope = format!(
            "{}:{}:{:?}:{:?}:{:?}",
            policy_fingerprint(&sandbox.policy),
            self.policy_fingerprint,
            sandbox.pool_owner,
            identity,
            super::custom_registry::custom_agent_config(&self.runtime_id)
        );
        let mut digest = Sha256::new();
        digest.update(scope);
        // A refreshed account or a replaced config mount must miss a live daemon
        // even when the workspace and YAML capabilities are unchanged.
        if let Some(profile) = runtime_descriptor(&self.runtime_id) {
            for name in profile.allow_env.iter().copied().chain(["HOME", "PATH"]) {
                digest.update(name.as_bytes());
                if let Some(value) = std::env::var_os(name) {
                    digest.update(value.as_encoded_bytes());
                }
                digest.update([0]);
            }
            for dir in profile.home_dirs {
                let path = super::custom_registry::resolve_config_dir(dir);
                for file in [
                    "",
                    "auth.json",
                    ".credentials.json",
                    "oauth_creds.json",
                    "subscription_credentials.json",
                    "settings.json",
                    "config.toml",
                ] {
                    let input = if file.is_empty() {
                        path.clone()
                    } else {
                        path.join(file)
                    };
                    let stamp = input
                        .symlink_metadata()
                        .ok()
                        .map(|m| (m.dev(), m.ino(), m.uid(), m.ctime(), m.ctime_nsec()));
                    digest.update(format!("{stamp:?}"));
                }
            }
        }
        self.policy_fingerprint = format!("{:x}", digest.finalize());
        self
    }

    /// OpenCode-compatible constructor (runtime_id = `"opencode"`).
    pub fn new(
        workspace_root: &Path,
        network_mode: SandboxNetworkMode,
        policy: &WardenPolicySpec,
    ) -> Self {
        Self::for_runtime("opencode", workspace_root, network_mode, policy)
    }

    /// Generic constructor: key = (runtime_id, canonical workspace, network mode, policy hash).
    pub fn for_runtime(
        runtime_id: &str,
        workspace_root: &Path,
        network_mode: SandboxNetworkMode,
        policy: &WardenPolicySpec,
    ) -> Self {
        let canonical =
            std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
        Self {
            runtime_id: runtime_id.trim().to_ascii_lowercase(),
            workspace_root: canonical,
            network_mode,
            policy_fingerprint: policy_fingerprint(policy),
        }
    }

    pub fn protocol(&self) -> Option<DaemonProtocol> {
        DaemonProtocol::for_runtime(&self.runtime_id)
    }
}

pub type LaunchFuture = Pin<Box<dyn Future<Output = anyhow::Result<Arc<PooledDaemon>>> + Send>>;
pub type LaunchFn =
    Arc<dyn Fn(PoolKey, CliSandbox, WardenRunner, String) -> LaunchFuture + Send + Sync>;

struct PoolInner {
    entries: StdMutex<HashMap<PoolKey, Arc<DaemonSlot>>>,
    spawn_count: AtomicUsize,
    reaper_started: AtomicBool,
    wake: tokio::sync::Notify,
    max_entries: usize,
    launchers: StdMutex<HashMap<String, LaunchFn>>,
    default_launcher: LaunchFn,
}

struct DaemonSlot {
    startup: AsyncMutex<Option<Arc<PooledDaemon>>>,
}

#[derive(Clone)]
pub struct WorkspaceDaemonPool {
    inner: Arc<PoolInner>,
}

impl Default for WorkspaceDaemonPool {
    fn default() -> Self {
        Self::new()
    }
}

static GLOBAL_WORKSPACE_POOL: LazyLock<WorkspaceDaemonPool> =
    LazyLock::new(WorkspaceDaemonPool::new);

/// Process-wide runtime-agnostic daemon pool used by the TUI, CLI turns, and benchmarks.
pub fn global_workspace_pool() -> &'static WorkspaceDaemonPool {
    &GLOBAL_WORKSPACE_POOL
}

impl WorkspaceDaemonPool {
    pub fn new() -> Self {
        Self::with_launcher(Arc::new(default_launch))
    }

    /// Construct a pool with a custom launcher (used by tests and callers that fully control
    /// daemon startup for a protocol).
    pub(crate) fn with_launcher(launcher: LaunchFn) -> Self {
        Self::with_launcher_and_max(launcher, env_max_daemons())
    }

    fn with_launcher_and_max(launcher: LaunchFn, max_entries: usize) -> Self {
        Self {
            inner: Arc::new(PoolInner {
                entries: StdMutex::new(HashMap::new()),
                spawn_count: AtomicUsize::new(0),
                reaper_started: AtomicBool::new(false),
                wake: tokio::sync::Notify::new(),
                max_entries: max_entries.max(1),
                launchers: StdMutex::new(HashMap::new()),
                default_launcher: launcher,
            }),
        }
    }

    pub fn max_daemons(&self) -> usize {
        self.inner.max_entries
    }

    /// Register a protocol/runtime launcher for a future or custom CLI. The launcher receives
    /// the full [`PoolKey`] (including `runtime_id`) and must return a live [`PooledDaemon`].
    pub fn register_launcher(&self, runtime_id: impl Into<String>, launcher: LaunchFn) {
        let runtime_id = runtime_id.into().trim().to_ascii_lowercase();
        if let Ok(mut launchers) = self.inner.launchers.lock() {
            launchers.insert(runtime_id, launcher);
        }
    }

    fn launcher_for(&self, key: &PoolKey) -> LaunchFn {
        if let Ok(launchers) = self.inner.launchers.lock()
            && let Some(l) = launchers.get(&key.runtime_id)
        {
            return l.clone();
        }
        self.inner.default_launcher.clone()
    }

    /// Number of daemons actually launched by this pool (successful spawns only).
    pub fn spawn_count(&self) -> usize {
        self.inner.spawn_count.load(Ordering::SeqCst)
    }

    pub fn active_daemon_count(&self) -> usize {
        self.inner.entries.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn pids(&self) -> Vec<u32> {
        let slots: Vec<Arc<DaemonSlot>> = self
            .inner
            .entries
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        let mut pids = Vec::new();
        for slot in slots {
            if let Ok(guard) = slot.startup.try_lock()
                && let Some(d) = guard.as_ref()
            {
                pids.push(d.pid);
            }
        }
        pids
    }

    /// Snapshot `(pid, reclaim_freed_bytes, active_turns)` for each live pooled daemon.
    pub fn reclaim_stats(&self) -> Vec<(u32, u64, usize)> {
        let slots: Vec<Arc<DaemonSlot>> = self
            .inner
            .entries
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        let mut out = Vec::new();
        for slot in slots {
            if let Ok(guard) = slot.startup.try_lock()
                && let Some(d) = guard.as_ref()
            {
                out.push((d.pid, d.reclaim_freed_bytes(), d.active_turns()));
            }
        }
        out
    }

    /// Get or start the single daemon for `key`. Concurrent callers for the same key coalesce on
    /// `DaemonSlot::startup` so only one daemon is ever spawned.
    pub async fn get_or_start(
        &self,
        key: &PoolKey,
        sandbox: &CliSandbox,
        runner: &WardenRunner,
    ) -> anyhow::Result<Arc<PooledDaemon>> {
        sandbox.verify_workspace()?;
        let key = &key.clone().scoped(sandbox);
        let slot = {
            let mut map = self
                .inner
                .entries
                .lock()
                .map_err(|_| anyhow::anyhow!("workspace daemon pool map poisoned"))?;
            map.entry(key.clone())
                .or_insert_with(|| {
                    Arc::new(DaemonSlot {
                        startup: AsyncMutex::new(None),
                    })
                })
                .clone()
        };

        let mut guard = slot.startup.lock().await;
        if let Some(existing) = guard.as_ref() {
            if existing.is_alive() {
                existing.touch_activity();
                return Ok(existing.clone());
            }
            existing.shutdown();
            *guard = None;
        }

        let run_id = format!("pool-{}", uuid::Uuid::new_v4());
        let launcher = self.launcher_for(key);
        let daemon = launcher(key.clone(), sandbox.clone(), runner.clone(), run_id).await?;
        self.inner.spawn_count.fetch_add(1, Ordering::SeqCst);
        global_memory_governor().register_agent(
            daemon.pid,
            &key.runtime_id,
            AgentKind::PooledDaemon,
            daemon.active_turns(),
        );
        *guard = Some(daemon.clone());
        drop(guard);

        self.trim_to_limit(Some(key));
        self.inner.wake.notify_one();
        self.ensure_reaper();
        Ok(daemon)
    }

    fn ensure_reaper(&self) {
        if self
            .inner
            .reaper_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            let pool = self.clone();
            tokio::spawn(async move {
                pool.reaper_loop().await;
            });
        }
    }

    async fn reaper_loop(self) {
        let ttl_s = env_secs(IDLE_TTL_ENV)
            .or_else(|| env_secs(LEGACY_IDLE_TTL_ENV))
            .unwrap_or(DEFAULT_IDLE_TTL_S);
        let ttl_ms = ttl_s.saturating_mul(1000);
        loop {
            // O2: Sleep until next TTL deadline (or indefinitely when pool is empty) for 0.0% idle CPU.
            let next_wait: Option<Duration> = match self.inner.entries.lock() {
                Ok(m) if m.is_empty() => None,
                Ok(m) => {
                    let now = now_ms();
                    let mut min_rem = ttl_ms.clamp(500, 5_000);
                    for slot in m.values() {
                        if let Ok(guard) = slot.startup.try_lock()
                            && let Some(daemon) = guard.as_ref()
                            && daemon.active_turns() == 0
                        {
                            let last = daemon.last_activity_ms();
                            let rem = last.saturating_add(ttl_ms).saturating_sub(now).max(200);
                            min_rem = min_rem.min(rem);
                        }
                    }
                    Some(Duration::from_millis(min_rem))
                }
                Err(_) => Some(Duration::from_secs(5)),
            };
            match next_wait {
                None => self.inner.wake.notified().await,
                Some(dur) => {
                    tokio::select! {
                        _ = tokio::time::sleep(dur) => {}
                        _ = self.inner.wake.notified() => {}
                    }
                }
            }
            self.trim_to_limit(None);
            let snapshot: Vec<(PoolKey, Arc<DaemonSlot>)> = match self.inner.entries.lock() {
                Ok(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                Err(_) => continue,
            };
            for (key, slot) in snapshot {
                let daemon = {
                    let Ok(guard) = slot.startup.try_lock() else {
                        continue;
                    };
                    guard.as_ref().cloned()
                };
                let Some(daemon) = daemon else {
                    continue;
                };
                if !daemon.is_alive() {
                    self.remove_entry(&key, &daemon);
                    continue;
                }
                if daemon.active_turns() != 0 {
                    continue;
                }
                let now = now_ms();
                let idle_ms = now.saturating_sub(daemon.last_activity_ms());
                // Hot -> Warm/Parked transition: freeze verified idle Quel-owned daemon process
                // group (`SIGSTOP`) + reclaim pages after 45s idle. Never parks active turns or
                // reused PIDs.
                if idle_ms >= 45_000 && !daemon.is_warm_frozen() {
                    daemon.freeze_warm();
                }
                if !daemon.reclaim_attempted.load(Ordering::SeqCst)
                    && let Some(bytes) = global_memory_governor().reclaim_if_idle(daemon.pid, now)
                {
                    daemon.reclaim_attempted.store(true, Ordering::SeqCst);
                    daemon.reclaim_freed_bytes.store(bytes, Ordering::SeqCst);
                    if bytes > 0 {
                        pool_log(format!(
                            "[quel-pool] idle reclaim runtime={} pid={} freed={:.2} MiB",
                            key.runtime_id,
                            daemon.pid,
                            bytes as f64 / (1024.0 * 1024.0)
                        ));
                    }
                }
                if idle_ms >= ttl_s.saturating_mul(1000) {
                    pool_log(format!(
                        "[quel-pool] idle TTL reached ({}s) runtime={} pid={}; shutting down daemon",
                        ttl_s, key.runtime_id, daemon.pid
                    ));
                    self.remove_entry(&key, &daemon);
                }
            }
        }
    }

    /// Remove idle entries until the pool is within its entry limit. Active turns are kept;
    /// the reaper trims any temporary excess after those turns finish.
    fn trim_to_limit(&self, keep_key: Option<&PoolKey>) {
        let max = self.inner.max_entries.max(1);
        loop {
            let mut candidates: Vec<(u64, u64, PoolKey, Arc<PooledDaemon>)> = Vec::new();
            {
                let Ok(map) = self.inner.entries.lock() else {
                    return;
                };
                if map.len() <= max {
                    return;
                }
                for (key, slot) in map.iter() {
                    if keep_key.is_some_and(|keep| keep == key) {
                        continue;
                    }
                    let Ok(guard) = slot.startup.try_lock() else {
                        continue;
                    };
                    let Some(daemon) = guard.as_ref() else {
                        continue;
                    };
                    if daemon.active_turns() != 0 {
                        continue;
                    }
                    candidates.push((
                        daemon.last_activity_ms(),
                        daemon.created_seq,
                        key.clone(),
                        daemon.clone(),
                    ));
                }
            }
            if candidates.is_empty() {
                return;
            }
            candidates.sort_by_key(|(at, seq, _, _)| (*at, *seq));
            let (_, _, key, daemon) = candidates.remove(0);
            pool_log(format!(
                "[quel-pool] entry limit ({} daemons) reaching; evicting idle runtime={} pid={}",
                max, key.runtime_id, daemon.pid
            ));
            if !self.remove_entry(&key, &daemon) {
                // The selected daemon became busy or was already removed; re-scan the pool.
                let len = self.active_daemon_count();
                if len <= max {
                    return;
                }
            }
        }
    }

    fn remove_entry(&self, key: &PoolKey, daemon: &Arc<PooledDaemon>) -> bool {
        if daemon.active_turns() != 0 {
            return false;
        }
        let should_remove = if let Ok(mut map) = self.inner.entries.lock() {
            let remove = match map.get(key) {
                Some(slot) => match slot.startup.try_lock() {
                    Ok(mut guard) => {
                        let same = guard.as_ref().is_some_and(|d| Arc::ptr_eq(d, daemon));
                        if same && daemon.active_turns() == 0 {
                            *guard = None;
                            true
                        } else {
                            false
                        }
                    }
                    Err(_) => false,
                },
                None => true,
            };
            if remove {
                map.remove(key);
            }
            remove
        } else {
            false
        };
        if should_remove {
            daemon.shutdown();
        }
        should_remove
    }

    /// Shut down every pooled daemon cleanly. Call on TUI/CLI exit.
    pub async fn shutdown_all(&self) {
        let slots: Vec<Arc<DaemonSlot>> = match self.inner.entries.lock() {
            Ok(mut map) => map.drain().map(|(_, slot)| slot).collect(),
            Err(_) => Vec::new(),
        };
        for slot in slots {
            let guard = slot.startup.lock().await;
            if let Some(daemon) = guard.as_ref() {
                let pid = daemon.pid;
                let runtime_id = daemon.runtime_id.clone();
                daemon.shutdown();
                if let Some(mut child) = daemon.take_child() {
                    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
                }
                pool_log(format!(
                    "[quel-pool] shutdown runtime={} daemon pid={pid}",
                    runtime_id
                ));
            }
        }
    }
}

/// Authoritative lifecycle state of a Quel-owned [`PooledDaemon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonState {
    Running,
    WarmIdle,
    Parked,
    Stopped,
}

#[derive(Debug, Clone, Copy)]
struct DaemonLifecycle {
    active_turns: usize,
    state: DaemonState,
}

/// A shared pooled daemon (HTTP/SSE opencode server, ACP process, or OpenAI-compatible server).
static NEXT_DAEMON_SEQ: AtomicU64 = AtomicU64::new(1);

pub struct PooledDaemon {
    pub pid: u32,
    pub port: u16,
    pub password: String,
    pub socket_path: PathBuf,
    protocol: DaemonProtocol,
    runtime_id: String,
    http: reqwest::Client,
    alive: Arc<AtomicBool>,
    root_start_time: Option<u64>,
    lifecycle: StdMutex<DaemonLifecycle>,
    last_activity_ms: AtomicU64,
    created_seq: u64,
    reclaim_attempted: AtomicBool,
    reclaim_freed_bytes: AtomicU64,
    events_tx: broadcast::Sender<Value>,
    acp_bridge: StdMutex<Option<Arc<AcpBridge>>>,
    child: StdMutex<Option<tokio::process::Child>>,
    sse_task: StdMutex<Option<tokio::task::JoinHandle<()>>>,
    pub(super) launch_state: std::sync::OnceLock<super::LaunchState>,
    policy_path: StdMutex<Option<PathBuf>>,
    stopped: AtomicBool,
}

impl PooledDaemon {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_events(
        pid: u32,
        port: u16,
        password: String,
        socket_path: PathBuf,
        http: reqwest::Client,
        protocol: DaemonProtocol,
        runtime_id: String,
        events_tx: broadcast::Sender<Value>,
        child: Option<tokio::process::Child>,
        sse_task: Option<tokio::task::JoinHandle<()>>,
    ) -> Arc<Self> {
        let root_start_time = if pid != 0 {
            quel_mux::read_pid_start_time(pid)
        } else {
            None
        };
        Arc::new(Self {
            pid,
            port,
            password,
            socket_path,
            protocol,
            runtime_id,
            http,
            alive: Arc::new(AtomicBool::new(true)),
            root_start_time,
            lifecycle: StdMutex::new(DaemonLifecycle {
                active_turns: 0,
                state: DaemonState::WarmIdle,
            }),
            last_activity_ms: AtomicU64::new(now_ms()),
            created_seq: NEXT_DAEMON_SEQ.fetch_add(1, Ordering::SeqCst),
            reclaim_attempted: AtomicBool::new(false),
            reclaim_freed_bytes: AtomicU64::new(0),
            events_tx,
            acp_bridge: StdMutex::new(None),
            child: StdMutex::new(child),
            sse_task: StdMutex::new(sse_task),
            launch_state: Default::default(),
            policy_path: StdMutex::new(None),
            stopped: AtomicBool::new(false),
        })
    }

    pub fn protocol(&self) -> DaemonProtocol {
        self.protocol
    }

    pub fn runtime_id(&self) -> &str {
        &self.runtime_id
    }

    /// Logical base URL. When the daemon runs inside Warden's unshared network namespace, the
    /// host talks to it over the Unix socket configured on `self.http`; the host part is ignored.
    /// Fake/test daemons without a socket use the ephemeral loopback port directly.
    pub fn base_url(&self) -> String {
        if self.socket_path.as_os_str().is_empty() && self.port != 0 {
            format!("http://127.0.0.1:{}", self.port)
        } else {
            "http://localhost".to_string()
        }
    }

    pub(crate) fn set_policy_path(&self, path: PathBuf) {
        if let Ok(mut guard) = self.policy_path.lock() {
            *guard = Some(path);
        }
    }

    pub(crate) fn set_acp_bridge(&self, bridge: Arc<AcpBridge>) {
        if let Ok(mut guard) = self.acp_bridge.lock() {
            *guard = Some(bridge);
        }
    }

    fn acp_bridge(&self) -> Option<Arc<AcpBridge>> {
        self.acp_bridge.lock().ok().and_then(|g| g.clone())
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn active_turns(&self) -> usize {
        self.lifecycle.lock().map(|g| g.active_turns).unwrap_or(0)
    }

    pub fn daemon_state(&self) -> DaemonState {
        self.lifecycle
            .lock()
            .map(|g| g.state)
            .unwrap_or(DaemonState::Stopped)
    }

    /// Verify that `self.pid` still refers to the exact process instance Quel spawned
    /// (preventing signals/reclaim on a kernel-reused PID). Returns `false` if the PID
    /// exited, was reused, or `self.pid == 0`.
    pub fn verify_owned_pid(&self) -> bool {
        if self.pid == 0 {
            return false;
        }
        if let Some(expected) = self.root_start_time {
            match quel_mux::read_pid_start_time(self.pid) {
                Some(actual) if actual == expected => true,
                _ => {
                    self.alive.store(false, Ordering::SeqCst);
                    false
                }
            }
        } else {
            // Non-Linux or synthetic test daemon without recorded start_time: only trust `child` handle.
            self.child.lock().map(|g| g.is_some()).unwrap_or(false)
        }
    }

    pub fn reclaim_attempted(&self) -> bool {
        self.reclaim_attempted.load(Ordering::SeqCst)
    }

    pub fn reclaim_freed_bytes(&self) -> u64 {
        self.reclaim_freed_bytes.load(Ordering::SeqCst)
    }

    fn last_activity_ms(&self) -> u64 {
        self.last_activity_ms.load(Ordering::SeqCst)
    }

    fn touch_activity(&self) {
        self.last_activity_ms.store(now_ms(), Ordering::SeqCst);
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Value> {
        self.events_tx.subscribe()
    }

    pub(crate) fn alive_flag(&self) -> Arc<AtomicBool> {
        self.alive.clone()
    }

    pub(crate) fn set_sse_task(&self, handle: tokio::task::JoinHandle<()>) {
        if let Ok(mut guard) = self.sse_task.lock() {
            *guard = Some(handle);
        }
    }

    fn take_child(&self) -> Option<tokio::process::Child> {
        self.child.lock().ok().and_then(|mut g| g.take())
    }

    /// Acquire an active-turn guard atomically under `self.lifecycle`: thaws a Parked daemon
    /// (`SIGCONT` after verifying PID ownership) and increments `active_turns` in one critical
    /// section so `freeze_warm()` can never race and stop an active turn.
    pub fn begin_turn(self: &Arc<Self>) -> ActiveTurnGuard {
        if let Ok(mut lc) = self.lifecycle.lock() {
            lc.active_turns = lc.active_turns.saturating_add(1);
            if lc.state == DaemonState::Parked && self.verify_owned_pid() {
                #[cfg(target_os = "linux")]
                unsafe {
                    let _ = libc::kill(-(self.pid as libc::pid_t), libc::SIGCONT);
                }
            }
            if lc.state != DaemonState::Stopped {
                lc.state = DaemonState::Running;
            }
        }
        self.touch_activity();
        self.reclaim_attempted.store(false, Ordering::SeqCst);
        global_memory_governor().turn_started(self.pid);
        ActiveTurnGuard {
            daemon: self.clone(),
        }
    }

    pub fn is_warm_frozen(&self) -> bool {
        self.daemon_state() == DaemonState::Parked
    }

    /// Transition a verified idle Quel-owned daemon from `WarmIdle` -> `Parked` (`SIGSTOP`).
    /// Never freezes active turns, external `ollama` services, or reused PIDs.
    /// Returns `true` if the daemon was parked.
    pub fn freeze_warm(&self) -> bool {
        if self.runtime_id.to_ascii_lowercase().contains("ollama") {
            return false;
        }
        let Ok(mut lc) = self.lifecycle.lock() else {
            return false;
        };
        if lc.active_turns > 0 || lc.state != DaemonState::WarmIdle {
            return false;
        }
        if !self.verify_owned_pid() {
            return false;
        }
        #[cfg(target_os = "linux")]
        unsafe {
            let _ = libc::kill(-(self.pid as libc::pid_t), libc::SIGSTOP);
        }
        lc.state = DaemonState::Parked;
        true
    }

    /// Transition a `Parked` daemon back to `WarmIdle` (`SIGCONT`) after verifying PID ownership.
    pub fn thaw_hot(&self) {
        let Ok(mut lc) = self.lifecycle.lock() else {
            return;
        };
        if lc.state == DaemonState::Parked {
            if self.verify_owned_pid() {
                #[cfg(target_os = "linux")]
                unsafe {
                    let _ = libc::kill(-(self.pid as libc::pid_t), libc::SIGCONT);
                }
            }
            lc.state = if lc.active_turns > 0 {
                DaemonState::Running
            } else {
                DaemonState::WarmIdle
            };
        }
    }

    fn shutdown(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        let was_parked = if let Ok(mut lc) = self.lifecycle.lock() {
            let p = lc.state == DaemonState::Parked;
            lc.state = DaemonState::Stopped;
            p
        } else {
            false
        };
        let owned = self.verify_owned_pid();
        if was_parked && owned {
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = libc::kill(-(self.pid as libc::pid_t), libc::SIGCONT);
            }
        }
        self.alive.store(false, Ordering::SeqCst);
        global_memory_governor().unregister(self.pid);
        if let Ok(mut guard) = self.sse_task.lock()
            && let Some(handle) = guard.take()
        {
            handle.abort();
        }
        if owned && self.child.lock().map(|g| g.is_some()).unwrap_or(false) && self.pid != 0 {
            quel_mux::kill_process_group(self.pid);
        }
        if !self.socket_path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.socket_path);
        }
        if let Ok(mut guard) = self.policy_path.lock()
            && let Some(p) = guard.take()
        {
            let _ = std::fs::remove_file(p);
        }
    }

    #[cfg(test)]
    pub(crate) fn fake(pid: u32, port: u16) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(64);
        Arc::new(Self {
            pid,
            port,
            password: "test".into(),
            socket_path: PathBuf::new(),
            protocol: DaemonProtocol::OpenCodeHttpSse,
            runtime_id: "opencode".into(),
            http: crate::http::shared_http_client().clone(),
            alive: Arc::new(AtomicBool::new(true)),
            root_start_time: None,
            lifecycle: StdMutex::new(DaemonLifecycle {
                active_turns: 0,
                state: DaemonState::WarmIdle,
            }),
            last_activity_ms: AtomicU64::new(now_ms()),
            created_seq: NEXT_DAEMON_SEQ.fetch_add(1, Ordering::SeqCst),
            reclaim_attempted: AtomicBool::new(false),
            reclaim_freed_bytes: AtomicU64::new(0),
            events_tx,
            acp_bridge: StdMutex::new(None),
            child: StdMutex::new(None),
            sse_task: StdMutex::new(None),
            launch_state: Default::default(),
            policy_path: StdMutex::new(None),
            stopped: AtomicBool::new(false),
        })
    }

    #[cfg(test)]
    pub(crate) fn fake_with_start_time(pid: u32, port: u16, start_time: Option<u64>) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(64);
        Arc::new(Self {
            pid,
            port,
            password: "test".into(),
            socket_path: PathBuf::new(),
            protocol: DaemonProtocol::OpenCodeHttpSse,
            runtime_id: "opencode".into(),
            http: crate::http::shared_http_client().clone(),
            alive: Arc::new(AtomicBool::new(true)),
            root_start_time: start_time,
            lifecycle: StdMutex::new(DaemonLifecycle {
                active_turns: 0,
                state: DaemonState::WarmIdle,
            }),
            last_activity_ms: AtomicU64::new(now_ms()),
            created_seq: NEXT_DAEMON_SEQ.fetch_add(1, Ordering::SeqCst),
            reclaim_attempted: AtomicBool::new(false),
            reclaim_freed_bytes: AtomicU64::new(0),
            events_tx,
            acp_bridge: StdMutex::new(None),
            child: StdMutex::new(None),
            sse_task: StdMutex::new(None),
            launch_state: Default::default(),
            policy_path: StdMutex::new(None),
            stopped: AtomicBool::new(false),
        })
    }
}

pub struct ActiveTurnGuard {
    daemon: Arc<PooledDaemon>,
}

impl Drop for ActiveTurnGuard {
    fn drop(&mut self) {
        self.daemon.touch_activity();
        if let Ok(mut lc) = self.daemon.lifecycle.lock() {
            lc.active_turns = lc.active_turns.saturating_sub(1);
            if lc.active_turns == 0 && lc.state == DaemonState::Running {
                lc.state = DaemonState::WarmIdle;
            }
        }
        global_memory_governor().turn_finished(self.daemon.pid);
    }
}

fn default_launch(
    key: PoolKey,
    sandbox: CliSandbox,
    runner: WardenRunner,
    run_id: String,
) -> LaunchFuture {
    Box::pin(async move {
        match key.protocol() {
            Some(DaemonProtocol::OpenCodeHttpSse) => {
                super::opencode_pool::launch_opencode_daemon(key, sandbox, runner, run_id).await
            }
            Some(protocol @ (DaemonProtocol::AcpJsonRpc | DaemonProtocol::OpenAiCompatHttp)) => {
                launch_generic_protocol_daemon(key, sandbox, runner, run_id, protocol).await
            }
            None => anyhow::bail!(
                "no shared daemon protocol configured for runtime `{}` (set QUEL_DAEMON_PROTOCOL_{} or register a launcher)",
                key.runtime_id,
                env_runtime_key(&key.runtime_id)
            ),
        }
    })
}

fn env_args(runtime_id: &str) -> Option<Vec<String>> {
    let upper = env_runtime_key(runtime_id);
    let raw = std::env::var(format!("QUEL_{upper}_DAEMON_ARGS"))
        .ok()
        .or_else(|| std::env::var("QUEL_DAEMON_ARGS").ok())?;
    let args: Vec<String> = raw.split_whitespace().map(str::to_string).collect();
    (!args.is_empty()).then_some(args)
}

fn env_bin(runtime_id: &str) -> Option<PathBuf> {
    let upper = env_runtime_key(runtime_id);
    [
        format!("QUEL_{upper}_DAEMON_BIN"),
        "QUEL_DAEMON_BIN".to_string(),
    ]
    .into_iter()
    .find_map(|key| {
        std::env::var(key)
            .ok()
            .map(|p| PathBuf::from(p.trim()))
            .filter(|p| is_executable_file(p) && !is_mise_shim_path(p))
    })
}

fn resolve_runtime_binary(runtime_id: &str) -> Option<PathBuf> {
    env_bin(runtime_id).or_else(|| {
        runtime_descriptor(runtime_id)
            .and_then(|d| d.binaries.iter().find_map(|b| find_in_path(b)))
            .or_else(|| find_in_path(runtime_id))
    })
}

fn pick_free_port() -> anyhow::Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

fn random_password() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect()
}

/// `apply_runtime_profile` mounts runtime state under `$HOME/.local/share`, `$HOME/.config`,
/// `$HOME/.cache`, and `$HOME/.local/state`. Point the sandboxed child at those same paths even
/// when the host process launched with custom XDG_* overrides; otherwise runtimes look in an
/// unmounted XDG path and lose credentials/config (e.g. Devin reports "Please log in").
fn apply_home_xdg_env(cmd: &mut tokio::process::Command) {
    let Some(home) = dirs::home_dir() else {
        return;
    };
    for (key, rel) in [
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CACHE_HOME", ".cache"),
        ("XDG_STATE_HOME", ".local/state"),
    ] {
        let dir = home.join(rel);
        if dir.is_dir() {
            cmd.env(key, dir);
        }
    }
}

/// Launch an ACP JSON-RPC or OpenAI-compatible HTTP daemon inside the same Warden sandbox
/// policy/profile used by the CLI. This shares startup coalescing, idle reclaim, idle TTL
/// shutdown and `shutdown_all()` with the OpenCode protocol.
fn launch_generic_protocol_daemon(
    key: PoolKey,
    sandbox: CliSandbox,
    runner: WardenRunner,
    run_id: String,
    protocol: DaemonProtocol,
) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Arc<PooledDaemon>>> + Send>> {
    launch_generic_protocol_daemon_with_args(key, sandbox, runner, run_id, protocol, None)
}

fn launch_generic_protocol_daemon_with_args(
    key: PoolKey,
    sandbox: CliSandbox,
    runner: WardenRunner,
    run_id: String,
    protocol: DaemonProtocol,
    args_override: Option<Vec<String>>,
) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Arc<PooledDaemon>>> + Send>> {
    Box::pin(async move {
        if protocol == DaemonProtocol::OpenAiCompatHttp
            && !sandbox.policy.run_shell
            && sandbox.policy.write_paths.is_empty()
        {
            anyhow::bail!(
                "Unsupported read-only HTTP daemon launch for `{}`: requires a planning adapter or ACP permission checks",
                key.runtime_id
            );
        }
        runner
            .preflight()
            .await
            .map_err(|e| anyhow::anyhow!("warden preflight failed: {e}"))?;
        let bin = resolve_runtime_binary(&key.runtime_id)
            .ok_or_else(|| anyhow::anyhow!("`{}` is not installed on PATH", key.runtime_id))?;
        let port = if protocol == DaemonProtocol::OpenAiCompatHttp {
            pick_free_port()?
        } else {
            0
        };
        let mut args = args_override.unwrap_or_else(|| {
            env_args(&key.runtime_id).unwrap_or_else(|| match protocol {
                DaemonProtocol::AcpJsonRpc => {
                    match quel_mux::resolve_cli_transport(&key.runtime_id) {
                        quel_mux::TransportKind::NativeAcp { args, .. } => args,
                        quel_mux::TransportKind::PtyFallback { .. } => vec!["--acp".to_string()],
                    }
                }
                DaemonProtocol::OpenAiCompatHttp => Vec::new(),
                DaemonProtocol::OpenCodeHttpSse => unreachable!(),
            })
        });
        if protocol == DaemonProtocol::OpenAiCompatHttp && args.is_empty() {
            anyhow::bail!(
                "OpenAiCompatHttp daemon for `{}` needs QUEL_{}_DAEMON_ARGS (use {{port}} as placeholder)",
                key.runtime_id,
                env_runtime_key(&key.runtime_id)
            );
        }
        for arg in &mut args {
            *arg = arg.replace("{port}", &port.to_string());
        }

        let mut spec = sandbox.policy.clone();
        spec.mask_secrets = true;
        for mask in WardenRunner::collect_worktree_secret_masks(&key.workspace_root) {
            if !spec.mask_paths.contains(&mask) {
                spec.mask_paths.push(mask);
            }
        }
        for wt in &sandbox.policy.write_paths {
            for mask in WardenRunner::collect_worktree_secret_masks(wt) {
                if !spec.mask_paths.contains(&mask) {
                    spec.mask_paths.push(mask);
                }
            }
        }
        let state = super::LaunchState::new(&key.runtime_id)?;
        let real_bin = std::fs::canonicalize(&bin).unwrap_or_else(|_| bin.clone());
        super::apply_runtime_profile(&key.runtime_id, &real_bin, sandbox.network_mode, &mut spec);
        for env_key in ["CARGO_BUILD_JOBS", "NODE_OPTIONS"] {
            if !spec.allow_env.iter().any(|e| e == env_key) {
                spec.allow_env.push(env_key.to_string());
            }
        }

        let socket_path = if protocol == DaemonProtocol::OpenAiCompatHttp {
            let bridge = super::opencode_pool::find_bridge_bin().ok_or_else(|| {
                anyhow::anyhow!(
                    "pool bridge helper not found (build `quel-pool-bridge` or the `quel` binary)"
                )
            })?;
            let real_bridge = std::fs::canonicalize(&bridge).unwrap_or(bridge);
            if let Some(clean) = canonicalize_mount_path(&real_bridge)
                && !spec.read_paths.contains(&clean)
            {
                spec.read_paths.push(clean);
            }
            // Keep the bridge socket in a short private directory and mount only that
            // directory into Warden; custom runtimes do not get OpenCode's cache mount.
            let socket_path = state.path().join("bridge.sock");
            spec.command = vec![
                real_bridge.to_string_lossy().into_owned(),
                "__opencode_pool_bridge".to_string(),
                "--socket".to_string(),
                socket_path.to_string_lossy().into_owned(),
                "--port".to_string(),
                port.to_string(),
                "--".to_string(),
                real_bin.to_string_lossy().into_owned(),
            ]
            .into_iter()
            .chain(args.iter().cloned())
            .collect();
            Some(socket_path)
        } else {
            spec.command = std::iter::once(real_bin.to_string_lossy().into_owned())
                .chain(args.iter().cloned())
                .collect();
            None
        };
        state.finish(&sandbox, &mut spec, &key.runtime_id)?;
        let (mut cmd, policy_path) = runner.build_run_command_presanitized(&run_id, &mut spec)?;

        cmd.current_dir(&key.workspace_root)
            .env("NO_PROXY", "127.0.0.1,localhost,::1")
            .env("no_proxy", "127.0.0.1,localhost,::1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_home_xdg_env(&mut cmd);
        state.configure(&mut cmd, &key.runtime_id, &sandbox.policy);
        if protocol == DaemonProtocol::AcpJsonRpc {
            // Keep stdin open via the child handle so the ACP process stays alive while idle.
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        apply_protective_child_env(&mut cmd);
        #[cfg(target_os = "linux")]
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                let _ = libc::syscall(
                    libc::SYS_ioprio_set,
                    1 as libc::c_long,
                    0 as libc::c_long,
                    (3u32 << 13) as libc::c_long,
                );
                Ok(())
            });
        }
        #[cfg(unix)]
        cmd.process_group(0);

        let mut child = cmd.spawn().map_err(|e| {
            runner.invalidate_preflight_cache();
            let _ = std::fs::remove_file(&policy_path);
            anyhow::anyhow!("spawn `{}` daemon failed: {e}", key.runtime_id)
        })?;
        let pid = child.id().unwrap_or(0);
        let logs: Arc<StdMutex<VecDeque<String>>> =
            Arc::new(StdMutex::new(VecDeque::with_capacity(32)));
        fn push_log(logs: &Arc<StdMutex<VecDeque<String>>>, tag: &str, line: String) {
            if let Ok(mut g) = logs.lock() {
                if g.len() >= 32 {
                    g.pop_front();
                }
                g.push_back(format!("{tag}: {line}"));
            }
        }
        fn logs_tail(logs: &Arc<StdMutex<VecDeque<String>>>) -> String {
            logs.lock()
                .map(|g| g.iter().cloned().collect::<Vec<_>>().join(" | "))
                .unwrap_or_default()
        }
        // ACP speaks JSON-RPC over the child's stdin/stdout, so keep those streams for the
        // protocol bridge instead of draining stdout into the log tail.
        let mut acp_stdio: Option<(ChildStdin, ChildStdout)> = None;
        if protocol == DaemonProtocol::AcpJsonRpc
            && let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take())
        {
            acp_stdio = Some((stdin, stdout));
        } else if let Some(stdout) = child.stdout.take() {
            let logs = logs.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    push_log(&logs, "out", line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let logs = logs.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    push_log(&logs, "err", line);
                }
            });
        }

        let (events_tx, _) = broadcast::channel(256);
        let password = if protocol == DaemonProtocol::OpenAiCompatHttp {
            random_password()
        } else {
            String::new()
        };
        let http = match socket_path.as_ref() {
            Some(sock) => reqwest::Client::builder()
                .unix_socket(sock.clone())
                .build()
                .map_err(|e| anyhow::anyhow!("build unix-socket HTTP client: {e}"))?,
            None => crate::http::shared_http_client().clone(),
        };

        if protocol == DaemonProtocol::AcpJsonRpc {
            // Readiness-driven check instead of a blind 200ms sleep: yield once so immediate
            // spawn errors surface without stalling healthy ACP startups.
            tokio::task::yield_now().await;
            if let Ok(Some(status)) = child.try_wait() {
                let _ = std::fs::remove_file(&policy_path);
                let tail = logs_tail(&logs);
                anyhow::bail!(
                    "`{}` ACP daemon exited early ({status}): {}",
                    key.runtime_id,
                    tail.chars().take(500).collect::<String>()
                );
            }
        } else {
            // OpenAI-compatible HTTP server: wait for `/v1/models` through the Unix bridge.
            let base = "http://localhost";
            let health_timeout = Duration::from_secs(30);
            let deadline = Instant::now() + health_timeout;
            let mut ready = false;
            let mut poll_attempt: u32 = 0;
            loop {
                if let Ok(Some(status)) = child.try_wait() {
                    if let Some(s) = &socket_path {
                        let _ = std::fs::remove_file(s);
                    }
                    let _ = std::fs::remove_file(&policy_path);
                    let tail = logs_tail(&logs);
                    anyhow::bail!(
                        "`{}` HTTP daemon exited early ({status}): {}",
                        key.runtime_id,
                        tail.chars().take(500).collect::<String>()
                    );
                }
                if let Ok(resp) = http
                    .get(format!("{base}/v1/models"))
                    .timeout(Duration::from_millis(800))
                    .send()
                    .await
                    && resp.status().is_success()
                {
                    ready = true;
                    break;
                }
                if Instant::now() >= deadline {
                    break;
                }
                tokio::time::sleep(super::adaptive_health_backoff(poll_attempt)).await;
                poll_attempt = poll_attempt.saturating_add(1);
            }
            if !ready {
                quel_mux::kill_process_group(pid);
                if let Some(s) = &socket_path {
                    let _ = std::fs::remove_file(s);
                }
                let _ = std::fs::remove_file(&policy_path);
                let tail = logs_tail(&logs);
                anyhow::bail!(
                    "`{}` HTTP daemon health check timed out after {}s (pid={pid}): {}",
                    key.runtime_id,
                    health_timeout.as_secs(),
                    tail.chars().take(500).collect::<String>()
                );
            }
        }

        let daemon = PooledDaemon::new_with_events(
            pid,
            port,
            password,
            socket_path.unwrap_or_default(),
            http,
            protocol,
            key.runtime_id.clone(),
            events_tx.clone(),
            Some(child),
            None,
        );
        if let Some((stdin, stdout)) = acp_stdio {
            let bridge = AcpBridge::new(stdin, stdout, events_tx, daemon.alive_flag());
            daemon.set_acp_bridge(Arc::new(bridge));
        }
        let _ = daemon.launch_state.set(state);
        daemon.set_policy_path(policy_path);
        Ok(daemon)
    })
}

/// Shared ACP JSON-RPC client attached to a pooled ACP daemon process.
///
/// One reader task routes response messages to pending RPC waiters, broadcasts
/// `session/update` notifications, and answers agent-to-client requests so the ACP process
/// never blocks while idle between turns.
type AcpResult = std::result::Result<Value, String>;
type PendingAcpRequests = Arc<StdMutex<HashMap<u64, oneshot::Sender<AcpResult>>>>;

#[derive(Debug, Clone)]
struct AcpClientPolicy {
    worktree: PathBuf,
    allow_write: bool,
    allow_shell: bool,
}

impl Default for AcpClientPolicy {
    fn default() -> Self {
        Self {
            worktree: PathBuf::new(),
            allow_write: false,
            allow_shell: false,
        }
    }
}

pub struct AcpBridge {
    stdin_tx: mpsc::UnboundedSender<String>,
    pending: PendingAcpRequests,
    next_id: AtomicU64,
    init_lock: AsyncMutex<Option<quel_mux::AcpCapabilities>>,
    client_policy: Arc<StdMutex<AcpClientPolicy>>,
}

impl AcpBridge {
    pub(crate) fn new(
        stdin: ChildStdin,
        stdout: ChildStdout,
        events_tx: broadcast::Sender<Value>,
        alive: Arc<AtomicBool>,
    ) -> Self {
        let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            let mut stdin = stdin;
            while let Some(line) = stdin_rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        let pending: PendingAcpRequests = Arc::new(StdMutex::new(HashMap::new()));
        let pending_reader = pending.clone();
        let reply_tx = stdin_tx.clone();
        let client_policy = Arc::new(StdMutex::new(AcpClientPolicy::default()));
        let policy_reader = client_policy.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                let has_method = val.get("method").and_then(|v| v.as_str());
                let id = val.get("id").cloned();
                if let Some(method) = has_method {
                    if let Some(req_id) = id {
                        let policy = policy_reader.lock().map(|g| g.clone()).unwrap_or_default();
                        let params = val.get("params").cloned().unwrap_or(Value::Null);
                        let body = handle_acp_client_request(req_id, method, &params, &policy);
                        let _ = reply_tx.send(format!("{body}\n"));
                    } else {
                        let _ = events_tx.send(val);
                    }
                    continue;
                }
                if let Some(resp_id) = id.as_ref().and_then(|v| v.as_u64())
                    && let Ok(mut map) = pending_reader.lock()
                    && let Some(waiter) = map.remove(&resp_id)
                {
                    let result = if let Some(err) = val.get("error") {
                        Err(format!("ACP error: {err}"))
                    } else {
                        Ok(val.get("result").cloned().unwrap_or(Value::Null))
                    };
                    let _ = waiter.send(result);
                }
            }
            alive.store(false, Ordering::SeqCst);
            if let Ok(mut map) = pending_reader.lock() {
                for (_, waiter) in map.drain() {
                    let _ = waiter.send(Err("ACP daemon exited".to_string()));
                }
            }
        });

        Self {
            stdin_tx,
            pending,
            next_id: AtomicU64::new(1),
            init_lock: AsyncMutex::new(None),
            client_policy,
        }
    }

    pub(crate) fn set_client_policy(
        &self,
        worktree: PathBuf,
        allow_write: bool,
        allow_shell: bool,
    ) {
        if let Ok(mut guard) = self.client_policy.lock() {
            *guard = AcpClientPolicy {
                worktree,
                allow_write,
                allow_shell,
            };
        }
    }
}

// ACP callbacks execute in the host process. Pin each directory before opening
// the next component and check the file before truncating any existing content.
fn open_acp_file(worktree: &Path, raw: &str, write: bool) -> std::io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags, mkdirat, openat};
    use std::io::ErrorKind::PermissionDenied;
    use std::os::unix::fs::MetadataExt;
    let path = Path::new(raw.trim());
    let relative = if path.is_absolute() {
        path.strip_prefix(worktree).map_err(|_| PermissionDenied)?
    } else {
        path
    };
    if worktree.as_os_str().is_empty()
        || relative.starts_with(".quel/abilities")
        || relative.starts_with(".git")
    {
        return Err(PermissionDenied.into());
    }
    let mut dir = std::fs::File::open(worktree)?;
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let std::path::Component::Normal(name) = component else {
            return Err(PermissionDenied.into());
        };
        if crate::security::warden::is_sensitive_filename(&name.to_string_lossy()) {
            return Err(PermissionDenied.into());
        }
        let flags = OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if components.peek().is_some() {
            if write
                && let Err(e) = mkdirat(&dir, name, Mode::RWXU)
                && e != rustix::io::Errno::EXIST
            {
                return Err(e.into());
            }
            dir = openat(&dir, name, flags | OFlags::DIRECTORY, Mode::empty())?.into();
        } else {
            let access = if write {
                OFlags::WRONLY | OFlags::CREATE
            } else {
                OFlags::RDONLY
            };
            let file =
                std::fs::File::from(openat(&dir, name, flags | access, Mode::RUSR | Mode::WUSR)?);
            let meta = file.metadata()?;
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(PermissionDenied.into());
            }
            return Ok(file);
        }
    }
    Err(PermissionDenied.into())
}

fn handle_acp_client_request(
    req_id: Value,
    method: &str,
    params: &Value,
    policy: &AcpClientPolicy,
) -> Value {
    match method {
        "fs/read_text_file" => {
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            match open_acp_file(&policy.worktree, path, false)
                .and_then(std::io::read_to_string)
                .map_err(|e| format!("read failed: {e}"))
            {
                Ok(mut content) => {
                    let line = params.get("line").and_then(|v| v.as_u64());
                    let limit = params.get("limit").and_then(|v| v.as_u64());
                    if line.is_some() || limit.is_some() {
                        let start = line.unwrap_or(1).saturating_sub(1) as usize;
                        let lines: Vec<&str> = content.lines().collect();
                        let sliced = if let Some(lim) = limit {
                            lines
                                .into_iter()
                                .skip(start)
                                .take(lim as usize)
                                .collect::<Vec<_>>()
                        } else {
                            lines.into_iter().skip(start).collect::<Vec<_>>()
                        };
                        content = sliced.join("\n");
                    }
                    json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": { "content": content }
                    })
                }
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32000, "message": msg }
                }),
            }
        }
        "fs/write_text_file" => {
            if !policy.allow_write {
                return json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32000, "message": "write access denied by permission mode" }
                });
            }
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
            match open_acp_file(&policy.worktree, path, true)
                .and_then(|mut file| {
                    use std::io::Write;
                    file.set_len(0)?;
                    file.write_all(content.as_bytes())
                })
                .map_err(|e| format!("write failed: {e}"))
            {
                Ok(()) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {}
                }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32000, "message": msg }
                }),
            }
        }
        "session/request_permission" => {
            let kind = params
                .get("toolCall")
                .and_then(|tc| tc.get("kind"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let allowed = match kind.as_str() {
                "read" | "search" | "think" | "fetch" => true,
                "edit" | "write" | "delete" | "move" => policy.allow_write,
                _ => policy.allow_shell,
            };
            if allowed
                && let Some(options) = params.get("options").and_then(|v| v.as_array())
                && let Some(opt_id) = options
                    .iter()
                    .find(|o| {
                        matches!(
                            o.get("kind").and_then(|v| v.as_str()),
                            Some("allow_once" | "allow_always")
                        )
                    })
                    .or_else(|| options.first())
                    .and_then(|o| o.get("optionId").and_then(|v| v.as_str()))
            {
                return json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": { "outcome": { "outcome": "selected", "optionId": opt_id } }
                });
            }
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": { "outcome": { "outcome": "cancelled" } }
            })
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32601, "message": format!("client method `{method}` is not supported") }
        }),
    }
}

impl AcpBridge {
    fn send_value(&self, value: Value) -> anyhow::Result<()> {
        let mut line = serde_json::to_string(&value)?;
        line.push('\n');
        self.stdin_tx
            .send(line)
            .map_err(|_| anyhow::anyhow!("ACP daemon stdin is closed"))
    }

    fn start_request(
        &self,
        method: &str,
        params: Value,
    ) -> anyhow::Result<(u64, oneshot::Receiver<AcpResult>)> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, tx);
        }
        if let Err(err) = self.send_value(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        })) {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&id);
            }
            return Err(err);
        }
        Ok((id, rx))
    }

    fn cancel_request(&self, id: u64) {
        if let Ok(mut map) = self.pending.lock() {
            map.remove(&id);
        }
    }

    async fn request(&self, method: &str, params: Value) -> anyhow::Result<Value> {
        let (_, rx) = self.start_request(method, params)?;
        let result = tokio::time::timeout(Duration::from_secs(30), rx)
            .await
            .map_err(|_| anyhow::anyhow!("ACP `{method}` timed out"))?
            .map_err(|_| anyhow::anyhow!("ACP `{method}` response channel closed"))?;
        result.map_err(anyhow::Error::msg)
    }

    fn notify(&self, method: &str, params: Value) -> anyhow::Result<()> {
        self.send_value(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }))
    }

    async fn ensure_initialized(&self) -> anyhow::Result<quel_mux::AcpCapabilities> {
        let mut guard = self.init_lock.lock().await;
        if let Some(caps) = guard.as_ref() {
            return Ok(caps.clone());
        }
        let res = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } },
                    "clientInfo": { "name": "quel", "version": "0.1.0" }
                }),
            )
            .await?;
        let caps = res.get("agentCapabilities").unwrap_or(&Value::Null);
        let sess = caps.get("sessionCapabilities").unwrap_or(&Value::Null);
        let parsed = quel_mux::AcpCapabilities {
            supports_resume: sess.get("resume").is_some_and(|v| !v.is_null()),
            supports_close: sess.get("close").is_some_and(|v| !v.is_null()),
            supports_load_session: caps
                .get("loadSession")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        };
        *guard = Some(parsed.clone());
        Ok(parsed)
    }
}

fn acp_update_to_events(update: &Value, state: &mut HashMap<String, String>) -> Vec<TurnEvent> {
    let kind = update
        .get("sessionUpdate")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let mut events = Vec::new();
    match kind {
        "agent_message_chunk" => {
            if let Some(text) = extract_content_text(update.get("content"))
                && !text.is_empty()
            {
                events.push(TurnEvent::Delta(text));
            }
        }
        "agent_thought_chunk" => {
            if let Some(text) = extract_content_text(update.get("content"))
                && !text.is_empty()
            {
                events.push(TurnEvent::Thinking(text));
            }
        }
        "tool_call" => {
            let id = update
                .get("toolCallId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = update
                .get("title")
                .or_else(|| update.get("kind"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("tool")
                .to_string();
            if !id.is_empty() {
                state.insert(id, name.clone());
            }
            let summary = update
                .get("rawInput")
                .and_then(|v| v.get("command").or_else(|| v.get("path")))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(72)
                .collect();
            events.push(TurnEvent::ToolStarted { name, summary });
        }
        "tool_call_update" => {
            let status = update.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(status, "completed" | "failed") {
                let id = update
                    .get("toolCallId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let name = state
                    .get(id)
                    .cloned()
                    .or_else(|| {
                        update
                            .get("title")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "tool".to_string());
                events.push(TurnEvent::ToolFinished {
                    name,
                    ok: status != "failed",
                    summary: String::new(),
                });
            }
        }
        "plan" => {
            if let Some(entries) = update.get("entries").and_then(|v| v.as_array()) {
                let text: Vec<String> = entries
                    .iter()
                    .filter_map(|e| e.get("content").and_then(|v| v.as_str()))
                    .map(str::to_string)
                    .collect();
                if !text.is_empty() {
                    events.push(TurnEvent::Thinking(format!("Plan:\n{}", text.join("\n"))));
                }
            }
        }
        _ => {}
    }
    events
}

fn extract_content_text(content: Option<&Value>) -> Option<String> {
    let content = content?;
    if let Some(text) = content.get("text").and_then(|v| v.as_str()) {
        return Some(text.to_string());
    }
    if let Some(arr) = content.as_array() {
        let joined = arr
            .iter()
            .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
            .collect::<String>();
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    None
}

fn openai_content_text(content: &Value) -> Option<String> {
    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }
    if let Some(arr) = content.as_array() {
        let joined = arr
            .iter()
            .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
            .collect::<String>();
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    None
}

/// Dispatch a turn through the shared workspace daemon pool for an ACP runtime.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_acp_pooled_with_pool(
    pool: &WorkspaceDaemonPool,
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> anyhow::Result<PoolDispatchOutcome> {
    dispatch_acp_pooled_with_permission(
        pool,
        runner,
        runtime,
        model,
        effort,
        system_prompt,
        user_prompt,
        sandbox,
        crate::models::PermissionMode::AutoAcceptEdits,
        resume_session,
        tx,
        cancel,
    )
    .await
}

/// Dispatch a turn through the shared workspace daemon pool for an ACP runtime with explicit PermissionMode.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_acp_pooled_with_permission(
    pool: &WorkspaceDaemonPool,
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    effort: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    permission_mode: crate::models::PermissionMode,
    resume_session: Option<&str>,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> anyhow::Result<PoolDispatchOutcome> {
    let (scoped, permission_mode) = sandbox.for_mode(permission_mode);
    let sandbox = &scoped;
    let canonical_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    if cancel.is_cancelled() {
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: String::new(),
            })
            .await;
        return Ok(PoolDispatchOutcome::Done(String::new()));
    }
    let key = PoolKey::for_runtime(
        runtime,
        &canonical_cwd,
        sandbox.network_mode,
        &sandbox.policy,
    );
    let daemon = match pool.get_or_start(&key, sandbox, runner).await {
        Ok(d) => d,
        Err(err) => return Ok(PoolDispatchOutcome::Unavailable(err.to_string())),
    };
    let Some(bridge) = daemon.acp_bridge() else {
        return Ok(PoolDispatchOutcome::Unavailable(
            "pooled ACP daemon has no protocol bridge".into(),
        ));
    };
    let allow_write = !matches!(
        permission_mode,
        crate::models::PermissionMode::Plan | crate::models::PermissionMode::Manual
    ) && sandbox.policy.write_paths.contains(&canonical_cwd);
    let allow_shell = matches!(permission_mode, crate::models::PermissionMode::FullAccess)
        && sandbox.policy.run_shell;
    bridge.set_client_policy(canonical_cwd.clone(), allow_write, allow_shell);
    let _ = tx.send(TurnEvent::Spawned { pid: daemon.pid }).await;
    let _turn_guard = daemon.begin_turn();
    // F2: Guard git hooks & config (including linked worktrees) across every pooled ACP turn.
    struct AcpGitHookGuard {
        worktree: PathBuf,
        snap: crate::security::GitHookSnapshot,
    }
    impl Drop for AcpGitHookGuard {
        fn drop(&mut self) {
            let tampered = self.snap.verify_and_restore(&self.worktree);
            if !tampered.is_empty() {
                pool_log(format!(
                    "[security] restored tampered git hooks/config after pooled ACP turn: {tampered:?}"
                ));
            }
        }
    }
    let _git_hook_guard = AcpGitHookGuard {
        worktree: canonical_cwd.clone(),
        snap: crate::security::GitHookSnapshot::capture(&canonical_cwd),
    };

    let caps = match bridge.ensure_initialized().await {
        Ok(c) => c,
        Err(err) => {
            return Ok(PoolDispatchOutcome::Unavailable(format!(
                "ACP initialize failed: {err}"
            )));
        }
    };

    let cwd_str = key.workspace_root.to_string_lossy().to_string();
    let mut resumed = false;
    let mut sid = String::new();
    if let Some(existing) = resume_session.filter(|s| !s.trim().is_empty()) {
        let existing = existing.trim();
        if caps.supports_resume {
            match bridge
                .request(
                    "session/resume",
                    json!({ "sessionId": existing, "cwd": cwd_str, "mcpServers": [] }),
                )
                .await
            {
                Ok(_) => {
                    sid = existing.to_string();
                    resumed = true;
                }
                Err(_) => {
                    // Stale/unresumable session: create a fresh ACP session below.
                }
            }
        } else if caps.supports_load_session {
            match bridge
                .request(
                    "session/load",
                    json!({ "sessionId": existing, "cwd": cwd_str, "mcpServers": [] }),
                )
                .await
            {
                Ok(_) => {
                    sid = existing.to_string();
                    resumed = true;
                }
                Err(_) => {
                    // Stale/unresumable session: create a fresh ACP session below.
                }
            }
        }
    }
    if sid.is_empty() {
        let res = match bridge
            .request("session/new", json!({ "cwd": cwd_str, "mcpServers": [] }))
            .await
        {
            Ok(v) => v,
            Err(err) => {
                return Ok(PoolDispatchOutcome::Unavailable(format!(
                    "ACP session/new failed: {err}"
                )));
            }
        };
        sid = res
            .get("sessionId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if sid.is_empty() {
            return Ok(PoolDispatchOutcome::Unavailable(
                "ACP session/new response has no sessionId".into(),
            ));
        }
        let _ = tx.send(TurnEvent::SessionId(sid.clone())).await;
    } else if !resumed {
        let _ = tx.send(TurnEvent::SessionId(sid.clone())).await;
    }

    let combined_prompt = if system_prompt.trim().is_empty() {
        user_prompt.to_string()
    } else {
        format!(
            "System instructions:\n{system_prompt}\n\nReasoning effort: {effort}\n\nUser request:\n{user_prompt}"
        )
    };

    let dir_label = canonical_cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    let _ = tx
        .send(TurnEvent::ToolStarted {
            name: format!("{runtime}-pool"),
            summary: format!("{} in {dir_label}", daemon.base_url()),
        })
        .await;

    // Subscribe only after session/new or session/load/resume has completed. ACP session/load
    // replays prior conversation history as session/update notifications; subscribing earlier
    // buffers that replay and injects it into this turn's text (Turn N+1 replays Turn N).
    let mut events = daemon.subscribe_events();
    let (prompt_id, mut prompt_rx) = match bridge.start_request(
        "session/prompt",
        json!({
            "sessionId": sid,
            "prompt": [{ "type": "text", "text": combined_prompt }],
        }),
    ) {
        Ok(pair) => pair,
        Err(err) => {
            return Ok(PoolDispatchOutcome::Unavailable(format!(
                "ACP session/prompt write failed: {err}"
            )));
        }
    };
    let mut tool_names: HashMap<String, String> = HashMap::new();
    let mut full_text = String::new();
    let mut alive_tick = tokio::time::interval(Duration::from_secs(2));
    alive_tick.tick().await;
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                let _ = bridge.notify("session/cancel", json!({ "sessionId": sid }));
                bridge.cancel_request(prompt_id);
                let partial = crate::context::output_compressor::redact_secrets(full_text.trim_end());
                let _ = tx.send(TurnEvent::Cancelled { partial_text: partial.clone() }).await;
                return Ok(PoolDispatchOutcome::Done(partial));
            }
            recv = events.recv() => {
                match recv {
                    Ok(val) => {
                        if val.get("method").and_then(|v| v.as_str()) != Some("session/update") {
                            continue;
                        }
                        let params = val.get("params").unwrap_or(&Value::Null);
                        if params.get("sessionId").and_then(|v| v.as_str()) != Some(sid.as_str()) {
                            continue;
                        }
                        let update = params.get("update").unwrap_or(&Value::Null);
                        for ev in acp_update_to_events(update, &mut tool_names) {
                            let ev = crate::security::redact_turn_event(ev);
                            if let TurnEvent::Delta(ref d) = ev {
                                full_text.push_str(d);
                            }
                            let _ = tx.send(ev).await;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => {
                        anyhow::bail!("ACP pooled daemon event stream closed");
                    }
                }
            }
            res = &mut prompt_rx => {
                match res {
                    Ok(Ok(value)) => {
                        let stop = value.get("stopReason").and_then(|v| v.as_str()).unwrap_or("");
                        let trimmed = crate::context::output_compressor::redact_secrets(full_text.trim_end());
                        if stop == "cancelled" {
                            let _ = tx.send(TurnEvent::Cancelled { partial_text: trimmed.clone() }).await;
                            return Ok(PoolDispatchOutcome::Done(trimmed));
                        }
                        if stop == "refusal" && trimmed.is_empty() {
                            anyhow::bail!("ACP prompt refused: {value}");
                        }
                        let _ = tx.send(TurnEvent::ToolFinished {
                            name: format!("{runtime}-pool"),
                            ok: true,
                            summary: format!("Finished `{runtime}` ({model}) in {dir_label} via shared daemon"),
                        }).await;
                        let _ = tx.send(TurnEvent::Finished {
                            full_text: trimmed.clone(),
                            model: format_runtime_model(runtime, model),
                        }).await;
                        return Ok(PoolDispatchOutcome::Done(trimmed));
                    }
                    Ok(Err(err)) => anyhow::bail!(err),
                    Err(_) => anyhow::bail!("ACP prompt response channel closed"),
                }
            }
            _ = alive_tick.tick() => {
                if !daemon.is_alive() {
                    anyhow::bail!("pooled `{runtime}` ACP daemon exited mid-turn");
                }
            }
        }
    }
}

/// Dispatch a turn through the shared workspace daemon pool for an OpenAI-compatible HTTP CLI.
#[allow(clippy::too_many_arguments)]
pub async fn dispatch_openai_compat_pooled_with_pool(
    pool: &WorkspaceDaemonPool,
    runner: &WardenRunner,
    runtime: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    sandbox: &CliSandbox,
    tx: mpsc::Sender<TurnEvent>,
    cancel: CancellationToken,
) -> anyhow::Result<PoolDispatchOutcome> {
    if !sandbox.policy.run_shell && sandbox.policy.write_paths.is_empty() {
        anyhow::bail!(
            "Unsupported read-only HTTP daemon turn for `{}`: requires a planning adapter or ACP permission checks",
            runtime.trim().to_ascii_lowercase()
        );
    }
    let canonical_cwd =
        std::fs::canonicalize(&sandbox.worktree).unwrap_or_else(|_| sandbox.worktree.clone());
    if cancel.is_cancelled() {
        let _ = tx
            .send(TurnEvent::Cancelled {
                partial_text: String::new(),
            })
            .await;
        return Ok(PoolDispatchOutcome::Done(String::new()));
    }
    let key = PoolKey::for_runtime(
        runtime,
        &canonical_cwd,
        sandbox.network_mode,
        &sandbox.policy,
    );
    let daemon = match pool.get_or_start(&key, sandbox, runner).await {
        Ok(d) => d,
        Err(err) => return Ok(PoolDispatchOutcome::Unavailable(err.to_string())),
    };
    let _ = tx.send(TurnEvent::Spawned { pid: daemon.pid }).await;
    let _turn_guard = daemon.begin_turn();
    // F2: Guard git hooks & config (including linked worktrees) across every pooled ACP turn.
    struct AcpGitHookGuard {
        worktree: PathBuf,
        snap: crate::security::GitHookSnapshot,
    }
    impl Drop for AcpGitHookGuard {
        fn drop(&mut self) {
            let tampered = self.snap.verify_and_restore(&self.worktree);
            if !tampered.is_empty() {
                pool_log(format!(
                    "[security] restored tampered git hooks/config after pooled ACP turn: {tampered:?}"
                ));
            }
        }
    }
    let _git_hook_guard = AcpGitHookGuard {
        worktree: canonical_cwd.clone(),
        snap: crate::security::GitHookSnapshot::capture(&canonical_cwd),
    };
    let client = daemon.http().clone();
    let base = daemon.base_url();

    let mut messages = Vec::new();
    if !system_prompt.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": system_prompt }));
    }
    messages.push(json!({ "role": "user", "content": user_prompt }));
    let short_model = strip_runtime_prefix(runtime, model);
    let body = json!({
        "model": if short_model.is_empty() { model } else { short_model },
        "messages": messages,
        "stream": true,
    });

    let dir_label = canonical_cwd
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workspace".into());
    let _ = tx
        .send(TurnEvent::ToolStarted {
            name: format!("{runtime}-pool"),
            summary: format!("{base} in {dir_label}"),
        })
        .await;

    let req_fut = client
        .post(format!("{base}/v1/chat/completions"))
        .timeout(Duration::from_secs(300))
        .json(&body)
        .send();
    let resp = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            let _ = tx.send(TurnEvent::Cancelled { partial_text: String::new() }).await;
            return Ok(PoolDispatchOutcome::Done(String::new()));
        }
        r = req_fut => r,
    };
    let resp = match resp {
        Ok(r) => r,
        Err(err) => {
            return Ok(PoolDispatchOutcome::Unavailable(format!(
                "OpenAI-compatible daemon request failed: {err}"
            )));
        }
    };
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if matches!(status.as_u16(), 404 | 405) {
            return Ok(PoolDispatchOutcome::Unavailable(format!(
                "OpenAI-compatible endpoint HTTP {status}: {}",
                body.trim()
            )));
        }
        anyhow::bail!(
            "OpenAI-compatible daemon failed HTTP {status}: {}",
            body.trim()
        );
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut full_text = String::new();
    if content_type.contains("text/event-stream") || content_type.is_empty() {
        let mut resp = resp;
        let mut parser = super::opencode_pool::SseParser::new();
        let mut done = false;
        while !done {
            let next = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    let partial = full_text.trim_end().to_string();
                    let _ = tx.send(TurnEvent::Cancelled { partial_text: partial.clone() }).await;
                    return Ok(PoolDispatchOutcome::Done(partial));
                }
                chunk = resp.chunk() => chunk,
            };
            match next {
                Ok(Some(bytes)) => {
                    let text = String::from_utf8_lossy(&bytes);
                    for data in parser.feed(&text) {
                        let trimmed = data.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if trimmed == "[DONE]" {
                            done = true;
                            break;
                        }
                        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                            continue;
                        };
                        if let Some(delta) = val
                            .pointer("/choices/0/delta/content")
                            .and_then(openai_content_text)
                            && !delta.is_empty()
                        {
                            let delta = crate::context::output_compressor::redact_secrets(&delta);
                            full_text.push_str(&delta);
                            let _ = tx.send(TurnEvent::Delta(delta)).await;
                        }
                        if let Some(reasoning) = val
                            .pointer("/choices/0/delta/reasoning_content")
                            .and_then(|v| v.as_str())
                            && !reasoning.is_empty()
                        {
                            let reasoning =
                                crate::context::output_compressor::redact_secrets(reasoning);
                            let _ = tx.send(TurnEvent::Thinking(reasoning)).await;
                        }
                        if !content_type.contains("text/event-stream")
                            && let Some(full) = val
                                .pointer("/choices/0/message/content")
                                .and_then(openai_content_text)
                            && !full.is_empty()
                        {
                            let full = crate::context::output_compressor::redact_secrets(&full);
                            full_text.push_str(&full);
                            let _ = tx.send(TurnEvent::Delta(full)).await;
                            done = true;
                        }
                    }
                }
                Ok(None) => done = true,
                Err(err) => {
                    if full_text.is_empty() {
                        return Ok(PoolDispatchOutcome::Unavailable(format!(
                            "OpenAI-compatible stream failed: {err}"
                        )));
                    }
                    anyhow::bail!("OpenAI-compatible stream failed: {err}");
                }
            }
        }
    } else {
        let text = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                let partial = full_text.trim_end().to_string();
                let _ = tx.send(TurnEvent::Cancelled { partial_text: partial.clone() }).await;
                return Ok(PoolDispatchOutcome::Done(partial));
            }
            t = resp.text() => t,
        }
        .unwrap_or_default();
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if let Some(full) = val
                .pointer("/choices/0/message/content")
                .and_then(openai_content_text)
            {
                let full = crate::context::output_compressor::redact_secrets(&full);
                full_text.push_str(&full);
                let _ = tx.send(TurnEvent::Delta(full)).await;
            }
            if let Some(err) = val
                .get("error")
                .and_then(|v| v.get("message"))
                .and_then(|v| v.as_str())
            {
                anyhow::bail!(
                    "OpenAI-compatible daemon error: {}",
                    crate::context::output_compressor::redact_secrets(err)
                );
            }
        } else if !text.trim().is_empty() {
            let safe = crate::context::output_compressor::redact_secrets(text.trim());
            full_text.push_str(&safe);
            let _ = tx.send(TurnEvent::Delta(safe)).await;
        }
    }

    let trimmed = crate::context::output_compressor::redact_secrets(full_text.trim_end());
    let _ = tx
        .send(TurnEvent::ToolFinished {
            name: format!("{runtime}-pool"),
            ok: true,
            summary: format!("Finished `{runtime}` ({model}) in {dir_label} via shared daemon"),
        })
        .await;
    let _ = tx
        .send(TurnEvent::Finished {
            full_text: trimmed.clone(),
            model: format_runtime_model(runtime, model),
        })
        .await;
    Ok(PoolDispatchOutcome::Done(trimmed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn fake_launcher(calls: Arc<AtomicUsize>) -> LaunchFn {
        Arc::new(
            move |key: PoolKey, _sandbox: CliSandbox, _runner: WardenRunner, _run_id: String| {
                let calls = calls.clone();
                Box::pin(async move {
                    let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = key;
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    Ok(PooledDaemon::fake(50_000 + n as u32, 46_000 + n as u16))
                })
            },
        )
    }

    fn tmp_ws(tag: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("quel-ws-pool-test-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[tokio::test]
    async fn workspace_pool_isolates_runtime_workspace_network_and_policy() {
        let ws_a = tmp_ws("a");
        let ws_b = tmp_ws("b");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws_a.clone());
        let mut other_policy = policy.clone();
        other_policy.memory_mb += 1;
        let sb = CliSandbox::new(ws_a.clone(), policy.clone());
        let runner = WardenRunner::new("/nonexistent/warden", ws_a.join("pol"));
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(fake_launcher(calls.clone()));

        let k_oc_dev = PoolKey::for_runtime("opencode", &ws_a, SandboxNetworkMode::Dev, &policy);
        let k_oc_strict =
            PoolKey::for_runtime("opencode", &ws_a, SandboxNetworkMode::Strict, &policy);
        let k_gemini_dev = PoolKey::for_runtime("gemini", &ws_a, SandboxNetworkMode::Dev, &policy);
        let k_oc_ws_b = PoolKey::for_runtime("opencode", &ws_b, SandboxNetworkMode::Dev, &policy);
        let k_oc_policy2 =
            PoolKey::for_runtime("opencode", &ws_a, SandboxNetworkMode::Dev, &other_policy);

        // Same runtime + workspace + network + policy fingerprint -> same key.
        let k_oc_dev_again =
            PoolKey::for_runtime("opencode", &ws_a, SandboxNetworkMode::Dev, &policy);
        assert_eq!(k_oc_dev, k_oc_dev_again);

        let mut pids = Vec::new();
        for key in [
            &k_oc_dev,
            &k_oc_strict,
            &k_gemini_dev,
            &k_oc_ws_b,
            &k_oc_policy2,
        ] {
            pids.push(pool.get_or_start(key, &sb, &runner).await.unwrap().pid);
        }
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(
            pids.len(),
            5,
            "every isolation dimension must get its own daemon"
        );
        assert_eq!(pool.spawn_count(), 5);
        assert_eq!(calls.load(Ordering::SeqCst), 5);
        assert_eq!(pool.active_daemon_count(), 5);

        pool.shutdown_all().await;
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws_a);
        let _ = std::fs::remove_dir_all(&ws_b);
    }

    fn test_sandbox(workspace: &Path) -> (CliSandbox, WardenRunner) {
        let policy = WardenPolicySpec::for_worktree(Vec::new(), workspace.to_path_buf());
        let sb = CliSandbox::new(workspace.to_path_buf(), policy);
        let runner = WardenRunner::new("/nonexistent/warden", workspace.join("pol"));
        (sb, runner)
    }

    fn acp_fake_launcher(calls: Arc<AtomicUsize>) -> LaunchFn {
        Arc::new(
            move |key: PoolKey, _sandbox: CliSandbox, _runner: WardenRunner, _run_id: String| {
                let calls = calls.clone();
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    let script = r#"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"sessionCapabilities":{}}}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"ses_pool"}}\n' "$id"
      ;;
    *'"method":"session/load"'*)
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_pool","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"stale replayed turn one"}}}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_pool","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello from acp pool"}}}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id"
      ;;
  esac
done
"#;
                    let mut cmd = tokio::process::Command::new("sh");
                    cmd.arg("-c")
                        .arg(script)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .kill_on_drop(true);
                    #[cfg(unix)]
                    cmd.process_group(0);
                    let mut child = cmd
                        .spawn()
                        .map_err(|e| anyhow::anyhow!("spawn fake ACP daemon: {e}"))?;
                    let pid = child.id().unwrap_or(0);
                    let stdin = child
                        .stdin
                        .take()
                        .ok_or_else(|| anyhow::anyhow!("fake ACP daemon missing stdin"))?;
                    let stdout = child
                        .stdout
                        .take()
                        .ok_or_else(|| anyhow::anyhow!("fake ACP daemon missing stdout"))?;
                    let (events_tx, _) = broadcast::channel(64);
                    let daemon = PooledDaemon::new_with_events(
                        pid,
                        0,
                        String::new(),
                        PathBuf::new(),
                        crate::http::shared_http_client().clone(),
                        DaemonProtocol::AcpJsonRpc,
                        key.runtime_id.clone(),
                        events_tx.clone(),
                        Some(child),
                        None,
                    );
                    let bridge = AcpBridge::new(stdin, stdout, events_tx, daemon.alive_flag());
                    daemon.set_acp_bridge(Arc::new(bridge));
                    Ok(daemon)
                })
            },
        )
    }

    async fn spawn_fake_openai_server() -> (u16, Arc<AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let requests_task = requests.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let requests = requests_task.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let mut read = Vec::new();
                    loop {
                        let Ok(n) = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        read.extend_from_slice(&buf[..n]);
                        if read.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    if read.is_empty() {
                        return;
                    }
                    requests.fetch_add(1, Ordering::SeqCst);
                    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"hello \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"from http pool\"}}]}\n\ndata: [DONE]\n\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = tokio::io::AsyncWriteExt::write_all(&mut sock, resp.as_bytes()).await;
                });
            }
        });
        (addr.port(), requests)
    }

    fn openai_fake_launcher(port: u16, calls: Arc<AtomicUsize>) -> LaunchFn {
        Arc::new(
            move |key: PoolKey, _sandbox: CliSandbox, _runner: WardenRunner, _run_id: String| {
                let calls = calls.clone();
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    let (events_tx, _) = broadcast::channel(64);
                    Ok(PooledDaemon::new_with_events(
                        61_234,
                        port,
                        String::new(),
                        PathBuf::new(),
                        crate::http::shared_http_client().clone(),
                        DaemonProtocol::OpenAiCompatHttp,
                        key.runtime_id.clone(),
                        events_tx,
                        None,
                        None,
                    ))
                })
            },
        )
    }

    #[tokio::test]
    async fn pool_entry_limit_evicts_oldest_idle_daemons_and_keeps_active_turns() {
        let ws = tmp_ws("limit");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let sb = CliSandbox::new(ws.clone(), policy.clone());
        let runner = WardenRunner::new("/nonexistent/warden", ws.join("pol"));
        let pool = WorkspaceDaemonPool::with_launcher_and_max(
            fake_launcher(Arc::new(AtomicUsize::new(0))),
            2,
        );
        assert_eq!(pool.max_daemons(), 2);
        let keys: Vec<PoolKey> = (0..5)
            .map(|i| {
                PoolKey::for_runtime(&format!("limit-{i}"), &ws, SandboxNetworkMode::Dev, &policy)
            })
            .collect();

        let d0 = pool.get_or_start(&keys[0], &sb, &runner).await.unwrap();
        let d1 = pool.get_or_start(&keys[1], &sb, &runner).await.unwrap();
        assert!(d0.is_alive() && d1.is_alive());
        assert_eq!(pool.active_daemon_count(), 2);

        let d2 = pool.get_or_start(&keys[2], &sb, &runner).await.unwrap();
        assert!(!d0.is_alive(), "oldest idle daemon must be shut down");
        assert!(d1.is_alive() && d2.is_alive());
        assert_eq!(pool.active_daemon_count(), 2);
        assert_eq!(pool.spawn_count(), 3);

        let d3 = pool.get_or_start(&keys[3], &sb, &runner).await.unwrap();
        assert!(
            !d1.is_alive(),
            "second oldest idle daemon must be shut down"
        );
        assert!(d2.is_alive() && d3.is_alive());
        assert_eq!(pool.active_daemon_count(), 2);
        assert_eq!(pool.spawn_count(), 4);

        // An active turn must not be evicted; the next oldest idle daemon is removed instead.
        let turn_guard = d2.begin_turn();
        let d4 = pool.get_or_start(&keys[4], &sb, &runner).await.unwrap();
        assert!(
            d2.is_alive(),
            "active daemon must stay alive while at the limit"
        );
        assert!(!d3.is_alive(), "next oldest idle daemon must be evicted");
        assert!(d4.is_alive());
        assert_eq!(pool.active_daemon_count(), 2);
        drop(turn_guard);

        // If every existing daemon is busy, allow temporary excess and trim it once idle.
        let pool2 = WorkspaceDaemonPool::with_launcher_and_max(
            fake_launcher(Arc::new(AtomicUsize::new(0))),
            1,
        );
        let a = pool2.get_or_start(&keys[0], &sb, &runner).await.unwrap();
        let guard_a = a.begin_turn();
        let b = pool2.get_or_start(&keys[1], &sb, &runner).await.unwrap();
        assert!(a.is_alive() && b.is_alive());
        assert_eq!(
            pool2.active_daemon_count(),
            2,
            "busy daemons may temporarily exceed the limit"
        );
        drop(guard_a);
        // Ensure `b` is strictly at least as recently active as `a` even if `drop(guard_a)`
        // crossed a millisecond boundary; `created_seq` then deterministically evicts `a`.
        b.touch_activity();
        pool2.trim_to_limit(None);
        assert!(!a.is_alive(), "idle excess daemon must be trimmed");
        assert!(b.is_alive());
        assert_eq!(pool2.active_daemon_count(), 1);

        pool.shutdown_all().await;
        pool2.shutdown_all().await;
        assert_eq!(pool.active_daemon_count(), 0);
        assert_eq!(pool2.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn acp_dispatch_reuses_one_pooled_daemon_across_turns() {
        let ws = tmp_ws("acp-reuse");
        let (sb, runner) = test_sandbox(&ws);
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(acp_fake_launcher(calls.clone()));

        for turn in 0..2 {
            let (tx, _rx) = mpsc::channel(64);
            let out = dispatch_acp_pooled_with_pool(
                &pool,
                &runner,
                "gemini",
                "gemini-2.5-flash",
                "low",
                "be brief",
                &format!("hello {turn}"),
                &sb,
                None,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => {
                    assert_eq!(text, "hello from acp pool");
                }
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("ACP pool unexpectedly unavailable: {reason}");
                }
            }
        }
        assert_eq!(
            pool.spawn_count(),
            1,
            "second turn must reuse the pooled ACP daemon"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(pool.active_daemon_count(), 1);

        let key = PoolKey::for_runtime(
            "gemini",
            &std::fs::canonicalize(&ws).unwrap_or_else(|_| ws.clone()),
            SandboxNetworkMode::Dev,
            &sb.policy,
        );
        let scoped = sb
            .for_mode(crate::models::PermissionMode::AutoAcceptEdits)
            .0;
        let key = PoolKey::for_runtime(&key.runtime_id, &ws, key.network_mode, &scoped.policy);
        let daemon = pool.get_or_start(&key, &scoped, &runner).await.unwrap();
        assert!(daemon.is_alive());
        pool.shutdown_all().await;
        assert!(!daemon.is_alive());
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn acp_resume_load_replay_does_not_bleed_into_next_turn() {
        let ws = tmp_ws("acp-replay");
        let (sb, runner) = test_sandbox(&ws);
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(acp_fake_launcher(calls.clone()));
        let mut resume: Option<String> = None;
        for turn in 0..2 {
            let (tx, mut rx) = mpsc::channel(64);
            let out = dispatch_acp_pooled_with_pool(
                &pool,
                &runner,
                "devin",
                "test-model",
                "low",
                "be brief",
                &format!("turn {turn}"),
                &sb,
                resume.as_deref(),
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => {
                    assert_eq!(text, "hello from acp pool");
                    assert!(
                        !text.contains("stale replayed turn one"),
                        "session/load replay bled into turn {turn}: {text}"
                    );
                }
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("ACP pool unexpectedly unavailable: {reason}");
                }
            }
            let mut deltas = String::new();
            while let Ok(ev) = rx.try_recv() {
                if let TurnEvent::Delta(d) = ev {
                    deltas.push_str(&d);
                }
            }
            assert_eq!(deltas, "hello from acp pool");
            resume = Some("ses_pool".to_string());
        }
        assert_eq!(pool.spawn_count(), 1);
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn acp_message_chunks_map_to_answer_deltas_and_thoughts_to_thinking() {
        let mut tools = HashMap::new();
        let message = json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "## Heading\n**bold**" }
        });
        let thought = json!({
            "sessionUpdate": "agent_thought_chunk",
            "content": { "type": "text", "text": "checking files" }
        });
        let msg_events = acp_update_to_events(&message, &mut tools);
        assert!(
            matches!(msg_events.as_slice(), [TurnEvent::Delta(text)] if text == "## Heading\n**bold**")
        );
        let thought_events = acp_update_to_events(&thought, &mut tools);
        assert!(
            matches!(thought_events.as_slice(), [TurnEvent::Thinking(text)] if text == "checking files")
        );
    }

    #[tokio::test]
    async fn runtime_scope_downgrade_never_reuses_a_writer() {
        let ws = tmp_ws("pool-scope");
        let (sb, runner) = test_sandbox(&ws);
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(acp_fake_launcher(calls));
        let key = PoolKey::for_runtime("gemini", &ws, sb.network_mode, &sb.policy);
        let first = pool.get_or_start(&key, &sb, &runner).await.unwrap();
        let mut restricted = sb.clone();
        restricted.policy.run_shell = false;
        let second = pool.get_or_start(&key, &restricted, &runner).await.unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        restricted.policy.write_paths.clear();
        let third = pool.get_or_start(&key, &restricted, &runner).await.unwrap();
        assert!(!Arc::ptr_eq(&second, &third));
        restricted.pool_owner.push_str("-other");
        let fourth = pool.get_or_start(&key, &restricted, &runner).await.unwrap();
        assert!(!Arc::ptr_eq(&third, &fourth));
        pool.shutdown_all().await;
        std::fs::remove_dir_all(ws).unwrap();
    }

    #[test]
    fn devin_policy_mounts_agent_status_state_dir_writable() {
        let ws = tmp_ws("devin-hook");
        let state = super::super::LaunchState::new("devin").unwrap();
        let mut spec = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let sb = CliSandbox::new(ws.clone(), spec.clone());
        state.finish(&sb, &mut spec, "devin").unwrap();
        let expected = state.path().join("agent-status");
        assert!(expected.is_dir() && spec.is_write_path_allowed(&expected));
        assert!(!spec.read_paths.contains(&expected));
        assert!(
            !spec
                .write_paths
                .contains(&state.path().parent().unwrap().to_owned())
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn openai_compat_dispatch_reuses_one_pooled_daemon_across_turns() {
        let ws = tmp_ws("openai-reuse");
        let (sb, runner) = test_sandbox(&ws);
        let (port, requests) = spawn_fake_openai_server().await;
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(openai_fake_launcher(port, calls.clone()));

        for turn in 0..2 {
            let (tx, _rx) = mpsc::channel(64);
            let out = dispatch_openai_compat_pooled_with_pool(
                &pool,
                &runner,
                "local-openai-cli",
                "local-model",
                "be brief",
                &format!("hello {turn}"),
                &sb,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => {
                    assert_eq!(text, "hello from http pool");
                }
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("OpenAI-compatible pool unexpectedly unavailable: {reason}");
                }
            }
        }
        assert_eq!(
            pool.spawn_count(),
            1,
            "second turn must reuse the pooled HTTP daemon"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(pool.active_daemon_count(), 1);
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        pool.shutdown_all().await;
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    async fn openai_compat_read_only_fails_closed_before_launch_and_allows_builder() {
        let ws = tmp_ws("openai-readonly-guard");
        let (sb, runner) = test_sandbox(&ws);
        let (port, requests) = spawn_fake_openai_server().await;
        let calls = Arc::new(AtomicUsize::new(0));
        let pool = WorkspaceDaemonPool::with_launcher(openai_fake_launcher(port, calls.clone()));

        for mode in [
            crate::models::PermissionMode::Plan,
            crate::models::PermissionMode::Manual,
        ] {
            let (readonly_sb, _) = sb.for_mode(mode);
            assert!(readonly_sb.policy.write_paths.is_empty() && !readonly_sb.policy.run_shell);
            let (tx, _rx) = mpsc::channel(16);
            let err = dispatch_openai_compat_pooled_with_pool(
                &pool,
                &runner,
                "amp",
                "default",
                "",
                "probe",
                &readonly_sb,
                tx,
                CancellationToken::new(),
            )
            .await
            .err()
            .expect("read-only HTTP pool path must fail closed");
            assert!(
                err.to_string()
                    .contains("Unsupported read-only HTTP daemon turn"),
                "unexpected error: {err}"
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(pool.spawn_count(), 0);
        assert_eq!(requests.load(Ordering::SeqCst), 0);

        // Direct daemon launch must also fail closed for read-only OpenAiCompatHttp.
        let direct_pool =
            WorkspaceDaemonPool::with_launcher(Arc::new(|key, sandbox, runner, run_id| {
                launch_generic_protocol_daemon_with_args(
                    key,
                    sandbox,
                    runner,
                    run_id,
                    DaemonProtocol::OpenAiCompatHttp,
                    Some(vec!["--port".to_string(), "{port}".to_string()]),
                )
            }));
        let (readonly_sb, _) = sb.for_mode(crate::models::PermissionMode::Plan);
        let key = PoolKey::for_runtime("amp", &ws, readonly_sb.network_mode, &readonly_sb.policy);
        let err = direct_pool
            .get_or_start(&key, &readonly_sb, &runner)
            .await
            .err()
            .expect("read-only HTTP pool path must fail closed");
        assert!(
            err.to_string()
                .contains("Unsupported read-only HTTP daemon launch"),
            "unexpected launch error: {err}"
        );
        assert_eq!(direct_pool.spawn_count(), 0);

        // Positive control: authorized Builder (FullAccess and AutoAcceptEdits) still succeeds.
        for mode in [
            crate::models::PermissionMode::FullAccess,
            crate::models::PermissionMode::AutoAcceptEdits,
        ] {
            let (builder_sb, _) = sb.for_mode(mode);
            assert!(!builder_sb.policy.write_paths.is_empty());
            let (tx, _rx) = mpsc::channel(16);
            let out = dispatch_openai_compat_pooled_with_pool(
                &pool,
                &runner,
                "amp",
                "default",
                "",
                "build",
                &builder_sb,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => assert_eq!(text, "hello from http pool"),
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("authorized builder unexpectedly unavailable: {reason}");
                }
            }
        }
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn opencode_pool_key_protocol_and_isolation_remain_unchanged() {
        let ws = tmp_ws("opencode-contract");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let legacy_key = PoolKey::new(&ws, SandboxNetworkMode::Dev, &policy);
        let generic_key = PoolKey::for_runtime("opencode", &ws, SandboxNetworkMode::Dev, &policy);
        assert_eq!(legacy_key, generic_key);
        assert_eq!(generic_key.runtime_id, "opencode");
        assert_eq!(
            generic_key.protocol(),
            Some(DaemonProtocol::OpenCodeHttpSse)
        );

        let acp_key = PoolKey::for_runtime("gemini", &ws, SandboxNetworkMode::Dev, &policy);
        assert_ne!(generic_key, acp_key);
        assert_eq!(acp_key.protocol(), Some(DaemonProtocol::AcpJsonRpc));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn daemon_protocol_maps_builtin_and_env_override() {
        assert_eq!(
            DaemonProtocol::for_runtime("opencode"),
            Some(DaemonProtocol::OpenCodeHttpSse)
        );
        assert_eq!(
            DaemonProtocol::for_runtime("gemini"),
            Some(DaemonProtocol::AcpJsonRpc)
        );
        assert_eq!(
            DaemonProtocol::for_runtime("devin"),
            Some(DaemonProtocol::AcpJsonRpc)
        );
        assert_eq!(
            DaemonProtocol::parse("openai-compat-http"),
            Some(DaemonProtocol::OpenAiCompatHttp)
        );
        assert_eq!(DaemonProtocol::parse("unknown"), None);
    }

    struct TestBinOverrideGuard {
        keys: Vec<String>,
    }

    impl TestBinOverrideGuard {
        fn insert(key: String, path: PathBuf) -> Self {
            super::super::TEST_BIN_OVERRIDES
                .write()
                .unwrap()
                .insert(key.clone(), path);
            Self { keys: vec![key] }
        }
    }

    impl Drop for TestBinOverrideGuard {
        fn drop(&mut self) {
            let mut map = super::super::TEST_BIN_OVERRIDES.write().unwrap();
            for key in &self.keys {
                map.remove(key);
            }
        }
    }

    fn write_python_script(ws: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let python = super::super::find_in_path("python3").expect("python3 must be installed");
        let script = ws.join(name);
        std::fs::write(&script, format!("#!{}\n{body}", python.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    async fn wait_for_process_exit(pid: u32) {
        for _ in 0..40 {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("daemon process {pid} is still running after shutdown_all");
    }

    /// Real Warden end-to-end check for the ACP pool path: starts a JSON-RPC ACP daemon
    /// inside Warden, runs two turns through the pooled bridge, and verifies shutdown cleanup.
    #[tokio::test]
    async fn real_warden_acp_pool_starts_serves_turns_and_shuts_down() {
        let runner = WardenRunner::default_runner();
        if runner.preflight().await.is_err() {
            eprintln!("skipping real Warden ACP test: Warden not ready");
            return;
        }
        if super::super::find_in_path("python3").is_none() {
            eprintln!("skipping real Warden ACP test: python3 not installed");
            return;
        }

        let ws = tmp_ws("real-warden-acp");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let sb = CliSandbox::new(ws.clone(), policy.clone());
        let acp_script = r#"
import json
import sys

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

for raw in sys.stdin:
    line = raw.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except Exception:
        continue
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": 1, "agentCapabilities": {"sessionCapabilities": {}}}})
    elif method == "session/new":
        send({"jsonrpc": "2.0", "id": mid, "result": {"sessionId": "ses_real_acp"}})
    elif method == "session/prompt":
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "ses_real_acp", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hello from real warden acp"}}}})
        send({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "end_turn"}})
    elif mid is not None:
        send({"jsonrpc": "2.0", "id": mid, "result": {}})
"#;
        let script = write_python_script(&ws, "fake_acp_daemon.py", acp_script);
        let runtime = "goose".to_string();
        let _override_guard = TestBinOverrideGuard::insert(runtime.clone(), script);
        let pool = WorkspaceDaemonPool::with_launcher(Arc::new(|key, sandbox, runner, run_id| {
            launch_generic_protocol_daemon_with_args(
                key,
                sandbox,
                runner,
                run_id,
                DaemonProtocol::AcpJsonRpc,
                Some(vec!["--acp".to_string()]),
            )
        }));

        for turn in 0..2 {
            let (tx, mut rx) = mpsc::channel(64);
            let out = dispatch_acp_pooled_with_pool(
                &pool,
                &runner,
                &runtime,
                "test-model",
                "low",
                "be brief",
                &format!("hello {turn}"),
                &sb,
                None,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => {
                    assert_eq!(text, "hello from real warden acp");
                }
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("real Warden ACP pool unexpectedly unavailable: {reason}");
                }
            }
            let mut saw_done = false;
            while let Ok(ev) = rx.try_recv() {
                if matches!(ev, TurnEvent::Finished { .. }) {
                    saw_done = true;
                }
            }
            assert!(saw_done, "ACP turn must emit a Finished event");
        }

        assert_eq!(
            pool.spawn_count(),
            1,
            "second turn must reuse the real ACP daemon"
        );
        let key = PoolKey::for_runtime(&runtime, &ws, SandboxNetworkMode::Dev, &policy);
        let scoped = sb
            .for_mode(crate::models::PermissionMode::AutoAcceptEdits)
            .0;
        let key = PoolKey::for_runtime(&key.runtime_id, &ws, key.network_mode, &scoped.policy);
        let daemon = pool.get_or_start(&key, &scoped, &runner).await.unwrap();
        let pid = daemon.pid;
        assert!(pid > 0);
        assert!(daemon.is_alive());
        pool.shutdown_all().await;
        wait_for_process_exit(pid).await;
        assert!(!daemon.is_alive());
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// Real Warden end-to-end check for the OpenAI-compatible HTTP pool path: starts a local
    /// `/v1/*` server behind the in-sandbox Unix bridge, runs two turns, and verifies cleanup.
    #[tokio::test]
    async fn real_warden_openai_compat_pool_starts_serves_turns_and_shuts_down() {
        let runner = WardenRunner::default_runner();
        if runner.preflight().await.is_err() {
            eprintln!("skipping real Warden OpenAI-compatible test: Warden not ready");
            return;
        }
        if super::super::find_in_path("python3").is_none() {
            eprintln!("skipping real Warden OpenAI-compatible test: python3 not installed");
            return;
        }
        if super::super::opencode_pool::find_bridge_bin().is_none() {
            eprintln!("skipping real Warden OpenAI-compatible test: quel-pool-bridge not built");
            return;
        }

        let ws = tmp_ws("real-warden-openai");
        let policy = WardenPolicySpec::for_worktree(Vec::new(), ws.clone());
        let sb = CliSandbox::new(ws.clone(), policy.clone());
        let http_script = r#"
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

def arg_value(flag, default=None):
    if flag in sys.argv:
        i = sys.argv.index(flag)
        if i + 1 < len(sys.argv):
            return sys.argv[i + 1]
    return default

port = int(arg_value("--port", "0"))

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/v1/models":
            body = json.dumps({"data": [{"id": "real-model"}]}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        self.rfile.read(length)
        if self.path == "/v1/chat/completions":
            chunks = [
                {"choices": [{"delta": {"content": "hello "}}]},
                {"choices": [{"delta": {"content": "from real warden http"}}]},
            ]
            body = "".join("data: " + json.dumps(c) + "\n\n" for c in chunks) + "data: [DONE]\n\n"
            data = body.encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            self.wfile.flush()
        else:
            self.send_response(404)
            self.end_headers()

ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
"#;
        let script = write_python_script(&ws, "fake_openai_daemon.py", http_script);
        let runtime = "amp".to_string();
        let _override_guard = TestBinOverrideGuard::insert(runtime.clone(), script);
        let pool = WorkspaceDaemonPool::with_launcher(Arc::new(|key, sandbox, runner, run_id| {
            launch_generic_protocol_daemon_with_args(
                key,
                sandbox,
                runner,
                run_id,
                DaemonProtocol::OpenAiCompatHttp,
                Some(vec!["--port".to_string(), "{port}".to_string()]),
            )
        }));

        let (readonly_sb, _) = sb.for_mode(crate::models::PermissionMode::Plan);
        let (tx, _rx) = mpsc::channel(16);
        let err = dispatch_openai_compat_pooled_with_pool(
            &pool,
            &runner,
            &runtime,
            "real-model",
            "be brief",
            "plan probe",
            &readonly_sb,
            tx,
            CancellationToken::new(),
        )
        .await
        .err()
        .expect("read-only real Warden HTTP pool must fail closed");
        assert!(
            err.to_string()
                .contains("Unsupported read-only HTTP daemon turn"),
            "read-only real Warden HTTP pool must fail closed: {err}"
        );
        assert_eq!(
            pool.spawn_count(),
            0,
            "denied read-only HTTP turn must not spawn a daemon"
        );

        for turn in 0..2 {
            let (tx, mut rx) = mpsc::channel(64);
            let out = dispatch_openai_compat_pooled_with_pool(
                &pool,
                &runner,
                &runtime,
                "real-model",
                "be brief",
                &format!("hello {turn}"),
                &sb,
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
            match out {
                PoolDispatchOutcome::Done(text) => {
                    assert_eq!(text, "hello from real warden http");
                }
                PoolDispatchOutcome::Unavailable(reason) => {
                    panic!("real Warden OpenAI-compatible pool unexpectedly unavailable: {reason}");
                }
            }
            let mut saw_done = false;
            while let Ok(ev) = rx.try_recv() {
                if matches!(ev, TurnEvent::Finished { .. }) {
                    saw_done = true;
                }
            }
            assert!(saw_done, "HTTP turn must emit a Finished event");
        }

        assert_eq!(
            pool.spawn_count(),
            1,
            "second turn must reuse the real OpenAI-compatible daemon"
        );
        let key = PoolKey::for_runtime(&runtime, &ws, SandboxNetworkMode::Dev, &policy);
        let daemon = pool.get_or_start(&key, &sb, &runner).await.unwrap();
        let pid = daemon.pid;
        assert!(pid > 0);
        assert!(daemon.is_alive());
        assert!(
            !daemon.socket_path.as_os_str().is_empty(),
            "OpenAI-compatible daemon must use the in-sandbox Unix bridge socket"
        );
        assert!(
            daemon.socket_path.exists(),
            "bridge socket must exist before shutdown"
        );
        let socket_path = daemon.socket_path.clone();
        pool.shutdown_all().await;
        wait_for_process_exit(pid).await;
        assert!(!daemon.is_alive());
        assert!(
            !socket_path.exists(),
            "bridge socket must be removed on shutdown"
        );
        assert_eq!(pool.active_daemon_count(), 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn acp_client_request_enforces_worktree_scope_and_permission_mode() {
        let ws = tmp_ws("acp-fs");
        let file = ws.join("src").join("parser.rs");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "line1\nline2\nline3\n").unwrap();

        let ro = AcpClientPolicy {
            worktree: ws.clone(),
            allow_write: false,
            allow_shell: false,
        };
        let rw = AcpClientPolicy {
            worktree: ws.clone(),
            allow_write: true,
            allow_shell: false,
        };
        let full = AcpClientPolicy {
            worktree: ws.clone(),
            allow_write: true,
            allow_shell: true,
        };

        // Read inside worktree works with line/limit slicing.
        let r = handle_acp_client_request(
            json!(1),
            "fs/read_text_file",
            &json!({ "path": "src/parser.rs", "line": 2, "limit": 1 }),
            &ro,
        );
        assert_eq!(r["result"]["content"], "line2");

        // Write denied in read-only / Plan / Manual policy.
        let denied = handle_acp_client_request(
            json!(2),
            "fs/write_text_file",
            &json!({ "path": "src/parser.rs", "content": "hacked" }),
            &ro,
        );
        assert!(denied.get("error").is_some());

        // Write succeeds inside worktree when allow_write = true.
        let ok = handle_acp_client_request(
            json!(3),
            "fs/write_text_file",
            &json!({ "path": "src/parser.rs", "content": "fixed\n" }),
            &rw,
        );
        assert!(ok.get("result").is_some());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "fixed\n");

        // Path traversal outside worktree is rejected.
        let escape = handle_acp_client_request(
            json!(4),
            "fs/write_text_file",
            &json!({ "path": "../escape.txt", "content": "nope" }),
            &full,
        );
        assert!(escape.get("error").is_some());

        let missing = ws.with_extension("unrelated");
        std::os::unix::fs::symlink(&missing, ws.join("link")).unwrap();
        assert!(open_acp_file(&ws, "link", true).is_err());
        assert!(!missing.exists());
        assert!(open_acp_file(&ws, ".env", true).is_err());
        // session/request_permission honors allow_write vs allow_shell.
        let shell_req = json!({
            "toolCall": { "kind": "execute", "title": "cargo test" },
            "options": [
                { "optionId": "allow_once", "kind": "allow_once", "name": "Allow once" },
                { "optionId": "reject_once", "kind": "reject_once", "name": "Reject" }
            ]
        });
        let p_rw =
            handle_acp_client_request(json!(5), "session/request_permission", &shell_req, &rw);
        assert_eq!(p_rw["result"]["outcome"]["outcome"], "cancelled");

        let p_full =
            handle_acp_client_request(json!(6), "session/request_permission", &shell_req, &full);
        assert_eq!(p_full["result"]["outcome"]["outcome"], "selected");
        assert_eq!(p_full["result"]["outcome"]["optionId"], "allow_once");

        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn active_daemon_never_parked_and_pid_reuse_blocks_freeze_and_resume_race() {
        // Active daemon must never freeze.
        let active_d = PooledDaemon::fake_with_start_time(
            std::process::id(),
            0,
            quel_mux::read_pid_start_time(std::process::id()),
        );
        let guard = active_d.begin_turn();
        assert_eq!(active_d.daemon_state(), DaemonState::Running);
        assert!(
            !active_d.freeze_warm(),
            "active daemon with in-flight turn must never be parked"
        );
        assert_eq!(active_d.daemon_state(), DaemonState::Running);
        drop(guard);
        assert_eq!(active_d.daemon_state(), DaemonState::WarmIdle);

        // PID reuse (mismatched starttime) must refuse freeze and mark daemon dead.
        let reused_d =
            PooledDaemon::fake_with_start_time(std::process::id(), 0, Some(u64::MAX - 1));
        assert!(
            !reused_d.freeze_warm(),
            "daemon with mismatched starttime (PID reuse) must not be signalled"
        );
        assert!(!reused_d.is_alive());
    }
}
