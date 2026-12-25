//! Single-source slash-command registry.
//!
//! `SLASH_COMMANDS` is the visible palette (16 core + unified `/videogen` = 17).
//! Silent legacy aliases and Phase 2/3 stubs still resolve for dispatch.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandGroup {
    Chat,
    Bots,
    Studio,
    Tools,
    System,
}

impl CommandGroup {
    pub const ALL: [CommandGroup; 5] = [
        CommandGroup::Chat,
        CommandGroup::Bots,
        CommandGroup::Studio,
        CommandGroup::Tools,
        CommandGroup::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CommandGroup::Chat => "Chat",
            CommandGroup::Bots => "Bots",
            CommandGroup::Studio => "Studio",
            CommandGroup::Tools => "Tools",
            CommandGroup::System => "System",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub args_hint: &'static str,
    pub description: &'static str,
    pub group: CommandGroup,
    pub destructive: bool,
    pub opens_modal: bool,
}

/// Visible palette: 16 core commands plus unified `/videogen`.
pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/chat",
        aliases: &["/dm"],
        args_hint: "[@handle]",
        description: "Open direct 1-on-1 bot chat",
        group: CommandGroup::Chat,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/thread",
        aliases: &["/threads"],
        args_hint: "<new|list|switch|rename> [arg]",
        description: "Branch, list, switch, or rename workspace threads",
        group: CommandGroup::Chat,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/clear",
        aliases: &[],
        args_hint: "",
        description: "Clear messages in the active chat thread",
        group: CommandGroup::Chat,
        destructive: true,
        opens_modal: false,
    },
    SlashCommand {
        name: "/approve",
        aliases: &["/diff"],
        args_hint: "[id]",
        description: "Inspect diffs, shell commands & Warden policies",
        group: CommandGroup::Chat,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/create-bot",
        aliases: &["/new", "/bot"],
        args_hint: "[@handle]",
        description: "Launch the 6-step bot creation wizard",
        group: CommandGroup::Bots,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/spawn",
        aliases: &[],
        args_hint: "<role> <task>",
        description: "Auto-create a specialist bot and run a task",
        group: CommandGroup::Bots,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/delete-bot",
        aliases: &["/delete", "/rm", "/remove-bot"],
        args_hint: "<@handle>",
        description: "Delete a bot and its direct chat history",
        group: CommandGroup::Bots,
        destructive: true,
        opens_modal: false,
    },
    SlashCommand {
        name: "/imggen",
        aliases: &["/img"],
        args_hint: "<prompt|launch_pack.json>",
        description: "Generate an image (local SVG or BYOK provider)",
        group: CommandGroup::Studio,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/videogen",
        aliases: &[],
        args_hint: "<mode> <prompt|storyboard.json>",
        description: "Render a video; modes: x-launch, reels-short, landing-loop, technical, youtube-explainer, changelog, documentary, concept",
        group: CommandGroup::Studio,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/dev-studio",
        aliases: &["/studio"],
        args_hint: "",
        description: "Browse media and change the image model",
        group: CommandGroup::Studio,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/skills",
        aliases: &[],
        args_hint: "",
        description: "Browse aisskills progressive-disclosure packs",
        group: CommandGroup::Tools,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/connect",
        aliases: &["/box", "/remote"],
        args_hint: "[vps|mcp]",
        description: "Connect a VPS Quel Box or MCP server",
        group: CommandGroup::Tools,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/pty",
        aliases: &["/term"],
        args_hint: "[@handle|shell|freebuff]",
        description: "Toggle the live embedded agent PTY pane",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/providers",
        aliases: &["/models"],
        args_hint: "",
        description: "Local runtimes, API keys & ExecutionBackend",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/settings",
        aliases: &["/config"],
        args_hint: "",
        description: "Keychain status, Warden defaults & terminal",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/sandbox",
        aliases: &["/warden"],
        args_hint: "[dev|strict|hosts|clear]",
        description: "Switch Warden network mode or allowed hosts",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/help",
        aliases: &["?"],
        args_hint: "",
        description: "Show keyboard shortcuts & slash command reference",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: false,
    },
];

const VIDEOGEN_MODE_ALIASES: &[&str] = &[
    "/videogen:marketing",
    "/videogen:x-launch",
    "/videogen:reels-short",
    "/videogen:landing-loop",
    "/videogen:technical",
    "/videogen:youtube-explainer",
    "/videogen:changelog",
    "/videogen:documentary",
    "/videogen:concept",
    "/videogen:presenter",
];

