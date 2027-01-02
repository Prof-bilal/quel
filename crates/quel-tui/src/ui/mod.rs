pub mod connect;
pub mod folder_picker;
pub mod lessons;
pub mod markdown;
pub mod phase1;
pub mod phase3;
pub mod phase4;
pub mod side_panel;
pub mod subagents;
pub mod wizard;

use crate::app::{App, ComposerPopupKind, FocusPane, SidebarNode};
use crate::theme;
use quel_core::{PoolState, Screen};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph, Wrap};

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

    let workspace = root[1];
    let show_left = app.sidebar_open && workspace.width >= 80;
    let show_side_panel = app.side_panel.is_some() && workspace.width >= 90;
    let show_threads =
        !show_side_panel && app.threads_sidebar_visible(workspace.width) && workspace.width >= 100;
    let left_w = App::left_sidebar_width(workspace.width);
    let side_panel_w = ((workspace.width as u32 * 40) / 100).clamp(34, 68) as u16;
    let center_card = if show_left && show_side_panel {
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(left_w),
                Constraint::Length(1),
                Constraint::Min(30),
                Constraint::Length(1),
                Constraint::Length(side_panel_w),
            ])
            .split(workspace);
        app.sidebar_rect.set(Some(body[0]));
        app.threads_sidebar_rect.set(None);
        app.side_panel_rect.set(Some(body[4]));
        clear_threads_hitboxes(app);
        render_sidebar(frame, app, body[0]);
        if let Some(panel) = &app.side_panel {
            side_panel::render_side_panel(frame, app, panel, body[4]);
        }
        body[2]
    } else if show_side_panel {
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(30),
                Constraint::Length(1),
                Constraint::Length(side_panel_w),
            ])
            .split(workspace);
        app.sidebar_rect.set(None);
        app.threads_sidebar_rect.set(None);
        app.side_panel_rect.set(Some(body[2]));
        clear_sidebar_hitboxes(app);
        clear_threads_hitboxes(app);
        if let Some(panel) = &app.side_panel {
            side_panel::render_side_panel(frame, app, panel, body[2]);
        }
        body[0]
    } else if show_left && show_threads {
        app.side_panel_rect.set(None);
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(left_w),
                Constraint::Length(1),
                Constraint::Min(30),
                Constraint::Length(1),
                Constraint::Length(26),
            ])
            .split(workspace);
        app.sidebar_rect.set(Some(body[0]));
        app.threads_sidebar_rect.set(Some(body[4]));
        render_sidebar(frame, app, body[0]);
        render_threads_sidebar(frame, app, body[4]);
        body[2]
    } else if show_left {
        app.side_panel_rect.set(None);
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(left_w),
                Constraint::Length(1),
                Constraint::Min(30),
            ])
            .split(workspace);
        app.sidebar_rect.set(Some(body[0]));
        app.threads_sidebar_rect.set(None);
        clear_threads_hitboxes(app);
        render_sidebar(frame, app, body[0]);
        body[2]
    } else if show_threads {
        app.side_panel_rect.set(None);
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(30),
                Constraint::Length(1),
                Constraint::Length(26),
            ])
            .split(workspace);
        app.sidebar_rect.set(None);
        clear_sidebar_hitboxes(app);
        app.threads_sidebar_rect.set(Some(body[2]));
        render_threads_sidebar(frame, app, body[2]);
        body[0]
    } else {
        app.sidebar_rect.set(None);
        app.threads_sidebar_rect.set(None);
        app.side_panel_rect.set(None);
        clear_sidebar_hitboxes(app);
        clear_threads_hitboxes(app);
        workspace
    };

    // Center Workspace Pane wrapped in a distinct Rounded Card Block.
    let center_border_color = if app.focus == FocusPane::Main || app.focus == FocusPane::Composer {
        theme::HAIRLINE_ACTIVE
    } else {
        theme::BORDER
    };
    let center_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(center_border_color))
        .style(Style::default().bg(theme::BG));
    let right_col = center_block.inner(center_card);
    frame.render_widget(center_block, center_card);

    // Center column vertical stack: Stage + optional Quick-Pick + optional SUB-AGENTS dock + Composer
    let composer_inner_w = right_col.width.saturating_sub(4);
    let input_h = composer_input_height(&app.composer_text(), composer_inner_w.saturating_sub(2));
    let chips_h: u16 = if app.composer_attachments.is_empty() {
        0
    } else {
        1
    };
    let notice_h = composer_notice_lines(app, composer_inner_w).len() as u16;
    let composer_total_h =
        (5 + input_h + chips_h + notice_h).min(right_col.height.saturating_sub(6).max(5));
    let dock_h = app.subagent_dock.as_ref().map_or(0, |d| {
        d.desired_height(right_col.height.saturating_sub(composer_total_h))
    });
    let qp_h = app.quick_pick.as_ref().map_or(0, |qp| {
        qp.desired_height().min(
            right_col
                .height
                .saturating_sub(composer_total_h + dock_h + 4),
        )
    });

    let right_rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(4),                   // Stage (or Split PTY)
            Constraint::Length(qp_h),             // Optional inline Quick-Pick card
            Constraint::Length(dock_h),           // Optional collapsible SUB-AGENTS dock
            Constraint::Length(composer_total_h), // Chips + double-hairline chat bar
        ])
        .split(right_col);

    app.main_rect.set(Some(right_rows[0]));
    app.composer_rect.set(Some(right_rows[3]));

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
        let live_id = app
            .pty_manager
            .focused_session_id()
            .or_else(|| app.pty_manager.session_by_index(0).map(str::to_string));
        if let Some(sid) = live_id {
            render_playground_stage(frame, app, &sid, split[1], false);
        } else {
            phase3::render_pty_pane(frame, app, split[1], false);
        }
    } else {
        render_main_stage(frame, app, right_rows[0]);
        capture_main_pane_and_highlight_selection(frame, app, right_rows[0]);
    }

    if let Some(qp) = &app.quick_pick
        && qp_h > 0
    {
        subagents::render_quick_pick_card(frame, qp, right_rows[1]);
    }
    if let Some(dock) = &app.subagent_dock
        && dock_h > 0
    {
        subagents::render_subagent_dock(frame, dock, right_rows[2]);
    }

    render_composer(frame, app, right_rows[3]);

    // Utility screens float over the chat canvas as centered modals.
    if let Some(modal_screen) = &app.active_modal {
        render_modal_screen(frame, app, modal_screen, area);
    }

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
    if let Some(prompt) = &app.agent_login_prompt {
        render_agent_login_modal(frame, prompt, area);
    }
    if let Some(cmd) = &app.pending_destructive_command {
        render_destructive_confirm_modal(frame, cmd, area);
    }
    if let Some(qs) = &app.pending_quick_spawn {
        render_quick_spawn_modal(frame, &qs.handle, area);
    }
    if app.thread_switcher_open {
        render_thread_switcher_modal(frame, app, area);
    }
    if app.mission_picker_open {
        render_mission_picker_modal(frame, app, area);
    }
    if let Some(card) = &app.btw_card {
        render_btw_card(frame, card, area);
    }
    if let Some(dock) = &app.subagent_dock
        && dock.peek_open
    {
        subagents::render_subagent_peek_modal(frame, dock, area);
    }
    if app.mission_brief_open {
        render_mission_brief_modal(frame, app, area);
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
    if app.command_palette_open {
        render_command_palette(frame, app, area);
    }
}

