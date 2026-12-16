use crate::theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Render multi-line Markdown text into crisp ratatui `Line`s:
/// - Proper `\n` line breaks & paragraph spacing
/// - Headings (`#`, `##`, `###`) in Warm Amber Bold
/// - Bullet lists (`- `, `* `) with Amber `• `
/// - Fenced code blocks (` ``` `) in dark code styling
/// - Inline `**bold**` and `` `code` `` spans
pub fn render_markdown(body: &str, indent: &str) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut in_code_block = false;

    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            let lang = trimmed.trim_start_matches('`').trim();
            if in_code_block {
                let header = if lang.is_empty() {
                    format!("{indent}┌─ code")
                } else {
                    format!("{indent}┌─ {lang}")
                };
                out.push(Line::from(Span::styled(header, theme::muted_style())));
            } else {
                out.push(Line::from(Span::styled(
                    format!("{indent}└─"),
                    theme::muted_style(),
                )));
            }
            continue;
        }

        if in_code_block {
            out.push(Line::from(vec![
                Span::styled(format!("{indent}│ "), theme::muted_style()),
                Span::styled(
                    raw_line.to_string(),
                    Style::default().fg(theme::EMERALD).bg(theme::BG),
                ),
            ]));
            continue;
        }

        if trimmed.is_empty() {
            out.push(Line::from(""));
            continue;
        }

        if let Some(heading) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            out.push(Line::from(Span::styled(
                format!("{indent}{heading}"),
                theme::amber_bold(),
            )));
            continue;
        }

        if let Some(bullet_body) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let mut spans = vec![
                Span::raw(indent.to_string()),
                Span::styled("• ", theme::amber_bold()),
            ];
            spans.extend(parse_inline_spans(bullet_body));
            out.push(Line::from(spans));
            continue;
        }

        let mut spans = vec![Span::raw(indent.to_string())];
        spans.extend(parse_inline_spans(raw_line));
        out.push(Line::from(spans));
    }

    out
}

fn parse_inline_spans(text: &str) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');

        match (next_bold, next_code) {
            (Some(b), Some(c)) if b < c => {
                if b > 0 {
                    spans.push(Span::styled(
                        rest[..b].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                }
                let after = &rest[b + 2..];
                if let Some(end) = after.find("**") {
                    spans.push(Span::styled(
                        after[..end].to_string(),
                        Style::default()
                            .fg(theme::PRIMARY)
                            .add_modifier(Modifier::BOLD),
                    ));
                    rest = &after[end + 2..];
                } else {
                    spans.push(Span::styled(
                        rest[b..].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                    break;
                }
            }
            (_, Some(c)) => {
                if c > 0 {
                    spans.push(Span::styled(
                        rest[..c].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                }
                let after = &rest[c + 1..];
                if let Some(end) = after.find('`') {
                    spans.push(Span::styled(
                        format!(" {} ", &after[..end]),
                        Style::default().fg(theme::AMBER).bg(theme::BG),
                    ));
                    rest = &after[end + 1..];
                } else {
                    spans.push(Span::styled(
                        rest[c..].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                    break;
                }
            }
            (Some(b), None) => {
                if b > 0 {
                    spans.push(Span::styled(
                        rest[..b].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                }
                let after = &rest[b + 2..];
                if let Some(end) = after.find("**") {
                    spans.push(Span::styled(
                        after[..end].to_string(),
                        Style::default()
                            .fg(theme::PRIMARY)
                            .add_modifier(Modifier::BOLD),
                    ));
                    rest = &after[end + 2..];
                } else {
                    spans.push(Span::styled(
                        rest[b..].to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                    break;
                }
            }
            (None, None) => {
                spans.push(Span::styled(
                    rest.to_string(),
                    Style::default().fg(theme::PRIMARY),
                ));
                break;
            }
        }
    }

    spans
}
