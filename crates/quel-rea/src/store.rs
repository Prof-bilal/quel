use crate::ledger::{Certainty, ClaimInput, LedgerError};
use anyhow::Result;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use uuid::Uuid;

const REA_INIT_SQL: &str = include_str!("../migrations/0001_rea.sql");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReaNodeRow {
    pub node_key: String,
    pub kind: String,
    pub label: String,
    pub attrs_json: String,
    pub signature_hash: String,
    pub artifact_id: String,
}

pub struct ReaStore {
    conn: Connection,
}

impl ReaStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(REA_INIT_SQL)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(REA_INIT_SQL)?;
        Ok(Self { conn })
    }

    pub fn create_project(&self, id: &str, name: &str, kind: &str, locator: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO rea_projects (id, name, target_kind, target_locator, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, name, kind, locator, now],
        )?;
        Ok(())
    }

    pub fn create_snapshot(&self, id: &str, project_id: &str, version_label: &str) -> Result<()> {
        let now = Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO rea_snapshots (id, project_id, version_label, capture_mode, warden_policy, captured_at)
             VALUES (?1, ?2, ?3, 'warden_fs_ro', '{}', ?4)",
            params![id, project_id, version_label, now],
        )?;
        Ok(())
    }

    pub fn insert_artifact(
        &self,
        id: &str,
        snapshot_id: &str,
        kind: &str,
        locator: &str,
        raw_bytes: &[u8],
    ) -> Result<()> {
        let sha = format!("{:x}", Sha256::digest(raw_bytes));
        self.conn.execute(
            "INSERT INTO rea_artifacts (id, snapshot_id, kind, sha256, file_path, locator, byte_len)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, snapshot_id, kind, sha, format!("blobs/{sha}"), locator, raw_bytes.len() as i64],
        )?;
        Ok(())
    }

    pub fn insert_node(
        &self,
        snapshot_id: &str,
        node_key: &str,
        kind: &str,
        label: &str,
        attrs_json: &str,
        artifact_id: &str,
    ) -> Result<()> {
        let sig = format!("{:x}", Sha256::digest(attrs_json.as_bytes()));
        let id = Uuid::now_v7().to_string();
        self.conn.execute(
            "INSERT INTO rea_nodes (id, snapshot_id, node_key, kind, label, attrs_json, signature_hash, artifact_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, snapshot_id, node_key, kind, label, attrs_json, sig, artifact_id],
        )?;
        Ok(())
    }

    pub fn list_nodes(&self, snapshot_id: &str) -> Result<Vec<ReaNodeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT node_key, kind, label, attrs_json, signature_hash, artifact_id
             FROM rea_nodes WHERE snapshot_id = ?1 ORDER BY node_key ASC",
        )?;
        let rows = stmt.query_map(params![snapshot_id], |r| {
            Ok(ReaNodeRow {
                node_key: r.get(0)?,
                kind: r.get(1)?,
                label: r.get(2)?,
                attrs_json: r.get(3)?,
                signature_hash: r.get(4)?,
                artifact_id: r.get(5)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Evidence-locked claim insertion:
    /// Rejects `Observed` or `Inferred` claims with empty evidence IDs, and rejects `Unknown`
    /// claims without a non-empty `unknown_reason` (enforced in BOTH Rust and SQL CHECK).
    pub fn record_claim(&self, claim: &ClaimInput) -> std::result::Result<String, LedgerError> {
        claim.validate()?;
        let id = Uuid::now_v7().to_string();
        let evidence_json = serde_json::to_string(&claim.evidence_ids)
            .map_err(|e| LedgerError::Db(e.to_string()))?;
        let now = Utc::now().timestamp();
        let cert_str = match claim.certainty {
            Certainty::Observed => "Observed",
            Certainty::Inferred => "Inferred",
            Certainty::Unknown => "Unknown",
        };
        self.conn
            .execute(
                "INSERT INTO rea_claims (id, project_id, snapshot_id, subject, certainty, statement, evidence_ids_json, unknown_reason, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id,
                    claim.project_id,
                    claim.snapshot_id,
                    claim.subject,
                    cert_str,
                    claim.statement,
                    evidence_json,
                    claim.unknown_reason,
                    now
                ],
            )
            .map_err(|e| LedgerError::Db(e.to_string()))?;
        Ok(id)
    }
}
