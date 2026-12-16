use crate::app::App;
use crate::theme;
use quel_core::ReaCertainty;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

/// Phase 4.1a: /workflows Autonomous Objective Loops
pub fn render_workflows(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let len = app.state.workflows.len().max(1);
    let cursor = app.list_cursor % len;

    let mut lines = vec![
        Line::from(Span::styled(
            "  Autonomous Objective Loops · [Space/Enter: pause/resume · n: Add Starter Template · s: /schedule]",
            theme::muted_style(),
        )),
        Line::from(""),
    ];

    for (idx, w) in app.state.workflows.iter().enumerate() {
        let sel = focused && idx == cursor;
        let badge = if w.active { "[ACTIVE] " } else { "[PAUSED] " };
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else if w.active {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {badge}"), st),
            Span::styled(format!("{:<30} ", w.name), Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{:<14} ", w.schedule), Style::default().fg(theme::AMBER)),
            Span::styled(format!("{} · {}", w.owner, w.last_run), theme::muted_style()),
        ]));
        lines.push(Line::from(Span::styled(
            format!("           Objective: {}", w.objective),
            theme::muted_style(),
        )));
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block("Autonomous Workflows (/workflows)", focused))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 4.1b: /market-yourself Screen (Trend Radar + taste.rs + $0 Buffer/IG/YT Queue)
pub fn render_market_yourself(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
        .split(rows[0]);

    // Trend Radar
    let mut trend_lines = Vec::new();
    for hit in &app.state.trend_hits {
        trend_lines.push(Line::from(vec![
            Span::styled(format!(" [{:>2}] ", hit.score), theme::amber_bold()),
            Span::styled(format!("{:<9} ", hit.source), theme::emerald_style()),
            Span::styled(&hit.topic, Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
        ]));
        trend_lines.push(Line::from(Span::styled(
            format!("      Angle: {}", hit.angle),
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(trend_lines)
            .block(theme::panel_block("Trend Radar Hits", focused))
            .wrap(Wrap { trim: false }),
        top[0],
    );

    // taste.rs Confidence Rules
    let mut taste_lines = Vec::new();
    for rule in &app.state.taste_rules {
        taste_lines.push(Line::from(vec![
            Span::styled(format!(" {}% ", rule.confidence), theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled(&rule.rule, Style::default().fg(theme::PRIMARY)),
        ]));
        taste_lines.push(Line::from(Span::styled(
            format!("      {}", rule.source),
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(taste_lines)
            .block(theme::panel_block("taste.rs Confidence Rules", false))
            .wrap(Wrap { trim: false }),
        top[1],
    );

    // $0 Buffer Queue-Drip / IG / YT Schedule
    let mut pub_lines = vec![
        Line::from(Span::styled(
            "  $0 Buffer Queue-Drip · Daily Cap: 1 / 3 · Approval-gated via /approve",
            theme::muted_style(),
        )),
        Line::from(""),
    ];
    for slot in &app.state.publish_slots {
        pub_lines.push(Line::from(vec![
            Span::styled(format!("  {:<20} ", slot.channel), theme::amber_bold()),
            Span::styled(format!("{:<15} ", slot.time), theme::emerald_style()),
            Span::styled(format!("{:<44} ", slot.title), Style::default().fg(theme::PRIMARY)),
            Span::styled(&slot.status, theme::muted_style()),
        ]));
    }
    frame.render_widget(
        Paragraph::new(pub_lines)
            .block(theme::panel_block("Publishing Schedule ($0 Buffer / IG / YT)", false))
            .wrap(Wrap { trim: false }),
        rows[1],
    );
}

/// Phase 4.2 + Phase 8: /dev-studio Screen (imagegen, videogen, videocreator + Inline Preview)
pub fn render_dev_studio(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Min(10)])
        .split(area);

    let img_est = quel_core::estimate_imagegen_cost(app.studio_image_provider, 1);
    let vid_est = quel_core::estimate_videogen_cost(app.studio_video_provider, 5);
    let power_bar = vec![
        Line::from(vec![
            Span::styled("  imagegen [i]: ", theme::muted_style()),
            Span::styled(app.studio_image_provider.label(), theme::amber_bold()),
            Span::styled(format!(" (~${:.3})   ", img_est.est_usd), theme::emerald_style()),
            Span::styled("videogen [v]: ", theme::muted_style()),
            Span::styled(app.studio_video_provider.label(), Style::default().fg(theme::PRIMARY)),
            Span::styled(format!(" (~${:.2}/5s)", vid_est.est_usd), theme::muted_style()),
        ]),
        Line::from(vec![
            Span::styled("  Actions: ", theme::muted_style()),
            Span::styled("[g] Run imagegen  ", theme::emerald_style().add_modifier(Modifier::BOLD)),
            Span::styled("[o] Open in Viewer (xdg-open)  ", theme::amber_bold()),
            Span::styled("[p] Plan videocreator  ", Style::default().fg(theme::PRIMARY)),
            Span::styled("[r] Rescan  [↑/↓] Switch", theme::muted_style()),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(power_bar).block(theme::panel_block("Creative Media Power Suite (0.00 MiB idle · Warden Cost-Gated)", focused)),
        rows[0],
    );

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
        .split(rows[1]);

    // Asset list
    let mut list_lines = vec![
        Line::from(Span::styled("  ←/→ or Enter to switch preview", theme::muted_style())),
        Line::from(""),
    ];
    for (idx, asset) in app.state.studio_assets.iter().enumerate() {
        let sel = idx == app.state.selected_studio_asset;
        let st = if sel {
            Style::default()
                .fg(theme::AMBER)
                .bg(theme::BORDER)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        list_lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, st),
            Span::styled(format!("{} ", asset.id), theme::amber_bold()),
            Span::styled(&asset.title, st),
        ]));
        list_lines.push(Line::from(Span::styled(
            format!("     {} · {}", asset.kind, asset.resolution),
            theme::muted_style(),
        )));
        list_lines.push(Line::from(""));
    }
    frame.render_widget(
        Paragraph::new(list_lines)
            .block(theme::panel_block("Dev Studio Assets (/dev-studio)", focused))
            .wrap(Wrap { trim: false }),
        cols[0],
    );

    // Inline preview canvas
    if let Some(asset) = app.state.studio_assets.get(app.state.selected_studio_asset) {
        let mut prev_lines = vec![
            Line::from(vec![
                Span::styled("  Protocol: ", theme::muted_style()),
                Span::styled(&asset.protocol, theme::emerald_style()),
            ]),
            Line::from(vec![
                Span::styled("  Meta:     ", theme::muted_style()),
                Span::styled(&asset.metadata, theme::muted_style()),
            ]),
            Line::from(""),
        ];
        for row in &asset.preview_art {
            prev_lines.push(Line::from(Span::styled(
                format!("  {row}"),
                Style::default().fg(theme::AMBER),
            )));
        }
        frame.render_widget(
            Paragraph::new(prev_lines)
                .block(theme::panel_block(format!("Inline Preview · {}", asset.title), false))
                .wrap(Wrap { trim: false }),
            cols[1],
        );
    } else {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled("  How Creative Powers Work (No Generic AI Slop):", theme::amber_bold())),
                Line::from(""),
                Line::from(Span::styled("  1. In ANY chat (1-on-1 @bot or /team), type:", Style::default().fg(theme::PRIMARY))),
                Line::from(Span::styled("     /imagegen <your idea>     -> Research -> Understand -> Art Direction -> Generate", theme::emerald_style())),
                Line::from(Span::styled("     /videogen <your idea>     -> Research -> Shot Plan -> Veo / Kling / Wan clip", theme::emerald_style())),
                Line::from(Span::styled("     /videocreator <your idea> -> Script -> 4-Scene Storyboard -> Remotion/FFmpeg reel", theme::emerald_style())),
                Line::from(""),
                Line::from(Span::styled("  2. Or press [g] here for an instant $0 brand SVG, or [p] for a 4-scene reel plan.", theme::muted_style())),
                Line::from(Span::styled("  3. Connect `fal-ai`, `replicate`, or `figma` in /connect mcp for cloud generation.", theme::muted_style())),
            ])
            .block(theme::panel_block("Dev Studio Gallery & Guide", false))
            .wrap(Wrap { trim: false }),
            cols[1],
        );
    }
}

/// Phase 4.3: /lab Screen (ModelCheck A/B Arena + Cost Router + quel-rea Explorer)
pub fn render_lab(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(area);

    // ModelCheck A/B Arena
    let mut arena_lines = vec![
        Line::from(Span::styled(
            "  ModelCheck A/B Arena & Automatic Cost-Tier Router",
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    for m in &app.state.arena_matches {
        arena_lines.push(Line::from(Span::styled(
            format!("  Prompt: {}", m.prompt),
            Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD),
        )));
        arena_lines.push(Line::from(vec![
            Span::styled(format!("    A: {:<22} ", m.model_a), theme::emerald_style()),
            Span::styled(format!("{} · {}ms", m.cost_a, m.latency_a_ms), theme::muted_style()),
            Span::styled("   vs   ", theme::muted_style()),
            Span::styled(format!("B: {:<24} ", m.model_b), Style::default().fg(theme::AMBER)),
            Span::styled(format!("{} · {}ms", m.cost_b, m.latency_b_ms), theme::muted_style()),
        ]));
        arena_lines.push(Line::from(Span::styled(
            format!("    Verdict: {}", m.verdict),
            theme::muted_style(),
        )));
        arena_lines.push(Line::from(""));
    }
    frame.render_widget(
        Paragraph::new(arena_lines)
            .block(theme::panel_block("ModelCheck Arena (/lab)", focused))
            .wrap(Wrap { trim: false }),
        rows[0],
    );

    // quel-rea Explorer (Observed / Inferred / Unknown)
    let mut rea_lines = vec![
        Line::from(Span::styled(
            "  quel-rea Evidence Explorer · Every claim tagged Observed / Inferred / Unknown",
            theme::muted_style(),
        )),
        Line::from(""),
    ];
    for node in &app.state.rea_nodes {
        let (badge, st) = match node.certainty {
            ReaCertainty::Observed => ("[OBSERVED]", theme::emerald_style().add_modifier(Modifier::BOLD)),
            ReaCertainty::Inferred => ("[INFERRED]", theme::amber_bold()),
            ReaCertainty::Unknown => ("[UNKNOWN ]", theme::coral_style().add_modifier(Modifier::BOLD)),
        };
        rea_lines.push(Line::from(vec![
            Span::styled(format!("  {badge} "), st),
            Span::styled(format!("{:<28} ", node.subject), Style::default().fg(theme::PRIMARY).add_modifier(Modifier::BOLD)),
            Span::styled(&node.evidence, theme::muted_style()),
        ]));
    }
    frame.render_widget(
        Paragraph::new(rea_lines)
            .block(theme::panel_block("quel-rea Explorer", false))
            .wrap(Wrap { trim: false }),
        rows[1],
    );
}
