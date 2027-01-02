use crate::models::{Bot, BotRole};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex as StdMutex, RwLock};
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

fn default_true() -> bool {
    true
}

/// Per-run Warden sandbox policy (allowlist-only; `~/.ssh`, `~/.gnupg`, `~/.aws` never mounted).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WardenPolicySpec {
    pub command: Vec<String>,
    pub read_paths: Vec<PathBuf>,
    pub write_paths: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub mask_secrets: bool,
    #[serde(default)]
    pub mask_paths: Vec<PathBuf>,
    pub allow_hosts: Vec<String>,
    pub allow_env: Vec<String>,
    #[serde(default)]
    pub run_shell: bool,
    pub memory_mb: u32,
    pub timeout_s: u32,
    #[serde(default)]
    pub pids_max: Option<u32>,
    #[serde(default)]
    pub cpu_quota_pct: Option<u32>,
    #[serde(default)]
    pub tmpfs_mb: Option<u32>,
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
            mask_secrets: true,
            mask_paths: Vec::new(),
            allow_hosts: Vec::new(), // default: total egress block unless Dev/runtime profile adds hosts
            allow_env: vec!["PATH".into(), "HOME".into(), "TERM".into()],
            run_shell: true,
            memory_mb: crate::runtime::cgroup_limits::PerBotCgroupLimits::DEFAULT.memory_max_mb,
            timeout_s: 3600,
            pids_max: Some(crate::runtime::cgroup_limits::PerBotCgroupLimits::DEFAULT.tasks_max),
            cpu_quota_pct: None,
            tmpfs_mb: Some(64),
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
            BotRole::OpsEngineer => (Vec::new(), bot.powers.run_shell),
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

        let has_video_powers = bot.powers.videocreator || bot.powers.videogen;
        let allow_hosts = if has_video_powers {
            vec![
                "speech.platform.bing.com".into(),
                "api.msedgeservices.com".into(),
            ]
        } else {
            Vec::new()
        };
        // Video render is offloaded to lazy quel-studio MCP; keep every Warden sandbox inside
        // the Phase 1B per-bot cap (768 high / 1024 max / 128 tasks) even if video powers are set.
        let limits = crate::runtime::cgroup_limits::PerBotCgroupLimits::DEFAULT;

        Self {
            command,
            read_paths,
            write_paths,
            mask_secrets: true,
            mask_paths: Vec::new(),
            allow_hosts,
            allow_env: vec!["PATH".into(), "HOME".into(), "TERM".into()],
            run_shell,
            memory_mb: limits.memory_max_mb,
            timeout_s: 3600,
            pids_max: Some(limits.tasks_max),
            cpu_quota_pct: None,
            tmpfs_mb: Some(64),
        }
    }

    /// Default for `require_warden`: fail-closed for ALL CLI turns (including read-only roles);
    /// unsandboxed host execution is allowed ONLY when `--allow-unsandboxed` is explicitly set.
    pub fn requires_warden(&self) -> bool {
        true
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
        // Warden v0.2.0-beta.13+ rejects unknown keys such as `audit` on
        // schema v1 and prefers explicit `version: 2`.
        out.push_str("version: 2\n");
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
        if self.mask_secrets && !self.mask_paths.is_empty() {
            out.push_str("  deny:\n");
            for p in &self.mask_paths {
                out.push_str(&format!("    - {}\n", q(&p.to_string_lossy())));
            }
        }
        // NOTE: Do NOT emit `protect_secrets: true` here — Warden walks every
        // granted filesystem root including `/usr` and fails closed on
        // unreadable system dirs like `/usr/share/ollama`. Quel supplies
        // explicit per-worktree `filesystem.deny` masks instead.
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
        // Heavy syscall tracing (strace) is opt-in via Warden's --audit-trace
        // flag or WARDEN_AUDIT_TRACE=1. Do not emit an `audit:` block: published
        // Warden 0.2.0-beta.13 rejects that key in policy.Policy.
        // Warden's policy schema has no `run_shell` field. Shell access is
        // enforced by Quel's tool guard (`guard_tool_call_for_bot`) and the
        // per-bot `run_shell` flag is kept in memory only, never as a YAML
        // comment that would silently look like inactive configuration.
        out.push_str(&format!(
            "limits:\n  memory_mb: {}\n  timeout_s: {}\n",
            self.memory_mb, self.timeout_s
        ));
        let pids = self
            .pids_max
            .unwrap_or(crate::runtime::cgroup_limits::PerBotCgroupLimits::DEFAULT.tasks_max);
        if pids > 0 {
            out.push_str(&format!("  pids_max: {pids}\n"));
        }
        if let Some(cpu) = self.cpu_quota_pct.filter(|&v| v > 0) {
            out.push_str(&format!("  cpu_quota_pct: {cpu}\n"));
        }
        let tmpfs = self.tmpfs_mb.unwrap_or(64);
        if tmpfs > 0 {
            out.push_str(&format!("  tmpfs_mb: {tmpfs}\n"));
        }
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

pub(crate) fn contains_forbidden_mount_component(path: &Path) -> bool {
    path.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        matches!(s.as_ref(), ".ssh" | ".gnupg" | ".aws" | ".env") || s.starts_with(".env.")
    })
}

/// Network egress policy mode for Warden sandboxes.
/// - `Dev` (default): keeps filesystem & secret protection 100% strict while allowing standard
///   package registries, VCS, and common LLM/media hosts so coding & build tasks don't hang.
/// - `Strict` (opt-in via `/sandbox strict`): restricts egress strictly to the active runtime's
///   narrow `allow_hosts` list plus workspace-persisted overrides and triggers the inline `1/2/3` card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SandboxNetworkMode {
    #[default]
    Dev,
    Strict,
}

impl SandboxNetworkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Strict => "strict",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dev => "Dev (registries + HTTPS allowed, FS strict)",
            Self::Strict => "Strict (per-runtime allowlist only)",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dev" => Some(Self::Dev),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }
}

pub const SANDBOX_NETWORK_MODE_KV_KEY: &str = "sandbox_network_mode";

/// Standard dev-friendly outbound HTTPS hosts allowed in `SandboxNetworkMode::Dev`.
/// Never includes `127.0.0.1`, `localhost`, or `::1` (local SSRF stays blocked).
pub const DEV_NETWORK_ALLOW_HOSTS: &[&str] = &[
    // Package registries & toolchains
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "crates.io",
    "*.crates.io",
    "pypi.org",
    "files.pythonhosted.org",
    "proxy.golang.org",
    "sum.golang.org",
    "rubygems.org",
    "repo.maven.apache.org",
    "archlinux.org",
    // Git / VCS & CDNs
    "github.com",
    "*.github.com",
    "*.githubusercontent.com",
    "gitlab.com",
    "*.gitlab.com",
    "bitbucket.org",
    // Common AI / model / media endpoints
    "api.anthropic.com",
    "*.anthropic.com",
    "api.openai.com",
    "*.openai.com",
    "chatgpt.com",
    "*.chatgpt.com",
    "*.googleapis.com",
    "openrouter.ai",
    "*.openrouter.ai",
    "api.groq.com",
    "*.deepseek.com",
    "*.x.ai",
    "api.mistral.ai",
    "api.together.xyz",
    "api.fireworks.ai",
    "api.cerebras.ai",
    "huggingface.co",
    "*.huggingface.co",
    "opencode.ai",
    "*.opencode.ai",
    "models.dev",
    "*.models.dev",
    "speech.platform.bing.com",
    "api.msedgeservices.com",
];

pub fn load_sandbox_network_mode(store: &crate::store::QuelStore) -> SandboxNetworkMode {
    store
        .get_setting(SANDBOX_NETWORK_MODE_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| SandboxNetworkMode::from_str_loose(&v))
        .unwrap_or(SandboxNetworkMode::Dev)
}

pub fn save_sandbox_network_mode(
    store: &crate::store::QuelStore,
    mode: SandboxNetworkMode,
) -> Result<()> {
    store.set_setting(SANDBOX_NETWORK_MODE_KV_KEY, mode.as_str())
}

/// Validate that `host` is a safe, non-wildcard, non-loopback, non-private DNS hostname or
/// public IPv4 literal (no ANSI, spaces, quotes, slashes, ports, loopback, RFC1918, link-local,
/// or CGNAT literals). Used to reject spoofed `warden_event` payloads and LAN/SSRF bypasses.
pub fn is_valid_egress_host(host: &str) -> bool {
    let h = host.trim();
    if h.is_empty() || h.len() > 253 {
        return false;
    }
    if h.contains('*')
        || h.contains('/')
        || h.contains(':')
        || h.contains('@')
        || h.contains('[')
        || h.contains(']')
        || h.bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return false;
    }
    let lower = h.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.starts_with("127.")
        || lower == "0.0.0.0"
        || lower == "169.254.169.254"
    {
        return false;
    }
    if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
        let [a, b, _, _] = ip.octets();
        let is_cgnat = a == 100 && (b & 0xc0) == 64; // 100.64.0.0/10
        let is_benchmark = a == 198 && (b == 18 || b == 19); // 198.18.0.0/15
        let is_reserved = a >= 240 || a == 0;
        if ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            || ip.is_documentation()
            || is_cgnat
            || is_benchmark
            || is_reserved
        {
            return false;
        }
    }
    if !h.contains('.') {
        return false;
    }
    h.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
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

const PREFLIGHT_TTL: Duration = Duration::from_secs(120);
const PREFLIGHT_FAIL_TTL: Duration = Duration::from_secs(5);

static PREFLIGHT_CACHE: LazyLock<RwLock<HashMap<PathBuf, Instant>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

type SecretScanCache = HashMap<PathBuf, (u64, Result<(), String>)>;
static SECRET_SCAN_CACHE: LazyLock<RwLock<SecretScanCache>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn worktree_mtime_fingerprint(root: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let hash_meta = |p: &Path, h: &mut std::collections::hash_map::DefaultHasher| {
        if let Ok(meta) = std::fs::symlink_metadata(p) {
            meta.len().hash(h);
            if let Ok(m) = meta.modified()
                && let Ok(dur) = m.duration_since(std::time::UNIX_EPOCH)
            {
                dur.as_nanos().hash(h);
            }
        }
    };
    hash_meta(root, &mut h);
    if let Ok(rd) = std::fs::read_dir(root) {
        let mut names: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();
        names.sort();
        for p in names {
            p.file_name().hash(&mut h);
            hash_meta(&p, &mut h);
        }
    }
    h.finish()
}

/// Short-lived failure cache so parallel agent launches do not each block serially on a broken
/// `warden doctor`. Cleared by `invalidate_preflight_cache` on launch failures.
static PREFLIGHT_FAILURES: LazyLock<RwLock<HashMap<PathBuf, (Instant, String)>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Per-binary async single-flight lock: only one `warden doctor` runs per binary at a time and
/// every concurrent caller waits for that one result instead of spawning its own doctor.
static PREFLIGHT_LOCKS: LazyLock<StdMutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| StdMutex::new(HashMap::new()));

impl WardenRunner {
    pub fn new(warden_bin: impl Into<PathBuf>, policy_dir: impl Into<PathBuf>) -> Self {
        Self {
            warden_bin: warden_bin.into(),
            policy_dir: policy_dir.into(),
        }
    }