/// Snapshot the rendered plain text strictly inside `main_rect` (never including sidebar or composer)
/// for mouse click-and-drag copy, and visually highlight any active drag selection.
fn capture_main_pane_and_highlight_selection(frame: &mut Frame, app: &App, main_rect: Rect) {
    // Only snapshot buffer cells when a mouse drag selection is active (avoids per-frame full-pane cloning).
    if app.mouse_selection.is_none() {
        return;
    }
    let buf = frame.buffer_mut();
    let mut lines = Vec::with_capacity(main_rect.height as usize);
    let cur_scroll = app.last_chat_scroll_y.get() as usize;
    let sel_doc = app
        .mouse_selection
        .filter(|s| s.is_non_empty())
        .map(|s| s.normalized_doc(main_rect.y));

    for row in main_rect.y..main_rect.y.saturating_add(main_rect.height) {
        let doc_row = cur_scroll + row.saturating_sub(main_rect.y) as usize;
        let mut line = String::with_capacity(main_rect.width as usize);
        for col in main_rect.x..main_rect.x.saturating_add(main_rect.width) {
            if let Some(cell) = buf.cell_mut((col, row)) {
                line.push_str(cell.symbol());
                if let Some(((r0, c0), (r1, c1))) = sel_doc {
                    let in_sel = (doc_row > r0 || (doc_row == r0 && col >= c0))
                        && (doc_row < r1 || (doc_row == r1 && col <= c1));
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
        Screen::Lab => "lab",
        Screen::Providers => "providers",
        Screen::Settings => "settings",
        Screen::Connect => "connect",
        Screen::Lessons => "lessons",
        Screen::DevStudio => "dev-studio",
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
    let needs_you = app.needs_you_count();
    let board_open = matches!(app.active_modal, Some(Screen::Board));
    if needs_you > 0 && !board_open {
        right_spans.push(Span::styled(
            format!("[!] Needs You ({needs_you}) · /board  "),
            theme::amber_bold(),
        ));
    } else if pending > 0 {
        right_spans.push(Span::styled(
            format!("● {pending} approve  "),
            theme::amber_bold(),
        ));
    }
    if let Some(prev) = &app.preview_server {
        right_spans.push(Span::styled(
            format!("● :{} (/preview)  ", prev.port),
            theme::emerald_style().add_modifier(Modifier::BOLD),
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
        let cache = app
            .cache_hit_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "—".into());
        right_spans.push(Span::styled(
            format!("{hot}● {warm}◐ {cold}○ · {rss:.0} MiB · {cache} cache  "),
            theme::muted_style(),
        ));
    } else if let Some(p) = app.cache_hit_pct {
        right_spans.push(Span::styled(format!("{p}% cache  "), theme::muted_style()));
    } else {
        right_spans.push(Span::styled("—% cache  ", theme::muted_style()));
    }
    if app.session_tokens_used > 0 {
        let tok_label = if app.session_tokens_used >= 1_000 {
            format!("{:.1}k tok", app.session_tokens_used as f64 / 1000.0)
        } else {
            format!("{} tok", app.session_tokens_used)
        };
        right_spans.push(Span::styled(
            format!("{tok_label} · ${:.3}  ", app.session_cost_usd),
            theme::amber_bold(),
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

fn clear_sidebar_hitboxes(app: &App) {
    app.btn_sidebar_add_project.set(None);
    app.btn_sidebar_add_bot.set(None);
    app.btn_bot_edit.set(None);
    app.btn_bot_delete.set(None);
    app.bot_card_rects.borrow_mut().clear();
    app.pty_row_rects.borrow_mut().clear();
    app.pty_panel_rect.set(None);
}

fn clear_threads_hitboxes(app: &App) {
    app.btn_threads_add.set(None);
    app.thread_row_rects.borrow_mut().clear();
}

pub(crate) fn ellipsize_chars(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

fn render_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    clear_sidebar_hitboxes(app);
    let focused = app.focus == FocusPane::Sidebar;
    let border_color = if focused { theme::AMBER } else { theme::BORDER };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme::BG));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let pty_budget = ((inner.height as u32 * 35) / 100) as u16;
    let pty_h = pty_budget
        .max(5)
        .min(inner.height.saturating_sub(10))
        .max(1);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(10), Constraint::Length(pty_h)])
        .split(inner);

    render_projects_and_bots(frame, app, chunks[0], focused);
    render_pty_panel(frame, app, chunks[1], focused);
}

fn plus_hitbox(label_x: u16, label_y: u16, label_w: u16) -> Rect {
    Rect::new(label_x.saturating_add(label_w), label_y, 4, 1)
}

fn render_projects_and_bots(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let nodes = app.sidebar_nodes();
    let active_bot = app.resolved_active_bot();
    let mut y = area.y;
    let max_y = area.y.saturating_add(area.height);

    for (idx, node) in nodes.iter().enumerate() {
        if y >= max_y {
            break;
        }
        let selected = focused && idx == app.sidebar_cursor;
        match node {
            SidebarNode::Playground { .. } => {}
            SidebarNode::Section { id, label } => {
                if *id == "playgrounds" {
                    continue;
                }
                let collapsed = app.collapsed_sections.contains(id);
                let arrow = if collapsed { "▸" } else { "▾" };
                let plus = " [+]";
                let header = format!("{arrow} {label}");
                let style = if selected {
                    theme::amber_bold()
                } else {
                    Style::default()
                        .fg(theme::MUTED)
                        .add_modifier(Modifier::BOLD)
                };
                let row = Rect::new(area.x, y, area.width, 1);
                frame.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(format!(" {header}"), style),
                        Span::styled(plus, theme::amber_bold()),
                    ])),
                    row,
                );
                let header_w = 1u16.saturating_add(header.chars().count() as u16);
                let plus_r = plus_hitbox(area.x, y, header_w);
                if *id == "projects" {
                    app.btn_sidebar_add_project.set(Some(plus_r));
                } else if *id == "bots" {
                    app.btn_sidebar_add_bot.set(Some(plus_r));
                }
                y = y.saturating_add(1);
            }
            SidebarNode::Project { name } => {
                let is_active_proj = app.active_project().is_some_and(|p| p.name == *name);
                let proj_style = if selected || is_active_proj {
                    theme::emerald_style().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::PRIMARY)
                };
                let row = Rect::new(area.x, y, area.width, 1);
                frame.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(
                            if is_active_proj { "  ▸ " } else { "  ▪ " },
                            if is_active_proj {
                                theme::emerald_style()
                            } else {
                                theme::muted_style()
                            },
                        ),
                        Span::styled(ellipsize_chars(name, 20), proj_style),
                    ])),
                    row,
                );
                y = y.saturating_add(1);
            }
            SidebarNode::Bot { handle, pool } => {
                if y.saturating_add(1) >= max_y {
                    break;
                }
                let card = Rect::new(area.x, y, area.width, 2.min(max_y.saturating_sub(y)));
                render_bot_card(
                    frame,
                    app,
                    card,
                    handle,
                    *pool,
                    selected,
                    active_bot.as_deref() == Some(handle.as_str()),
                );
                app.bot_card_rects.borrow_mut().push((card, handle.clone()));
                y = y.saturating_add(2);
            }
        }
    }
}

