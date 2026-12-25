use crate::theme;
use crate::ui::centered_rect;
use quel_core::{BotRole, CreateBotWizard};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

const STEP_LABELS: &[&str] = &[
    "1. Role",
    "2. Identity",
    "3. Rules",
    "4. Brain",
    "5. Skills",
    "6. Warden",
    "7. Avatar",
    "8. Spawn",
];

pub fn render_create_bot_modal(
    frame: &mut Frame,
    w: &CreateBotWizard,
    area: Rect,
    btn_browse: &std::cell::Cell<Option<Rect>>,
) {
    btn_browse.set(None);
    let modal = centered_rect(78, 80, area);
    frame.render_widget(Clear, modal);

    let outer = theme::modal_block("Create Bot (/create-bot)");
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // Step indicator bar
            Constraint::Min(10),   // Active step content
            Constraint::Length(2), // Footer controls
        ])
        .split(inner);

    // Step progress bar
    let mut step_spans = vec![Span::raw(" ")];
    for (idx, label) in STEP_LABELS.iter().enumerate() {
        let st = if idx == w.step {
            Style::default()
                .fg(theme::BG)
                .bg(theme::AMBER)
                .add_modifier(Modifier::BOLD)
        } else if idx < w.step {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        step_spans.push(Span::styled(format!(" {label} "), st));
        if idx + 1 < STEP_LABELS.len() {
            step_spans.push(Span::styled(" › ", theme::muted_style()));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(step_spans)), chunks[0]);

    // If spawned, show completion screen with [1] Chat now / [2] Assign task
    if let Some(handle) = &w.spawned_handle {
        let done_lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(
                    "  ✓ Bot Spawned: ",
                    theme::emerald_style().add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("{} ({handle})", w.name), theme::amber_bold()),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  • Saved bot manifest to quel.db (API keys remain in OS keychain only)",
                Style::default().fg(theme::PRIMARY),
            )),
            Line::from(Span::styled(
                "  • Generated strict Warden sandbox policy (bot-policy.yaml)",
                Style::default().fg(theme::PRIMARY),
            )),
            Line::from(Span::styled(
                "  • Live bot added to Sidebar under its pool tier",
                Style::default().fg(theme::PRIMARY),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("  [1] Chat now   ", theme::amber_bold()),
                Span::styled(
                    "  [2] Assign task on Org Board   ",
                    theme::emerald_style().add_modifier(Modifier::BOLD),
                ),
                Span::styled("  [Esc] Close", theme::muted_style()),
            ]),
        ];
        frame.render_widget(
            Paragraph::new(done_lines).wrap(Wrap { trim: false }),
            chunks[1],
        );
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " Press 1 to open Direct Chat, 2 for Org Board, or Esc to return",
                theme::muted_style(),
            ))),
            chunks[2],
        );
        return;
    }

    match w.step {
        0 => render_step_role(frame, w, chunks[1]),
        1 => render_step_identity(frame, w, chunks[1], btn_browse),
        2 => render_step_rules(frame, w, chunks[1]),
        3 => render_step_brain(frame, w, chunks[1]),
        4 => render_step_skills(frame, w, chunks[1]),
        5 => render_step_warden(frame, w, chunks[1]),
        6 => render_step_avatar(frame, w, chunks[1]),
        _ => render_step_confirm(frame, w, chunks[1]),
    }

    let footer = match w.step {
        3 => " ↑↓ Provider · ←→ Model · e Effort · Enter/Tab Next · Shift+Tab Back · Esc Cancel",
        4 => {
            " ↑↓ Move · Space Toggle Skill ($skill) · Enter/Tab Next · Shift+Tab Back · Esc Cancel"
        }
        5 => " ↑↓ Move · Space Toggle Permission · Enter/Tab Next · Shift+Tab Back · Esc Cancel",
        6 => {
            " ↑↓/←→ Pick Avatar · Type Custom Glyph · Enter/Tab Next · Shift+Tab Back · Esc Cancel"
        }
        7 => " Enter / y: Confirm & Spawn Bot · Shift+Tab Back · Esc Cancel",
        _ => " ↑↓ / Type to edit · Enter / Tab Next · Shift+Tab Back · Esc Cancel",
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(footer, theme::muted_style()))),
        chunks[2],
    );
}

