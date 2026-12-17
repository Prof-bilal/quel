#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub args_hint: &'static str,
    pub description: &'static str,
    pub category: &'static str,
}

pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/create-bot",
        aliases: &["/new"],
        args_hint: "[@handle]",
        description: "Launch interactive 6-step AI-guided bot creation wizard",
        category: "Bots",
    },
    SlashCommand {
        name: "/delete-bot",
        aliases: &["/rm", "/remove-bot"],
        args_hint: "<@handle>",
        description: "Delete a bot and its direct chat history from quel.db",
        category: "Bots",
    },
    SlashCommand {
        name: "/chat",
        aliases: &["/dm"],
        args_hint: "[@handle]",
        description: "Open direct 1-on-1 bot chat with Thinking & Ask-Question cards",
        category: "Chat",
    },
    SlashCommand {
        name: "/team",
        aliases: &["/room"],
        args_hint: "",
        description: "Open Team Chat with live diff preview & unified approval bar",
        category: "Chat",
    },
    SlashCommand {
        name: "/approve",
        aliases: &["/diff"],
        args_hint: "[id]",
        description: "Inspect diffs, shell commands & Warden sandbox policies",
        category: "Review",
    },
    SlashCommand {
        name: "/pty",
        aliases: &["/term"],
        args_hint: "[@handle]",
        description: "Toggle or inspect live embedded agent PTY terminal pane",
        category: "Runtime",
    },
    SlashCommand {
        name: "/board",
        aliases: &["/kanban"],
        args_hint: "",
        description: "Kanban Org Board with active WIP leases and task lanes",
        category: "Work",
    },
    SlashCommand {
        name: "/vault",
        aliases: &["/docs"],
        args_hint: "",
        description: "Docs Vault & RepoSpine semantic index status",
        category: "Work",
    },
    SlashCommand {
        name: "/plugins",
        aliases: &["/mcp"],
        args_hint: "",
        description: "Manage shared MCP servers (quel-mcp-mux + rmcp)",
        category: "Tools",
    },
    SlashCommand {
        name: "/skills",
        aliases: &[],
        args_hint: "",
        description: "Browse & multi-select aisskills progressive-disclosure packs",
        category: "Tools",
    },
    SlashCommand {
        name: "/create-skill",
        aliases: &["/new-skill"],
        args_hint: "[name]",
        description: "Launch 4-step AI-guided SKILL.md creator with SHA-256 lockfile",
        category: "Tools",
    },
    SlashCommand {
        name: "/workflows",
        aliases: &["/loops"],
        args_hint: "",
        description: "Autonomous Objective Loops & starter workflow templates",
        category: "Growth",
    },
    SlashCommand {
        name: "/schedule",
        aliases: &["/cron", "/timer"],
        args_hint: "[bot] [when]",
        description: "Schedule zero-RAM systemd/VPS bot jobs in natural language",
        category: "Growth",
    },
    SlashCommand {
        name: "/connect",
        aliases: &["/box", "/remote"],
        args_hint: "[colab|vps|mcp]",
        description: "1-click Connect Wizard for BYO Colab GPU, VPS Quel Box & MCPs",
        category: "System",
    },
    SlashCommand {
        name: "/lessons",
        aliases: &["/agent-tube", "/qlesson"],
        args_hint: "",
        description: "AgentTube .qlesson library for cross-model playbooks (Phase 7)",
        category: "Lab",
    },
    SlashCommand {
        name: "/market-yourself",
        aliases: &["/growth"],
        args_hint: "",
        description: "Trend Radar, taste.rs rules & $0 Buffer/IG/YT drip queue",
        category: "Growth",
    },
    SlashCommand {
        name: "/dev-studio",
        aliases: &["/studio"],
        args_hint: "",
        description: "Media gallery & inline previews for generated images & videos",
        category: "Media",
    },
    SlashCommand {
        name: "/imagegen",
        aliases: &["/img"],
        args_hint: "<prompt>",
        description: "Research-first Art Director image generation in any chat (1-on-1 or /team)",
        category: "Media",
    },
    SlashCommand {
        name: "/raw-img",
        aliases: &[],
        args_hint: "<prompt>",
        description: "Direct raw-prompt image generation bypassing the Creative Director bot",
        category: "Media",
    },
    SlashCommand {
        name: "/videogen",
        aliases: &["/vid"],
        args_hint: "<prompt>",
        description: "Research-first Director video clip generation (Veo/Kling/Wan) in any chat",
        category: "Media",
    },
    SlashCommand {
        name: "/videocreator",
        aliases: &["/reel"],
        args_hint: "<prompt>",
        description: "End-to-end research -> script -> storyboard -> Remotion/FFmpeg reel in any chat",
        category: "Media",
    },
    SlashCommand {
        name: "/lab",
        aliases: &["/arena"],
        args_hint: "",
        description: "ModelCheck A/B arena, cost router & quel-rea explorer",
        category: "Lab",
    },
    SlashCommand {
        name: "/providers",
        aliases: &["/models"],
        args_hint: "",
        description: "Local runtimes, API keys (keychain) & ExecutionBackend toggle",
        category: "System",
    },
    SlashCommand {
        name: "/settings",
        aliases: &["/config"],
        args_hint: "",
        description: "Keychain status, Warden defaults & terminal integration",
        category: "System",
    },
    SlashCommand {
        name: "/home",
        aliases: &["/entry"],
        args_hint: "",
        description: "Return to First-Launch Entry Screen",
        category: "System",
    },
    SlashCommand {
        name: "/help",
        aliases: &["?"],
        args_hint: "",
        description: "Show keyboard shortcuts & slash command reference",
        category: "System",
    },
];

pub fn filter_commands(prefix: &str) -> Vec<&'static SlashCommand> {
    let q = prefix.trim().to_lowercase();
    if q.is_empty() || q == "/" {
        return SLASH_COMMANDS.iter().collect();
    }
    let needle = q.trim_start_matches('/');
    SLASH_COMMANDS
        .iter()
        .filter(|cmd| {
            cmd.name.trim_start_matches('/').contains(needle)
                || cmd
                    .aliases
                    .iter()
                    .any(|a| a.trim_start_matches('/').contains(needle))
                || cmd.description.to_lowercase().contains(needle)
        })
        .collect()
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
}
