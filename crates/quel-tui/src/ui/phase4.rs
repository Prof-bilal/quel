use crate::app::{App, StudioMediaFilter};
use crate::theme;
use quel_core::ReaCertainty;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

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
            Span::styled(
                format!("{:<30} ", w.name),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{:<14} ", w.schedule),
                Style::default().fg(theme::AMBER),
            ),
            Span::styled(
                format!("{} · {}", w.owner, w.last_run),
                theme::muted_style(),
            ),
        ]));
        lines.push(Line::from(Span::styled(
            format!("           Objective: {}", w.objective),
            theme::muted_style(),
        )));
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "Autonomous Workflows (/workflows)",
                focused,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn format_image_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn studio_line_width(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .map(|s| UnicodeWidthStr::width(s.content.as_ref()))
        .sum()
}

fn studio_fit_line<'a>(mut line: Line<'a>, max_w: usize) -> Line<'a> {
    if max_w == 0 || studio_line_width(&line) <= max_w {
        return line;
    }
    let mut kept = Vec::new();
    let mut used = 0usize;
    for span in line.spans.drain(..) {
        let w = UnicodeWidthStr::width(span.content.as_ref());
        if used + w <= max_w {
            used += w;
            kept.push(span);
            continue;
        }
        let remain = max_w.saturating_sub(used);
        if remain > 0 {
            kept.push(Span::styled(
                theme::truncate_cols(span.content.as_ref(), remain),
                span.style,
            ));
        }
        break;
    }
    Line::from(kept)
}

fn studio_tabs_line(app: &App, width: usize) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, filter) in StudioMediaFilter::ALL.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
        }
        let label = format!(" {} ", filter.label());
        if *filter == app.studio_media_filter {
            spans.push(Span::styled(
                label,
                theme::selected_row_style().fg(theme::BOT_ACTIVE_BORDER),
            ));
        } else {
            spans.push(Span::styled(label, theme::muted_style()));
        }
    }
    spans.push(Span::styled("  [f] cycle", theme::muted_style()));
    studio_fit_line(Line::from(spans), width)
}

/// `/dev-studio` 2-pane media browser. Filter tabs default to Final Videos.
pub fn render_dev_studio(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let banner = studio_banner_line(app, area.width.max(1) as usize);
    let mut constraints = vec![Constraint::Length(1)];
    if banner.is_some() {
        constraints.push(Constraint::Length(1));
    }
    constraints.push(Constraint::Min(6));
    constraints.push(Constraint::Length(1));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    frame.render_widget(
        Paragraph::new(studio_tabs_line(app, chunks[0].width.max(1) as usize))
            .style(Style::default().bg(theme::BG)),
        chunks[0],
    );
    let mut pane_idx = 1;
    if let Some(banner) = banner {
        frame.render_widget(
            Paragraph::new(banner).style(Style::default().bg(theme::BOT_ACTIVE_BG)),
            chunks[pane_idx],
        );
        pane_idx += 1;
    }
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(chunks[pane_idx]);
    let table_inner = theme::slate_panel("Media", focused).inner(panes[0]);
    let inspect_inner = theme::slate_panel("Inspector", focused).inner(panes[1]);
    let table_w = table_inner.width.max(1) as usize;
    let table_h = table_inner.height.max(1) as usize;
    let inspect_w = inspect_inner.width.max(1) as usize;
    frame.render_widget(
        Paragraph::new(studio_table_lines(app, focused, table_w, table_h))
            .block(theme::slate_panel("Media", focused)),
        panes[0],
    );
    frame.render_widget(
        Paragraph::new(studio_inspector_lines(app, inspect_w))
            .block(theme::slate_panel("Inspector", focused)),
        panes[1],
    );
    let footer = theme::truncate_cols(
        " ↑/↓ select · o/Enter open · i model · d folder · r refresh · f filter · Esc close",
        chunks[chunks.len() - 1].width.max(1) as usize,
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(footer, theme::muted_style())))
            .style(Style::default().bg(theme::BG)),
        chunks[chunks.len() - 1],
    );
}

