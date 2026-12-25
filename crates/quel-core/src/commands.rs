#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub args_hint: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub destructive: bool,
}

pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/create-bot",
        aliases: &["/new", "/bot"],
        args_hint: "[@handle]",
        description: "Launch interactive 6-step AI-guided bot creation wizard",
        category: "Bots",
        destructive: false,
    },
    SlashCommand {
        name: "/spawn",
        aliases: &[],
        args_hint: "<role> <task>",
        description: "Auto-create a specialist bot for <role> and run <task> in the active thread",
        category: "Bots",
        destructive: false,
    },
    SlashCommand {
        name: "/delete-bot",
        aliases: &["/delete", "/rm", "/remove-bot"],
        args_hint: "<@handle>",
        description: "Delete a bot and its direct chat history from quel.db",
        category: "Bots",
        destructive: true,
    },
    SlashCommand {
        name: "/clear",
        aliases: &[],
        args_hint: "",
        description: "Clear messages in the active chat thread",
        category: "Chat",
        destructive: true,
    },
    SlashCommand {
        name: "/reset",
        aliases: &[],
        args_hint: "",
        description: "Reset the active session and clear its messages",
        category: "Chat",
        destructive: true,
    },
    SlashCommand {
        name: "/chat",
        aliases: &["/dm"],
        args_hint: "[@handle]",
        description: "Open direct 1-on-1 bot chat with Thinking & Ask-Question cards",
        category: "Chat",
        destructive: false,
    },
    SlashCommand {
        name: "/thread",
        aliases: &["/threads"],
        args_hint: "<new|list|switch|rename> [arg]",
        description: "Branch, list, switch, or rename independent workspace chat threads",
        category: "Chat",
        destructive: false,
    },
    SlashCommand {
        name: "/team",
        aliases: &["/room"],
        args_hint: "",
        description: "Open Team Chat with live diff preview & unified approval bar",
        category: "Chat",
        destructive: false,
    },
    SlashCommand {
        name: "/approve",
        aliases: &["/diff"],
        args_hint: "[id]",
        description: "Inspect diffs, shell commands & Warden sandbox policies",
        category: "Review",
        destructive: false,
    },
    SlashCommand {
        name: "/pty",
        aliases: &["/term"],
        args_hint: "[@handle]",
        description: "Toggle or inspect live embedded agent PTY terminal pane",
        category: "Runtime",
        destructive: false,
    },
    SlashCommand {
        name: "/board",
        aliases: &["/kanban"],
        args_hint: "",
        description: "Kanban Org Board with active WIP leases and task lanes",
        category: "Work",
        destructive: false,
    },
    SlashCommand {
        name: "/vault",
        aliases: &["/docs"],
        args_hint: "",
        description: "Docs Vault & RepoSpine semantic index status",
        category: "Work",
        destructive: false,
    },
    SlashCommand {
        name: "/plugins",
        aliases: &["/mcp"],
        args_hint: "",
        description: "Manage shared MCP servers (quel-mcp-mux + rmcp)",
        category: "Tools",
        destructive: false,
    },
    SlashCommand {
        name: "/skills",
        aliases: &[],
        args_hint: "",
        description: "Browse & multi-select aisskills progressive-disclosure packs",
        category: "Tools",
        destructive: false,
    },
    SlashCommand {
        name: "/create-skill",
        aliases: &["/new-skill"],
        args_hint: "[name]",
        description: "Launch 4-step AI-guided SKILL.md creator with SHA-256 lockfile",
        category: "Tools",
        destructive: false,
    },
    SlashCommand {
        name: "/workflows",
        aliases: &["/loops"],
        args_hint: "",
        description: "Autonomous Objective Loops & starter workflow templates",
        category: "Growth",
        destructive: false,
    },
    SlashCommand {
        name: "/schedule",
        aliases: &["/cron", "/timer"],
        args_hint: "[bot] [when]",
        description: "Schedule zero-RAM systemd/VPS bot jobs in natural language",
        category: "Growth",
        destructive: false,
    },
    SlashCommand {
        name: "/connect",
        aliases: &["/box", "/remote"],
        args_hint: "[vps|mcp]",
        description: "Connect a VPS Quel Box or MCP server (including quel-studio MCP hint)",
        category: "System",
        destructive: false,
    },
    SlashCommand {
        name: "/lessons",
        aliases: &["/agent-tube", "/qlesson"],
        args_hint: "",
        description: "AgentTube .qlesson library for cross-model playbooks (Phase 7)",
        category: "Lab",
        destructive: false,
    },
    SlashCommand {
        name: "/imggen",
        aliases: &["/img"],
        args_hint: "<prompt|launch_pack.json>",
        description: "Generate an image locally (LocalSvg) or via a BYOK image provider (Cloudflare Workers AI, Hugging Face Inference, Gemini Nano Banana 3, OpenAI GPT Image, optional fal.ai / OpenRouter) or the $0 Manual Shots Drop; pass a JSON launch pack to dispatch quel-studio",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/rawimage",
        aliases: &[],
        args_hint: "<prompt>",
        description: "Generate an image from a raw prompt via local SVG or the selected BYOK provider (clear error if unconfigured)",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:marketing",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "Render a marketing video from a prompt or storyboard into .quel/media/videos",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:x-launch",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9/4:5 · 30–60s · swiss-mono launch reel",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:reels-short",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "9:16 · 20–45s · vertical HUD-safe reel",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:landing-loop",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9 · 10–20s · muted seamless hero loop",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:technical",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9 · 45–90s · real CLI/code walkthrough",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:youtube-explainer",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9 · 90–240s · chaptered explainer",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:changelog",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9/1:1 · 15–25s · max 3 features",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:documentary",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9 · 60–180s · archival CC0 + grain",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/videogen:concept",
        aliases: &[],
        args_hint: "<prompt|storyboard.json>",
        description: "16:9 · idea-only · CC0 stock/concept pitch",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/dev-studio",
        aliases: &["/studio"],
        args_hint: "",
        description: "Image Studio: change image generation model and browse/open generated images",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/capture",
        aliases: &["/capture-plan"],
        args_hint: "<plan.json>",
        description: "Approval-gated computer-use capture (web/terminal/desktop): review exact plan, then press y/m/n in Dev Studio",
        category: "Media",
        destructive: false,
    },
    SlashCommand {
        name: "/lab",
        aliases: &["/arena"],
        args_hint: "",
        description: "ModelCheck A/B arena, cost router & quel-rea explorer",
        category: "Lab",
        destructive: false,
    },
    SlashCommand {
        name: "/login",
        aliases: &[],
        args_hint: "<agent>",
        description: "Open browser/code login modal for an agent (or use /<agent> login, e.g. /kiro login)",
        category: "Runtime",
        destructive: false,
    },
    SlashCommand {
        name: "/providers",
        aliases: &["/models"],
        args_hint: "",
        description: "Local runtimes, API keys (keychain) & ExecutionBackend toggle",
        category: "System",
        destructive: false,
    },
    SlashCommand {
        name: "/settings",
        aliases: &["/config"],
        args_hint: "",
        description: "Keychain status, Warden defaults & terminal integration",
        category: "System",
        destructive: false,
    },
    SlashCommand {
        name: "/sandbox",
        aliases: &["/warden"],
        args_hint: "[dev|strict|hosts|clear]",
        description: "Switch Warden network mode (dev/strict) or manage allowed hosts",
        category: "System",
        destructive: false,
    },
    SlashCommand {
        name: "/home",
        aliases: &["/entry"],
        args_hint: "",
        description: "Return to First-Launch Entry Screen",
        category: "System",
        destructive: false,
    },
    SlashCommand {
        name: "/help",
        aliases: &["?"],
        args_hint: "",
        description: "Show keyboard shortcuts & slash command reference",
        category: "System",
        destructive: false,
    },
];

