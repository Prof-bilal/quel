//! Phase 2 UI state structs and renderers for:
//! - Bottom-right `ABILITIES` mini-strip
//! - Collapsible `SUB-AGENTS` dock (`Ctrl+S`) + `[v]` floating peek overlay
//! - Inline `1/2/3/4` Quick-Pick Card for `/mission` & `brainstorm`

use crate::theme;
use crate::ui::ellipsize_chars;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};

pub const MAX_ACTIVE_WORKTREES: usize = 2;

/// Single badge shown in the bottom-right `ABILITIES` mini-strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveAbilityBadge {
    pub name: String,
    pub lesson_count: u16,
    pub scope: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubAgentDockMode {
    #[default]
    Hidden,
    Collapsed,
    Expanded,
}

// Variants are part of the Phase 2 UI contract consumed by Phases 3–5 runtimes.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubAgentDockPhase {
    #[default]
    PreFlightRoster,
    Running,
    Receipts,
}

impl SubAgentDockPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::PreFlightRoster => "ROSTER",
            Self::Running => "RUNNING",
            Self::Receipts => "RECEIPTS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubAgentIsolation {
    #[default]
    SharedSeq,
    Worktree,
}

impl SubAgentIsolation {
    pub fn tag(self) -> &'static str {
        match self {
            Self::SharedSeq => "seq",
            Self::Worktree => "worktree",
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubAgentStatus {
    #[default]
    Ready,
    Running(u8),
    Done,
    Failed,
    Blocked,
}

impl SubAgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::Running(_) => "RUNNING",
            Self::Done => "PASS",
            Self::Failed => "FAIL",
            Self::Blocked => "BLOCKED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubAgentRow {
    pub step_index: usize,
    pub title: String,
    pub bot_name: String,
    pub owned_paths: Vec<String>,
    pub isolation: SubAgentIsolation,
    pub status: SubAgentStatus,
    pub tokens_used: u32,
    pub receipt_lines: Vec<String>,
    pub live_log_tail: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubAgentDockState {
    pub mode: SubAgentDockMode,
    pub phase: SubAgentDockPhase,
    pub selected_idx: usize,
    pub context_pack_tokens: u32,
    pub cache_hit_pct: Option<u8>,
    pub rows: Vec<SubAgentRow>,
    pub peek_open: bool,
}

impl SubAgentDockState {
    pub fn is_visible(&self) -> bool {
        self.mode != SubAgentDockMode::Hidden && !self.rows.is_empty()
    }

    pub fn toggle_collapse(&mut self) {
        self.mode = match self.mode {
            SubAgentDockMode::Expanded => SubAgentDockMode::Collapsed,
            SubAgentDockMode::Collapsed | SubAgentDockMode::Hidden => SubAgentDockMode::Expanded,
        };
    }

    pub fn hide(&mut self) {
        self.peek_open = false;
        self.mode = SubAgentDockMode::Hidden;
    }

    pub fn toggle_peek(&mut self) -> bool {
        if self.rows.is_empty() {
            self.peek_open = false;
            return false;
        }
        self.peek_open = !self.peek_open;
        self.peek_open
    }

    pub fn clamp_selection(&mut self) {
        if self.rows.is_empty() {
            self.selected_idx = 0;
        } else if self.selected_idx >= self.rows.len() {
            self.selected_idx = self.rows.len() - 1;
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            self.selected_idx = 0;
            return;
        }
        let len = self.rows.len() as isize;
        let next = (self.selected_idx as isize + delta).clamp(0, len - 1);
        self.selected_idx = next as usize;
    }

    /// Cycle the selected row's `bot_name` across the user's configured `bots`.
    pub fn cycle_selected_bot(&mut self, bots: &[String]) -> Option<String> {
        if bots.is_empty() {
            return None;
        }
        self.clamp_selection();
        let row = self.rows.get_mut(self.selected_idx)?;
        let next_idx = bots
            .iter()
            .position(|b| b == &row.bot_name)
            .map(|i| (i + 1) % bots.len())
            .unwrap_or(0);
        row.bot_name = bots[next_idx].clone();
        Some(row.bot_name.clone())
    }

    /// Toggle `SharedSeq` <-> `Worktree` on the selected row, capping active `Worktree` rows at 2.
    pub fn toggle_selected_isolation(&mut self) -> Result<SubAgentIsolation, &'static str> {
        self.clamp_selection();
        let worktree_count = self
            .rows
            .iter()
            .filter(|r| r.isolation == SubAgentIsolation::Worktree)
            .count();
        let Some(row) = self.rows.get_mut(self.selected_idx) else {
            return Err("No sub-agent step selected");
        };
        match row.isolation {
            SubAgentIsolation::Worktree => {
                row.isolation = SubAgentIsolation::SharedSeq;
                Ok(SubAgentIsolation::SharedSeq)
            }
            SubAgentIsolation::SharedSeq => {
                if worktree_count >= MAX_ACTIVE_WORKTREES {
                    Err("Max 2 active worktrees allowed")
                } else {
                    row.isolation = SubAgentIsolation::Worktree;
                    Ok(SubAgentIsolation::Worktree)
                }
            }
        }
    }

    /// Drop the currently selected row from the dock.
    pub fn drop_selected(&mut self) -> Option<SubAgentRow> {
        if self.rows.is_empty() {
            return None;
        }
        self.clamp_selection();
        let removed = self.rows.remove(self.selected_idx);
        self.clamp_selection();
        if self.rows.is_empty() {
            self.peek_open = false;
            self.mode = SubAgentDockMode::Hidden;
        }
        Some(removed)
    }

    pub fn is_bot_borrowed(&self, handle: &str) -> bool {
        if self.mode == SubAgentDockMode::Hidden {
            return false;
        }
        self.rows.iter().any(|r| {
            r.bot_name.eq_ignore_ascii_case(handle)
                && matches!(r.status, SubAgentStatus::Ready | SubAgentStatus::Running(_))
        })
    }

    pub fn summary_counts(&self) -> (usize, usize, u32) {
        let done = self
            .rows
            .iter()
            .filter(|r| matches!(r.status, SubAgentStatus::Done))
            .count();
        let total = self.rows.len();
        let tokens: u32 = self.rows.iter().map(|r| r.tokens_used).sum();
        (done, total, tokens)
    }

    pub fn desired_height(&self, parent_height: u16) -> u16 {
        if !self.is_visible() {
            return 0;
        }
        match self.mode {
            SubAgentDockMode::Hidden => 0,
            SubAgentDockMode::Collapsed => 1,
            SubAgentDockMode::Expanded => {
                let target = ((parent_height as u32 * 35) / 100) as u16;
                let max_h = parent_height.saturating_sub(6).max(5);
                target.clamp(5, 14).min(max_h)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickPickOption {
    pub label: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickPickSelection {
    Option { index: usize, label: String },
    UseRecommendedForRest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickPickState {
    pub step: u8,
    pub total: u8,
    pub question: String,
    pub options: Vec<QuickPickOption>,
    pub allow_other: bool,
    pub typing_other: bool,
}

impl QuickPickState {
    pub fn desired_height(&self) -> u16 {
        let opts = self.options.len().min(3) as u16;
        let other = u16::from(self.allow_other);
        // top border + question + options + other + footer + bottom border
        (opts + other + 4).max(5)
    }

    pub fn recommended_option(&self) -> Option<(usize, &QuickPickOption)> {
        self.options
            .iter()
            .enumerate()
            .find(|(_, opt)| opt.recommended)
            .or_else(|| self.options.first().map(|opt| (0, opt)))
    }
}

/// Render the bottom-right `ABILITIES` mini-strip (3–5 lines).
pub fn render_abilities_strip(frame: &mut Frame, abilities: &[ActiveAbilityBadge], area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(theme::BORDER))
        .title(" ABILITIES ")
        .title_style(theme::amber_bold())
        .style(Style::default().bg(theme::BG));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }
    if abilities.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " Auto-load ready",
                theme::muted_style(),
            ))),
            inner,
        );
        return;
    }
    let lines: Vec<Line> = abilities
        .iter()
        .take(inner.height as usize)
        .map(|ab| {
            let label = format!(" {} · {}L · {}", ab.name, ab.lesson_count, ab.scope);
            Line::from(Span::styled(
                ellipsize_chars(&label, inner.width as usize),
                Style::default().fg(theme::PRIMARY),
            ))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Render the collapsible `SUB-AGENTS` dock directly above the composer divider.
pub fn render_subagent_dock(frame: &mut Frame, dock: &SubAgentDockState, area: Rect) {
    if !dock.is_visible() || area.height == 0 || area.width == 0 {
        return;
    }
    match dock.mode {
        SubAgentDockMode::Hidden => {}
        SubAgentDockMode::Collapsed => {
            let (done, total, tokens) = dock.summary_counts();
            let text = format!(
                " SUB-AGENTS · {done}/{total} done · {} · {tokens} tok · Ctrl+S expand",
                dock.phase.label()
            );
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    ellipsize_chars(&text, area.width as usize),
                    theme::amber_bold().bg(theme::SURFACE),
                )))
                .style(Style::default().bg(theme::SURFACE)),
                area,
            );
        }
        SubAgentDockMode::Expanded => {
            let block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme::HAIRLINE_ACTIVE))
                .style(Style::default().bg(theme::SURFACE));
            let inner = block.inner(area);
            frame.render_widget(block, area);
            if inner.height < 2 || inner.width < 8 {
                return;
            }
            let rows_layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1), // header
                    Constraint::Min(1),    // body
                    Constraint::Length(1), // footer
                ])
                .split(inner);

            // Header: left title + right context-pack pill
            let hdr_cols = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(16), Constraint::Length(24)])
                .split(rows_layout[0]);
            let left_hdr = format!(" SUB-AGENTS [{}] · {}", dock.rows.len(), dock.phase.label());
            let right_hdr = format!("context-pack · {} tok ", dock.context_pack_tokens);
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(left_hdr, theme::amber_bold()))),
                hdr_cols[0],
            );
            frame.render_widget(
                Paragraph::new(
                    Line::from(Span::styled(right_hdr, theme::muted_style())).right_aligned(),
                ),
                hdr_cols[1],
            );

            // Body lines per phase
            let mut body_lines: Vec<Line> = Vec::new();
            let body_w = rows_layout[1].width as usize;
            let selected = dock.selected_idx.min(dock.rows.len().saturating_sub(1));
            for (idx, row) in dock.rows.iter().enumerate() {
                let is_sel = idx == selected;
                let bg = if is_sel {
                    theme::BOT_ACTIVE_BG
                } else {
                    theme::SURFACE
                };
                let marker = if is_sel { "▸ " } else { "  " };
                match dock.phase {
                    SubAgentDockPhase::PreFlightRoster => {
                        let owns = if row.owned_paths.is_empty() {
                            "—".to_string()
                        } else {
                            row.owned_paths.join(",")
                        };
                        let text = format!(
                            "{marker}{} · {} · owns: {owns} [{}]",
                            row.title,
                            row.bot_name,
                            row.isolation.tag()
                        );
                        body_lines.push(Line::from(Span::styled(
                            ellipsize_chars(&text, body_w),
                            Style::default().fg(theme::PRIMARY).bg(bg),
                        )));
                    }
                    SubAgentDockPhase::Running => {
                        let pct = match row.status {
                            SubAgentStatus::Running(p) => p.min(100),
                            SubAgentStatus::Done => 100,
                            _ => 0,
                        };
                        let filled = (pct as usize * 8) / 100;
                        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(8 - filled));
                        let lock = row
                            .owned_paths
                            .first()
                            .map(String::as_str)
                            .unwrap_or("—");
                        let text = format!(
                            "{marker}{} [{bar}] {pct:>3}% · {lock} · {} tok",
                            row.title, row.tokens_used
                        );
                        body_lines.push(Line::from(Span::styled(
                            ellipsize_chars(&text, body_w),
                            Style::default().fg(theme::PRIMARY).bg(bg),
                        )));
                    }
                    SubAgentDockPhase::Receipts => {
                        let badge_style = match row.status {
                            SubAgentStatus::Done => theme::emerald_style().bg(bg),
                            SubAgentStatus::Failed => theme::coral_style().bg(bg),
                            SubAgentStatus::Blocked => theme::amber_bold().bg(bg),
                            _ => theme::muted_style().bg(bg),
                        };
                        let badge = format!("[{}]", row.status.label());
                        let header_line = Line::from(vec![
                            Span::styled(marker, Style::default().fg(theme::PRIMARY).bg(bg)),
                            Span::styled(badge, badge_style),
                            Span::styled(
                                ellipsize_chars(
                                    &format!(" {} · {}", row.title, row.bot_name),
                                    body_w.saturating_sub(12),
                                ),
                                Style::default().fg(theme::PRIMARY).bg(bg),
                            ),
                        ]);
                        body_lines.push(header_line);
                        if is_sel {
                            for line in row.receipt_lines.iter().take(6) {
                                body_lines.push(Line::from(Span::styled(
                                    ellipsize_chars(&format!("    {line}"), body_w),
                                    theme::muted_style().bg(bg),
                                )));
                            }
                        }
                    }
                }
            }
            frame.render_widget(
                Paragraph::new(body_lines).wrap(Wrap { trim: false }),
                rows_layout[1],
            );

            // Footer keys per phase
            let footer_text = match dock.phase {
                SubAgentDockPhase::PreFlightRoster => {
                    " [Enter] Launch  [s] Swap Bot  [w] Worktree  [d] Drop  [Esc] Cancel"
                }
                SubAgentDockPhase::Running => {
                    " [v] Peek Logs  [p] Pause  [x] Abort  [Ctrl+S] Collapse"
                }
                SubAgentDockPhase::Receipts => " [f] Fix Failed  [d] Diff  [Ctrl+S] Collapse",
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    ellipsize_chars(footer_text, rows_layout[2].width as usize),
                    theme::muted_style(),
                ))),
                rows_layout[2],
            );
        }
    }
}

