//! Global Heavy-Exec Slot gate (`tokio::sync::Semaphore`, default 1 permit).
//!
//! Serializes memory- and CPU-heavy build/test commands across all bots so an 8 GiB laptop never
//! spawns concurrent `cargo build` / `npm install` / `pytest` / `ffmpeg` bursts while allowing
//! lightweight commands (`git status`, `rg`, `ls`, file reads, HTTP LLM calls) to run in parallel.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use std::time::Instant;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

/// Environment variable overriding the global heavy-exec concurrency limit (default `1`).
pub const HEAVY_EXEC_SLOTS_ENV: &str = "QUEL_HEAVY_EXEC_SLOTS";
pub const DEFAULT_HEAVY_EXEC_SLOTS: usize = 1;

const MAX_WAITERS: usize = 32;
static NEXT_HOLDER_ID: AtomicU64 = AtomicU64::new(1);

/// Metadata for the bot currently holding a heavy-exec slot.
#[derive(Debug, Clone)]
pub struct HeavyExecHolder {
    id: u64,
    pub bot_handle: String,
    pub command_preview: String,
    pub started_at: Instant,
}

/// Snapshot emitted when a bot has to wait for an occupied heavy-exec slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeavyExecWaiting {
    pub holder_bot_handle: String,
    pub command_preview: String,
    pub holder_elapsed_secs: u64,
    pub active_slots: usize,
    pub max_slots: usize,
}

/// Snapshot emitted when a heavy-exec slot is acquired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeavyExecAcquired {
    pub bot_handle: String,
    pub command_preview: String,
    pub active_slots: usize,
    pub max_slots: usize,
}

impl HeavyExecAcquired {
    /// Format the live TUI phase status string: `"Build slot acquired (1/1)…"`.
    pub fn format_status(&self) -> String {
        format!(
            "Build slot acquired ({}/{})…",
            self.active_slots, self.max_slots
        )
    }
}

impl HeavyExecWaiting {
    /// Format the live TUI phase status string:
    /// `"Waiting for build slot (1/1 used by @<holder> · <secs>s)…"`
    pub fn format_status(&self) -> String {
        let clean = self.holder_bot_handle.trim().trim_start_matches('@');
        let holder = if clean.is_empty() { "bot" } else { clean };
        format!(
            "Waiting for build slot ({}/{} used by @{holder} · {}s)…",
            self.active_slots, self.max_slots, self.holder_elapsed_secs
        )
    }
}

/// Returned when a waiting bot's run is cancelled before a slot becomes free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("cancelled while waiting for heavy build slot")]
pub struct HeavyExecCancelled;

/// RAII permit holding one heavy-exec slot and its holder metadata. Dropping it removes the
/// holder record and wakes the next waiting bot immediately.
pub struct HeavyExecPermit {
    holder_id: u64,
    holders: Arc<StdMutex<Vec<HeavyExecHolder>>>,
    _permit: OwnedSemaphorePermit,
    acquired: HeavyExecAcquired,
}

impl HeavyExecPermit {
    pub fn acquired(&self) -> &HeavyExecAcquired {
        &self.acquired
    }
}

impl Drop for HeavyExecPermit {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.holders.lock() {
            guard.retain(|h| h.id != self.holder_id);
        }
    }
}

/// Global (or testable) heavy-execution semaphore gate.
#[derive(Clone)]
pub struct HeavyExecGate {
    sem: Arc<Semaphore>,
    max_slots: usize,
    queue: Arc<Semaphore>,
    interrupted: Arc<AtomicU64>,
    holders: Arc<StdMutex<Vec<HeavyExecHolder>>>,
    quarantined: Arc<StdMutex<Vec<HeavyExecPermit>>>,
}

static GLOBAL_HEAVY_EXEC_GATE: LazyLock<HeavyExecGate> =
    LazyLock::new(|| HeavyExecGate::new(configured_heavy_exec_slots()));

/// Process-wide heavy-exec gate initialized from `QUEL_HEAVY_EXEC_SLOTS` (default `1`).
pub fn global_heavy_exec_gate() -> &'static HeavyExecGate {
    &GLOBAL_HEAVY_EXEC_GATE
}

pub fn configured_heavy_exec_slots() -> usize {
    std::env::var(HEAVY_EXEC_SLOTS_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_HEAVY_EXEC_SLOTS)
}

