pub mod connect;
pub mod folder_picker;
pub mod lessons;
pub mod markdown;
pub mod phase1;
pub mod phase3;
pub mod phase4;
pub mod wizard;

use crate::app::{App, ComposerPopupKind, FocusPane, SidebarNode};
use crate::theme;
use quel_core::{PoolState, Screen};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Padding, Paragraph, Wrap};

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Paragraph::new("").style(theme::base_style()), area);

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Quiet minimal top bar
            Constraint::Min(10),   // Main workspace (Sidebar | Stage + Chat Bar)
        ])
        .split(area);

    render_top_bar(frame, app, root[0]);

    let right_col = if app.sidebar_open {
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(24), Constraint::Min(44)])
            .split(root[1]);
        app.sidebar_rect.set(Some(body[0]));
        render_sidebar(frame, app, body[0]);
        body[1]
    } else {
        app.sidebar_rect.set(None);
        root[1]
    };

    // Right column: Main Stage (top) + AGY-style Double-Hairline Chat Bar (bottom)
    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(8),    // Stage (or Split PTY)
            Constraint::Length(5), // Double-hairline chat bar + right-bottom @bot · model · effort
        ])
        .split(right_col);

    app.main_rect.set(Some(right_rows[0]));
    app.composer_rect.set(Some(right_rows[1]));

    if app.split_pty_open && !matches!(app.state.screen, Screen::Pty { .. }) {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
            .split(right_rows[0]);
        render_main_stage(frame, app, split[0]);
        phase3::render_pty_pane(frame, app, split[1], false);
    } else {
        render_main_stage(frame, app, right_rows[0]);
    }

    render_composer(frame, app, right_rows[1]);

    // Floating rounded overlays (help_open drawn LAST so z-order matches input priority)
    if app.slash_popup_open {
        render_slash_popup(frame, app, right_rows[1]);
    }
    if let Some(w) = &app.wizard {
        wizard::render_create_bot_modal(frame, w, area, &app.btn_wizard_browse);
    } else {
        app.btn_wizard_browse.set(None);
    }
    if let Some(sw) = &app.skill_wizard {
        connect::render_create_skill_modal(frame, sw, area);
    }
    if let Some(sch) = &app.schedule_wizard {
        connect::render_schedule_modal(frame, sch, area);
    }
    if let Some(mc) = &app.mcp_connect_modal {
        connect::render_mcp_connect_modal(frame, mc, area);
    }
    if let Some(fp) = &app.folder_picker {
        folder_picker::render_folder_picker_modal(
            frame,
            fp,
            area,
            &app.btn_folder_choose,
            &app.folder_list_rect,
        );
    } else {
        app.btn_folder_choose.set(None);
        app.folder_list_rect.set(None);
    }
    if app.help_open {
        render_help_modal(frame, area);
    }
}

