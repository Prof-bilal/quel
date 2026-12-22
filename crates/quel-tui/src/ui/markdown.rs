use crate::theme;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const MAX_PROSE_WIDTH: u16 = 96;
const MIN_PROSE_WIDTH: u16 = 32;
const INLINE_CODE_FG: Color = Color::Rgb(138, 196, 255);

/// Render multi-line Markdown text into crisp ratatui `Line`s:
/// - Width-aware wrapping with hanging indents for bullets and numbered lists
/// - Headings (`#`, `##`, `###`) in bright white bold with breathing space
/// - Calm muted bullet markers and cool inline code chips
/// - Fenced code blocks in dark code styling
/// - Inline `**bold**`, `*italic*`, and `` `code` `` spans
pub fn render_markdown(body: &str, indent: &str, max_width: u16) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut in_code_block = false;
    let prose_width = max_width.clamp(MIN_PROSE_WIDTH, MAX_PROSE_WIDTH) as usize;
    let code_total_width = max_width.saturating_sub(4).max(1) as usize;
    let code_prefix_width = UnicodeWidthStr::width(indent) + 2;
    let code_content_width = code_total_width.saturating_sub(code_prefix_width).max(1);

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
            for chunk in wrap_code_line(raw_line, code_content_width) {
                out.push(Line::from(vec![
                    Span::styled(format!("{indent}│ "), theme::muted_style()),
                    Span::styled(chunk, Style::default().fg(theme::EMERALD).bg(theme::BG)),
                ]));
            }
            continue;
        }

        if trimmed.is_empty() {
            out.push(Line::from(""));
            continue;
        }

        if let Some((level, heading)) = parse_heading(trimmed) {
            if !out.is_empty() && !out.last().is_some_and(line_is_blank) {
                out.push(Line::from(""));
            }
            let heading_style = Style::default()
                .fg(theme::PRIMARY)
                .add_modifier(Modifier::BOLD);
            let spans = if level == 1 {
                vec![
                    Span::styled("▎ ", Style::default().fg(theme::AMBER)),
                    Span::styled(
                        heading.to_string(),
                        heading_style.add_modifier(Modifier::UNDERLINED),
                    ),
                ]
            } else {
                vec![Span::styled(heading.to_string(), heading_style)]
            };
            let first_prefix = vec![Span::raw(indent.to_string())];
            let continuation_prefix = if level == 1 {
                vec![Span::raw(format!("{indent}  "))]
            } else {
                first_prefix.clone()
            };
            out.extend(wrap_styled_spans(
                spans,
                first_prefix,
                continuation_prefix,
                prose_width,
            ));
            continue;
        }

        if let Some(bullet_body) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let first_prefix = vec![
                Span::raw(indent.to_string()),
                Span::styled("• ", theme::muted_style()),
            ];
            let continuation_prefix = vec![Span::raw(format!("{indent}  "))];
            out.extend(wrap_styled_spans(
                parse_inline_spans(bullet_body),
                first_prefix,
                continuation_prefix,
                prose_width,
            ));
            continue;
        }

        if let Some((number, item_body)) = parse_numbered_item(trimmed) {
            let first_prefix = vec![
                Span::raw(indent.to_string()),
                Span::styled(format!("{number}. "), Style::default().fg(theme::AMBER)),
            ];
            let pad = " ".repeat(number.len() + 2);
            let continuation_prefix = vec![Span::raw(format!("{indent}{pad}"))];
            out.extend(wrap_styled_spans(
                parse_inline_spans(item_body),
                first_prefix,
                continuation_prefix,
                prose_width,
            ));
            continue;
        }

        let first_prefix = vec![Span::raw(indent.to_string())];
        out.extend(wrap_styled_spans(
            parse_inline_spans(raw_line),
            first_prefix.clone(),
            first_prefix,
            prose_width,
        ));
    }

    out
}

fn parse_heading(trimmed: &str) -> Option<(u8, &str)> {
    trimmed
        .strip_prefix("### ")
        .map(|text| (3, text))
        .or_else(|| trimmed.strip_prefix("## ").map(|text| (2, text)))
        .or_else(|| trimmed.strip_prefix("# ").map(|text| (1, text)))
}