fn studio_banner_line(app: &App, width: usize) -> Option<Line<'static>> {
    if app.capture_abort.is_some() {
        return Some(studio_fit_line(
            Line::from(Span::styled(
                " ● CAPTURE RUNNING · Esc/x kill switch",
                theme::amber_bold(),
            )),
            width,
        ));
    }
    if app.capture_plan.is_some() {
        return Some(studio_fit_line(
            Line::from(Span::styled(
                " CAPTURE APPROVAL · [y] run · [m] manual · [n]/Esc reject",
                theme::amber_bold(),
            )),
            width,
        ));
    }
    if let Some(job) = &app.active_studio_job {
        let stage = job.active_stage_index();
        let total = job.steps.len().max(1);
        let pct = job.completion_pct();
        let kind = match job.kind {
            crate::app::StudioJobKind::Video => "VIDEO",
            crate::app::StudioJobKind::Image => "IMAGE",
        };
        let glyph = if job.finished {
            if job.ok { "✓" } else { "✗" }
        } else {
            app.spinner_glyph()
        };
        return Some(studio_fit_line(
            Line::from(Span::styled(
                format!(
                    " {glyph} {kind} JOB {pct:>3}% · [{stage}/{total}] · [x] cancel · [o] output"
                ),
                if job.finished && !job.ok {
                    theme::coral_style().add_modifier(Modifier::BOLD)
                } else {
                    theme::amber_bold()
                },
            )),
            width,
        ));
    }
    None
}

fn studio_table_lines(
    app: &App,
    focused: bool,
    inner_w: usize,
    inner_h: usize,
) -> Vec<Line<'static>> {
    let filtered = app.filtered_studio_images();
    let mut lines = vec![studio_fit_line(
        Line::from(Span::styled(
            format!(
                "  {:<width$} SIZE",
                "NAME",
                width = inner_w.saturating_sub(8).max(8)
            ),
            theme::muted_style().add_modifier(Modifier::BOLD),
        )),
        inner_w,
    )];
    if filtered.is_empty() {
        let empty = match app.studio_media_filter {
            StudioMediaFilter::FinalVideos => {
                "  No final videos yet. Switch filter [f] or run /videogen."
            }
            StudioMediaFilter::Images => {
                "  No images yet. Run /imggen <prompt> or /rawimage <prompt>."
            }
            StudioMediaFilter::Clips => "  No clips yet. Drop media into .quel/media/clips.",
            StudioMediaFilter::All => {
                "  No media yet. Run /imggen or /videogen, or drop files into .quel/media_inbox/."
            }
        };
        lines.push(studio_fit_line(
            Line::from(Span::styled(empty, theme::muted_style())),
            inner_w,
        ));
        return lines;
    }
    let cursor = app.list_cursor.min(filtered.len().saturating_sub(1));
    let vis = inner_h.saturating_sub(1).max(1);
    let start = cursor.saturating_sub(vis.saturating_sub(1));
    let name_w = inner_w.saturating_sub(12).max(8);
    for (idx, img) in filtered.iter().enumerate().skip(start).take(vis) {
        let sel = focused && idx == cursor;
        let row_style = if sel {
            theme::selected_row_style()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        let marker = if sel { "▎" } else { " " };
        let name = theme::truncate_cols(&img.name, name_w);
        let size = format!("{:>9}", format_image_size(img.bytes));
        lines.push(studio_fit_line(
            Line::from(vec![
                Span::styled(
                    marker.to_string(),
                    if sel {
                        Style::default()
                            .fg(theme::BOT_ACTIVE_BORDER)
                            .bg(theme::BOT_ACTIVE_BG)
                    } else {
                        Style::default()
                    },
                ),
                Span::styled(format!("{name:<name_w$}{size}"), row_style),
            ]),
            inner_w,
        ));
    }
    lines
}