    pub fn binary_path(&self) -> &Path {
        &self.warden_bin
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

    /// Invalidate cached `warden doctor` status (e.g. if `warden run` fails to spawn).
    pub fn invalidate_preflight_cache(&self) {
        if let Ok(mut cache) = PREFLIGHT_CACHE.write() {
            cache.remove(&self.warden_bin);
        }
        if let Ok(mut failures) = PREFLIGHT_FAILURES.write() {
            failures.remove(&self.warden_bin);
        }
    }

    /// Return a cached `warden doctor` verdict if still fresh, otherwise `None`.
    fn cached_preflight_verdict(&self) -> Option<Result<(), WardenError>> {
        if let Ok(cache) = PREFLIGHT_CACHE.read()
            && let Some(&ts) = cache.get(&self.warden_bin)
            && ts.elapsed() < PREFLIGHT_TTL
        {
            return Some(Ok(()));
        }
        if let Ok(failures) = PREFLIGHT_FAILURES.read()
            && let Some((ts, msg)) = failures.get(&self.warden_bin)
            && ts.elapsed() < PREFLIGHT_FAIL_TTL
        {
            return Some(Err(WardenError::SandboxUnavailable(msg.clone())));
        }
        None
    }

    /// Fail-closed preflight: requires `warden doctor` exit 0 AND `Status: READY` on stdout or stderr.
    /// Cached per `warden_bin` for 120 s and invalidated on `warden run` launch failure.
    /// Concurrent launches coalesce on a per-binary async lock so `doctor` runs once, never
    /// serially for every parallel agent.
    pub async fn preflight(&self) -> Result<(), WardenError> {
        if let Some(verdict) = self.cached_preflight_verdict() {
            return verdict;
        }
        let lock = {
            let mut locks = PREFLIGHT_LOCKS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            locks
                .entry(self.warden_bin.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let guard = lock.lock_owned().await;
        if let Some(verdict) = self.cached_preflight_verdict() {
            return verdict;
        }
        let _guard = guard;

        let out = match Command::new(&self.warden_bin).arg("doctor").output().await {
            Ok(out) => out,
            Err(e) => {
                let msg = format!("failed to invoke `{}`: {e}", self.warden_bin.display());
                if let Ok(mut failures) = PREFLIGHT_FAILURES.write() {
                    failures.insert(self.warden_bin.clone(), (Instant::now(), msg.clone()));
                }
                return Err(WardenError::SandboxUnavailable(msg));
            }
        };

        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let combined = strip_ansi_escapes(&format!("{stdout}\n{stderr}"));
        if !out.status.success() || !combined.contains("Status: READY") {
            let msg = format!(
                "warden doctor not READY (exit {:?}): {} {}",
                out.status.code(),
                stdout.trim(),
                stderr.trim()
            );
            if let Ok(mut failures) = PREFLIGHT_FAILURES.write() {
                failures.insert(self.warden_bin.clone(), (Instant::now(), msg.clone()));
            }
            return Err(WardenError::SandboxUnavailable(msg));
        }
        if let Ok(mut failures) = PREFLIGHT_FAILURES.write() {
            failures.remove(&self.warden_bin);
        }
        if let Ok(mut cache) = PREFLIGHT_CACHE.write() {
            cache.insert(self.warden_bin.clone(), Instant::now());
        }
        Ok(())
    }

    /// Belt-and-suspenders worktree secret scan before launching Warden:
    /// rejects any `.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, or symlinks pointing to
    /// sensitive files or outside the canonicalized worktree root.
    /// Results are mtime-fingerprinted per canonical root so repeated turns in an unchanged
    /// worktree skip full recursive re-walks.
    pub fn scan_worktree_for_secrets(worktree: &Path) -> Result<(), WardenError> {
        Self::scan_worktree_for_secrets_with_refresh(worktree, false)
    }

    /// Same as [`Self::scan_worktree_for_secrets`] with an explicit cache-bypass flag.
    pub fn scan_worktree_for_secrets_with_refresh(
        worktree: &Path,
        force_refresh: bool,
    ) -> Result<(), WardenError> {
        if !worktree.exists() {
            return Ok(());
        }
        let root = std::fs::canonicalize(worktree).unwrap_or_else(|_| worktree.to_path_buf());
        let fp = worktree_mtime_fingerprint(&root);
        if !force_refresh
            && let Ok(cache) = SECRET_SCAN_CACHE.read()
            && let Some((cached_fp, cached_res)) = cache.get(&root)
            && *cached_fp == fp
        {
            return match cached_res {
                Ok(()) => Ok(()),
                Err(msg) => Err(WardenError::SensitiveFileInWorktree(msg.clone())),
            };
        }
        let res = scan_dir_recursive(&root, 0);
        if let Ok(mut cache) = SECRET_SCAN_CACHE.write() {
            let stored = match &res {
                Ok(()) => Ok(()),
                Err(WardenError::SensitiveFileInWorktree(msg)) => Err(msg.clone()),
                Err(other) => Err(other.to_string()),
            };
            cache.insert(root, (fp, stored));
        }
        res
    }

    /// Async wrapper for [`Self::scan_worktree_for_secrets`] running off the Tokio reactor via
    /// `tokio::task::spawn_blocking`.
    pub async fn scan_worktree_for_secrets_async(worktree: PathBuf) -> Result<(), WardenError> {
        tokio::task::spawn_blocking(move || Self::scan_worktree_for_secrets(&worktree))
            .await
            .map_err(|e| WardenError::ExecFailed(format!("secret scan task failed: {e}")))?
    }

    /// Collect extra secret file paths inside `worktree` that Warden does not mask natively
    /// (`.envrc`, `.npmrc` with auth tokens, `.pypirc`, `.netrc`, `credentials.json`, `*.p12`,
    /// `terraform.tfstate`, `.env`/keys inside `vendor/`/`.venv/`/`node_modules/`/`target/`, and
    /// symlinks targeting sensitive files). Cached per visited directory mtime in `secrets.rs`.
    pub fn collect_worktree_secret_masks(worktree: &Path) -> Vec<PathBuf> {
        super::secrets::collect_worktree_secret_masks(worktree)
    }

    /// Async wrapper for [`Self::collect_worktree_secret_masks`] running off the Tokio reactor.
    pub async fn collect_worktree_secret_masks_async(worktree: PathBuf) -> Vec<PathBuf> {
        tokio::task::spawn_blocking(move || Self::collect_worktree_secret_masks(&worktree))
            .await
            .unwrap_or_default()
    }

    /// Strictly validate `run_id` so policy paths cannot escape `policy_dir`.
    pub fn validate_run_id(run_id: &str) -> Result<(), WardenError> {
        if run_id.is_empty()
            || run_id.contains("..")
            || !run_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(WardenError::PolicyError(format!(
                "invalid run_id `{run_id}` (must match [a-zA-Z0-9_-]+ without `..`)"
            )));
        }
        Ok(())
    }

    /// Write per-run `bot-policy.yaml` atomically with `0600` permissions and return `(path, sha256_hex)`.
    /// Rejects symlinked `policy_dir` and unsafe `run_id` values to prevent TOCTOU/traversal attacks.
    pub fn write_policy_file_with_digest(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<(PathBuf, String), WardenError> {
        use sha2::{Digest, Sha256};
        use std::io::Write;
        Self::validate_run_id(run_id)?;
        if let Ok(meta) = std::fs::symlink_metadata(&self.policy_dir)
            && meta.file_type().is_symlink()
        {
            return Err(WardenError::PolicyError(format!(
                "refusing symlinked policy_dir `{}`",
                self.policy_dir.display()
            )));
        }
        std::fs::create_dir_all(&self.policy_dir)
            .map_err(|e| WardenError::PolicyError(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.policy_dir, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| WardenError::PolicyError(format!("chmod policy_dir: {e}")))?;
        }
        let path = self.policy_dir.join(format!("{run_id}.yaml"));
        let yaml = spec.to_yaml();
        let digest = format!("{:x}", Sha256::digest(yaml.as_bytes()));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&path)
            .map_err(|e| WardenError::PolicyError(format!("create policy file: {e}")))?;
        file.write_all(yaml.as_bytes())
            .map_err(|e| WardenError::PolicyError(format!("write policy file: {e}")))?;
        Ok((path, digest))
    }

    /// Write per-run `bot-policy.yaml` with `0600` permissions.
    pub fn write_policy_file(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<PathBuf, WardenError> {
        self.write_policy_file_with_digest(run_id, spec)
            .map(|(p, _)| p)
    }

    /// Build (without spawning) `warden run --policy <per-run yaml> -- <spec.command…>`.
    /// Callers should run [`Self::scan_worktree_for_secrets`] on the project worktree first.
    /// Returns the command and the policy file path (caller deletes it).
    pub fn build_run_command(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
    ) -> Result<(Command, PathBuf), WardenError> {
        let mut sanitized = spec.clone();
        sanitized.sanitize_mount_paths();
        self.build_run_command_presanitized(run_id, &mut sanitized)
    }

    /// Internal variant when `spec` has already been sanitized by the caller (avoids double canonicalization).
    pub(crate) fn build_run_command_presanitized(
        &self,
        run_id: &str,
        sanitized: &mut WardenPolicySpec,
    ) -> Result<(Command, PathBuf), WardenError> {
        if sanitized.command.is_empty() {
            return Err(WardenError::PolicyError("empty command".into()));
        }
        // Warden v0.1.16 uses strict `--ro-bind` (no `--ro-bind-try`); drop non-existent read paths.
        sanitized.read_paths.retain(|p| p.exists());
        // When `filesystem.deny` is non-empty, `warden run` walks every `read` grant to expand
        // denies and aborts on unreadable dirs like `/usr/share/ollama` (`drwx------ nobody`).
        // Expand `/usr` to readable subdirs so `deny` never fails on permission-denied system dirs.
        if sanitized.mask_secrets && !sanitized.mask_paths.is_empty() {
            narrow_usr_for_deny(&mut sanitized.read_paths);
        }
        // Ensure scoped bot write directories (e.g. `<worktree>/studio/<slug>`) exist before
        // bwrap attempts to bind-mount them, otherwise bwrap fails with "Can't find source path".
        for wp in &sanitized.write_paths {
            if !wp.exists() {
                let _ = std::fs::create_dir_all(wp);
            }
        }
        let (policy_path, policy_sha256) = self.write_policy_file_with_digest(run_id, sanitized)?;
        let mut cmd = Command::new(&self.warden_bin);
        cmd.arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--policy-sha256")
            .arg(&policy_sha256)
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
        self.run_sandboxed_cancellable(run_id, spec, &tokio_util::sync::CancellationToken::new())
            .await
    }

    pub(crate) async fn run_sandboxed_cancellable(
        &self,
        run_id: &str,
        spec: &WardenPolicySpec,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<WardenExecResult, WardenError> {
        let mut sanitized = spec.clone();
        sanitized.sanitize_mount_paths();
        sanitized.read_paths.retain(|p| p.exists());
        for wp in &sanitized.write_paths {
            if !wp.exists() {
                let _ = std::fs::create_dir_all(wp);
            }
        }
        sanitized.mask_secrets = true;
        let home = dirs::home_dir();
        let mut scan_targets: Vec<PathBuf> = sanitized.write_paths.clone();
        for rp in &sanitized.read_paths {
            if !is_system_read_path(rp)
                && !is_ambient_home_read_path(rp, home.as_deref())
                && !scan_targets.contains(rp)
            {
                scan_targets.push(rp.clone());
            }
        }
        // Run `warden doctor` preflight and worktree secret-mask collection in parallel.
        let mask_fut = async {
            let mut collected = Vec::new();
            for target in scan_targets {
                for mask in Self::collect_worktree_secret_masks_async(target).await {
                    if !collected.contains(&mask) {
                        collected.push(mask);
                    }
                }
            }
            Ok::<Vec<PathBuf>, WardenError>(collected)
        };
        let ((), extra_masks) = tokio::try_join!(self.preflight(), mask_fut)?;
        for mask in extra_masks {
            if !sanitized.mask_paths.contains(&mask) {
                sanitized.mask_paths.push(mask);
            }
        }
        if sanitized.command.is_empty() {
            return Err(WardenError::PolicyError("empty command".into()));
        }
        if sanitized.mask_secrets && !sanitized.mask_paths.is_empty() {
            narrow_usr_for_deny(&mut sanitized.read_paths);
        }

        let (policy_path, policy_sha256) =
            self.write_policy_file_with_digest(run_id, &sanitized)?;
        struct DropCleanup(PathBuf);
        impl Drop for DropCleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        struct ProcessGroupGuard(Option<u32>);
        impl ProcessGroupGuard {
            fn disarm(&mut self) {
                self.0 = None;
            }
        }
        impl Drop for ProcessGroupGuard {
            fn drop(&mut self) {
                if let Some(pid) = self.0 {
                    quel_mux::kill_process_group(pid);
                }
            }
        }
        let _cleanup = DropCleanup(policy_path.clone());
        let t0 = Instant::now();
        let mut cmd = Command::new(&self.warden_bin);
        cmd.arg("run")
            .arg("--policy")
            .arg(&policy_path)
            .arg("--policy-sha256")
            .arg(&policy_sha256)
            .arg("--")
            .args(&sanitized.command)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        if let Some(cwd) = sanitized.write_paths.first()
            && cwd.is_dir()
        {
            cmd.current_dir(cwd);
        }
        if cancel.is_cancelled() {
            return Err(WardenError::ExecFailed("cancelled".into()));
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                self.invalidate_preflight_cache();
                return Err(WardenError::ExecFailed(e.to_string()));
            }
        };
        let mut group_guard = ProcessGroupGuard(child.id());

        async fn read_bounded(
            pipe: Option<impl tokio::io::AsyncRead + Unpin>,
            cap: usize,
        ) -> Vec<u8> {
            let mut buf = Vec::new();
            let Some(mut reader) = pipe else {
                return buf;
            };
            use tokio::io::AsyncReadExt;
            let mut chunk = [0u8; 4096];
            loop {
                match reader.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if buf.len() < cap {
                            let take = (cap - buf.len()).min(n);
                            buf.extend_from_slice(&chunk[..take]);
                        }
                        // Keep draining excess output so the child never blocks on a full pipe.
                    }
                }
            }
            buf
        }

        let cap = crate::context::MAX_CAPTURED_OUTPUT_BYTES;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let out_task = tokio::spawn(read_bounded(stdout_pipe, cap));
        let err_task = tokio::spawn(read_bounded(stderr_pipe, cap));

        let status = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                drop(group_guard);
                let _ = child.kill().await;
                out_task.abort();
                err_task.abort();
                return Err(WardenError::ExecFailed("cancelled".into()));
            }
            status = child.wait() => status.map_err(|e| WardenError::ExecFailed(e.to_string()))?,
        };
        group_guard.disarm();
        let (out_bytes, err_bytes) = tokio::join!(out_task, err_task);

