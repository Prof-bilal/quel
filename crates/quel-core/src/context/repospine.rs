use crate::context::output_compressor::{redact_secrets, strip_ansi, truncate_utf8_bytes};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[cfg(unix)]
use crate::abilities::source::{
    ConfinedRoot, LimitReason, WalkLimits, read_file_bounded, visit_bounded,
};
#[cfg(target_os = "linux")]
use rusqlite::{Connection, OpenFlags, config::DbConfig, limits::Limit};
#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(unix)]
use std::ops::ControlFlow;
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
#[cfg(target_os = "linux")]
use std::sync::{Arc, atomic::AtomicU8};
#[cfg(target_os = "linux")]
use std::time::Instant;

const DEFAULT_MAX_DEPTH: usize = 6;
const DEFAULT_MAX_ENTRIES: usize = 1_024;
const DEFAULT_MAX_FILES: usize = 64;
const DEFAULT_MAX_FILE_BYTES: usize = 32 * 1024;
const DEFAULT_MAX_TOTAL_INPUT_BYTES: usize = 256 * 1024;
const DEFAULT_MAX_OUTPUT_BYTES: usize = 16 * 1024;
const DEFAULT_MAX_DURATION_MS: u64 = 250;
const DEFAULT_MAX_INDEX_DB_BYTES: u64 = 2 * 1024 * 1024;
const DEFAULT_MAX_SYMBOLS_CAP: usize = 200;
#[cfg(target_os = "linux")]
const DEFAULT_MAX_SQLITE_VM_STEPS: usize = 200_000;
#[cfg(target_os = "linux")]
const SQLITE_PROGRESS_STEP: std::ffi::c_int = 256;
#[cfg(target_os = "linux")]
const ABORT_NONE: u8 = 0;
#[cfg(target_os = "linux")]
const ABORT_CANCELLED: u8 = 1;
#[cfg(target_os = "linux")]
const ABORT_TIME_BUDGET: u8 = 2;
#[cfg(target_os = "linux")]
const ABORT_VM_BUDGET: u8 = 3;
const MAX_PATH_CHARS: usize = 160;
const MAX_KIND_CHARS: usize = 24;
const MAX_NAME_CHARS: usize = 120;
const MAX_FILTER_CHARS: usize = 128;

#[cfg(target_os = "linux")]
enum IndexReadOutcome {
    Ready(SkeletonReport),
    Cancelled(OutlineStats),
    TimeBudget(SkeletonReport),
    Fallback,
}

#[derive(Debug, Clone, Copy)]
pub struct RepoSpineLimits {
    pub max_depth: usize,
    pub max_entries: usize,
    pub max_files: usize,
    pub max_file_bytes: usize,
    pub max_total_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_duration: Duration,
    pub max_index_db_bytes: u64,
    pub max_symbols_cap: usize,
}