fn render_bot_card(
    frame: &mut Frame,
    app: &App,
    area: Rect,
    handle: &str,
    pool: PoolState,
    selected: bool,
    is_active: bool,
) {
    let bg = if is_active {
        theme::BOT_ACTIVE_BG
    } else if selected {
        theme::BOT_HOVER_BG
    } else {
        theme::BG
    };
    let accent = if is_active {
        theme::BOT_ACTIVE_BORDER
    } else if selected {
        theme::AMBER
    } else {
        theme::BORDER
    };
    let block = Block::default()
        .borders(Borders::LEFT)
        .border_style(Style::default().fg(accent))
        .style(Style::default().bg(bg));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let bot_obj = app.state.bots.iter().find(|b| b.handle == handle);
    let avatar = bot_obj.map(|b| b.resolved_avatar()).unwrap_or("🤖");
    let avatar_color = bot_obj.map(bot_avatar_color).unwrap_or(theme::PRIMARY);
    let is_borrowed = app
        .subagent_dock
        .as_ref()
        .is_some_and(|d| d.is_bot_borrowed(handle));
    let dot = if is_borrowed {
        "●"
    } else {
        match pool {
            PoolState::Hot => "●",
            PoolState::Warm => "◐",
            PoolState::Cold => "○",
            PoolState::Tier1 => "◆",
        }
    };
    let dot_color = if is_borrowed {
        theme::AMBER
    } else {
        pool_color(pool)
    };
    let shown = ellipsize_chars(handle, 17);
    let show_actions = selected || (is_active && app.focus != FocusPane::Sidebar);
    let handle_style = if selected || is_active {
        theme::amber_bold().bg(bg)
    } else {
        Style::default().fg(theme::PRIMARY).bg(bg)
    };

    let mut line1 = vec![
        Span::styled(format!("{dot} "), Style::default().fg(dot_color).bg(bg)),
        Span::styled(
            format!("{avatar} "),
            Style::default().fg(avatar_color).bg(bg),
        ),
        Span::styled(shown, handle_style),
    ];
    if show_actions && inner.width >= 10 {
        line1.push(Span::styled(" ", Style::default().bg(bg)));
        line1.push(Span::styled("[e]", theme::muted_style().bg(bg)));
        line1.push(Span::styled(
            "[x]",
            Style::default().fg(theme::DANGER_SUBTLE).bg(bg),
        ));
        let action_y = inner.y;
        let x_end = inner.x.saturating_add(inner.width);
        app.btn_bot_delete.set(Some(Rect::new(
            x_end.saturating_sub(3),
            action_y,
            3.min(inner.width),
            1,
        )));
        app.btn_bot_edit.set(Some(Rect::new(
            x_end.saturating_sub(6),
            action_y,
            3.min(inner.width),
            1,
        )));
    }

    let row1 = Rect::new(inner.x, inner.y, inner.width, 1.min(inner.height));
    frame.render_widget(Paragraph::new(Line::from(line1)), row1);

    if inner.height < 2 {
        return;
    }
    let is_working = app.is_bot_working(handle);
    let queued_status = app.queued_bot_status(handle);
    let is_unread = app.is_bot_unread(handle);
    let rss = bot_obj.map_or(0.0, |b| b.rss_mib);
    let provider = bot_obj
        .map(|b| {
            if !b.provider.trim().is_empty() {
                b.provider.as_str()
            } else {
                b.runtime.as_str()
            }
        })
        .unwrap_or("");
    let model = bot_obj.map(|b| b.model.as_str()).unwrap_or("");
    let mut meta = if !provider.is_empty() && !model.is_empty() {
        format!("{provider} · {model}")
    } else if !provider.is_empty() {
        provider.to_string()
    } else {
        String::new()
    };
    if let Some((pos, reason)) = queued_status {
        meta = format!("⏳ Queued #{pos} ({reason})");
    } else if is_working {
        meta = format!("{} Working · {meta}", app.spinner_glyph());
    } else if is_unread {
        meta = if meta.is_empty() {
            "unread".into()
        } else {
            format!("unread · {meta}")
        };
    } else if pool == PoolState::Warm {
        meta = if meta.is_empty() {
            "Warm idle".into()
        } else {
            format!("Warm idle · {meta}")
        };
    }
    let mem_badge = app
        .bot_memory_badge(handle)
        .or_else(|| (rss > 0.0).then(|| format!("{rss:.0} MiB")));
    if let Some(badge) = mem_badge {
        meta = if meta.is_empty() {
            badge
        } else {
            format!("{meta} · {badge}")
        };
    }
    if meta.is_empty() {
        meta = bot_obj
            .map(|b| b.status_text.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "idle".into());
    }
    let row2 = Rect::new(inner.x, inner.y.saturating_add(1), inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(
                " {}",
                ellipsize_chars(&meta, inner.width.saturating_sub(1) as usize)
            ),
            theme::muted_style().bg(bg),
        ))),
        row2,
    );
}

