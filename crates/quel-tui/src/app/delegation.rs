use super::*;

impl App {
    pub(super) fn post_delegation_completion_card(
        &mut self,
        origin: &DelegationOrigin,
        full_text: &str,
        tool_calls: &[ToolCallRecord],
        duration_ms: u64,
    ) {
        let secs = (duration_ms as f64) / 1000.0;
        let done_badge = format!("✓ Completed in {secs:.1}s");

        // 1. Update original Delegation Handoff Card status in caller thread (`⠋ Working...` -> `✓ Completed in Xs`)
        let update_handoff = |msgs: &mut Vec<ChatMessage>| {
            for m in msgs.iter_mut().rev() {
                if m.body.contains(&origin.delegation_id) && m.body.contains("⠋ Working...") {
                    m.body = m.body.replace("⠋ Working...", &done_badge);
                    break;
                }
            }
        };
        if origin.from_thread_id == "team" {
            update_handoff(&mut self.state.team_messages);
        } else {
            if let Some(cache) = self.thread_messages_cache.get_mut(&origin.from_thread_id) {
                update_handoff(cache);
            }
            if self.thread_matches_active_direct(&origin.from_thread_id) {
                update_handoff(&mut self.state.direct_messages);
            }
        }

        // 2. Post concise Completion Summary Card back into caller thread
        let (summary, artifacts) = extract_completion_summary(full_text, tool_calls);
        let mut card_body = format!(
            "✓ **{} completed task for {}** (`{}`) · {secs:.1}s\n\n{summary}",
            origin.to_handle, origin.from_handle, origin.delegation_id
        );
        if !artifacts.is_empty() {
            card_body.push_str("\n\n**Artifacts:**\n");
            for a in &artifacts {
                card_body.push_str(&format!("- `{a}`\n"));
            }
        }
        card_body.push_str(&format!(
            "\nPress **`[g]`** to open {}'s full thread.",
            origin.to_handle
        ));

        let summary_card = ChatMessage {
            sender: format!("{} (Summary)", origin.to_handle),
            handle: origin.to_handle.clone(),
            timestamp: "now".into(),
            body: card_body,
            thinking: None,
            thinking_expanded: false,
            tool_calls: Vec::new(),
            duration_ms: Some(duration_ms),
            ask_card: None,
            is_user: false,
        };
        self.last_delegation_target = Some(origin.to_handle.clone());
        self.push_message_to_thread(&origin.from_thread_id, summary_card);
    }
}