        Ok(WardenExecResult {
            exit_code: status.code().unwrap_or(-1),
            stdout: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&String::from_utf8_lossy(
                    &out_bytes.unwrap_or_default(),
                )),
                cap,
            ),
            stderr: crate::context::truncate_utf8_bytes(
                &crate::context::redact_secrets(&String::from_utf8_lossy(
                    &err_bytes.unwrap_or_default(),
                )),
                cap,
            ),
            duration: t0.elapsed(),
        })
    }
}

fn is_ambient_home_read_path(path: &Path, home: Option<&Path>) -> bool {
    let Some(home) = home else {
        return false;
    };
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    let Some(first) = rel.components().next() else {
        return false;
    };
    matches!(
        first.as_os_str().to_str(),
        Some(
            ".local"
                | ".config"
                | ".cache"
                | ".bun"
                | ".nvm"
                | ".cargo"
                | ".npm-global"
                | ".fnm"
                | ".volta"
                | ".asdf"
                | ".claude"
                | ".codex"
                | ".gemini"
                | ".ollama"
        )
    )
}

fn is_system_read_path(path: &Path) -> bool {
    matches!(
        path.to_str(),
        Some("/bin" | "/sbin" | "/usr" | "/lib" | "/lib64" | "/etc")
    ) || path.starts_with("/usr/")
        || path.starts_with("/etc/")
        || path.starts_with("/lib/")
        || path.starts_with("/lib64/")
}

pub(crate) fn is_sensitive_symlink_target(target: &Path) -> bool {
    if target
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_sensitive_filename)
    {
        return true;
    }
    if contains_forbidden_mount_component(target) {
        return true;
    }
    if target == Path::new("/etc/shadow") || target == Path::new("/etc/gshadow") {
        return true;
    }
    target.components().any(|comp| {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        matches!(s.as_str(), "keyrings" | ".kube" | ".netrc")
    })
}

/// Cached readable `/usr` subdirectories. Scanning `/usr` and `/usr/share` on every turn added
/// seconds of cold-start latency; the host filesystem layout is stable for the process lifetime.
static NARROW_USR_PATHS: LazyLock<Vec<PathBuf>> = LazyLock::new(compute_narrow_usr_paths);

fn compute_narrow_usr_paths() -> Vec<PathBuf> {
    // Use `symlink_metadata` so `/usr/lib64 -> lib` etc. are skipped: bwrap refuses to mount
    // onto a symlink destination (`Can't mount on symlink destination /usr/lib64`), and the
    // real target (`/usr/lib`) is already included as its own entry.
    let is_real_dir = |p: &Path| {
        std::fs::symlink_metadata(p)
            .map(|m| m.file_type().is_dir())
            .unwrap_or(false)
    };
    let usr = Path::new("/usr");
    let mut expanded = Vec::new();
    if let Ok(entries) = std::fs::read_dir(usr) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p == Path::new("/usr/share") {
                if let Ok(share_entries) = std::fs::read_dir(&p) {
                    for se in share_entries.flatten() {
                        let sp = se.path();
                        if is_real_dir(&sp) && std::fs::read_dir(&sp).is_ok() {
                            expanded.push(sp);
                        }
                    }
                }
            } else if is_real_dir(&p) && std::fs::read_dir(&p).is_ok() {
                expanded.push(p);
            }
        }
    }
    if expanded.is_empty() {
        for fallback in [
            "/usr/bin",
            "/usr/lib",
            "/usr/include",
            "/usr/libexec",
            "/usr/local",
            "/usr/share/ca-certificates",
            "/usr/share/terminfo",
            "/usr/share/zoneinfo",
        ] {
            let fp = PathBuf::from(fallback);
            if is_real_dir(&fp) {
                expanded.push(fp);
            }
        }
    }
    expanded
}

/// Replace `/usr` in `read_paths` with readable subdirectories (skipping unreadable dirs like
/// `/usr/share/ollama` `drwx------ nobody`) so `warden run` with non-empty `filesystem.deny`
/// never aborts during deny expansion.
fn narrow_usr_for_deny(read_paths: &mut Vec<PathBuf>) {
    let usr = Path::new("/usr");
    let Some(pos) = read_paths.iter().position(|p| p == usr) else {
        return;
    };
    read_paths.remove(pos);
    for p in NARROW_USR_PATHS.iter() {
        if let Some(clean) = canonicalize_mount_path(p)
            && !read_paths.contains(&clean)
        {
            read_paths.push(clean);
        }
    }
}

/// Build a hardened host `git` command that disables repo-controlled hooks, fsmonitor,
/// and external transport protocols so host-side `git` calls cannot execute untrusted repo code.
pub fn safe_git_command() -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "protocol.ext.allow=never",
    ]);
    cmd
}

/// Redact secret patterns from all user-visible strings inside a `TurnEvent`.
pub fn redact_turn_event(ev: crate::traits::TurnEvent) -> crate::traits::TurnEvent {
    use crate::context::output_compressor::redact_secrets;
    use crate::traits::TurnEvent;
    match ev {
        TurnEvent::Delta(t) => TurnEvent::Delta(redact_secrets(&t)),
        TurnEvent::Thinking(t) => TurnEvent::Thinking(redact_secrets(&t)),
        TurnEvent::ToolStarted { name, summary } => TurnEvent::ToolStarted {
            name,
            summary: redact_secrets(&summary),
        },
        TurnEvent::ToolFinished { name, ok, summary } => TurnEvent::ToolFinished {
            name,
            ok,
            summary: redact_secrets(&summary),
        },
        TurnEvent::Finished { full_text, model } => TurnEvent::Finished {
            full_text: redact_secrets(&full_text),
            model,
        },
        TurnEvent::Cancelled { partial_text } => TurnEvent::Cancelled {
            partial_text: redact_secrets(&partial_text),
        },
        TurnEvent::Error(e) => TurnEvent::Error(redact_secrets(&e)),
        TurnEvent::AskQuestion(mut card) => {
            card.prompt = redact_secrets(&card.prompt);
            card.options = card
                .options
                .into_iter()
                .map(|o| redact_secrets(&o))
                .collect();
            TurnEvent::AskQuestion(card)
        }
        other => other,
    }
}

/// Resolve the real `(gitdir, commondir)` for either a standard repo (`.git/` dir)
/// or a linked git worktree (`.git` file containing `gitdir: <path>` + optional `commondir` file).
fn resolve_git_dirs(worktree: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let dot_git = worktree.join(".git");
    if dot_git.is_dir() {
        let canon = std::fs::canonicalize(&dot_git).unwrap_or(dot_git);
        return (Some(canon.clone()), Some(canon));
    }
    if dot_git.is_file()
        && let Ok(raw) = std::fs::read_to_string(&dot_git)
        && let Some(line) = raw.lines().find(|l| l.trim_start().starts_with("gitdir:"))
    {
        let rel = line.trim_start().trim_start_matches("gitdir:").trim();
        if !rel.is_empty() {
            let p = PathBuf::from(rel);
            let resolved = if p.is_absolute() { p } else { worktree.join(p) };
            let gitdir = std::fs::canonicalize(&resolved).unwrap_or(resolved);
            let commondir = {
                let cd_file = gitdir.join("commondir");
                if cd_file.is_file()
                    && let Ok(cd_raw) = std::fs::read_to_string(&cd_file)
                {
                    let cd_rel = cd_raw.trim();
                    if !cd_rel.is_empty() {
                        let cp = PathBuf::from(cd_rel);
                        let joined = if cp.is_absolute() {
                            cp
                        } else {
                            gitdir.join(cp)
                        };
                        std::fs::canonicalize(&joined).unwrap_or(joined)
                    } else {
                        gitdir.clone()
                    }
                } else {
                    gitdir.clone()
                }
            };
            return (Some(gitdir), Some(commondir));
        }
    }
    (None, None)
}

/// Parse `hooksPath = <path>` inside a `[core]` section of a git config file (best-effort).
fn parse_core_hooks_path(config_path: &Path, worktree: &Path) -> Option<PathBuf> {
    let raw = std::fs::read_to_string(config_path).ok()?;
    let mut in_core = false;
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_core = t.eq_ignore_ascii_case("[core]");
            continue;
        }
        if in_core
            && let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case("hookspath")
        {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if !val.is_empty() && val != "/dev/null" {
                let p = PathBuf::from(val);
                return Some(if p.is_absolute() { p } else { worktree.join(p) });
            }
        }
    }
    None
}

fn collect_git_hook_targets(worktree: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut hook_dirs: Vec<PathBuf> = Vec::new();
    let mut config_files: Vec<PathBuf> = Vec::new();
    let push_unique = |list: &mut Vec<PathBuf>, p: PathBuf| {
        if !list.contains(&p) {
            list.push(p);
        }
    };

    let (gitdir, commondir) = resolve_git_dirs(worktree);
    for gd in [&gitdir, &commondir].into_iter().flatten() {
        push_unique(&mut hook_dirs, gd.join("hooks"));
        let cfg = gd.join("config");
        if let Some(hp) = parse_core_hooks_path(&cfg, worktree) {
            push_unique(&mut hook_dirs, hp);
        }
        push_unique(&mut config_files, cfg);
    }
    push_unique(&mut hook_dirs, worktree.join(".husky"));
    (hook_dirs, config_files)
}

/// Snapshot & integrity guard for `.git/hooks/*`, linked-worktree `commondir/hooks/*`,
/// `core.hooksPath`, `.git/config`, and `.husky/*` so a sandboxed agent cannot plant
/// persistent host-side git hooks (`W-03`, `F2`).
#[derive(Debug, Clone, Default)]
pub struct GitHookSnapshot {
    dirs: Vec<HookDirectory>,
    missing: Vec<PathBuf>,
    pointers: Vec<(PathBuf, Vec<u8>)>,
}

#[derive(Debug, Clone)]
struct HookDirectory {
    path: PathBuf,
    handle: std::sync::Arc<std::fs::File>,
    config_only: bool,
    restore: bool,
    skipped: std::collections::HashSet<std::ffi::OsString>,
    files: HashMap<std::ffi::OsString, (Vec<u8>, std::fs::Permissions)>,
}

impl HookDirectory {
    fn pinned(&self) -> PathBuf {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!("/proc/self/fd/{}", self.handle.as_raw_fd()))
    }
    fn names(&self) -> std::io::Result<Vec<std::ffi::OsString>> {
        if self.config_only {
            return Ok(vec!["config".into()]);
        }
        // A custom hooksPath can name an ordinary source directory. Only
        // Git's hook entry points are candidates for integrity restoration.
        std::fs::read_dir(self.pinned())?
            .map(|entry| entry.map(|e| e.file_name()))
            .filter(|entry| {
                entry.as_ref().map_or(true, |name| {
                    matches!(
                        name.to_str(),
                        Some(
                            "applypatch-msg"
                                | "pre-applypatch"
                                | "post-applypatch"
                                | "pre-commit"
                                | "pre-merge-commit"
                                | "prepare-commit-msg"
                                | "commit-msg"
                                | "post-commit"
                                | "pre-rebase"
                                | "post-checkout"
                                | "post-merge"
                                | "pre-push"
                                | "pre-receive"
                                | "update"
                                | "proc-receive"
                                | "post-receive"
                                | "post-update"
                                | "reference-transaction"
                                | "push-to-checkout"
                                | "pre-auto-gc"
                                | "post-rewrite"
                                | "sendemail-validate"
                                | "fsmonitor-watchman"
                                | "p4-changelist"
                                | "p4-prepare-changelist"
                                | "p4-post-changelist"
                                | "p4-pre-submit"
                                | "post-index-change"
                        )
                    )
                })
            })
            .collect()
    }
    fn capture(path: PathBuf, config_only: bool) -> Option<Self> {
        if path.canonicalize().ok()? != path || !path.is_dir() {
            return None;
        }
        let handle = std::sync::Arc::new(std::fs::File::open(&path).ok()?);
        let mut dir = Self {
            path,
            handle,
            config_only,
            restore: config_only,
            skipped: Default::default(),
            files: HashMap::new(),
        };
        if dir.pinned().canonicalize().ok()? != dir.path {
            return None;
        }
        for name in dir.names().ok()? {
            let file = dir.pinned().join(&name);
            if config_only && !file.try_exists().ok()? && !file.is_symlink() {
                continue;
            }
            let m = file.symlink_metadata().ok()?;
            if !m.is_file() {
                dir.skipped.insert(name);
                continue;
            }
            dir.files
                .insert(name, (std::fs::read(file).ok()?, m.permissions()));
        }
        Some(dir)
    }
}