fn render_top_bar(frame: &mut Frame, app: &App, area: Rect) {
    let pending = app.pending_approvals();
    let screen_title = match &app.state.screen {
        Screen::Entry => "",
        Screen::TeamChat => "team",
        Screen::DirectChat { bot_handle } => bot_handle.as_str(),
        Screen::Approve => "approvals",
        Screen::Pty { .. } => "pty",
        Screen::Board => "board",
        Screen::Vault => "vault",
        Screen::Plugins => "mcp",
        Screen::Skills => "skills",
        Screen::Workflows => "workflows",
        Screen::MarketYourself => "growth",
        Screen::DevStudio => "studio",
        Screen::Lab => "lab",
        Screen::Providers => "providers",
        Screen::Settings => "settings",
        Screen::Connect => "connect",
        Screen::Lessons => "lessons",
    };

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    let mut left_spans = vec![
        Span::styled("  quel", theme::amber_bold()),
    ];
    if !screen_title.is_empty() {
        left_spans.push(Span::styled("  ·  ", theme::muted_style()));
        left_spans.push(Span::styled(
            screen_title,
            Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(left_spans)).style(Style::default().bg(theme::BG)),
        cols[0],
    );

    let mut right_spans = Vec::new();
    if pending > 0 {
        right_spans.push(Span::styled(
            format!("● {pending} approve  "),
            theme::amber_bold(),
        ));
    }
    if app.is_busy() {
        let rt = app.active_runtime_label.as_deref().unwrap_or("agent");
        right_spans.push(Span::styled(
            format!("{} {rt} · {:.1}s  ", app.spinner_glyph(), app.elapsed_secs()),
            theme::amber_bold(),
        ));
    } else {
        right_spans.push(Span::styled("● ", theme::emerald_style()));
        right_spans.push(Span::styled("0.0% idle  ", theme::muted_style()));
    }
    frame.render_widget(
        Paragraph::new(Line::from(right_spans).right_aligned()).style(Style::default().bg(theme::BG)),
        cols[1],
    );
}

fn render_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == FocusPane::Sidebar;
    let nodes = app.sidebar_nodes();
    let active_bot = app.resolved_active_bot();

    let items: Vec<ListItem> = nodes
        .iter()
        .enumerate()
        .map(|(idx, node)| {
            let selected = focused && idx == app.sidebar_cursor;
            let row_style = if selected {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::SURFACE)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::PRIMARY)
            };

            let line = match node {
                SidebarNode::Section { id, label } => {
                    let collapsed = app.collapsed_sections.contains(id);
                    let arrow = if collapsed { "▸" } else { "▾" };
                    let extra = if *id == "projects" { "  [+]" } else { "" };
                    Line::from(vec![
                        Span::styled(
                            format!(" {arrow} {label}"),
                            if selected {
                                row_style
                            } else {
                                Style::default().fg(theme::MUTED).add_modifier(Modifier::BOLD)
                            },
                        ),
                        Span::styled(extra, theme::amber_bold()),
                    ])
                }
                SidebarNode::Project { name } => Line::from(vec![
                    Span::styled("   ▪ ", theme::muted_style()),
                    Span::styled(name.clone(), row_style),
                ]),
                SidebarNode::Bot { handle, pool } => {
                    let is_active = active_bot.as_deref() == Some(handle.as_str());
                    let dot = match pool {
                        PoolState::Hot => "●",
                        PoolState::Warm => "◐",
                        PoolState::Cold => "○",
                        PoolState::Tier1 => "◆",
                    };
                    let handle_style = if selected || is_active {
                        theme::amber_bold()
                    } else {
                        Style::default().fg(theme::PRIMARY)
                    };
                    Line::from(vec![
                        Span::styled(format!("   {dot} "), Style::default().fg(pool_color(*pool))),
                        Span::styled(handle.clone(), handle_style),
                    ])
                }
            };
            ListItem::new(line)
        })
        .collect();

    let border_color = if focused { theme::AMBER } else { theme::BORDER };
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(border_color))
        .padding(Padding::new(1, 1, 1, 0))
        .style(Style::default().bg(theme::BG));

    // Record clickable hit-box for `PROJECTS  [+]` (first row inside sidebar padding)
    app.btn_sidebar_add_project.set(Some(Rect::new(
        area.x.saturating_add(12),
        area.y.saturating_add(1),
        8.min(area.width.saturating_sub(12)),
        1,
    )));
    frame.render_widget(List::new(items).block(block), area);
}

pub fn pool_color(pool: PoolState) -> ratatui::style::Color {
    match pool {
        PoolState::Hot => theme::EMERALD,
        PoolState::Warm => theme::AMBER,
        PoolState::Cold => theme::MUTED,
        PoolState::Tier1 => theme::PROMPT_BLUE,
    }
}

fn render_main_stage(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == FocusPane::Main;
    match &app.state.screen {
        Screen::Entry => phase1::render_entry(frame, app, area, focused),
        Screen::TeamChat => phase1::render_team_chat(frame, app, area, focused),
        Screen::DirectChat { bot_handle } => {
            phase1::render_direct_chat(frame, app, area, bot_handle, focused)
        }
        Screen::Approve => phase3::render_approve(frame, app, area, focused),
        Screen::Pty { .. } => phase3::render_pty_pane(frame, app, area, focused),
        Screen::Board => phase3::render_board(frame, app, area, focused),
        Screen::Vault => phase3::render_vault(frame, app, area, focused),
        Screen::Plugins => phase3::render_plugins(frame, app, area, focused),
        Screen::Skills => phase3::render_skills(frame, app, area, focused),
        Screen::Providers => phase3::render_providers(frame, app, area, focused),
        Screen::Settings => phase3::render_settings(frame, app, area, focused),
        Screen::Workflows => phase4::render_workflows(frame, app, area, focused),
        Screen::MarketYourself => phase4::render_market_yourself(frame, app, area, focused),
        Screen::DevStudio => phase4::render_dev_studio(frame, app, area, focused),
        Screen::Lab => phase4::render_lab(frame, app, area, focused),
        Screen::Connect => connect::render_connect_screen(frame, app, area, focused),
        Screen::Lessons => lessons::render_lessons_screen(frame, app, area, focused),
    }
}

