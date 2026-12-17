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

    if app.split_pty_open
        && !matches!(
            app.state.screen,
            Screen::Pty { .. } | Screen::Playground { .. }
        )
    {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
            .split(right_rows[0]);
        app.main_rect.set(Some(split[0]));
        render_main_stage(frame, app, split[0]);
        capture_main_pane_and_highlight_selection(frame, app, split[0]);
        phase3::render_pty_pane(frame, app, split[1], false);
    } else {
        render_main_stage(frame, app, right_rows[0]);
        capture_main_pane_and_highlight_selection(frame, app, right_rows[0]);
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
    if let Some(prompt) = &app.provider_auth_prompt {
        render_provider_auth_modal(frame, prompt, area);
    }
    if let Some(req) = &app.pending_exec_approval {
        render_exec_approval_modal(frame, req, area);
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

/// Snapshot the rendered plain text strictly inside `main_rect` (never including sidebar or composer)
/// for mouse click-and-drag copy, and visually highlight any active drag selection.
fn capture_main_pane_and_highlight_selection(frame: &mut Frame, app: &App, main_rect: Rect) {
    let buf = frame.buffer_mut();
    let mut lines = Vec::with_capacity(main_rect.height as usize);
    let sel_norm = app
        .mouse_selection
        .filter(|s| s.is_non_empty())
        .map(|s| s.normalized());

    for row in main_rect.y..main_rect.y.saturating_add(main_rect.height) {
        let mut line = String::with_capacity(main_rect.width as usize);
        for col in main_rect.x..main_rect.x.saturating_add(main_rect.width) {
            if let Some(cell) = buf.cell_mut((col, row)) {
                line.push_str(cell.symbol());
                if let Some(((r0, c0), (r1, c1))) = sel_norm {
                    let in_sel = (row > r0 || (row == r0 && col >= c0))
                        && (row < r1 || (row == r1 && col <= c1));
                    if in_sel {
                        cell.set_style(
                            Style::default()
                                .bg(theme::AMBER)
                                .fg(theme::BG)
                                .add_modifier(Modifier::BOLD),
                        );
                    }
                }
            }
        }
        lines.push(line.trim_end().to_string());
    }
    *app.main_pane_rendered_lines.borrow_mut() = lines;
}

fn render_top_bar(frame: &mut Frame, app: &App, area: Rect) {
    let pending = app.pending_approvals();
    let screen_title = match &app.state.screen {
        Screen::Entry => "",
        Screen::TeamChat => "team",
        Screen::DirectChat { bot_handle } => bot_handle.as_str(),
        Screen::Approve => "approvals",
        Screen::Pty { .. } => "pty",
        Screen::Playground { .. } => "playground",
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

    let mut left_spans = vec![Span::styled("  quel", theme::amber_bold())];
    if let Some(proj) = app.active_project() {
        left_spans.push(Span::styled("  ·  ", theme::muted_style()));
        left_spans.push(Span::styled(
            format!("▪ {}", proj.name),
            theme::emerald_style().add_modifier(Modifier::BOLD),
        ));
    }
    if !screen_title.is_empty() {
        left_spans.push(Span::styled("  ·  ", theme::muted_style()));
        left_spans.push(Span::styled(
            screen_title,
            Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD),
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
    if app.warden_ready == Some(false) {
        right_spans.push(Span::styled(
            format!("{}  ", quel_core::UNSANDBOXED_BANNER),
            theme::amber_bold(),
        ));
    }
    if let Some(pool) = &app.pool {
        let (hot, warm, cold, rss) = pool.summary(&app.state.bots);
        right_spans.push(Span::styled(
            format!("{hot}● {warm}◐ {cold}○ · {rss:.0} MiB  "),
            theme::muted_style(),
        ));
    }
    if app.is_busy() {
        let (rt, elapsed) = app.active_run_summary();
        right_spans.push(Span::styled(
            format!("{} {rt} · {elapsed:.1}s  ", app.spinner_glyph()),
            theme::amber_bold(),
        ));
    } else {
        right_spans.push(Span::styled("● ", theme::emerald_style()));
        right_spans.push(Span::styled("0.0% idle  ", theme::muted_style()));
    }
    frame.render_widget(
        Paragraph::new(Line::from(right_spans).right_aligned())
            .style(Style::default().bg(theme::BG)),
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
                                Style::default()
                                    .fg(theme::MUTED)
                                    .add_modifier(Modifier::BOLD)
                            },
                        ),
                        Span::styled(extra, theme::amber_bold()),
                    ])
                }
                SidebarNode::Project { name } => {
                    let is_active_proj = app.active_project().is_some_and(|p| p.name == *name);
                    let proj_style = if selected || is_active_proj {
                        theme::emerald_style().add_modifier(Modifier::BOLD)
                    } else {
                        row_style
                    };
                    Line::from(vec![
                        Span::styled(
                            if is_active_proj { "   ▸ " } else { "   ▪ " },
                            if is_active_proj {
                                theme::emerald_style()
                            } else {
                                theme::muted_style()
                            },
                        ),
                        Span::styled(name.clone(), proj_style),
                    ])
                }
                SidebarNode::Bot { handle, pool } => {
                    let is_active = active_bot.as_deref() == Some(handle.as_str());
                    let is_working = app.is_bot_working(handle);
                    let is_unread = app.is_bot_unread(handle);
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
                    let mut spans = vec![
                        Span::styled(format!("   {dot} "), Style::default().fg(pool_color(*pool))),
                        Span::styled(handle.clone(), handle_style),
                    ];
                    let rss = app
                        .state
                        .bots
                        .iter()
                        .find(|b| b.handle == *handle)
                        .map_or(0.0, |b| b.rss_mib);
                    if is_working {
                        spans.push(Span::styled(
                            format!(" {} Working", app.spinner_glyph()),
                            theme::amber_bold(),
                        ));
                        if rss > 0.0 {
                            spans
                                .push(Span::styled(format!(" {rss:.0} MiB"), theme::muted_style()));
                        }
                    } else if is_unread {
                        spans.push(Span::styled(
                            " •",
                            theme::emerald_style().add_modifier(Modifier::BOLD),
                        ));
                    }
                    Line::from(spans)
                }
                SidebarNode::Playground {
                    session_id,
                    title,
                    alive,
                    unread,
                } => {
                    let is_active = app.active_playground_id() == Some(session_id.as_str());
                    let dot_style = if *alive {
                        theme::emerald_style()
                    } else {
                        theme::muted_style()
                    };
                    let title_style = if selected || is_active {
                        theme::amber_bold()
                    } else {
                        Style::default().fg(theme::PRIMARY)
                    };
                    let mut spans = vec![
                        Span::styled(if *alive { "   ● " } else { "   ○ " }, dot_style),
                        Span::styled(title.clone(), title_style),
                    ];
                    if *unread {
                        spans.push(Span::styled(" •", theme::amber_bold()));
                    }
                    Line::from(spans)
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
        Screen::Playground { session_id } => {
            render_playground_stage(frame, app, session_id, area, focused)
        }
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
/// > ───────────────────────────────────────────────────────────────
/// > status / hints                              @bot · model · effort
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
        Paragraph::new(Line::from(Span::styled(
            rule.clone(),
            Style::default().fg(line_color),
        ))),
        rows[0],
    );

    let raw_text = app.composer_text();
    let display_text = raw_text.replace('\n', " ↵ ");
    let prompt_glyph = Span::styled(
        "> ",
        Style::default()
            .fg(if focused {
                theme::PROMPT_BLUE
            } else {
                theme::MUTED
            })
            .add_modifier(Modifier::BOLD),
    );
    let input_line = if display_text.is_empty() {
        let placeholder = match app.resolved_active_bot() {
            Some(b) => format!("Message {b}, type @ to switch bot, or / for commands..."),
            None => "Type @ to pick a bot, / for commands, or ask anything...".into(),
        };
        let mut spans = vec![
            prompt_glyph,
            Span::styled(placeholder, theme::muted_style()),
        ];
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
        Paragraph::new(Line::from(Span::styled(
            rule,
            Style::default().fg(line_color),
        ))),
        rows[2],
    );

    // Bottom metadata strip: left = quiet toast/hints, right = @bot · model · effort
    let meta = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(rows[3]);

    let default_hint =
        if app.focus == FocusPane::Main && matches!(app.state.screen, Screen::DirectChat { .. }) {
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
    right_spans.push(Span::styled(" · ", theme::muted_style()));
    let perm_style = match app.permission_mode {
        quel_core::PermissionMode::Plan => theme::muted_style(),
        quel_core::PermissionMode::ApproveEdits => theme::amber_bold(),
        quel_core::PermissionMode::Auto => theme::emerald_style().add_modifier(Modifier::BOLD),
        quel_core::PermissionMode::Full => theme::coral_style().add_modifier(Modifier::BOLD),
    };
    right_spans.push(Span::styled(
        format!("[{}]", app.permission_mode.label()),
        perm_style,
    ));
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

    let popup_title: String = match app.popup_kind {
        ComposerPopupKind::Slash => "Commands".into(),
        ComposerPopupKind::AtTrigger => "Select Bot or Control (@)".into(),
        ComposerPopupKind::Skill => "Attach Skill ($)".into(),
        ComposerPopupKind::Provider => "Provider".into(),
        ComposerPopupKind::Model => {
            let (matched, total) = app.model_popup_counts();
            match app.model_popup_query() {
                Some(q) if !q.is_empty() => {
                    format!("Model · \"{q}\" ({matched} / {total} models · ↑↓ PgUp/PgDn)")
                }
                _ => format!("Model ({matched} / {total} models · type to filter · ↑↓ PgUp/PgDn)"),
            }
        }
        ComposerPopupKind::Effort => "Effort".into(),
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

    let list = List::new(items).block(theme::modal_block(&popup_title));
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
        Line::from(Span::styled(
            "  Slash Commands",
            theme::muted_style().add_modifier(Modifier::BOLD),
        )),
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

/// Global floating masked API-key / token prompt bar (works from /dev-studio, /providers, and chat).
fn render_provider_auth_modal(
    frame: &mut Frame,
    prompt: &crate::app::ProviderAuthPrompt,
    area: Rect,
) {
    let spec = quel_core::provider_auth_spec(prompt.provider);
    let needs_secondary = spec.auth_kind == quel_core::ProviderAuthKind::DeepLinkApiKeyAndAccountId;
    let modal_h = if needs_secondary { 14 } else { 12 };
    let modal_w = area.width.saturating_sub(8).clamp(54, 88);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);

    let masked = "•".repeat(prompt.masked_input.chars().count());
    let key_cursor = if !prompt.editing_secondary { "█" } else { "" };
    let sec_cursor = if prompt.editing_secondary { "█" } else { "" };

    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Get Key Link: ", theme::muted_style()),
            Span::styled(
                spec.deep_link_url,
                Style::default()
                    .fg(theme::AMBER)
                    .add_modifier(Modifier::UNDERLINED | Modifier::BOLD),
            ),
        ]),
        Line::from(Span::styled(
            format!("  Status:       {}", prompt.status_line),
            theme::muted_style(),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                if !prompt.editing_secondary {
                    "▸ "
                } else {
                    "  "
                },
                theme::amber_bold(),
            ),
            Span::styled(
                "API Key / Token: ",
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if masked.is_empty() {
                    format!("({}){key_cursor}", spec.key_hint)
                } else {
                    format!("{masked}{key_cursor}")
                },
                if masked.is_empty() {
                    theme::muted_style()
                } else {
                    theme::emerald_style().add_modifier(Modifier::BOLD)
                },
            ),
        ]),
    ];

    if needs_secondary {
        lines.push(Line::from(vec![
            Span::styled(
                if prompt.editing_secondary {
                    "▸ "
                } else {
                    "  "
                },
                theme::amber_bold(),
            ),
            Span::styled(
                "Account ID (32-hex): ",
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if prompt.secondary_input.is_empty() {
                    format!("(auto-detected via wrangler or paste){sec_cursor}")
                } else {
                    format!("{}{sec_cursor}", prompt.secondary_input)
                },
                if prompt.secondary_input.is_empty() {
                    theme::muted_style()
                } else {
                    theme::emerald_style()
                },
            ),
        ]));
    }

    lines.push(Line::from(""));
    let footer = if needs_secondary {
        "  [Enter] Validate & Save to Keychain · [Tab] Switch Field · [Ctrl+O] Open Link · [Esc] Cancel"
    } else {
        "  [Enter] Validate & Save to Keychain · [Ctrl+O] Open Link in Browser · [Esc] Cancel"
    };
    lines.push(Line::from(Span::styled(footer, theme::muted_style())));

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::modal_block(format!("Connect {}", spec.label)))
            .wrap(Wrap { trim: false }),
        modal,
    );
}