impl Default for RepoSpineLimits {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MAX_DEPTH,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_files: DEFAULT_MAX_FILES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_total_input_bytes: DEFAULT_MAX_TOTAL_INPUT_BYTES,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
            max_duration: Duration::from_millis(DEFAULT_MAX_DURATION_MS),
            max_index_db_bytes: DEFAULT_MAX_INDEX_DB_BYTES,
            max_symbols_cap: DEFAULT_MAX_SYMBOLS_CAP,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SymbolOutline {
    pub file_path: String,
    pub kind: String,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutlineStats {
    pub entries_visited: usize,
    pub files_read: usize,
    pub bytes_read: usize,
    pub output_bytes: usize,
    pub skipped_entries: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkeletonReport {
    pub index_status: String, // "repospine" | "fallback"
    pub symbols: Vec<SymbolOutline>,
    #[serde(default)]
    pub partial: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_reason: Option<String>,
    #[serde(default)]
    pub stats: OutlineStats,
}

impl SkeletonReport {
    /// Format symbols as a compact, normalized, redacted outline string.
    /// Appends an explicit partial-result notice when a budget or limit was reached.
    pub fn format_outline(&self) -> String {
        let mut lines: Vec<String> = self.symbols.iter().map(format_symbol_line).collect();
        if self.partial {
            let reason = self.limit_reason.as_deref().unwrap_or("budget_reached");
            lines.push(format!("[partial outline: {reason}]"));
        }
        let joined = lines.join("\n");
        redact_secrets(&truncate_utf8_bytes(
            &joined,
            DEFAULT_MAX_OUTPUT_BYTES + 128,
        ))
    }
}

/// Workspace-confined, bounded RepoSpine reader.
///
/// Treats `<repo>/.codeatlas/context.db` as untrusted: opens strictly via descriptor-relative
/// `O_NOFOLLOW` handles, enforces size/header/schema/VM-step/read-only/immutable SQLite limits,
/// verifies workspace provenance for every indexed file path, and falls back to the confined
/// descriptor-relative static scanner whenever the index is absent, untrusted, or invalid.
pub struct RepoSpineReader {
    repo_root: PathBuf,
    limits: RepoSpineLimits,
}

impl RepoSpineReader {
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        Self {
            repo_root: repo_root.into(),
            limits: RepoSpineLimits::default(),
        }
    }

    pub fn with_limits(repo_root: impl Into<PathBuf>, limits: RepoSpineLimits) -> Self {
        Self {
            repo_root: repo_root.into(),
            limits,
        }
    }

    /// Skeleton-First Retrieval: return bounded, redacted symbol outlines strictly inside the
    /// authorized workspace root.
    pub fn query_skeleton(&self, filter: &str, limit: usize) -> Result<SkeletonReport> {
        self.query_skeleton_inner(filter, limit, None)
    }

    /// Cancellable variant of `query_skeleton`: observes `cancel` and returns an explicit
    /// partial result (`limit_reason = "cancelled"`) promptly when signalled.
    pub fn query_skeleton_cancellable(
        &self,
        filter: &str,
        limit: usize,
        cancel: &AtomicBool,
    ) -> Result<SkeletonReport> {
        self.query_skeleton_inner(filter, limit, Some(cancel))
    }

    fn query_skeleton_inner(
        &self,
        filter: &str,
        limit: usize,
        cancel: Option<&AtomicBool>,
    ) -> Result<SkeletonReport> {
        #[cfg(unix)]
        {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(SkeletonReport {
                    index_status: "fallback".into(),
                    symbols: Vec::new(),
                    partial: true,
                    limit_reason: Some("cancelled".into()),
                    stats: OutlineStats::default(),
                });
            }
            let root = ConfinedRoot::open(&self.repo_root).with_context(|| {
                format!(
                    "failed to open authorized workspace root `{}`",
                    self.repo_root.display()
                )
            })?;
            self.query_skeleton_in_root(&root, filter, limit, cancel)
        }

        #[cfg(not(unix))]
        {
            let _ = (filter, limit, cancel);
            anyhow::bail!("confined descriptor-relative RepoSpine scanning requires Unix")
        }
    }

    /// Execute a bounded skeleton query strictly inside an already-opened `ConfinedRoot`
    /// (eliminating root-swap TOCTOU between identity checks and scanning).
    #[cfg(unix)]
    pub(crate) fn query_skeleton_in_root(
        &self,
        root: &ConfinedRoot,
        filter: &str,
        limit: usize,
        cancel: Option<&AtomicBool>,
    ) -> Result<SkeletonReport> {
        let effective_limit = limit.clamp(1, self.limits.max_symbols_cap.max(1));
        let needle: String = filter
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_FILTER_CHARS)
            .collect::<String>()
            .to_ascii_lowercase();

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(SkeletonReport {
                index_status: "fallback".into(),
                symbols: Vec::new(),
                partial: true,
                limit_reason: Some("cancelled".into()),
                stats: OutlineStats::default(),
            });
        }

        #[cfg(target_os = "linux")]
        match self.read_from_context_db(root, &needle, effective_limit, cancel) {
            IndexReadOutcome::Ready(report) => return Ok(report),
            IndexReadOutcome::Cancelled(stats) => {
                return Ok(SkeletonReport {
                    index_status: "repospine".into(),
                    symbols: Vec::new(),
                    partial: true,
                    limit_reason: Some(LimitReason::Cancelled.as_str().into()),
                    stats,
                });
            }
            IndexReadOutcome::TimeBudget(report) => return Ok(report),
            IndexReadOutcome::Fallback => {}
        }