impl GitHookSnapshot {
    pub fn capture(worktree: &Path) -> Self {
        let (hooks, configs) = collect_git_hook_targets(worktree);
        let mut snapshot = Self::default();
        let dot = worktree.join(".git");
        if dot.is_file() {
            let Some(admin) = configs.first().and_then(|p| p.parent()) else {
                return snapshot;
            };
            if admin
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                != Some(".git".as_ref())
                || admin.parent().and_then(Path::file_name) != Some("worktrees".as_ref())
                || std::fs::read_to_string(admin.join("gitdir"))
                    .ok()
                    .as_deref()
                    != Some(&format!("{}\n", dot.display()))
                || std::fs::read_to_string(admin.join("commondir"))
                    .ok()
                    .as_deref()
                    != Some("../..\n")
            {
                return snapshot;
            }
            for path in [dot, admin.join("gitdir"), admin.join("commondir")] {
                if path.is_symlink() {
                    return Self::default();
                }
                let Ok(bytes) = std::fs::read(&path) else {
                    return Self::default();
                };
                snapshot.pointers.push((path, bytes));
            }
        } else if dot.is_symlink() {
            return snapshot;
        }
        for path in hooks {
            if !path.starts_with(worktree)
                && !configs.iter().any(|c| c.with_file_name("hooks") == path)
            {
                continue;
            }
            if let Some(mut dir) = HookDirectory::capture(path.clone(), false) {
                dir.restore = configs.iter().any(|c| c.with_file_name("hooks") == path)
                    || (path != worktree
                        && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            matches!(n, ".husky" | ".githooks") || n.ends_with("-hooks")
                        }));
                snapshot.dirs.push(dir);
            } else {
                snapshot.missing.push(path);
            }
        }
        for cfg in configs {
            if let Some(dir) = HookDirectory::capture(cfg.parent().unwrap().into(), true) {
                snapshot.dirs.push(dir);
            }
        }
        snapshot
    }

    /// Never derive restore destinations from post-turn repository metadata.
    /// Pin parent directories and replace entries atomically, including hard links.
    pub fn verify_and_restore(&self, _worktree: &Path) -> Vec<PathBuf> {
        use std::io::Write;
        let mut changed = Vec::new();
        for path in &self.missing {
            if path.symlink_metadata().is_ok() {
                changed.push(path.clone());
            }
        }
        for (path, bytes) in &self.pointers {
            if path.is_symlink() || std::fs::read(path).as_ref().ok() != Some(bytes) {
                changed.push(path.clone());
            }
        }
        for dir in &self.dirs {
            let pinned = dir.pinned();
            if pinned.canonicalize().ok().as_ref() != Some(&dir.path)
                || dir.path.canonicalize().ok().as_ref() != Some(&dir.path)
            {
                changed.push(dir.path.clone());
                continue;
            }
            let Ok(mut names) = dir.names() else {
                changed.push(dir.path.clone());
                continue;
            };
            names.extend(dir.files.keys().cloned());
            names.sort();
            names.dedup();
            for name in names {
                if dir.skipped.contains(&name) {
                    continue;
                }
                let file = pinned.join(&name);
                if let Some((bytes, mode)) = dir.files.get(&name) {
                    if file
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions() == *mode)
                        && std::fs::read(&file).as_ref().ok() == Some(bytes)
                    {
                        continue;
                    }
                    changed.push(dir.path.join(name));
                    if dir.restore
                        && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&pinned)
                        && tmp.write_all(bytes).is_ok()
                        && tmp.as_file().set_permissions(mode.clone()).is_ok()
                    {
                        let _ = tmp.persist(file);
                    }
                } else if file.symlink_metadata().is_ok() {
                    changed.push(dir.path.join(name));
                    if dir.restore {
                        let _ = std::fs::remove_file(file);
                    }
                }
            }
        }
        changed
    }
}

/// SQLite `kv_settings` key for workspace-scoped Warden egress host overrides:
/// `warden_allow_hosts:<canonical_project>:<runtime>`.
pub fn warden_allow_hosts_kv_key(project: &str, runtime: &str) -> String {
    let trimmed = project.trim();
    let proj = std::fs::canonicalize(trimmed)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| trimmed.to_string());
    let rt = crate::runtime::model_sync::canonical_provider_key(runtime);
    format!("warden_allow_hosts:{proj}:{rt}")
}

/// Load persisted workspace-scoped Warden allowlist hosts for `(project, runtime)` (validated).
pub fn load_workspace_warden_allow_hosts(
    store: &crate::store::QuelStore,
    project: &str,
    runtime: &str,
) -> Vec<String> {
    let key = warden_allow_hosts_kv_key(project, runtime);
    let Ok(Some(raw)) = store.get_setting(&key) else {
        return Vec::new();
    };
    let parsed: Vec<String> = serde_json::from_str(&raw).unwrap_or_else(|_| {
        raw.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    });
    let mut out = Vec::with_capacity(parsed.len());
    for h in parsed {
        let trimmed = h.trim();
        if is_valid_egress_host(trimmed) && !out.iter().any(|x| x == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// Persist an additional allowed egress `host` for `(project, runtime)` in `kv_settings`.
pub fn persist_workspace_warden_allow_host(
    store: &crate::store::QuelStore,
    project: &str,
    runtime: &str,
    host: &str,
) -> Result<Vec<String>> {
    let trimmed = host.trim();
    if !is_valid_egress_host(trimmed) {
        anyhow::bail!("invalid or unsafe egress host `{trimmed}`");
    }
    let mut hosts = load_workspace_warden_allow_hosts(store, project, runtime);
    if !hosts.iter().any(|h| h == trimmed) {
        hosts.push(trimmed.to_string());
    }
    let key = warden_allow_hosts_kv_key(project, runtime);
    let serialized = serde_json::to_string(&hosts)?;
    store.set_setting(&key, &serialized)?;
    Ok(hosts)
}

/// List all `(runtime, hosts)` pairs persisted for `project` in `kv_settings`.
pub fn list_workspace_warden_allow_hosts(
    store: &crate::store::QuelStore,
    project: &str,
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for desc in crate::runtime::RUNTIME_DESCRIPTORS {
        let hosts = load_workspace_warden_allow_hosts(store, project, desc.id);
        if !hosts.is_empty() {
            out.push((desc.id.to_string(), hosts));
        }
    }
    out
}

/// Remove a specific persisted `host` for `(project, runtime)`.
pub fn remove_workspace_warden_allow_host(
    store: &crate::store::QuelStore,
    project: &str,
    runtime: &str,
    host: &str,
) -> Result<Vec<String>> {
    let mut hosts = load_workspace_warden_allow_hosts(store, project, runtime);
    let trimmed = host.trim();
    hosts.retain(|h| h != trimmed);
    let key = warden_allow_hosts_kv_key(project, runtime);
    let serialized = serde_json::to_string(&hosts)?;
    store.set_setting(&key, &serialized)?;
    Ok(hosts)
}

/// Clear all persisted egress host overrides for `(project, runtime)` (or all runtimes if `None`).
pub fn clear_workspace_warden_allow_hosts(
    store: &crate::store::QuelStore,
    project: &str,
    runtime: Option<&str>,
) -> Result<()> {
    match runtime {
        Some(rt) => {
            let key = warden_allow_hosts_kv_key(project, rt);
            store.set_setting(&key, "[]")
        }
        None => {
            for desc in crate::runtime::RUNTIME_DESCRIPTORS {
                let key = warden_allow_hosts_kv_key(project, desc.id);
                store.set_setting(&key, "[]")?;
            }
            Ok(())
        }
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
            if is_sensitive_filename(&name) {
                return Err(WardenError::SensitiveFileInWorktree(
                    path.to_string_lossy().into_owned(),
                ));
            }
            if let Ok(raw_target) = std::fs::read_link(&path)
                && is_sensitive_symlink_target(&raw_target)
            {
                return Err(WardenError::SensitiveFileInWorktree(format!(
                    "{} -> {}",
                    path.display(),
                    raw_target.display()
                )));
            }
            if let Ok(resolved) = std::fs::canonicalize(&path)
                && is_sensitive_symlink_target(&resolved)
            {
                return Err(WardenError::SensitiveFileInWorktree(format!(
                    "{} -> {}",
                    path.display(),
                    resolved.display()
                )));
            }
            // Ignore harmless external symlinks (e.g. /run/systemd/resolve/stub-resolv.conf,
            // /usr/..., /nix/store/...) and never recurse into symlinked directories.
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

pub(crate) fn strip_ansi_escapes(s: &str) -> String {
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

pub(crate) fn is_sensitive_filename(name: &str) -> bool {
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

/// Schema version for durable typed approval grants.
/// Legacy records (`schema_version < APPROVAL_POLICY_SCHEMA_VERSION`) are invalidated on load
/// rather than silently acquiring new privileges without explicit scope bindings.
pub const APPROVAL_POLICY_SCHEMA_VERSION: u32 = 2;

/// Default TTL (8 hours) for explicit thread-scoped persistent approval grants.
pub const DEFAULT_SCOPED_GRANT_TTL_SECS: i64 = 8 * 60 * 60;

/// Default TTL (5 minutes) for single-use (`Once`) approval grants.
pub const DEFAULT_ONCE_GRANT_TTL_SECS: i64 = 5 * 60;

/// Current wall-clock UNIX timestamp in seconds.
pub fn approval_now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Whether an approval grant is single-use or explicitly persisted for a narrow scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalGrantKind {
    Once,
    ScopedPersistent,
}

/// Typed operation identity bound into every durable approval grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOperation {
    ShellCommand,
    FileEdit,
    EgressHost,
    ExternalRead,
    CreatePrivilegedBot,
}

impl ApprovalOperation {
    pub fn label(self) -> &'static str {
        match self {
            Self::ShellCommand => "shell_command",
            Self::FileEdit => "file_edit",
            Self::EgressHost => "egress_host",
            Self::ExternalRead => "external_read",
            Self::CreatePrivilegedBot => "create_privileged_bot",
        }
    }
}

/// Explicit, normalized execution context evaluated immediately before allowing an action.
/// Never derived from LLM summaries, raw prompts, or fuzzy string matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalScopeContext {
    pub operation: ApprovalOperation,
    pub normalized_target: String,
    pub workspace_root: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub permission_mode: crate::models::PermissionMode,
    pub policy_digest: String,
}

/// Compute a deterministic SHA-256 policy digest binding effective workspace, bot role/powers,
/// permission mode, and base network policy. Any policy or role change invalidates prior grants.
pub fn approval_policy_digest(
    workspace_root: &Path,
    bot_handle: &str,
    mode: crate::models::PermissionMode,
    allow_edits: bool,
    allow_shell: bool,
    allow_hosts: &[String],
) -> String {
    use sha2::{Digest, Sha256};

    let canon_ws =
        std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let mut hosts: Vec<String> = allow_hosts
        .iter()
        .map(|h| normalize_egress_domain(h))
        .filter(|h| !h.is_empty())
        .collect();
    hosts.sort();
    hosts.dedup();

    let mut hasher = Sha256::new();
    hasher.update(format!("v{APPROVAL_POLICY_SCHEMA_VERSION}\0").as_bytes());
    hasher.update(canon_ws.to_string_lossy().as_bytes());
    hasher.update(b"\0");
    hasher.update(
        display_bot_handle(bot_handle)
            .to_ascii_lowercase()
            .as_bytes(),
    );
    hasher.update(b"\0");
    hasher.update(mode.label().as_bytes());
    hasher.update(format!("\0edits={allow_edits}\0shell={allow_shell}\0").as_bytes());
    for h in hosts {
        hasher.update(h.as_bytes());
        hasher.update(b",");
    }
    format!("{:x}", hasher.finalize())
}

/// Durable, narrowly scoped approval grant stored in local SQLite (`kv_settings`).
/// Never stores secrets or raw prompts; `reason` is redacted before storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurableApprovalGrant {
    pub approval_id: String,
    pub schema_version: u32,
    pub kind: ApprovalGrantKind,
    pub operation: ApprovalOperation,
    pub normalized_target: String,
    pub workspace_root: String,
    pub thread_id: String,
    pub bot_handle: String,
    pub permission_mode: crate::models::PermissionMode,
    pub policy_version: u32,
    pub policy_digest: String,
    pub created_at_unix: i64,
    pub expires_at_unix: i64,
    pub consumed: bool,
    pub revoked: bool,
    pub reason: String,
}

/// Explicit outcome of checking or atomically claiming a durable approval grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantCheckOutcome {
    Authorized {
        approval_id: String,
        kind: ApprovalGrantKind,
    },
    NoMatchingGrant,
    Expired,
    Revoked,
    AlreadyConsumed,
    PolicyChanged,
    ScopeMismatch,
    PermissionCeilingDenied,
}

impl GrantCheckOutcome {
    pub fn is_authorized(&self) -> bool {
        matches!(self, Self::Authorized { .. })
    }
}

/// Normalize a workspace root path string consistently for scope comparisons.
pub fn normalize_approval_workspace(workspace_root: &str) -> String {
    let trimmed = workspace_root.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    std::fs::canonicalize(trimmed)
        .unwrap_or_else(|_| PathBuf::from(trimmed))
        .to_string_lossy()
        .into_owned()
}

fn normalize_grant_target(
    operation: ApprovalOperation,
    kind: ApprovalGrantKind,
    raw: &str,
) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("approval target must not be empty".into());
    }
    match operation {
        ApprovalOperation::ShellCommand => {
            if command_has_shell_injection(trimmed) {
                return Err(
                    "chained or injected shell commands cannot be persisted as scoped grants"
                        .into(),
                );
            }
            match kind {
                ApprovalGrantKind::ScopedPersistent => {
                    safe_command_prefix(trimmed).ok_or_else(|| {
                        "command is not eligible for persistent prefix allowlisting".to_string()
                    })
                }
                ApprovalGrantKind::Once => Ok(trimmed.to_string()),
            }
        }
        ApprovalOperation::EgressHost => {
            let host = normalize_egress_domain(trimmed);
            if host.is_empty() || !is_valid_egress_host(&host) {
                return Err(format!("invalid egress host `{trimmed}`"));
            }
            Ok(host)
        }
        ApprovalOperation::FileEdit | ApprovalOperation::ExternalRead => {
            Ok(std::fs::canonicalize(trimmed)
                .unwrap_or_else(|_| PathBuf::from(trimmed))
                .to_string_lossy()
                .into_owned())
        }
        ApprovalOperation::CreatePrivilegedBot => {
            if kind == ApprovalGrantKind::ScopedPersistent {
                return Err("privileged bot creation can only be approved once".into());
            }
            Ok(display_bot_handle(trimmed).to_ascii_lowercase())
        }
    }
}

