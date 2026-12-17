use crate::store::ReaNodeRow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuralDiff {
    pub node_key: String,
    pub kind: DiffKind,
    pub base_artifact_id: Option<String>,
    pub head_artifact_id: Option<String>,
}

/// O(N) structural `v1 -> v2` diff keyed on canonical `node_key` + `signature_hash`.
pub fn compute_v1_v2_diff(v1: &[ReaNodeRow], v2: &[ReaNodeRow]) -> Vec<StructuralDiff> {
    let map1: HashMap<&str, &ReaNodeRow> = v1.iter().map(|n| (n.node_key.as_str(), n)).collect();
    let map2: HashMap<&str, &ReaNodeRow> = v2.iter().map(|n| (n.node_key.as_str(), n)).collect();
    let mut diffs = Vec::new();

    for (k, n2) in &map2 {
        match map1.get(k) {
            None => diffs.push(StructuralDiff {
                node_key: (*k).to_string(),
                kind: DiffKind::Added,
                base_artifact_id: None,
                head_artifact_id: Some(n2.artifact_id.clone()),
            }),
            Some(n1) if n1.signature_hash != n2.signature_hash => diffs.push(StructuralDiff {
                node_key: (*k).to_string(),
                kind: DiffKind::Changed,
                base_artifact_id: Some(n1.artifact_id.clone()),
                head_artifact_id: Some(n2.artifact_id.clone()),
            }),
            _ => {}
        }
    }

    for (k, n1) in &map1 {
        if !map2.contains_key(k) {
            diffs.push(StructuralDiff {
                node_key: (*k).to_string(),
                kind: DiffKind::Removed,
                base_artifact_id: Some(n1.artifact_id.clone()),
                head_artifact_id: None,
            });
        }
    }

    diffs.sort_by(|a, b| a.node_key.cmp(&b.node_key));
    diffs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::ReaStore;

    #[test]
    fn computes_v1_v2_structural_diff() {
        let store = ReaStore::open_in_memory().unwrap();
        store
            .create_project("p1", "quel", "local_path", ".")
            .unwrap();
        store.create_snapshot("s1", "p1", "v1").unwrap();
        store.create_snapshot("s2", "p1", "v2").unwrap();
        store
            .insert_artifact("a1", "s1", "ast", "src/a.rs:1", b"v1")
            .unwrap();
        store
            .insert_artifact("a2", "s2", "ast", "src/a.rs:1", b"v2")
            .unwrap();

        store
            .insert_node(
                "s1",
                "route:POST /chat",
                "route",
                "chat",
                r#"{"auth":false}"#,
                "a1",
            )
            .unwrap();
        store
            .insert_node("s1", "route:GET /legacy", "route", "legacy", r#"{}"#, "a1")
            .unwrap();

        store
            .insert_node(
                "s2",
                "route:POST /chat",
                "route",
                "chat",
                r#"{"auth":true}"#,
                "a2",
            )
            .unwrap();
        store
            .insert_node(
                "s2",
                "route:POST /approve",
                "route",
                "approve",
                r#"{}"#,
                "a2",
            )
            .unwrap();

        let diffs = compute_v1_v2_diff(
            &store.list_nodes("s1").unwrap(),
            &store.list_nodes("s2").unwrap(),
        );
        assert_eq!(diffs.len(), 3);
        assert!(
            diffs
                .iter()
                .any(|d| d.node_key == "route:POST /chat" && d.kind == DiffKind::Changed)
        );
        assert!(
            diffs
                .iter()
                .any(|d| d.node_key == "route:POST /approve" && d.kind == DiffKind::Added)
        );
        assert!(
            diffs
                .iter()
                .any(|d| d.node_key == "route:GET /legacy" && d.kind == DiffKind::Removed)
        );
    }
}
