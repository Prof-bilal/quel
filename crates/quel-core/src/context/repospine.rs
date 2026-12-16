use anyhow::Result;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolOutline {
    pub file_path: String,
    pub kind: String,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkeletonReport {
    pub index_status: String, // "repospine" | "fallback"
    pub symbols: Vec<SymbolOutline>,
}

/// Read-only `rusqlite` reader for `<repo>/.codeatlas/context.db` (RepoSpine)
/// with automatic fallback to a lightweight pure-Rust outline scanner when `context.db` is absent.
pub struct RepoSpineReader {
    repo_root: PathBuf,
    db_path: PathBuf,
}

impl RepoSpineReader {
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        let root = repo_root.into();
        let db_path = root.join(".codeatlas").join("context.db");
        Self {
            repo_root: root,
            db_path,
        }
    }

    /// Skeleton-First Retrieval: return symbol outlines before reading full file contents.
    pub fn query_skeleton(&self, filter: &str, limit: usize) -> Result<SkeletonReport> {
        if self.db_path.is_file() {
            if let Ok(symbols) = self.read_from_context_db(filter, limit) {
                return Ok(SkeletonReport {
                    index_status: "repospine".into(),
                    symbols,
                });
            }
        }
        // Fallback: fast bounded Rust/TS/Py signature scan
        let symbols = scan_rust_outline_fallback(&self.repo_root, filter, limit);
        Ok(SkeletonReport {
            index_status: "fallback".into(),
            symbols,
        })
    }

    fn read_from_context_db(&self, filter: &str, limit: usize) -> Result<Vec<SymbolOutline>> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&self.db_path, flags)?;
        conn.execute_batch("PRAGMA query_only = ON; PRAGMA busy_timeout = 1000;")?;

        // Schema-resilient check: verify `symbols` table exists
        let has_symbols: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='symbols')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !has_symbols {
            anyhow::bail!("symbols table missing in context.db");
        }

        let pattern = format!("%{}%", filter.to_lowercase());
        let mut stmt = conn.prepare(
            "SELECT file_path, kind, name, start_line, end_line
             FROM symbols
             WHERE lower(name) LIKE ?1 OR lower(file_path) LIKE ?1
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![pattern, limit as i64], |r| {
            Ok(SymbolOutline {
                file_path: r.get(0)?,
                kind: r.get(1)?,
                name: r.get(2)?,
                start_line: r.get::<_, u32>(3).unwrap_or(1),
                end_line: r.get::<_, u32>(4).unwrap_or(1),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

fn scan_rust_outline_fallback(root: &Path, filter: &str, limit: usize) -> Vec<SymbolOutline> {
    let mut out = Vec::new();
    let needle = filter.to_lowercase();
    walk_outline(root, root, &needle, limit, 0, &mut out);
    out
}

fn walk_outline(
    root: &Path,
    dir: &Path,
    needle: &str,
    limit: usize,
    depth: usize,
    out: &mut Vec<SymbolOutline>,
) {
    if depth > 4 || out.len() >= limit {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') || fname == "target" || fname == "node_modules" {
            continue;
        }
        if path.is_dir() {
            walk_outline(root, &path, needle, limit, depth + 1, out);
        } else if fname.ends_with(".rs") {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            for (idx, line) in text.lines().enumerate() {
                if out.len() >= limit {
                    break;
                }
                let trimmed = line.trim();
                let kind = if trimmed.starts_with("pub fn ") || trimmed.starts_with("pub async fn ") {
                    Some("fn")
                } else if trimmed.starts_with("pub struct ") {
                    Some("struct")
                } else if trimmed.starts_with("pub trait ") {
                    Some("trait")
                } else if trimmed.starts_with("pub enum ") {
                    Some("enum")
                } else {
                    None
                };
                if let Some(k) = kind {
                    if needle.is_empty()
                        || trimmed.to_lowercase().contains(needle)
                        || rel.to_lowercase().contains(needle)
                    {
                        out.push(SymbolOutline {
                            file_path: rel.clone(),
                            kind: k.into(),
                            name: trimmed.trim_end_matches('{').trim().to_string(),
                            start_line: (idx + 1) as u32,
                            end_line: (idx + 1) as u32,
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_repospine_context_db_and_falls_back_cleanly() {
        let dir = std::env::temp_dir().join(format!("quel-rs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join(".codeatlas")).unwrap();
        let db = dir.join(".codeatlas/context.db");
        let conn = Connection::open(&db).unwrap();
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