        self.scan_static_fallback(root, &needle, effective_limit, cancel)
    }

    #[cfg(target_os = "linux")]
    fn read_from_context_db(
        &self,
        root: &ConfinedRoot,
        needle: &str,
        limit: usize,
        cancel: Option<&AtomicBool>,
    ) -> IndexReadOutcome {
        let abort_reason = Arc::new(AtomicU8::new(ABORT_NONE));
        let mut stats = OutlineStats::default();
        let res = self.read_from_context_db_inner(
            root,
            needle,
            limit,
            cancel,
            Arc::clone(&abort_reason),
            &mut stats,
        );
        match res {
            Ok(report) => IndexReadOutcome::Ready(report),
            Err(_) => match abort_reason.load(Ordering::Relaxed) {
                ABORT_CANCELLED => IndexReadOutcome::Cancelled(stats),
                ABORT_TIME_BUDGET => IndexReadOutcome::TimeBudget(SkeletonReport {
                    index_status: "repospine".into(),
                    symbols: Vec::new(),
                    partial: true,
                    limit_reason: Some(LimitReason::TimeBudget.as_str().into()),
                    stats,
                }),
                _ => IndexReadOutcome::Fallback,
            },
        }
    }

    #[cfg(target_os = "linux")]
    fn read_from_context_db_inner(
        &self,
        root: &ConfinedRoot,
        needle: &str,
        limit: usize,
        cancel: Option<&AtomicBool>,
        abort_reason: Arc<AtomicU8>,
        stats: &mut OutlineStats,
    ) -> Result<SkeletonReport> {
        if !Path::new("/proc/self/fd").is_dir() {
            anyhow::bail!("procfs fd confinement unavailable");
        }
        let deadline = Instant::now() + self.limits.max_duration;

        // Open `.codeatlas/context.db` strictly relative to the pinned root FD with O_NOFOLLOW.
        let codeatlas_dir = ConfinedRoot::open_subdir_at(root.dir(), ".codeatlas")
            .context("no confined .codeatlas directory")?;
        let (mut db_file, meta) = ConfinedRoot::open_regular_file_at(&codeatlas_dir, "context.db")
            .context("no confined regular .codeatlas/context.db")?;

        let db_len = meta.len();
        if db_len < 100 || db_len > self.limits.max_index_db_bytes {
            anyhow::bail!("context.db size {db_len} outside safe bounds");
        }
        stats.bytes_read = db_len as usize;

        // Verify SQLite magic header directly on the verified FD before invoking SQLite.
        let mut header = [0u8; 16];
        db_file
            .read_exact(&mut header)
            .context("failed to read context.db header")?;
        if &header != b"SQLite format 3\0" {
            anyhow::bail!("context.db is not a valid SQLite 3 database");
        }

        // Open strictly via `/proc/self/fd/<fd>` with `immutable=1&mode=ro` so SQLite cannot
        // re-resolve paths, follow symlinks, open -wal/-shm sidecars, or write to disk.
        let uri = format!(
            "file:/proc/self/fd/{}?immutable=1&mode=ro",
            db_file.as_raw_fd()
        );
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI;
        let mut conn = Connection::open_with_flags(&uri, flags)?;

        // Fail closed if any SQLite defensive hardening config fails.
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;

        // Hard SQLite resource limits to block memory/CPU bombs inside untrusted schemas/rows.
        conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 64 * 1024)?;
        conn.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 4 * 1024)?;
        conn.set_limit(Limit::SQLITE_LIMIT_COLUMN, 32)?;
        conn.set_limit(Limit::SQLITE_LIMIT_EXPR_DEPTH, 32)?;
        conn.set_limit(Limit::SQLITE_LIMIT_COMPOUND_SELECT, 4)?;
        conn.set_limit(Limit::SQLITE_LIMIT_VDBE_OP, 10_000)?;
        conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;

        // Enforce VM-step and wall-clock limits DURING SQLite query execution (not just between rows).
        let abort_for_hook = Arc::clone(&abort_reason);
        let mut vm_steps: usize = 0;
        conn.progress_handler(
            SQLITE_PROGRESS_STEP,
            Some(move || {
                if Instant::now() >= deadline {
                    let _ = abort_for_hook.compare_exchange(
                        ABORT_NONE,
                        ABORT_TIME_BUDGET,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                    return true;
                }
                vm_steps = vm_steps.saturating_add(SQLITE_PROGRESS_STEP as usize);
                if vm_steps >= DEFAULT_MAX_SQLITE_VM_STEPS {
                    let _ = abort_for_hook.compare_exchange(
                        ABORT_NONE,
                        ABORT_VM_BUDGET,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                    return true;
                }
                false
            }),
        )?;

        // If a cancellation signal is supplied, mirror it into `sqlite3_interrupt` via a scoped
        // watcher thread so an in-flight SQLite scan/sort aborts promptly without unsafe code.
        let query_done = AtomicBool::new(false);
        let interrupt_handle = cancel.map(|_| conn.get_interrupt_handle());

        std::thread::scope(|scope| {
            if let (Some(cancel_flag), Some(ih)) = (cancel, interrupt_handle) {
                let done_ref = &query_done;
                let abort_ref = &abort_reason;
                scope.spawn(move || {
                    while !done_ref.load(Ordering::Acquire) {
                        if cancel_flag.load(Ordering::Relaxed) {
                            abort_ref.store(ABORT_CANCELLED, Ordering::Relaxed);
                            ih.interrupt();
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                });
            }

            let exec_res = self.execute_confined_sqlite_query(
                &conn,
                root,
                needle,
                limit,
                deadline,
                cancel,
                &abort_reason,
                stats,
            );
            query_done.store(true, Ordering::Release);
            exec_res
        })
    }

    #[cfg(target_os = "linux")]
    #[allow(clippy::too_many_arguments)]
    fn execute_confined_sqlite_query(
        &self,
        conn: &Connection,
        root: &ConfinedRoot,
        needle: &str,
        limit: usize,
        deadline: Instant,
        cancel: Option<&AtomicBool>,
        abort_reason: &AtomicU8,
        stats: &mut OutlineStats,
    ) -> Result<SkeletonReport> {
        conn.execute_batch(
            "PRAGMA query_only = ON;
             PRAGMA trusted_schema = OFF;
             PRAGMA cell_size_check = ON;
             PRAGMA busy_timeout = 100;",
        )?;

        // Ensure no attached databases exist.
        let attached_count: i64 =
            conn.query_row("SELECT count(*) FROM pragma_database_list", [], |r| {
                r.get(0)
            })?;
        if attached_count != 1 {
            anyhow::bail!("unexpected attached database in context.db");
        }

        // Reject any untrusted DB containing triggers or views.
        let unsafe_objects: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type IN ('trigger', 'view')",
            [],
            |r| r.get(0),
        )?;
        if unsafe_objects > 0 {
            anyhow::bail!("context.db contains disallowed views or triggers");
        }

        // Verify `symbols` is a plain table (rejects views and virtual tables).
        let create_sql: String = conn.query_row(
            "SELECT sql FROM sqlite_schema WHERE type='table' AND name='symbols'",
            [],
            |r| r.get(0),
        )?;
        let upper_sql = create_sql.trim_start().to_ascii_uppercase();
        if !upper_sql.starts_with("CREATE TABLE") || upper_sql.contains("VIRTUAL TABLE") {
            anyhow::bail!("symbols is not a plain SQLite table");
        }

        // Inspect `pragma_table_xinfo('symbols')`: reject generated/hidden columns (which can
        // execute arbitrary SQL expressions on SELECT) and verify required columns exist.
        {
            let mut col_stmt =
                conn.prepare("SELECT name, hidden FROM pragma_table_xinfo('symbols')")?;
            let mut col_rows = col_stmt.query([])?;
            let mut has_file_path = false;
            let mut has_kind = false;
            let mut has_name = false;
            let mut has_start = false;
            let mut has_end = false;
            while let Some(r) = col_rows.next()? {
                let col_name: String = r.get(0)?;
                let hidden: i64 = r.get(1)?;
                if hidden != 0 {
                    anyhow::bail!("symbols table contains disallowed generated/hidden column");
                }
                match col_name.to_ascii_lowercase().as_str() {
                    "file_path" => has_file_path = true,
                    "kind" => has_kind = true,
                    "name" => has_name = true,
                    "start_line" => has_start = true,
                    "end_line" => has_end = true,
                    _ => {}
                }
            }
            if !(has_file_path && has_kind && has_name && has_start && has_end) {
                anyhow::bail!("symbols table missing required columns");
            }
        }

        let escaped = escape_like(needle);
        let pattern = format!("%{escaped}%");
        let fetch_limit = (limit.saturating_mul(4)).clamp(32, 500) + 1;

        let mut stmt = conn.prepare(
            "SELECT
                 substr(CAST(file_path AS TEXT), 1, 256),
                 substr(CAST(kind AS TEXT), 1, 32),
                 substr(CAST(name AS TEXT), 1, 256),
                 start_line,
                 end_line
             FROM symbols
             WHERE lower(CAST(name AS TEXT)) LIKE ?1 ESCAPE '\\'
                OR lower(CAST(file_path AS TEXT)) LIKE ?1 ESCAPE '\\'
             ORDER BY file_path, start_line
             LIMIT ?2",
        )?;

        let mut rows = stmt.query(rusqlite::params![pattern, fetch_limit as i64])?;
        let mut symbols = Vec::new();
        let mut provenance_cache: HashMap<String, bool> = HashMap::new();
        let mut partial = false;
        let mut limit_reason: Option<LimitReason> = None;
        let mut raw_rows_seen = 0usize;

        while let Some(row) = rows.next()? {
            raw_rows_seen += 1;
            stats.entries_visited += 1;

            if raw_rows_seen == fetch_limit {
                partial = true;
                limit_reason.get_or_insert(LimitReason::EntryBudget);
                break;
            }
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed))
                || abort_reason.load(Ordering::Relaxed) == ABORT_CANCELLED
            {
                abort_reason.store(ABORT_CANCELLED, Ordering::Relaxed);
                anyhow::bail!("cancelled");
            }
            if Instant::now() >= deadline {
                partial = true;
                limit_reason.get_or_insert(LimitReason::TimeBudget);
                break;
            }

            let raw_path: String = row.get(0).unwrap_or_default();
            let raw_kind: String = row.get(1).unwrap_or_default();
            let raw_name: String = row.get(2).unwrap_or_default();
            let start_line: u32 =
                row.get::<_, i64>(3).unwrap_or(1).clamp(1, u32::MAX as i64) as u32;
            let end_line: u32 = row
                .get::<_, i64>(4)
                .unwrap_or(start_line as i64)
                .clamp(start_line as i64, u32::MAX as i64) as u32;

            // Verify workspace provenance: `file_path` must be a regular, non-sensitive file
            // strictly inside the authorized workspace root (descriptor-relative, O_NOFOLLOW).
            // Note: a valid path does NOT prove indexed symbol text is trustworthy, so all
            // fields are still strictly normalized, bounded, and secret-redacted below.
            let verified = *provenance_cache.entry(raw_path.clone()).or_insert_with(|| {
                root.verify_relative_regular_file(&raw_path, self.limits.max_depth)
            });
            if !verified {
                stats.skipped_entries += 1;
                continue;
            }

            if symbols.len() >= limit {
                partial = true;
                limit_reason.get_or_insert(LimitReason::SymbolLimit);
                break;
            }

            let sym = SymbolOutline {
                file_path: normalize_field(&raw_path, MAX_PATH_CHARS),
                kind: normalize_field(&raw_kind, MAX_KIND_CHARS),
                name: normalize_field(&raw_name, MAX_NAME_CHARS),
                start_line,
                end_line,
            };
            if sym.file_path.is_empty() || sym.name.is_empty() {
                stats.skipped_entries += 1;
                continue;
            }

            let line_len = format_symbol_line(&sym).len() + usize::from(!symbols.is_empty());
            if stats.output_bytes + line_len > self.limits.max_output_bytes {
                partial = true;
                limit_reason.get_or_insert(LimitReason::OutputByteBudget);
                break;
            }
            stats.output_bytes += line_len;
            symbols.push(sym);
        }

        // If every matched row failed workspace provenance (e.g., poisoned or stale DB from
        // another repo), reject the index and let the caller fall back to static scanning.
        if symbols.is_empty() && stats.skipped_entries > 0 {
            anyhow::bail!("context.db contained no provenance-verified workspace symbols");
        }

        stats.files_read = provenance_cache.values().filter(|&&ok| ok).count();
        Ok(SkeletonReport {
            index_status: "repospine".into(),
            symbols,
            partial,
            limit_reason: limit_reason.map(|r| r.as_str().to_string()),
            stats: stats.clone(),
        })
    }

    #[cfg(unix)]
    fn scan_static_fallback(
        &self,
        root: &ConfinedRoot,
        needle: &str,
        limit: usize,
        cancel: Option<&AtomicBool>,
    ) -> Result<SkeletonReport> {
        let mut symbols = Vec::new();
        let mut stats = OutlineStats::default();
        let mut partial = false;
        let mut limit_reason: Option<LimitReason> = None;

        let walk_report = visit_bounded(
            root,
            WalkLimits {
                max_depth: self.limits.max_depth,
                max_entries: self.limits.max_entries,
                max_duration: self.limits.max_duration,
            },
            cancel,
            |dir, name, rel| {
                let Some(ext) = rel.extension().and_then(|s| s.to_str()) else {
                    return Ok(ControlFlow::Continue(()));
                };
                if !matches!(ext, "rs" | "ts" | "tsx" | "js" | "py" | "go") {
                    return Ok(ControlFlow::Continue(()));
                }

                if stats.files_read >= self.limits.max_files {
                    partial = true;
                    limit_reason.get_or_insert(LimitReason::FileBudget);
                    return Ok(ControlFlow::Break(Some(LimitReason::FileBudget)));
                }
                let remaining_input = self
                    .limits
                    .max_total_input_bytes
                    .saturating_sub(stats.bytes_read);
                if remaining_input == 0 {
                    partial = true;
                    limit_reason.get_or_insert(LimitReason::InputByteBudget);
                    return Ok(ControlFlow::Break(Some(LimitReason::InputByteBudget)));
                }

                let cap = remaining_input.min(self.limits.max_file_bytes);
                let Ok((bytes, file_truncated)) = read_file_bounded(dir, name, cap) else {
                    stats.skipped_entries += 1;
                    return Ok(ControlFlow::Continue(()));
                };
                stats.files_read += 1;
                stats.bytes_read += bytes.len();
                if file_truncated {
                    partial = true;
                    limit_reason.get_or_insert(LimitReason::InputByteBudget);
                }

                let text = String::from_utf8_lossy(&bytes);
                let rel_norm = normalize_field(&rel.to_string_lossy(), MAX_PATH_CHARS);
                let rel_lower = rel_norm.to_ascii_lowercase();

                for (idx, line) in text.lines().enumerate() {
                    let trimmed = line.trim();
                    let Some(kind) = detect_symbol_kind(ext, trimmed) else {
                        continue;
                    };
                    if !needle.is_empty()
                        && !trimmed.to_ascii_lowercase().contains(needle)
                        && !rel_lower.contains(needle)
                    {
                        continue;
                    }

                    if symbols.len() >= limit {
                        partial = true;
                        limit_reason.get_or_insert(LimitReason::SymbolLimit);
                        return Ok(ControlFlow::Break(Some(LimitReason::SymbolLimit)));
                    }

                    let raw_name = trimmed.trim_end_matches('{').trim();
                    let sym = SymbolOutline {
                        file_path: rel_norm.clone(),
                        kind: kind.into(),
                        name: normalize_field(raw_name, MAX_NAME_CHARS),
                        start_line: (idx + 1) as u32,
                        end_line: (idx + 1) as u32,
                    };
                    if sym.name.is_empty() {
                        continue;
                    }

                    let line_len =
                        format_symbol_line(&sym).len() + usize::from(!symbols.is_empty());
                    if stats.output_bytes + line_len > self.limits.max_output_bytes {
                        partial = true;
                        limit_reason.get_or_insert(LimitReason::OutputByteBudget);
                        return Ok(ControlFlow::Break(Some(LimitReason::OutputByteBudget)));
                    }
                    stats.output_bytes += line_len;
                    symbols.push(sym);
                }

                Ok(ControlFlow::Continue(()))
            },
        )?;

        stats.entries_visited = walk_report.entries_visited;
        stats.skipped_entries += walk_report.skipped_entries;
        if let Some(reason) = walk_report.limit_hit {
            partial = true;
            limit_reason.get_or_insert(reason);
        }

        Ok(SkeletonReport {
            index_status: "fallback".into(),
            symbols,
            partial,
            limit_reason: limit_reason.map(|r| r.as_str().to_string()),
            stats,
        })
    }
}

