//! REA Studio. The bundled Notes example stays in memory.
use crate::{
    design::Palette,
    ui_kit::{card, ghost, inset, pill, primary},
};
use egui::*;
use egui_phosphor::regular as ic;

pub struct SampleTask {
    pub source: String,
    pub text: String,
}
pub enum Action {
    None,
    Close,
    Open(SampleTask),
}
#[derive(Default, PartialEq)]
enum Page {
    #[default]
    Welcome,
    Project,
    Confirm,
    Workspace,
}

#[derive(Default)]
pub struct Studio {
    page: Page,
    target: TargetForm,
    selected: usize,
    filter: Option<Kind>,
    tab: Tab,
    detail: Option<usize>,
    list: bool,
    chat: bool,
    history: Vec<usize>,
    query: String,
    latest: bool,
    focus_chat: bool,
    reveal: bool,
    replace: bool,
    task: String,
}

fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(21.).strong());
}
fn caption(ui: &mut Ui, p: Palette, text: impl Into<String>) {
    ui.label(RichText::new(text).size(13.).color(p.fg_secondary));
}

impl Studio {
    pub fn back(&mut self) -> bool {
        if self.replace {
            self.replace = false;
        } else if matches!(self.page, Page::Confirm | Page::Project) {
            self.page = Page::Welcome;
        } else if self.chat {
            self.close_chat();
        } else if self.list {
            self.list = false;
        } else if self.detail.is_some() {
            self.detail = None;
        } else {
            return false;
        }
        true
    }
    pub fn show(&mut self, ui: &mut Ui, p: Palette, busy: bool) -> Action {
        ui.spacing_mut().item_spacing = vec2(10., 10.);
        ui.spacing_mut().interact_size.y = 28.;
        let mut action = Action::None;
        let workspace = self.page == Page::Workspace;
        let compact_chat = ui.available_width() < 1000.;
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::CPU).size(22.).color(p.accent_text));
            ui.label(RichText::new("REA Studio").strong().size(17.));
            if ui.available_width() > 390. {
                caption(
                    ui,
                    p,
                    if workspace {
                        " /    Notes app     ·     v1 → v2"
                    } else {
                        "Local preview"
                    },
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(ic::X).on_hover_text("Close REA Studio").clicked() {
                    self.replace = false;
                    action = Action::Close;
                }
                if workspace && !self.replace {
                    if ui.add(ghost("Projects", p)).clicked() {
                        self.page = Page::Welcome;
                        self.chat = false;
                        self.list = false;
                        self.detail = None;
                    }

                    let ask = ui.add(ghost(
                        if self.chat {
                            if compact_chat { "Back" } else { "Close chat" }
                        } else {
                            "Ask REA"
                        },
                        p,
                    ));
                    if self.focus_chat {
                        ask.request_focus();
                        self.focus_chat = false;
                    }
                    if ask.clicked() {
                        self.chat = !self.chat;
                        self.list = false;
                    }
                }
            });
        });
        ui.separator();
        if matches!(action, Action::Close) {
            return action;
        }
        if matches!(self.page, Page::Welcome | Page::Project) && !workspace {
            self.start(ui, p);
            return action;
        }
        if !workspace || self.replace {
            let top = ((ui.available_height() - 204.) * 0.43).max(4.);
            ScrollArea::vertical().id_salt("rea-start").show(ui, |ui| {
                ui.add_space(top);
                ui.vertical_centered(|ui| {
                    ui.set_max_width(ui.available_width().min(540.));
                    if self.replace {
                        heading(ui, "Replace the current Arena task?");
                        caption(
                            ui,
                            p,
                            "Replacing it clears the current draft and any comparison results.",
                        );
                        ui.add_space(12.);
                        if ui.add(ghost("Keep current", p)).clicked() {
                            self.replace = false;
                        }
                        if ui.add(primary("Replace", p)).clicked() {
                            self.replace = false;
                            action = self.transfer();
                        }
                    } else {
                        heading(ui, "Notes app   /   v1 and v2");
                        caption(
                            ui,
                            p,
                            "Source: bundled sample recordings and interface snapshots.",
                        );
                        caption(
                            ui,
                            p,
                            "Explore the example in memory. No files or accounts are accessed.",
                        );
                        ui.add_space(12.);
                        if ui.add(primary("Explore sample", p)).clicked() {
                            self.page = Page::Workspace;
                            if !self.target.visited_sample {
                                self.task = "Compare how the two versions save a note.".into();
                                self.select(1);
                                self.target.visited_sample = true;
                            }
                        }
                        if ui.add(ghost("Cancel", p)).clicked() {
                            self.page = Page::Welcome;
                        }
                    }
                });
            });
        } else {
            action = self.workspace(ui, p, busy);
        }
        action
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Observed,
    Inferred,
    Unknown,
}
impl Kind {
    fn style(self, p: Palette) -> (&'static str, Color32) {
        match self {
            Self::Observed => ("Observed", p.status_pass),
            Self::Inferred => ("Inferred", p.status_info),
            Self::Unknown => ("Unknown", p.status_warn),
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Tab {
    #[default]
    Overview,
    Artifacts,
    Diff,
    AgentEnv,
}

struct Record {
    id: &'static str,
    title: &'static str,
    kind: Kind,
    claim: &'static str,
    versions: [Option<&'static str>; 2],
    change: &'static str,
    summary: Option<&'static str>,
    question: &'static str,
}
const RECORDS: [Record; 4] = [
    Record {
        id: "ev_101",
        title: "Edit title",
        kind: Kind::Observed,
        claim: "Typing changes the title in the editor before the note is saved.",
        versions: [
            Some("The editor shows the new title and a Save button."),
            Some("The editor shows the new title and a Save button."),
        ],
        change: "Unchanged",
        summary: None,
        question: "When does the title change?",
    },
    Record {
        id: "ev_102",
        title: "Save note",
        kind: Kind::Observed,
        claim: "Both versions save the new title. Version 2 adds a visible confirmation.",
        versions: [
            Some("Save closes the editor without a message."),
            Some("Save closes the editor and shows “Note saved”."),
        ],
        change: "Changed",
        summary: Some("Added · Save confirmation"),
        question: "What changed after Save?",
    },
    Record {
        id: "ev_103",
        title: "Refresh list",
        kind: Kind::Inferred,
        claim: "The list appears to refresh automatically. The recording shows the new title but does not reveal how it was loaded.",
        versions: [
            Some("The notes list shows the edited title and a manual refresh hint."),
            Some("The edited title appears immediately. The refresh hint is absent."),
        ],
        change: "Removed",
        summary: Some("Removed · Manual refresh hint"),
        question: "Does the list refresh itself?",
    },
    Record {
        id: "ev_104",
        title: "Offline sync",
        kind: Kind::Unknown,
        claim: "Neither recording covers a disconnected device. A sample recorded offline would be needed to check sync.",
        versions: [None, None],
        change: "Unknown",
        summary: None,
        question: "Does offline sync work?",
    },
];

impl Studio {
    fn select(&mut self, i: usize) {
        self.selected = i;
        self.detail = None;
        self.list = false;
        self.reveal = true;
        if self.filter.is_some_and(|k| k != RECORDS[i].kind) {
            self.filter = None;
        }
    }
    fn workspace(&mut self, ui: &mut Ui, p: Palette, busy: bool) -> Action {
        let narrow = ui.available_width() < 760.;
        let overlay_chat = self.chat && ui.available_width() < 1000.;
        let mut action = Action::None;
        if !narrow {
            self.list = false;
        }
        if overlay_chat {
            self.ask(ui, p);
        } else if narrow && self.list {
            if ui.add(ghost("Back", p)).clicked() {
                self.list = false;
            }
            self.evidence(ui, p);
        } else {
            let h = ui.available_height();
            ui.horizontal_top(|ui| {
                if !narrow {
                    ui.allocate_ui_with_layout(vec2(222., h), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(222.);
                        ui.add_space(5.);
                        self.evidence(ui, p);
                    });
                    ui.separator();
                }
                let w = (ui.available_width() - if self.chat { 314. } else { 0. }).max(100.);
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.x = 14.;
                    if narrow && ui.add(ghost("Evidence", p)).clicked() {
                        self.list = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (tab, name) in [
                            (Tab::Overview, "Overview"),
                            (Tab::Artifacts, "Artifacts"),
                            (Tab::Diff, "Diff"),
                            (Tab::AgentEnv, "AgentEnv"),
                        ] {
                            if tab_button(ui, p, name, self.tab == tab).clicked() {
                                self.tab = tab;
                                self.detail = None;
                            }
                        }
                    });
                    ui.add_space(6.);
                    ScrollArea::vertical()
                        .id_salt(("inspector", self.tab as u8, self.selected))
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.tab {
                            Tab::Overview => self.overview(ui, p),
                            Tab::Artifacts => self.artifacts(ui, p),
                            Tab::Diff => self.diff(ui, p),
                            Tab::AgentEnv => action = self.environment(ui, p, busy),
                        });
                });
                if self.chat {
                    ui.allocate_ui_with_layout(vec2(304., h), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(304.);
                        self.ask(ui, p);
                    });
                }
            });
        }
        action
    }
    fn evidence(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Evidence").size(16.).strong());
            let count = RECORDS
                .iter()
                .filter(|r| self.filter.is_none_or(|k| k == r.kind))
                .count();
            caption(ui, p, count.to_string());
        });
        ComboBox::from_id_salt("rea-kind")
            .width(ui.available_width() - 10.)
            .selected_text(self.filter.map_or("All evidence", |k| k.style(p).0))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.filter, None, "All evidence");
                for k in [Kind::Observed, Kind::Inferred, Kind::Unknown] {
                    let n = RECORDS.iter().filter(|r| r.kind == k).count();
                    if ui
                        .selectable_value(
                            &mut self.filter,
                            Some(k),
                            format!("{} ({n})", k.style(p).0),
                        )
                        .clicked()
                        && RECORDS[self.selected].kind != k
                    {
                        if let Some(i) = RECORDS.iter().position(|r| r.kind == k) {
                            self.select(i);
                        }
                    }
                }
            });
        ScrollArea::vertical()
            .id_salt("rea-records")
            .show(ui, |ui| {
                let mut found = false;
                for (i, r) in RECORDS.iter().enumerate() {
                    if self.filter.is_some_and(|k| k != r.kind) {
                        continue;
                    }
                    found = true;
                    let (label, color) = r.kind.style(p);
                    let selected = self.selected == i;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::click());
                    response.widget_info(|| {
                        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, r.title)
                    });
                    let painter = ui.painter();
                    if selected || response.hovered() || response.has_focus() {
                        painter.rect_filled(
                            rect,
                            8,
                            if selected { p.bg_selected } else { p.bg_hover },
                        );
                    }
                    if response.has_focus() {
                        painter.rect_stroke(
                            rect,
                            8,
                            Stroke::new(1_f32, p.border_focus),
                            StrokeKind::Inside,
                        );
                    }
                    let origin = rect.left_top();
                    painter.text(
                        origin + vec2(21., 20.),
                        Align2::CENTER_CENTER,
                        GLYPHS[i],
                        FontId::new(18., FontFamily::Name("icons".into())),
                        if selected {
                            p.accent_text
                        } else {
                            p.fg_secondary
                        },
                    );
                    painter.text(
                        origin + vec2(41., 20.),
                        Align2::LEFT_CENTER,
                        r.title,
                        FontId::proportional(14.5),
                        p.fg_primary,
                    );
                    painter.circle_filled(origin + vec2(44., 43.), 3., color);
                    painter.text(
                        origin + vec2(54., 43.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(12.),
                        p.fg_secondary,
                    );
                    if response.clicked() {
                        self.select(i);
                        self.tab = Tab::Overview;
                    }
                    if i == self.selected && self.reveal {
                        response.scroll_to_me(Some(Align::Center));
                        self.reveal = false;
                    }
                }
                if !found {
                    caption(ui, p, "No matching records.");
                }
                if self.filter.is_some() && ui.add(ghost("Clear filter", p)).clicked() {
                    self.filter = None;
                }
            });
    }
    fn overview(&mut self, ui: &mut Ui, p: Palette) {
        heading(ui, "Save a note");
        caption(ui, p, "Select a step to inspect the sample recording.");
        ui.add_space(3.);
        if let Some(index) = workflow(ui, p, Some(self.selected)) {
            self.select(index);
        }
        ui.add_space(8.);
        let r = &RECORDS[self.selected];
        let (name, color) = r.kind.style(p);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(r.title).size(17.).strong());
            pill(ui, p, name, color);
        });
        ui.label(RichText::new(r.claim).size(14.5).color(p.fg_primary));
        if r.versions[1].is_some() {
            if ui
                .link(format!(
                    "{}   ·   Sample recording   /   Step {}",
                    r.id,
                    self.selected + 1
                ))
                .clicked()
            {
                self.tab = Tab::Artifacts;
                self.detail = Some(1);
            }
        } else {
            caption(ui, p, "Source unavailable for this question.");
        }
    }
    fn artifacts(&mut self, ui: &mut Ui, p: Palette) {
        let r = &RECORDS[self.selected];
        heading(ui, r.title);
        if r.versions.iter().all(Option::is_none) {
            caption(ui, p, "No artifacts recorded for this step.");
        } else {
            caption(
                ui,
                p,
                format!(
                    "{}   /   Sample recording   /   Step {}",
                    r.id,
                    self.selected + 1
                ),
            );
        }
        for (v, entry) in r.versions.iter().enumerate() {
            if let Some(body) = entry {
                ui.separator();
                let open = self.detail == Some(v);
                if ui
                    .add(ghost(
                        &format!("v{}   ·   {}   /   Interface snapshot", v + 1, r.title),
                        p,
                    ))
                    .clicked()
                {
                    self.detail = if open { None } else { Some(v) };
                }
                if open {
                    inset(ui, p, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width().min(320.), 134.),
                            Sense::hover(),
                        );
                        note_window(ui.painter(), p, rect.shrink(4.), self.selected, v, false);
                        ui.label(*body);
                    });
                }
            }
        }
        if ui.link("Back to overview").clicked() {
            self.tab = Tab::Overview;
            self.detail = None;
        }
    }
    fn diff(&mut self, ui: &mut Ui, p: Palette) {
        let r = &RECORDS[self.selected];
        heading(ui, "Version comparison");

        ui.horizontal_wrapped(|ui| {
            ui.heading(r.title);
            pill(ui, p, r.change, p.accent_text);
        });
        if let Some(summary) = r.summary {
            ui.label(summary);
        }
        if r.kind == Kind::Unknown {
            ui.label(r.claim);
            return;
        }
        ui.add_space(8.);
        let n = if ui.available_width() >= 490. { 2 } else { 1 };
        for start in (0..2).step_by(n) {
            ui.columns(n, |cols| {
                for (offset, col) in cols.iter_mut().enumerate() {
                    let v = start + offset;
                    card(col, p, false, |ui| {
                        ui.label(
                            RichText::new(format!("Version {}", v + 1))
                                .size(15.)
                                .strong(),
                        );
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 138.), Sense::hover());
                        note_window(ui.painter(), p, rect.shrink(5.), self.selected, v, false);
                        ui.add_sized(
                            [ui.available_width(), 54.],
                            Label::new(r.versions[v].unwrap_or("Source unavailable"))
                                .wrap()
                                .halign(Align::Min),
                        );
                        if ui
                            .link(format!("View source   ·   {}   /   v{}", r.id, v + 1))
                            .clicked()
                        {
                            self.detail = Some(v);
                            self.tab = Tab::Artifacts;
                        }
                    });
                }
            });
        }
    }
    fn transfer(&self) -> Action {
        Action::Open(SampleTask {
            source: "Notes app · v1 and v2 · Save a note".into(),
            text: self.task.clone(),
        })
    }
    fn environment(&mut self, ui: &mut Ui, p: Palette, busy: bool) -> Action {
        ui.add_space(4.);
        heading(ui, "Compare the save workflow");
        caption(
            ui,
            p,
            "Prepare a task for Arena using the two Notes app versions.",
        );
        ui.add_space(6.);

        let mut open = false;
        let id = ui.make_persistent_id("rea-arena-task");
        let focused = ui.memory(|m| m.has_focus(id));
        Frame::new()
            .fill(p.bg_card)
            .corner_radius(12)
            .stroke(Stroke::new(
                1_f32,
                if focused {
                    p.border_focus
                } else {
                    p.border_default
                },
            ))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let label = ui.label(
                    RichText::new("Task for Arena")
                        .size(13.)
                        .color(p.fg_secondary),
                );
                ScrollArea::vertical()
                    .id_salt("rea-task")
                    .max_height(110.)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut self.task)
                                .id(id)
                                .frame(false)
                                .font(FontId::proportional(16.))
                                .text_color(p.fg_primary)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .hint_text("What should the models compare?"),
                        )
                        .labelled_by(label.id);
                    });
                ui.separator();
                let ready = !self.task.trim().is_empty();
                let hint = if ready {
                    "Review in Arena before running."
                } else {
                    "Enter a task to continue."
                };
                let wide = ui.available_width() > 410.;
                if !wide {
                    caption(ui, p, hint);
                }
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 34.),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        open = ui
                            .add_enabled(
                                ready,
                                primary("Open sample in Lab", p).min_size(vec2(164., 34.)),
                            )
                            .clicked();
                        if wide {
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                caption(ui, p, hint)
                            });
                        }
                    },
                );
            });
        ui.add_space(12.);
        if ui.available_width() >= 610. {
            ui.spacing_mut().item_spacing.x = 32.;
            ui.columns(2, |cols| {
                for col in cols.iter_mut() {
                    col.spacing_mut().item_spacing.x = 10.;
                }
                self.source_list(&mut cols[0], p);
                Self::expected(&mut cols[1], p);
            });
        } else {
            Self::expected(ui, p);
            ui.add_space(6.);
            self.source_list(ui, p);
        }
        if open {
            if busy {
                self.replace = true;
            } else {
                return self.transfer();
            }
        }
        Action::None
    }

    fn source_list(&mut self, ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Supporting evidence").size(15.).strong());
        ui.spacing_mut().item_spacing.y = 3.;
        for (i, r) in RECORDS[..3].iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
            let response = response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("Inspect {} in Overview", r.title));
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, r.title));
            let painter = ui.painter();
            if response.hovered() || response.has_focus() {
                painter.rect_filled(rect, 7, p.bg_selected);
            }
            let y = rect.center().y;
            let icon = FontId::new(16., FontFamily::Name("icons".into()));
            painter.text(
                pos2(rect.left() + 14., y),
                Align2::CENTER_CENTER,
                GLYPHS[i],
                icon.clone(),
                p.fg_secondary,
            );
            painter.text(
                pos2(rect.left() + 34., y),
                Align2::LEFT_CENTER,
                r.title,
                FontId::proportional(14.),
                p.fg_primary,
            );
            painter.text(
                pos2(rect.right() - 32., y),
                Align2::RIGHT_CENTER,
                r.id,
                FontId::monospace(12.),
                p.fg_secondary,
            );
            painter.text(
                pos2(rect.right() - 12., y),
                Align2::CENTER_CENTER,
                ic::ARROW_UP_RIGHT,
                icon,
                p.accent_text,
            );
            if response.clicked() {
                self.select(i);
                self.tab = Tab::Overview;
            }
        }
    }

    fn expected(ui: &mut Ui, p: Palette) {
        ui.label(RichText::new("Expected result").size(15.).strong());
        ui.add_space(1.);
        for text in [
            "Identify the new save confirmation in v2.",
            "Explain what the recording shows and what remains unknown about sync.",
        ] {
            ui.horizontal_top(|ui| {
                ui.label(
                    RichText::new(ic::CHECK_CIRCLE)
                        .size(17.)
                        .color(p.accent_text),
                );
                ui.add(Label::new(RichText::new(text).size(14.).color(p.fg_secondary)).wrap());
            });
        }
    }
    fn close_chat(&mut self) {
        self.chat = false;
        self.focus_chat = true;
    }
    fn ask(&mut self, ui: &mut Ui, p: Palette) {
        let height = ui.available_height();
        Frame::new()
            .fill(p.bg_rail)
            .corner_radius(12)
            .inner_margin(15)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(ic::CHAT_CIRCLE_TEXT)
                            .size(21.)
                            .color(p.accent_text),
                    );
                    ui.label(RichText::new("Ask REA").strong().size(16.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.history.is_empty()
                            && ui
                                .add(
                                    Button::new(
                                        RichText::new("New chat").size(12.).color(p.accent_text),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                        {
                            self.history.clear();
                            self.query.clear();
                        }
                    });
                });
                caption(
                    ui,
                    p,
                    format!("Notes app    /    {}", RECORDS[self.selected].title),
                );
                ui.separator();
                let query = self.query.trim().to_lowercase();
                let mut show = None;
                let mut send = None;
                let mut first = None;
                let mut matches = 0;
                ScrollArea::vertical()
                    .id_salt(("rea-thread", !query.is_empty()))
                    .max_height((height - 185.).max(80.))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if query.is_empty() {
                            if self.history.is_empty() {
                                ui.add_space(4.);
                                ui.label(
                                    RichText::new("Choose a sample question.")
                                        .size(15.)
                                        .strong(),
                                );
                                caption(ui, p, "Each answer links to a step or an open question.");
                                ui.add_space(5.);
                            }
                            for (turn, &i) in self.history.iter().enumerate() {
                                let r = &RECORDS[i];
                                ui.push_id(turn, |ui| {
                                    ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                        Frame::new()
                                            .fill(p.bg_selected)
                                            .corner_radius(10)
                                            .inner_margin(Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(r.question)
                                                        .size(13.5)
                                                        .color(p.fg_primary),
                                                );
                                            });
                                    });
                                    let (label, color) = r.kind.style(p);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(ic::CPU).size(17.).color(p.accent_text),
                                        );
                                        ui.strong("REA");
                                        pill(ui, p, label, color);
                                    });
                                    ui.label(RichText::new(r.claim).size(14.).color(p.fg_primary));
                                    let link = ui.link(format!("Show evidence   ·   {}", r.id));
                                    if link.clicked() {
                                        show = Some(i);
                                    }
                                    if self.latest && turn + 1 == self.history.len() {
                                        link.scroll_to_me(Some(Align::Center));
                                        self.latest = false;
                                    }
                                    ui.add_space(6.);
                                });
                            }
                            if !self.history.is_empty() {
                                ui.separator();
                                caption(ui, p, "Follow up");
                            }
                        } else {
                            caption(ui, p, "Matching questions");
                        }
                        for (i, r) in RECORDS.iter().enumerate() {
                            if query.is_empty() && self.history.last() == Some(&i) {
                                continue;
                            }
                            let words =
                                format!("{} {} {}", r.title, r.question, r.id).to_lowercase();
                            if !query.split_whitespace().all(|part| words.contains(part)) {
                                continue;
                            }
                            matches += 1;
                            first.get_or_insert(i);
                            let response = ui.add_sized(
                                [ui.available_width(), 36.],
                                Button::new(
                                    RichText::new(r.question).size(13.).color(p.fg_primary),
                                )
                                .wrap()
                                .fill(p.bg_card)
                                .stroke(Stroke::NONE)
                                .corner_radius(8),
                            );
                            if response.clicked() {
                                send = Some(i);
                            }
                        }
                        if matches == 0 {
                            ui.label("No sample questions found.");
                            caption(ui, p, "Try “save”, “title” or “sync”.");
                        }
                    });
                ui.separator();
                Frame::new()
                    .fill(p.bg_canvas)
                    .stroke(Stroke::new(1_f32, p.border_default))
                    .corner_radius(9)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(ic::MAGNIFYING_GLASS)
                                    .size(17.)
                                    .color(p.fg_secondary),
                            );
                            let field_width = (ui.available_width()
                                - if self.query.is_empty() { 0. } else { 38. })
                            .max(80.);
                            let input = ui.add(
                                TextEdit::singleline(&mut self.query)
                                    .desired_width(field_width)
                                    .frame(false)
                                    .hint_text("Find a question"),
                            );
                            if input.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                                && matches == 1
                            {
                                send = first;
                            }
                            if !self.query.is_empty()
                                && ui
                                    .small_button(ic::X)
                                    .on_hover_text("Clear search")
                                    .clicked()
                            {
                                self.query.clear();
                            }
                        });
                    });
                if let Some(i) = send {
                    self.history.push(i);
                    self.latest = true;
                    self.query.clear();
                    ui.ctx().request_repaint();
                }
                if let Some(i) = show {
                    self.select(i);
                    self.tab = Tab::Overview;
                    self.close_chat();
                }
            });
    }
}