fn render_step_role(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "  Architect: What is this bot's primary purpose & role?",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    for (idx, role) in BotRole::ALL.iter().enumerate() {
        let sel = idx == w.role_idx;
        let marker = if sel { "▸ ●" } else { "  ○" };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(Span::styled(
            format!("  {marker}  {}", role.label()),
            st,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Selecting a role auto-suggests starter taste.rs rules & aisskills packs.",
        theme::muted_style(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_identity(
    frame: &mut Frame,
    w: &CreateBotWizard,
    area: Rect,
    btn_browse: &std::cell::Cell<Option<Rect>>,
) {
    let fields = [
        ("Display Name", &w.name),
        ("@Handle", &w.handle),
        ("Project / Git Worktree", &w.worktree),
    ];
    let mut lines = vec![
        Line::from(Span::styled(
            "  Architect: Name your bot and attach its Project / Git Worktree.",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    for (idx, (label, val)) in fields.iter().enumerate() {
        let active = idx == w.field_focus;
        let caret = if active { "▌" } else { "" };
        let label_st = if active {
            theme::amber_bold()
        } else {
            theme::muted_style()
        };
        let val_st = if active {
            Style::default().fg(theme::PRIMARY).bg(theme::BORDER)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(Span::styled(format!("  {label}:"), label_st)));
        if idx == 2 {
            lines.push(Line::from(vec![
                Span::styled(format!("    {val}{caret}  "), val_st),
                Span::styled(
                    " [ + Browse ] ",
                    Style::default()
                        .fg(theme::BG)
                        .bg(theme::AMBER)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            // Record exact clickable hit-box for `[ + Browse ]` (row = area.y + 9)
            let btn_x = area
                .x
                .saturating_add(4 + val.len() as u16 + if active { 1 } else { 0 } + 2);
            let btn_y = area.y.saturating_add(9);
            let btn_w = 14u16.min(area.x.saturating_add(area.width).saturating_sub(btn_x));
            btn_browse.set(Some(Rect::new(btn_x, btn_y, btn_w.max(14), 1)));
        } else {
            lines.push(Line::from(Span::styled(
                format!("    {val}{caret} "),
                val_st,
            )));
        }
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        "  Tip: Click [ + Browse ] or press Ctrl+O (or + on Worktree) to pick any folder.",
        theme::muted_style(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_rules(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "  Architect: System Instructions & Rules (pre-filled from taste.rs + aisskills)",
            theme::amber_bold(),
        )),
        Line::from(Span::styled(
            "  Type or Ctrl+V / Ctrl+Shift+V to paste · Ctrl+U clear · Shift+Enter newline · Enter next",
            theme::muted_style(),
        )),
        Line::from(""),
    ];
    for l in w.instructions.lines() {
        lines.push(Line::from(Span::styled(
            format!("  │ {l}"),
            Style::default().fg(theme::PRIMARY),
        )));
    }
    lines.push(Line::from(Span::styled("  │ ▌", theme::amber_bold())));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_brain(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "  Architect: Choose Provider (↑↓), Model (←→), and Reasoning Effort (e)",
            theme::amber_bold(),
        )),
        Line::from(""),
        Line::from(Span::styled("  Provider / Runtime:", theme::muted_style())),
    ];
    for (idx, rt) in w.available_runtimes.iter().enumerate() {
        let sel = idx == w.brain_idx;
        let marker = if sel { "▸ ●" } else { "  ○" };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(Span::styled(format!("  {marker}  {rt}"), st)));
    }

    let models = w.models_for_selected_runtime();
    let sel_model = w.selected_model();
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("  Model [←/→]:   ", theme::muted_style()),
        Span::styled(
            format!(" ◀ {sel_model} ▶ "),
            Style::default()
                .fg(theme::BG)
                .bg(theme::AMBER)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                "  ({}/{})",
                (w.model_idx % models.len().max(1)) + 1,
                models.len().max(1)
            ),
            theme::muted_style(),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("  Effort [e]:    ", theme::muted_style()),
        Span::styled(
            w.selected_effort(),
            theme::emerald_style().add_modifier(Modifier::BOLD),
        ),
        Span::styled("  (low | medium | high | max)", theme::muted_style()),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Saved per-bot in quel.db. You can also change anytime via @provider, @model, @effort.",
        theme::muted_style(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_skills(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "  Architect: Attach Local Skills (Space to toggle · invoke anytime with $skill in chat)",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    if w.available_skills.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No local skills discovered yet (~/.gemini/antigravity-cli/skills or ~/.agents/skills).",
            theme::muted_style(),
        )));
    } else {
        let start = w.skill_cursor.saturating_sub(6);
        for (idx, skill) in w.available_skills.iter().enumerate().skip(start).take(12) {
            let sel = idx == w.skill_cursor;
            let checked = w.selected_skills.iter().any(|s| s == skill);
            let box_str = if checked { "[x]" } else { "[ ]" };
            let st = if sel {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::BORDER)
                    .add_modifier(Modifier::BOLD)
            } else if checked {
                theme::emerald_style()
            } else {
                Style::default().fg(theme::PRIMARY)
            };
            lines.push(Line::from(Span::styled(
                format!("  {box_str} ${skill}"),
                st,
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_warden(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let toggles = [
        ("Read Repo (RepoSpine)", w.powers.read_repo, None),
        ("Edit Git Worktree", w.powers.edit_worktree, None),
        ("Run Shell (HeavyCmdSemaphore)", w.powers.run_shell, None),
        ("Shared MCP Tools (quel-mcp-mux)", w.powers.shared_mcp, None),
        ("Web / Trend Radar", w.powers.web_trend_radar, None),
        (
            "Social Publish Mode",
            true,
            Some(w.powers.social_mode.label()),
        ),
        (
            "Creative Power: imagegen (Imagen/FLUX/SVG)",
            w.powers.imagegen,
            None,
        ),
        (
            "Creative Power: videogen (local Kokoro + Chromium + FFmpeg)",
            w.powers.videogen,
            None,
        ),
        (
            "Creative Power: videocreator (Remotion/FFmpeg)",
            w.powers.videocreator,
            None,
        ),
    ];

    let mut left_lines = vec![
        Line::from(Span::styled(
            "  Powers & Capabilities (Space to toggle)",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    for (idx, (label, enabled, custom)) in toggles.iter().enumerate() {
        let sel = idx == w.power_cursor;
        let box_str = if let Some(val) = custom {
            format!("[{val}]")
        } else if *enabled {
            "[x]".to_string()
        } else {
            "[ ]".to_string()
        };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else if *enabled {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        left_lines.push(Line::from(Span::styled(
            format!("  {} {label}", box_str),
            st,
        )));
    }
    left_lines.push(Line::from(""));
    left_lines.push(Line::from(vec![
        Span::styled("  Compute [c]: ", theme::muted_style()),
        Span::styled(w.compute_target.label(), theme::amber_bold()),
    ]));
    frame.render_widget(
        Paragraph::new(left_lines).wrap(Wrap { trim: false }),
        cols[0],
    );

    let yaml_lines: Vec<Line> = w
        .generate_warden_yaml()
        .lines()
        .map(|l| {
            let st = if l.contains("deny") || l.contains(".env") || l.contains(".ssh") {
                theme::coral_style()
            } else {
                theme::muted_style()
            };
            Line::from(Span::styled(format!("  {l}"), st))
        })
        .collect();
    frame.render_widget(
        Paragraph::new(yaml_lines)
            .block(theme::panel_block("Auto-Generated bot-policy.yaml", false))
            .wrap(Wrap { trim: false }),
        cols[1],
    );
}

fn render_step_avatar(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let preview_glyph = if w.avatar.trim().is_empty() {
        w.role().default_avatar_for_bot(&w.handle)
    } else {
        w.avatar.trim()
    };
    let mut lines = vec![
        Line::from(Span::styled(
            "  Choose an avatar / emblem for this bot (or type a custom symbol):",
            theme::amber_bold(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  ╭─────╮  ", theme::amber_bold()),
            Span::styled(
                format!("{} ({})", w.name, w.handle),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("  │ ", theme::amber_bold()),
            Span::styled(format!("{preview_glyph:<3}"), theme::amber_bold()),
            Span::styled(" │  ", theme::amber_bold()),
            Span::styled(
                format!("Custom override: [{}█]", w.avatar),
                theme::emerald_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  ╰─────╯  ", theme::amber_bold()),
            Span::styled(w.role().label(), theme::muted_style()),
        ]),
        Line::from(""),
    ];

    for (idx, (glyph, label)) in quel_core::AVATAR_PRESETS.iter().enumerate() {
        let sel = idx == w.avatar_cursor;
        let marker = if sel { "▸ " } else { "  " };
        let st = if sel {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {marker}{glyph}  "), st),
            Span::styled(*label, if sel { st } else { theme::muted_style() }),
        ]));
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn render_step_confirm(frame: &mut Frame, w: &CreateBotWizard, area: Rect) {
    let preview_glyph = if w.avatar.trim().is_empty() {
        w.role().default_avatar_for_bot(&w.handle)
    } else {
        w.avatar.trim()
    };
    let lines = vec![
        Line::from(Span::styled(
            "  Architect: Ready to save & spawn your bot?",
            theme::amber_bold(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Name / Handle:  ", theme::muted_style()),
            Span::styled(
                format!("{preview_glyph} {} ({})", w.name, w.handle),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Role:           ", theme::muted_style()),
            Span::styled(w.role().label(), theme::emerald_style()),
        ]),
        Line::from(vec![
            Span::styled("  Brain:          ", theme::muted_style()),
            Span::styled(
                format!(
                    "{} · {} · {}",
                    w.selected_runtime(),
                    w.selected_model(),
                    w.selected_effort()
                ),
                Style::default().fg(theme::AMBER),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Skills:         ", theme::muted_style()),
            Span::styled(
                if w.selected_skills.is_empty() {
                    "(none attached — use $skill in chat anytime)".into()
                } else {
                    w.selected_skills
                        .iter()
                        .map(|s| format!("${s}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                },
                theme::emerald_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Compute Target: ", theme::muted_style()),
            Span::styled(w.compute_target.label(), theme::amber_bold()),
        ]),
        Line::from(vec![
            Span::styled("  Worktree:       ", theme::muted_style()),
            Span::styled(&w.worktree, Style::default().fg(theme::PRIMARY)),
        ]),
        Line::from(vec![
            Span::styled("  Social Mode:    ", theme::muted_style()),
            Span::styled(
                w.powers.social_mode.label(),
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Warden Secrets: ", theme::muted_style()),
            Span::styled(".env & ~/.ssh DENIED by default", theme::coral_style()),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  Press [Enter] or [y] to save to quel.db and spawn live in Sidebar.",
            theme::emerald_style().add_modifier(Modifier::BOLD),
        )),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}