/// Exact AGY CLI-style minimal double-hairline chat bar:
/// ───────────────────────────────────────────────────────────────
/// > message... █
/// ───────────────────────────────────────────────────────────────
/// status / hints                              @bot · model · effort
fn render_composer(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.focus == FocusPane::Composer;
    let inner = Rect::new(
        area.x.saturating_add(2),
        area.y,
        area.width.saturating_sub(4),
        area.height,
    );
    if inner.width < 10 || inner.height < 4 {
        return;
    }

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Top hairline
            Constraint::Length(1), // Input line
            Constraint::Length(1), // Bottom hairline
            Constraint::Length(1), // Quiet status (left) + @bot · model · effort (right)
            Constraint::Min(0),
        ])
        .split(inner);

    let line_color = if focused {
        theme::HAIRLINE_ACTIVE
    } else {
        theme::BORDER
    };
    let rule = "─".repeat(inner.width as usize);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(rule.clone(), Style::default().fg(line_color)))),
        rows[0],
    );

    let raw_text = app.composer_text();
    let display_text = raw_text.replace('\n', " ↵ ");
    let prompt_glyph = Span::styled(
        "> ",
        Style::default()
            .fg(if focused { theme::PROMPT_BLUE } else { theme::MUTED })
            .add_modifier(Modifier::BOLD),
    );
    let input_line = if display_text.is_empty() {
        let placeholder = match app.resolved_active_bot() {
            Some(b) => format!("Message {b}, type @ to switch bot, or / for commands..."),
            None => "Type @ to pick a bot, / for commands, or ask anything...".into(),
        };
        let mut spans = vec![prompt_glyph, Span::styled(placeholder, theme::muted_style())];
        if focused {
            spans.insert(1, Span::styled("█", Style::default().fg(theme::PRIMARY)));
        }
        Line::from(spans)
    } else {
        let mut spans = vec![
            prompt_glyph,
            Span::styled(display_text, Style::default().fg(theme::PRIMARY)),
        ];
        if focused {
            spans.push(Span::styled("█", Style::default().fg(theme::PRIMARY)));
        }
        Line::from(spans)
    };
    let h_scroll = if raw_text.is_empty() {
        0
    } else {
        input_line
            .width()
            .saturating_sub(rows[1].width.saturating_sub(1) as usize)
            .min(u16::MAX as usize) as u16
    };
    frame.render_widget(Paragraph::new(input_line).scroll((0, h_scroll)), rows[1]);

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(rule, Style::default().fg(line_color)))),
        rows[2],
    );

    // Bottom metadata strip: left = quiet toast/hints, right = @bot · model · effort
    let meta = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(rows[3]);

    let default_hint = if app.focus == FocusPane::Main && matches!(app.state.screen, Screen::DirectChat { .. }) {
        "y copy · c code · t thought · G bottom · Tab composer"
    } else {
        "F2 select-text · Ctrl+B sidebar · Tab focus · / cmd"
    };
    let left_text = app.state.status_toast.as_deref().unwrap_or(default_hint);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(left_text, theme::muted_style()))),
        meta[0],
    );

    let mut right_spans = Vec::new();
    if let Some(bot) = app.resolved_active_bot() {
        right_spans.push(Span::styled(bot, theme::amber_bold()));
        right_spans.push(Span::styled(" · ", theme::muted_style()));
    } else {
        right_spans.push(Span::styled(&app.active_provider, theme::amber_bold()));
        right_spans.push(Span::styled(" · ", theme::muted_style()));
    }
    right_spans.push(Span::styled(&app.active_model, theme::muted_style()));
    right_spans.push(Span::styled(" · ", theme::muted_style()));
    right_spans.push(Span::styled(&app.active_effort, theme::muted_style()));
    frame.render_widget(
        Paragraph::new(Line::from(right_spans).right_aligned()),
        meta[1],
    );
}

