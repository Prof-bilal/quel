use crate::models::{ApprovalItem, AskQuestionCard, Bot, BotRole, ChatMessage, KanbanTask};
use std::path::Path;

/// Lightweight, read-only project scan summary (strictly ignores `.env*` & private keys).
#[derive(Debug, Clone)]
pub struct ProjectScanSummary {
    pub project_name: String,
    pub root_path: String,
    pub detected_stack: Vec<String>,
    pub top_entries: Vec<String>,
    pub readme_excerpt: Option<String>,
    pub repospine_summary: Option<String>,
}

/// Perform a bounded, read-only scan of the bot's bound project directory (without opening
/// `.codeatlas/context.db` / RepoSpine, for fast cached per-turn prompt scoping).
pub fn scan_project_readonly_light(worktree: &str) -> ProjectScanSummary {
    scan_project_readonly_inner(worktree, false)
}

/// Perform a bounded, read-only scan of the bot's bound project directory (including public Rust functions).
pub fn scan_project_readonly(worktree: &str) -> ProjectScanSummary {
    scan_project_readonly_inner(worktree, true)
}

fn scan_project_readonly_inner(worktree: &str, include_outline: bool) -> ProjectScanSummary {
    let path = Path::new(worktree);
    let project_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "workspace".into());

    let mut top_entries = Vec::new();
    let mut detected_stack = Vec::new();
    let mut readme_excerpt = None;

    #[cfg(unix)]
    if let Ok(confined) = crate::abilities::source::ConfinedRoot::open(path)
        && let Ok(dir_fd) = confined.dup_dir()
        && let Ok(rd) = rustix::fs::Dir::read_from(&dir_fd)
    {
        for entry in rd.take(40).flatten() {
            let Ok(name_str) = entry.file_name().to_str() else {
                continue;
            };
            if name_str == "." || name_str == ".." {
                continue;
            }
            let Some(ft) = crate::abilities::source::entry_file_type_nofollow(
                confined.dir(),
                name_str,
                entry.file_type(),
            ) else {
                continue;
            };
            if !matches!(
                ft,
                rustix::fs::FileType::RegularFile | rustix::fs::FileType::Directory
            ) {
                continue;
            }
            let name = name_str.to_string();
            // Never inspect or surface secrets
            if crate::abilities::source::is_sensitive_name(&name) {
                continue;
            }
            if !name.starts_with('.') {
                top_entries.push(crate::context::redact_secrets(&name));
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
                && ft == rustix::fs::FileType::RegularFile
                && (name.eq_ignore_ascii_case("README.md") || name.eq_ignore_ascii_case("README"))
                && let Ok(bytes) = crate::abilities::source::read_file(confined.dir(), &name, 8192)
                && let Ok(raw) = String::from_utf8(bytes)
            {
                let excerpt = raw
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" · ");
                if !excerpt.is_empty() {
                    readme_excerpt = Some(
                        crate::context::redact_secrets(&excerpt)
                            .chars()
                            .take(160)
                            .collect(),
                    );
                }
            }
        }
    }
    #[cfg(not(unix))]
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.take(40).flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file() || t.is_dir()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if lower.starts_with(".env")
                || lower.ends_with(".pem")
                || lower.ends_with(".key")
                || lower.starts_with("id_rsa")
                || lower.starts_with("id_ed25519")
                || lower == ".ssh"
            {
                continue;
            }
            if !name.starts_with('.') {
                top_entries.push(crate::context::redact_secrets(&name));
            }
            match name.as_str() {
                "Cargo.toml" => detected_stack.push("Rust".into()),
                "package.json" => detected_stack.push("Node/JS".into()),
                "pyproject.toml" | "requirements.txt" => detected_stack.push("Python".into()),
                "go.mod" => detected_stack.push("Go".into()),
                "PHASES.md" => detected_stack.push("Quel Roadmap".into()),
                _ => {}
            }
        }
    }
    top_entries.sort();
    top_entries.truncate(8);
    detected_stack.sort();
    detected_stack.dedup();

    let repospine_summary = include_outline
        .then(|| crate::abilities::preflight::public_outline(path))
        .flatten();

    ProjectScanSummary {
        project_name: crate::context::redact_secrets(&project_name),
        root_path: worktree.to_string(),
        detected_stack,
        top_entries,
        readme_excerpt,
        repospine_summary,
    }
}

