//! Single-source slash-command registry.
//!
//! `SLASH_COMMANDS` is the visible 17-row palette. Silent aliases rewrite through
//! `resolve_command_alias` and stay out of the palette. Typed stubs toast without dispatch.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandGroup {
    Work,
    Knowledge,
    AgentsMedia,
    System,
}

impl CommandGroup {
    pub const ALL: [CommandGroup; 4] = [
        CommandGroup::Work,
        CommandGroup::Knowledge,
        CommandGroup::AgentsMedia,
        CommandGroup::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CommandGroup::Work => "Work",
            CommandGroup::Knowledge => "Knowledge",
            CommandGroup::AgentsMedia => "Agents & Media",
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

/// Visible palette: exactly 17 named rows across Work, Knowledge, Agents & Media, System.
pub const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/mission",
        aliases: &[],
        args_hint: "[goal]",
        description: "In-thread mission planner (3-option quick-pick -> .quel/mission.md)",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/split",
        aliases: &[],
        args_hint: "<big task>",
        description: "Dynamic sub-agent planner (context-pack + editable SUB-AGENTS dock)",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/unsure",
        aliases: &[],
        args_hint: "[topic|off]",
        description: "Human thinking partner — read-only chat, zero file edits or rigid forms",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/review",
        aliases: &[],
        args_hint: "[target]",
        description: "Fresh read-only black-box user-journey review (PASS/FAIL/BLOCKED)",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/merge",
        aliases: &[],
        args_hint: "[branch|worktree]",
        description: "Diff-verified safe merge for completed branches or /split worktrees",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/thread",
        aliases: &["/threads"],
        args_hint: "<new|list|switch|rename|fork|btw|pin|compact|rewind|export|mission|delete|rm|clear|reset> [arg]",
        description: "Branch, fork, pin, compact, rewind, export, delete, or reset workspace threads",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/board",
        aliases: &["/kanban"],
        args_hint: "",
        description: "Needs You, Active, Queue, and Done from live mission state",
        group: CommandGroup::Work,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/scan",
        aliases: &[],
        args_hint: "",
        description: "Scan the workspace (typed stub)",
        group: CommandGroup::Knowledge,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/vault",
        aliases: &["/docs"],
        args_hint: "",
        description: "Docs vault and RepoSpine index",
        group: CommandGroup::Knowledge,
        destructive: false,
        opens_modal: true,
    },
    SlashCommand {
        name: "/abilities",
        aliases: &["/ability", "/skills"],
        args_hint: "<list|show|log|diff|undo> [name]",
        description: "Inspect, auto-load, or rollback self-healing Abilities",
        group: CommandGroup::Knowledge,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/learn",
        aliases: &[],
        args_hint: "",
        description: "Open the learn loop (typed stub)",
        group: CommandGroup::Knowledge,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/bench",
        aliases: &[],
        args_hint: "[lab]",
        description: "ModelCheck bench (typed stub)",
        group: CommandGroup::Knowledge,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/agent",
        aliases: &[],
        args_hint: "[@handle]",
        description: "Launch the 3-step bot creation wizard (Name, Avatar, Warden)",
        group: CommandGroup::AgentsMedia,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/scout",
        aliases: &[],
        args_hint: "",
        description: "Scout a target or trend (typed stub)",
        group: CommandGroup::AgentsMedia,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/imggen",
        aliases: &["/img"],
        args_hint: "<prompt|launch_pack.json>",
        description: "Generate an image (local SVG or BYOK provider)",
        group: CommandGroup::AgentsMedia,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/rawimage",
        aliases: &["/raw-img"],
        args_hint: "<prompt>",
        description: "Generate an image from a raw prompt",
        group: CommandGroup::AgentsMedia,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/videogen",
        aliases: &[],
        args_hint: "[--studio|capture|<mode>] [prompt|storyboard.json]",
        description: "Render a video, open Dev Studio, or load a capture plan",
        group: CommandGroup::AgentsMedia,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/approve",
        aliases: &["/diff"],
        args_hint: "[id]",
        description: "Inspect diffs, shell commands & Warden policies",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: false,
    },
    SlashCommand {
        name: "/connect",
        aliases: &["/box", "/remote"],
        args_hint: "[vps|mcp]",
        description: "Connect a VPS Quel Box or MCP server",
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
        name: "/mem",
        aliases: &["/rss"],
        args_hint: "",
        description: "Show live Quel self + child process RSS in MiB",
        group: CommandGroup::System,
        destructive: false,
        opens_modal: false,
    },
];