fn render_pty_panel(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    app.pty_panel_rect.set(Some(area));
    let title_style = if focused {
        theme::amber_bold()
    } else {
        Style::default()
            .fg(theme::MUTED)
            .add_modifier(Modifier::BOLD)
    };
    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(theme::BORDER))
        .title(" PTY ")
        .title_style(title_style)
        .style(Style::default().bg(theme::BG));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let sessions = app.pty_manager.ordered_sessions();
    if sessions.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " No live sessions",
                theme::muted_style(),
            ))),
            inner,
        );
        return;
    }
    let focused_id = app.pty_manager.focused_session_id();
    let mut y = inner.y;
    let max_y = inner.y.saturating_add(inner.height);
    for sess in sessions {
        if y >= max_y {
            break;
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        let is_active = focused_id.as_deref() == Some(sess.id.as_str())
            || app.active_playground_id() == Some(sess.id.as_str());
        let dot = if sess.is_alive() { "●" } else { "○" };
        let mut spans = vec![
            Span::styled(
                format!(" {dot} "),
                if sess.is_alive() {
                    theme::emerald_style()
                } else {
                    theme::muted_style()
                },
            ),
            Span::styled(
                ellipsize_chars(&sess.title, inner.width.saturating_sub(6) as usize),
                if is_active {
                    theme::amber_bold()
                } else {
                    Style::default().fg(theme::PRIMARY)
                },
            ),
        ];
        if sess.is_unread() && !is_active {
            spans.push(Span::styled(" •", theme::amber_bold()));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), row);
        app.pty_row_rects.borrow_mut().push((row, sess.id.clone()));
        y = y.saturating_add(1);
    }
}

fn render_threads_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    clear_threads_hitboxes(app);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER))
        .style(Style::default().bg(theme::BG));
    let full_inner = block.inner(area);
    frame.render_widget(block, area);

    let abilities_h = if full_inner.height >= 12 {
        5
    } else {
        3.min(full_inner.height)
    };
    let vsplit = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(abilities_h)])
        .split(full_inner);
    let inner = vsplit[0];
    subagents::render_abilities_strip(frame, &app.active_abilities, vsplit[1]);

    let header = Rect::new(inner.x, inner.y, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " THREADS",
                Style::default()
                    .fg(theme::MUTED)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [+]", theme::amber_bold()),
        ])),
        header,
    );
    app.btn_threads_add.set(Some(plus_hitbox(
        inner.x, inner.y, 8, // " THREADS" width
    )));

    let list_area = Rect::new(
        inner.x,
        inner.y.saturating_add(1),
        inner.width,
        inner.height.saturating_sub(1),
    );
    let bot = app.resolved_active_bot();
    if app.workspace_threads.is_empty() {
        let handle = bot.as_deref().unwrap_or("this bot");
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!(" No threads for {handle}."),
                    theme::muted_style(),
                )),
                Line::from(Span::styled(
                    " Press [+] to start one.",
                    theme::muted_style(),
                )),
            ]),
            list_area,
        );
        return;
    }

    let mut y = list_area.y;
    let max_y = list_area.y.saturating_add(list_area.height);
    for (idx, thread) in app.workspace_threads.iter().enumerate() {
        if y.saturating_add(1) >= max_y {
            break;
        }
        let row = Rect::new(
            list_area.x,
            y,
            list_area.width,
            2.min(max_y.saturating_sub(y)),
        );
        let is_active = idx == app.active_thread_idx;
        let bg = if is_active {
            theme::BOT_ACTIVE_BG
        } else {
            theme::BG
        };
        let title_style = if is_active {
            theme::amber_bold().bg(bg)
        } else {
            Style::default().fg(theme::PRIMARY).bg(bg)
        };
        let group = if !thread.mission_task_id.is_empty() {
            "mission"
        } else if !thread.parent_thread_id.is_empty() {
            thread.thread_kind.as_str()
        } else {
            "main"
        };
        let indent = if thread.parent_thread_id.is_empty() {
            String::new()
        } else {
            "└─ ".into()
        };
        let title = ellipsize_chars(
            &format!("{indent}{group} · {}", thread.title),
            list_area.width.saturating_sub(4) as usize,
        );
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!(" #{} ", idx + 1), title_style),
                Span::styled(title, title_style),
            ]))
            .style(Style::default().bg(bg)),
            Rect::new(row.x, row.y, row.width, 1),
        );
        if row.height >= 2 {
            let key = thread.id.clone();
            let n = app
                .thread_messages_cache
                .get(&key)
                .map(|m| m.len())
                .unwrap_or(0);
            let owner = ellipsize_chars(&thread.default_bot_handle, 10);
            let mut meta = format!("{n} msgs · {owner}");
            if thread.thread_kind == "fork" {
                meta.push_str(" · fork");
            } else if thread.thread_kind == "btw" {
                meta.push_str(" · btw");
            }
            if thread.pin_count > 0 {
                meta.push_str(&format!(" · {} pin", thread.pin_count));
            }
            if !thread.compacted_summary.is_empty() {
                meta.push_str(" · compact");
            }
            if !thread.mission_task_id.is_empty() {
                meta.push_str(" · ");
                meta.push_str(&ellipsize_chars(&thread.mission_task_id, 8));
            }
            if is_active && let Some(need) = app.needs_you_label() {
                meta.push_str(" · ");
                meta.push_str(&need);
            }
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(
                        "  {}",
                        ellipsize_chars(&meta, row.width.saturating_sub(2) as usize)
                    ),
                    theme::muted_style().bg(bg),
                ))),
                Rect::new(row.x, row.y.saturating_add(1), row.width, 1),
            );
        }
        app.thread_row_rects.borrow_mut().push((row, idx));
        y = y.saturating_add(2);
    }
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
    render_screen(frame, app, &app.state.screen, area, focused);
}

