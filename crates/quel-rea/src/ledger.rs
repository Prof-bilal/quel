use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Certainty {
    Observed,
    Inferred,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimInput {
    pub project_id: String,
    pub snapshot_id: String,
    pub subject: String,
    pub certainty: Certainty,
    pub statement: String,
    pub evidence_ids: Vec<String>,
    pub unknown_reason: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error(
        "evidence-lock violation: Observed/Inferred claims require at least 1 Observed evidence ID"
    )]
    MissingEvidence,
    #[error("unknown-lock violation: Unknown claims require a non-empty unknown_reason")]
    MissingUnknownReason,
    #[error("database error: {0}")]
    Db(String),
}

impl ClaimInput {
    pub fn validate(&self) -> Result<(), LedgerError> {
        match self.certainty {
            Certainty::Observed | Certainty::Inferred => {
                if self.evidence_ids.is_empty() {
                    return Err(LedgerError::MissingEvidence);
                }
            }
            Certainty::Unknown => {
                let valid = self
                    .unknown_reason
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                if !valid {
                    return Err(LedgerError::MissingUnknownReason);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::ReaStore;

    #[test]
    fn rejects_inferred_without_evidence() {
        let store = ReaStore::open_in_memory().unwrap();
        store
            .create_project("p1", "quel", "local_path", ".")
            .unwrap();
        store.create_snapshot("s1", "p1", "v1").unwrap();

        let bad_inferred = ClaimInput {
            project_id: "p1".into(),
            snapshot_id: "s1".into(),
            subject: "cold wake latency".into(),
            certainty: Certainty::Inferred,
            statement: "Takes ~200ms".into(),
            evidence_ids: vec![], // EMPTY -> MUST REJECT
            unknown_reason: None,
        };
        assert!(matches!(
            store.record_claim(&bad_inferred),
            Err(LedgerError::MissingEvidence)
        ));

        let good_unknown = ClaimInput {
            project_id: "p1".into(),
            snapshot_id: "s1".into(),
            subject: "colab throughput".into(),
            certainty: Certainty::Unknown,
            statement: "Unmeasured".into(),
            evidence_ids: vec![],
            unknown_reason: Some("Pending live T4 benchmark run".into()),
        };
        assert!(store.record_claim(&good_unknown).is_ok());
    }
}