fn parse_numbered_item(trimmed: &str) -> Option<(&str, &str)> {
    let digit_end = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    if digit_end == 0 {
        return None;
    }
    let body = trimmed[digit_end..].strip_prefix(". ")?;
    Some((&trimmed[..digit_end], body))
}

fn line_is_blank(line: &Line<'_>) -> bool {
    line.spans.iter().all(|span| span.content.trim().is_empty())
}

fn wrap_code_line(raw: &str, max_width: usize) -> Vec<String> {
    if raw.is_empty() {
        return vec![String::new()];
    }
    let max_width = max_width.max(1);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;
    for ch in raw.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if !current.is_empty() && current_width + ch_width > max_width {
            out.push(std::mem::take(&mut current));
            current_width = 0;
        }
        current.push(ch);
        current_width += ch_width;
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

#[derive(Clone, Copy)]
struct StyledChar {
    ch: char,
    style: Style,
}

fn tokenize_words(spans: &[Span<'static>]) -> Vec<Vec<StyledChar>> {
    let mut words = Vec::new();
    let mut current = Vec::new();
    for span in spans {
        for ch in span.content.chars() {
            if ch.is_whitespace() {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            } else {
                current.push(StyledChar {
                    ch,
                    style: span.style,
                });
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn styled_chars_width(chars: &[StyledChar]) -> usize {
    chars
        .iter()
        .map(|c| UnicodeWidthChar::width(c.ch).unwrap_or(0))
        .sum()
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans
        .iter()
        .map(|span| UnicodeWidthStr::width(span.content.as_ref()))
        .sum()
}

fn push_styled_chars(line: &mut Vec<Span<'static>>, chars: &[StyledChar]) {
    for styled in chars {
        if let Some(last) = line.last_mut()
            && last.style == styled.style
        {
            last.content.to_mut().push(styled.ch);
            continue;
        }
        line.push(Span::styled(styled.ch.to_string(), styled.style));
    }
}

fn wrap_styled_spans(
    spans: Vec<Span<'static>>,
    first_prefix: Vec<Span<'static>>,
    continuation_prefix: Vec<Span<'static>>,
    max_width: usize,
) -> Vec<Line<'static>> {
    let max_width = max_width.max(1);
    let words = tokenize_words(&spans);
    if words.is_empty() {
        return vec![Line::from(first_prefix)];
    }

    let mut lines = Vec::new();
    let mut current = first_prefix;
    let mut current_prefix_width = spans_width(&current);
    let mut current_content_width = 0usize;
    let continuation_width = spans_width(&continuation_prefix);

    for word in words {
        let mut pos = 0usize;
        while pos < word.len() {
            let remaining = &word[pos..];
            let remaining_width = styled_chars_width(remaining);
            let available = max_width.saturating_sub(current_prefix_width).max(1);

            if current_content_width > 0 {
                if current_content_width + 1 + remaining_width <= available {
                    current.push(Span::styled(
                        " ".to_string(),
                        Style::default().fg(theme::PRIMARY),
                    ));
                    push_styled_chars(&mut current, remaining);
                    current_content_width += 1 + remaining_width;
                    pos = word.len();
                } else {
                    lines.push(Line::from(current));
                    current = continuation_prefix.clone();
                    current_prefix_width = continuation_width;
                    current_content_width = 0;
                }
                continue;
            }

            if remaining_width <= available {
                push_styled_chars(&mut current, remaining);
                current_content_width = remaining_width;
                pos = word.len();
                continue;
            }

            let mut end = pos;
            let mut chunk_width = 0usize;
            while end < word.len() {
                let ch_width = UnicodeWidthChar::width(word[end].ch).unwrap_or(0);
                if end > pos && chunk_width + ch_width > available {
                    break;
                }
                chunk_width += ch_width;
                end += 1;
            }
            if end == pos {
                end = pos + 1;
                chunk_width = UnicodeWidthChar::width(word[pos].ch).unwrap_or(0);
            }
            push_styled_chars(&mut current, &word[pos..end]);
            current_content_width += chunk_width;
            pos = end;
            if pos < word.len() {
                lines.push(Line::from(current));
                current = continuation_prefix.clone();
                current_prefix_width = continuation_width;
                current_content_width = 0;
            }
        }
    }

    lines.push(Line::from(current));
    lines
}

fn find_single_asterisk(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'*' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2;
                continue;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Find the next `[label](url)` inline Markdown link in `text`.
/// Returns `(start, label_end, url_start, url_end)` byte offsets.
fn next_markdown_link(text: &str) -> Option<(usize, usize, usize, usize)> {
    let mut search_from = 0usize;
    while let Some(rel_start) = text[search_from..].find('[') {
        let start = search_from + rel_start;
        let label_start = start + 1;
        let Some(label_end_rel) = text[label_start..].find(']') else {
            return None;
        };
        let label_end = label_start + label_end_rel;
        let after_label = label_end + 1;
        if text[after_label..].starts_with('(') {
            let url_start = after_label + 1;
            if let Some(url_end_rel) = text[url_start..].find(')') {
                let url_end = url_start + url_end_rel;
                if label_end > label_start && url_end > url_start {
                    return Some((start, label_end, url_start, url_end));
                }
            }
        }
        search_from = start + 1;
    }
    None
}

fn parse_inline_spans(text: &str) -> Vec<Span<'static>> {
    let plain = || Style::default().fg(theme::PRIMARY);
    let bold = || plain().add_modifier(Modifier::BOLD);
    let italic = || plain().add_modifier(Modifier::ITALIC);
    let code = || Style::default().fg(INLINE_CODE_FG).bg(theme::SURFACE);
    let link = || Style::default().fg(INLINE_CODE_FG).add_modifier(Modifier::UNDERLINED);

    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let link_match = next_markdown_link(rest);
        let next = [
            (rest.find("**"), 0u8),
            (find_single_asterisk(rest), 1u8),
            (rest.find('`'), 2u8),
            (link_match.map(|l| l.0), 3u8),
        ]
        .into_iter()
        .filter_map(|(idx, kind)| idx.map(|i| (i, kind)))
        .min_by_key(|(idx, kind)| (*idx, *kind));

        let Some((idx, kind)) = next else {
            spans.push(Span::styled(rest.to_string(), plain()));
            break;
        };
        if idx > 0 {
            spans.push(Span::styled(rest[..idx].to_string(), plain()));
        }
        match kind {
            0 => {
                let after = &rest[idx + 2..];
                if let Some(end) = after.find("**") {
                    spans.push(Span::styled(after[..end].to_string(), bold()));
                    rest = &after[end + 2..];
                } else {
                    spans.push(Span::styled(rest[idx..].to_string(), plain()));
                    break;
                }
            }
            1 => {
                let after = &rest[idx + 1..];
                if let Some(end) = find_single_asterisk(after) {
                    spans.push(Span::styled(after[..end].to_string(), italic()));
                    rest = &after[end + 1..];
                } else {
                    spans.push(Span::styled(rest[idx..].to_string(), plain()));
                    break;
                }
            }
            2 => {
                let after = &rest[idx + 1..];
                if let Some(end) = after.find('`') {
                    if end > 0 {
                        spans.push(Span::styled(after[..end].to_string(), code()));
                    }
                    rest = &after[end + 1..];
                } else {
                    spans.push(Span::styled(rest[idx..].to_string(), plain()));
                    break;
                }
            }
            _ => {
                if let Some((_, label_end, _url_start, url_end)) = link_match {
                    let label = &rest[idx + 1..label_end];
                    spans.push(Span::styled(label.to_string(), link()));
                    rest = &rest[url_end + 1..];
                } else {
                    spans.push(Span::styled(rest[idx..].to_string(), plain()));
                    break;
                }
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    #[test]
    fn bullet_and_numbered_wrapping_preserves_hanging_indents() {
        let body = "- This is a deliberately long bullet item that must wrap across multiple lines while keeping a clean hanging indent aligned under the bullet text.\n\n12. This is a deliberately long numbered item that must wrap across multiple lines while keeping every continuation line aligned to the exact numbered prefix width.";
        let lines = render_markdown(body, "  ", 60);
        let rendered: Vec<String> = lines.iter().map(line_text).collect();

        let bullet_lines: Vec<&String> = rendered
            .iter()
            .filter(|line| line.trim_start().starts_with('•'))
            .collect();
        assert_eq!(bullet_lines.len(), 1);
        assert!(bullet_lines[0].starts_with("  • "));
        let bullet_start = rendered
            .iter()
            .position(|line| line.starts_with("  • "))
            .expect("bullet first line");
        for line in rendered.iter().skip(bullet_start + 1) {
            if line.is_empty() {
                break;
            }
            assert!(
                line.starts_with("    "),
                "bullet continuation should match `  • ` width: {line:?}"
            );
            assert!(!line.starts_with("  • "));
            assert!(UnicodeWidthStr::width(line.as_str()) <= 60);
        }

        let numbered_start = rendered
            .iter()
            .position(|line| line.starts_with("  12. "))
            .expect("numbered first line");
        for line in rendered.iter().skip(numbered_start + 1) {
            assert!(
                line.starts_with("      "),
                "numbered continuation should match `  12. ` width: {line:?}"
            );
            assert!(UnicodeWidthStr::width(line.as_str()) <= 60);
        }
    }

    #[test]
    fn inline_code_has_no_extra_spaces_and_uses_distinct_color() {
        let body = "## Read the docs\n\nOpen `Cargo.toml` and check `foo`.";
        let lines = render_markdown(body, "  ", 80);
        let heading_line = lines
            .iter()
            .find(|line| line_text(line).contains("Read the docs"))
            .expect("heading line");
        let heading = heading_line
            .spans
            .iter()
            .find(|span| span.content.contains("Read"))
            .expect("heading span");
        let code = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .find(|span| span.content.as_ref() == "Cargo.toml")
            .expect("inline code span");

        assert_eq!(code.style.fg, Some(INLINE_CODE_FG));
        assert_eq!(code.style.bg, Some(theme::SURFACE));
        assert_eq!(heading.style.fg, Some(theme::PRIMARY));
        assert!(heading.style.add_modifier.contains(Modifier::BOLD));
        assert_ne!(code.style.fg, heading.style.fg);
        assert!(
            lines
                .iter()
                .flat_map(|line| line.spans.iter())
                .all(|span| !span.content.contains(" Cargo.toml ")
                    && !span.content.contains(" foo "))
        );
        let body_line = lines
            .iter()
            .map(line_text)
            .find(|line| line.contains("Open"))
            .expect("paragraph line");
        assert_eq!(body_line, "  Open Cargo.toml and check foo.");
    }

    #[test]
    fn markdown_links_render_label_without_raw_url_syntax() {
        let body = "## How questions work\n\n**1. Prompt layer** see [chat.rs:1010-1012](file:///home/abullah/chat.rs#L1010-L1012) for details.";
        let rendered: Vec<String> = render_markdown(body, "  ", 100)
            .iter()
            .map(line_text)
            .collect();
        let joined = rendered.join("\n");
        assert!(joined.contains("How questions work"));
        assert!(!joined.contains("## How questions work"));
        assert!(joined.contains("1. Prompt layer"));
        assert!(!joined.contains("**1. Prompt layer**"));
        assert!(joined.contains("chat.rs:1010-1012"));
        assert!(!joined.contains("file:///home/abullah/chat.rs"));
        assert!(!joined.contains("](file://"));
    }

    #[test]
    fn italic_renders_without_literal_asterisks() {
        let mut lines = render_markdown("This is *very* important.", "  ", 80);
        let italic = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .find(|span| span.content.as_ref() == "very")
            .expect("italic span");
        assert!(italic.style.add_modifier.contains(Modifier::ITALIC));
        let text = line_text(&lines.pop().expect("line"));
        assert_eq!(text, "  This is very important.");
        assert!(!text.contains('*'));
    }
}
