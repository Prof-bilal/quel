//! Descriptor-relative confined workspace traversal.
//! Never follows symlinks inside the workspace, never opens FIFOs/devices,
//! and enforces entry, depth, byte, and execution-time budgets before reads/allocation.

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Stable filesystem identity `(st_dev, st_ino)` for an authorized workspace root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WorkspaceIdentity {
    pub dev: u64,
    pub ino: u64,
}

/// Metadata fingerprint used to detect permission revocations (`ctime`), replacements (`dev`/`ino`),
/// or content edits (`size`/`mtime`) on confined files and directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
    pub ctime_sec: i64,
    pub ctime_nsec: i64,
}

impl FileStamp {
    pub(crate) fn from_metadata(meta: &Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            size: meta.len(),
            mtime_sec: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
            ctime_sec: meta.ctime(),
            ctime_nsec: meta.ctime_nsec(),
        }
    }
}

/// Verified directory descriptor pinned to an authorized workspace root.
pub(crate) struct ConfinedRoot {
    dir: File,
    identity: WorkspaceIdentity,
}

impl ConfinedRoot {
    /// Open `path` as a directory descriptor and record its `(dev, ino)` identity.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let dir = open_root(path)?;
        let meta = dir.metadata()?;
        if !meta.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(Self {
            dir,
            identity: WorkspaceIdentity {
                dev: meta.dev(),
                ino: meta.ino(),
            },
        })
    }

    pub(crate) fn identity(&self) -> WorkspaceIdentity {
        self.identity
    }

    pub(crate) fn dir(&self) -> &File {
        &self.dir
    }

    pub(crate) fn root_stamp(&self) -> io::Result<FileStamp> {
        Ok(FileStamp::from_metadata(&self.dir.metadata()?))
    }

    /// Return a `FileStamp` for `.codeatlas/context.db` opened strictly relative to this pinned
    /// root FD with `O_NOFOLLOW | O_NONBLOCK`, or `None` if absent/inaccessible/non-regular.
    pub(crate) fn stat_codeatlas_db(&self) -> Option<FileStamp> {
        let dir = Self::open_subdir_at(&self.dir, ".codeatlas").ok()?;
        let (_, meta) = Self::open_regular_file_at(&dir, "context.db").ok()?;
        Some(FileStamp::from_metadata(&meta))
    }

    /// Open a fresh directory descriptor referring to the exact same pinned root inode
    /// (offset 0), without re-resolving any filesystem path.
    pub(crate) fn dup_dir(&self) -> io::Result<File> {
        Ok(openat(
            &self.dir,
            ".",
            OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into())
    }

    /// Open a single direct child directory without following symlinks.
    pub(crate) fn open_subdir_at(dir: &File, name: &str) -> io::Result<File> {
        if !is_single_normal_component(name) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let child: File = openat(
            dir,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into();
        let meta = child.metadata()?;
        if !meta.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(child)
    }

    /// Open a single direct child regular file without following symlinks or blocking on FIFOs.
    pub(crate) fn open_regular_file_at(dir: &File, name: &str) -> io::Result<(File, Metadata)> {
        if !is_single_normal_component(name) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let file = File::from(openat(
            dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok((file, meta))
    }

    /// Verify via descriptor-relative `O_NOFOLLOW` traversal that `rel_path` resolves strictly
    /// inside this pinned workspace root to a readable, non-sensitive regular file, returning its
    /// `FileStamp`.
    pub(crate) fn stat_relative_regular_file(
        &self,
        rel_path: &str,
        max_depth: usize,
    ) -> Option<FileStamp> {
        if rel_path.is_empty()
            || rel_path.starts_with('/')
            || rel_path.contains('\\')
            || rel_path.bytes().any(|b| b == 0 || b < 0x20 || b == 0x7f)
        {
            return None;
        }
        let segments: Vec<&str> = rel_path.split('/').collect();
        if segments.is_empty() || segments.len() > max_depth.saturating_add(1) {
            return None;
        }
        for seg in &segments {
            if !is_single_normal_component(seg)
                || seg.starts_with('.')
                || is_ignored_dir_name(seg)
                || is_sensitive_name(seg)
            {
                return None;
            }
        }
        let leaf = segments[segments.len() - 1];
        if segments.len() == 1 {
            let (_, meta) = Self::open_regular_file_at(&self.dir, leaf).ok()?;
            return Some(FileStamp::from_metadata(&meta));
        }
        let mut current = Self::open_subdir_at(&self.dir, segments[0]).ok()?;
        for dir_seg in &segments[1..segments.len() - 1] {
            current = Self::open_subdir_at(&current, dir_seg).ok()?;
        }
        let (_, meta) = Self::open_regular_file_at(&current, leaf).ok()?;
        Some(FileStamp::from_metadata(&meta))
    }

    /// Verify via descriptor-relative `O_NOFOLLOW` traversal that `rel_path` resolves strictly
    /// inside this pinned workspace root to a readable, non-sensitive regular file.
    pub(crate) fn verify_relative_regular_file(&self, rel_path: &str, max_depth: usize) -> bool {
        self.stat_relative_regular_file(rel_path, max_depth)
            .is_some()
    }
}

/// Reason why a bounded traversal or outline scan stopped early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimitReason {
    EntryBudget,
    FileBudget,
    InputByteBudget,
    DepthBudget,
    TimeBudget,
    OutputByteBudget,
    SymbolLimit,
    Cancelled,
}

impl LimitReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::EntryBudget => "entry_budget",
            Self::FileBudget => "file_budget",
            Self::InputByteBudget => "input_byte_budget",
            Self::DepthBudget => "depth_budget",
            Self::TimeBudget => "time_budget",
            Self::OutputByteBudget => "output_byte_budget",
            Self::SymbolLimit => "symbol_limit",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WalkLimits {
    pub max_depth: usize,
    pub max_entries: usize,
    pub max_duration: Duration,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WalkReport {
    pub entries_visited: usize,
    pub skipped_entries: usize,
    pub limit_hit: Option<LimitReason>,
}

pub(crate) fn is_single_normal_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.bytes().any(|b| b == 0)
}

pub(crate) fn is_ignored_dir_name(name: &str) -> bool {
    matches!(
        name,
        "target" | "node_modules" | "dist" | "build" | "__pycache__"
    )
}

pub(crate) fn is_sensitive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with(".env")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
        || lower == ".ssh"
}

pub(crate) fn open_root(path: &Path) -> io::Result<File> {
    Ok(rustix::fs::open(path, OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?.into())
}

/// Read up to `limit` bytes from a regular file directly inside `dir` without following symlinks
/// or blocking on FIFOs.
pub(crate) fn read_file(dir: &File, name: &str, limit: usize) -> io::Result<Vec<u8>> {
    let (bytes, _) = read_file_bounded(dir, name, limit)?;
    Ok(bytes)
}

/// Read up to `limit` bytes from a regular file directly inside `dir`, returning `(bytes, truncated)`.
pub(crate) fn read_file_bounded(
    dir: &File,
    name: &str,
    limit: usize,
) -> io::Result<(Vec<u8>, bool)> {
    let (file, meta) = ConfinedRoot::open_regular_file_at(dir, name)?;
    let cap = limit.min(usize::MAX - 1);
    let prealloc = (meta.len().min(cap as u64) as usize).min(8192);
    let mut bytes = Vec::with_capacity(prealloc);
    file.take((cap as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    let truncated = if bytes.len() > cap {
        bytes.truncate(cap);
        true
    } else {
        meta.len() > cap as u64
    };
    Ok((bytes, truncated))
}

/// Classify a directory entry without following symlinks. Falls back to `statat(..., SYMLINK_NOFOLLOW)`
/// when the filesystem reports `FileType::Unknown`.
pub(crate) fn entry_file_type_nofollow(dir: &File, name: &str, hint: FileType) -> Option<FileType> {
    if hint != FileType::Unknown {
        return Some(hint);
    }
    let st = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    Some(FileType::from_raw_mode(st.st_mode))
}

/// Walk `root` using descriptor-relative `O_NOFOLLOW` opens while enforcing entry, depth, and
/// wall-clock execution budgets. Unreadable or raced entries are skipped safely.
pub(crate) fn visit_bounded(
    root: &ConfinedRoot,
    limits: WalkLimits,
    cancel: Option<&AtomicBool>,
    mut visit_file: impl FnMut(&File, &str, &Path) -> io::Result<ControlFlow<Option<LimitReason>>>,
) -> io::Result<WalkReport> {
    let deadline = Instant::now() + limits.max_duration;
    let mut report = WalkReport::default();

    #[allow(clippy::too_many_arguments)]
    fn walk(
        dir: File,
        prefix: &Path,
        depth: usize,
        limits: WalkLimits,
        deadline: Instant,
        cancel: Option<&AtomicBool>,
        report: &mut WalkReport,
        visit_file: &mut impl FnMut(&File, &str, &Path) -> io::Result<ControlFlow<Option<LimitReason>>>,
    ) -> ControlFlow<io::Result<()>> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            report.limit_hit.get_or_insert(LimitReason::Cancelled);
            return ControlFlow::Break(Ok(()));
        }
        if Instant::now() >= deadline {
            report.limit_hit.get_or_insert(LimitReason::TimeBudget);
            return ControlFlow::Break(Ok(()));
        }

        let Ok(reader) = Dir::read_from(&dir) else {
            report.skipped_entries += 1;
            return ControlFlow::Continue(());
        };

        let mut batch: Vec<(String, FileType)> = Vec::new();
        for entry_res in reader {
            if report.entries_visited >= limits.max_entries {
                report.limit_hit.get_or_insert(LimitReason::EntryBudget);
                break;
            }
            if report.entries_visited.is_multiple_of(32) {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    report.limit_hit.get_or_insert(LimitReason::Cancelled);
                    return ControlFlow::Break(Ok(()));
                }
                if Instant::now() >= deadline {
                    report.limit_hit.get_or_insert(LimitReason::TimeBudget);
                    return ControlFlow::Break(Ok(()));
                }
            }
            report.entries_visited += 1;

            let Ok(entry) = entry_res else {
                report.skipped_entries += 1;
                continue;
            };
            let Ok(name) = entry.file_name().to_str() else {
                report.skipped_entries += 1;
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            if !is_single_normal_component(name)
                || name.starts_with('.')
                || is_ignored_dir_name(name)
                || is_sensitive_name(name)
            {
                continue;
            }
            let Some(ft) = entry_file_type_nofollow(&dir, name, entry.file_type()) else {
                report.skipped_entries += 1;
                continue;
            };
            match ft {
                FileType::Directory | FileType::RegularFile => {
                    batch.push((name.to_owned(), ft));
                }
                _ => {
                    // Symlinks, FIFOs, sockets, device nodes are never followed or opened.
                    report.skipped_entries += 1;
                }
            }
        }

        batch.sort_by(|a, b| a.0.cmp(&b.0));

        for (name, ft) in batch {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                report.limit_hit.get_or_insert(LimitReason::Cancelled);
                return ControlFlow::Break(Ok(()));
            }
            if Instant::now() >= deadline {
                report.limit_hit.get_or_insert(LimitReason::TimeBudget);
                return ControlFlow::Break(Ok(()));
            }
            let rel = prefix.join(&name);
            match ft {
                FileType::Directory => {
                    if depth >= limits.max_depth {
                        report.limit_hit.get_or_insert(LimitReason::DepthBudget);
                        report.skipped_entries += 1;
                        continue;
                    }
                    match ConfinedRoot::open_subdir_at(&dir, &name) {
                        Ok(child) => {
                            if let ControlFlow::Break(res) = walk(
                                child,
                                &rel,
                                depth + 1,
                                limits,
                                deadline,
                                cancel,
                                report,
                                visit_file,
                            ) {
                                return ControlFlow::Break(res);
                            }
                        }
                        Err(_) => {
                            // EACCES, ELOOP (symlink race), ENOENT (rename/delete race), ENOTDIR
                            report.skipped_entries += 1;
                        }
                    }
                }
                FileType::RegularFile => match visit_file(&dir, &name, &rel) {
                    Ok(ControlFlow::Continue(())) => {}
                    Ok(ControlFlow::Break(reason)) => {
                        if let Some(r) = reason {
                            report.limit_hit.get_or_insert(r);
                        }
                        return ControlFlow::Break(Ok(()));
                    }
                    Err(err) => {
                        return ControlFlow::Break(Err(err));
                    }
                },
                _ => {}
            }
        }

        if report.limit_hit == Some(LimitReason::EntryBudget) {
            return ControlFlow::Break(Ok(()));
        }
        ControlFlow::Continue(())
    }

    let root_dir = root.dup_dir()?;
    if let ControlFlow::Break(Err(err)) = walk(
        root_dir,
        Path::new(""),
        0,
        limits,
        deadline,
        cancel,
        &mut report,
        &mut visit_file,
    ) {
        return Err(err);
    }
    Ok(report)
}

pub(super) fn visit(
    root: &Path,
    budget: &mut usize,
    mut visit_file: impl FnMut(&File, &str, &Path) -> io::Result<bool>,
) -> io::Result<()> {
    let confined = ConfinedRoot::open(root)?;
    let report = visit_bounded(
        &confined,
        WalkLimits {
            max_depth: 12,
            max_entries: *budget,
            max_duration: Duration::from_secs(2),
        },
        None,
        |dir, name, rel| match visit_file(dir, name, rel)? {
            true => Ok(ControlFlow::Continue(())),
            false => Ok(ControlFlow::Break(None)),
        },
    )?;
    *budget = budget.saturating_sub(report.entries_visited);
    if matches!(
        report.limit_hit,
        Some(LimitReason::EntryBudget | LimitReason::DepthBudget | LimitReason::TimeBudget)
    ) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