fn render_slash_popup(frame: &mut Frame, app: &App, composer_area: Rect) {
    let options = app.active_popup_options();
    let max_h = composer_area.y.saturating_sub(1).max(3);
    let height = ((options.len().clamp(1, 10) as u16) + 2).min(max_h);
    let width = composer_area.width.saturating_sub(4).min(74);
    let y = composer_area.y.saturating_sub(height).max(1);
    let popup_area = Rect::new(composer_area.x + 2, y, width, height);

    let popup_title = match app.popup_kind {
        ComposerPopupKind::Slash => "Commands",
        ComposerPopupKind::AtTrigger => "Select Bot or Control (@)",
        ComposerPopupKind::Skill => "Attach Skill ($)",
        ComposerPopupKind::Provider => "Provider",
        ComposerPopupKind::Model => "Model",
        ComposerPopupKind::Effort => "Effort",
    };

    frame.render_widget(Clear, popup_area);
    let items: Vec<ListItem> = if options.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "  (no matches)",
            theme::muted_style(),
        )))]
    } else {
        let start = app.slash_selected.saturating_sub(9);
        options
            .iter()
            .enumerate()
            .skip(start)
            .take(10)
            .map(|(idx, opt)| {
                let sel = idx == app.slash_selected;
                let val_style = if sel {
                    theme::amber_bold()
                } else {
                    Style::default().fg(theme::PRIMARY)
                };
                let marker = if sel { "▸ " } else { "  " };
                ListItem::new(Line::from(vec![
                    Span::styled(marker, val_style),
                    Span::styled(format!("{:<22}", opt.value), val_style),
                    Span::styled(opt.hint.clone(), theme::muted_style()),
                ]))
            })
            .collect()
    };

    let list = List::new(items).block(theme::modal_block(popup_title));
    frame.render_widget(list, popup_area);
}

fn render_help_modal(frame: &mut Frame, area: Rect) {
    let modal = centered_rect(68, 76, area);
    frame.render_widget(Clear, modal);

    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Ctrl+B           ", theme::amber_bold()),
            Span::raw("Toggle Bots & Projects sidebar"),
        ]),
        Line::from(vec![
            Span::styled("  Tab / Shift+Tab  ", theme::amber_bold()),
            Span::raw("Cycle focus: Sidebar → Main → Chat Bar"),
        ]),
        Line::from(vec![
            Span::styled("  /  and  @  and  $ ", theme::amber_bold()),
            Span::raw("Commands · Select @bot / @model · Attach $skill"),
        ]),
        Line::from(vec![
            Span::styled("  Ctrl+P           ", theme::amber_bold()),
            Span::raw("Toggle live Split PTY pane"),
        ]),
        Line::from(vec![
            Span::styled("  y / n / d        ", theme::amber_bold()),
            Span::raw("Approve / Reject / Full Diff"),
        ]),
        Line::from(""),
        Line::from(Span::styled("  Slash Commands", theme::muted_style().add_modifier(Modifier::BOLD))),
    ];

    for cmd in quel_core::SLASH_COMMANDS {
        lines.push(Line::from(vec![
            Span::styled(format!("  {:<18}", cmd.name), theme::emerald_style()),
            Span::styled(cmd.description, Style::default().fg(theme::PRIMARY)),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Press Esc or ? to close",
        theme::muted_style(),
    )));

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::modal_block("Help (?)"))
            .wrap(Wrap { trim: false }),
        modal,
    );
}

pub fn word_wrapped_line_count(lines: &[Line<'_>], width: u16) -> usize {
    let max_w = width.max(1) as usize;
    let mut total = 0usize;
    for line in lines {
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        if text.is_empty() {
            total += 1;
            continue;
        }
        let mut row_count = 1usize;
        let mut col = 0usize;
        for segment in text.split_inclusive(|c: char| c.is_whitespace()) {
            let seg_w = segment.chars().count();
            if col > 0 && col + seg_w > max_w {
                row_count += 1;
                col = 0;
            }
            if seg_w > max_w {
                let extra = (seg_w - 1) / max_w;
                row_count += extra;
                col = seg_w - extra * max_w;
            } else {
                col += seg_w;
            }
        }
        total += row_count;
    }
    total
}

pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}