/// Return the match rank for `cmd` against `query` (lower is higher priority):
/// 0: exact command name match
/// 1: exact alias match
/// 2: command name prefix match
/// 3: alias prefix match
/// 4: command name substring match
/// 5: alias substring match
/// 6: description substring match
pub fn command_match_rank(cmd: &SlashCommand, query: &str) -> Option<u8> {
    let q = query.trim().to_lowercase();
    let needle = q.trim_start_matches('/');
    if needle.is_empty() {
        return Some(2);
    }

    let name = cmd.name.trim_start_matches('/');
    if name == needle {
        return Some(0);
    }
    if cmd
        .aliases
        .iter()
        .any(|a| a.trim_start_matches('/').eq_ignore_ascii_case(needle))
    {
        return Some(1);
    }
    if name.starts_with(needle) {
        return Some(2);
    }
    if cmd
        .aliases
        .iter()
        .any(|a| a.trim_start_matches('/').to_lowercase().starts_with(needle))
    {
        return Some(3);
    }
    if name.contains(needle) {
        return Some(4);
    }
    if cmd
        .aliases
        .iter()
        .any(|a| a.trim_start_matches('/').to_lowercase().contains(needle))
    {
        return Some(5);
    }
    if cmd.description.to_lowercase().contains(needle) {
        return Some(6);
    }
    None
}

