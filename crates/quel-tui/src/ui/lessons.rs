use crate::app::App;
use crate::theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

pub const LESSON_DOMAINS: &[&str] = &[
    "All",
    "Coding",
    "Optimization",
    "Debugging",
    "Research",
    "Marketing",
];

pub fn render_lessons_screen(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let domain = LESSON_DOMAINS[app.lesson_domain_idx % LESSON_DOMAINS.len()];
    let filtered: Vec<_> = app
        .lessons
        .iter()
        .filter(|l| domain == "All" || l.domain.eq_ignore_ascii_case(domain))
        .collect();

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(10)])
        .split(area);

    let active_count = app.lessons.iter().filter(|l| l.enabled).count();
    let header = Line::from(vec![
        Span::styled(format!("  Domain [f]: {domain}  "), theme::amber_bold()),
        Span::styled(
            format!(
                "· Active for all models: {active_count}/{} (~{} tok index)  ",
                app.lessons.len(),
                active_count * 28
            ),
            theme::emerald_style(),
        ),
        Span::styled(
            "· [Space: toggle · g: distill .qlesson from last session]",
            theme::muted_style(),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(header).block(theme::panel_block(
            "AgentTube · .qlesson Cross-Model Playbook Library (/lessons)",
            focused,
        )),
        rows[0],
    );

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(48), Constraint::Percentage(52)])
        .split(rows[1]);

    let cur = if filtered.is_empty() {
        0
    } else {
        app.list_cursor % filtered.len()
    };

    let mut list_lines = Vec::new();
    if filtered.is_empty() {
        list_lines.push(Line::from(Span::styled(
            "  No .qlesson files in this domain yet. Press [g] to distill one from your latest session.",
            theme::muted_style(),
        )));
    } else {
        let max_vis = (cols[0].height.saturating_sub(2) / 2).max(1) as usize;
        let start = cur.saturating_sub(max_vis.saturating_sub(1));
        for (idx, l) in filtered.iter().enumerate().skip(start).take(max_vis) {
            let sel = idx == cur;
            let box_str = if l.enabled { "[x] " } else { "[ ] " };
            let st = if sel {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::BORDER)
                    .add_modifier(Modifier::BOLD)
            } else if l.enabled {
                theme::emerald_style()
            } else {
                theme::muted_style()
            };
            list_lines.push(Line::from(vec![
                Span::styled(format!("  {box_str}"), st),
                Span::styled(format!("{} ", l.title), st),
            ]));
            list_lines.push(Line::from(vec![
                Span::styled(
                    format!("      {} · teacher: ", l.domain),
                    theme::muted_style(),
                ),
                Span::styled(&l.teacher_model, Style::default().fg(theme::AMBER)),
                Span::styled(
                    if l.verified_pass {
                        " · ✓ PASS"
                    } else {
                        " · UNVERIFIED"
                    },
                    if l.verified_pass {
                        theme::emerald_style()
                    } else {
                        theme::muted_style()
                    },
                ),
            ]));
        }
    }
    let list_title = if filtered.is_empty() {
        "Playbooks [↑/↓ select]".to_string()
    } else {
        format!("Playbooks ({}/{}) [↑/↓ select]", cur + 1, filtered.len())
    };
    frame.render_widget(
        Paragraph::new(list_lines)
            .block(theme::panel_block(list_title, focused))
            .wrap(Wrap { trim: false }),
        cols[0],
    );

    let mut detail_lines = Vec::new();
    if let Some(l) = filtered.get(cur) {
        detail_lines.push(Line::from(vec![
            Span::styled("  ID:      ", theme::muted_style()),
            Span::styled(format!("{}.qlesson", l.id), theme::amber_bold()),
        ]));
        detail_lines.push(Line::from(vec![
            Span::styled("  Teacher: ", theme::muted_style()),
            Span::styled(
                &l.teacher_model,
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  ·  Check: {}", l.verified_command),
                theme::muted_style(),
            ),
        ]));
        detail_lines.push(Line::from(""));
        detail_lines.push(Line::from(Span::styled(
            "  1. Workflow Principles:",
            theme::amber_bold(),
        )));
        for p in &l.workflow_principles {
            detail_lines.push(Line::from(Span::styled(
                format!("     • {p}"),
                Style::default().fg(theme::PRIMARY),
            )));
        }
        detail_lines.push(Line::from(""));
        detail_lines.push(Line::from(Span::styled(
            "  2. Subtask Playbook (Small-Model Boost):",
            theme::amber_bold(),
        )));
        for (i, s) in l.subtask_playbook.iter().enumerate() {
            detail_lines.push(Line::from(Span::styled(
                format!("     {}. {s}", i + 1),
                Style::default().fg(theme::PRIMARY),
            )));
        }
        if !l.error_recovery.is_empty() {
            detail_lines.push(Line::from(""));
            detail_lines.push(Line::from(Span::styled(
                "  3. Reactive Error-Recovery Rules:",
                theme::coral_style(),
            )));
            for r in &l.error_recovery {
                detail_lines.push(Line::from(Span::styled(
                    format!("     • `{}` -> {}", r.error_pattern, r.fix),
                    theme::muted_style(),
                )));
            }
        }
    } else {
        detail_lines.push(Line::from(Span::styled(
            "  Select a .qlesson to inspect its distilled Workflow + Subtask + Error-Recovery rules.",
            theme::muted_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(detail_lines)
            .block(theme::panel_block("Distilled Playbook Inspector", false))
            .wrap(Wrap { trim: false }),
        cols[1],
    );
}