const GLYPHS: [&str; 4] = [
    ic::PENCIL_SIMPLE,
    ic::FLOPPY_DISK,
    ic::ARROWS_CLOCKWISE,
    ic::CLOUD_SLASH,
];

fn tab_button(ui: &mut Ui, p: Palette, title: &str, on: bool) -> Response {
    let r = ui.add(
        Button::new(RichText::new(title).size(14.).color(if on {
            p.fg_primary
        } else {
            p.fg_secondary
        }))
        .frame(false)
        .min_size(vec2(0., 34.)),
    );
    if on || r.hovered() || r.has_focus() {
        ui.painter().rect_filled(
            Rect::from_min_size(r.rect.left_bottom(), vec2(r.rect.width(), 2.)),
            1,
            if on {
                p.accent_primary
            } else {
                p.border_strong
            },
        );
    }
    r
}

// Draw the same sample state in the walkthrough, source inspector and version diff.
fn note_window(painter: &Painter, p: Palette, r: Rect, step: usize, version: usize, active: bool) {
    let line = if active {
        p.accent_primary
    } else {
        p.border_strong
    };
    painter.rect(
        r,
        9,
        p.bg_card,
        Stroke::new(if active { 1.5_f32 } else { 1. }, line),
        StrokeKind::Inside,
    );
    let o = r.min;
    let width = r.width();
    let border = p.border_default;
    let bar = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        painter.rect_filled(Rect::from_min_size(o + vec2(x, y), vec2(w, h)), 3, color);
    };
    for x in [12., 20., 28.] {
        painter.circle_filled(o + vec2(x, 12.), 2., p.fg_muted);
    }
    bar(1., 23., width - 2., 1., border);
    let font = FontId::proportional(if width < 132. { 11. } else { 12.5 });
    let text = |x, y, t: &str, color| {
        painter.text(o + vec2(x, y), Align2::LEFT_CENTER, t, font.clone(), color);
    };
    if step == 2 {
        for i in 0..3 {
            let y = 33. + i as f32 * 22.;
            if i == 0 {
                bar(7., y - 3., width - 14., 21., p.bg_selected);
                text(13., y + 7., "Trip ideas", p.fg_primary);
            } else {
                bar(
                    13.,
                    y + 4.,
                    width * if i == 1 { 0.58 } else { 0.39 },
                    5.,
                    p.border_strong,
                );
            }
        }
        if version == 0 {
            text(12., r.height() - 13., "Refresh list", p.fg_secondary);
        }
    } else if step == 1 && version == 1 {
        painter.circle_filled(
            r.center() + vec2(0., -5.),
            13.,
            p.status_pass.gamma_multiply(0.16),
        );
        painter.text(
            r.center() + vec2(0., -5.),
            Align2::CENTER_CENTER,
            ic::CHECK,
            FontId::new(18., FontFamily::Name("icons".into())),
            p.status_pass,
        );
        painter.text(
            r.center() + vec2(0., 20.),
            Align2::CENTER_CENTER,
            "Note saved",
            font.clone(),
            p.fg_primary,
        );
    } else if step == 1 {
        text(12., 44., "Trip ideas", p.fg_primary);
        bar(12., 61., width * 0.64, 5., p.border_strong);
        bar(12., 76., width * 0.48, 5., p.border_strong);
    } else {
        text(12., 42., "Trip ideas", p.fg_primary);
        bar(
            if width < 132. { 64. } else { 71. },
            35.,
            1.5,
            14.,
            p.accent_text,
        );
        bar(12., 59., width * 0.70, 5., p.border_strong);
        bar(12., 71., width * 0.44, 5., p.border_strong);
        bar(width - 58., r.height() - 31., 48., 21., p.accent_primary);
        painter.text(
            o + vec2(width - 34., r.height() - 21.),
            Align2::CENTER_CENTER,
            "Save",
            font,
            p.accent_on_primary,
        );
    }
}

