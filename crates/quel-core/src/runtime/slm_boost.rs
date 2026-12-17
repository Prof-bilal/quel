use crate::lessons::{Qlesson, lookup_error_recovery, match_lessons_for_query};

/// Heuristic detector for small / local / lightweight models that benefit most from
/// deterministic Plan-Execute-Verify scaffolding & `.qlesson` hierarchical memory injection.
pub fn is_small_model(runtime: &str, model: &str) -> bool {
    let r = runtime.to_lowercase();
    let m = model.to_lowercase();
    r.contains("ollama")
        || m.contains("7b")
        || m.contains("8b")
        || m.contains("14b")
        || m.contains("3b")
        || m.contains("1.5b")
        || m.contains("qwen")
        || m.contains("llama")
        || m.contains("gemma")
        || m.contains("phi")
        || m.contains("mini")
        || m.contains("haiku")
        || m.contains("flash-lite")
}

/// Apply the 4-layer Small-Model Frontier Scaffolding to a system prompt:
/// 1. First-Thought Prefix & Plan -> Tool -> Verify -> Answer structure
/// 2. Proactive `.qlesson` Workflow + Subtask playbook injection (AMD pattern)
/// 3. Optional reactive Error-Recovery injection when `last_error` is present
/// 4. Strict verification guardrail before claiming done
pub fn boost_prompt_for_model(
    runtime: &str,
    model: &str,
    base_system_prompt: &str,
    user_query: &str,
    lessons: &[Qlesson],
    last_error: Option<&str>,
) -> String {
    let mut out = base_system_prompt.to_string();

    // Inject top 2 relevant `.qlesson` playbooks (proactive Workflow + Subtask memory)
    let matched = match_lessons_for_query(lessons, user_query, 2);
    if !matched.is_empty() {
        out.push_str("\n\n=== AGENTTUBE .qlesson PLAYBOOKS (LEARNED FROM FRONTIER TEACHERS) ===\n");
        for l in matched {
            out.push_str(&format!(
                "- Lesson `{}` (teacher: {}, verified: {})\n  Principles: {}\n  Subtask Playbook:\n{}\n",
                l.title,
                l.teacher_model,
                l.verified_pass,
                l.workflow_principles.join(" | "),
                l.subtask_playbook
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("    {}. {s}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ));
        }
    }

    // Reactive Error-Recovery lookup
    if let Some(err_text) = last_error {
        let fixes = lookup_error_recovery(lessons, err_text);
        if !fixes.is_empty() {
            out.push_str("\n=== REACTIVE ERROR-RECOVERY RULES ===\n");
            for (pat, fix) in fixes {
                out.push_str(&format!("- When seeing `{pat}` -> Fix: {fix}\n"));
            }
        }
    }

    // Add deterministic Plan-Execute-Verify scaffold for small/local models
    if is_small_model(runtime, model) {
        out.push_str(
            "\n=== SMALL-MODEL FRONTIER SCAFFOLD (PLAN -> EXECUTE -> VERIFY) ===\n\
             1. [PLAN]: State a concise 2-4 step plan before editing or answering.\n\
             2. [EXECUTE]: Make the smallest exact change; use tools rather than guessing.\n\
             3. [VERIFY]: Cite a concrete check (test/compiler output) proving the result.\n\
             4. [ANSWER]: Give a crisp, direct summary with zero fluff.\n",
        );
    }

    out
}

/// Smart Escalation Router: if a small model fails verification twice, recommend escalating
/// to a frontier teacher model (e.g., Gemini 4 Neon / Claude Opus) and saving the fix as `.qlesson`.
pub fn should_escalate_to_frontier(
    runtime: &str,
    model: &str,
    failed_retries: usize,
) -> Option<String> {
    if is_small_model(runtime, model) && failed_retries >= 2 {
        Some(format!(
            "Small model `{model}` hit {failed_retries} failed verification retries. Escalate to a frontier teacher (e.g. gemini-4-neon / claude-opus-4-6) and press [g] in /lessons to distill the fix into a .qlesson!"
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::starter_lessons;

    #[test]
    fn small_model_gets_scaffold_and_qlesson_injection() {
        let lessons = starter_lessons();
        let boosted = boost_prompt_for_model(
            "ollama/native",
            "qwen2.5-coder:7b",
            "You are a Rust dev.",
            "Fix sqlite database is locked WAL error",
            &lessons,
            Some("database is locked"),
        );
        assert!(boosted.contains("SMALL-MODEL FRONTIER SCAFFOLD"));
        assert!(boosted.contains("AGENTTUBE .qlesson PLAYBOOKS"));
        assert!(boosted.contains("REACTIVE ERROR-RECOVERY RULES"));
    }

    #[test]
    fn escalates_after_two_failed_retries() {
        assert!(should_escalate_to_frontier("ollama", "qwen2.5-coder:7b", 1).is_none());
        assert!(should_escalate_to_frontier("ollama", "qwen2.5-coder:7b", 2).is_some());
        assert!(should_escalate_to_frontier("claude", "claude-opus-4-6", 3).is_none());
    }
}