/// Render the floating read-only `[v]` Peek modal (styled like the `/thread btw` card).
pub fn render_subagent_peek_modal(frame: &mut Frame, dock: &SubAgentDockState, area: Rect) {
    if !dock.peek_open || dock.rows.is_empty() {
        return;
    }
    let idx = dock.selected_idx.min(dock.rows.len() - 1);
    let row = &dock.rows[idx];
    let modal_h = 14u16.min(area.height);
    let modal_w = area
        .width
        .saturating_sub(8)
        .clamp(48, 78)
        .min(area.width);
    let x = area.x + area.width.saturating_sub(modal_w) / 2;
    let y = area.y + area.height.saturating_sub(modal_h) / 2;
    let modal = Rect::new(x, y, modal_w, modal_h);
    frame.render_widget(Clear, modal);

    let mut lines = vec![
        Line::from(Span::styled(
            format!("  Peek · {} ({})", row.title, row.bot_name),
            theme::amber_bold(),
        )),
        Line::from(""),
    ];
    if row.live_log_tail.is_empty() {
        lines.push(Line::from(Span::styled(
            "  Waiting for live worker output…",
            theme::muted_style(),
        )));
    } else {
        for log in row.live_log_tail.iter().rev().take(8).rev() {
            lines.push(Line::from(Span::styled(
                ellipsize_chars(&format!("  {log}"), modal_w.saturating_sub(4) as usize),
                theme::emerald_style(),
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  [Esc] / [v] Close peek (read-only)",
        theme::muted_style(),
    )));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::AMBER))
        .title(" Sub-Agent Peek ")
        .title_style(theme::amber_bold())
        .style(Style::default().bg(theme::SURFACE).fg(theme::PRIMARY));
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        modal,
    );
}

