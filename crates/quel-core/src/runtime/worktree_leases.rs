//! Worktree Port, Database & Docker Compose Lease Manager (`/worktrees`).
//!
//! Eliminates multi-agent shared-state collisions beyond the filesystem:
//! allocates a unique `PORT` (`3100 + slot`), isolated `TEST_DB_PATH`, and unique
//! `COMPOSE_PROJECT_NAME` per git worktree, persisted in SQLite `worktree_leases`,
//! with automatic reaping of orphaned leases whose directories were deleted.

use crate::store::{QuelStore, WorktreeLease};
use anyhow::Result;
use chrono::Utc;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const BASE_WORKTREE_PORT: u16 = 3100;
pub const MAX_WORKTREE_SLOTS: u16 = 64;

/// Acquire (or reuse) a collision-free Port / DB / Compose lease for `worktree_path`.
pub fn acquire_worktree_lease(
    store: &QuelStore,
    worktree_path: &Path,
    bot_handle: &str,
) -> Result<WorktreeLease> {
    let canon =
        std::fs::canonicalize(worktree_path).unwrap_or_else(|_| worktree_path.to_path_buf());
    let key = canon.to_string_lossy().into_owned();
    let existing = store.list_worktree_leases()?;
    if let Some(mut lease) = existing.iter().find(|l| l.worktree_path == key).cloned() {
        lease.bot_handle = bot_handle.to_string();
        lease.last_used_at = Utc::now().timestamp();
        store.upsert_worktree_lease(&lease)?;
        return Ok(lease);
    }

    let used_slots: HashSet<u16> = existing.iter().map(|l| l.port_slot).collect();
    let slot = (0..MAX_WORKTREE_SLOTS)
        .find(|s| !used_slots.contains(s))
        .ok_or_else(|| {
            anyhow::anyhow!("all {MAX_WORKTREE_SLOTS} worktree port slots are in use")
        })?;
    let http_port = BASE_WORKTREE_PORT + slot;

    let state_base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/state")))
        .unwrap_or_else(|| std::env::temp_dir().join("quel-state"));
    let test_db_path = state_base
        .join("quel")
        .join("test-dbs")
        .join(format!("slot-{slot}.sqlite"))
        .to_string_lossy()
        .into_owned();
    let now = Utc::now().timestamp();
    let lease = WorktreeLease {
        worktree_path: key,
        bot_handle: bot_handle.to_string(),
        port_slot: slot,
        http_port,
        test_db_path,
        compose_project_name: format!("quel_wt_{slot}"),
        created_at: now,
        last_used_at: now,
    };
    store.upsert_worktree_lease(&lease)?;
    Ok(lease)
}

/// Environment variables injected into a worktree agent so concurrent servers/tests never collide.
pub fn worktree_lease_env(lease: &WorktreeLease) -> Vec<(&'static str, String)> {
    vec![
        ("PORT", lease.http_port.to_string()),
        ("TEST_DB_PATH", lease.test_db_path.clone()),
        ("COMPOSE_PROJECT_NAME", lease.compose_project_name.clone()),
        ("QUEL_WORKTREE_SLOT", lease.port_slot.to_string()),
    ]
}

/// Reap leases whose worktree directory no longer exists on disk, returning the pruned paths.
pub fn reap_orphaned_worktree_leases(store: &QuelStore) -> Result<Vec<String>> {
    let leases = store.list_worktree_leases()?;
    let mut pruned = Vec::new();
    for lease in leases {
        if !Path::new(&lease.worktree_path).is_dir() {
            store.delete_worktree_lease(&lease.worktree_path)?;
            pruned.push(lease.worktree_path);
        }
    }
    Ok(pruned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_distinct_ports_reuses_same_worktree_and_reaps_orphans() {
        let store = QuelStore::open_in_memory().unwrap();
        let d1 = std::env::temp_dir().join(format!("quel-wt1-{}", uuid::Uuid::new_v4()));
        let d2 = std::env::temp_dir().join(format!("quel-wt2-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();

        let l1 = acquire_worktree_lease(&store, &d1, "@ui").unwrap();
        let l2 = acquire_worktree_lease(&store, &d2, "@api").unwrap();
        assert_ne!(l1.http_port, l2.http_port);
        assert_ne!(l1.compose_project_name, l2.compose_project_name);

        // Same worktree reuses its existing slot.
        let l1_again = acquire_worktree_lease(&store, &d1, "@ui").unwrap();
        assert_eq!(l1.http_port, l1_again.http_port);

        let env = worktree_lease_env(&l1);
        assert!(
            env.iter()
                .any(|(k, v)| *k == "PORT" && v == &l1.http_port.to_string())
        );

        // Deleting d2 on disk lets orphan reaper free its slot cleanly.
        let _ = std::fs::remove_dir_all(&d2);
        let pruned = reap_orphaned_worktree_leases(&store).unwrap();
        assert_eq!(pruned.len(), 1);
        assert_eq!(store.list_worktree_leases().unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&d1);
    }
}
