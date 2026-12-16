use crate::models::{ApprovalItem, AskQuestionCard, Bot, ChatMessage, KanbanTask};
use std::path::Path;

/// Lightweight, read-only project scan summary (strictly ignores `.env*` & private keys).
#[derive(Debug, Clone)]
pub struct ProjectScanSummary {
    pub project_name: String,
    pub root_path: String,
    pub detected_stack: Vec<String>,
    pub top_entries: Vec<String>,
    pub readme_excerpt: Option<String>,
}

/// Perform a bounded, read-only scan of the bot's bound project directory.
pub fn scan_project_readonly(worktree: &str) -> ProjectScanSummary {
    let path = Path::new(worktree);
    let project_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "workspace".into());

    let mut top_entries = Vec::new();
    let mut detected_stack = Vec::new();
    let mut readme_excerpt = None;

    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten().take(40) {
            let name = entry.file_name().to_string_lossy().to_string();
            // Never inspect or surface secrets
            if name.starts_with(".env") || name.ends_with(".pem") || name.ends_with(".key") {
                continue;
            }
            if !name.starts_with('.') {
                top_entries.push(name.clone());
            }
            match name.as_str() {
                "Cargo.toml" => detected_stack.push("Rust".into()),
                "package.json" => detected_stack.push("Node/JS".into()),
                "pyproject.toml" | "requirements.txt" => detected_stack.push("Python".into()),
                "go.mod" => detected_stack.push("Go".into()),
                "PHASES.md" => detected_stack.push("Quel Roadmap".into()),
                _ => {}
            }
            if readme_excerpt.is_none()
                && (name.eq_ignore_ascii_case("README.md") || name.eq_ignore_ascii_case("README"))
            {
                if let Ok(raw) = std::fs::read_to_string(entry.path()) {
                    let excerpt = raw
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if !excerpt.is_empty() {
                        readme_excerpt = Some(excerpt.chars().take(160).collect());
                    }
                }
            }
        }
    }
    top_entries.sort();
    top_entries.truncate(8);
    detected_stack.sort();
    detected_stack.dedup();

    ProjectScanSummary {
        project_name,
        root_path: worktree.to_string(),
        detected_stack,
        top_entries,
        readme_excerpt,
    }
}

/// Generate a proactive, self-initiated first message when a bot is spawned.
/// Reads its charter (`instructions`), project scan, sibling bots, and active board tasks,
/// then introduces itself with an interactive Ask-Question card.
pub fn build_proactive_first_message(
    bot: &Bot,
    sibling_bots: &[Bot],
    board_tasks: &[KanbanTask],
) -> ChatMessage {
    let scan = scan_project_readonly(&bot.worktree);
    let stack_str = if scan.detected_stack.is_empty() {
        "general workspace".to_string()
    } else {
        scan.detected_stack.join(" + ")
    };

    let siblings: Vec<String> = sibling_bots
        .iter()
        .filter(|b| b.handle != bot.handle)
        .map(|b| b.handle.clone())
        .collect();
    let team_note = if siblings.is_empty() {
        "I am your first active specialist on this workspace.".to_string()
    } else {
        format!(
            "I can delegate directly to {} via `@handle` whenever needed.",
            siblings.join(", ")
        )
    };

    let open_tasks = board_tasks.len();
    let charter_preview: String = bot
        .instructions
        .lines()
        .next()
        .unwrap_or("Follow your workspace instructions.")
        .chars()
        .take(180)
        .collect();

    let body = format!(
        "Hey! I'm **{} ({})** — your **{}**.\n\
         I read my charter and scanned `{}` ({stack_str}).\n\n\
         **What I own for you:**\n\
         • {charter_preview}\n\
         • Active Org Board items visible: {open_tasks}\n\
         • {team_note}\n\n\
         Ask me *\"what are you working on for me?\"* anytime, or pick a quick kickoff below:",
        bot.name,
        bot.handle,
        bot.role.label(),
        scan.project_name,
    );

    let thinking = format!(
        "Read charter ({} chars) · Scanned {} ({} top entries, stack: {stack_str}) · Siblings: {} · Ready inside Warden sandbox.",
        bot.instructions.len(),
        scan.root_path,
        scan.top_entries.len(),
        siblings.len()
    );

    let ask_card = AskQuestionCard {
        id: format!("onboard-{}", bot.handle.trim_start_matches('@')),
        prompt: format!("How should {} kick off first?", bot.handle),
        options: vec![
            "Audit the repo & propose a prioritized action plan".into(),
            "Start executing top open tasks on /board".into(),
            "Align on goals & ask me 3 clarifying questions first".into(),
        ],
        selected: 0,
        answered: None,
    };

    ChatMessage {
        sender: bot.name.clone(),
        handle: bot.handle.clone(),
        timestamp: "just now".into(),
        body,
        thinking: Some(thinking),
        thinking_expanded: false,
        ask_card: Some(ask_card),
        is_user: false,
    }
}