const VIDEOGEN_MODE_REWRITES: &[(&str, &str)] = &[
    ("/videogen:marketing", "/videogen marketing"),
    ("/videogen:x-launch", "/videogen x-launch"),
    ("/videogen:reels-short", "/videogen reels-short"),
    ("/videogen:landing-loop", "/videogen landing-loop"),
    ("/videogen:technical", "/videogen technical"),
    ("/videogen:youtube-explainer", "/videogen youtube-explainer"),
    ("/videogen:changelog", "/videogen changelog"),
    ("/videogen:documentary", "/videogen documentary"),
    ("/videogen:concept", "/videogen concept"),
    ("/videogen:presenter", "/videogen presenter"),
];

/// Silent names that still dispatch. Hidden from the slash palette.
/// Values are full rewrites (`/reset` -> `/thread reset`).
const LEGACY_ALIASES: &[(&str, &str)] = &[
    ("/reset", "/thread reset"),
    ("/clear", "/thread clear"),
    ("/dev-studio", "/videogen --studio"),
    ("/studio", "/videogen --studio"),
    ("/capture", "/videogen capture"),
    ("/capture-plan", "/videogen capture"),
    ("/lab", "/lab"),
    ("/arena", "/lab"),
    ("/lessons", "/skills list --lessons"),
    ("/agent-tube", "/skills list --lessons"),
    ("/qlesson", "/skills list --lessons"),
    ("/playground", "/pty"),
    ("/create-bot", "/create-bot"),
    ("/new", "/create-bot"),
    ("/bot", "/create-bot"),
    ("/spawn", "/spawn"),
    ("/delete-bot", "/delete-bot"),
    ("/delete", "/delete-bot"),
    ("/rm", "/delete-bot"),
    ("/remove-bot", "/delete-bot"),
    ("/chat", "/chat"),
    ("/dm", "/chat"),
    ("/pty", "/pty"),
    ("/term", "/pty"),
    ("/providers", "/providers"),
    ("/models", "/providers"),
    ("/sandbox", "/sandbox"),
    ("/warden", "/sandbox"),
    ("/help", "/help"),
    ("/team", "/team"),
    ("/room", "/team"),
    ("/plugins", "/plugins"),
    ("/mcp", "/plugins"),
    ("/create-skill", "/create-skill"),
    ("/new-skill", "/create-skill"),
    ("/workflows", "/workflows"),
    ("/loops", "/workflows"),
    ("/schedule", "/schedule"),
    ("/cron", "/schedule"),
    ("/timer", "/schedule"),
    ("/image", "/imggen"),
    ("/imagegen", "/imggen"),
    ("/login", "/login"),
    ("/home", "/home"),
    ("/entry", "/home"),
    ("/mode", "/mode"),
    ("/perm", "/mode"),
    ("/permissions", "/mode"),
    ("/videocreator", "/videogen"),
    ("/brainstorm", "/mission unsure"),
];

/// Typed stubs: resolve, then toast (do not dispatch). Visible names may overlap the palette.
const STUB_COMMANDS: &[(&str, &str)] = &[
    ("/scan", "Phase 2"),
    ("/learn", "Phase 2"),
    ("/bench", "Phase 2"),
    ("/scout", "Phase 2"),
    ("/market-yourself", "Phase 3"),
    ("/growth", "Phase 3"),
];

/// Silent names that still require confirmation even though they are not palette rows.
const DESTRUCTIVE_SILENT: &[&str] = &["/delete-bot", "/delete", "/rm", "/remove-bot"];

const MODAL_CANONICALS: &[&str] = &[
    "/board",
    "/vault",
    "/plugins",
    "/skills",
    "/connect",
    "/workflows",
    "/providers",
    "/settings",
];

fn first_token(raw: &str) -> &str {
    raw.split_whitespace().next().unwrap_or("")
}