fn render_screen(frame: &mut Frame, app: &App, screen: &Screen, area: Rect, focused: bool) {
    match screen {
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
        Screen::DevStudio => phase4::render_dev_studio(frame, app, area, focused),
        Screen::Lab => phase4::render_lab(frame, app, area, focused),
        Screen::Connect => connect::render_connect_screen(frame, app, area, focused),
        Screen::Lessons => lessons::render_lessons_screen(frame, app, area, focused),
    }
}

fn modal_screen_title(screen: &Screen) -> &'static str {
    match screen {
        Screen::Skills => "Skills",
        Screen::Plugins => "Plugins",
        Screen::Providers => "Providers",
        Screen::Settings => "Settings",
        Screen::Vault => "Vault",
        Screen::Workflows => "Workflows",
        Screen::DevStudio => "Dev Studio",
        Screen::Connect => "Connect",
        Screen::Board => "Board",
        Screen::Lessons => "Lessons",
        _ => "Screen",
    }
}

fn centered_modal_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let w = ((area.width as u32 * percent_x as u32) / 100) as u16;
    let h = ((area.height as u32 * percent_y as u32) / 100) as u16;
    let w = w.max(4.min(area.width)).min(area.width);
    let h = h.max(4.min(area.height)).min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

fn render_modal_screen(frame: &mut Frame, app: &App, screen: &Screen, area: Rect) {
    let modal_area = centered_modal_rect(86, 84, area);
    frame.render_widget(Clear, modal_area);
    let title = format!("{} [Esc to close] ", modal_screen_title(screen));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER))
        .style(Style::default().bg(theme::BG).fg(theme::PRIMARY))
        .title_top(Line::from(Span::styled(title, theme::amber_bold())).right_aligned());
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);
    if inner.width > 0 && inner.height > 0 {
        render_screen(frame, app, screen, inner, true);
    }
}

fn render_command_palette(frame: &mut Frame, app: &App, area: Rect) {
    let width = area.width.saturating_sub(4).clamp(1, 68).min(area.width);
    let height = area.height.saturating_sub(4).clamp(1, 14).min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let modal = Rect::new(x, y, width, height);
    frame.render_widget(Clear, modal);

    let items = app.filtered_command_palette_items();
    let mut lines = vec![
        Line::from(vec![
            Span::styled("  > ", theme::amber_bold()),
            Span::styled(
                app.command_palette_query.clone(),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled("█", theme::amber_bold()),
        ]),
        Line::from(""),
    ];
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (no matches)",
            theme::muted_style(),
        )));
    } else {
        let max_rows = height.saturating_sub(4) as usize;
        let start = app
            .command_palette_selected
            .saturating_sub(max_rows.saturating_sub(1));
        for (idx, item) in items.iter().enumerate().skip(start).take(max_rows.max(1)) {
            let sel = idx == app.command_palette_selected;
            let marker = if sel { "▸ " } else { "  " };
            let style = if sel {
                theme::amber_bold()
            } else {
                Style::default().fg(theme::PRIMARY)
            };
            lines.push(Line::from(vec![
                Span::styled(format!("  {marker}"), style),
                Span::styled(item.label.clone(), style),
                Span::styled(format!("  {}", item.hint), theme::muted_style()),
            ]));
        }
    }
    let block = theme::modal_block("Command Palette (Ctrl+K)");
    frame.render_widget(Paragraph::new(lines).block(block), modal);
}