fn workflow(ui: &mut Ui, p: Palette, selected: Option<usize>) -> Option<usize> {
    let width = ui.available_width();
    if width < 384. {
        let mut clicked = None;
        ui.horizontal_wrapped(|ui| {
            for (i, r) in RECORDS[..3].iter().enumerate() {
                if ui.selectable_label(selected == Some(i), r.title).clicked() {
                    clicked = Some(i);
                }
            }
        });
        return clicked;
    }
    let height = if selected.is_some() { 224. } else { 184. };
    let (canvas, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 12, p.bg_canvas);
    for x in (10..width as usize).step_by(16) {
        for y in (10..height as usize).step_by(16) {
            painter.circle_filled(canvas.min + vec2(x as f32, y as f32), 0.9, p.border_default);
        }
    }
    let gap = (width * 0.07).min(64.);
    let w = ((width - 2. * gap - 32.) / 3.).min(174.);
    let first = canvas.center().x - w - gap;
    let mut clicked = None;
    for (i, item) in RECORDS.iter().take(3).enumerate() {
        let c = pos2(
            first + i as f32 * (w + gap),
            canvas.center().y - if selected.is_some() { 14. } else { 0. },
        );
        let rect = Rect::from_center_size(c, vec2(w, 120.));
        let mut active = selected.unwrap_or(1) == i;
        if selected.is_some() {
            let target = Rect::from_min_max(rect.min, rect.max + vec2(0., 34.));
            let response = ui
                .interact(target, ui.id().with(("step", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, active, item.title)
            });
            if response.clicked() {
                clicked = Some(i);
            }
            active |= response.hovered() || response.has_focus();
            painter.text(
                rect.center_bottom() + vec2(0., 23.),
                Align2::CENTER_CENTER,
                item.title,
                FontId::proportional(13.),
                if active {
                    p.accent_text
                } else {
                    p.fg_secondary
                },
            );
        }
        if i > 0 {
            let x = rect.left() - gap;
            painter.arrow(
                pos2(x + 5., c.y),
                vec2(gap - 10., 0.),
                Stroke::new(1.4_f32, p.fg_muted),
            );
        }
        note_window(&painter, p, rect, i, 1, active);
    }
    clicked
}