fn normalize_token(raw: &str) -> String {
    let trimmed = first_token(raw).trim().to_lowercase();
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

fn canonical_name(rewrite: &str) -> &str {
    rewrite.split_whitespace().next().unwrap_or(rewrite)
}

/// Map a typed token to a rewritten command line (`/reset` -> `/thread reset`).
/// Silent legacy aliases and `/videogen:<mode>` resolve here. Stubs resolve too.
pub fn resolve_command_alias(raw: &str) -> Option<String> {
    let token = normalize_token(raw);
    if token.is_empty() {
        return None;
    }
    if token == "/videogen" || token == "/videogen:" {
        return Some("/videogen".into());
    }
    if let Some(mode) = token.strip_prefix("/videogen:") {
        if mode.is_empty() {
            return Some("/videogen".into());
        }
        for (alias, rewrite) in VIDEOGEN_MODE_REWRITES {
            if names_match(alias, &token) {
                return Some((*rewrite).into());
            }
        }
        return Some(format!("/videogen {mode}"));
    }
    for cmd in SLASH_COMMANDS {
        if names_match(cmd.name, &token) {
            return Some(cmd.name.to_string());
        }
        if cmd.aliases.iter().any(|a| names_match(a, &token)) {
            return Some(cmd.name.to_string());
        }
    }
    for (alias, rewrite) in LEGACY_ALIASES {
        if names_match(alias, &token) {
            return Some((*rewrite).into());
        }
    }
    for (name, _) in STUB_COMMANDS {
        if names_match(name, &token) {
            return Some((*name).into());
        }
    }
    None
}

/// Apply `resolve_command_alias` to the first token and keep the rest of the line.
pub fn rewrite_slash_line(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let token = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();
    match resolve_command_alias(token) {
        Some(alias) if rest.is_empty() => alias,
        Some(alias) => format!("{alias} {rest}"),
        None => trimmed.to_string(),
    }
}

pub fn command_is_destructive(raw: &str) -> bool {
    let rewritten = rewrite_slash_line(raw);
    let mut parts = rewritten.split_whitespace();
    let canon = parts.next().unwrap_or("");
    let sub = parts.next();
    if canon == "/thread"
        && matches!(
            sub,
            Some("clear") | Some("reset") | Some("rewind") | Some("delete") | Some("rm")
        )
    {
        return true;
    }
    if canon == "/split" && matches!(sub, Some("abort")) {
        return true;
    }
    if DESTRUCTIVE_SILENT.contains(&canon) {
        return true;
    }
    SLASH_COMMANDS
        .iter()
        .find(|c| c.name == canon)
        .is_some_and(|c| c.destructive)
}

/// Phase label when `raw` (or its rewritten canonical) is an unimplemented stub.
pub fn command_stub_phase(raw: &str) -> Option<&'static str> {
    let token = normalize_token(raw);
    if let Some((_, phase)) = STUB_COMMANDS
        .iter()
        .find(|(name, _)| names_match(name, &token))
    {
        return Some(*phase);
    }
    let rewrite = resolve_command_alias(raw)?;
    let canonical = canonical_name(&rewrite);
    STUB_COMMANDS
        .iter()
        .find(|(name, _)| names_match(name, canonical))
        .map(|(_, phase)| *phase)
}