/// Silent names that still dispatch. Hidden from the slash palette.
const LEGACY_ALIASES: &[(&str, &str)] = &[
    ("/reset", "/clear"),
    ("/team", "/team"),
    ("/room", "/team"),
    ("/playground", "/pty"),
    ("/board", "/board"),
    ("/kanban", "/board"),
    ("/vault", "/vault"),
    ("/docs", "/vault"),
    ("/plugins", "/plugins"),
    ("/mcp", "/plugins"),
    ("/create-skill", "/create-skill"),
    ("/new-skill", "/create-skill"),
    ("/workflows", "/workflows"),
    ("/loops", "/workflows"),
    ("/schedule", "/schedule"),
    ("/cron", "/schedule"),
    ("/timer", "/schedule"),
    ("/lessons", "/lessons"),
    ("/agent-tube", "/lessons"),
    ("/qlesson", "/lessons"),
    ("/rawimage", "/rawimage"),
    ("/raw-img", "/rawimage"),
    ("/image", "/imggen"),
    ("/imagegen", "/imggen"),
    ("/capture", "/capture"),
    ("/capture-plan", "/capture"),
    ("/lab", "/lab"),
    ("/arena", "/lab"),
    ("/login", "/login"),
    ("/home", "/home"),
    ("/entry", "/home"),
    ("/mode", "/mode"),
    ("/perm", "/mode"),
    ("/permissions", "/mode"),
    ("/videocreator", "/videogen"),
];

/// Unimplemented Phase 2/3 names: resolve, then toast a stub (do not dispatch).
const STUB_COMMANDS: &[(&str, &str)] = &[("/market-yourself", "Phase 3"), ("/growth", "Phase 3")];

const MODAL_CANONICALS: &[&str] = &[
    "/board",
    "/vault",
    "/plugins",
    "/skills",
    "/connect",
    "/lessons",
    "/workflows",
    "/capture",
    "/dev-studio",
    "/providers",
    "/settings",
];

fn normalize_token(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    if trimmed == "?" {
        return "/help".into();
    }
    let needle = trimmed.trim_start_matches('/');
    if needle.is_empty() {
        String::new()
    } else {
        format!("/{needle}")
    }
}

fn names_match(name: &str, needle: &str) -> bool {
    name.eq_ignore_ascii_case(needle)
        || name
            .trim_start_matches('/')
            .eq_ignore_ascii_case(needle.trim_start_matches('/'))
}

/// Map a typed token to a canonical command name (`/videogen`, `/create-bot`, …).
/// Silent legacy aliases and `/videogen:<mode>` resolve here. Stubs resolve too.
pub fn resolve_command_alias(raw: &str) -> Option<&'static str> {
    let token = normalize_token(raw);
    if token.is_empty() {
        return None;
    }
    if token == "/videogen" || token.starts_with("/videogen:") {
        return Some("/videogen");
    }
    for cmd in SLASH_COMMANDS {
        if names_match(cmd.name, &token) {
            return Some(cmd.name);
        }
        if cmd.aliases.iter().any(|a| names_match(a, &token)) {
            return Some(cmd.name);
        }
    }
    for mode in VIDEOGEN_MODE_ALIASES {
        if names_match(mode, &token) {
            return Some("/videogen");
        }
    }
    for (alias, canonical) in LEGACY_ALIASES {
        if names_match(alias, &token) {
            return Some(*canonical);
        }
    }
    for (name, _) in STUB_COMMANDS {
        if names_match(name, &token) {
            return Some(*name);
        }
    }
    None
}

/// Phase label when `raw` is an unimplemented Phase 2/3 stub.
pub fn command_stub_phase(raw: &str) -> Option<&'static str> {
    let token = normalize_token(raw);
    STUB_COMMANDS
        .iter()
        .find(|(name, _)| names_match(name, &token))
        .map(|(_, phase)| *phase)
}

pub fn command_opens_modal(raw: &str) -> bool {
    let Some(canonical) = resolve_command_alias(raw) else {
        return false;
    };
    if let Some(cmd) = SLASH_COMMANDS.iter().find(|c| c.name == canonical) {
        return cmd.opens_modal;
    }
    MODAL_CANONICALS.contains(&canonical)
}

/// Visible commands grouped for the slash palette and help overlay.
pub fn grouped_commands() -> Vec<(CommandGroup, Vec<&'static SlashCommand>)> {
    CommandGroup::ALL
        .iter()
        .map(|group| {
            let cmds = SLASH_COMMANDS
                .iter()
                .filter(|c| c.group == *group)
                .collect::<Vec<_>>();
            (*group, cmds)
        })
        .filter(|(_, cmds)| !cmds.is_empty())
        .collect()
}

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