fn grant_target_matches(grant: &DurableApprovalGrant, requested_target: &str) -> bool {
    let req = requested_target.trim();
    if req.is_empty() {
        return false;
    }
    match grant.operation {
        ApprovalOperation::ShellCommand => match grant.kind {
            ApprovalGrantKind::ScopedPersistent => {
                command_matches_prefix(req, &grant.normalized_target)
            }
            ApprovalGrantKind::Once => {
                !command_has_shell_injection(req) && req == grant.normalized_target
            }
        },
        ApprovalOperation::EgressHost => host_matches_domain(req, &grant.normalized_target),
        ApprovalOperation::FileEdit | ApprovalOperation::ExternalRead => {
            let req_norm = std::fs::canonicalize(req)
                .unwrap_or_else(|_| PathBuf::from(req))
                .to_string_lossy()
                .into_owned();
            req_norm == grant.normalized_target
        }
        ApprovalOperation::CreatePrivilegedBot => {
            display_bot_handle(req).to_ascii_lowercase() == grant.normalized_target
        }
    }
}

fn operation_allowed_by_permission_ceiling(
    op: ApprovalOperation,
    mode: crate::models::PermissionMode,
) -> bool {
    use crate::models::PermissionMode;
    match op {
        ApprovalOperation::ShellCommand | ApprovalOperation::FileEdit => {
            !matches!(mode, PermissionMode::Plan)
        }
        ApprovalOperation::EgressHost
        | ApprovalOperation::ExternalRead
        | ApprovalOperation::CreatePrivilegedBot => true,
    }
}

fn validate_durable_grant(grant: &DurableApprovalGrant) -> bool {
    if grant.schema_version != APPROVAL_POLICY_SCHEMA_VERSION
        || grant.policy_version != APPROVAL_POLICY_SCHEMA_VERSION
    {
        return false;
    }
    if grant.approval_id.trim().is_empty()
        || grant.workspace_root.trim().is_empty()
        || grant.thread_id.trim().is_empty()
        || grant.bot_handle.trim().is_empty()
        || grant.policy_digest.trim().is_empty()
        || grant.normalized_target.trim().is_empty()
    {
        return false;
    }
    if grant.expires_at_unix <= grant.created_at_unix {
        return false;
    }
    match grant.operation {
        ApprovalOperation::ShellCommand => match grant.kind {
            ApprovalGrantKind::ScopedPersistent => {
                safe_command_prefix(&grant.normalized_target).as_deref()
                    == Some(grant.normalized_target.as_str())
            }
            ApprovalGrantKind::Once => !command_has_shell_injection(&grant.normalized_target),
        },
        ApprovalOperation::EgressHost => is_valid_egress_host(&grant.normalized_target),
        ApprovalOperation::CreatePrivilegedBot => grant.kind == ApprovalGrantKind::Once,
        ApprovalOperation::FileEdit | ApprovalOperation::ExternalRead => true,
    }
}

/// SQLite `kv_settings` key for a thread-scoped Warden allowlist. Never a global policy key.
pub fn thread_approval_allowlist_kv_key(thread_id: &str) -> String {
    format!("thread_approval_allowlist:{}", thread_id.trim())
}

/// One legacy scoped auto-approve rule for a single workspace thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadAllowRule {
    CommandPrefix { prefix: String },
    EgressDomain { domain: String },
}

/// Per-thread durable Warden approval allowlist persisted in `kv_settings` keyed by `thread_id`.
/// Binds every durable grant to operation, normalized target, workspace, thread, bot, permission
/// mode, policy digest, expiry, and single-use consumption/revocation state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadApprovalAllowlist {
    #[serde(default)]
    pub schema_version: u32,
    pub thread_id: String,
    #[serde(default)]
    pub rules: Vec<ThreadAllowRule>,
    #[serde(default)]
    pub grants: Vec<DurableApprovalGrant>,
}

impl ThreadApprovalAllowlist {
    pub fn new(thread_id: impl Into<String>) -> Self {
        Self {
            schema_version: APPROVAL_POLICY_SCHEMA_VERSION,
            thread_id: thread_id.into(),
            rules: Vec::new(),
            grants: Vec::new(),
        }
    }

    /// Mint and store a narrowly scoped persistent grant for `ctx`.
    pub fn grant_scoped(
        &mut self,
        ctx: &ApprovalScopeContext,
        reason: &str,
        ttl_secs: i64,
        now_unix: i64,
    ) -> std::result::Result<DurableApprovalGrant, String> {
        self.insert_grant(
            ApprovalGrantKind::ScopedPersistent,
            ctx,
            reason,
            ttl_secs,
            now_unix,
        )
    }

    /// Mint and store a single-use (`Once`) grant for `ctx`.
    pub fn grant_once(
        &mut self,
        ctx: &ApprovalScopeContext,
        reason: &str,
        ttl_secs: i64,
        now_unix: i64,
    ) -> std::result::Result<DurableApprovalGrant, String> {
        self.insert_grant(ApprovalGrantKind::Once, ctx, reason, ttl_secs, now_unix)
    }

    fn insert_grant(
        &mut self,
        kind: ApprovalGrantKind,
        ctx: &ApprovalScopeContext,
        reason: &str,
        ttl_secs: i64,
        now_unix: i64,
    ) -> std::result::Result<DurableApprovalGrant, String> {
        if ctx.thread_id.trim() != self.thread_id.trim() {
            return Err("approval grant thread_id does not match allowlist thread".into());
        }
        if !operation_allowed_by_permission_ceiling(ctx.operation, ctx.permission_mode) {
            return Err(format!(
                "{} cannot be granted in {} mode",
                ctx.operation.label(),
                ctx.permission_mode.label()
            ));
        }
        let ws = normalize_approval_workspace(&ctx.workspace_root);
        if ws.is_empty() {
            return Err("approval grant requires a canonical workspace_root".into());
        }
        let bot = display_bot_handle(&ctx.bot_handle).to_ascii_lowercase();
        let digest = ctx.policy_digest.trim().to_string();
        if digest.is_empty() {
            return Err("approval grant requires a non-empty policy_digest".into());
        }
        let normalized_target =
            normalize_grant_target(ctx.operation, kind, &ctx.normalized_target)?;
        let ttl = ttl_secs.max(1);
        let safe_reason = crate::context::redact_secrets(reason.trim())
            .chars()
            .take(160)
            .collect::<String>();

        self.schema_version = APPROVAL_POLICY_SCHEMA_VERSION;
        // Deduplicate active identical ScopedPersistent grants by refreshing expiry instead of duplicating.
        if kind == ApprovalGrantKind::ScopedPersistent
            && let Some(existing) = self.grants.iter_mut().find(|g| {
                g.kind == ApprovalGrantKind::ScopedPersistent
                    && !g.revoked
                    && g.operation == ctx.operation
                    && g.normalized_target == normalized_target
                    && g.workspace_root == ws
                    && g.thread_id == self.thread_id
                    && g.bot_handle == bot
                    && g.permission_mode == ctx.permission_mode
                    && g.policy_digest == digest
            })
        {
            existing.expires_at_unix = now_unix.saturating_add(ttl);
            if !safe_reason.is_empty() {
                existing.reason = safe_reason;
            }
            return Ok(existing.clone());
        }

        let grant = DurableApprovalGrant {
            approval_id: uuid::Uuid::now_v7().to_string(),
            schema_version: APPROVAL_POLICY_SCHEMA_VERSION,
            kind,
            operation: ctx.operation,
            normalized_target,
            workspace_root: ws,
            thread_id: self.thread_id.clone(),
            bot_handle: bot,
            permission_mode: ctx.permission_mode,
            policy_version: APPROVAL_POLICY_SCHEMA_VERSION,
            policy_digest: digest,
            created_at_unix: now_unix,
            expires_at_unix: now_unix.saturating_add(ttl),
            consumed: false,
            revoked: false,
            reason: safe_reason,
        };
        self.grants.push(grant.clone());
        Ok(grant)
    }

    /// Evaluate whether an active, non-expired, unrevoked grant authorizes `ctx` without consuming.
    pub fn check_grant(&self, ctx: &ApprovalScopeContext, now_unix: i64) -> GrantCheckOutcome {
        self.evaluate_grant(ctx, now_unix).0
    }

    /// Evaluate and (for `ApprovalGrantKind::Once`) atomically mark the matching grant consumed.
    pub fn claim_grant(&mut self, ctx: &ApprovalScopeContext, now_unix: i64) -> GrantCheckOutcome {
        let (outcome, matched_idx) = self.evaluate_grant(ctx, now_unix);
        if let Some(idx) = matched_idx
            && let Some(grant) = self.grants.get_mut(idx)
            && grant.kind == ApprovalGrantKind::Once
        {
            grant.consumed = true;
        }
        outcome
    }