fn detect_symbol_kind(ext: &str, trimmed: &str) -> Option<&'static str> {
    match ext {
        "rs" => {
            if trimmed.starts_with("pub fn ") || trimmed.starts_with("pub async fn ") {
                Some("fn")
            } else if trimmed.starts_with("pub struct ") {
                Some("struct")
            } else if trimmed.starts_with("pub trait ") {
                Some("trait")
            } else if trimmed.starts_with("pub enum ") {
                Some("enum")
            } else {
                None
            }
        }
        "ts" | "tsx" | "js" => {
            if trimmed.starts_with("export function ")
                || trimmed.starts_with("export async function ")
            {
                Some("fn")
            } else if trimmed.starts_with("export class ") {
                Some("class")
            } else if trimmed.starts_with("export interface ") {
                Some("interface")
            } else {
                None
            }
        }
        "py" => {
            if trimmed.starts_with("def ") || trimmed.starts_with("async def ") {
                Some("fn")
            } else if trimmed.starts_with("class ") {
                Some("class")
            } else {
                None
            }
        }
        "go" => {
            if trimmed.starts_with("func ") {
                Some("fn")
            } else if trimmed.starts_with("type ") && trimmed.contains(" struct") {
                Some("struct")
            } else if trimmed.starts_with("type ") && trimmed.contains(" interface") {
                Some("interface")
            } else {
                None
            }
        }
        _ => None,
    }
}

