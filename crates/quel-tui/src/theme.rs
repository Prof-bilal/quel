use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders, Padding};

/// Quel Minimal Graphite Dark Design System (inspired by AGY CLI, Claude Code & OpenCode)
pub const BG: Color = Color::Rgb(0x12, 0x13, 0x16); // #121316 Deep Calm Canvas
pub const SURFACE: Color = Color::Rgb(0x19, 0x1B, 0x20); // #191B20 Floating Modal / Pill Surface
pub const BORDER: Color = Color::Rgb(0x26, 0x29, 0x32); // #262932 Subtle Hairline
pub const HAIRLINE_ACTIVE: Color = Color::Rgb(0x3B, 0x51, 0x6B); // #3B516B Focused Chat Bar Hairline
pub const AMBER: Color = Color::Rgb(0xFF, 0xBD, 0x4E); // #FFBD4E Warm Signature Accent
pub const PROMPT_BLUE: Color = Color::Rgb(0x60, 0xA5, 0xFA); // #60A5FA Clean `>` Prompt Accent
pub const PRIMARY: Color = Color::Rgb(0xEC, 0xEE, 0xF2); // #ECEEF2 Crisp Off-White
pub const MUTED: Color = Color::Rgb(0x82, 0x8A, 0x99); // #828A99 Quiet Metadata (WCAG AA on BG & SURFACE)
pub const EMERALD: Color = Color::Rgb(0x4A, 0xDE, 0x80); // #4ADE80 Ready / Pass
pub const CORAL: Color = Color::Rgb(0xF8, 0x71, 0x71); // #F87171 Error / Deny
pub const BOT_ACTIVE_BG: Color = Color::Rgb(0x1E, 0x2F, 0x4A); // Active bot card fill
pub const BOT_ACTIVE_BORDER: Color = Color::Rgb(0x60, 0xA5, 0xFA); // Active bot accent
pub const BOT_HOVER_BG: Color = Color::Rgb(0x19, 0x21, 0x2E); // Selected / hover bot card
pub const DANGER_SUBTLE: Color = Color::Rgb(0xF8, 0x71, 0x71); // Delete [x] accent

pub fn base_style() -> Style {
    Style::default().fg(PRIMARY).bg(BG)
}

pub fn muted_style() -> Style {
    Style::default().fg(MUTED)
}

pub fn amber_bold() -> Style {
    Style::default().fg(AMBER).add_modifier(Modifier::BOLD)
}

pub fn emerald_style() -> Style {
    Style::default().fg(EMERALD)
}

pub fn coral_style() -> Style {
    Style::default().fg(CORAL)
}

/// Minimal borderless section block with a single subtle top hairline (zero heavy box-soup).
pub fn panel_block<'a>(title: impl Into<String>, focused: bool) -> Block<'a> {
    let border_color = if focused { AMBER } else { BORDER };
    let title_style = if focused {
        amber_bold()
    } else {
        Style::default().fg(MUTED).add_modifier(Modifier::BOLD)
    };
    let raw_title = title.into();
    let block = Block::default()
        .borders(Borders::TOP)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(border_color))
        .padding(Padding::new(1, 1, 1, 0))
        .style(Style::default().bg(BG).fg(PRIMARY));
    if raw_title.is_empty() {
        block
    } else {
        block
            .title(format!(" {raw_title} "))
            .title_style(title_style)
    }
}

/// Truncate `text` to `max_w` terminal columns so table/footer rows never wrap.
pub fn truncate_cols(text: &str, max_w: usize) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if max_w == 0 {
        return String::new();
    }
    if text.width() <= max_w {
        return text.to_string();
    }
    if max_w == 1 {
        return "…".to_string();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw >= max_w {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

pub fn selected_row_style() -> Style {
    Style::default()
        .fg(PRIMARY)
        .bg(BOT_ACTIVE_BG)
        .add_modifier(Modifier::BOLD)
}

/// Slate-blue 2-pane table/inspector block (`SURFACE` fill, `BOT_ACTIVE_BORDER` when focused).
pub fn slate_panel<'a>(title: impl Into<String>, focused: bool) -> Block<'a> {
    let border = if focused { BOT_ACTIVE_BORDER } else { BORDER };
    let title_style = if focused {
        Style::default()
            .fg(BOT_ACTIVE_BORDER)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(MUTED).add_modifier(Modifier::BOLD)
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border))
        .padding(Padding::new(1, 1, 0, 0))
        .style(Style::default().bg(SURFACE).fg(PRIMARY))
        .title(format!(" {} ", title.into()))
        .title_style(title_style)
}

/// Clean floating rounded modal block for wizards, command palette, folder picker & help.
pub fn modal_block<'a>(title: impl Into<String>) -> Block<'a> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER))
        .padding(Padding::new(1, 1, 0, 0))
        .style(Style::default().bg(SURFACE).fg(PRIMARY))
        .title(format!(" {} ", title.into()))
        .title_style(amber_bold())
}