/// Build a real first-turn kickoff prompt for a newly spawned bot in strict read-only / draft-only mode.
pub fn build_kickoff_prompt(
    bot: &Bot,
    scan: &ProjectScanSummary,
    siblings: &[Bot],
    board_tasks: &[KanbanTask],
) -> String {
    let stack = if scan.detected_stack.is_empty() {
        "general workspace".to_string()
    } else {
        scan.detected_stack.join(" + ")
    };
    let entries = if scan.top_entries.is_empty() {
        "(empty directory)".to_string()
    } else {
        scan.top_entries.join(", ")
    };
    let readme = scan
        .readme_excerpt
        .as_deref()
        .unwrap_or("(no README excerpt detected)");
    let spine = scan
        .repospine_summary
        .as_deref()
        .unwrap_or("(no public functions detected)");
    let sibling_list: Vec<String> = siblings
        .iter()
        .filter(|b| b.handle != bot.handle)
        .map(|b| format!("{} ({})", b.handle, b.role.label()))
        .collect();
    let tasks_preview: Vec<String> = board_tasks
        .iter()
        .take(6)
        .map(|t| {
            format!(
                "- [{}] {} (owner: {}, lane: {:?})",
                t.id, t.title, t.owner, t.lane
            )
        })
        .collect();

    let first_deliverable = match bot.role {
        BotRole::GrowthBot => {
            "Deliver a concise positioning brief for this project PLUS 3 concrete visual/video concepts tailored to its real features."
        }
        BotRole::CodingBuilder => {
            "Deliver a concise architecture overview of this project PLUS the top 3 concrete technical risks or issues to address first."
        }
        BotRole::ResearchRea => {
            "Deliver the key research questions for this project PLUS a structured source & evidence plan (marking what is Observed vs Unknown)."
        }
        BotRole::Reviewer => {
            "Deliver a focused security, correctness, and boundary audit checklist PLUS the top 3 high-risk areas to inspect first."
        }
        BotRole::OpsEngineer => {
            "Deliver a read-only infrastructure & deployment audit PLUS a dry-run operational plan with rollback steps."
        }
        BotRole::Custom => {
            "Deliver your first concrete, role-aligned work brief and prioritized action plan grounded strictly in this project."
        }
    };

    format!(
        "=== AUTO-KICKOFF ONBOARDING TURN (READ-ONLY / DRAFT-ONLY) ===\n\
         You were just spawned as {} ({}) with role: {}.\n\
         STRICT MODE: Read-only / draft-only kickoff. Do NOT write source files, mutate git state, or execute external publishing/shell actions before user confirmation.\n\n\
         1. Your Charter / System Instructions:\n{}\n\n\
         2. Read-Only Project Scan:\n\
         - Project: {}\n\
         - Stack: {stack}\n\
         - Top Entries: {entries}\n\
         - README Excerpt: {readme}\n\
         - Public Rust functions: {spine}\n\
         - Sibling Bots: {}\n\
         - Org Board Tasks:\n{}\n\n\
         3. Required First Kickoff Output:\n\
         a) Read your instructions and the project scan above.\n\
         b) {first_deliverable}\n\
         c) End with 2-3 concise clarifying questions or next-step options formatted as a numbered list:\n\
            1. <option or question 1>\n\
            2. <option or question 2>\n\
            3. <option or question 3>",
        bot.name,
        bot.handle,
        bot.role.label(),
        bot.instructions,
        scan.project_name,
        if sibling_list.is_empty() {
            "none".into()
        } else {
            sibling_list.join(", ")
        },
        if tasks_preview.is_empty() {
            "- (none yet)".into()
        } else {
            tasks_preview.join("\n")
        },
    )
}