fn normalize_field(raw: &str, max_chars: usize) -> String {
    let stripped = strip_ansi(raw);
    let mut cleaned = String::with_capacity(stripped.len().min(max_chars));
    let mut prev_space = true;
    for ch in stripped.chars() {
        let mapped = if ch.is_control() || ch.is_whitespace() {
            ' '
        } else {
            ch
        };
        if mapped == ' ' {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim();
    let redacted = redact_secrets(trimmed);
    redacted.chars().take(max_chars).collect()
}

fn format_symbol_line(s: &SymbolOutline) -> String {
    format!(
        "{}:{}-{} {} {}",
        s.file_path, s.start_line, s.end_line, s.kind, s.name
    )
}

#[cfg(target_os = "linux")]
fn escape_like(needle: &str) -> String {
    let mut out = String::with_capacity(needle.len());
    for ch in needle.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_repospine_context_db_and_falls_back_cleanly() {
        let dir = std::env::temp_dir().join(format!("quel-rs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join(".codeatlas")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/pool.rs"), "pub struct WorkerPool {}\n").unwrap();
        let db = dir.join(".codeatlas/context.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
             INSERT INTO symbols VALUES('src/pool.rs', 'struct', 'WorkerPool', 12, 48);",
        )
        .unwrap();
        drop(conn);

        let reader = RepoSpineReader::new(&dir);
        let rep = reader.query_skeleton("WorkerPool", 10).unwrap();
        assert_eq!(rep.index_status, "repospine");
        assert_eq!(rep.symbols.len(), 1);
        assert_eq!(rep.symbols[0].name, "WorkerPool");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