    fn evaluate_grant(
        &self,
        ctx: &ApprovalScopeContext,
        now_unix: i64,
    ) -> (GrantCheckOutcome, Option<usize>) {
        if !operation_allowed_by_permission_ceiling(ctx.operation, ctx.permission_mode) {
            return (GrantCheckOutcome::PermissionCeilingDenied, None);
        }
        if ctx.thread_id.trim() != self.thread_id.trim() {
            return (GrantCheckOutcome::ScopeMismatch, None);
        }
        let ws = normalize_approval_workspace(&ctx.workspace_root);
        let bot = display_bot_handle(&ctx.bot_handle).to_ascii_lowercase();
        let digest = ctx.policy_digest.trim();
        if ws.is_empty() || digest.is_empty() {
            return (GrantCheckOutcome::ScopeMismatch, None);
        }

        let mut best_denial = GrantCheckOutcome::NoMatchingGrant;
        // Prefer ScopedPersistent before Once so persistent grants don't burn a Once token.
        for preferred_kind in [ApprovalGrantKind::ScopedPersistent, ApprovalGrantKind::Once] {
            for (idx, grant) in self.grants.iter().enumerate() {
                if grant.kind != preferred_kind || grant.operation != ctx.operation {
                    continue;
                }
                if !validate_durable_grant(grant) {
                    continue;
                }
                if !grant_target_matches(grant, &ctx.normalized_target) {
                    continue;
                }
                if grant.workspace_root != ws
                    || grant.thread_id != self.thread_id
                    || grant.bot_handle != bot
                    || grant.permission_mode != ctx.permission_mode
                {
                    if best_denial == GrantCheckOutcome::NoMatchingGrant {
                        best_denial = GrantCheckOutcome::ScopeMismatch;
                    }
                    continue;
                }
                if grant.policy_digest != digest {
                    best_denial = GrantCheckOutcome::PolicyChanged;
                    continue;
                }
                if grant.revoked {
                    best_denial = GrantCheckOutcome::Revoked;
                    continue;
                }
                if grant.consumed {
                    best_denial = GrantCheckOutcome::AlreadyConsumed;
                    continue;
                }
                if now_unix >= grant.expires_at_unix {
                    best_denial = GrantCheckOutcome::Expired;
                    continue;
                }
                return (
                    GrantCheckOutcome::Authorized {
                        approval_id: grant.approval_id.clone(),
                        kind: grant.kind,
                    },
                    Some(idx),
                );
            }
        }
        (best_denial, None)
    }

    /// Revoke a specific grant by `approval_id`. Returns `true` if found and revoked.
    pub fn revoke_grant(&mut self, approval_id: &str) -> bool {
        if let Some(g) = self
            .grants
            .iter_mut()
            .find(|g| g.approval_id == approval_id)
        {
            g.revoked = true;
            return true;
        }
        false
    }

    /// Revoke every durable grant in this thread allowlist.
    pub fn revoke_all(&mut self) {
        for g in &mut self.grants {
            g.revoked = true;
        }
        self.rules.clear();
    }

    /// Return active, non-expired, scope-matched egress domains for the exact workspace/bot/mode/policy.
    pub fn active_egress_domains(
        &self,
        workspace_root: &str,
        bot_handle: &str,
        mode: crate::models::PermissionMode,
        policy_digest: &str,
        now_unix: i64,
    ) -> Vec<String> {
        let ws = normalize_approval_workspace(workspace_root);
        let bot = display_bot_handle(bot_handle).to_ascii_lowercase();
        let digest = policy_digest.trim();
        let mut out = Vec::new();
        for g in &self.grants {
            if g.operation == ApprovalOperation::EgressHost
                && g.kind == ApprovalGrantKind::ScopedPersistent
                && validate_durable_grant(g)
                && !g.revoked
                && !g.consumed
                && now_unix < g.expires_at_unix
                && g.workspace_root == ws
                && g.thread_id == self.thread_id
                && g.bot_handle == bot
                && g.permission_mode == mode
                && g.policy_digest == digest
                && !out.contains(&g.normalized_target)
            {
                out.push(g.normalized_target.clone());
            }
        }
        out
    }

    pub fn add_command_prefix(&mut self, prefix: &str) -> bool {
        let Some(clean) = safe_command_prefix(prefix) else {
            return false;
        };
        if !self
            .rules
            .iter()
            .any(|r| matches!(r, ThreadAllowRule::CommandPrefix { prefix: p } if p == &clean))
        {
            self.rules
                .push(ThreadAllowRule::CommandPrefix { prefix: clean });
        }
        true
    }

    pub fn add_egress_domain(&mut self, domain: &str) -> bool {
        let clean = normalize_egress_domain(domain);
        if clean.is_empty() || !is_valid_egress_host(&clean) {
            return false;
        }
        if !self
            .rules
            .iter()
            .any(|r| matches!(r, ThreadAllowRule::EgressDomain { domain: d } if d == &clean))
        {
            self.rules
                .push(ThreadAllowRule::EgressDomain { domain: clean });
        }
        true
    }

    /// Strict token-boundary match. Rejects chained/injected commands even when they start
    /// with an allowlisted prefix (`cargo test && rm -rf /`).
    pub fn matches_command(&self, cmd: &str) -> bool {
        if command_has_shell_injection(cmd) {
            return false;
        }
        let now = approval_now_unix();
        let grant_hit = self.grants.iter().any(|g| {
            g.operation == ApprovalOperation::ShellCommand
                && g.kind == ApprovalGrantKind::ScopedPersistent
                && validate_durable_grant(g)
                && !g.revoked
                && !g.consumed
                && now < g.expires_at_unix
                && grant_target_matches(g, cmd)
        });
        if grant_hit {
            return true;
        }
        self.rules.iter().any(|rule| match rule {
            ThreadAllowRule::CommandPrefix { prefix } => command_matches_prefix(cmd, prefix),
            ThreadAllowRule::EgressDomain { .. } => false,
        })
    }

    /// Strict host-boundary match (`crates.io` matches `static.crates.io`, never `evilcrates.io`).
    pub fn matches_domain(&self, domain: &str) -> bool {
        let host = normalize_egress_domain(domain);
        if host.is_empty() {
            return false;
        }
        let now = approval_now_unix();
        let grant_hit = self.grants.iter().any(|g| {
            g.operation == ApprovalOperation::EgressHost
                && g.kind == ApprovalGrantKind::ScopedPersistent
                && validate_durable_grant(g)
                && !g.revoked
                && !g.consumed
                && now < g.expires_at_unix
                && host_matches_domain(&host, &g.normalized_target)
        });
        if grant_hit {
            return true;
        }
        self.rules.iter().any(|rule| match rule {
            ThreadAllowRule::EgressDomain { domain } => host_matches_domain(&host, domain),
            ThreadAllowRule::CommandPrefix { .. } => false,
        })
    }
}

/// True when `cmd` contains shell chaining or substitution that can bypass a prefix allowlist.
pub fn command_has_shell_injection(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    trimmed.contains("&&")
        || trimmed.contains("||")
        || trimmed.contains(';')
        || trimmed.contains('|')
        || trimmed.contains("$(")
        || trimmed.contains('`')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
}

/// Extract a safe allowlist prefix (`cargo test --workspace` → `cargo test`). Returns `None`
/// for injected, empty, or dangerous bare shells/interpreters/destructive commands (F5) so they
/// can never be wildcard-unlocked for the rest of a thread.
pub fn safe_command_prefix(cmd: &str) -> Option<String> {
    if command_has_shell_injection(cmd) {
        return None;
    }
    let mut parts = cmd.split_whitespace();
    let first = parts.next()?;
    let first_base = Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(first)
        .to_ascii_lowercase();
    if matches!(
        first_base.as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "python"
            | "python3"
            | "node"
            | "bun"
            | "deno"
            | "perl"
            | "ruby"
            | "rm"
            | "rmdir"
            | "dd"
            | "sudo"
            | "su"
            | "chmod"
            | "chown"
            | "rsync"
            | "curl"
            | "wget"
            | "eval"
            | "exec"
    ) {
        return None;
    }
    if let Some(second) = parts.next()
        && !second.starts_with('-')
        && !second.contains('/')
        && !second.contains("://")
    {
        Some(format!("{first} {second}"))
    } else {
        Some(first.to_string())
    }
}

/// Sanitize untrusted agent/tool output against terminal escape injection (N7):
/// strips OSC 52 (clipboard hijack), OSC 8 (hyperlink spoofing), OSC 7/title, and CSI sequences.
pub fn sanitize_tui_escapes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                // OSC sequence: skip until BEL (0x07) or ST (`ESC \`).
                i += 2;
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                // CSI sequence: skip until final byte 0x40..=0x7e.
                i += 2;
                while i < bytes.len() {
                    let b = bytes[i];
                    i += 1;
                    if (0x40..=0x7e).contains(&b) {
                        break;
                    }
                }
                continue;
            }
            i += 1;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn command_matches_prefix(cmd: &str, prefix: &str) -> bool {
    if command_has_shell_injection(cmd) || command_has_shell_injection(prefix) {
        return false;
    }
    let cmd = cmd.trim();
    let prefix = prefix.trim();
    if cmd.is_empty() || prefix.is_empty() {
        return false;
    }
    if cmd == prefix {
        return true;
    }
    cmd.starts_with(prefix) && cmd.as_bytes().get(prefix.len()) == Some(&b' ')
}

fn normalize_egress_domain(domain: &str) -> String {
    domain
        .trim()
        .trim_start_matches("*.")
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    let host = normalize_egress_domain(host);
    let domain = normalize_egress_domain(domain);
    if host.is_empty() || domain.is_empty() {
        return false;
    }
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// How far a blocked Warden action could reach if approved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlastRadius {
    ReadOnly,
    WritesFiles(usize),
    Network,
    System,
}

impl BlastRadius {
    pub fn label(self) -> String {
        match self {
            Self::ReadOnly => "Read-only — no files or network change".into(),
            Self::WritesFiles(1) => "Writes 1 file in the worktree".into(),
            Self::WritesFiles(n) => format!("Writes {n} files in the worktree"),
            Self::Network => "Network — talks to an outside host".into(),
            Self::System => "System — can change the machine or chain extra commands".into(),
        }
    }
}

/// Plain-English 4-field summary of a pending Warden exec/egress/write request. Never YAML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRiskCard {
    pub bot_handle: String,
    pub action_summary: String,
    pub blocked_reason: String,
    pub blast_radius: BlastRadius,
}

impl ApprovalRiskCard {
    pub fn from_exec(bot_handle: &str, command: &str) -> Self {
        let handle = display_bot_handle(bot_handle);
        let cmd = command.trim();
        let injected = command_has_shell_injection(cmd);
        let blast_radius = classify_exec_blast_radius(cmd);
        Self {
            bot_handle: handle.clone(),
            action_summary: format!("{handle} wants to run `{cmd}`"),
            blocked_reason: if injected {
                "Warden blocked a chained or injected shell command until you review it".into()
            } else {
                "Warden paused this command until you approve it for this thread".into()
            },
            blast_radius,
        }
    }

    pub fn from_egress(bot_handle: &str, host: &str) -> Self {
        let handle = display_bot_handle(bot_handle);
        let host = host.trim();
        Self {
            bot_handle: handle.clone(),
            action_summary: format!("{handle} wants to reach `{host}`"),
            blocked_reason: format!(
                "Warden blocked outbound network to `{host}` because it is not on this thread's allowlist"
            ),
            blast_radius: BlastRadius::Network,
        }
    }

    pub fn from_write(bot_handle: &str, path: &str, file_count: usize) -> Self {
        let handle = display_bot_handle(bot_handle);
        let path = path.trim();
        let n = file_count.max(1);
        Self {
            bot_handle: handle.clone(),
            action_summary: if n == 1 {
                format!("{handle} wants to write `{path}`")
            } else {
                format!("{handle} wants to write {n} files, including `{path}`")
            },
            blocked_reason: "Warden paused this file write until you approve it".into(),
            blast_radius: BlastRadius::WritesFiles(n),
        }
    }

    /// Four plain-English lines for the approval card. Never includes raw YAML.
    pub fn lines(&self) -> [String; 4] {
        [
            format!("Bot: {}", self.bot_handle),
            format!("Action: {}", self.action_summary),
            format!("Why blocked: {}", self.blocked_reason),
            format!("Blast radius: {}", self.blast_radius.label()),
        ]
    }
}

fn display_bot_handle(bot_handle: &str) -> String {
    let trimmed = bot_handle.trim();
    if trimmed.is_empty() {
        "@bot".into()
    } else if trimmed.starts_with('@') {
        trimmed.to_string()
    } else {
        format!("@{trimmed}")
    }
}