fn studio_inspector_lines(app: &App, inner_w: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut push = |line: Line<'static>| {
        lines.push(studio_fit_line(line, inner_w));
    };
    let dir = app.active_project_dir().join(".quel/media/images");
    push(Line::from(vec![
        Span::styled("Model [i]  ", theme::muted_style()),
        Span::styled(
            app.studio_image_provider.label().to_string(),
            theme::emerald_style().add_modifier(Modifier::BOLD),
        ),
    ]));
    push(Line::from(vec![
        Span::styled("Folder [d] ", theme::muted_style()),
        Span::styled(
            dir.display().to_string(),
            Style::default().fg(theme::PRIMARY),
        ),
    ]));
    push(Line::from(Span::styled(
        format!(
            "Library {} files · showing {}",
            app.studio_images.len(),
            app.filtered_studio_images().len()
        ),
        theme::muted_style(),
    )));
    push(Line::from(""));

    if let Some(plan) = &app.capture_plan {
        push(Line::from(Span::styled(
            "Capture plan",
            theme::amber_bold(),
        )));
        for l in plan.describe().lines().take(8) {
            push(Line::from(Span::styled(
                l.to_string(),
                Style::default().fg(theme::PRIMARY),
            )));
        }
        push(Line::from(Span::styled(
            "[y] run · [m] manual · [n]/Esc reject",
            theme::emerald_style(),
        )));
        push(Line::from(""));
    }

    if let Some(job) = &app.active_studio_job {
        let spinner = app.spinner_glyph();
        push(Line::from(Span::styled("Job", theme::amber_bold())));
        if !job.scenes.is_empty() {
            let mut scene_spans = Vec::new();
            for (label, st) in &job.scenes {
                let (g, style) = match st {
                    crate::app::StudioStepStatus::Done => ("✓", theme::emerald_style()),
                    crate::app::StudioStepStatus::Active => (spinner, theme::amber_bold()),
                    crate::app::StudioStepStatus::Pending => ("○", theme::muted_style()),
                    crate::app::StudioStepStatus::Failed => ("✗", theme::coral_style()),
                };
                scene_spans.push(Span::styled(format!("[{g} {label}] "), style));
            }
            push(Line::from(scene_spans));
        }
        if let Some(path) = &job.output_path {
            push(Line::from(Span::styled(
                format!("out: {path}"),
                theme::muted_style(),
            )));
        }
        push(Line::from(""));
    }

    if let Some(img) = app.selected_studio_image() {
        push(Line::from(Span::styled(
            img.name.clone(),
            Style::default()
                .fg(theme::BOT_ACTIVE_BORDER)
                .add_modifier(Modifier::BOLD),
        )));
        push(Line::from(Span::styled(
            format!("{} · {}", format_image_size(img.bytes), img.path.display()),
            theme::muted_style(),
        )));
        push(Line::from(Span::styled(
            "[o/Enter] open in OS viewer",
            theme::muted_style(),
        )));
    } else {
        push(Line::from(Span::styled(
            "Select a file, or drop media into .quel/media_inbox/ / shots/ (auto-imported).",
            theme::muted_style(),
        )));
    }
    lines
}

