use crate::{design, mascot::Renderer, state::*};
use egui::*;
use rand::Rng;
use std::{collections::VecDeque, time::Duration};

const AMBER: Color32 = design::Palette::GRAPHITE_DARK.accent_primary;
const DIM: Color32 = design::Palette::GRAPHITE_DARK.fg_secondary;
const LINE: Color32 = design::Palette::GRAPHITE_DARK.border_default;
const BOARD: usize = 11; // 8–10 are mascot shortcuts.
const CHANNELS: usize = 12;
const TASTE: usize = 13;
const RAIL: [usize; 11] = [0, 1, 2, 3, 4, 5, BOARD, CHANNELS, TASTE, 6, 7];
const NAMES: [&str; 8] = [
    "Team chat",
    "Agent bar",
    "Plugins",
    "Skills",
    "Providers and quota",
    "Social Hub",
    "Settings",
    "About",
];
mod about;
mod activity;
mod chat;
mod editor;
mod login;
mod mentions;
mod model_picker;
mod onboarding;
mod plugins;
mod providers;
mod quick_chat;
mod radial;
mod settings;
mod skills;
mod social;
macro_rules! masks {($($name:literal),*)=>{[$(include_bytes!(concat!("../assets/",$name,".mask"))),*]}}
pub struct App {
    pub quit: bool,
    pub hidden: bool,
    overlay: bool,
    pub regions: Vec<Rect>,
    pub switch_mode: Option<UiMode>,
    state: State,
    palette: design::Palette,
    theme_watcher: design::ThemeWatcher,
    last_activity: f64,
    renderer: Renderer,
    demo: Option<usize>,
    icons: Vec<TextureHandle>,
    panel: Option<usize>,
    selected: u64,
    hovered_agent: Option<u64>,
    quick: Option<quick_chat::Chat>,
    editor: Option<Agent>,
    appearance: bool,
    delete: bool,
    angle: f32,
    error: String,
    queue: VecDeque<Reply>,
    results: Vec<activity::ResultRow>,
    due: f64,
    backend: Box<dyn Backend>,
    saved: Vec<u8>,
    next_save: f64,
    complete: Option<(u64, f64)>,
    cursor: usize,
    social: social::Hub,
    board: crate::board::Board,
    channels: crate::channels::Channels,
    setup: Option<onboarding::Setup>,
    login: Option<login::Login>,
    preferences: settings::Preferences,
    taste: crate::taste::Taste,
    provider_dialog: bool,
    provider_models: Option<usize>,
    provider_setup: Option<usize>,
    draft: Endpoint,
    scan_results: Option<Vec<String>>,
    connection: Option<plugins::Setup>,
    model_picker: model_picker::Picker,
    create_skill: bool,
    skill_draft: CustomSkill,
    skill_error: String,
}
fn card(ui: &Ui, r: Rect, radius: u8, palette: design::Palette, low_mode: bool) {
    let p = ui.painter();
    if !low_mode {
        p.rect_filled(
            r.translate(vec2(0., 5.)).expand(3.),
            radius,
            Color32::from_black_alpha(48),
        );
    }
    p.rect(
        r,
        radius,
        palette.bg_panel,
        Stroke::new(1_f32, palette.border_default),
        StrokeKind::Inside,
    );
}
fn scan_local_runtimes() -> Vec<String> {
    let mut found = Vec::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for binary in [
        "claude",
        "codex",
        "gemini",
        "ollama",
        "llama-server",
        "llama-cli",
        "omniroute",
    ] {
        if std::env::split_paths(&path).any(|dir| dir.join(binary).is_file()) {
            found.push(format!("{binary} executable"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        for (folder, label) in [
            (".ollama/models", "Ollama model store"),
            (".cache/huggingface/hub", "Hugging Face model cache"),
            (".lmstudio/models", "LM Studio models"),
        ] {
            if home.join(folder).is_dir() {
                found.push(label.to_string());
            }
        }
    }
    found
}
fn primary(ui: &mut Ui, title: &str) -> Response {
    let p = design::Palette::GRAPHITE_DARK;
    ui.add_sized(
        [ui.available_width(), 36.],
        Button::new(RichText::new(title).strong().color(p.accent_on_primary))
            .fill(p.accent_primary)
            .corner_radius(5),
    )
}
fn shade(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
fn bounded(pos: [f32; 2], size: Vec2) -> Pos2 {
    pos2(
        (pos[0] * size.x).clamp(60., (size.x - 60.).max(60.)),
        (pos[1] * size.y).clamp(55., (size.y - 82.).max(55.)),
    )
}
fn child(ui: &mut Ui, id: &str, r: Rect) -> Ui {
    let mut sub = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    sub.set_clip_rect(r);
    sub
}
impl App {
    pub fn new(ctx: &Context, gl: &glow::Context) -> Self {
        Self::init(
            ctx,
            Renderer::new(gl),
            std::env::args().any(|s| s == "--benchmark"),
            UiMode::Alive,
        )
    }
    pub fn new_software(ctx: &Context) -> Self {
        Self::init(
            ctx,
            Renderer::software(),
            std::env::args().any(|s| s == "--benchmark"),
            UiMode::Low,
        )
    }
    pub(crate) fn set_overlay(&mut self, overlay: bool) {
        self.overlay = overlay;
    }
    pub fn prepare_handoff(&mut self, next: UiMode) {
        self.state.mode = next;
        self.persist();
        HandoffState {
            panel: self.panel,
            selected: self.selected,
            hidden: self.hidden,
        }
        .save();
    }
    pub fn apply_mode_inline(&mut self, ctx: &Context, next: UiMode) {
        self.state.mode = next;
        if next == UiMode::Low {
            self.renderer = Renderer::software();
        }
        design::apply_style(ctx, self.palette, self.state.mode, self.state.reduced);
        self.persist();
    }
    fn init(ctx: &Context, renderer: Renderer, demo: bool, active_mode: UiMode) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "JetBrains Mono".into(),
            FontData::from_static(include_bytes!("../assets/JetBrainsMono.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "JetBrains Mono".into());
        fonts.font_data.insert(
            "Inter".into(),
            FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf")).into(),
        );
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        fonts
            .families
            .insert(FontFamily::Name("icons".into()), vec!["phosphor".into()]);
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "Inter".into());
        ctx.set_fonts(fonts);
        ctx.set_zoom_factor(1.);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut state = if demo || cfg!(test) {
            State::default()
        } else {
            State::load()
        };
        state.mode = active_mode;
        let theme_watcher = design::ThemeWatcher::default();
        let palette = theme_watcher.resolve(state.theme);
        design::apply_style(ctx, palette, state.mode, state.reduced);
        let icons = masks!(
            "chat",
            "agents",
            "plugins",
            "skills",
            "providers",
            "social",
            "settings",
            "about",
            "ollama",
            "claude",
            "codex",
            "gemini"
        )
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            ctx.load_texture(
                format!("quel-icon-{i}"),
                ColorImage::new(
                    [64, 64],
                    m.iter().copied().map(Color32::from_white_alpha).collect(),
                ),
                TextureOptions::LINEAR,
            )
        })
        .collect();
        let handoff = if std::env::args().any(|a| a == "--restore-handoff") {
            HandoffState::take()
        } else {
            None
        };
        let mut app = Self {
            quit: false,
            hidden: handoff.as_ref().is_some_and(|h| h.hidden),
            overlay: false,
            regions: vec![],
            switch_mode: None,
            state,
            palette,
            theme_watcher,
            last_activity: 0.0,
            renderer,
            demo: demo.then_some(usize::MAX),
            icons,
            panel: handoff
                .as_ref()
                .map_or(Some(0), |h| h.panel.filter(|id| *id <= TASTE)),
            selected: handoff.as_ref().map_or(0, |h| h.selected),
            hovered_agent: None,
            quick: None,
            editor: None,
            appearance: false,
            delete: false,
            angle: 0.,
            error: String::new(),
            queue: VecDeque::new(),
            results: Vec::new(),
            due: 0.,
            backend: Box::new(Mock),
            saved: vec![],
            next_save: 0.,
            complete: None,
            cursor: 0,
            social: Default::default(),
            board: Default::default(),
            channels: Default::default(),
            setup: None,
            login: None,
            preferences: Default::default(),
            taste: Default::default(),
            provider_dialog: false,
            provider_models: None,
            provider_setup: None,
            draft: Default::default(),
            scan_results: None,
            connection: None,
            model_picker: Default::default(),
            create_skill: false,
            skill_draft: CustomSkill {
                id: 0,
                name: String::new(),
                description: String::new(),
                instructions: String::new(),
            },
            skill_error: String::new(),
        };
        app.preferences = settings::Preferences {
            home: app.state.home.unwrap_or_default(),
            mode: app.state.mode,
            model: app.state.default_model,
        };
        if app.state.login.is_none() && app.demo.is_none() && !cfg!(test) {
            app.login = Some(login::Login::default());
        }
        if !app.state.chats.contains_key(&0) {
            app.replay(0.);
        }
        app
    }
    // Exercise the same UI and shaders without accessing user data.
    fn benchmark_stage(&mut self, phase: usize) {
        self.demo = Some(phase);
        self.editor = None;
        self.panel = None;
        self.queue.clear();
        self.results.clear();
        self.complete = None;
        self.state.show = phase != 0;
        let Some(&label) = [
            "Rail",
            "Idle 3",
            "Team chat",
            "Agent bar",
            "Creator",
            "Idle 6",
            "Idle 10",
            "Hidden",
        ]
        .get(phase) else {
            self.quit = true;
            return;
        };
        match phase {
            2 => {
                self.panel = Some(0);
                self.replay(10.);
            }
            3 => self.panel = Some(1),
            4 => {
                self.panel = Some(1);
                self.edit(Agent {
                    name: "Nova".into(),
                    role: "Analyst".into(),
                    look: Look {
                        eyes: 1,
                        hat: 1,
                        color: COLORS[2],
                        ..Default::default()
                    },
                    ..Agent::new(4)
                });
            }
            5 | 6 => {
                while self.state.next <= if phase == 5 { 6 } else { 10 } {
                    let id = self.state.next;
                    self.state.agents.push(Agent {
                        name: format!("Agent {id}"),
                        look: preset(id as usize % 4),
                        ..Agent::new(id)
                    });
                    self.state.next += 1;
                }
            }
            7 => self.hidden = true,
            _ => {}
        }
        println!("{label}");
    }
    fn replay(&mut self, t: f64) {
        self.queue.retain(|q| q.chat != 0);
        self.results.retain(|r| r.chat != 0);
        let team = self.state.chats.entry(0).or_default();
        team.messages.clear();
        team.push(0, "Can we open the waitlist on Friday?", "");
        team.push(
            1,
            format!(
                "@{} check the launch plan. @{} test the signup form.",
                self.state.agents[1].name, self.state.agents[2].name
            ),
            "",
        );
        for (from, status, text) in [
            (
                2,
                "Researching",
                "Email beta users first so we can catch issues before the public demo.",
            ),
            (
                3,
                "Testing",
                "Fixed a blank email bug. All 12 signup tests now pass.",
            ),
            (
                1,
                "Reviewing",
                "Ready for Friday. Beta invites at 9 AM, public demo at noon.",
            ),
        ] {
            self.queue.push_back(Reply {
                context: String::new(),
                chat: 0,
                from,
                body: text.into(),
                settings: None,
                status,
            });
        }
        self.due = t + 1.8;
    }
    fn open(&mut self, id: u64) {
        self.panel = Some(0);
        self.selected = id;
        self.cursor = 0;
        let a = self.state.agents.iter().find(|a| a.id == id).unwrap();
        let thread = self.state.chats.entry(id).or_default();
        if thread.messages.is_empty() {
            thread.push(
                id,
                format!("Hi, I’m {}. {} What should we work on?", a.name, a.prompt),
                "",
            );
        }
    }
    fn edit(&mut self, a: Agent) {
        self.angle = 0.;
        self.appearance = false;
        self.error.clear();
        self.editor = Some(a);
        self.delete = false;
    }
    fn persist(&mut self) {
        if self.demo.is_some() || cfg!(test) {
            return;
        }
        let bytes = serde_json::to_vec(&self.state).unwrap();
        if self.saved != bytes {
            match self.state.save() {
                Ok(()) => self.saved = bytes,
                Err(e) => self.error = format!("Could not save: {e}"),
            }
        }
    }
    pub fn ui(&mut self, ctx: &Context) {
        self.regions.clear();
        let t = ctx.input(|i| i.time);
        if let Some(stage) = self.demo {
            let phase = t as usize / 5;
            if phase != stage {
                self.benchmark_stage(phase);
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if t >= self.next_save {
            self.persist();
            self.next_save = t + 0.8;
        }
        if self.hidden {
            self.persist();
            return;
        }
        if t >= self.due
            && let Some(q) = self.queue.pop_front()
        {
            self.record_result(&q, t);
            self.state.chats.entry(q.chat).or_default().push(
                q.from,
                q.body,
                match q.settings {
                    Some((model, effort)) => format!(
                        "{} · {} · {} · {effort:?} effort · Demo",
                        q.status, PROVIDERS[MODEL_PROVIDER[model]], MODELS[model]
                    ),
                    None => format!("{} · simulated local task", q.status),
                } + if q.context.is_empty() { "" } else { "\n\n" }
                    + &q.context,
            );
            self.complete = (q.status != "Error").then_some((q.from, t + 1.25));
            self.due = t + 1.15;
        }
        self.results
            .retain(|r| r.until > t || self.queue.iter().any(|q| q.chat == r.chat));
        if let Some(delay) = self
            .results
            .iter()
            .map(|r| r.until - t)
            .filter(|d| *d > 0.)
            .min_by(f64::total_cmp)
        {
            ctx.request_repaint_after(Duration::from_secs_f64(delay));
        }
        if self.theme_watcher.poll_changed() {
            self.palette = self.theme_watcher.resolve(self.state.theme);
            design::apply_style(ctx, self.palette, self.state.mode, self.state.reduced);
        }
        let has_interactive_event = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| !matches!(e, Event::PointerGone | Event::WindowFocused(false)))
        });
        if has_interactive_event {
            self.last_activity = t;
        }
        if self.login.is_some() {
            self.login_screen(ctx);
            return;
        }
        if self.setup.is_some() {
            self.setup_screen(ctx);
            return;
        }
        if !self.create_skill
            && ctx.input(|i| i.key_pressed(Key::Escape))
            && !Popup::is_any_open(ctx)
        {
            self.quick = None;
            if self.editor.take().is_none()
                && !(self.panel == Some(BOARD) && self.board.back())
                && !(self.panel == Some(CHANNELS) && self.channels.cancel_create())
                && !(self.panel == Some(TASTE) && self.taste.back())
            {
                self.panel = None;
            }
            self.error.clear();
        }
        let low_mode = self.state.mode == UiMode::Low || self.state.reduced;
        let active = !self.queue.is_empty() || self.complete.is_some_and(|(_, until)| t < until);
        let idle_sleeping = !active && (t - self.last_activity) > 3.0;
        let animate = self.state.show
            && !low_mode
            && !idle_sleeping
            && self.state.agents.iter().any(|a| a.visible);
        if active {
            ctx.request_repaint_after(Duration::from_millis(if low_mode { 250 } else { 16 }));
        } else if !low_mode && !idle_sleeping && (animate || self.editor.is_some()) {
            ctx.request_repaint_after(Duration::from_millis(if self.editor.is_some() {
                33
            } else {
                50
            }));
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let screen = ui.max_rect();
            let h = (screen.height() - 32.).clamp(250., 700.);
            let wide = self
                .panel
                .filter(|id| matches!(*id, 5 | BOARD | CHANNELS | TASTE) && self.editor.is_none());
            let w = (screen.width() - 106.).clamp(
                220.,
                match wide {
                    Some(BOARD | CHANNELS | TASTE) => 1110.,
                    Some(5) => 782.,
                    _ if self.panel == Some(6) && self.editor.is_none() => 676.,
                    _ => 355.,
                },
            );
            let h = if wide == Some(5) {
                h.min(484.)
            } else if self.panel == Some(6) && self.editor.is_none() {
                h.min(552.)
            } else if self.panel == Some(7) && self.editor.is_none() {
                h.min(604.)
            } else {
                h
            };
            let progress = if low_mode {
                1.
            } else {
                ctx.animate_bool_with_time(Id::new("panel-in"), self.panel.is_some(), 0.13)
            };
            let rect = Rect::from_min_size(pos2(88., 16. + 10. * (1. - progress)), vec2(w, h));
            let rail = Rect::from_min_size(
                pos2(16., 16.),
                vec2(60., (screen.height() - 32.).clamp(250., 575.)),
            );
            let editing = self.editor.is_some();
            let over = ui.input(|i| {
                i.pointer.hover_pos().is_some_and(|p| {
                    rail.contains(p) || ((self.panel.is_some() || editing) && rect.contains(p))
                })
            });
            let hovered = if self.state.show {
                self.mascots(ui, t, over || editing)
            } else {
                None
            };
            self.regions.push(rail);
            card(ui, rail, 10, self.palette, low_mode);
            let step = (rail.height() - 25.) / RAIL.len() as f32;
            for (slot, i) in RAIL.into_iter().enumerate() {
                let name = match i {
                    BOARD => "Org Board",
                    CHANNELS => "Channels",
                    TASTE => "Mind & Taste",
                    _ => NAMES[i],
                };
                let center = pos2(
                    rail.center().x,
                    rail.top()
                        + 8.
                        + step * (slot as f32 + 0.5)
                        + if slot >= RAIL.len() - 2 { 9. } else { 0. },
                );
                let radius = (step / 2. - 3.).min(21.);
                let r = Rect::from_center_size(center, Vec2::splat(radius * 2.));
                let btn = ui.interact(r, Id::new(("rail", i)), Sense::click());
                let on = self.panel == Some(i) && !editing || editing && i == 1;
                ui.painter().circle(
                    center,
                    radius,
                    if on {
                        AMBER
                    } else {
                        Color32::from_white_alpha(if btn.hovered() { 35 } else { 12 })
                    },
                    Stroke::new(1_f32, LINE),
                );
                if matches!(i, BOARD | CHANNELS | TASTE) {
                    ui.painter().text(
                        center,
                        Align2::CENTER_CENTER,
                        if i == TASTE {
                            egui_phosphor::regular::BRAIN
                        } else if i == BOARD {
                            egui_phosphor::regular::KANBAN
                        } else {
                            egui_phosphor::regular::HASH
                        },
                        FontId::new(22., FontFamily::Name("icons".into())),
                        if on {
                            self.palette.accent_on_primary
                        } else {
                            self.palette.fg_primary
                        },
                    );
                } else {
                    ui.painter().image(
                        self.icons[i].id(),
                        Rect::from_center_size(center, Vec2::splat(20.)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        if on {
                            self.palette.accent_on_primary
                        } else {
                            self.palette.fg_primary
                        },
                    );
                }
                if btn.clicked() && !editing {
                    self.panel = if on && !(i == 0 && self.selected != 0) {
                        None
                    } else {
                        Some(i)
                    };
                    if i == 0 {
                        self.selected = 0;
                    }
                    self.error.clear();
                }
                btn.on_hover_text(name);
            }
            if let Some(panel) = self.panel {
                if self
                    .panel
                    .filter(|id| matches!(*id, 5 | BOARD | CHANNELS | TASTE) && !editing)
                    != wide
                {
                    ctx.request_repaint();
                    return;
                }
                self.regions.push(rect);
                card(
                    ui,
                    rect,
                    if matches!(panel, 0 | 2 | 3 | 5 | 6 | 7 | BOARD | CHANNELS | TASTE) || editing
                    {
                        18
                    } else {
                        10
                    },
                    self.palette,
                    low_mode,
                );
                let mut inner = child(ui, "panel", rect.shrink(15.));
                let ui = &mut inner;
                let direct = panel == 0 && self.selected != 0 && !editing;
                let mut edit = false;
                if wide == Some(TASTE) {
                    if !self.error.is_empty() {
                        ui.colored_label(self.palette.status_danger, &self.error);
                    }
                    let result = self
                        .taste
                        .show(ui, &mut self.state.taste, self.palette, true);
                    if result.changed {
                        self.persist();
                    }
                    if result.close {
                        self.panel = None;
                    }
                } else if wide == Some(CHANNELS) {
                    if !self.error.is_empty() {
                        ui.colored_label(self.palette.status_danger, &self.error);
                    }
                    let result =
                        self.channels
                            .show(ui, &mut self.state, &self.renderer, self.palette, true);
                    if result.changed {
                        self.persist();
                    }
                    if result.close {
                        self.panel = None;
                    }
                } else if wide == Some(BOARD) {
                    if !self.error.is_empty() {
                        ui.colored_label(self.palette.status_danger, &self.error);
                    }
                    let outcome =
                        self.board
                            .show(ui, &mut self.state, &self.renderer, self.palette, true);
                    if outcome.changed {
                        self.persist();
                    }
                    if outcome.close {
                        self.panel = None;
                    }
                } else if wide == Some(5) {
                    self.social_dashboard(ui);
                } else if direct {
                    edit = self.chat_header(ui);
                } else {
                    let title = if editing {
                        if self.editor.as_ref().unwrap().id == self.state.next {
                            "New agent"
                        } else {
                            "Edit agent"
                        }
                    } else {
                        match panel {
                            radial::GRAPH => "Knowledge graph",
                            radial::MODEL => "Model",
                            radial::SKILL => "Skills",
                            _ => NAMES[panel],
                        }
                    };
                    let title = title.to_string();
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            ui.set_max_width((ui.available_width() - 115.).max(80.));
                            ui.add(Label::new(RichText::new(title).size(18.).strong()).truncate());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("×").clicked() {
                                if editing {
                                    self.editor = None;
                                } else {
                                    self.panel = None;
                                }
                                self.error.clear();
                            }
                            if !editing && panel == 0 && ui.button("Replay").clicked() {
                                self.replay(t);
                            }
                        });
                    });
                }
                if wide.is_some() {
                    return;
                }
                if edit {
                    self.edit(
                        self.state
                            .agents
                            .iter()
                            .find(|a| a.id == self.selected)
                            .unwrap()
                            .clone(),
                    );
                }
                if !self.error.is_empty() {
                    ui.colored_label(AMBER, &self.error);
                }
                if self.editor.is_some() {
                    self.creator(ui, t);
                } else if panel == 0 {
                    self.chat(ui, t);
                } else if panel == 1 {
                    self.roster(ui);
                } else {
                    ScrollArea::vertical()
                        .id_salt(panel)
                        .show(ui, |ui| self.other(ui, panel));
                }
            }
            if self.panel != Some(2) || self.editor.is_some() {
                self.connection = None;
            }
            if self.panel.is_some() || self.editor.is_some() || !self.state.show || self.hidden {
                self.quick = None;
            }
            if self.quick.is_some() {
                self.quick_chat(ui, t);
            } else if self.state.show && self.editor.is_none() && !self.hidden {
                self.radial_menu(ui, hovered, rail, self.panel.map(|_| rect));
            } else {
                self.hovered_agent = None;
            }
        });
        self.provider_modal(ctx);
        if self.create_skill {
            self.skill_modal(ctx);
        }
        if ctx.input(|i| i.pointer.any_released()) {
            self.persist();
        }
        if has_interactive_event {
            ctx.request_repaint();
        }
    }
    fn mascots(&mut self, ui: &mut Ui, t: f64, blocked: bool) -> Option<u64> {
        let size = ui.max_rect().size();
        let mut open = None;
        let mut edit = None;
        let mut hovered = None;
        let mut dragging = false;
        for a in &mut self.state.agents {
            if !a.visible {
                continue;
            }
            let center = bounded(a.pos, size);
            let r = Rect::from_center_size(center, Vec2::splat(96.));
            let hit = r;
            // Narrow the input mask at the crown, hands and feet.
            for (top, bottom, half) in [
                (-46., -28., 23.),
                (-28., -9., 36.),
                (-9., 21., 44.),
                (21., 43., 32.),
            ] {
                self.regions.push(Rect::from_min_max(
                    center + vec2(-half, top),
                    center + vec2(half, bottom),
                ));
            }
            let resp = ui.interact(
                hit,
                Id::new(("ghost", a.id)),
                if blocked {
                    Sense::hover()
                } else {
                    Sense::click_and_drag()
                },
            );
            if resp.hovered() {
                hovered = Some(a.id);
            }
            if resp.dragged() {
                dragging = true;
                let next = bounded(
                    [
                        (center.x + resp.drag_delta().x) / size.x,
                        (center.y + resp.drag_delta().y) / size.y,
                    ],
                    size,
                );
                a.pos = [next.x / size.x, next.y / size.y];
            }
            if resp.clicked() {
                open = Some(a.id);
            }
            if resp.secondary_clicked() {
                edit = Some(a.clone());
            }
            let busy = self.queue.front().filter(|q| q.from == a.id);
            let done = self.complete.is_some_and(|(id, end)| id == a.id && end > t);
            let waiting = self.queue.iter().any(|q| q.from == a.id) && busy.is_none();
            let time = if self.state.reduced {
                0.
            } else {
                t as f32 + a.id as f32
            };
            let yaw = if resp.hovered() && !blocked {
                ui.input(|i| {
                    i.pointer
                        .hover_pos()
                        .map_or(0., |p| (center.x - p.x) * 0.012)
                })
            } else {
                0.14 * (time * 0.74).sin()
            };
            let r = if done && !self.state.reduced {
                r.translate(vec2(0., -6. * (time * 8.).sin().abs()))
            } else {
                r
            };
            self.renderer.draw(
                ui,
                r.expand(if resp.hovered() && !blocked { 4. } else { 0. }),
                if busy.is_some_and(|q| q.status == "Error") {
                    Look {
                        mood: 2,
                        color: [255, 116, 112],
                        ..a.look
                    }
                } else if waiting {
                    Look { mood: 1, ..a.look }
                } else {
                    a.look
                },
                if resp.dragged() { yaw + 0.25 } else { yaw },
                time,
                busy.is_some() || done,
            );
            let text = if let Some(q) = busy {
                format!("{} · {}", a.name, q.status)
            } else if waiting {
                format!("{} · Waiting", a.name)
            } else if done {
                format!("{} · Done", a.name)
            } else {
                a.name.clone()
            };
            let selected = self.panel == Some(0) && self.selected == a.id;
            let galley = ui.painter().layout_no_wrap(
                text,
                FontId::proportional(12.),
                if selected || done {
                    AMBER
                } else {
                    Color32::WHITE
                },
            );
            let mut label =
                Rect::from_center_size(center + vec2(0., 57.), galley.size() + vec2(20., 10.));
            label = label.translate(vec2(
                (-label.left()).max(0.) - (label.right() - size.x).max(0.),
                0.,
            ));
            self.regions.push(label);
            if !blocked {
                let name = ui.interact(label, Id::new(("label", a.id)), Sense::click());
                if name.hovered() {
                    hovered = Some(a.id);
                }
                if name.clicked() {
                    open = Some(a.id);
                }
                if name.secondary_clicked() {
                    edit = Some(a.clone());
                }
            }
            ui.painter().rect(
                label,
                15,
                Color32::from_black_alpha(199),
                Stroke::new(1_f32, if selected { AMBER } else { LINE }),
                StrokeKind::Inside,
            );
            ui.painter()
                .galley(label.min + vec2(10., 5.), galley, Color32::WHITE);
        }
        if dragging || open.is_some() || edit.is_some() {
            self.hovered_agent = None;
            hovered = None;
        }
        if let Some(id) = open {
            self.open(id);
        }
        if let Some(a) = edit {
            self.panel = Some(1);
            self.edit(a);
        }
        hovered.filter(|_| !blocked)
    }
    fn roster(&mut self, ui: &mut Ui) {
        ui.colored_label(DIM, "Your desktop team");
        let mut open = None;
        let mut edit = None;
        ScrollArea::vertical()
            .id_salt("agents")
            .max_height(ui.available_height() - 48.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for a in &mut self.state.agents {
                    ui.push_id(a.id, |ui| {
                        ui.horizontal(|ui| {
                            let (r, b) = ui.allocate_exact_size(Vec2::splat(51.), Sense::click());
                            self.renderer.draw_thumbnail(ui, r, a.look);
                            let busy = self.queue.front().filter(|q| q.from == a.id);
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 122.).max(60.));
                                if ui
                                    .add(
                                        Label::new(RichText::new(&a.name).strong().size(15.))
                                            .truncate()
                                            .sense(Sense::click()),
                                    )
                                    .clicked()
                                    || b.clicked()
                                {
                                    open = Some(a.id);
                                }
                                ui.add(
                                    Label::new(
                                        RichText::new(if a.role.is_empty() {
                                            MODELS[a.model]
                                        } else {
                                            &a.role
                                        })
                                        .color(DIM),
                                    )
                                    .truncate(),
                                );
                                ui.small(format!(
                                    "{} · {}",
                                    MODELS[a.model],
                                    busy.map_or("Idle", |q| q.status)
                                ));
                            });
                            if ui.button("Edit").clicked() {
                                edit = Some(a.clone());
                            }
                            if ui.button(if a.visible { "Hide" } else { "Show" }).clicked() {
                                a.visible = !a.visible;
                                if a.visible {
                                    self.state.show = true;
                                }
                            }
                        });
                        ui.separator();
                    });
                }
            });
        if primary(ui, "+  New agent").clicked() {
            self.edit(Agent {
                model: self.state.default_model,
                ..Agent::new(self.state.next)
            });
        }
        if let Some(a) = edit {
            self.edit(a);
        }
        if let Some(id) = open {
            self.open(id);
        }
    }
    fn creator(&mut self, ui: &mut Ui, t: f64) {
        let mut a = self.editor.take().unwrap();
        let fresh = a.id == self.state.next;
        self.editor_fields(ui, &mut a, t);
        let p = self.palette;
        ui.spacing_mut().interact_size.y = 40.;
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(11);
        if self.delete {
            let mut remove = false;
            ui.horizontal(|ui| {
                if ui.button("Keep agent").clicked() {
                    self.delete = false;
                }
                remove = ui
                    .add_sized(
                        [ui.available_width(), 40.],
                        Button::new(RichText::new("Delete agent and chat").color(p.status_danger))
                            .corner_radius(11),
                    )
                    .clicked();
            });
            if remove {
                self.state.agents.retain(|b| b.id != a.id);
                crate::board::unassign(&mut self.state, a.id);
                self.state.chats.remove(&a.id);
                self.queue.retain(|q| q.from != a.id && q.chat != a.id);
                self.results.retain(|r| r.from != a.id && r.chat != a.id);
                self.selected = 0;
                self.panel = Some(1);
                self.persist();
                return;
            }
        } else {
            let (mut cancel, mut save) = (false, false);
            ui.horizontal(|ui| {
                cancel = ui
                    .add_sized(
                        [ui.available_width().min(92.), 40.],
                        Button::new("Cancel").corner_radius(11),
                    )
                    .clicked();
                let text = if fresh {
                    "Create agent"
                } else {
                    "Save changes"
                };
                save = ui
                    .add_sized(
                        [ui.available_width(), 40.],
                        Button::new(RichText::new(text).strong().color(p.accent_on_primary))
                            .fill(p.accent_primary)
                            .stroke(Stroke::NONE)
                            .corner_radius(11),
                    )
                    .clicked();
            });
            if cancel {
                self.error.clear();
                return;
            }
            if save {
                match a.validate(&self.state.agents) {
                    Ok(()) => {
                        let id = a.id;
                        if fresh {
                            let size = ui.ctx().screen_rect().size();
                            let mut best = 0.;
                            for i in 0..100 {
                                let p = position(id + i);
                                let d = self
                                    .state
                                    .agents
                                    .iter()
                                    .filter(|b| b.visible)
                                    .map(|b| bounded(b.pos, size).distance(bounded(p, size)))
                                    .fold(f32::INFINITY, f32::min);
                                if d > best && bounded(p, size).x > 460. {
                                    best = d;
                                    a.pos = p;
                                }
                                if best > 150. {
                                    break;
                                }
                            }
                            self.state.agents.push(a);
                            self.state.next += 1;
                            self.state.show = true;
                        } else {
                            *self.state.agents.iter_mut().find(|b| b.id == id).unwrap() = a;
                        }
                        self.error.clear();
                        self.open(id);
                        self.persist();
                        return;
                    }
                    Err(e) => {
                        self.appearance = false;
                        self.error = e.into();
                    }
                }
            }
        }
        self.editor = Some(a);
    }
    fn send_draft(&mut self, channel: u64, t: f64) {
        let thread = self.state.chats.entry(channel).or_default();
        let text = std::mem::take(&mut thread.draft);
        thread.push(0, &text, "");
        if self.queue.is_empty() {
            self.due = t + 0.85;
        }
        let context = self.state.taste.vault.attach(&text);
        let mut replies =
            self.backend
                .send_with_context(&self.state.agents, channel, &text, &context);
        let model = self
            .state
            .agents
            .iter()
            .find(|a| a.id == channel)
            .map(|a| a.model)
            .or(thread.team_model)
            .unwrap_or(self.state.default_model);
        for reply in &mut replies {
            reply.settings = Some((model, thread.effort));
            if let Some(skill) = self
                .state
                .agents
                .iter()
                .find(|a| a.id == reply.from)
                .and_then(|a| skills::custom(a, &self.state.skills))
            {
                reply.status = "Working";
                reply.body = format!("{} · Demo\n{}", skill.name, skill.description);
            }
        }
        if !self.queue.iter().any(|q| q.chat == channel) {
            self.results.retain(|r| r.chat != channel);
        }
        if text.split_whitespace().any(|word| word == "/error") {
            for q in &mut replies {
                q.status = "Error";
                q.body = "The demo provider is offline. Send a new message to retry.".into();
            }
        }
        self.queue.extend(replies);
    }
    fn other(&mut self, ui: &mut Ui, panel: usize) {
        match panel {
            radial::GRAPH | radial::MODEL | radial::SKILL => self.agent_options(ui, panel),
            2 => self.plugins(ui),
            3 => self.skills_ui(ui),
            4 => self.providers(ui),

            6 => self.settings_panel(ui),
            _ => self.about_panel(ui),
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.persist();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Harness {
        ctx: Context,
        app: App,
        time: f64,
    }
    impl Harness {
        fn locate(&mut self, label: &str) -> Pos2 {
            self.time += 0.03;
            let output = self.ctx.run(
                RawInput {
                    time: Some(self.time),
                    ..Default::default()
                },
                |ctx| self.app.ui(ctx),
            );
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text().contains(label) => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    let texts = output
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            Shape::Text(t) => Some(t.galley.text().to_owned()),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    panic!("Missing {label}; texts={texts:?}")
                })
        }
        fn new() -> Self {
            let ctx = Context::default();
            let mut app = App::init(&ctx, Renderer::headless(), false, UiMode::Low);
            app.panel = Some(0);
            let mut h = Self { ctx, app, time: 0. };
            h.frame(vec![]);
            h.frame(vec![]);
            h
        }
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.03;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1536., 799.))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let _ = self.ctx.run(input, |ctx| self.app.ui(ctx));
        }
        fn rail(&mut self, id: usize) {
            let pos = self
                .ctx
                .read_response(Id::new(("rail", id)))
                .unwrap()
                .rect
                .center();
            self.click(pos.x, pos.y);
        }
        fn click(&mut self, x: f32, y: f32) {
            let pos = pos2(x, y);
            self.frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            self.frame(vec![]);
        }
    }
    #[test]
    fn board_drag_and_edit() {
        let mut h = Harness::new();
        h.rail(BOARD);
        let start = h.locate("Q-101");
        let end = h.locate("Ready") + vec2(0., 200.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![Event::PointerMoved(start), button(start, true)]);
        h.frame(vec![Event::PointerMoved(start + vec2(16., 0.))]);
        h.frame(vec![Event::PointerMoved(end)]);
        h.frame(vec![button(end, false)]);
        let moved = h.locate("Q-101");
        assert!(moved.x > start.x + 100., "{start:?} {end:?} {moved:?}");
        h.click(moved.x, moved.y);
        let save = h.locate("Save changes");
        assert!(save.x > 820. && save.x < 1198.);
        h.click(save.x, save.y);
        let new = h.locate("New ticket");
        h.click(new.x, new.y);
        h.app.state.show = false;
        for id in 4..=10 {
            h.app.state.agents.push(Agent {
                name: format!("Team member {id}"),
                ..Agent::new(id)
            });
        }
        let create = h.locate("Create ticket");
        assert!(create.y < 686., "Action below drawer at {create:?}");
        let owner = h.locate("Unassigned");
        let status = h.locate("Status");
        assert!(owner.x > status.x + 120.);
        h.click(owner.x, owner.y);
        let agent = h.locate("Team member 4");
        h.click(agent.x, agent.y);
        let selected = h.locate("Team member 4");
        assert!(
            (selected.y - owner.y).abs() < 2.,
            "{agent:?} {selected:?} {owner:?} {create:?}"
        );
    }
    #[test]
    fn channel_creation() {
        let mut h = Harness::new();
        h.rail(CHANNELS);
        let new = h.locate("New channel");
        h.click(new.x, new.y);
        h.frame(vec![Event::Text("Design Reviews".into())]);
        let create = h.locate("Create channel");
        assert!(create.x > 430. && create.x < 880. && create.y > h.locate("Channel name").y + 100.);
        h.click(create.x, create.y);
        let item = h.locate("design-reviews");
        assert!(item.x < 330.);
        h.locate("Start the conversation");
        let saved = serde_json::to_vec(&h.app.state).unwrap();
        h.app.state = serde_json::from_slice(&saved).unwrap();
        h.click(new.x, new.y);
        h.frame(vec![Event::Text("Design Reviews".into())]);
        h.locate("already in use");
    }
    #[test]
    fn channel_suggestions() {
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut h = Harness::new();
        h.app.state.agents[2].role.clear();
        h.rail(CHANNELS);
        let input = h.locate("Message or @mention");
        h.click(input.x, input.y);
        h.frame(vec![Event::Text("/".into())]);
        h.frame(vec![]);
        let ticket = h.locate("/ticket");
        let control = h.locate("/override");
        assert!(
            ticket.y < control.y && control.y < input.y,
            "{ticket:?} {control:?} {input:?}"
        );
        h.frame(vec![key(Key::ArrowDown)]);
        h.frame(vec![key(Key::Enter)]);
        h.frame(vec![]);
        assert!(!Popup::is_any_open(&h.ctx));
        assert!((h.locate("/override").y - input.y).abs() < 4.);
        h.frame(vec![key(Key::Enter)]);
        h.locate("Manual control enabled");
        h.frame(vec![Event::Text("@".into())]);
        h.frame(vec![]);
        h.locate("Team agent");
        let scout = h.locate("@Scout");
        h.click(scout.x, scout.y);
        h.frame(vec![Event::Text("hello".into())]);
        h.locate("@Scout hello");
    }
    #[test]
    fn channels_navigation() {
        let mut h = Harness::new();
        h.rail(CHANNELS);
        assert_eq!(h.app.panel, Some(CHANNELS));
        let composer = h.locate("Message or @mention");
        assert!(composer.x > 350. && composer.y < 690., "{composer:?}");
        let slack = h.locate("Slack");
        h.click(slack.x, slack.y);
        let review = h.locate("Approve & Send");
        assert!(review.x > 350. && review.y < 650., "{review:?}");
        let filters = h.locate("Filters");
        h.click(filters.x, filters.y);
        let policy = h.locate("Scoped auto");
        assert!(policy.x > 915. && policy.x < 1180., "{policy:?}");
        h.click(policy.x, policy.y);
        h.locate("Only “Thanks!”");
        let accept = h.locate("Approve & Send");
        h.click(accept.x, accept.y);
        h.locate("Approved · simulated");
    }
    #[test]
    fn stack_project_editor() {
        let mut h = Harness::new();
        h.rail(TASTE);
        for label in ["Stack & Docs", "New project", "e.g. Desktop app"] {
            let p = h.locate(label);
            h.click(p.x, p.y);
        }
        h.frame(vec![Event::Text("Studio Kit".into())]);
        let save = h.locate("Create project");
        assert!(save.x > 750. && save.y < 700.);
        h.click(save.x, save.y);
        assert!(h.locate("Studio Kit").x < 750.);
        let add = h.locate("Add source");
        h.click(add.x, add.y);
        h.locate("Only in Studio Kit");
    }
    #[test]
    fn stack_from_rail_to_builder() {
        let mut h = Harness::new();
        h.rail(TASTE);
        for name in [
            "Stack & Docs",
            "shadcn/ui",
            "Save source",
            "Design a dashboard",
        ] {
            let pos = h.locate(name);
            assert!(pos.x < 1198. && pos.y < 714., "{name}: {pos:?}");
            h.click(pos.x, pos.y);
        }
        h.locate("Copy task & context");
        h.app.queue.clear();
        h.app.state.chats.entry(3).or_default().draft = "Design a dashboard".into();
        h.app.send_draft(3, h.time);
        let reply = h.app.queue.front().unwrap();
        assert!(reply.context.contains("https://ui.shadcn.com/docs"));
        assert!(reply.body.contains("shadcn/ui"));
        assert_eq!(reply.from, 3);
    }
    #[test]
    fn taste_from_rail() {
        let mut h = Harness::new();
        h.rail(TASTE);
        assert_eq!(h.app.panel, Some(TASTE));
        let writing = h.locate("Lead with the outcome");
        h.click(writing.x, writing.y);
        h.locate("Revised launch posts");
        let new = h.locate("New rule");
        h.click(new.x, new.y);
        let input = h.locate("What should agents remember");
        h.click(input.x, input.y);
        h.frame(vec![Event::Text("Use metric units".into())]);
        let save = h.locate("Save rule");
        h.click(save.x, save.y);
        h.locate("Added by you");
        let tree = h.locate("Goal tree");
        h.click(tree.x, tree.y);
        let sub = h.locate("Subgoal");
        h.click(sub.x, sub.y);
        let title = h.locate("What do you want to achieve");
        h.click(title.x, title.y);
        h.frame(vec![Event::Text("Review the preview".into())]);
        let save = h.locate("Save goal");
        h.click(save.x, save.y);
        h.locate("Review the preview");
    }
    #[test]
    fn rail_navigation() {
        let mut h = Harness::new();
        h.rail(0);
        assert_eq!(h.app.panel, None);
        for i in RAIL {
            h.rail(i);
            assert_eq!(h.app.panel, Some(i));
        }
    }
    #[test]
    fn desktop_opens_direct() {
        let mut h = Harness::new();
        h.click(662., 200.);
        assert_eq!(h.app.selected, 1);
        assert_eq!(h.app.state.chats[&1].messages.len(), 1);
        h.rail(0);
        assert_eq!(h.app.selected, 0);
    }
    #[test]
    fn chat_model_picker() {
        let mut h = Harness::new();
        h.app.queue.clear();
        h.app.state.chats.get_mut(&0).unwrap().draft = "@Scout hello".into();
        h.click(160., 677.);
        assert!(Popup::is_any_open(&h.ctx));
        h.click(138., 408.);
        h.click(345., 584.);
        h.click(260., 407.);
        h.frame(vec![Event::Text("opus".into())]);
        h.frame(vec![]);
        h.click(250., 443.);
        let team = &h.app.state.chats[&0];
        assert_eq!(team.draft, "@Scout hello");
        assert_eq!(team.effort, Effort::High);
        assert_eq!(team.team_model, Some(8));
        assert!(!Popup::is_any_open(&h.ctx));
        h.click(401., 674.);
        assert_eq!(h.app.queue[0].settings, Some((8, Effort::High)));
        h.app.open(3);
        h.frame(vec![]);
        h.click(160., 677.);
        h.click(138., 450.);
        h.click(250., 475.);
        assert_eq!(h.app.state.agents[2].model, 10);
        assert_eq!(h.app.state.chats[&0].team_model, Some(8));
        assert_eq!(h.app.state.default_model, 0);
    }
    #[test]
    fn direct_chat_send_button() {
        let mut h = Harness::new();
        h.app.queue.clear();
        h.app.open(3);
        h.frame(vec![]);
        h.click(195., 638.);
        h.frame(vec![Event::Text("Check the signup flow".into())]);
        h.click(401., 674.);
        assert_eq!(h.app.queue.front().unwrap().chat, 3);
        assert!(h.app.state.chats[&3].draft.is_empty());
        assert_eq!(
            h.app.state.chats[&3].messages.last().unwrap().body,
            "Check the signup flow"
        );
    }
    #[test]
    fn quick_task_from_builder() {
        let mut h = Harness::new();
        h.app.queue.clear(); // Skip the startup team demo.
        h.frame(vec![Event::PointerMoved(pos2(937., 647.))]);
        h.click(937., 551.);
        assert!(h.app.quick.is_some());
        assert!(h.app.panel.is_none());
        h.frame(vec![Event::Text("test signup".into())]);
        h.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(h.app.queue[0].chat, 3);
        assert_eq!(h.app.state.chats[&3].messages[0].body, "test signup");
        h.frame(vec![]);
        assert!(h.app.regions.iter().any(|r| r.contains(pos2(937., 520.))));
        h.time += 1.;
        h.frame(vec![]);
        assert!(h.app.queue.is_empty());
        assert_eq!(h.app.state.chats[&3].messages[1].from, 3);
        h.click(1075., 569.);
        assert!(h.app.quick.is_none());
    }
    #[test]
    fn editor_tabs_preserve_changes() {
        let mut h = Harness::new();
        h.rail(1);
        h.click(259., 678.);
        h.click(160., 318.);
        h.frame(vec![Event::Text("Nova".into())]);
        h.click(342., 244.);
        assert!(h.app.appearance);
        h.click(302., 328.);
        assert_eq!(h.app.editor.as_ref().unwrap().look, preset(2));
        h.click(400., 128.);
        assert_eq!(h.app.editor.as_ref().unwrap().look, preset(3));
        h.click(122., 409.);
        h.click(181., 244.);
        assert!(!h.app.appearance);
        let draft = h.app.editor.as_ref().unwrap();
        assert_eq!(draft.name, "Nova");
        assert_eq!(draft.look.color, COLORS[0]);
        h.click(150., 678.);
        assert!(h.app.editor.is_none());
        assert_eq!(h.app.state.agents.len(), 3);
    }
    #[test]
    fn create_and_edit() {
        let mut h = Harness::new();
        h.rail(1);
        h.click(259., 678.);
        let a = h.app.editor.as_mut().expect("new agent");
        a.name = "Nova".into();
        a.look.hat = 2;
        a.model = 2;
        h.click(297., 678.);
        assert_eq!(h.app.selected, 4);
        assert_eq!(h.app.state.agents[3].look.hat, 2);
        assert_eq!(h.app.state.agents[3].model, 2);
        h.app.edit(h.app.state.agents[3].clone());
        h.app.editor.as_mut().unwrap().name = " renamed ".into();
        h.frame(vec![]);
        h.click(297., 678.);
        assert_eq!(h.app.state.agents[3].name, "renamed");
        assert_eq!(h.app.state.chats[&4].messages.len(), 1);
    }
    #[test]
    fn clamped() {
        assert_eq!(bounded([-1., 2.], vec2(1000., 800.)), pos2(60., 718.));
    }
    #[test]
    fn task_status_tracks_the_queue() {
        use activity::Stage::*;
        let mut h = Harness::new();
        h.app.queue.clear();
        h.app.state.chats.entry(3).or_default().draft = "@Scout @Builder check".into();
        h.app.send_draft(3, h.time);
        assert_eq!(h.app.activity(3), [(2, Working), (3, Waiting)]);
        assert!(h.app.activity(0).is_empty());
        h.time += 1.;
        h.frame(vec![]);
        assert_eq!(h.app.activity(3), [(3, Working), (2, Done)]);
        h.time += 1.2;
        h.frame(vec![]);
        assert_eq!(h.app.activity(3), [(3, Done), (2, Done)]);
        h.app.state.chats.get_mut(&3).unwrap().draft = "@Scout /error".into();
        h.app.send_draft(3, h.time);
        h.time += 1.;
        h.frame(vec![]);
        assert_eq!(h.app.activity(3), [(2, Error)]);
        h.time += 7.;
        h.frame(vec![]);
        assert!(h.app.activity(3).is_empty());
    }
    #[test]
    fn direct_and_quick_mentions() {
        for quick in [false, true] {
            let mut h = Harness::new();
            h.app.queue.clear();
            h.app.open(3);
            if quick {
                h.app.panel = None;
                h.app.quick = Some(quick_chat::Chat::default());
            }
            h.frame(vec![]);
            if !quick {
                h.click(190., 638.);
            }
            h.frame(vec![Event::Text("@".into())]);
            h.frame(vec![]);
            if quick {
                h.click(874., 483.);
            } else {
                h.click(165., 546.);
            }
            assert_eq!(h.app.state.chats[&3].draft, "@Scout ");
            h.frame(vec![Event::Text("check".into())]);
            assert_eq!(h.app.state.chats[&3].draft, "@Scout check");
            h.frame(vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            assert_eq!(h.app.queue[0].from, 2);
            assert_eq!(
                h.app.state.chats[&3].messages.last().unwrap().body,
                "@Scout check"
            );
        }
    }
    #[test]
    fn vertical_mention_rows() {
        let mut h = Harness::new();
        h.app.queue.clear();
        let input = Id::new(("composer", 0u64));
        for (x, y, name) in [(165., 546., "Scout"), (214., 584., "Builder")] {
            h.app.state.chats.get_mut(&0).unwrap().draft = "@".into();
            h.frame(vec![]);
            h.click(x, y);
            assert_eq!(h.app.state.chats[&0].draft, format!("@{name} "));
            assert!(h.ctx.memory(|m| m.has_focus(input)));
        }
        h.app.state.chats.get_mut(&0).unwrap().draft = "@".into();
        for key in [Key::ArrowUp, Key::Tab] {
            h.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        assert_eq!(h.app.state.chats[&0].draft, "@Builder ");
    }
    #[test]
    fn mention_completion_and_send() {
        let mut h = Harness::new();
        h.app.queue.clear();
        let input = Id::new(("composer", 0u64));
        h.ctx.memory_mut(|m| m.request_focus(input));
        h.frame(vec![Event::Text("@sc".into())]);
        h.frame(vec![]);
        let enter = || Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![enter()]);
        assert_eq!(h.app.state.chats[&0].draft, "@Scout ");
        h.frame(vec![Event::Text("help".into())]);
        h.frame(vec![enter()]);
        assert_eq!(h.app.queue.len(), 1);
        assert_eq!(h.app.queue[0].from, 2);
    }
    #[test]
    fn local_plugin_requires_confirmation() {
        let mut h = Harness::new();
        h.rail(2);
        h.click(230., 562.);
        assert!(!h.app.state.plugins[2]);
        h.click(230., 245.);
        assert!(h.app.state.plugins[2]);
        h.click(230., 562.);
        assert!(h.app.state.plugins[2]);
        h.click(230., 198.);
        assert!(!h.app.state.plugins[2]);
    }
    #[test]
    fn plugin_and_provider() {
        let mut h = Harness::new();
        h.rail(2);
        h.click(230., 222.);
        assert!(h.app.connection.is_some());
        assert!(!h.app.state.plugins[0]);
        h.rail(4);
        assert!(h.app.connection.is_none());
        h.click(112., 163.);
        assert_eq!(h.app.provider_models, Some(1));
        let button = h.locate("Set default");
        h.click(button.x, button.y);
        assert_eq!(h.app.state.default_model, 1);
    }
    #[test]
    fn hide_and_restore() {
        let mut h = Harness::new();
        h.rail(1);
        h.click(397., 128.);
        assert!(!h.app.state.agents[0].visible);
        h.click(397., 128.);
        assert!(h.app.state.agents[0].visible);
    }
    #[test]
    fn idle_sleep_stops_repaints_even_with_editor_open() {
        let ctx = Context::default();
        let mut app = App::init(&ctx, Renderer::headless(), false, UiMode::Alive);
        let run_at = |app: &mut App, t: f64, events: Vec<Event>| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1536., 799.))),
                    time: Some(t),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            )
            .viewport_output[&ViewportId::ROOT]
                .repaint_delay
        };
        // Clear startup replay queue so we test true idle behavior.
        app.queue.clear();
        app.complete = None;
        app.results.clear();
        // Active right after launch -> requests periodic animation repaint.
        let d_active = run_at(&mut app, 0.5, vec![]);
        assert!(
            d_active < Duration::from_secs(1),
            "expected active repaint, got {d_active:?}"
        );

        // After >3s idle (even with PointerGone / WindowFocused(false) and editor open), drops to 0 FPS.
        app.editor = Some(app.state.agents[0].clone());
        let _ = run_at(
            &mut app,
            4.0,
            vec![Event::PointerGone, Event::WindowFocused(false)],
        );
        let _ = run_at(&mut app, 4.5, vec![]);
        let _ = run_at(&mut app, 5.0, vec![]);
        let d_idle = run_at(&mut app, 5.5, vec![]);
        assert_eq!(
            d_idle,
            Duration::MAX,
            "expected 0 FPS idle sleep, got {d_idle:?}, causes={:?}",
            ctx.repaint_causes()
        );

        // Interactive pointer move wakes animations smoothly again.
        let d_wake = run_at(&mut app, 4.2, vec![Event::PointerMoved(pos2(100., 100.))]);
        assert!(
            d_wake < Duration::from_secs(1),
            "expected wake repaint, got {d_wake:?}"
        );
    }
    #[test]
    fn beta_onboarding_flow() {
        let mut h = Harness::new();
        h.app.replay_setup();
        h.frame(vec![]);
        h.locate("Choose your first screen");
        let next = h.locate("Continue");
        h.click(next.x, next.y);
        h.locate("Pick a performance mode");
        let next = h.locate("Continue");
        h.click(next.x, next.y);
        h.locate("Set the default model");
        let model = h.locate("GPT-4o");
        h.click(model.x, model.y);
        assert_eq!(h.app.preferences.model, 2);
        let enter = h.locate("Enter Quel");
        h.click(enter.x, enter.y);
        assert!(h.app.setup.is_none());
        assert_eq!(h.app.panel, Some(5));
        assert!(matches!(h.app.state.home, Some(Home::Social)));
    }
    #[test]
    fn account_login_flow() {
        let mut h = Harness::new();
        h.app.login = Some(login::Login::default());
        h.frame(vec![]);
        h.locate("Sign in to Quel");
        let email = h.locate("you@example.com");
        h.click(email.x, email.y);
        h.frame(vec![Event::Text("me@example.com".into())]);
        let continue_btn = h.locate("Continue");
        h.click(continue_btn.x, continue_btn.y);
        h.locate("Check your email");
        h.locate("Didn't get a code?");
        h.locate("Demo code: 482 913");
        h.ctx
            .memory_mut(|m| m.request_focus(Id::new(("login-code", 0))));
        for digit in ["1", "2", "3", "4", "5", "6"] {
            h.frame(vec![Event::Text(digit.into())]);
        }
        assert!(h.app.login.is_none());
        assert_eq!(h.app.state.login.as_deref(), Some("me@example.com"));
    }
}