#[derive(Clone, Copy, Default, PartialEq)]
enum TargetType {
    #[default]
    WebApp,
    Website,
    Desktop,
    Folder,
}

impl TargetType {
    fn fields(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::WebApp => (ic::BROWSER, "Web app", "App URL", "http://localhost:3000"),
            Self::Website => (ic::GLOBE, "Website", "Website URL", "https://example.com"),
            Self::Desktop => (
                ic::DESKTOP,
                "Desktop app",
                "Application path",
                "/opt/my-app",
            ),
            Self::Folder => (
                ic::FOLDER_OPEN,
                "Local project",
                "Project folder",
                "~/Projects/my-app",
            ),
        }
    }

    fn validate(self, raw: &str) -> Result<String, &'static str> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("Enter a location to continue.");
        }
        match self {
            Self::Website | Self::WebApp => {
                let error = "Enter a full URL starting with http:// or https://.";
                let url = url::Url::parse(raw).map_err(|_| error)?;
                if !matches!(url.scheme(), "http" | "https")
                    || url.host_str().is_none()
                    || !raw.contains("://")
                {
                    return Err(error);
                }
                if !url.username().is_empty() || url.password().is_some() {
                    return Err("Remove sign-in details from the URL.");
                }
                Ok(url.to_string())
            }
            Self::Desktop | Self::Folder => {
                if !std::path::Path::new(raw).is_absolute() && !raw.starts_with("~/") {
                    return Err("Enter a path starting with / or ~/.");
                }
                Ok(raw.to_owned())
            }
        }
    }
}