/// Soft-wrap composer text at `inner_width.max(10)` display columns, preserving explicit newlines.
pub fn wrap_composer_lines(text: &str, inner_width: u16) -> Vec<String> {
    use unicode_width::UnicodeWidthChar as _;

    let max_w = (inner_width as usize).max(10);
    let mut out = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut current_w = 0usize;
        let mut last_space_byte: Option<usize> = None;

        for ch in raw_line.chars() {
            let cw = ch.width().unwrap_or(1);
            if current_w + cw > max_w && !current.is_empty() {
                if let Some(sp_idx) = last_space_byte
                    && sp_idx > 0
                {
                    let prefix = current[..sp_idx].to_string();
                    let remainder = current[sp_idx..].trim_start().to_string();
                    out.push(prefix);
                    current = remainder;
                    current_w = current.chars().map(|c| c.width().unwrap_or(1)).sum();
                    last_space_byte = current.rfind(char::is_whitespace);
                } else {
                    out.push(std::mem::take(&mut current));
                    current_w = 0;
                    last_space_byte = None;
                }
            }
            if ch.is_whitespace() {
                last_space_byte = Some(current.len());
            }
            current.push(ch);
            current_w += cw;
        }
        out.push(current);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Auto-grow composer input height from 1 up to 6 lines as text wraps or newlines are added.
/// Status/error toast wrapped to at most 2 lines, shown ABOVE the chat bar
/// (never truncated into the bottom meta row).
fn composer_notice_lines(app: &App, width: u16) -> Vec<String> {
    let Some(raw) = app.state.status_toast.as_deref() else {
        return Vec::new();
    };
    let text = crate::app::sanitize_footer_paths(raw);
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut lines = wrap_composer_lines(&text, width.saturating_sub(2));
    if lines.len() > 2 {
        lines.truncate(2);
        if let Some(last) = lines.last_mut() {
            last.push('…');
        }
    }
    lines
}

pub fn composer_input_height(text: &str, inner_width: u16) -> u16 {
    (wrap_composer_lines(text, inner_width).len().clamp(1, 6)) as u16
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

    let raw_text = app.composer_text();
    let has_chips = !app.composer_attachments.is_empty();
    let chips_h: u16 = if has_chips { 1 } else { 0 };
    let notice_lines = composer_notice_lines(app, inner.width);
    let notice_h = notice_lines.len() as u16;
    let max_input_h = inner
        .height
        .saturating_sub(4 + chips_h + notice_h)
        .clamp(1, 6);
    let wrapped = wrap_composer_lines(&raw_text, inner.width.saturating_sub(2));
    let input_h = (wrapped.len() as u16).clamp(1, max_input_h);

    let mut constraints = Vec::with_capacity(8);
    if notice_h > 0 {
        constraints.push(Constraint::Length(notice_h)); // Status / error notice above chat bar
    }
    if has_chips {
        constraints.push(Constraint::Length(1)); // Attachment chips bar
    }
    constraints.push(Constraint::Length(1)); // Top hairline
    constraints.push(Constraint::Length(input_h)); // Multi-line wrapped input
    constraints.push(Constraint::Length(1)); // Bottom hairline
    constraints.push(Constraint::Length(1)); // Quiet status + @bot · model · effort
    constraints.push(Constraint::Length(1)); // Subtle dim rotating Tips bar
    constraints.push(Constraint::Min(0));

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    let mut row_idx = 0usize;
    if notice_h > 0 {
        let notice_area = rows[row_idx];
        row_idx += 1;
        let lines: Vec<Line> = notice_lines
            .iter()
            .map(|l| {
                Line::from(vec![
                    Span::styled("⚠ ", theme::amber_bold()),
                    Span::styled(l.clone(), Style::default().fg(theme::PRIMARY)),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), notice_area);
    }
    {
        let mut rects = app.attachment_chip_rects.borrow_mut();
        rects.clear();
        if has_chips {
            let chip_area = rows[row_idx];
            row_idx += 1;
            let mut spans = Vec::new();
            let mut x_cursor = chip_area.x;
            for (idx, att) in app.composer_attachments.iter().enumerate() {
                if idx > 0 {
                    spans.push(Span::raw(" "));
                    x_cursor = x_cursor.saturating_add(1);
                }
                let chip_text = format!("[📎 {} ×]", att.label);
                let chip_w = unicode_width::UnicodeWidthStr::width(chip_text.as_str()) as u16;
                rects.push(Rect::new(x_cursor, chip_area.y, chip_w, 1));
                x_cursor = x_cursor.saturating_add(chip_w);
                spans.push(Span::styled(
                    chip_text,
                    Style::default()
                        .fg(theme::PRIMARY)
                        .bg(theme::SURFACE)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            frame.render_widget(Paragraph::new(Line::from(spans)), chip_area);
        }
    }

    let top_hairline_row = rows[row_idx];
    let input_row = rows[row_idx + 1];
    let bottom_hairline_row = rows[row_idx + 2];
    let meta_row = rows[row_idx + 3];
    let tip_row = rows[row_idx + 4];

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
        top_hairline_row,
    );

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
    let rendered_lines: Vec<Line> = if raw_text.is_empty() {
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
        vec![Line::from(spans)]
    } else {
        let last_idx = wrapped.len().saturating_sub(1);
        wrapped
            .iter()
            .enumerate()
            .map(|(i, line_str)| {
                let mut spans = Vec::new();
                if i == 0 {
                    spans.push(prompt_glyph.clone());
                } else {
                    spans.push(Span::raw("  "));
                }
                spans.push(Span::styled(
                    line_str.clone(),
                    Style::default().fg(theme::PRIMARY),
                ));
                if focused && i == last_idx {
                    spans.push(Span::styled("█", Style::default().fg(theme::PRIMARY)));
                }
                Line::from(spans)
            })
            .collect()
    };
    let v_scroll = rendered_lines
        .len()
        .saturating_sub(input_row.height as usize)
        .min(u16::MAX as usize) as u16;
    frame.render_widget(
        Paragraph::new(rendered_lines).scroll((v_scroll, 0)),
        input_row,
    );

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            rule,
            Style::default().fg(line_color),
        ))),
        bottom_hairline_row,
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
    let effective_perm = app.effective_permission_mode();
    let perm_style = match effective_perm {
        quel_core::PermissionMode::Plan => theme::muted_style(),
        quel_core::PermissionMode::Manual => theme::amber_bold(),
        quel_core::PermissionMode::AutoAcceptEdits => {
            theme::emerald_style().add_modifier(Modifier::BOLD)
        }
        quel_core::PermissionMode::FullAccess => theme::coral_style().add_modifier(Modifier::BOLD),
    };
    right_spans.push(Span::styled(
        format!("[{}]", effective_perm.badge_label()),
        perm_style,
    ));
    if app.unsure_mode {
        right_spans.push(Span::styled(" ", theme::muted_style()));
        right_spans.push(Span::styled("[unsure · RO]", theme::amber_bold()));
    }
    if app.allow_unsandboxed {
        right_spans.push(Span::styled(" ", theme::muted_style()));
        right_spans.push(Span::styled(
            "[UNSANDBOXED]",
            theme::coral_style().add_modifier(Modifier::BOLD),
        ));
    } else if app.sandbox_network_mode == quel_core::SandboxNetworkMode::Strict {
        right_spans.push(Span::styled(" ", theme::muted_style()));
        right_spans.push(Span::styled("[strict-net]", theme::amber_bold()));
    }
    let right_line = Line::from(right_spans);
    let right_w = (right_line.width() as u16)
        .min(meta_row.width.saturating_sub(36))
        .max(12);
    let meta = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(16), Constraint::Length(right_w)])
        .split(meta_row);

    let default_hint =
        if app.focus == FocusPane::Main && matches!(app.state.screen, Screen::DirectChat { .. }) {
            "y · Ctrl+R · Ctrl+S subagents"
        } else {
            "Ctrl+B · Ctrl+R · Ctrl+S subagents"
        };
    let max_left = meta[0].width.saturating_sub(1) as usize;
    let studio_ticker = app
        .active_studio_job
        .as_ref()
        .filter(|j| !j.finished)
        .map(|j| crate::app::format_studio_footer_ticker(j, app.spinner_glyph(), max_left));
    // Status/error toasts render above the chat bar (see `composer_notice_lines`).
    let left_text = studio_ticker.as_deref().unwrap_or(default_hint);
    let left_style = if studio_ticker.is_some() {
        theme::amber_bold()
    } else {
        theme::muted_style()
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(left_text, left_style))),
        meta[0],
    );
    frame.render_widget(Paragraph::new(right_line.right_aligned()), meta[1]);

    // Subtle dim 1-line rotating Tips bar
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            app.current_footer_tip(),
            theme::muted_style().add_modifier(Modifier::DIM),
        ))),
        tip_row,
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
        let value_width = options
            .iter()
            .map(|o| o.value.chars().count())
            .max()
            .unwrap_or(0)
            .clamp(22, 38);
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
                let value = if opt.value.chars().count() > value_width {
                    let mut short: String = opt.value.chars().take(value_width - 1).collect();
                    short.push('…');
                    short
                } else {
                    opt.value.clone()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(marker, val_style),
                    Span::styled(format!("{value:<value_width$} "), val_style),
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
            Span::styled("  Ctrl+Shift+T / Ctrl+R  ", theme::amber_bold()),
            Span::raw("Toggle THREADS column"),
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

    for (group, cmds) in quel_core::grouped_commands() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("  {}", group.label()),
            theme::amber_bold(),
        )));
        for cmd in cmds {
            lines.push(Line::from(vec![
                Span::styled(format!("  {:<18}", cmd.name), theme::emerald_style()),
                Span::styled(cmd.description, Style::default().fg(theme::PRIMARY)),
            ]));
        }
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