/// Interactive Agent Execution & Command Approval Modal (`approve-edits` mode).
fn render_exec_approval_modal(
    frame: &mut Frame,
    req: &crate::app::PendingExecutionApproval,
    area: Rect,
) {
    let modal_h = 15u16;
    let modal_w = area.width.saturating_sub(8).clamp(56, 88);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);

    let preview: String = req.original_text.chars().take(120).collect();
    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Project:  ", theme::muted_style()),
            Span::styled(
                req.cwd.display().to_string(),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Agent:    ", theme::muted_style()),
            Span::styled(&req.bot_handle, theme::amber_bold()),
            Span::styled(
                format!(" ({} · {})", req.runtime, req.model),
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Task:     ", theme::muted_style()),
            Span::styled(preview, Style::default().fg(theme::PRIMARY)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                "  [y / Enter] ",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Allow Once (grant workspace read/edit/shell for this turn)",
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  [a]         ", theme::emerald_style()),
            Span::styled(
                "Switch to `auto` (auto-approve workspace edits & dev tools)",
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "  [f]         ",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Switch to `full` (unrestricted autonomous execution)",
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  [p]         ", theme::amber_bold()),
            Span::styled(
                "Run in `plan` (read-only analysis, zero edits/commands)",
                Style::default().fg(theme::PRIMARY),
            ),
        ]),
        Line::from(vec![
            Span::styled("  [n / Esc]   ", theme::muted_style()),
            Span::styled("Deny & cancel", theme::muted_style()),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "  Tip: Press Alt+P anytime or run /mode <plan|approve-edits|auto|full>",
            theme::muted_style(),
        )),
    ];

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::modal_block(format!(
                "Approve Agent Execution · {}",
                req.bot_handle
            )))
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

