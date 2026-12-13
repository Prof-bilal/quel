//! Local Org Board. Lease and receipt previews never run tools.
use crate::{design::Palette, mascot::Renderer, state::*};
use egui::*;
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
enum Stage {
    Backlog,
    Ready,
    Active,
    Review,
    Done,
}
use Stage::*;
const STAGES: [Stage; 5] = [Backlog, Ready, Active, Review, Done];
impl Stage {
    fn label(self) -> &'static str {
        match self {
            Backlog => "Backlog",
            Ready => "Ready",
            Active => "In Progress",
            Review => "In Review",
            Done => "Done",
        }
    }
    fn color(self, p: Palette) -> Color32 {
        match self {
            Backlog => p.fg_muted,
            Ready => p.accent_text,
            Active => p.status_warn,
            Review => {
                if p.is_dark {
                    Color32::from_rgb(191, 166, 252)
                } else {
                    Color32::from_rgb(126, 80, 195)
                }
            }
            Done => p.status_pass,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
struct Contract {
    objective: String,
    acceptance_criteria: String,
    artifacts: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Ticket {
    id: u64,
    title: String,
    owner: u64,
    stage: Stage,
    contract_json: Contract,
    expires: u64,
}
impl Ticket {
    pub fn thread_key(&self) -> String {
        format!("ticket:#{}", self.id)
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn from_channel(state: &mut State, title: &str, source: &str) -> String {
        let mut t = Self::new(state.tickets.iter().map(|t| t.id).max().unwrap_or(0) + 1);
        t.title = title.into();
        t.contract_json.objective = format!("Requested in {source}");
        let key = t.thread_key();
        state.tickets.push(t);
        key
    }

    fn new(id: u64) -> Self {
        Self {
            id,
            title: String::new(),
            owner: 0,
            stage: Backlog,
            contract_json: Default::default(),
            expires: 0,
        }
    }
    fn lease(&self, now: u64) -> String {
        let left = self.expires.saturating_sub(now);
        if left == 0 {
            "Lease expired".into()
        } else {
            format!("{}  {}:{:02} left", ic::CLOCK, left / 60, left % 60)
        }
    }
}
pub fn samples() -> Vec<Ticket> {
    [
        (
            "Scope the next release",
            1,
            Backlog,
            "Pick the next three improvements.",
            "List owners and success measures.",
        ),
        (
            "Collect onboarding feedback",
            2,
            Backlog,
            "Find common setup problems.",
            "Summarize the top three issues.",
        ),
        (
            "Review keyboard shortcuts",
            3,
            Ready,
            "Check the desktop shortcuts.",
            "Verify navigation without a mouse.",
        ),
        (
            "Test the signup form",
            3,
            Active,
            "Check validation and error states.",
            "Cover invalid emails and repeated submissions.",
        ),
        (
            "Compare launch channels",
            2,
            Review,
            "Select a channel for the public demo.",
            "Compare reach, cost and setup time.",
        ),
        (
            "Draft the weekly brief",
            1,
            Done,
            "Share progress with the team.",
            "Include risks and next steps.",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, owner, stage, objective, criteria))| Ticket {
        id: 101 + i as u64,
        title: title.into(),
        owner,
        stage,
        expires: 0,
        contract_json: Contract {
            objective: objective.into(),
            acceptance_criteria: criteria.into(),
            artifacts: String::new(),
        },
    })
    .collect()
}

pub fn unassign(state: &mut State, agent: u64) {
    for t in state.tickets.iter_mut().filter(|t| t.owner == agent) {
        t.owner = 0;
        if t.stage == Active {
            t.stage = Ready;
            t.expires = 0;
        }
    }
}

fn commit(state: &mut State, mut t: Ticket, now: u64) -> Result<(), &'static str> {
    t.title = t.title.trim().into();
    if t.title.is_empty() {
        return Err("Give this ticket a title.");
    }
    if t.owner != 0 && !state.agents.iter().any(|a| a.id == t.owner) {
        t.owner = 0;
    }
    if t.stage == Active {
        if t.owner == 0 {
            return Err("Choose an agent before starting this ticket.");
        }
        if state
            .tickets
            .iter()
            .any(|x| x.id != t.id && x.stage == Active && x.expires > now)
        {
            return Err(
                "Another ticket is in progress. Move it to review or wait for its lease to expire.",
            );
        }
        for x in &mut state.tickets {
            if x.id != t.id && x.stage == Active {
                x.stage = Ready;
                x.expires = 0;
            }
        }
        let keep = state
            .tickets
            .iter()
            .any(|x| x.id == t.id && x.stage == Active && x.owner == t.owner && x.expires > now);
        if !keep {
            t.expires = now + 300;
        }
    } else {
        t.expires = 0;
    }
    if let Some(old) = state.tickets.iter_mut().find(|x| x.id == t.id) {
        *old = t;
    } else {
        state.tickets.push(t);
    }
    Ok(())
}

#[derive(Default)]
pub struct Board {
    draft: Option<Ticket>,
    roster: bool,
    agent: Option<Agent>,
    error: String,
}
#[derive(Default)]
pub struct Outcome {
    pub changed: bool,
    pub close: bool,
}
struct Drag(u64);

impl Board {
    pub fn back(&mut self) -> bool {
        self.error.clear();
        self.draft.take().is_some()
            || self.agent.take().is_some()
            || std::mem::take(&mut self.roster)
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        renderer: &Renderer,
        p: Palette,
        overlay: bool,
    ) -> Outcome {
        let mut out = Outcome::default();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        for t in &mut state.tickets {
            if t.stage == Active && t.expires == 0 {
                t.expires = now + 300;
                out.changed = true;
            }
            if t.stage == Active && t.expires > now {
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
        }
        let width = ui.available_width();
        ui.spacing_mut().item_spacing = vec2(8., 9.);
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::KANBAN).size(24.).color(p.accent_text));
            ui.heading("Org Board");
            if width > 540. {
                ui.label(
                    RichText::new(format!(
                        "{} tickets   /   Local preview",
                        state.tickets.len()
                    ))
                    .size(12.)
                    .color(p.fg_secondary),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if overlay && ui.button(ic::X).on_hover_text("Close board").clicked() {
                    out.close = true;
                }
                if width >= 440. {
                    self.actions(ui, state, p);
                }
            });
        });
        if width < 440. {
            ui.horizontal_wrapped(|ui| self.actions(ui, state, p));
        }
        ui.separator();
        if !self.error.is_empty() {
            ui.colored_label(p.status_danger, &self.error);
        }
        let drawer = self.roster || self.draft.is_some();
        let split = drawer && width >= 780.;
        let height = if overlay {
            ui.available_height()
        } else {
            (ui.clip_rect().bottom() - ui.cursor().top() - 24.).clamp(340., 900.)
        };
        ui.horizontal_top(|ui| {
            if !drawer || split {
                let w = if split { width - 370. } else { width };
                ui.allocate_ui_with_layout(vec2(w, height), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ScrollArea::both()
                        .id_salt("lanes")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let lane = ((w - 44.) / 5.).floor().max(166.);
                            ui.horizontal_top(|ui| {
                                let mut next = None;
                                for stage in STAGES {
                                    let col = ui
                                        .allocate_ui_with_layout(
                                            vec2(lane, height - 21.),
                                            Layout::top_down(Align::Min),
                                            |ui| self.lane(ui, state, renderer, p, stage, now),
                                        )
                                        .inner;
                                    if col.dnd_hover_payload::<Drag>().is_some() {
                                        ui.painter().rect_stroke(
                                            col.rect,
                                            12,
                                            Stroke::new(1.5_f32, p.accent_primary),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if let Some(id) = col.dnd_release_payload::<Drag>() {
                                        if let Some(t) = state
                                            .tickets
                                            .iter()
                                            .find(|t| t.id == id.0 && t.stage != stage)
                                        {
                                            next = Some(Ticket { stage, ..t.clone() });
                                        }
                                    }
                                }
                                if let Some(t) = next {
                                    self.save(state, t, now, &mut out);
                                }
                            });
                        });
                });
            }
            if drawer {
                ui.allocate_ui_with_layout(
                    vec2(if split { 362. } else { width }, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt((
                                "details",
                                self.draft.as_ref().map(|t| t.id),
                                self.agent.is_some(),
                            ))
                            .show(ui, |ui| {
                                Frame::new()
                                    .fill(p.bg_card)
                                    .corner_radius(12)
                                    .inner_margin(14)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if self.roster {
                                            self.team(ui, state, renderer, p, &mut out);
                                        } else if self.draft.is_some() {
                                            self.details(ui, state, renderer, p, now, &mut out);
                                        }
                                    });
                            });
                    },
                );
            }
        });
        out
    }
    fn lane(
        &mut self,
        ui: &mut Ui,
        state: &State,
        renderer: &Renderer,
        p: Palette,
        stage: Stage,
        now: u64,
    ) -> Response {
        let lane = ui.available_width();
        let height = ui.available_height();
        Frame::new()
            .fill(p.bg_canvas)
            .corner_radius(12)
            .inner_margin(7)
            .show(ui, |ui| {
                ui.set_width(lane - 14.);
                ui.set_min_height((height - 14.).max(150.));
                let tickets = state.tickets.iter().filter(|t| t.stage == stage);
                let n = tickets.clone().count();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(9.), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., stage.color(p));
                    ui.label(RichText::new(stage.label()).size(13.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let count = if stage == Active {
                            format!("{n}/1")
                        } else {
                            n.to_string()
                        };
                        ui.label(RichText::new(count).size(12.).color(stage.color(p)))
                            .on_hover_text(if stage == Active {
                                "One active ticket · 5 minute lease"
                            } else {
                                "Tickets"
                            });
                    });
                });
                for t in tickets {
                    let response = card(
                        ui,
                        t,
                        state,
                        renderer,
                        p,
                        now,
                        self.draft.as_ref().is_some_and(|d| d.id == t.id),
                    );
                    if response.clicked() {
                        self.open(t.clone());
                    }
                }
                if n == 0 {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.);
                        ui.weak("Drop a ticket");
                    });
                }
            })
            .response
    }
    fn actions(&mut self, ui: &mut Ui, state: &State, p: Palette) {
        if ui
            .add(
                Button::new(
                    RichText::new(format!("{}  New ticket", ic::PLUS)).color(p.accent_on_primary),
                )
                .fill(p.accent_primary)
                .min_size(vec2(104., 30.)),
            )
            .clicked()
        {
            self.open(Ticket::new(
                state.tickets.iter().map(|t| t.id).max().unwrap_or(0) + 1,
            ));
        }
        if ui
            .selectable_label(
                self.roster,
                format!("{}  Agents  {}", ic::USERS, state.agents.len()),
            )
            .clicked()
        {
            *self = Self {
                roster: !self.roster,
                ..Default::default()
            };
        }
    }
    fn open(&mut self, t: Ticket) {
        *self = Self {
            draft: Some(t),
            ..Default::default()
        };
    }
    fn save(&mut self, state: &mut State, t: Ticket, now: u64, out: &mut Outcome) {
        match commit(state, t, now) {
            Ok(()) => {
                out.changed = true;
                *self = Self::default();
            }
            Err(e) => self.error = e.into(),
        }
    }
    fn details(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        renderer: &Renderer,
        p: Palette,
        now: u64,
        out: &mut Outcome,
    ) {
        let t = self.draft.as_mut().unwrap();
        let old = state.tickets.iter().find(|x| x.id == t.id);
        ui.spacing_mut().item_spacing = vec2(10., 7.);
        let cancel = ui
            .horizontal(|ui| {
                ui.label(RichText::new(ic::TICKET).size(21.).color(p.accent_text));
                ui.label(
                    RichText::new(if old.is_some() {
                        format!("Edit ticket  ·  Q-{}", t.id)
                    } else {
                        "New ticket".into()
                    })
                    .strong()
                    .size(17.),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.button(ic::X).on_hover_text("Cancel").clicked()
                })
                .inner
            })
            .inner;
        if cancel {
            self.back();
            return;
        }
        ui.add_space(3.);
        ui.visuals_mut().extreme_bg_color = p.bg_panel;
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(8);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1_f32, p.border_default);
        let label = |ui: &mut Ui, text: &str| {
            ui.label(RichText::new(text).size(12.5).color(p.fg_secondary));
        };
        let hint = |text: &str| RichText::new(text).size(13.).color(p.fg_muted);
        label(ui, "Title");
        ui.add(
            TextEdit::singleline(&mut t.title)
                .margin(Margin::symmetric(11, 10))
                .hint_text(hint("What needs to be done?"))
                .char_limit(120)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(3.);
        let status = |ui: &mut Ui, t: &mut Ticket| {
            label(ui, "Status");
            let button = choice(ui, p, renderer, Choice::Status(t.stage), true, false);
            Popup::menu(&button).width(button.rect.width()).show(|ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for stage in STAGES {
                    if choice(
                        ui,
                        p,
                        renderer,
                        Choice::Status(stage),
                        false,
                        t.stage == stage,
                    )
                    .clicked()
                    {
                        t.stage = stage;
                        ui.close();
                    }
                }
            });
        };
        let owner = |ui: &mut Ui, t: &mut Ticket| {
            label(ui, "Assigned to");
            let agent = state.agents.iter().find(|a| a.id == t.owner);
            let button = choice(ui, p, renderer, Choice::Owner(agent), true, false);
            Popup::menu(&button).width(button.rect.width()).show(|ui| {
                ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    for a in std::iter::once(None).chain(state.agents.iter().map(Some)) {
                        let id = a.map_or(0, |a| a.id);
                        if choice(ui, p, renderer, Choice::Owner(a), false, t.owner == id).clicked()
                        {
                            t.owner = id;
                            ui.close();
                        }
                    }
                });
            });
        };
        if ui.available_width() >= 310. {
            ui.columns(2, |cols| {
                status(&mut cols[0], t);
                owner(&mut cols[1], t);
            });
        } else {
            status(ui, t);
            owner(ui, t);
        }
        if let Some(x) = old.filter(|x| x.stage == Active && t.stage == Active) {
            ui.colored_label(p.status_warn, x.lease(now))
                .on_hover_text("Save an expired ticket in progress to renew its lease.");
        }
        for (name, value, placeholder, rows) in [
            (
                "Objective",
                &mut t.contract_json.objective,
                "Describe the intended outcome",
                3,
            ),
            (
                "Acceptance criteria",
                &mut t.contract_json.acceptance_criteria,
                "How will you know it’s done?",
                3,
            ),
            (
                "Artifact links  ·  Optional",
                &mut t.contract_json.artifacts,
                "Paste one URL per line",
                2,
            ),
        ] {
            ui.add_space(3.);
            label(ui, name);
            ui.add(
                TextEdit::multiline(value)
                    .margin(Margin::symmetric(11, 9))
                    .desired_rows(rows)
                    .desired_width(f32::INFINITY)
                    .hint_text(hint(placeholder)),
            );
        }
        let context = state.taste.vault.preview(&format!(
            "{} {} {}",
            t.title, t.contract_json.objective, t.contract_json.acceptance_criteria
        ));
        if !context.is_empty() {
            ui.collapsing("Stack & Docs · Task preview", |ui| {
                ui.label(context);
            });
        }
        for url in t
            .contract_json
            .artifacts
            .lines()
            .map(str::trim)
            .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        {
            ui.horizontal(|ui| {
                ui.hyperlink_to("Open artifact", url);
                ui.add(Label::new(url).truncate());
            });
        }
        ui.add_space(4.);
        let save = ui
            .add_enabled_ui(!t.title.trim().is_empty(), |ui| {
                ui.add_sized(
                    [ui.available_width(), 38.],
                    Button::new(
                        RichText::new(if old.is_some() {
                            "Save changes"
                        } else {
                            "Create ticket"
                        })
                        .color(p.accent_on_primary),
                    )
                    .fill(p.accent_primary)
                    .corner_radius(9),
                )
            })
            .inner
            .on_disabled_hover_text("Enter a title to continue")
            .clicked();
        if let Some(x) = old.filter(|x| matches!(x.stage, Review | Done)) {
            ui.separator();
            ui.strong("Execution receipt");
            ui.weak("Simulated run");
            let tokens = 800 + x.title.chars().count() * 32;
            ui.label(format!(
                "{tokens} tokens   ·   ${:.3}   ·   64 MiB peak RAM",
                tokens as f32 * 0.00001
            ));
            ui.monospace(format!("quel/q-{}", x.id));
        }
        if save {
            let ticket = t.clone();
            self.save(state, ticket, now, out);
        }
    }
    fn team(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        renderer: &Renderer,
        p: Palette,
        out: &mut Outcome,
    ) {
        if header(
            ui,
            if self.agent.is_some() {
                "Create agent"
            } else {
                "Agent roster"
            }
            .into(),
        ) {
            self.back();
            return;
        }
        if let Some(a) = &mut self.agent {
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(100.), Sense::hover());
                renderer.draw_thumbnail(ui, r, a.look);
            });
            ui.add(
                TextEdit::singleline(&mut a.name)
                    .hint_text("Agent name")
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                TextEdit::singleline(&mut a.role)
                    .hint_text("Role")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal_wrapped(|ui| {
                for rgb in COLORS {
                    let (r, b) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
                    ui.painter().circle_filled(
                        r.center(),
                        8.,
                        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                    );
                    if rgb == a.look.color {
                        ui.painter().circle_stroke(
                            r.center(),
                            10.,
                            Stroke::new(1_f32, p.fg_primary),
                        );
                    }
                    if b.clicked() {
                        a.look.color = rgb;
                    }
                }
            });
            for (name, field, options) in [
                ("Shape", &mut a.look.shape, &SHAPES[..]),
                ("Headwear", &mut a.look.hat, &HATS[..]),
                ("Eyewear", &mut a.look.eyes, &EYES[..]),
                ("Prop", &mut a.look.prop, &PROPS[..]),
                ("Expression", &mut a.look.mood, &MOODS[..]),
            ] {
                ui.weak(name);
                ui.horizontal_wrapped(|ui| {
                    for (i, label) in options.iter().enumerate() {
                        ui.selectable_value(field, i, *label);
                    }
                });
            }
            if ui.button("Create agent").clicked() {
                match a.validate(&state.agents) {
                    Ok(()) => {
                        state.agents.push(self.agent.take().unwrap());
                        state.next += 1;
                        self.error.clear();
                        out.changed = true;
                    }
                    Err(e) => self.error = e.into(),
                }
            }
        } else {
            for a in &state.agents {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(44.), Sense::hover());
                    renderer.draw_thumbnail(ui, r, a.look);
                    ui.vertical(|ui| {
                        ui.strong(&a.name);
                        let n = state
                            .tickets
                            .iter()
                            .filter(|t| t.owner == a.id && t.stage != Done)
                            .count();
                        ui.weak(format!(
                            "{}   ·   {} open",
                            if a.role.is_empty() {
                                MODELS[a.model]
                            } else {
                                &a.role
                            },
                            n
                        ));
                    });
                });
                ui.separator();
            }
            if ui.button(format!("{}  Create agent", ic::PLUS)).clicked() {
                self.agent = Some(Agent {
                    model: state.default_model,
                    ..Agent::new(state.next)
                });
            }
        }
    }
}
enum Choice<'a> {
    Status(Stage),
    Owner(Option<&'a Agent>),
}
fn choice(
    ui: &mut Ui,
    p: Palette,
    renderer: &Renderer,
    item: Choice<'_>,
    trigger: bool,
    selected: bool,
) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if trigger { 36. } else { 32. }),
        Sense::click(),
    );
    let painter = ui.painter();
    let fill = if response.hovered() {
        p.bg_hover
    } else if selected {
        p.bg_selected
    } else if trigger {
        p.bg_panel
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if trigger {
        Stroke::new(
            1_f32,
            if response.has_focus() {
                p.border_focus
            } else {
                p.border_default
            },
        )
    } else {
        Stroke::NONE
    };
    painter.rect(r, 8, fill, stroke, StrokeKind::Inside);
    let origin = r.left_center();
    let (text, start) = match item {
        Choice::Status(stage) => {
            painter.circle_filled(origin + vec2(14., 0.), 4., stage.color(p));
            (stage.label(), 25.)
        }
        Choice::Owner(Some(a)) => {
            renderer.draw_thumbnail(
                ui,
                Rect::from_center_size(origin + vec2(17., 0.), Vec2::splat(25.)),
                a.look,
            );
            (a.name.as_str(), 34.)
        }
        Choice::Owner(None) => {
            painter.text(
                origin + vec2(16., 0.),
                Align2::CENTER_CENTER,
                ic::USER_CIRCLE,
                FontId::proportional(17.),
                p.fg_secondary,
            );
            ("Unassigned", 30.)
        }
    };
    if trigger || selected {
        painter.text(
            r.right_center() - vec2(14., 0.),
            Align2::CENTER_CENTER,
            if trigger { ic::CARET_DOWN } else { ic::CHECK },
            FontId::proportional(14.),
            if trigger {
                p.fg_secondary
            } else {
                p.accent_text
            },
        );
    }
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        FontId::proportional(13.),
        p.fg_primary,
        (r.width() - start - 25.).max(1.),
    );
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    let clipped = galley.elided;
    painter.galley(
        origin + vec2(start, -galley.size().y / 2.),
        galley,
        p.fg_primary,
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if clipped {
        response.on_hover_text(text)
    } else {
        response
    }
}
fn header(ui: &mut Ui, title: String) -> bool {
    ui.horizontal(|ui| {
        ui.strong(title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.button(ic::X).on_hover_text("Cancel").clicked()
        })
        .inner
    })
    .inner
}
fn card(
    ui: &mut Ui,
    t: &Ticket,
    state: &State,
    renderer: &Renderer,
    p: Palette,
    now: u64,
    selected: bool,
) -> Response {
    let active = t.stage == Active;
    let (r, b) = ui.allocate_exact_size(
        vec2(ui.available_width(), if active { 134. } else { 108. }),
        Sense::click_and_drag(),
    );
    b.dnd_set_drag_payload(Drag(t.id));
    let painter = ui.painter();
    painter.rect(
        r,
        9,
        if b.hovered() { p.bg_hover } else { p.bg_card },
        Stroke::new(
            1_f32,
            if selected {
                p.accent_primary
            } else {
                p.border_default
            },
        ),
        StrokeKind::Inside,
    );
    let inner = r.shrink(10.);
    painter.text(
        inner.left_top(),
        Align2::LEFT_TOP,
        format!("Q-{}", t.id),
        FontId::monospace(11.),
        p.fg_secondary,
    );
    let mut job = egui::text::LayoutJob::simple(
        t.title.clone(),
        FontId::proportional(14.),
        p.fg_primary,
        inner.width(),
    );
    job.wrap.max_rows = 2;
    painter.galley(
        inner.left_top() + vec2(0., 20.),
        painter.layout_job(job),
        p.fg_primary,
    );
    let base = inner.left_bottom() - vec2(0., if active { 36. } else { 10. });
    if let Some(a) = state.agents.iter().find(|a| a.id == t.owner) {
        renderer.draw_thumbnail(
            ui,
            Rect::from_center_size(base + vec2(12., 0.), Vec2::splat(26.)),
            a.look,
        );
        let mut job = egui::text::LayoutJob::simple(
            a.name.clone(),
            FontId::proportional(12.),
            p.fg_secondary,
            inner.width() - 30.,
        );
        job.wrap.max_rows = 1;
        painter.galley(
            base + vec2(30., -7.),
            painter.layout_job(job),
            p.fg_secondary,
        );
    } else {
        painter.text(
            base,
            Align2::LEFT_CENTER,
            "Unassigned",
            FontId::proportional(12.),
            p.fg_muted,
        );
    }
    if active {
        painter.text(
            inner.left_bottom(),
            Align2::LEFT_BOTTOM,
            t.lease(now),
            FontId::proportional(12.),
            p.status_warn,
        );
    }
    if b.dragged()
        && let Some(pos) = ui.ctx().pointer_interact_pos()
    {
        let layer = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, b.id));
        let tag = Rect::from_center_size(pos - vec2(0., 20.), vec2(88., 30.));
        layer.rect_filled(tag, 8, p.accent_primary);
        layer.text(
            tag.center(),
            Align2::CENTER_CENTER,
            format!("Q-{}", t.id),
            FontId::monospace(13.),
            p.accent_on_primary,
        );
    }
    b.on_hover_cursor(CursorIcon::Grab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_lease_until_expiry() {
        let mut s = State::default();
        let current = s.tickets[3].clone();
        commit(&mut s, current, 100).unwrap();
        assert_eq!(s.tickets[3].expires, 400);
        let next = Ticket {
            stage: Active,
            ..s.tickets[2].clone()
        };
        assert!(commit(&mut s, next.clone(), 399).is_err());
        assert_eq!(s.tickets[2].stage, Ready);
        commit(&mut s, next, 400).unwrap();
        assert_eq!(s.tickets[3].stage, Ready);
        assert_eq!(s.tickets[2].expires, 700);
        unassign(&mut s, 3);
        assert_eq!(s.tickets[2].stage, Ready);
        assert_eq!(s.tickets[2].owner, 0);
        assert_eq!(s.tickets[2].expires, 0);
    }

    #[test]
    fn ticket_contract_survives_reload() {
        let mut s = State::default();
        let mut t = Ticket::new(107);
        assert!(commit(&mut s, t.clone(), 1).is_err());
        t.title = "  Demo  ".into();
        t.contract_json.objective = "Check the UI".into();
        t.stage = Active;
        assert!(commit(&mut s, t.clone(), 1).is_err());
        t.stage = Ready;
        commit(&mut s, t, 1).unwrap();
        let data = serde_json::to_vec(&s).unwrap();
        let loaded: State = serde_json::from_slice(&data).unwrap();
        assert_eq!(loaded.tickets.len(), 7);
        assert_eq!(loaded.tickets[6].title, "Demo");
        assert_eq!(loaded.tickets[6].contract_json.objective, "Check the UI");
    }
}