/// Find a command by exact name or alias (case-insensitive, with or without leading `/`).
pub fn find_command_exact(cmd: &str) -> Option<&'static SlashCommand> {
    let q = cmd.trim().to_lowercase();
    let needle = q.trim_start_matches('/');
    if needle.is_empty() {
        return None;
    }
    SLASH_COMMANDS.iter().find(|c| {
        c.name.trim_start_matches('/') == needle
            || c.aliases
                .iter()
                .any(|a| a.trim_start_matches('/').eq_ignore_ascii_case(needle))
    })
}

pub fn filter_commands(prefix: &str) -> Vec<&'static SlashCommand> {
    let q = prefix.trim().to_lowercase();
    if q.is_empty() || q == "/" {
        return SLASH_COMMANDS.iter().collect();
    }
    let mut ranked: Vec<(u8, bool, usize, &'static SlashCommand)> = SLASH_COMMANDS
        .iter()
        .enumerate()
        .filter_map(|(idx, cmd)| {
            command_match_rank(cmd, &q).map(|rank| (rank, cmd.destructive, idx, cmd))
        })
        .collect();
    ranked.sort_by_key(|(rank, destructive, idx, _)| (*rank, *destructive, *idx));
    ranked.into_iter().map(|(_, _, _, cmd)| cmd).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_create_commands_and_all() {
        let res = filter_commands("/create");
        assert!(res.iter().any(|c| c.name == "/create-bot"));
        assert!(res.iter().any(|c| c.name == "/create-skill"));

        assert!(!filter_commands("/connect").is_empty());
        assert!(!filter_commands("/schedule").is_empty());
        assert!(!filter_commands("/lessons").is_empty());

        let all = filter_commands("/");
        assert_eq!(all.len(), SLASH_COMMANDS.len());
    }

    #[test]
    fn chat_never_selects_delete_and_name_beats_description() {
        let res = filter_commands("/chat");
        assert!(!res.is_empty());
        assert_eq!(res[0].name, "/chat");

        let prefix = filter_commands("/ch");
        assert_eq!(prefix[0].name, "/chat");

        // Substring name match beats description match
        let sub = filter_commands("/bot");
        assert!(sub[0].name.contains("bot"));
        assert!(command_match_rank(sub[0], "/bot").unwrap() <= 4);
    }

    #[test]
    fn videogen_modes_resolve() {
        for mode in [
            "marketing",
            "x-launch",
            "reels-short",
            "landing-loop",
            "technical",
            "youtube-explainer",
            "changelog",
            "documentary",
            "concept",
        ] {
            let name = format!("/videogen:{mode}");
            let cmd = find_command_exact(&name).expect("videogen mode must exist");
            assert_eq!(cmd.name, name);
        }
        assert_eq!(filter_commands("/videogen").len(), 9);
    }

    #[test]
    fn dev_studio_command_and_alias_resolve() {
        let cmd = find_command_exact("/dev-studio").expect("/dev-studio must exist");
        assert_eq!(cmd.name, "/dev-studio");
        assert_eq!(find_command_exact("/studio").unwrap().name, "/dev-studio");
    }

    #[test]
    fn destructive_commands_are_marked() {
        assert!(find_command_exact("/delete-bot").unwrap().destructive);
        assert!(find_command_exact("/delete").unwrap().destructive);
        assert!(find_command_exact("/clear").unwrap().destructive);
        assert!(find_command_exact("/reset").unwrap().destructive);
        assert!(!find_command_exact("/chat").unwrap().destructive);
    }
}