/// Floating in-Quel browser/device login modal for agent CLIs (`/kiro login`, `/claude login`, ...).
fn render_agent_login_modal(frame: &mut Frame, prompt: &crate::app::AgentLoginPrompt, area: Rect) {
    let modal_h = 15;
    let modal_w = area.width.saturating_sub(8).clamp(56, 94);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);

    let masked = "•".repeat(prompt.input.chars().count());
    let cursor = if prompt.done { "" } else { "█" };
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Status: ", theme::muted_style()),
            Span::styled(
                prompt.status_line.clone(),
                if prompt.done && prompt.ok {
                    theme::emerald_style().add_modifier(Modifier::BOLD)
                } else if prompt.done {
                    Style::default()
                        .fg(theme::CORAL)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::PRIMARY)
                },
            ),
        ]),
    ];
    if let Some(code) = &prompt.user_code {
        lines.push(Line::from(vec![
            Span::styled("  Code:   ", theme::muted_style()),
            Span::styled(
                code.clone(),
                theme::amber_bold().add_modifier(Modifier::UNDERLINED),
            ),
            Span::styled("  (enter this in the browser)", theme::muted_style()),
        ]));
    }
    if let Some(url) = &prompt.auth_url {
        lines.push(Line::from(vec![
            Span::styled("  URL:    ", theme::muted_style()),
            Span::styled(url.clone(), Style::default().fg(theme::AMBER)),
        ]));
    }
    lines.push(Line::from(""));
    if !prompt.done {
        lines.push(Line::from(vec![
            Span::styled("  ▸ ", theme::amber_bold()),
            Span::styled(
                if prompt.paste_code {
                    "Code / Token: "
                } else {
                    "Code (optional): "
                },
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if masked.is_empty() {
                    format!("({}){cursor}", prompt.input_hint)
                } else {
                    format!("{masked}{cursor}")
                },
                if masked.is_empty() {
                    theme::muted_style()
                } else {
                    theme::emerald_style().add_modifier(Modifier::BOLD)
                },
            ),
        ]));
    } else {
        lines.push(Line::from(Span::styled(
            "  Press Esc or Enter to close.",
            theme::muted_style(),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  [Enter] Submit Code / Close · [Ctrl+O] Re-open Browser · [Esc] Cancel Login",
        theme::muted_style(),
    )));

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::modal_block(format!(
                "Agent Login · {}",
                prompt.label
            )))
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

pub fn bot_avatar_color(bot: &quel_core::Bot) -> ratatui::style::Color {
    use ratatui::style::Color;
    match bot.resolved_avatar() {
        "⚡" => theme::AMBER,
        "🎨" | "✦" => Color::Rgb(0xF4, 0x72, 0xB6),
        "🔬" | "🧠" => theme::PROMPT_BLUE,
        "🛡" | "🦉" => theme::EMERALD,
        "◈" => Color::Rgb(0xA7, 0x8B, 0xFA),
        _ => match bot.role {
            quel_core::BotRole::CodingBuilder => theme::AMBER,
            quel_core::BotRole::GrowthBot => Color::Rgb(0xF4, 0x72, 0xB6),
            quel_core::BotRole::ResearchRea => theme::PROMPT_BLUE,
            quel_core::BotRole::Reviewer => theme::EMERALD,
            quel_core::BotRole::OpsEngineer => Color::Rgb(0xA7, 0x8B, 0xFA),
            quel_core::BotRole::Custom => theme::PRIMARY,
        },
    }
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
            let seg_w = unicode_width::UnicodeWidthStr::width(segment);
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

    let border_style = Style::default().fg(if focused { theme::AMBER } else { theme::BORDER });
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
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style),
        );
        frame.render_widget(empty, chunks[1]);
    }
}

fn render_thread_switcher_modal(frame: &mut Frame, app: &App, area: Rect) {
    let modal_h = (app.workspace_threads.len() as u16 + 5).clamp(7, 16);
    let modal_w = area.width.saturating_sub(8).clamp(52, 76).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);
    let mut lines = vec![Line::from("")];
    for (idx, t) in app.workspace_threads.iter().enumerate() {
        let sel = idx == app.thread_switcher_cursor;
        let active = idx == app.active_thread_idx;
        let marker = if sel { "▸ " } else { "  " };
        let active_tag = if active { " ●" } else { "" };
        let st = if sel {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {marker}#{} ", idx + 1), st),
            Span::styled(t.title.clone(), st),
            Span::styled(
                format!("  ({}){active_tag}", t.default_bot_handle),
                theme::muted_style(),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  ↑↓ / 1-9: Switch · Enter: Open · /thread new|fork|btw|pin|compact · Esc: Close",
        theme::muted_style(),
    )));
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" Workspace Threads (/thread) "));
    frame.render_widget(p, modal);
}