fn preview_command(command: &str) -> String {
    let one_line = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= 60 {
        one_line
    } else {
        let head: String = one_line.chars().take(59).collect();
        format!("{head}…")
    }
}

impl HeavyExecGate {
    pub fn new(max_slots: usize) -> Self {
        let slots = max_slots.clamp(1, Semaphore::MAX_PERMITS);
        Self {
            sem: Arc::new(Semaphore::new(slots)),
            max_slots: slots,
            queue: Arc::new(Semaphore::new(MAX_WAITERS)),
            interrupted: Arc::new(AtomicU64::new(0)),
            holders: Arc::new(StdMutex::new(Vec::new())),
            quarantined: Arc::new(StdMutex::new(Vec::new())),
        }
    }

    pub fn max_slots(&self) -> usize {
        self.max_slots
    }

    pub fn active_slots(&self) -> usize {
        self.max_slots.saturating_sub(self.sem.available_permits())
    }

    /// Snapshot the oldest current holder (if any).
    pub fn current_holder(&self) -> Option<HeavyExecHolder> {
        self.holders.lock().ok()?.first().cloned()
    }

    /// Classify whether `cmd` is a heavy build/test command that must acquire a slot.
    ///
    /// Matches case-insensitively on command tokens/prefixes:
    /// `cargo build`, `cargo test`, `cargo check`, `cargo clippy`, `npm install`, `npm run build`,
    /// `pnpm install`, `pnpm build`, `yarn`, `tsc`, `pytest`, `go test`, `go build`, `ffmpeg`,
    /// `docker build`, `make`.
    pub fn is_heavy_command(cmd: &str) -> bool {
        let lower = cmd.to_ascii_lowercase();
        for segment in split_shell_segments(&lower) {
            let tokens = strip_leading_env_and_wrappers(&segment);
            if tokens.is_empty() {
                continue;
            }
            if matches_heavy_tokens(&tokens) {
                return true;
            }
        }
        false
    }

    /// Acquire a heavy-exec permit if `command` is classified as heavy.
    ///
    /// - Non-heavy commands bypass immediately and return `Ok(None)`.
    /// - If the slot is occupied, `on_wait` is invoked with current holder metadata before
    ///   awaiting the semaphore.
    /// - Respects `cancel` so cancelling a waiting bot exits cleanly with `Err(HeavyExecCancelled)`
    ///   and never deadlocks.
    pub async fn acquire_for_command<F>(
        &self,
        bot_handle: &str,
        command: &str,
        cancel: &CancellationToken,
        on_wait: F,
    ) -> Result<Option<HeavyExecPermit>, HeavyExecCancelled>
    where
        F: FnMut(HeavyExecWaiting),
    {
        if !Self::is_heavy_command(command) {
            return Ok(None);
        }
        self.acquire_heavy(bot_handle, command, cancel, on_wait)
            .await
            .map(Some)
    }

    pub(crate) fn disable_after_restart(&self) {
        self.sem.close();
    }

    pub(crate) fn disabled(&self) -> bool {
        self.sem.is_closed()
    }

    pub fn status(&self) -> String {
        if self.disabled() {
            return "Builds disabled: previous cleanup unverified".into();
        }
        format!(
            "Builds {}/{} running · {} waiting · {} interrupted",
            self.active_slots(),
            self.max_slots,
            MAX_WAITERS - self.queue.available_permits(),
            self.interrupted.load(Ordering::Relaxed)
        )
    }

    pub(crate) fn record_interruption(&self) {
        self.interrupted.fetch_add(1, Ordering::Relaxed);
    }

    /// Retain a permit for the lifetime of this gate when descendant cleanup cannot be verified.
    pub(crate) fn quarantine_permit(&self, permit: HeavyExecPermit) {
        if let Ok(mut guard) = self.quarantined.lock() {
            guard.push(permit);
        } else {
            std::mem::forget(permit);
        }
    }