/// Phase 4.1b: /market-yourself Screen (Trend Radar + taste.rs + $0 Buffer/IG/YT Queue)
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
            Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD),
        )));
        arena_lines.push(Line::from(vec![
            Span::styled(format!("    A: {:<22} ", m.model_a), theme::emerald_style()),
            Span::styled(
                format!("{} · {}ms", m.cost_a, m.latency_a_ms),
                theme::muted_style(),
            ),
            Span::styled("   vs   ", theme::muted_style()),
            Span::styled(
                format!("B: {:<24} ", m.model_b),
                Style::default().fg(theme::AMBER),
            ),
            Span::styled(
                format!("{} · {}ms", m.cost_b, m.latency_b_ms),
                theme::muted_style(),
            ),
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
            ReaCertainty::Observed => (
                "[OBSERVED]",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            ReaCertainty::Inferred => ("[INFERRED]", theme::amber_bold()),
            ReaCertainty::Unknown => (
                "[UNKNOWN ]",
                theme::coral_style().add_modifier(Modifier::BOLD),
            ),
        };
        rea_lines.push(Line::from(vec![
            Span::styled(format!("  {badge} "), st),
            Span::styled(
                format!("{:<28} ", node.subject),
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::text::Line;

    fn line_text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect::<String>()
    }

    fn buffer_rows(term: &Terminal<TestBackend>) -> Vec<String> {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                let mut s = String::new();
                for x in 0..buf.area.width {
                    s.push_str(buf[(x, y)].symbol());
                }
                s.trim_end().to_string()
            })
            .collect()
    }

    fn has_selected_accent(term: &Terminal<TestBackend>) -> bool {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .any(|y| (0..buf.area.width).any(|x| buf[(x, y)].bg == theme::BOT_ACTIVE_BG))
    }

    fn seed_studio(app: &mut App) -> std::path::PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("quel-dev-studio-ui-{}-{stamp}", std::process::id()));
        let images = dir.join(".quel/media/images");
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(images.join("a.jpg"), b"aaa").unwrap();
        std::fs::write(images.join("b.png"), b"bbbb").unwrap();
        let clips = dir.join(".quel/media/clips");
        std::fs::create_dir_all(&clips).unwrap();
        std::fs::write(clips.join("take.mp4"), b"clip").unwrap();
        let bench_videos = dir.join("bench/dev_studio_results/videos/tech");
        std::fs::create_dir_all(&bench_videos).unwrap();
        std::fs::write(bench_videos.join("bench.mp4"), b"vvvv").unwrap();
        app.state.projects[0].path = dir.to_string_lossy().into_owned();
        dir
    }

    #[test]
    fn dev_studio_defaults_to_final_videos_and_fits_narrow_rows() {
        let mut app = App::new_demo();
        let dir = seed_studio(&mut app);
        app.execute_slash_command("/dev-studio");
        assert_eq!(app.studio_media_filter, StudioMediaFilter::FinalVideos);
        let filtered = app.filtered_studio_images();
        assert_eq!(filtered.len(), 1);
        assert!(filtered[0].name.contains("bench.mp4"));

        let table: String = studio_table_lines(&app, true, 40, 8)
            .iter()
            .map(line_text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(table.contains("bench.mp4"), "{table}");
        assert!(
            !table.contains("a.jpg"),
            "images hidden by default: {table}"
        );
        assert!(
            !table.contains("take.mp4"),
            "clips hidden by default: {table}"
        );

        for line in studio_table_lines(&app, true, 18, 6) {
            assert!(
                studio_line_width(&line) <= 18,
                "table overflow: {}",
                line_text(&line)
            );
        }
        for line in studio_inspector_lines(&app, 18) {
            assert!(
                studio_line_width(&line) <= 18,
                "inspector overflow: {}",
                line_text(&line)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dev_studio_modal_fits_100_and_130_cols_with_filter_tabs() {
        let mut app = App::new_demo();
        let dir = seed_studio(&mut app);
        app.execute_slash_command("/dev-studio");
        for width in [100u16, 130u16] {
            let mut term = Terminal::new(TestBackend::new(width, 28)).unwrap();
            term.draw(|f| crate::ui::render(f, &app)).unwrap();
            let rendered = buffer_rows(&term).join("\n");
            assert!(
                rendered.contains("Final Videos"),
                "width {width}: {rendered}"
            );
            assert!(
                rendered.contains("Media") && rendered.contains("Inspector"),
                "width {width}: {rendered}"
            );
            assert!(rendered.contains("bench.mp4"), "width {width}: {rendered}");
            assert!(
                !rendered.contains("a.jpg"),
                "default filter must hide images at width {width}: {rendered}"
            );
            assert!(
                has_selected_accent(&term),
                "width {width} selected row must use BOT_ACTIVE_BG"
            );
        }

        app.handle_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE));
        assert_eq!(app.studio_media_filter, StudioMediaFilter::Images);
        let mut term = Terminal::new(TestBackend::new(100, 28)).unwrap();
        term.draw(|f| crate::ui::render(f, &app)).unwrap();
        let rendered = buffer_rows(&term).join("\n");
        assert!(
            rendered.contains("a.jpg") || rendered.contains("b.png"),
            "{rendered}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