fn classify_exec_blast_radius(cmd: &str) -> BlastRadius {
    if command_has_shell_injection(cmd) {
        return BlastRadius::System;
    }
    let first = cmd.split_whitespace().next().unwrap_or("");
    let bin = Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(first);
    if matches!(
        bin,
        "rm" | "rmdir"
            | "sudo"
            | "su"
            | "dd"
            | "mkfs"
            | "chmod"
            | "chown"
            | "shutdown"
            | "reboot"
            | "kill"
            | "pkill"
    ) {
        return BlastRadius::System;
    }
    if matches!(
        bin,
        "curl" | "wget" | "ssh" | "scp" | "nc" | "nmap" | "ping"
    ) {
        return BlastRadius::Network;
    }
    if matches!(
        bin,
        "mv" | "cp" | "tee" | "touch" | "mkdir" | "install" | "patch"
    ) || cmd.contains(" >")
        || cmd.contains(">>")
    {
        return BlastRadius::WritesFiles(1);
    }
    BlastRadius::ReadOnly
}

/// Load a persisted thread allowlist from `kv_settings`.
/// Conservative migration: malformed JSON or legacy records (`schema_version < 2`) fail closed
/// and return an empty v2 allowlist so incomplete/unscoped legacy entries never silently grant
/// privileges after upgrade.
pub fn load_thread_approval_allowlist(
    store: &crate::store::QuelStore,
    thread_id: &str,
) -> ThreadApprovalAllowlist {
    let key = thread_approval_allowlist_kv_key(thread_id);
    let Ok(Some(raw)) = store.get_setting(&key) else {
        return ThreadApprovalAllowlist::new(thread_id);
    };
    parse_thread_approval_allowlist(thread_id, &raw)
}

fn parse_thread_approval_allowlist(thread_id: &str, raw: &str) -> ThreadApprovalAllowlist {
    match serde_json::from_str::<ThreadApprovalAllowlist>(raw) {
        Ok(mut list) => {
            if list.schema_version < APPROVAL_POLICY_SCHEMA_VERSION {
                // Conservative migration: do not upgrade untyped/unscoped legacy rules.
                return ThreadApprovalAllowlist::new(thread_id);
            }
            list.schema_version = APPROVAL_POLICY_SCHEMA_VERSION;
            list.thread_id = thread_id.to_string();
            list.rules.retain(|rule| match rule {
                ThreadAllowRule::CommandPrefix { prefix } => {
                    safe_command_prefix(prefix).as_deref() == Some(prefix.as_str())
                }
                ThreadAllowRule::EgressDomain { domain } => is_valid_egress_host(domain),
            });
            list.grants
                .retain(|g| g.thread_id == thread_id && validate_durable_grant(g));
            list
        }
        Err(_) => ThreadApprovalAllowlist::new(thread_id),
    }
}

/// Persist a thread allowlist in `kv_settings`. Does not touch global or workspace Warden policy.
pub fn save_thread_approval_allowlist(
    store: &crate::store::QuelStore,
    list: &ThreadApprovalAllowlist,
) -> Result<()> {
    let mut to_save = list.clone();
    to_save.schema_version = APPROVAL_POLICY_SCHEMA_VERSION;
    let key = thread_approval_allowlist_kv_key(&to_save.thread_id);
    let serialized = serde_json::to_string(&to_save)?;
    store.set_setting(&key, &serialized)
}

/// Atomically evaluate and (for `ApprovalGrantKind::Once`) consume a durable grant inside a
/// SQLite `BEGIN IMMEDIATE` transaction so concurrent duplicate requests cannot double-consume.
pub fn claim_thread_approval_grant(
    store: &crate::store::QuelStore,
    ctx: &ApprovalScopeContext,
    now_unix: i64,
) -> Result<GrantCheckOutcome> {
    let key = thread_approval_allowlist_kv_key(&ctx.thread_id);
    store.update_setting_atomic(&key, |raw| {
        let Some(raw) = raw else {
            let empty = ThreadApprovalAllowlist::new(&ctx.thread_id);
            return Ok((None, empty.check_grant(ctx, now_unix)));
        };
        let mut list = parse_thread_approval_allowlist(&ctx.thread_id, &raw);
        let outcome = list.claim_grant(ctx, now_unix);
        let should_persist = matches!(
            outcome,
            GrantCheckOutcome::Authorized {
                kind: ApprovalGrantKind::Once,
                ..
            }
        );
        let next_raw = if should_persist {
            Some(serde_json::to_string(&list)?)
        } else {
            None
        };
        Ok((next_raw, outcome))
    })
}