    pub(crate) async fn acquire_heavy(
        &self,
        bot_handle: &str,
        command: &str,
        cancel: &CancellationToken,
        mut on_wait: impl FnMut(HeavyExecWaiting),
    ) -> Result<HeavyExecPermit, HeavyExecCancelled> {
        if cancel.is_cancelled() {
            return Err(HeavyExecCancelled);
        }

        let permit = match self.sem.clone().try_acquire_owned() {
            Ok(p) => p,
            Err(_) => {
                let _queued = self.queue.try_acquire().map_err(|_| HeavyExecCancelled)?;
                let waiting = self.build_waiting_snapshot();
                on_wait(waiting);
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => return Err(HeavyExecCancelled),
                    _ = tokio::time::sleep(std::time::Duration::from_secs(300)) => return Err(HeavyExecCancelled),
                    res = self.sem.clone().acquire_owned() => {
                        match res {
                            Ok(p) => p,
                            Err(_) => return Err(HeavyExecCancelled),
                        }
                    }
                }
            }
        };

        Ok(self.record_permit(permit, bot_handle, command))
    }

    /// Synchronous UI callers must never wait behind an active build.
    pub fn try_git_permit(&self) -> Option<HeavyExecPermit> {
        let permit = self.sem.clone().try_acquire_owned().ok()?;
        Some(self.record_permit(permit, "quel", "contained git"))
    }

    fn record_permit(
        &self,
        permit: OwnedSemaphorePermit,
        bot_handle: &str,
        command: &str,
    ) -> HeavyExecPermit {
        let holder_id = NEXT_HOLDER_ID.fetch_add(1, Ordering::SeqCst);
        let holder = HeavyExecHolder {
            id: holder_id,
            bot_handle: bot_handle.to_string(),
            command_preview: preview_command(command),
            started_at: Instant::now(),
        };
        if let Ok(mut guard) = self.holders.lock() {
            guard.push(holder);
        }

        let acquired = HeavyExecAcquired {
            bot_handle: bot_handle.to_string(),
            command_preview: preview_command(command),
            active_slots: self.active_slots().max(1).min(self.max_slots),
            max_slots: self.max_slots,
        };

        HeavyExecPermit {
            holder_id,
            holders: self.holders.clone(),
            _permit: permit,
            acquired,
        }
    }

    fn build_waiting_snapshot(&self) -> HeavyExecWaiting {
        let holder = self.current_holder();
        let (holder_bot_handle, command_preview, holder_elapsed_secs) = match holder {
            Some(h) => (
                h.bot_handle,
                h.command_preview,
                h.started_at.elapsed().as_secs(),
            ),
            None => ("bot".to_string(), String::new(), 0),
        };
        HeavyExecWaiting {
            holder_bot_handle,
            command_preview,
            holder_elapsed_secs,
            active_slots: self.active_slots().max(1).min(self.max_slots),
            max_slots: self.max_slots,
        }
    }
}

