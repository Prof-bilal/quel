use crate::theme;
use crate::ui::centered_rect;
use quel_core::{FolderPickerState, FolderPickerTarget};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

pub fn render_folder_picker_modal(
    frame: &mut Frame,
    fp: &FolderPickerState,
    area: Rect,
    btn_choose: &std::cell::Cell<Option<Rect>>,
    list_rect: &std::cell::Cell<Option<Rect>>,
) {
    let modal = centered_rect(72, 76, area);
    frame.render_widget(Clear, modal);

    let title = match fp.target {
        FolderPickerTarget::CreateBotWorktree => "Select Project / Worktree Folder [+]",
        FolderPickerTarget::AddProject => "Add Project Folder to Workspace [+]",
    };
    let outer = theme::modal_block(title);
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Current path + filter
            Constraint::Min(8),    // Subdirectory list
            Constraint::Length(2), // Footer controls
        ])
        .split(inner);

    let header = vec![
        Line::from(vec![
            Span::styled("  Current: ", theme::muted_style()),
            Span::styled(
                fp.current_dir.to_string_lossy().to_string(),
                theme::amber_bold(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Filter:  ", theme::muted_style()),
            Span::styled(
                if fp.filter.is_empty() {
                    "(type to filter folders)".into()
                } else {
                    format!("{}█", fp.filter)
                },
                if fp.filter.is_empty() {
                    theme::muted_style()
                } else {
                    theme::emerald_style()
                },
            ),
        ]),
    ];
    frame.render_widget(Paragraph::new(header), chunks[0]);

    let mut lines = Vec::new();
    if fp.entries.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (No matching subdirectories — press Space to choose this folder)",
            theme::muted_style(),
        )));
    } else {
        let visible_h = chunks[1].height.saturating_sub(1) as usize;
        let start = fp.cursor.saturating_sub(visible_h.saturating_sub(3));
        for (idx, p) in fp
            .entries
            .iter()
            .enumerate()
            .skip(start)
            .take(visible_h.max(1))
        {
            let sel = idx == fp.cursor;
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.to_string_lossy().to_string());
            let st = if sel {
                Style::default()
                    .fg(theme::AMBER)
                    .bg(theme::BORDER)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::PRIMARY)
            };
            let max_name = chunks[1].width.saturating_sub(10) as usize;
            let disp_name = if name.chars().count() > max_name && max_name > 3 {
                let trunc: String = name.chars().take(max_name - 1).collect();
                format!("{trunc}…")
            } else {
                name
            };
            lines.push(Line::from(vec![
                Span::styled(if sel { "  ▸ 📁 " } else { "    📁 " }, st),
                Span::styled(format!("{disp_name}/"), st),
            ]));
        }
    }
    list_rect.set(Some(chunks[1]));
    frame.render_widget(Paragraph::new(lines), chunks[1]);

    btn_choose.set(Some(Rect::new(
        chunks[2].x,
        chunks[2].y,
        29.min(chunks[2].width),
        1,
    )));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " [ ✓ Choose Current Folder ] ",
                Style::default()
                    .fg(theme::BG)
                    .bg(theme::EMERALD)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  [Space] Choose · [Click/Enter] Open · [←] Parent · [~] Home · [Esc] Cancel",
                theme::muted_style(),
            ),
        ])),
        chunks[2],
    );
}