/// Extract the last numbered option list (2-4 options) from a bot reply into an interactive
/// `AskQuestionCard`, tolerating up to 4 trailing conversational lines (e.g. "Let me know!").
pub fn parse_ask_card_from_reply(bot_handle: &str, text: &str) -> Option<AskQuestionCard> {
    let mut options = Vec::new();
    let mut trailing_non_option_lines = 0usize;
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !options.is_empty() {
                break;
            }
            continue;
        }
        // Handle plain (`1. `, `1) `) and bold-prefixed (`**1.** `, `**1)** `) numbered options.
        let unbold = trimmed.trim_start_matches('*');
        let extracted = unbold
            .strip_prefix("1. ")
            .or_else(|| unbold.strip_prefix("2. "))
            .or_else(|| unbold.strip_prefix("3. "))
            .or_else(|| unbold.strip_prefix("4. "))
            .or_else(|| unbold.strip_prefix("1) "))
            .or_else(|| unbold.strip_prefix("2) "))
            .or_else(|| unbold.strip_prefix("3) "))
            .or_else(|| unbold.strip_prefix("4) "))
            .or_else(|| unbold.strip_prefix("1.** "))
            .or_else(|| unbold.strip_prefix("2.** "))
            .or_else(|| unbold.strip_prefix("3.** "))
            .or_else(|| unbold.strip_prefix("4.** "));
        if let Some(opt) = extracted {
            let clean = opt.trim().trim_matches('*').trim().to_string();
            if !clean.is_empty() {
                options.push(clean);
            }
        } else if !options.is_empty() {
            break;
        } else {
            trailing_non_option_lines += 1;
            if trailing_non_option_lines > 4 {
                break;
            }
        }
    }
    options.reverse();
    if options.len() >= 2 {
        options.truncate(4);
        let keys_hint = (1..=options.len())
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" / ");
        return Some(AskQuestionCard {
            id: format!("ask-{}", bot_handle.trim_start_matches('@')),
            prompt: format!("Choose a response for {bot_handle} (focus chat & press {keys_hint}):"),
            options,
            selected: 0,
            answered: None,
        });
    }
    None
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

    let files_str = if scan.top_entries.is_empty() {
        "empty folder".to_string()
    } else {
        scan.top_entries.join(", ")
    };
    let readme_line = scan
        .readme_excerpt
        .as_deref()
        .map(|r| format!("\n• README: *{r}*"))
        .unwrap_or_default();

    let body = format!(
        "Hey! I'm **{} ({})** — your **{}**.\n\
         I read my instructions and scanned **`{}`** [{stack_str}].\n\n\
         **Project Scan & Charter:**\n\
         • Role Charter: {charter_preview}\n\
         • Detected Files: `{files_str}`{readme_line}\n\
         • Active Org Board items visible: {open_tasks}\n\
         • {team_note}\n\n\
         Press **`1`**, **`2`**, or **`3`** to launch your first task immediately (or type below):",
        bot.name,
        bot.handle,
        bot.role.label(),
        scan.project_name,
    );

    let thinking = format!(
        "Read charter ({} chars) · Static inspection ({} entries: {files_str}, stack: {stack_str}) · Siblings: {} · No project code executed.",
        bot.instructions.len(),
        scan.top_entries.len(),
        siblings.len()
    );

    let role_options = match bot.role {
        BotRole::CodingBuilder => vec![
            format!(
                "Audit `{}` ({stack_str}) architecture, find top bugs & propose fixes",
                scan.project_name
            ),
            format!(
                "Run tests/build in `{}` and fix any failing checks",
                scan.project_name
            ),
            format!(
                "Inspect `{}` roadmap/README and build the highest-impact feature",
                scan.project_name
            ),
        ],
        BotRole::GrowthBot => vec![
            format!(
                "Scan `{}` README & features to craft launch positioning + X/LinkedIn hooks",
                scan.project_name
            ),
            format!(
                "Plan a 4-scene launch demo video storyboard for `{}`",
                scan.project_name
            ),
            format!(
                "Audit `{}` landing page/docs copy and propose 3 high-converting rewrites",
                scan.project_name
            ),
        ],
        BotRole::ResearchRea => vec![
            format!(
                "Deep-scan `{}` codebase & dependencies and write an architecture brief",
                scan.project_name
            ),
            format!(
                "Research top competitors & differentiators for `{}`",
                scan.project_name
            ),
            format!(
                "Identify performance, security, or UX gaps in `{}`",
                scan.project_name
            ),
        ],
        BotRole::Reviewer => vec![
            format!(
                "Review `{}` recent diffs, error handling, and security boundaries",
                scan.project_name
            ),
            format!(
                "Check `{}` test coverage and flag risky untested code paths",
                scan.project_name
            ),
            format!(
                "Audit `{}` performance hotspots & dead code cleanup opportunities",
                scan.project_name
            ),
        ],
        BotRole::OpsEngineer => vec![
            format!(
                "Run a read-only deployment & systemd/Docker health audit for `{}`",
                scan.project_name
            ),
            format!(
                "Draft a dry-run VPS deployment + rollback checklist for `{}`",
                scan.project_name
            ),
            "Inspect remote Quel Box Warden status and open ports".into(),
        ],
        BotRole::Custom => vec![
            format!(
                "Scan `{}` completely and propose a prioritized first-week action plan for my role",
                scan.project_name
            ),
            format!(
                "Start executing the highest-value task for `{}` based on my charter",
                scan.project_name
            ),
            format!(
                "Align on goals for `{}` & ask 3 sharp clarifying questions first",
                scan.project_name
            ),
        ],
    };

    let ask_card = AskQuestionCard {
        id: format!("onboard-{}", bot.handle.trim_start_matches('@')),
        prompt: format!(
            "Pick a first task for {} on `{}` (press 1 / 2 / 3 to run):",
            bot.handle, scan.project_name
        ),
        options: role_options,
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
        tool_calls: Vec::new(),
        duration_ms: None,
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
            provider: "gemini".into(),
            model: "gemini-2.5-pro".into(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own sales, positioning, and all project decisions.".into(),
            powers: BotPowers::default(),
            avatar: "◈".into(),
        };
        let cto = Bot {
            name: "CTO".into(),
            handle: "@cto".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Hot,
            runtime: "claude".into(),
            provider: "claude".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "high".into(),
            worktree: ".".into(),
            rss_mib: 0.0,
            status_text: "Ready".into(),
            instructions: "Own engineering architecture.".into(),
            powers: BotPowers::default(),
            avatar: "◈".into(),
        };
        let msg = build_proactive_first_message(&ceo, &[ceo.clone(), cto], &[]);
        assert_eq!(msg.handle, "@ceo");
        assert!(msg.body.contains("Own sales, positioning"));
        assert!(msg.body.contains("@cto"));
        assert!(msg.ask_card.is_some());
    }

    #[test]
    fn parse_ask_card_tolerates_trailing_text_and_bold_numbers() {
        let reply = "Which framework should we use?\n\
                     **1.** Next.js App Router\n\
                     **2.** Astro static site\n\
                     **3.** Plain HTML + Tailwind\n\n\
                     Let me know which option you prefer!";
        let card = parse_ask_card_from_reply("@builder", reply).expect("must extract card");
        assert_eq!(card.options.len(), 3);
        assert_eq!(card.options[0], "Next.js App Router");
        assert_eq!(card.options[2], "Plain HTML + Tailwind");
    }
}