fn render_playground_stage(
    frame: &mut Frame,
    app: &App,
    session_id: &str,
    area: Rect,
    focused: bool,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(3)])
        .split(area);

    // Top Playground Tab Strip: `[1] freebuff ●  [2] shell ●  [+ New]`
    let sessions = app.pty_manager.ordered_sessions();
    let mut tab_spans: Vec<Span> = vec![Span::raw(" ")];
    for (idx, sess) in sessions.iter().enumerate() {
        let is_active = sess.id == session_id;
        let dot = if sess.is_alive() { "●" } else { "○" };
        let label = format!("[{}] {} ", idx + 1, sess.title);
        let style = if is_active {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        tab_spans.push(Span::styled(label, style));
        tab_spans.push(Span::styled(
            dot,
            if sess.is_alive() {
                theme::emerald_style()
            } else {
                theme::muted_style()
            },
        ));
        if sess.is_unread() && !is_active {
            tab_spans.push(Span::styled("•", theme::amber_bold()));
        }
        tab_spans.push(Span::raw("  "));
    }
    tab_spans.push(Span::styled("[+ New: Alt+N]", theme::muted_style()));

    let tab_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(chunks[0]);
    frame.render_widget(
        Paragraph::new(Line::from(tab_spans)).style(Style::default().bg(theme::SURFACE)),
        tab_cols[0],
    );
    let hint = if focused {
        "PTY FOCUSED · Ctrl+G/F2 detach · Ctrl+Shift+W close · Alt+1-9 tabs "
    } else {
        "DETACHED (running) · Ctrl+G/F2 focus PTY · Alt+1-9 tabs "
    };
    frame.render_widget(
        Paragraph::new(
            Line::from(Span::styled(
                hint,
                if focused {
                    theme::emerald_style()
                } else {
                    theme::amber_bold()
                },
            ))
            .right_aligned(),
        )
        .style(Style::default().bg(theme::SURFACE)),
        tab_cols[1],
    );

    let border_style = Style::default().fg(if focused {
        theme::AMBER
    } else {
        theme::BORDER
    });
    if let Some(sess) = app.pty_manager.get(session_id) {
        let title = format!(
            " {} ({}) · {} ",
            sess.title,
            sess.command,
            if sess.is_alive() { "running" } else { "exited" }
        );
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title);
        if let Ok(parser) = sess.parser.lock() {
            let pseudo_term = tui_term::widget::PseudoTerminal::new(parser.screen()).block(block);
            frame.render_widget(pseudo_term, chunks[1]);
        }
    } else {
        let empty = Paragraph::new(
            "  No active playground session. Press Alt+N or run `/pty shell` / `/pty freebuff`.",
        )
        .style(theme::muted_style())
        .block(Block::default().borders(Borders::ALL).border_style(border_style));
        frame.render_widget(empty, chunks[1]);
    }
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