/// Render the inline `1/2/3/4` Quick-Pick Card directly above the `>` input bar.
pub fn render_quick_pick_card(frame: &mut Frame, qp: &QuickPickState, area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme::AMBER))
        .title(format!(" Quick-Pick {}/{} ", qp.step, qp.total.max(1)))
        .title_style(theme::amber_bold())
        .style(Style::default().bg(theme::SURFACE).fg(theme::PRIMARY));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let w = inner.width as usize;
    let mut lines = vec![Line::from(Span::styled(
        ellipsize_chars(&format!(" {}", qp.question), w),
        Style::default()
            .fg(theme::PRIMARY)
            .add_modifier(Modifier::BOLD),
    ))];
    for (i, opt) in qp.options.iter().take(3).enumerate() {
        let rec = if opt.recommended {
            " (recommended)"
        } else {
            ""
        };
        let label = format!(" [{}] {}{}", i + 1, opt.label, rec);
        let style = if opt.recommended {
            theme::emerald_style().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(Span::styled(ellipsize_chars(&label, w), style)));
    }
    if qp.allow_other {
        let other_label = if qp.typing_other {
            " [4] Other (typing in input bar below…)"
        } else {
            " [4] Other (type your own)"
        };
        lines.push(Line::from(Span::styled(
            ellipsize_chars(other_label, w),
            theme::amber_bold(),
        )));
    }
    lines.push(Line::from(Span::styled(
        ellipsize_chars(" [Enter] Recommended  [s] Use recommended for rest", w),
        theme::muted_style(),
    )));

    frame.render_widget(Paragraph::new(lines), inner);
}