#[derive(Default)]
struct TargetForm {
    kind: TargetType,
    locations: [String; 4],
    goal: String,
    error: Option<&'static str>,
    visited_sample: bool,
}

impl Studio {
    fn start(&mut self, ui: &mut Ui, p: Palette) {
        let width = ui.available_width().min(646.);
        let top = ((ui.available_height() - 460.) * 0.38).max(4.);
        ScrollArea::vertical().id_salt(("rea-project",self.page==Page::Project)).show(ui,|ui|{
        ui.add_space(top);
        ui.vertical_centered(|ui|{
            ui.set_max_width(width);
            ui.with_layout(Layout::top_down(Align::Min),|ui|{
                ui.set_width(width);
                let form=&mut self.target;
                if self.page==Page::Project{
                    let (_,name,field,_)=form.kind.fields();
                    heading(ui,"Project overview");
                    caption(ui,p,format!("{name}   ·   Session only"));
                    ui.add_space(8.);
                    card(ui,p,false,|ui|{
                        caption(ui,p,field);
                        ui.add(Label::new(&form.locations[form.kind as usize]).wrap());
                        if !form.goal.trim().is_empty(){
                            ui.separator();
                            caption(ui,p,"Review goal");
                            ui.add(Label::new(form.goal.trim()).wrap());
                        }
                    });
                    ui.add_space(8.);
                    ui.strong("No evidence yet");
                    caption(ui,p,"This preview keeps your project details in memory. Live analysis is unavailable.");
                    ui.horizontal_wrapped(|ui|{
                        if ui.add(ghost("Edit project",p)).clicked(){self.page=Page::Welcome;}
                        if ui.add(ghost("Open sample",p)).clicked(){self.page=Page::Confirm;}
                    });
                    return;
                }
                ui.label(RichText::new("Start a project").size(25.).strong().color(p.fg_primary));
                caption(ui,p,"Choose what you want to explore in REA Studio.");
                ui.add_space(8.);
                let cols=if width>=560.{4}else if width>=295.{2}else{1};
                for row in [TargetType::WebApp,TargetType::Website,TargetType::Desktop,TargetType::Folder].chunks(cols){
                    ui.columns(cols,|columns|{
                        for (col,&kind) in columns.iter_mut().zip(row){
                            let (icon,name,_,_)=kind.fields();
                            let on=kind==form.kind;
                            let (rect,response)=col.allocate_exact_size(vec2(col.available_width(),76.),Sense::click());
                            let response=response.on_hover_cursor(CursorIcon::PointingHand);
                            response.widget_info(||WidgetInfo::selected(WidgetType::SelectableLabel,true,on,name));
                            let painter=col.painter();
                            painter.rect(rect,10,if on{p.bg_selected}else if response.hovered(){p.bg_hover}else{p.bg_card},Stroke::new(1_f32,if on||response.has_focus(){p.border_focus}else{p.border_default}),StrokeKind::Inside);
                            painter.text(rect.center()-vec2(0.,12.),Align2::CENTER_CENTER,icon,FontId::new(23.,FontFamily::Name("icons".into())),if on{p.accent_text}else{p.fg_secondary});
                            painter.text(rect.center()+vec2(0.,15.),Align2::CENTER_CENTER,name,FontId::proportional(13.5),p.fg_primary);
                            if response.clicked(){form.kind=kind;form.error=None;}
                        }
                    });
                }
                ui.add_space(8.);
                let (_,_,label,hint)=form.kind.fields();
                let location=&mut form.locations[form.kind as usize];
                let field=ui.strong(label);
                let edit=ui.add(TextEdit::singleline(location).id_salt(("location",form.kind as usize)).hint_text(hint).margin(Margin::symmetric(12,10)).desired_width(f32::INFINITY)).labelled_by(field.id);
                if edit.changed(){form.error=None;}
                if let Some(error)=form.error {ui.colored_label(p.status_danger,error);}
                let goal=ui.strong("Review goal  ·  Optional");
                let note=ui.add(TextEdit::singleline(&mut form.goal).hint_text("e.g. Understand how a draft is saved").margin(Margin::symmetric(12,10)).desired_width(f32::INFINITY)).labelled_by(goal.id);
                ui.add_space(2.);
                let mut submit=(edit.lost_focus()||note.lost_focus())&&ui.input(|i|i.key_pressed(Key::Enter));
                ui.horizontal_wrapped(|ui|{
                    submit |= ui.add_sized([146.,36.],primary("Create project",p)).clicked();
                    caption(ui,p,"Session only. No websites or files are opened.");
                });
                if submit {
                    match form.kind.validate(location){
                        Ok(value)=>{*location=value;form.error=None;self.page=Page::Project;}
                        Err(error)=>{form.error=Some(error);edit.request_focus();}
                    }
                }
                ui.add_space(4.);
                ui.separator();
                ui.horizontal_wrapped(|ui|{
                    ui.label(RichText::new(ic::NOTEBOOK).size(18.).color(p.fg_secondary));
                    caption(ui,p,"Explore a working example with the Notes app.");
                    if ui.link("Open sample").clicked(){self.page=Page::Confirm;}
                });
            });
        });
    });
    }
}