/// Find a visible command by exact name, visible alias, or silent legacy alias.
pub fn find_command_exact(cmd: &str) -> Option<&'static SlashCommand> {
    let canonical = resolve_command_alias(cmd)?;
    SLASH_COMMANDS.iter().find(|c| c.name == canonical)
}

pub fn filter_commands(prefix: &str) -> Vec<&'static SlashCommand> {
    let q = prefix.trim().to_lowercase();
    if q.is_empty() || q == "/" {
        return grouped_commands()
            .into_iter()
            .flat_map(|(_, cmds)| cmds)
            .collect();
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
    fn visible_palette_is_seventeen() {
        assert_eq!(SLASH_COMMANDS.len(), 17);
        assert_eq!(filter_commands("/").len(), 17);
        assert!(SLASH_COMMANDS.iter().any(|c| c.name == "/videogen"));
        assert_eq!(
            SLASH_COMMANDS
                .iter()
                .filter(|c| c.name.starts_with("/videogen:"))
                .count(),
            0
        );
    }

    #[test]
    fn filters_create_commands_and_all() {
        let res = filter_commands("/create");
        assert!(res.iter().any(|c| c.name == "/create-bot"));
        assert!(res.iter().all(|c| c.name != "/create-skill"));

        assert!(!filter_commands("/connect").is_empty());
        assert_eq!(find_command_exact("/schedule").map(|c| c.name), None);
        assert_eq!(resolve_command_alias("/schedule"), Some("/schedule"));
        assert_eq!(resolve_command_alias("/lessons"), Some("/lessons"));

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
            "presenter",
        ] {
            let name = format!("/videogen:{mode}");
            assert_eq!(resolve_command_alias(&name), Some("/videogen"), "{name}");
            let cmd = find_command_exact(&name).expect("videogen mode must resolve");
            assert_eq!(cmd.name, "/videogen");
        }
        assert_eq!(filter_commands("/videogen").len(), 1);
        assert_eq!(filter_commands("/videogen")[0].name, "/videogen");
    }

    #[test]
    fn aliases_resolve_silently() {
        let cmd = find_command_exact("/dev-studio").expect("/dev-studio must exist");
        assert_eq!(cmd.name, "/dev-studio");
        assert_eq!(find_command_exact("/studio").unwrap().name, "/dev-studio");
        assert_eq!(resolve_command_alias("/studio"), Some("/dev-studio"));
        assert_eq!(resolve_command_alias("/kanban"), Some("/board"));
        assert_eq!(resolve_command_alias("/rawimage"), Some("/rawimage"));
        assert_eq!(resolve_command_alias("/imagegen"), Some("/imggen"));
        assert_eq!(resolve_command_alias("/videocreator"), Some("/videogen"));
        assert!(filter_commands("/").iter().all(|c| c.name != "/studio"));
        assert!(filter_commands("/").iter().all(|c| c.name != "/kanban"));
    }

    #[test]
    fn phase_stubs_resolve_without_entering_palette() {
        assert_eq!(command_stub_phase("/market-yourself"), Some("Phase 3"));
        assert_eq!(
            resolve_command_alias("/market-yourself"),
            Some("/market-yourself")
        );
        assert!(
            filter_commands("/")
                .iter()
                .all(|c| c.name != "/market-yourself")
        );
        assert!(find_command_exact("/market-yourself").is_none());
    }

    #[test]
    fn destructive_commands_are_marked() {
        assert!(find_command_exact("/delete-bot").unwrap().destructive);
        assert!(find_command_exact("/delete").unwrap().destructive);
        assert!(find_command_exact("/clear").unwrap().destructive);
        assert_eq!(resolve_command_alias("/reset"), Some("/clear"));
        assert!(find_command_exact("/reset").unwrap().destructive);
        assert!(!find_command_exact("/chat").unwrap().destructive);
    }

    #[test]
    fn grouped_palette_covers_every_visible_command() {
        let grouped = grouped_commands();
        let n: usize = grouped.iter().map(|(_, cmds)| cmds.len()).sum();
        assert_eq!(n, 17);
        for group in CommandGroup::ALL {
            assert!(
                grouped
                    .iter()
                    .any(|(g, cmds)| *g == group && !cmds.is_empty()),
                "missing group {}",
                group.label()
            );
        }
    }
}