pub fn command_opens_modal(raw: &str) -> bool {
    let rewritten = rewrite_slash_line(raw);
    let mut parts = rewritten.split_whitespace();
    let canon = parts.next().unwrap_or("");
    let args: Vec<&str> = parts.collect();
    if canon == "/videogen"
        && args
            .first()
            .is_some_and(|a| *a == "--studio" || *a == "capture")
    {
        return true;
    }
    if let Some(cmd) = SLASH_COMMANDS.iter().find(|c| c.name == canon) {
        return cmd.opens_modal;
    }
    MODAL_CANONICALS.contains(&canon)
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
    let rewrite = resolve_command_alias(cmd)?;
    let canonical = canonical_name(&rewrite);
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

    const VISIBLE_PALETTE: &[&str] = &[
        "/mission",
        "/split",
        "/unsure",
        "/review",
        "/merge",
        "/thread",
        "/board",
        "/scan",
        "/vault",
        "/abilities",
        "/learn",
        "/bench",
        "/agent",
        "/scout",
        "/imggen",
        "/rawimage",
        "/videogen",
        "/approve",
        "/connect",
        "/settings",
        "/mem",
    ];

    const SILENT_IDENTITY: &[&str] = &[
        "/create-bot",
        "/spawn",
        "/delete-bot",
        "/chat",
        "/pty",
        "/providers",
        "/sandbox",
        "/help",
        "/team",
    ];

    #[test]
    fn visible_palette_is_seventeen() {
        assert_eq!(SLASH_COMMANDS.len(), 21);
        let names: Vec<&str> = SLASH_COMMANDS.iter().map(|c| c.name).collect();
        assert_eq!(names, VISIBLE_PALETTE);
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 21);
        assert_eq!(filter_commands("/").len(), 21);
        assert_eq!(
            SLASH_COMMANDS
                .iter()
                .filter(|c| c.name.starts_with("/videogen:"))
                .count(),
            0
        );
        for silent in SILENT_IDENTITY.iter().chain(
            [
                "/reset",
                "/clear",
                "/dev-studio",
                "/capture",
                "/lab",
                "/lessons",
            ]
            .iter(),
        ) {
            assert!(
                filter_commands("/").iter().all(|c| c.name != *silent),
                "{silent} must stay out of the palette"
            );
        }
        assert_eq!(
            CommandGroup::ALL.map(|g| g.label()),
            ["Work", "Knowledge", "Agents & Media", "System"]
        );
        let grouped = grouped_commands();
        assert_eq!(
            grouped
                .iter()
                .find(|(g, _)| *g == CommandGroup::Work)
                .unwrap()
                .1
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            [
                "/mission", "/split", "/unsure", "/review", "/merge", "/thread", "/board"
            ]
        );
        assert_eq!(
            grouped
                .iter()
                .find(|(g, _)| *g == CommandGroup::Knowledge)
                .unwrap()
                .1
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            ["/scan", "/vault", "/abilities", "/learn", "/bench"]
        );
        assert_eq!(
            grouped
                .iter()
                .find(|(g, _)| *g == CommandGroup::AgentsMedia)
                .unwrap()
                .1
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            ["/agent", "/scout", "/imggen", "/rawimage", "/videogen"]
        );
        assert_eq!(
            grouped
                .iter()
                .find(|(g, _)| *g == CommandGroup::System)
                .unwrap()
                .1
                .iter()
                .map(|c| c.name)
                .collect::<Vec<_>>(),
            ["/approve", "/connect", "/settings", "/mem"]
        );
    }

    #[test]
    fn filters_create_commands_and_all() {
        let res = filter_commands("/create");
        assert!(res.iter().all(|c| c.name != "/create-bot"));
        assert!(res.iter().all(|c| c.name != "/create-skill"));
        assert_eq!(
            resolve_command_alias("/create-bot").as_deref(),
            Some("/create-bot")
        );

        assert!(!filter_commands("/connect").is_empty());
        assert_eq!(find_command_exact("/schedule").map(|c| c.name), None);
        assert_eq!(
            resolve_command_alias("/schedule").as_deref(),
            Some("/schedule")
        );
        assert_eq!(
            resolve_command_alias("/lessons").as_deref(),
            Some("/skills list --lessons")
        );

        let all = filter_commands("/");
        assert_eq!(all.len(), SLASH_COMMANDS.len());
    }

    #[test]
    fn chat_never_selects_delete_and_name_beats_description() {
        let res = filter_commands("/chat");
        assert!(res.iter().all(|c| c.name != "/delete-bot"));
        assert_eq!(resolve_command_alias("/chat").as_deref(), Some("/chat"));

        let prefix = filter_commands("/ch");
        assert!(prefix.iter().all(|c| c.name != "/delete-bot"));

        let sub = filter_commands("/bot");
        assert!(sub.iter().all(|c| c.name != "/delete-bot"));
        assert_eq!(
            resolve_command_alias("/bot").as_deref(),
            Some("/create-bot")
        );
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
            let expected = format!("/videogen {mode}");
            assert_eq!(
                resolve_command_alias(&name).as_deref(),
                Some(expected.as_str()),
                "{name}"
            );
            let cmd = find_command_exact(&name).expect("videogen mode must resolve");
            assert_eq!(cmd.name, "/videogen");
        }
        assert_eq!(filter_commands("/videogen").len(), 1);
        assert_eq!(filter_commands("/videogen")[0].name, "/videogen");
    }

    #[test]
    fn aliases_resolve_silently() {
        assert_eq!(
            resolve_command_alias("/reset").as_deref(),
            Some("/thread reset")
        );
        assert_eq!(
            resolve_command_alias("/clear").as_deref(),
            Some("/thread clear")
        );
        assert_eq!(
            resolve_command_alias("/dev-studio").as_deref(),
            Some("/videogen --studio")
        );
        assert_eq!(
            resolve_command_alias("/studio").as_deref(),
            Some("/videogen --studio")
        );
        assert_eq!(
            resolve_command_alias("/capture").as_deref(),
            Some("/videogen capture")
        );
        assert_eq!(resolve_command_alias("/lab").as_deref(), Some("/lab"));
        assert_eq!(
            resolve_command_alias("/lessons").as_deref(),
            Some("/skills list --lessons")
        );
        for name in SILENT_IDENTITY {
            assert_eq!(
                resolve_command_alias(name).as_deref(),
                Some(*name),
                "{name}"
            );
            assert!(find_command_exact(name).is_none(), "{name}");
        }
        assert_eq!(find_command_exact("/dev-studio").unwrap().name, "/videogen");
        assert_eq!(find_command_exact("/clear").unwrap().name, "/thread");
        assert_eq!(resolve_command_alias("/kanban").as_deref(), Some("/board"));
        assert_eq!(
            resolve_command_alias("/rawimage").as_deref(),
            Some("/rawimage")
        );
        assert_eq!(
            resolve_command_alias("/imagegen").as_deref(),
            Some("/imggen")
        );
        assert_eq!(
            resolve_command_alias("/videocreator").as_deref(),
            Some("/videogen")
        );
        assert!(filter_commands("/").iter().all(|c| c.name != "/studio"));
        assert!(filter_commands("/").iter().all(|c| c.name != "/kanban"));
        assert!(filter_commands("/").iter().all(|c| c.name != "/dev-studio"));
        assert!(filter_commands("/").iter().all(|c| c.name != "/clear"));
    }

    #[test]
    fn phase_stubs_resolve_without_entering_palette() {
        assert_eq!(command_stub_phase("/market-yourself"), Some("Phase 3"));
        assert_eq!(
            resolve_command_alias("/market-yourself").as_deref(),
            Some("/market-yourself")
        );
        assert!(
            filter_commands("/")
                .iter()
                .all(|c| c.name != "/market-yourself")
        );
        assert!(find_command_exact("/market-yourself").is_none());
        assert_eq!(
            resolve_command_alias("/brainstorm").as_deref(),
            Some("/mission unsure")
        );
        assert_eq!(command_stub_phase("/mission"), None);
        assert_eq!(command_stub_phase("/split"), None);
        for (name, phase) in [
            ("/scan", "Phase 2"),
            ("/learn", "Phase 2"),
            ("/bench", "Phase 2"),
            ("/scout", "Phase 2"),
        ] {
            assert_eq!(command_stub_phase(name), Some(phase), "{name}");
            assert!(
                SLASH_COMMANDS.iter().any(|c| c.name == name),
                "{name} must be a visible palette row"
            );
        }
        assert_eq!(command_stub_phase("/lab"), None);
    }

    #[test]
    fn phase5_6_top_level_commands_resolve_and_filter() {
        for cmd in ["/unsure", "/review", "/merge", "/abilities", "/skills"] {
            assert!(
                find_command_exact(cmd).is_some(),
                "expected {cmd} to resolve via find_command_exact"
            );
        }
        assert_eq!(
            filter_commands("/un").first().map(|c| c.name),
            Some("/unsure")
        );
        assert_eq!(
            filter_commands("/rev").first().map(|c| c.name),
            Some("/review")
        );
        assert_eq!(
            filter_commands("/mer").first().map(|c| c.name),
            Some("/merge")
        );
    }

    #[test]
    fn destructive_commands_are_marked() {
        assert!(command_is_destructive("/delete-bot"));
        assert!(command_is_destructive("/delete"));
        assert!(command_is_destructive("/rm"));
        assert!(command_is_destructive("/clear"));
        assert!(command_is_destructive("/reset"));
        assert!(command_is_destructive("/thread clear"));
        assert!(command_is_destructive("/thread reset"));
        assert!(command_is_destructive("/thread rewind"));
        assert!(command_is_destructive("/thread delete"));
        assert!(command_is_destructive("/thread rm"));
        assert!(!command_is_destructive("/thread list"));
        assert!(!command_is_destructive("/thread compact"));
        assert!(!command_is_destructive("/thread fork"));
        assert!(command_is_destructive("/split abort"));
        assert!(!command_is_destructive("/chat"));
        assert!(!command_is_destructive("/agent"));
    }

    #[test]
    fn grouped_palette_covers_every_visible_command() {
        let grouped = grouped_commands();
        let n: usize = grouped.iter().map(|(_, cmds)| cmds.len()).sum();
        assert_eq!(n, 21);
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