/// Drop a thread allowlist from memory-facing callers and `kv_settings`.
pub fn clear_thread_approval_allowlist(
    store: &crate::store::QuelStore,
    thread_id: &str,
) -> Result<()> {
    store.delete_setting(&thread_approval_allowlist_kv_key(thread_id))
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

    #[cfg(unix)]
    #[tokio::test]
    async fn preflight_failure_recovers_after_invalidation_and_expiry() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("quel-preflight-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let fail_flag = dir.join("fail-doctor");
        let doctor_bin = dir.join("warden");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = doctor ] && [ -f \"{}\" ]; then\n  echo 'Status: DEGRADED'\n  exit 1\nfi\necho 'Status: READY'\nexit 0\n",
            fail_flag.display()
        );
        std::fs::write(&doctor_bin, script).unwrap();
        std::fs::set_permissions(&doctor_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runner = WardenRunner::new(&doctor_bin, &dir);
        runner.invalidate_preflight_cache();

        // First failure is cached for the short failure TTL.
        std::fs::write(&fail_flag, "fail").unwrap();
        let first = runner.preflight().await.unwrap_err();
        assert!(matches!(first, WardenError::SandboxUnavailable(_)));
        assert!(PREFLIGHT_FAILURES.read().unwrap().contains_key(&doctor_bin));

        // Even after the binary recovers, the cached failure is returned until it expires or is
        // explicitly invalidated.
        let _ = std::fs::remove_file(&fail_flag);
        assert!(runner.preflight().await.is_err());
        {
            let mut failures = PREFLIGHT_FAILURES.write().unwrap();
            if let Some((ts, _)) = failures.get_mut(&doctor_bin) {
                *ts = Instant::now() - PREFLIGHT_FAIL_TTL - Duration::from_secs(1);
            }
        }
        runner
            .preflight()
            .await
            .expect("stale failure must expire and recover");
        assert!(PREFLIGHT_CACHE.read().unwrap().contains_key(&doctor_bin));

        // Success is cached; a later failure needs explicit invalidation or TTL expiry.
        std::fs::write(&fail_flag, "fail").unwrap();
        runner.preflight().await.expect("success verdict is cached");
        runner.invalidate_preflight_cache();
        assert!(runner.preflight().await.is_err());
        assert!(PREFLIGHT_FAILURES.read().unwrap().contains_key(&doctor_bin));

        // Expire the success entry directly and confirm a healthy doctor is accepted again.
        let _ = std::fs::remove_file(&fail_flag);
        runner.invalidate_preflight_cache();
        runner
            .preflight()
            .await
            .expect("recovery after invalidation");
        {
            let mut cache = PREFLIGHT_CACHE.write().unwrap();
            if let Some(ts) = cache.get_mut(&doctor_bin) {
                *ts = Instant::now() - PREFLIGHT_TTL - Duration::from_secs(1);
            }
        }
        std::fs::write(&fail_flag, "fail").unwrap();
        assert!(
            runner.preflight().await.is_err(),
            "stale success entry must expire"
        );

        runner.invalidate_preflight_cache();
        PREFLIGHT_LOCKS.lock().unwrap().remove(&doctor_bin);
        let _ = std::fs::remove_dir_all(&dir);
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
        assert_eq!(
            canonicalize_mount_path(&link_dir),
            Some(canonical_real.clone())
        );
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
        std::fs::write(
            dir.join("build/x86_64/airootfs/etc/trusted-key.key"),
            "PUBLIC",
        )
        .unwrap();
        assert!(WardenRunner::scan_worktree_for_secrets(&dir).is_ok());

        // Real secrets in the worktree are still blocked
        std::fs::write(dir.join(".env.local"), "SECRET=123").unwrap();
        let err = WardenRunner::scan_worktree_for_secrets(&dir).unwrap_err();
        assert!(matches!(err, WardenError::SensitiveFileInWorktree(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_policy_timeout_is_at_least_one_hour() {
        let spec =
            WardenPolicySpec::for_worktree(vec!["opencode".into()], PathBuf::from("/tmp/quel-wt"));
        assert!(
            spec.timeout_s >= 3600,
            "default WardenPolicySpec timeout_s must be >= 3600 (got {})",
            spec.timeout_s
        );
    }

    #[test]
    fn dev_network_hosts_include_registries_and_wildcards_without_loopback() {
        assert!(SandboxNetworkMode::default() == SandboxNetworkMode::Dev);
        for host in [
            "registry.npmjs.org",
            "crates.io",
            "pypi.org",
            "github.com",
            "*.github.com",
            "*.openai.com",
            "*.anthropic.com",
        ] {
            assert!(
                DEV_NETWORK_ALLOW_HOSTS.contains(&host),
                "Dev mode must allow {host}"
            );
        }
        for host in DEV_NETWORK_ALLOW_HOSTS {
            assert!(
                !host.contains("127.0.0.1"),
                "loopback must never be allowed"
            );
            assert!(!host.eq_ignore_ascii_case("localhost"));
            assert!(!host.contains("::1"));
            assert_ne!(*host, "*", "bare wildcard is rejected by warden");
        }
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
    fn generated_policy_omits_audit_block_and_uses_schema_v2() {
        let spec = WardenPolicySpec::for_worktree(
            vec!["cargo".into(), "test".into()],
            PathBuf::from("/tmp/quel-wt"),
        );
        let yaml = spec.to_yaml();
        assert!(
            yaml.contains("version: 2\n"),
            "generated policy must declare Warden schema v2:\n{yaml}"
        );
        assert!(
            !yaml.contains("audit:"),
            "published Warden beta.13 rejects audit keys:\n{yaml}"
        );
        assert!(!yaml.contains("strace: true"));
    }

    #[test]
    fn to_yaml_never_emits_commented_run_shell() {
        let mut spec = WardenPolicySpec::for_worktree(
            vec!["cargo".into(), "test".into()],
            PathBuf::from("/tmp/quel-wt"),
        );
        assert!(!spec.to_yaml().contains("# run_shell:"));
        spec.run_shell = false;
        assert!(!spec.to_yaml().contains("# run_shell:"));
        assert!(!spec.to_yaml().contains("run_shell:"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_sandboxed_redacts_secrets_in_stdout_and_stderr() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("quel-warden-redact-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let worktree = dir.join("wt");
        std::fs::create_dir_all(&worktree).unwrap();
        let script = dir.join("warden");
        std::fs::write(
            &script,
            "#!/bin/sh\nif [ \"$1\" = doctor ]; then echo 'Status: READY'; exit 0; fi\necho 'sk-ant-secret123 ghp_secret456 AKIAABCDEFGHIJKLMNOP hf_secret789 Bearer tok_secretxyz token=abc123 password=hunter2 api_key=key456'\necho 'stderr sk-secret000' >&2\nexit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runner = WardenRunner::new(&script, dir.join("policies"));
        runner.invalidate_preflight_cache();
        let policy = WardenPolicySpec::for_worktree(vec!["/bin/echo".into()], worktree.clone());
        let out = runner.run_sandboxed("redact-test", &policy).await.unwrap();
        for secret in [
            "sk-ant-secret123",
            "ghp_secret456",
            "AKIAABCDEFGHIJKLMNOP",
            "hf_secret789",
            "tok_secretxyz",
            "abc123",
            "hunter2",
            "key456",
            "sk-secret000",
        ] {
            assert!(
                !out.stdout.contains(secret),
                "stdout leaked {secret}: {}",
                out.stdout
            );
            assert!(
                !out.stderr.contains(secret),
                "stderr leaked {secret}: {}",
                out.stderr
            );
        }
        assert!(out.stdout.contains("[REDACTED]"));
        assert!(out.stderr.contains("[REDACTED]"));
        let _ = std::fs::remove_dir_all(&dir);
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

    #[cfg(unix)]
    #[test]
    fn scan_worktree_allows_benign_external_symlinks_and_blocks_sensitive_targets() {
        let base = std::env::temp_dir().join(format!("quel-sym-scan-{}", uuid::Uuid::new_v4()));
        let wt = base.join("worktree");
        let outside_ok = base.join("outside.txt");
        let outside_env = base.join(".env");
        let outside_ssh = base.join(".ssh");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&outside_ssh).unwrap();
        std::fs::write(&outside_ok, "harmless").unwrap();
        std::fs::write(&outside_env, "SECRET=1").unwrap();
        std::fs::write(outside_ssh.join("id_ed25519"), "PRIVATE KEY").unwrap();

        // 1. Harmless external symlinks (stub-resolv.conf + outside regular file) must be ALLOWED
        std::os::unix::fs::symlink(
            "/run/systemd/resolve/stub-resolv.conf",
            wt.join("resolv.conf"),
        )
        .unwrap();
        std::os::unix::fs::symlink(&outside_ok, wt.join("external_doc")).unwrap();
        assert!(WardenRunner::scan_worktree_for_secrets(&wt).is_ok());

        // 2. Symlink pointing to `.env` must be BLOCKED
        let wt_env = base.join("wt_env");
        std::fs::create_dir_all(&wt_env).unwrap();
        std::os::unix::fs::symlink(&outside_env, wt_env.join("config_link")).unwrap();
        assert!(matches!(
            WardenRunner::scan_worktree_for_secrets(&wt_env),
            Err(WardenError::SensitiveFileInWorktree(_))
        ));

        // 3. Symlink pointing to `.ssh/id_ed25519` must be BLOCKED
        let wt_ssh = base.join("wt_ssh");
        std::fs::create_dir_all(&wt_ssh).unwrap();
        std::os::unix::fs::symlink(outside_ssh.join("id_ed25519"), wt_ssh.join("key_link"))
            .unwrap();
        assert!(matches!(
            WardenRunner::scan_worktree_for_secrets(&wt_ssh),
            Err(WardenError::SensitiveFileInWorktree(_))
        ));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn policy_yaml_parity_and_atomic_0600_write_with_run_id_validation() {
        let mut spec = WardenPolicySpec::for_worktree(vec!["echo".into()], PathBuf::from("/tmp"));
        spec.cpu_quota_pct = Some(75);
        let yaml = spec.to_yaml();
        assert!(!yaml.contains("protect_secrets: true"));
        assert!(yaml.contains("version: 2\n"));
        assert!(!yaml.contains("audit:"));
        assert!(yaml.contains("pids_max: 128"));
        assert!(yaml.contains("memory_mb: 1024"));
        assert!(yaml.contains("cpu_quota_pct: 75"));
        assert!(yaml.contains("tmpfs_mb: 64"));

        for bad in ["", "../escape", "a/b", "a\\b", "foo..bar", "bad\0id"] {
            assert!(
                WardenRunner::validate_run_id(bad).is_err(),
                "must reject unsafe run_id: {bad:?}"
            );
        }
        assert!(WardenRunner::validate_run_id("run-123_abc").is_ok());

        let dir = std::env::temp_dir().join(format!("quel-warden-mode-{}", uuid::Uuid::new_v4()));
        let runner = WardenRunner::new("warden", dir.clone());
        let (path, digest) = runner
            .write_policy_file_with_digest("run-safe_01", &spec)
            .expect("atomic policy write");
        assert_eq!(digest.len(), 64);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "policy file must have 0600 permissions");
        }
        assert!(
            runner
                .write_policy_file_with_digest("../bad", &spec)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_worktree_for_secrets_caches_unchanged_and_invalidates_on_change() {
        let dir = std::env::temp_dir().join(format!("quel-sec-cache-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("README.md"), "clean repo\n").unwrap();

        assert!(WardenRunner::scan_worktree_for_secrets(&dir).is_ok());
        let canon = std::fs::canonicalize(&dir).unwrap();
        assert!(SECRET_SCAN_CACHE.read().unwrap().contains_key(&canon));
        // Second call on unchanged worktree hits cache cleanly.
        assert!(WardenRunner::scan_worktree_for_secrets(&dir).is_ok());

        // Adding a `.env` file changes the worktree fingerprint and invalidates cache.
        std::fs::write(dir.join(".env"), "API_KEY=secret\n").unwrap();
        assert!(
            WardenRunner::scan_worktree_for_secrets(&dir).is_err(),
            "adding .env must invalidate mtime cache and fail closed"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn f5_prefix_hardening_and_n7_osc_escape_sanitizer() {
        assert_eq!(
            safe_command_prefix("cargo test --workspace"),
            Some("cargo test".into())
        );
        assert_eq!(safe_command_prefix("sh -c 'id'"), None);
        assert_eq!(safe_command_prefix("bash -lc 'rm -rf /'"), None);
        assert_eq!(safe_command_prefix("rm -rf ./build"), None);
        assert_eq!(safe_command_prefix("rsync -a --delete /home"), None);
        assert_eq!(safe_command_prefix("python3 -c 'import os'"), None);

        let hostile =
            "hello \x1b]52;c;ZXZpbA==\x07world \x1b]8;;https://evil.test\x1b\\click\x1b]8;;\x1b\\!";
        assert_eq!(sanitize_tui_escapes(hostile), "hello world click!");
    }

    #[test]
    fn thread_allowlist_matches_safe_prefixes_and_rejects_injection() {
        let mut list = ThreadApprovalAllowlist::new("direct:@builder");
        assert!(list.add_command_prefix("cargo test"));
        assert!(list.add_command_prefix("git status"));
        assert!(list.add_egress_domain("crates.io"));

        assert!(list.matches_command("cargo test"));
        assert!(list.matches_command("cargo test --workspace"));
        assert!(list.matches_command("git status"));
        assert!(!list.matches_command("cargo testing"));
        assert!(!list.matches_command("git status --short && rm -rf /"));
        assert!(!list.matches_command("cargo test && rm -rf /"));
        assert!(!list.matches_command("cargo test; rm -rf /"));
        assert!(!list.matches_command("cargo test | tee /tmp/x"));
        assert!(!list.matches_command("cargo test $(whoami)"));
        assert!(!list.matches_command("cargo test `id`"));
        assert!(!list.add_command_prefix("cargo test && rm -rf /"));

        assert!(list.matches_domain("crates.io"));
        assert!(list.matches_domain("static.crates.io"));
        assert!(!list.matches_domain("evilcrates.io"));
        assert!(!list.matches_domain("crates.io.evil.com"));
        assert!(!list.matches_domain("github.com"));
    }

    #[test]
    fn thread_allowlist_is_isolated_per_thread_id_and_cleared_from_kv() {
        let store = crate::store::QuelStore::open_in_memory().unwrap();
        let mut a = ThreadApprovalAllowlist::new("thread-a");
        a.add_command_prefix("cargo test");
        a.add_egress_domain("crates.io");
        store.save_thread_approval_allowlist(&a).unwrap();

        let mut b = ThreadApprovalAllowlist::new("thread-b");
        b.add_command_prefix("git status");
        store.save_thread_approval_allowlist(&b).unwrap();

        let loaded_a = store.load_thread_approval_allowlist("thread-a");
        let loaded_b = store.load_thread_approval_allowlist("thread-b");
        assert!(loaded_a.matches_command("cargo test --offline"));
        assert!(!loaded_a.matches_command("git status"));
        assert!(loaded_a.matches_domain("crates.io"));
        assert!(loaded_b.matches_command("git status"));
        assert!(!loaded_b.matches_command("cargo test"));
        assert!(!loaded_b.matches_domain("crates.io"));

        store.clear_thread_approval_allowlist("thread-a").unwrap();
        let cleared = store.load_thread_approval_allowlist("thread-a");
        assert!(cleared.rules.is_empty());
        assert!(
            store
                .load_thread_approval_allowlist("thread-b")
                .matches_command("git status")
        );
    }

    #[test]
    fn approval_risk_card_formats_exec_egress_and_write_in_plain_english() {
        let exec = ApprovalRiskCard::from_exec("@builder", "cargo test --workspace");
        let exec_lines = exec.lines();
        assert_eq!(exec.blast_radius, BlastRadius::ReadOnly);
        assert!(exec_lines[0].contains("@builder"));
        assert!(exec_lines[1].contains("cargo test --workspace"));
        assert!(
            !exec_lines
                .iter()
                .any(|l| l.contains("version:") || l.contains("allow:"))
        );

        let chained = ApprovalRiskCard::from_exec("builder", "cargo test && rm -rf /");
        assert_eq!(chained.blast_radius, BlastRadius::System);
        assert!(chained.blocked_reason.to_lowercase().contains("chained"));

        let egress = ApprovalRiskCard::from_egress("@builder", "crates.io");
        assert_eq!(egress.blast_radius, BlastRadius::Network);
        let egress_lines = egress.lines();
        assert!(egress_lines[1].contains("crates.io"));
        assert!(egress_lines[3].to_lowercase().contains("network"));

        let write = ApprovalRiskCard::from_write("@builder", "src/lib.rs", 2);
        assert_eq!(write.blast_radius, BlastRadius::WritesFiles(2));
        let write_lines = write.lines();
        assert_eq!(write_lines.len(), 4);
        assert!(write_lines[1].contains("src/lib.rs"));
        assert!(write_lines[3].contains('2'));
        assert!(!write_lines.iter().any(|l| l.contains("filesystem:")));
    }

    #[test]
    fn egress_host_validator_blocks_private_cgnat_and_link_local_ips() {
        for blocked in [
            "10.0.0.5",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.10",
            "100.64.0.1",
            "100.127.255.254",
            "169.254.169.254",
            "169.254.1.2",
            "127.0.0.1",
            "0.0.0.0",
            "240.0.0.1",
            "[::1]",
            "localhost",
            "api.localhost",
        ] {
            assert!(
                !is_valid_egress_host(blocked),
                "private/internal host `{blocked}` must be rejected"
            );
        }
        assert!(is_valid_egress_host("crates.io"));
        assert!(is_valid_egress_host("api.anthropic.com"));
        assert!(is_valid_egress_host("1.1.1.1"));
    }

    #[test]
    fn git_hook_snapshot_protects_linked_worktree_commondir_and_hookspath() {
        let base = std::env::temp_dir().join(format!("quel-f2-wt-{}", uuid::Uuid::new_v4()));
        let main_git = base.join("main/.git");
        let wt_git = main_git.join("worktrees/bot-1");
        let wt_dir = base.join("wt-bot-1");
        let custom_hooks = wt_dir.join(".custom-hooks");
        std::fs::create_dir_all(main_git.join("hooks")).unwrap();
        std::fs::create_dir_all(&wt_git).unwrap();
        std::fs::create_dir_all(&wt_dir).unwrap();
        std::fs::create_dir_all(&custom_hooks).unwrap();

        std::fs::write(
            wt_dir.join(".git"),
            format!("gitdir: {}\n", wt_git.display()),
        )
        .unwrap();
        std::fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            main_git.join("config"),
            "[core]\n\thooksPath = .custom-hooks\n",
        )
        .unwrap();

        std::fs::write(
            wt_git.join("gitdir"),
            format!("{}/.git\n", wt_dir.display()),
        )
        .unwrap();
        let snap = GitHookSnapshot::capture(&wt_dir);

        let outside = base.join("unrelated");
        std::fs::create_dir_all(outside.join("hooks")).unwrap();
        std::fs::write(outside.join("config"), "keep").unwrap();
        std::fs::write(outside.join("hooks/keep"), "keep").unwrap();
        std::fs::write(
            wt_dir.join(".git"),
            format!("gitdir: {}\n", outside.display()),
        )
        .unwrap();
        // Tamper common hooks, custom hooksPath, and common config
        let planted_common = main_git.join("hooks/post-checkout");
        let planted_custom = custom_hooks.join("pre-commit");
        std::fs::write(&planted_common, "#!/bin/sh\necho pwned\n").unwrap();
        std::fs::write(&planted_custom, "#!/bin/sh\necho pwned2\n").unwrap();
        std::fs::write(main_git.join("config"), "[core]\n\tfsmonitor = evil\n").unwrap();

        let tampered = snap.verify_and_restore(&wt_dir);
        assert!(
            tampered.len() >= 3,
            "expected all 3 tampered files detected, got: {tampered:?}"
        );
        assert_eq!(std::fs::read(outside.join("config")).unwrap(), b"keep");
        assert!(outside.join("hooks/keep").exists());
        assert!(!planted_common.exists());
        assert!(!planted_custom.exists());
        let restored_cfg = std::fs::read_to_string(main_git.join("config")).unwrap();
        assert!(restored_cfg.contains("hooksPath = .custom-hooks"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn redact_turn_event_scrubs_secrets_from_events() {
        let secret = "sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let ev = redact_turn_event(crate::traits::TurnEvent::Delta(format!("token={secret}")));
        let crate::traits::TurnEvent::Delta(clean) = ev else {
            panic!("expected Delta");
        };
        assert!(!clean.contains(secret), "secret leaked: {clean}");
    }
}