fn render_mission_picker_modal(frame: &mut Frame, app: &App, area: Rect) {
    let modal_h = 12u16;
    let modal_w = area.width.saturating_sub(8).clamp(52, 72).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));
    frame.render_widget(Clear, modal);
    let mut lines = vec![Line::from("")];
    for (idx, mode) in quel_core::MissionMode::ALL.iter().enumerate() {
        let sel = idx == app.mission_picker_cursor;
        let st = if sel {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        let marker = if sel { "▸ " } else { "  " };
        lines.push(Line::from(Span::styled(
            format!("  {marker}{}  {}", idx + 1, mode.label()),
            st,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  1-6 / ↑↓ Enter · /brainstorm = unsure · Esc close",
        theme::muted_style(),
    )));
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" Mission modes (/mission) "));
    frame.render_widget(p, modal);
}

fn render_btw_card(frame: &mut Frame, card: &crate::app::BtwCard, area: Rect) {
    let modal_h = 12u16;
    let modal_w = area.width.saturating_sub(8).clamp(52, 76).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));
    frame.render_widget(Clear, modal);
    let answer = if card.answer.trim().is_empty() {
        "Waiting for reply…"
    } else {
        card.answer.as_str()
    };
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled("  BTW card", theme::amber_bold())),
        Line::from(Span::styled(
            format!("  Q: {}", card.question),
            Style::default().fg(theme::PRIMARY),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  A: {answer}"),
            theme::emerald_style(),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "  Esc: close · Q&A stays off the main chat",
            theme::muted_style(),
        )),
    ];
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" BTW "));
    frame.render_widget(p, modal);
}

fn render_mission_brief_modal(frame: &mut Frame, app: &App, area: Rect) {
    let modal_h = 22u16.min(area.height);
    let modal_w = area.width.saturating_sub(8).clamp(58, 84).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h);
    frame.render_widget(Clear, modal);
    let mut lines = vec![Line::from("")];
    lines.push(Line::from(Span::styled(
        "  Mission Brief",
        theme::amber_bold(),
    )));
    if let (Some(store), Some(id)) = (&app.store, app.active_mission_id.as_deref())
        && let Ok(Some(mission)) = store.get_mission(id)
    {
        lines.push(Line::from(format!(
            "  mode: {} · status: {}",
            mission.mode, mission.status
        )));
        if !mission.goal.is_empty() {
            lines.push(Line::from(format!("  Goal: {}", mission.goal)));
        }
        if !mission.done_checks.is_empty() {
            lines.push(Line::from(Span::styled(
                "  Done checks:",
                theme::amber_bold(),
            )));
            for check in &mission.done_checks {
                lines.push(Line::from(format!("    • {check}")));
            }
        }
        if !mission.non_goals.is_empty() {
            lines.push(Line::from(Span::styled(
                "  Non-Goals (auto-pinned on lock):",
                theme::amber_bold(),
            )));
            for ng in &mission.non_goals {
                lines.push(Line::from(format!("    • {ng}")));
            }
        }
        if mission.status == "clarifying" || mission.mode == "unsure" {
            lines.push(Line::from(Span::styled(
                "  Clarifying questions (answer before locking):",
                theme::amber_bold(),
            )));
            for (idx, q) in
                quel_core::orchestrator::mission::clarifying_questions_for_mission(&mission)
                    .iter()
                    .enumerate()
            {
                lines.push(Line::from(format!("    {}. {q}", idx + 1)));
            }
        }
        lines.push(Line::from(Span::styled(
            "  Repo pulse:",
            theme::amber_bold(),
        )));
        for chunk in mission.repo_pulse.chars().collect::<Vec<_>>().chunks(72) {
            let s: String = chunk.iter().collect();
            lines.push(Line::from(format!("  {s}")));
        }
    }
    let footer = if let (Some(store), Some(id)) = (&app.store, app.active_mission_id.as_deref())
        && let Ok(Some(mission)) = store.get_mission(id)
        && mission.status == "clarifying"
        && mission.goal.trim().is_empty()
    {
        "  Type a goal in the composer & press Enter · Esc: close"
    } else {
        "  Enter: run Ability here · /split a | b for worktrees · Esc: close"
    };
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(footer, theme::muted_style())));
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" Mission Brief "));
    frame.render_widget(p, modal);
}

fn render_quick_spawn_modal(frame: &mut Frame, handle: &str, area: Rect) {
    let modal_h = 7u16;
    let modal_w = area.width.saturating_sub(8).clamp(48, 68).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);
    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Create & run ", Style::default().fg(theme::PRIMARY)),
            Span::styled(handle, theme::amber_bold()),
            Span::styled("? ", Style::default().fg(theme::PRIMARY)),
            Span::styled(
                "[Enter / Esc]",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(Span::styled(
            "  Auto-creates specialist bot with tailored rules & runs in this thread.",
            theme::muted_style(),
        )),
    ];
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" Quick-Spawn Bot "));
    frame.render_widget(p, modal);
}

fn render_destructive_confirm_modal(frame: &mut Frame, cmd: &str, area: Rect) {
    let modal_h = 8u16;
    let modal_w = area.width.saturating_sub(8).clamp(48, 72).min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h.min(area.height));

    frame.render_widget(Clear, modal);
    let lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Destructive command: ", theme::muted_style()),
            Span::styled(
                if let Some(handle) = cmd.strip_prefix("/delete-bot ") {
                    format!("Delete {handle}?")
                } else {
                    cmd.to_string()
                },
                theme::amber_bold(),
            ),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Proceed? ", Style::default().fg(theme::PRIMARY)),
            Span::styled("[y/N]", theme::amber_bold()),
            Span::styled(
                "  (y: Confirm · n / Esc / Enter: Cancel)",
                theme::muted_style(),
            ),
        ]),
    ];
    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(theme::modal_block(" Confirm Destructive Command "));
    frame.render_widget(p, modal);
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
