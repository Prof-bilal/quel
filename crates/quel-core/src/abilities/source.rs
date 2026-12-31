//! Descriptor-relative traversal for preflight. Never follow a project link or open a FIFO.
use rustix::fs::{Dir, FileType, Mode, OFlags, openat};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub(crate) fn open_root(path: &Path) -> io::Result<File> {
    Ok(rustix::fs::open(path, OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?.into())
}

pub(crate) fn read_file(dir: &File, name: &str, limit: usize) -> io::Result<Vec<u8>> {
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
    let mut bytes = Vec::new();
    file.take(limit as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(super) fn visit(
    root: &Path,
    budget: &mut usize,
    mut visit_file: impl FnMut(&File, &str, &Path) -> io::Result<bool>,
) -> io::Result<()> {
    fn walk(
        dir: File,
        prefix: &Path,
        budget: &mut usize,
        visit_file: &mut impl FnMut(&File, &str, &Path) -> io::Result<bool>,
    ) -> io::Result<bool> {
        for entry in Dir::read_from(&dir)? {
            *budget = budget.checked_sub(1).ok_or(io::ErrorKind::InvalidData)?;
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name.starts_with('.')
                || matches!(
                    name,
                    "target" | "node_modules" | "dist" | "build" | "__pycache__"
                )
            {
                continue;
            }
            let rel = prefix.join(name);
            match entry.file_type() {
                FileType::Directory => {
                    if rel.components().count() > 12 {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    let child = openat(
                        &dir,
                        name,
                        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )?;
                    if !walk(child.into(), &rel, budget, visit_file)? {
                        return Ok(false);
                    }
                }
                FileType::RegularFile if !visit_file(&dir, name, &rel)? => return Ok(false),
                _ => {}
            }
        }
        Ok(true)
    }
    walk(open_root(root)?, Path::new(""), budget, &mut visit_file)?;
    Ok(())
}
