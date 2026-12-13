//! Local, inspectable preferences. No model inference or automation.
pub(crate) mod form;
use crate::design::Palette;
use egui::*;
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn age(time: u64) -> String {
    let seconds = now().saturating_sub(time);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => {
            if seconds < 172800 {
                "yesterday".into()
            } else {
                format!("{} days ago", seconds / 86400)
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Rule {
    text: String,
    category: String,
    source: String,
    confidence: u8,
    evidence: u32,
    pinned: bool,
    valid_from: u64,
    ingested_at: u64,
    valid_to: Option<u64>,
    previous: Option<usize>,
}
impl Rule {
    fn new(text: &str, category: &str, source: &str) -> Self {
        let t = now();
        Self {
            text: text.into(),
            category: category.into(),
            source: source.into(),
            confidence: 100,
            evidence: 1,
            pinned: false,
            valid_from: t,
            ingested_at: t,
            valid_to: None,
            previous: None,
        }
    }
    fn matches(&self, filter: Filter, query: &str) -> bool {
        let visible = match filter {
            Filter::Active => self.valid_to.is_none(),
            Filter::Pinned => self.pinned && self.valid_to.is_none(),
            Filter::Past => self.valid_to.is_some(),
        };
        visible
            && [&self.text, &self.category, &self.source]
                .iter()
                .any(|s| s.to_lowercase().contains(query))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Goal {
    title: String,
    metric: String,
    watch: String,
    review: bool,
    parent: Option<usize>,
    done: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Mind {
    #[serde(default)]
    pub vault: crate::vault::Vault,
    rules: Vec<Rule>,
    goals: Vec<Goal>,
}
impl Default for Mind {
    fn default() -> Self {
        let rules = [
            (
                "Lead with the outcome, then give one concrete example.",
                "Writing",
                "Sample · Revised launch posts",
                94,
                12,
            ),
            (
                "Run the relevant tests before proposing a code change.",
                "Engineering",
                "Sample · Code review feedback",
                91,
                8,
            ),
            (
                "Ask before sending a message outside the workspace.",
                "Communication",
                "Sample · Approval preferences",
                100,
                5,
            ),
            (
                "Cite primary sources when comparing products.",
                "Research",
                "Sample · Research briefs",
                82,
                6,
            ),
        ]
        .into_iter()
        .map(|(text, category, source, confidence, evidence)| Rule {
            confidence,
            evidence,
            pinned: category == "Communication",
            ..Rule::new(text, category, source)
        })
        .collect();
        Self {
            vault: Default::default(),
            rules,
            goals: vec![
                Goal {
                    title: "Ship the desktop preview".into(),
                    metric: "All release checks pass".into(),
                    watch: "Org Board".into(),
                    review: true,
                    ..Default::default()
                },
                Goal {
                    title: "Verify onboarding".into(),
                    metric: "Three signup scenarios pass".into(),
                    watch: "#engineering".into(),
                    parent: Some(0),
                    ..Default::default()
                },
                Goal {
                    title: "Publish a weekly update".into(),
                    metric: "One approved post each Friday".into(),
                    watch: "Social Hub".into(),
                    review: true,
                    ..Default::default()
                },
            ],
        }
    }
}
impl Mind {
    pub(crate) fn save_rule(
        &mut self,
        prior: Option<usize>,
        text: &str,
        category: &str,
    ) -> Result<usize, &'static str> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Write a rule first.");
        }
        if self.rules.iter().enumerate().any(|(i, r)| {
            r.valid_to.is_none()
                && r.text.eq_ignore_ascii_case(text)
                && (Some(i) != prior || r.category == category)
        }) {
            return Err("This rule is already active.");
        }
        let mut rule = Rule::new(text, category, "Added by you");
        if let Some(i) = prior {
            let old = &mut self.rules[i];
            if old.pinned || old.valid_to.is_some() {
                return Err("Only active, unpinned rules can be revised.");
            }
            old.valid_to = Some(rule.valid_from);
            rule.previous = Some(i);
            rule.source = "Revised by you".into();
        }
        self.rules.push(rule);
        Ok(self.rules.len() - 1)
    }
    fn reject(&mut self, title: &str) -> usize {
        let source = format!("Rejected brief · {title}");
        if let Some(i) = self.rules.iter().rposition(|r| r.source == source) {
            if self.rules[i].valid_to.is_some() {
                // Follow revisions without changing user-authored evidence.
                let mut current = i;
                for (j, r) in self.rules.iter().enumerate().skip(i + 1) {
                    if r.previous == Some(current) {
                        current = j;
                    }
                }
                return current;
            }
            let rule = &mut self.rules[i];
            if !rule.pinned && rule.valid_to.is_none() {
                rule.evidence += 1;
                rule.confidence = (rule.confidence + 5).min(95);
            }
            return i;
        }
        self.rules.push(Rule {
            confidence: 60,
            ..Rule::new(
                &format!("Ask before proposing “{title}” again."),
                "Briefs",
                &source,
            )
        });
        self.rules.len() - 1
    }
}

#[derive(Default, PartialEq, Copy, Clone)]
enum Filter {
    #[default]
    Active,
    Pinned,
    Past,
}
enum Edit {
    Rule(Option<usize>, String, String),
    Goal(Option<usize>, Goal),
}
#[derive(Default)]
pub struct Taste {
    open_only: bool,
    collapsed: std::collections::HashSet<usize>,
    pub stack: bool,
    pub library: crate::vault::Library,
    goals: bool,
    query: String,
    filter: Filter,
    selected: Option<usize>,
    edit: Option<Edit>,
    error: String,
}
#[derive(Default)]
pub struct Outcome {
    pub close: bool,
    pub changed: bool,
}
fn icon(code: &str, size: f32) -> RichText {
    RichText::new(code).font(FontId::new(size, FontFamily::Name("icons".into())))
}
fn primary(text: &str, p: Palette) -> Button<'static> {
    Button::new(
        RichText::new(text.to_owned())
            .color(p.accent_on_primary)
            .size(13.),
    )
    .min_size(vec2(100., 33.))
    .corner_radius(9)
    .fill(p.accent_primary)
}
fn muted(ui: &mut Ui, p: Palette, text: impl Into<String>) {
    ui.label(RichText::new(text).size(12.).color(p.fg_secondary));
}
fn panel(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_card)
        .corner_radius(14)
        .inner_margin(15)
}
fn meter(ui: &mut Ui, p: Palette, confidence: u8) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.), Sense::hover());
    ui.painter().rect_filled(r, 3, p.bg_canvas);
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(r.width() * confidence as f32 / 100., 5.)),
        3,
        if confidence >= 90 {
            p.status_pass
        } else {
            p.accent_primary
        },
    );
}
impl Taste {
    pub fn learn(&mut self, mind: &mut Mind, title: &str) {
        *self = Self {
            selected: Some(mind.reject(title)),
            ..Default::default()
        };
    }
    pub fn back(&mut self) -> bool {
        self.error.clear();
        if self.stack {
            self.library.back()
        } else {
            self.edit.take().is_some() || self.selected.take().is_some()
        }
    }
    pub fn show(&mut self, ui: &mut Ui, mind: &mut Mind, p: Palette, overlay: bool) -> Outcome {
        let mut out = Outcome::default();
        let width = ui.available_width();
        ui.spacing_mut().item_spacing = vec2(10., 10.);
        let can_add = if self.stack {
            !self.library.editing()
        } else {
            self.edit.is_none()
        };
        ui.horizontal(|ui| {
            ui.label(icon(ic::BRAIN, 24.).color(p.accent_text));
            ui.label(RichText::new("Mind & Taste").strong().size(19.));
            if width > 500. {
                muted(ui, p, "Local preview");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if overlay {
                    out.close = ui.button(icon(ic::X, 15.)).on_hover_text("Close").clicked();
                }
                if width > 330. && can_add {
                    self.create_button(ui, p, mind);
                }
            });
        });
        if width <= 330. && can_add {
            self.create_button(ui, p, mind);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(!self.goals && !self.stack, "Taste rules")
                .clicked()
            {
                self.goals = false;
                self.stack = false;
            }
            if ui
                .selectable_label(self.goals && !self.stack, "Goal tree")
                .clicked()
            {
                self.goals = true;
                self.stack = false;
            }
            if ui
                .selectable_label(self.stack && !self.library.ledger, "Stack & Docs")
                .clicked()
            {
                self.stack = true;
                self.library.ledger = false;
            }
            if ui
                .selectable_label(
                    self.stack && self.library.ledger,
                    format!("Research  {}", mind.vault.research_count()),
                )
                .clicked()
            {
                self.stack = true;
                self.library.ledger = true;
            }
        });
        if !self.stack
            && self
                .edit
                .as_ref()
                .is_some_and(|e| matches!(e, Edit::Goal(..)) != self.goals)
        {
            self.edit = None;
            self.error.clear();
        }
        ui.separator();
        let h = if overlay {
            ui.available_height()
        } else {
            (ui.clip_rect().bottom() - ui.cursor().top() - 24.).clamp(320., 900.)
        };
        if self.stack {
            out.changed = self.library.show(ui, &mut mind.vault, p, h);
            return out;
        }
        let wide = width >= 720.;
        let detail = self.edit.is_some() || (!self.goals && (wide || self.selected.is_some()));
        let split = wide && detail;
        let side = (width * 0.39).clamp(330., 420.);
        ui.horizontal_top(|ui| {
            if !detail || split {
                let w = if split { width - side - 10. } else { width };
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    if self.goals {
                        self.tree(ui, mind, p, h, &mut out);
                    } else {
                        self.rules(ui, mind, p, h, wide);
                    }
                });
            }
            if detail {
                let w = if split { side } else { width };
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ScrollArea::vertical()
                        .max_height(h)
                        .id_salt(("taste-detail", self.selected, self.edit.is_some()))
                        .show(ui, |ui| {
                            panel(p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if self.edit.is_some() {
                                    out.changed |= self.editor(ui, mind, p);
                                } else if !self.goals {
                                    if !wide && ui.button("Back to rules").clicked() {
                                        self.selected = None;
                                        return;
                                    }
                                    self.details(ui, mind, p, &mut out);
                                }
                            });
                        });
                });
            }
        });
        out
    }
    fn create_button(&mut self, ui: &mut Ui, p: Palette, mind: &Mind) {
        if self.stack {
            if self.library.ledger {
                if ui.add(primary("+  New task", p)).clicked() {
                    self.library.new_research();
                }
            } else if ui.add(primary("+  Add source", p)).clicked() {
                self.library.start(&mind.vault, "");
            }
            return;
        }
        if ui
            .add(primary(
                if self.goals {
                    "+  New goal"
                } else {
                    "+  New rule"
                },
                p,
            ))
            .clicked()
        {
            self.error.clear();
            self.edit = Some(if self.goals {
                Edit::Goal(None, Goal::default())
            } else {
                Edit::Rule(None, String::new(), "General".into())
            });
        }
    }
    fn rules(&mut self, ui: &mut Ui, mind: &Mind, p: Palette, h: f32, wide: bool) {
        let start = ui.cursor().top();
        Frame::new()
            .fill(p.bg_card)
            .corner_radius(10)
            .inner_margin(9)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon(ic::MAGNIFYING_GLASS, 17.).color(p.fg_secondary));
                    ui.add(
                        TextEdit::singleline(&mut self.query)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Search rules or evidence"),
                    );
                });
            });
        ui.horizontal_wrapped(|ui| {
            for (filter, label) in [
                (Filter::Active, "Active"),
                (Filter::Pinned, "Pinned"),
                (Filter::Past, "Superseded"),
            ] {
                ui.selectable_value(&mut self.filter, filter, label);
            }
        });
        let q = self.query.trim().to_lowercase();
        let ids: Vec<_> = mind
            .rules
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, r)| r.matches(self.filter, &q))
            .map(|(i, _)| i)
            .collect();
        if self.selected.is_none_or(|i| !ids.contains(&i)) {
            self.selected = if wide { ids.first().copied() } else { None };
        }
        let height = (h - (ui.cursor().top() - start)).max(100.);
        ScrollArea::vertical()
            .id_salt(("rule-results", self.filter as u8, &q))
            .max_height(height)
            .show(ui, |ui| {
                if ids.is_empty() {
                    muted(ui, p, "No matching rules. Try another search or filter.");
                }
                for i in ids {
                    let r = &mind.rules[i];
                    let active = self.selected == Some(i);
                    let card = Frame::new()
                        .fill(if active { p.bg_selected } else { p.bg_card })
                        .stroke(Stroke::new(
                            1_f32,
                            if active {
                                p.border_focus
                            } else {
                                p.border_subtle
                            },
                        ))
                        .corner_radius(12)
                        .inner_margin(13)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&r.category).size(12.).color(p.accent_text));
                                if r.pinned {
                                    ui.label(icon(ic::LOCK, 14.).color(p.status_warn));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    muted(ui, p, format!("{}% confidence", r.confidence));
                                });
                            });
                            ui.label(RichText::new(&r.text).size(14.).color(p.fg_primary));
                            meter(ui, p, r.confidence);
                        })
                        .response;
                    if card
                        .interact(Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.selected = Some(i);
                        self.edit = None;
                        self.error.clear();
                    }
                }
            });
    }
    fn details(&mut self, ui: &mut Ui, mind: &mut Mind, p: Palette, out: &mut Outcome) {
        let Some(i) = self.selected else {
            ui.strong("Rule details");
            muted(ui, p, "Select a rule to see its evidence and history.");
            return;
        };
        let r = &mut mind.rules[i];
        ui.horizontal(|ui| {
            ui.strong("Rule details");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.colored_label(
                    if r.valid_to.is_none() {
                        p.status_pass
                    } else {
                        p.fg_secondary
                    },
                    if r.valid_to.is_none() {
                        "Active"
                    } else {
                        "Superseded"
                    },
                );
            });
        });
        ui.label(RichText::new(&r.text).size(16.));
        ui.separator();
        ui.strong("Evidence");
        muted(
            ui,
            p,
            format!(
                "{} {}   ·   {}% confidence",
                r.evidence,
                if r.evidence == 1 {
                    "observation"
                } else {
                    "observations"
                },
                r.confidence
            ),
        );
        ui.label(&r.source);
        muted(ui, p, format!("Recorded {}", age(r.ingested_at)));
        if r.valid_from != r.ingested_at {
            muted(ui, p, format!("Effective {}", age(r.valid_from)));
        }
        if let Some(end) = r.valid_to {
            muted(ui, p, format!("Superseded {}", age(end)));
        } else {
            ui.separator();
            if ui
                .checkbox(&mut r.pinned, "Pin as constitutional rule")
                .changed()
            {
                out.changed = true;
            }
            muted(ui, p, "Pinned rules stay locked until you unpin them.");
            if ui
                .add_enabled(
                    !r.pinned,
                    Button::new("Revise rule").min_size(vec2(100., 32.)),
                )
                .clicked()
            {
                self.edit = Some(Edit::Rule(Some(i), r.text.clone(), r.category.clone()));
            }
        }
        let previous = r.previous;
        if let Some(prev) = previous
            && let Some(old) = mind.rules.get(prev)
        {
            ui.separator();
            ui.strong("Previous version");
            muted(ui, p, &old.text);
        }
        if let Some(next) = mind.rules.iter().find(|r| r.previous == Some(i)) {
            ui.separator();
            ui.strong("Replaced by");
            muted(ui, p, &next.text);
        }
    }
    fn tree(&mut self, ui: &mut Ui, mind: &mut Mind, p: Palette, h: f32, out: &mut Outcome) {
        let total = mind.goals.len();
        let complete = mind.goals.iter().filter(|g| g.done).count();
        let start = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            ui.label(icon(ic::TARGET, 19.).color(p.accent_text));
            ui.label(RichText::new(format!("{complete} of {total} complete")).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.selectable_label(self.open_only, "Open only").clicked() {
                    self.open_only = !self.open_only;
                }
            });
        });
        meter(ui, p, ((complete * 100) / total.max(1)) as u8);
        let available = h - (ui.cursor().top() - start);
        ScrollArea::vertical()
            .id_salt("goals")
            .max_height(available)
            .show(ui, |ui| {
                if self.open_only && complete == total {
                    muted(ui, p, "All goals complete.");
                }
                let mut children = vec![Vec::new(); total + 1];
                for (i, g) in mind.goals.iter().enumerate() {
                    children[g.parent.filter(|&j| j < i).unwrap_or(total)].push(i);
                }
                let mut pending: Vec<_> =
                    children[total].iter().rev().map(|&i| (i, 0usize)).collect();
                while let Some((i, depth)) = pending.pop() {
                    let group = &children[i];
                    let n = group.iter().filter(|&&id| mind.goals[id].done).count();
                    if !self.collapsed.contains(&i) || self.open_only {
                        pending.extend(group.iter().rev().map(|&j| (j, depth + 1)));
                    }
                    let g = &mut mind.goals[i];
                    if self.open_only && g.done {
                        continue;
                    }
                    let active = matches!(self.edit,Some(Edit::Goal(Some(id),_)) if id==i);
                    let indent = (depth as f32 * 25.).min(ui.available_width() * 0.2);
                    let w = ui.available_width() - indent;
                    ui.push_id(i, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            if indent > 0. {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(indent, 34.), Sense::hover());
                                ui.painter().text(
                                    r.right_bottom() - vec2(12., 8.),
                                    Align2::CENTER_CENTER,
                                    ic::ARROW_BEND_DOWN_RIGHT,
                                    FontId::new(17., FontFamily::Name("icons".into())),
                                    p.fg_muted,
                                );
                            }
                            ui.allocate_ui_with_layout(
                                vec2(w, 0.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    Frame::new()
                                        .fill(if active { p.bg_selected } else { p.bg_card })
                                        .inner_margin(12)
                                        .corner_radius(12)
                                        .stroke(Stroke::new(
                                            1_f32,
                                            if active {
                                                p.border_focus
                                            } else {
                                                p.border_subtle
                                            },
                                        ))
                                        .show(ui, |ui| {
                                            ui.set_width(w - 26.);
                                            ui.spacing_mut().item_spacing = vec2(7., 5.);
                                            ui.horizontal(|ui| {
                                                let (r, b) = ui.allocate_exact_size(
                                                    Vec2::splat(22.),
                                                    Sense::click(),
                                                );
                                                let color = if g.done {
                                                    p.status_pass
                                                } else if b.hovered() {
                                                    p.accent_text
                                                } else {
                                                    p.fg_muted
                                                };
                                                ui.painter().text(
                                                    r.center(),
                                                    Align2::CENTER_CENTER,
                                                    if g.done {
                                                        ic::CHECK_CIRCLE
                                                    } else {
                                                        ic::CIRCLE
                                                    },
                                                    FontId::new(
                                                        20.,
                                                        FontFamily::Name("icons".into()),
                                                    ),
                                                    color,
                                                );
                                                if b.on_hover_cursor(CursorIcon::PointingHand)
                                                    .on_hover_text(if g.done {
                                                        "Reopen goal"
                                                    } else {
                                                        "Mark complete"
                                                    })
                                                    .clicked()
                                                {
                                                    g.done = !g.done;
                                                    out.changed = true;
                                                    if let Some(Edit::Goal(Some(id), draft)) =
                                                        &mut self.edit
                                                        && *id == i
                                                    {
                                                        draft.done = g.done;
                                                    }
                                                }
                                                let title = RichText::new(&g.title)
                                                    .size(15.)
                                                    .strong()
                                                    .color(if g.done {
                                                        p.status_pass
                                                    } else {
                                                        p.fg_primary
                                                    });
                                                let edit = ui
                                                    .allocate_ui_with_layout(
                                                        vec2(
                                                            (ui.available_width() - 40.).max(40.),
                                                            26.,
                                                        ),
                                                        Layout::left_to_right(Align::Center),
                                                        |ui| {
                                                            ui.add(
                                                                Label::new(title)
                                                                    .truncate()
                                                                    .sense(Sense::click()),
                                                            )
                                                            .on_hover_text(&g.title)
                                                            .clicked()
                                                        },
                                                    )
                                                    .inner;
                                                if ui
                                                    .add(
                                                        Button::new(icon(ic::PENCIL_SIMPLE, 16.))
                                                            .frame(false),
                                                    )
                                                    .on_hover_text("Edit goal")
                                                    .clicked()
                                                    || edit
                                                {
                                                    self.error.clear();
                                                    self.edit =
                                                        Some(Edit::Goal(Some(i), g.clone()));
                                                }
                                            });
                                            ui.spacing_mut().indent = 29.;
                                            ui.indent("meta", |ui| {
                                                if !g.metric.is_empty() {
                                                    ui.add(
                                                        Label::new(
                                                            RichText::new(&g.metric)
                                                                .size(13.)
                                                                .color(p.fg_secondary),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                                ui.horizontal_wrapped(|ui| {
                                                    if !g.watch.is_empty() {
                                                        ui.label(
                                                            RichText::new(&g.watch)
                                                                .size(12.)
                                                                .color(p.accent_text),
                                                        );
                                                    }
                                                    muted(
                                                        ui,
                                                        p,
                                                        if g.review {
                                                            "Approval required"
                                                        } else {
                                                            "Observe only"
                                                        },
                                                    );
                                                    if !group.is_empty() && !self.open_only {
                                                        let closed = self.collapsed.contains(&i);
                                                        if ui
                                                            .small_button(format!(
                                                                "{n}/{}  {}",
                                                                group.len(),
                                                                if closed {
                                                                    "Show"
                                                                } else {
                                                                    "Hide"
                                                                }
                                                            ))
                                                            .clicked()
                                                        {
                                                            if closed {
                                                                self.collapsed.remove(&i);
                                                            } else {
                                                                self.collapsed.insert(i);
                                                            }
                                                        }
                                                    }
                                                    if ui
                                                        .add(
                                                            Button::new(
                                                                RichText::new("+  Subgoal")
                                                                    .size(12.)
                                                                    .color(p.accent_text),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.collapsed.remove(&i);
                                                        self.error.clear();
                                                        self.edit = Some(Edit::Goal(
                                                            None,
                                                            Goal {
                                                                parent: Some(i),
                                                                ..Default::default()
                                                            },
                                                        ));
                                                    }
                                                });
                                            });
                                        });
                                },
                            );
                        });
                    });
                }
            });
    }
    fn editor(&mut self, ui: &mut Ui, mind: &mut Mind, p: Palette) -> bool {
        let edit = self.edit.as_mut().unwrap();
        let mut cancel = false;
        match edit {
            Edit::Rule(prior, text, category) => {
                ui.strong(if prior.is_some() {
                    "Revise rule"
                } else {
                    "New rule"
                });
                muted(ui, p, "Principle");
                ui.add(
                    TextEdit::multiline(text)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4)
                        .margin(10)
                        .char_limit(400)
                        .hint_text("What should agents remember?"),
                );
                muted(ui, p, "Category");
                ui.horizontal_wrapped(|ui| {
                    for name in [
                        "General",
                        "Writing",
                        "Engineering",
                        "Research",
                        "Communication",
                        "Briefs",
                    ] {
                        ui.selectable_value(category, name.into(), name);
                    }
                });
                if prior.is_some() {
                    muted(ui, p, "The previous version will remain under Superseded.");
                }
            }
            Edit::Goal(id, g) => {
                cancel = form::header(
                    ui,
                    p,
                    ic::TARGET,
                    if id.is_some() {
                        "Edit goal"
                    } else if g.parent.is_some() {
                        "New subgoal"
                    } else {
                        "New goal"
                    },
                );
                if let Some(parent) = g.parent {
                    muted(ui, p, format!("Under {}", mind.goals[parent].title));
                }
                ui.add_space(4.);
                form::label(ui, p, "Goal");
                form::field(ui, p, &mut g.title, "What do you want to achieve?", 140);
                form::label(ui, p, "Success measure");
                ui.add(
                    TextEdit::multiline(&mut g.metric)
                        .desired_rows(2)
                        .margin(10)
                        .desired_width(f32::INFINITY)
                        .char_limit(140)
                        .hint_text(
                            RichText::new("How will you know it’s done?")
                                .size(13.)
                                .color(p.fg_muted),
                        ),
                );
                form::label(ui, p, "Source  ·  Optional");
                form::field(ui, p, &mut g.watch, "Channel or workspace to watch", 140);
                ui.add_space(3.);
                form::label(ui, p, "Agent permissions");
                if form::choice(
                    ui,
                    p,
                    !g.review,
                    ic::EYE,
                    "Observe only",
                    "Report progress without taking action.",
                ) {
                    g.review = false;
                }
                if form::choice(
                    ui,
                    p,
                    g.review,
                    ic::NOTE_PENCIL,
                    "Draft for approval",
                    "Prepare drafts for you to review.",
                ) {
                    g.review = true;
                }
                muted(ui, p, "Monitoring is simulated in this preview.");
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(p.status_warn, &self.error);
        }
        let valid = match &*edit {
            Edit::Goal(_, g) => !g.title.trim().is_empty(),
            Edit::Rule(_, t, _) => !t.trim().is_empty(),
        };
        let (dismiss, save) = form::footer(
            ui,
            p,
            if self.goals { "Save goal" } else { "Save rule" },
            valid,
        );
        cancel |= dismiss;
        if cancel {
            self.back();
            return false;
        }
        if !save {
            return false;
        }
        match edit {
            Edit::Rule(prior, text, category) => match mind.save_rule(*prior, text, category) {
                Ok(i) => {
                    self.filter = Filter::Active;
                    self.query.clear();
                    self.selected = Some(i);
                }
                Err(e) => {
                    self.error = e.into();
                    return false;
                }
            },
            Edit::Goal(id, g) => {
                g.title = g.title.trim().into();
                if g.title.is_empty() {
                    self.error = "Enter a goal title.".into();
                    return false;
                }
                if let Some(i) = id {
                    mind.goals[*i] = g.clone();
                } else {
                    mind.goals.push(g.clone());
                }
            }
        }
        self.edit = None;
        self.error.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_preserves_locked_rules() {
        let mut mind = Mind::default();
        let first = mind
            .save_rule(None, "Use plain language", "Writing")
            .unwrap();
        mind.rules[first].pinned = true;
        assert!(
            mind.save_rule(Some(first), "Use shorter sentences", "Writing")
                .is_err()
        );
        mind.rules[first].pinned = false;
        let new = mind
            .save_rule(Some(first), "Use shorter sentences", "Writing")
            .unwrap();
        assert_eq!(mind.rules[new].previous, Some(first));
        assert_eq!(mind.rules[first].valid_to, Some(mind.rules[new].valid_from));
        assert!(mind.rules[first].matches(Filter::Past, "plain"));
        assert!(!mind.rules[first].matches(Filter::Active, ""));
        assert!(mind.rules[new].matches(Filter::Active, "shorter"));
    }
    #[test]
    fn brief_rejection_creates_persistent_evidence() {
        let mut mind = Mind::default();
        let mut taste = Taste::default();
        taste.learn(&mut mind, "Release notes");
        let id = taste.selected.unwrap();
        taste.learn(&mut mind, "Release notes");
        let loaded: Mind = serde_json::from_slice(&serde_json::to_vec(&mind).unwrap()).unwrap();
        assert_eq!(loaded.rules.len(), id + 1);
        assert_eq!(loaded.rules[id].evidence, 2);
        assert!(loaded.rules[id].matches(Filter::Active, "release notes"));
    }
}