/// Split a shell command line into simple command segments on `&&`, `||`, `;`, `|`, `\n`.
fn split_shell_segments(cmd: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == ';' || c == '\n' {
            if !cur.trim().is_empty() {
                segments.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        if (c == '&' || c == '|') && chars.get(i + 1) == Some(&c) {
            if !cur.trim().is_empty() {
                segments.push(std::mem::take(&mut cur));
            }
            i += 2;
            continue;
        }
        if c == '|' {
            if !cur.trim().is_empty() {
                segments.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        cur.push(c);
        i += 1;
    }
    if !cur.trim().is_empty() {
        segments.push(cur);
    }
    segments
}

/// Strip leading `VAR=val` assignments and priority/runner wrappers (`env`, `nice`, `ionice`, `npx`, `sudo`).
fn strip_leading_env_and_wrappers(segment: &str) -> Vec<&str> {
    let raw: Vec<&str> = segment.split_whitespace().collect();
    let mut idx = 0;
    while idx < raw.len() {
        let tok = raw[idx];
        // Skip shell env assignments like RUSTFLAGS=... or CARGO_BUILD_JOBS=2
        if tok.contains('=') && !tok.starts_with('-') {
            idx += 1;
            continue;
        }
        let bin = base_command_name(tok);
        if matches!(bin, "env" | "sudo" | "npx" | "time") {
            idx += 1;
            continue;
        }
        if bin == "nice" {
            idx += 1;
            if raw.get(idx).is_some_and(|a| *a == "-n") {
                idx += 2;
            }
            continue;
        }
        if bin == "ionice" {
            idx += 1;
            if raw.get(idx).is_some_and(|a| *a == "-c") {
                idx += 2;
            }
            continue;
        }
        break;
    }
    raw.get(idx..).unwrap_or_default().to_vec()
}

fn base_command_name(tok: &str) -> &str {
    let trimmed = tok.trim_matches(|c| c == '\'' || c == '"');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

fn matches_heavy_tokens(tokens: &[&str]) -> bool {
    let Some(first) = tokens.first() else {
        return false;
    };
    let bin = base_command_name(first);
    let second = tokens.get(1).copied().unwrap_or("");
    let third = tokens.get(2).copied().unwrap_or("");

    // Unwrap `sh -c "cargo build"` / `bash -lc "npm test"` shells so wrapped builds are caught.
    if matches!(bin, "sh" | "bash" | "zsh") && matches!(second, "-c" | "-lc") && tokens.len() >= 3 {
        let inner = tokens[2..].join(" ");
        let inner_trimmed = inner.trim().trim_matches(|c| c == '"' || c == '\'');
        if !inner_trimmed.is_empty() && HeavyExecGate::is_heavy_command(inner_trimmed) {
            return true;
        }
    }

    match bin {
        "cargo" => !matches!(
            second,
            "" | "--version"
                | "--help"
                | "-h"
                | "help"
                | "version"
                | "fmt"
                | "metadata"
                | "tree"
                | "locate-project"
        ),
        "rustc" => !matches!(second, "--version" | "-V" | "--help" | "-h"),
        "npm" => {
            matches!(second, "install" | "i" | "ci" | "test" | "t")
                || (second == "run" && matches!(third, "build" | "test" | "lint" | "typecheck"))
        }
        "pnpm" => {
            matches!(second, "install" | "i" | "build" | "test")
                || (second == "run" && matches!(third, "build" | "test"))
        }
        "bun" => {
            matches!(second, "install" | "i" | "build" | "test")
                || (second == "run" && matches!(third, "build" | "test"))
        }
        "yarn" | "tsc" | "pytest" | "vitest" | "jest" | "vite" | "webpack" | "ffmpeg" | "make"
        | "ninja" | "cmake" => !matches!(second, "--version" | "-v" | "-V" | "--help"),
        "next" => matches!(second, "build" | "lint"),
        "go" => matches!(second, "test" | "build"),
        "docker" => second == "build" || (second == "compose" && matches!(third, "build" | "up")),
        "uv" => matches!(second, "sync" | "pip" | "venv"),
        "pip" | "pip3" => second == "install",
        "python" | "python3" => {
            second == "-m" && matches!(third, "pytest" | "pip" | "unittest" | "mypy")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    #[test]
    fn heavy_command_classifier_identifies_heavy_and_light_commands() {
        for heavy in [
            "cargo +stable check",
            "cargo --offline build",
            "cargo build",
            "cargo build --release",
            "CARGO_BUILD_JOBS=2 cargo test --workspace",
            "cargo check",
            "cargo clippy --all-targets",
            "npm install",
            "npm run build",
            "pnpm install",
            "pnpm build",
            "yarn",
            "yarn build",
            "tsc --noEmit",
            "npx tsc",
            "pytest -q",
            "python3 -m pytest",
            "go test ./...",
            "go build ./cmd/app",
            "ffmpeg -i in.mp4 out.mp4",
            "docker build -t app .",
            "make -j4",
            "cd crates && cargo test",
            "CARGO TEST",
        ] {
            assert!(
                HeavyExecGate::is_heavy_command(heavy),
                "expected `{heavy}` to be classified as heavy"
            );
        }

        for light in [
            "git status",
            "rg TODO src/",
            "ls -la",
            "cat Cargo.toml",
            "echo hello",
            "git diff --stat",
            "curl https://api.openai.com/v1/models",
            "head -n 20 README.md",
        ] {
            assert!(
                !HeavyExecGate::is_heavy_command(light),
                "expected `{light}` to be classified as light"
            );
        }
    }

    #[tokio::test]
    async fn second_heavy_command_waits_until_first_drops_and_non_heavy_bypasses() {
        let gate = HeavyExecGate::new(1);
        let cancel = CancellationToken::new();

        // First bot acquires the single slot.
        let waited_first = Arc::new(AtomicBool::new(false));
        let wf = waited_first.clone();
        let permit1 = gate
            .acquire_for_command("@builder", "cargo test --workspace", &cancel, |_| {
                wf.store(true, Ordering::SeqCst);
            })
            .await
            .unwrap()
            .expect("heavy command must acquire permit");
        assert!(!waited_first.load(Ordering::SeqCst));
        assert_eq!(gate.active_slots(), 1);
        assert_eq!(permit1.acquired().bot_handle, "@builder");
        assert_eq!(permit1.acquired().max_slots, 1);
        assert!(
            permit1
                .acquired()
                .format_status()
                .starts_with("Build slot acquired (1/1)")
        );

        // Non-heavy command bypasses immediately even while slot is occupied.
        let light_permit = gate
            .acquire_for_command("@reviewer", "git status", &cancel, |_| {
                panic!("light command must never wait on heavy slot");
            })
            .await
            .unwrap();
        assert!(light_permit.is_none());

        // Second heavy command waits until first permit drops, emitting holder metadata.
        let gate2 = gate.clone();
        let cancel2 = cancel.clone();
        let seen_waiting = Arc::new(StdMutex::new(None::<HeavyExecWaiting>));
        let sw = seen_waiting.clone();
        let acquired_second = Arc::new(AtomicBool::new(false));
        let acq2 = acquired_second.clone();

        let waiter = tokio::spawn(async move {
            let p2 = gate2
                .acquire_for_command("@qa", "cargo build --release", &cancel2, |w| {
                    *sw.lock().unwrap() = Some(w);
                })
                .await
                .unwrap()
                .expect("second heavy command must acquire permit after first drops");
            acq2.store(true, Ordering::SeqCst);
            p2
        });

        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(
            !acquired_second.load(Ordering::SeqCst),
            "second heavy command must wait while first holds the slot"
        );
        let snapshot = seen_waiting
            .lock()
            .unwrap()
            .clone()
            .expect("waiting callback must fire with holder metadata");
        assert_eq!(snapshot.holder_bot_handle, "@builder");
        assert_eq!(snapshot.active_slots, 1);
        assert_eq!(snapshot.max_slots, 1);
        assert!(
            snapshot
                .format_status()
                .starts_with("Waiting for build slot (1/1 used by @builder · ")
        );

        // Release first permit -> second acquires cleanly.
        drop(permit1);
        let permit2 = tokio::time::timeout(Duration::from_secs(2), waiter)
            .await
            .expect("waiter should wake promptly")
            .unwrap();
        assert!(acquired_second.load(Ordering::SeqCst));
        assert_eq!(gate.active_slots(), 1);
        drop(permit2);
        assert_eq!(gate.active_slots(), 0);
    }

    #[tokio::test]
    async fn cancellation_wakes_waiting_heavy_command_cleanly_without_deadlock() {
        let gate = HeavyExecGate::new(1);
        let holder_cancel = CancellationToken::new();
        let permit1 = gate
            .acquire_for_command("@builder", "cargo build", &holder_cancel, |_| {})
            .await
            .unwrap()
            .expect("first permit");

        let waiter_cancel = CancellationToken::new();
        let cancel_trigger = waiter_cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            cancel_trigger.cancel();
        });

        let res = gate
            .acquire_for_command("@qa", "pytest", &waiter_cancel, |_| {})
            .await;
        assert!(matches!(res, Err(HeavyExecCancelled)));
        assert_eq!(gate.active_slots(), 1);

        drop(permit1);
        assert_eq!(gate.active_slots(), 0);
    }

    #[tokio::test]
    async fn bounded_fifo_recovers_after_cancel_and_overflow() {
        let gate = HeavyExecGate::new(1);
        let token = CancellationToken::new();
        let leader = gate
            .acquire_heavy("owner", "build", &token, |_| {})
            .await
            .unwrap();
        let mut waiters = Vec::new();
        for i in 0..MAX_WAITERS {
            let future = gate.acquire_heavy("waiter", "build", &token, |_| {});
            let mut pending = Box::pin(future);
            tokio::select! {biased; _ = &mut pending => panic!("double admission"), _ = std::future::ready(()) => {}}
            waiters.push((i, pending));
        }
        assert!(
            gate.acquire_heavy("overflow", "build", &token, |_| {})
                .await
                .is_err()
        );
        drop(waiters.remove(0));
        drop(leader);
        for (_, pending) in waiters {
            drop(
                tokio::time::timeout(Duration::from_secs(1), pending)
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        assert_eq!(gate.active_slots(), 0);
        assert_eq!(gate.queue.available_permits(), MAX_WAITERS);
    }
}