/// Build grounded charter + live workspace status context injected into the bot's system prompt
/// so questions like "what are you working on for me?" always answer from ground truth.
pub fn build_charter_status_context(
    bot: &Bot,
    sibling_bots: &[Bot],
    board_tasks: &[KanbanTask],
    approvals: &[ApprovalItem],
) -> String {
    let my_tasks: Vec<String> = board_tasks
        .iter()
        .filter(|t| t.owner == bot.handle)
        .map(|t| format!("- [{}] {} ({:?})", t.id, t.title, t.lane))
        .collect();

    let my_approvals: Vec<String> = approvals
        .iter()
        .filter(|a| a.bot_handle == bot.handle)
        .map(|a| format!("- [{}] {}", a.id, a.title))
        .collect();

    let siblings: Vec<String> = sibling_bots
        .iter()
        .filter(|b| b.handle != bot.handle)
        .map(|b| format!("{} ({})", b.handle, b.role.label()))
        .collect();

    format!(
        "=== BOT CHARTER ===\n\
         Identity: {} ({}) · Role: {}\n\
         Project Worktree: {}\n\
         Instructions: {}\n\
         Active Tasks Assigned to You:\n{}\n\
         Pending Approvals:\n{}\n\
         Available Sibling Bots for @delegation: {}\n\
         When asked 'what are you working on for me?', answer strictly from your charter, assigned tasks, and workspace state above.",
        bot.name,
        bot.handle,
        bot.role.label(),
        bot.worktree,
        bot.instructions,
        if my_tasks.is_empty() {
            "- (none assigned yet — propose next steps from your charter)".into()
        } else {
            my_tasks.join("\n")
        },
        if my_approvals.is_empty() {
            "- (none)".into()
        } else {
            my_approvals.join("\n")
        },
        if siblings.is_empty() {
            "none".into()
        } else {
            siblings.join(", ")
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BotPowers, BotRole, PoolState};

    #[test]
    fn proactive_first_message_reads_charter_and_includes_ask_card() {
        let ceo = Bot {
            name: "CEO".into(),
            handle: "@ceo".into(),
            role: BotRole::Custom,
            pool: PoolState::Hot,
            runtime: "gemini".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own sales, positioning, and all project decisions.".into(),
            powers: BotPowers::default(),
        };
        let cto = Bot {
            name: "CTO".into(),
            handle: "@cto".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Hot,
            runtime: "claude".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own engineering architecture.".into(),
            powers: BotPowers::default(),
        };
        let msg = build_proactive_first_message(&ceo, &[ceo.clone(), cto], &[]);
        assert_eq!(msg.handle, "@ceo");
        assert!(msg.body.contains("Own sales, positioning"));
        assert!(msg.body.contains("@cto"));
        assert!(msg.ask_card.is_some());
    }
}
