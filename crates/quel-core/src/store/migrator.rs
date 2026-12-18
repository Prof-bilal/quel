use crate::models::{Bot, BotPowers, BotRole, PoolState};
use crate::store::QuelStore;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub skipped_already_imported: bool,
    pub bots_imported: usize,
    pub backup_path: Option<String>,
}

/// Idempotent importer for legacy `ui-v1.json`.
/// - Backs up original bytes before parsing.
/// - Computes SHA-256 fingerprint so importing twice produces identical DB state.
/// - Never interprets legacy emails, plugin booleans, or sample approvals as authorization.
pub fn import_ui_v1_json(store: &QuelStore, path: &Path) -> Result<ImportReport> {
    let raw_bytes = std::fs::read(path)?;
    let hash = format!("{:x}", Sha256::digest(&raw_bytes));
    let src_key = path.to_string_lossy().to_string();

    let already = store.with_conn(|conn| {
        let mut stmt =
            conn.prepare("SELECT sha256 FROM import_fingerprints WHERE source_path = ?1")?;
        let existing: Option<String> = stmt.query_row(params![&src_key], |r| r.get(0)).ok();
        Ok(existing.as_deref() == Some(hash.as_str()))
    })?;

    if already {
        return Ok(ImportReport {
            skipped_already_imported: true,
            bots_imported: 0,
            backup_path: None,
        });
    }

    // Backup original raw file untouched before touching DB
    let backup = path.with_extension("json.bak");
    if !backup.exists() {
        let _ = std::fs::write(&backup, &raw_bytes);
    }

    let doc: Value = serde_json::from_slice(&raw_bytes)?;
    let now = Utc::now().timestamp();

    let imported = store.with_conn(|conn| {
        let tx = conn.transaction()?;
        let mut count = 0usize;
        if let Some(agents) = doc.get("agents").and_then(|v| v.as_array()) {
            for agent in agents {
                let name = agent
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ImportedBot")
                    .to_string();
                let raw_handle = name.to_lowercase().replace(' ', "-");
                let handle = format!("@{raw_handle}");
                let instructions = agent
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Imported legacy bot (external actions disabled by default).")
                    .to_string();

                // Security invariant: never inherit legacy plugin booleans as active permissions
                let bot = Bot {
                    name,
                    handle,
                    role: BotRole::Custom,
                    pool: PoolState::Cold,
                    runtime: "ollama/native".into(),
                    provider: "ollama/native".into(),
                    model: "qwen2.5-coder".into(),
                    effort: "high".into(),
                    worktree: ".".into(),
                    rss_mib: 0.0,
                    status_text: "Imported from ui-v1.json".into(),
                    instructions,
                    powers: BotPowers {
                        edit_worktree: false,
                        run_shell: false,
                        shared_mcp: false,
                        ..BotPowers::default()
                    },
                    avatar: BotRole::Custom.default_avatar().into(),
                };
                QuelStore::save_bot_on_conn(&tx, &bot, "# Imported legacy bot — deny by default")?;
                count += 1;
            }
        }
        tx.execute(
            "INSERT INTO import_fingerprints (source_path, sha256, imported_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(source_path) DO UPDATE SET sha256 = excluded.sha256, imported_at = excluded.imported_at",
            params![src_key, hash, now],
        )?;
        tx.commit()?;
        Ok(count)
    })?;

    Ok(ImportReport {
        skipped_already_imported: false,
        bots_imported: imported,
        backup_path: Some(backup.to_string_lossy().to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_import_is_idempotent_and_preserves_counts() {
        let store = QuelStore::open_in_memory().unwrap();
        let tmp = std::env::temp_dir().join(format!("quel-ui-v1-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(
            &tmp,
            r#"{"email":"legacy@example.com","agents":[{"name":"Scout","prompt":"Research helper"}]}"#,
        )
        .unwrap();

        let r1 = import_ui_v1_json(&store, &tmp).unwrap();
        assert!(!r1.skipped_already_imported);
        assert_eq!(r1.bots_imported, 1);

        let r2 = import_ui_v1_json(&store, &tmp).unwrap();
        assert!(r2.skipped_already_imported);
        assert_eq!(store.list_bots().unwrap().len(), 1);

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(tmp.with_extension("json.bak"));
    }
}
