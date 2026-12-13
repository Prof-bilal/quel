//! Local Channels preview. Bridge events and outbound actions never leave Quel.
use crate::{
    board::Ticket,
    design::Palette,
    mascot::Renderer,
    state::{Agent, Backend, Mock, State, Thread},
};
use egui::*;
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
fn glyph(text: &str, size: f32) -> RichText {
    RichText::new(text).font(icons(size))
}

const TEAMS: [(&str, u64, &str, &str); 3] = [
    (
        "engineering",
        3,
        "Release checks",
        "The signup fix is ready for review. Can we check the empty email case before the demo?",
    ),
    (
        "youtube-studio",
        2,
        "Video production",
        "The desktop walkthrough is cut. Let’s lead with the mascot interaction and add captions.",
    ),
    (
        "finance-ops",
        1,
        "Budgets and usage",
        "The weekly usage report is ready. Which provider should we review first?",
    ),
];
const BRIDGES: [(&str, &str, &str); 7] = [
    (
        "Slack",
        ic::SLACK_LOGO,
        "Can you share the launch checklist in the team channel?",
    ),
    (
        "Discord",
        ic::DISCORD_LOGO,
        "Where can I try the desktop preview?",
    ),
    (
        "Telegram",
        ic::TELEGRAM_LOGO,
        "Do you have a short demo to share?",
    ),
    (
        "Email",
        ic::ENVELOPE,
        "Could you send the weekly project summary?",
    ),
    (
        "GitHub",
        ic::GITHUB_LOGO,
        "Can you confirm the steps to reproduce this issue?",
    ),
    (
        "YouTube",
        ic::YOUTUBE_LOGO,
        "Will the next video cover the agent editor?",
    ),
    (
        "Instagram",
        ic::INSTAGRAM_LOGO,
        "Is there a link to the full walkthrough?",
    ),
];

#[derive(Default, Serialize, Deserialize, Clone, Copy, PartialEq)]
enum Policy {
    ReadOnly,
    #[default]
    Review,
    Auto,
}
impl Policy {
    fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => "Read only",
            Self::Review => "Draft & approve",
            Self::Auto => "Scoped auto",
        }
    }
}
fn day() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400
}

#[derive(Serialize, Deserialize)]
struct Bridge {
    policy: Policy,
    paused: bool,
    filtered: u32,
    triaged: u32,
    spent: u32,
    cap: u32,
    day: u64,
    approval: Option<String>,
}
impl Bridge {
    fn blocked(&self) -> Option<&'static str> {
        if self.paused {
            Some("Bridge paused")
        } else if self.policy == Policy::ReadOnly {
            Some("Read only")
        } else if self.spent >= self.cap {
            Some("Daily cap reached")
        } else {
            None
        }
    }
    fn sample(&mut self) -> bool {
        if self.paused {
            return false;
        }
        self.filtered += 12;
        if self.spent >= self.cap {
            return false;
        }
        self.spent += 1;
        self.triaged += 1;
        true
    }
    fn meter(&self) -> String {
        format!(
            "{} filtered · {} triaged · ${:.3}",
            self.filtered,
            self.triaged,
            self.spent as f64 / 1000.
        )
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Room {
    #[serde(default)]
    topic: Option<String>,
    thread: Thread,
    bridge: Option<Bridge>,
    manual: bool,
}
impl Room {
    fn submit(&mut self, agents: &[Agent], key: &str, text: &str) -> Result<(), &'static str> {
        self.submit_context(agents, key, text, &Default::default())
    }
    fn submit_context(
        &mut self,
        agents: &[Agent],
        key: &str,
        text: &str,
        context: &crate::vault::Attachment,
    ) -> Result<(), &'static str> {
        if text.is_empty() {
            return Err("Enter a message.");
        }
        if text == "/override" || text.starts_with("/override ") {
            let note = text[9..].trim();
            self.manual = note != "off";
            self.thread.push(
                0,
                if self.manual {
                    format!("Manual control enabled. {note}")
                } else {
                    "Agent replies resumed.".into()
                },
                "Local",
            );
            return Ok(());
        }
        if let Some(b) = &mut self.bridge {
            if let Some(msg) = b.blocked() {
                return Err(msg);
            }
            if b.approval.is_some() {
                return Err("Review the current draft first.");
            }
            if b.policy == Policy::Auto && !self.manual && text == "Thanks!" {
                self.thread.push(0, text, "Auto · simulated");
            } else {
                b.approval = Some(text.into());
            }
        } else {
            self.thread.push(0, text, "");
            if !self.manual {
                let target = TEAMS.iter().find(|t| t.0 == key).map_or(1, |t| t.1);
                for r in Mock.send_with_context(agents, target, text, context) {
                    let body = if r.context.is_empty() {
                        r.body
                    } else {
                        format!("{}\n{}", r.body, r.context)
                    };
                    self.thread.push(r.from, body, "Preview");
                }
            }
        }
        Ok(())
    }
    fn resolve(&mut self, approve: bool) -> bool {
        let Some(b) = &mut self.bridge else {
            return false;
        };
        if approve
            && (b.blocked().is_some() || b.approval.as_ref().is_none_or(|s| s.trim().is_empty()))
        {
            return false;
        }
        let Some(body) = b.approval.take() else {
            return false;
        };
        if approve {
            self.thread.push(0, body, "Approved · simulated");
        }
        true
    }
}
#[derive(Serialize, Deserialize)]
pub struct Workspace {
    rooms: BTreeMap<String, Room>,
}
impl Default for Workspace {
    fn default() -> Self {
        let mut rooms = BTreeMap::new();
        for (key, agent, _, text) in TEAMS {
            let mut room = Room::default();
            room.thread.push(agent, text, "Preview");
            if key == "engineering" {
                room.thread.push(1,"Check blank input, duplicate submissions and the success path. Keep the release on hold until all three pass.","Preview");
                room.thread.push(
                    3,
                    "The first two checks pass. I’ll verify the confirmation screen next.",
                    "Preview",
                );
            }
            rooms.insert(key.into(), room);
        }
        for (i, (key, _, text)) in BRIDGES.into_iter().enumerate() {
            let mut room = Room::default();
            room.bridge = Some(Bridge {
                policy: Policy::Review,
                paused: false,
                filtered: 142 - i as u32 * 17,
                triaged: 3 + i as u32,
                spent: 2 + i as u32,
                cap: 50,
                day: day(),
                approval: (i == 0)
                    .then(|| "I’ll share the checklist after the release review.".into()),
            });
            room.thread.push(0, text, "Incoming");
            rooms.insert(key.into(), room);
        }
        Self { rooms }
    }
}

#[derive(Default)]
pub struct Channels {
    creating: Option<NewChannel>,
    key: String,
    filters: bool,
    menu: bool,
    noise: bool,
    error: String,
    expanded: Option<usize>,
}
#[derive(Default)]
pub struct Outcome {
    pub close: bool,
    pub changed: bool,
}
#[derive(Default)]
struct NewChannel {
    name: String,
    topic: String,
    focus: bool,
}
impl NewChannel {
    fn key(&self, workspace: &Workspace) -> Result<String, &'static str> {
        let key = self
            .name
            .trim()
            .trim_start_matches('#')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
            .to_lowercase();
        if key.is_empty() {
            return Err("Enter a channel name.");
        }
        if key.chars().count() > 32
            || !key.chars().any(char::is_alphanumeric)
            || !key
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Use up to 32 letters, numbers, hyphens or underscores.");
        }
        if workspace.rooms.keys().any(|k| k.to_lowercase() == key) {
            return Err("That name is already in use.");
        }
        Ok(key)
    }
}

impl Channels {
    pub fn cancel_create(&mut self) -> bool {
        self.creating.take().is_some()
    }
    fn create_form(&mut self, ui: &mut Ui, workspace: &mut Workspace, p: Palette) -> bool {
        let draft = self.creating.as_mut().unwrap();
        let mut create = false;
        let mut cancel = false;
        let width = ui.available_width().min(426.);
        let top = ((ui.available_height() - 330.) * 0.35).clamp(0., 100.);
        ui.add_space(top);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_space(((ui.available_width() - width) / 2.).max(0.));
            ui.allocate_ui_with_layout(vec2(width, 310.), Layout::top_down(Align::Min), |ui| {
                Frame::new()
                    .corner_radius(16)
                    .inner_margin(20)
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1_f32, p.border_default))
                    .show(ui, |ui| {
                        ui.set_width(width - 42.);
                        ui.spacing_mut().item_spacing = vec2(8., 9.);
                        ui.horizontal(|ui| {
                            ui.label(glyph(ic::HASH, 20.).color(p.accent_text));
                            ui.heading("New channel");
                        });
                        ui.label(
                            RichText::new("Create an internal space for your team.")
                                .color(p.fg_secondary),
                        );
                        ui.add_space(4.);
                        ui.label("Channel name");
                        let edit = ui.add(
                            TextEdit::singleline(&mut draft.name)
                                .hint_text("e.g. product-design")
                                .margin(10)
                                .desired_width(f32::INFINITY),
                        );
                        if draft.focus {
                            edit.request_focus();
                            draft.focus = false;
                        }
                        let key = draft.key(workspace);
                        if !draft.name.trim().is_empty() {
                            match &key {
                                Ok(k) => ui.colored_label(p.accent_text, format!("#{k}")),
                                Err(msg) => ui.colored_label(p.status_warn, *msg),
                            };
                        }
                        ui.label("Topic  ·  Optional");
                        let topic = ui.add(
                            TextEdit::singleline(&mut draft.topic)
                                .hint_text("What will you discuss here?")
                                .char_limit(120)
                                .margin(10)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.);
                        ui.horizontal_wrapped(|ui| {
                            cancel = ui
                                .add(
                                    Button::new("Cancel")
                                        .min_size(vec2(74., 34.))
                                        .corner_radius(9),
                                )
                                .clicked();
                            create = ui
                                .add_enabled(
                                    key.is_ok(),
                                    Button::new(
                                        RichText::new("Create channel").color(p.accent_on_primary),
                                    )
                                    .min_size(vec2(136., 34.))
                                    .corner_radius(9)
                                    .fill(p.accent_primary),
                                )
                                .clicked();
                        });
                        create |= (edit.lost_focus() || topic.lost_focus())
                            && ui.input(|i| i.key_pressed(Key::Enter));
                    });
            });
        });
        if cancel {
            self.creating = None;
        } else if create && let Ok(key) = draft.key(workspace) {
            workspace.rooms.insert(
                key.clone(),
                Room {
                    topic: Some(draft.topic.trim().into()),
                    ..Default::default()
                },
            );
            self.select(key);
            return true;
        }
        false
    }

    fn select(&mut self, key: String) {
        *self = Self {
            key,
            ..Default::default()
        };
    }
    fn send(&mut self, state: &mut State) -> Result<(), &'static str> {
        let room = state.channels.rooms.get_mut(&self.key).unwrap();
        let text = room.thread.draft.trim();
        if text == "/ticket" || text.starts_with("/ticket ") {
            let title = text[7..].trim().to_string();
            if !(1..=120).contains(&title.chars().count()) {
                return Err("Use /ticket followed by a title of up to 120 characters.");
            }
            let key = Ticket::from_channel(state, &title, &self.key);
            let source = state.channels.rooms.get_mut(&self.key).unwrap();
            source
                .thread
                .push(0, format!("Created {key} · {title}"), "Local");
            source.thread.draft.clear();
            state
                .channels
                .rooms
                .entry(key.clone())
                .or_default()
                .thread
                .push(0, format!("From {} · {title}", self.key), "Local");
            self.select(key);
        } else {
            let text = text.to_owned();
            let context = if room.bridge.is_none() && !room.manual && !text.starts_with("/override")
            {
                state.taste.vault.attach(&text)
            } else {
                Default::default()
            };
            room.submit_context(&state.agents, &self.key, &text, &context)?;
            room.thread.draft.clear();
        }
        Ok(())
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
        if self.key.is_empty() {
            self.select(TEAMS[0].0.into());
        }
        let today = day();
        for room in state.channels.rooms.values_mut() {
            if let Some(b) = &mut room.bridge
                && b.day != today
            {
                b.spent = 0;
                b.triaged = 0;
                b.filtered = 0;
                b.day = today;
                out.changed = true;
            }
        }
        let w = ui.available_width();
        let narrow = w < 690.;
        ui.spacing_mut().item_spacing = vec2(10., 9.);
        ui.horizontal(|ui| {
            if narrow
                && self.creating.is_none()
                && ui
                    .button(glyph(ic::LIST, 18.))
                    .on_hover_text("Browse channels")
                    .clicked()
            {
                self.menu = !self.menu;
            }
            ui.label(RichText::new("Channels").strong().size(19.));
            if w > 450. {
                Frame::new()
                    .fill(p.bg_selected)
                    .inner_margin(Margin::symmetric(9, 4))
                    .corner_radius(12)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Local preview")
                                .size(11.)
                                .color(p.accent_text),
                        )
                        .on_hover_text("No external messages are sent");
                    });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if overlay {
                    out.close = ui
                        .add(Button::new(glyph(ic::X, 16.)).frame(false))
                        .on_hover_text("Close")
                        .clicked();
                }
                if self.creating.is_none() {
                    let text = if w >= 340. {
                        RichText::new("+  New channel").size(13.)
                    } else {
                        glyph(ic::PLUS, 17.)
                    };
                    if ui
                        .add(
                            Button::new(text.color(p.accent_on_primary))
                                .fill(p.accent_primary)
                                .corner_radius(9)
                                .min_size(vec2(if w >= 340. { 128. } else { 30. }, 32.)),
                        )
                        .on_hover_text("Create an internal channel")
                        .clicked()
                    {
                        self.creating = Some(NewChannel {
                            focus: true,
                            ..Default::default()
                        });
                        self.menu = false;
                    }
                }
            });
        });
        ui.add_space(3.);
        if self.creating.is_some() {
            ScrollArea::vertical()
                .id_salt("create-channel")
                .show(ui, |ui| {
                    out.changed |= self.create_form(ui, &mut state.channels, p);
                });
            return out;
        }
        let h = if overlay {
            ui.available_height()
        } else {
            (ui.clip_rect().bottom() - ui.cursor().top() - 24.).clamp(320., 900.)
        };
        let nav = if narrow { w } else { 225. };
        let mut send = false;
        ui.horizontal_top(|ui| {
            if !narrow || self.menu {
                ui.allocate_ui_with_layout(vec2(nav, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(nav);
                    Frame::new()
                        .fill(p.bg_canvas)
                        .corner_radius(14)
                        .inner_margin(9)
                        .show(ui, |ui| {
                            ui.set_width(nav - 18.);
                            ui.set_min_height(h - 18.);
                            ScrollArea::vertical()
                                .id_salt("channel-list")
                                .max_height(h - 18.)
                                .show(ui, |ui| self.nav(ui, state, p));
                        });
                });
                if narrow {
                    return;
                }
            }
            if !narrow {
                ui.add_space(6.);
            }
            let width = if narrow { w } else { w - nav - 16. };
            let room = state.channels.rooms.entry(self.key.clone()).or_default();
            let split = self.filters && room.bridge.is_some() && width >= 655.;
            let main = if split { width - 245. } else { width };
            ui.allocate_ui_with_layout(vec2(main, h), Layout::top_down(Align::Min), |ui| {
                ui.set_width(main);
                ui.push_id(self.key.clone(), |ui| {
                    send = self.conversation(
                        ui,
                        room,
                        &state.agents,
                        &state.tickets,
                        renderer,
                        p,
                        h,
                        split,
                        &mut out,
                    );
                });
            });
            if split && let Some(b) = &mut room.bridge {
                ui.allocate_ui_with_layout(vec2(235., h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(235.);
                    ScrollArea::vertical()
                        .id_salt("filter-drawer")
                        .max_height(h)
                        .show(ui, |ui| {
                            out.changed |= filters(ui, b, p);
                        });
                });
            }
        });
        if send {
            self.error = match self.send(state) {
                Ok(()) => {
                    out.changed = true;
                    String::new()
                }
                Err(e) => e.into(),
            };
        }
        out
    }
    fn conversation(
        &mut self,
        ui: &mut Ui,
        room: &mut Room,
        agents: &[Agent],
        tickets: &[Ticket],
        renderer: &Renderer,
        p: Palette,
        h: f32,
        split: bool,
        out: &mut Outcome,
    ) -> bool {
        let title = tickets
            .iter()
            .find(|t| t.thread_key() == self.key)
            .map(Ticket::title);
        let symbol = BRIDGES.iter().find(|b| b.0 == self.key).map_or(
            if title.is_some() {
                ic::TICKET
            } else {
                ic::HASH
            },
            |b| b.1,
        );
        ui.horizontal(|ui| {
            ui.set_height(32.);
            ui.label(glyph(symbol, 19.).color(p.accent_text));
            ui.add(Label::new(RichText::new(&self.key).strong().size(16.)).truncate());
            if room.bridge.is_none() {
                let topic = title
                    .or(room.topic.as_deref())
                    .or_else(|| TEAMS.iter().find(|t| t.0 == self.key).map(|t| t.2))
                    .unwrap_or("");
                if !topic.is_empty() && ui.available_width() > 80. {
                    ui.label(RichText::new("·").color(p.fg_muted));
                    ui.add(
                        Label::new(RichText::new(topic).size(13.).color(p.fg_secondary)).truncate(),
                    )
                    .on_hover_text(topic);
                }
            }
            if let Some(b) = &mut room.bridge {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.selectable_label(self.filters, "Filters").clicked() {
                        self.filters = !self.filters;
                    }
                    if ui
                        .button(glyph(if b.paused { ic::PLAY } else { ic::PAUSE }, 16.))
                        .on_hover_text(if b.paused { "Resume" } else { "Pause" })
                        .clicked()
                    {
                        b.paused = !b.paused;
                        out.changed = true;
                    }
                });
            }
        });
        if let Some(b) = &mut room.bridge {
            if self.filters && !split {
                ScrollArea::vertical()
                    .id_salt("filters")
                    .max_height(h - 40.)
                    .show(ui, |ui| {
                        out.changed |= filters(ui, b, p);
                    });
                return false;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(b.blocked().unwrap_or(b.policy.label()))
                        .size(12.)
                        .color(if b.blocked().is_some() {
                            p.status_warn
                        } else {
                            p.accent_text
                        }),
                );
                ui.weak(format!(
                    "{} tokens  ·  ${:.3} today",
                    b.triaged * 150,
                    b.spent as f64 / 1000.
                ));
            });
        }
        ui.separator();
        let available = (h - if room.bridge.is_some() { 78. } else { 54. }).max(130.);
        ScrollArea::vertical().id_salt("conversation").max_height(available).auto_shrink([false,false]).show(ui,|ui|{
                        if let Some(b)=&mut room.bridge{
                            if ui.small_button(format!("{}  {} filtered events",if self.noise{"−"}else{"+"},b.filtered)).clicked(){self.noise=!self.noise;}
                            if self.noise{ui.weak("Duplicates, bot notifications and reactions were skipped before triage.");}
                        }
                        let pending=room.bridge.as_ref().is_some_and(|b|b.approval.is_some());
                        let stream_h=(available-68.-if pending{150.}else{0.}-if room.bridge.is_some(){36.}else{0.}).max(95.);
                        self.stream(ui,room,agents,renderer,p,stream_h);
                        if pending {out.changed|=approval(ui,room,p);}
                        if room.manual{ui.colored_label(p.status_warn,"Manual control · /override off to resume");}
                        if !self.error.is_empty(){ui.colored_label(p.status_warn,&self.error);}
                        composer(ui,room,agents,renderer,p,out)
                    }).inner
    }
    fn nav(&mut self, ui: &mut Ui, state: &State, p: Palette) {
        ui.spacing_mut().item_spacing.y = 4.;
        let section = |ui: &mut Ui, name: &str| {
            ui.add_space(5.);
            ui.label(RichText::new(name).size(12.).color(p.fg_secondary).strong());
            ui.add_space(3.);
        };
        section(ui, "Internal");
        for (key, _, _, _) in TEAMS {
            if row(ui, p, ic::HASH, key, None, self.key == key).clicked() {
                self.select(key.into());
            }
        }
        for (key, room) in &state.channels.rooms {
            if room.topic.is_some() && row(ui, p, ic::HASH, key, None, self.key == *key).clicked() {
                self.select(key.clone());
            }
        }
        ui.collapsing(format!("Ticket threads   {}", state.tickets.len()), |ui| {
            for t in &state.tickets {
                let key = t.thread_key();
                if row(ui, p, ic::TICKET, &key, None, self.key == key)
                    .on_hover_text(t.title())
                    .clicked()
                {
                    self.select(key);
                }
            }
        });
        ui.add_space(6.);
        ui.separator();
        section(ui, "External bridges");
        ui.label(
            RichText::new("Triaged  ·  Cost today")
                .size(11.)
                .color(p.fg_muted),
        );
        for (key, icon, _) in BRIDGES {
            let Some(b) = state
                .channels
                .rooms
                .get(key)
                .and_then(|r| r.bridge.as_ref())
            else {
                continue;
            };
            let meter = if b.paused {
                "Paused".into()
            } else {
                format!("{}  ·  ${:.3}", b.triaged, b.spent as f64 / 1000.)
            };
            if row(ui, p, icon, key, Some(&meter), self.key == key)
                .on_hover_text(format!(
                    "{} · {} tokens · {}",
                    b.meter(),
                    b.triaged * 150,
                    b.policy.label()
                ))
                .clicked()
            {
                self.select(key.into());
            }
        }
    }

    fn stream(
        &mut self,
        ui: &mut Ui,
        room: &Room,
        agents: &[Agent],
        renderer: &Renderer,
        p: Palette,
        height: f32,
    ) {
        let messages = &room.thread.messages;
        if messages.is_empty() {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), height),
                Layout::top_down(Align::Center),
                |ui| {
                    ui.set_min_height(height);
                    ui.add_space((height / 2. - 42.).max(0.));
                    ui.label(glyph(ic::CHAT_CIRCLE_DOTS, 34.).color(p.accent_text));
                    ui.strong("Start the conversation");
                    ui.weak("Send a message or mention an agent.");
                },
            );
            return;
        }
        ScrollArea::vertical()
            .id_salt("stream")
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_rows(ui, 78., messages.len(), |ui, range| {
                for i in range {
                    let msg = &messages[i];
                    let agent = agents.iter().find(|a| a.id == msg.from);
                    let incoming = msg.trace == "Incoming";
                    let name = if incoming {
                        self.key.as_str()
                    } else if msg.from == 0 {
                        "You"
                    } else {
                        agent.map_or("Former agent", |a| a.name.as_str())
                    };
                    let (r, b) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::click());
                    let paint = ui.painter();
                    paint.rect_filled(r, 10, if b.hovered() { p.bg_hover } else { p.bg_card });
                    let center = r.min + vec2(23., 22.);
                    if let Some(a) = agent {
                        renderer.draw_thumbnail(
                            ui,
                            Rect::from_center_size(center, Vec2::splat(31.)),
                            a.look,
                        );
                    } else {
                        paint.text(
                            center,
                            Align2::CENTER_CENTER,
                            if incoming {
                                ic::CHAT_TEXT
                            } else {
                                ic::USER_CIRCLE
                            },
                            icons(21.),
                            p.accent_text,
                        );
                    }
                    let width = r.width() - 58.;
                    let text = |body: &str, y: f32, rows: usize, color: Color32| {
                        let mut job = egui::text::LayoutJob::simple(
                            body.into(),
                            FontId::proportional(13.),
                            color,
                            width,
                        );
                        job.wrap.max_rows = rows;
                        let g = paint.layout_job(job);
                        let clipped = g.elided;
                        paint.galley(r.min + vec2(45., y), g, color);
                        clipped
                    };
                    let heading = if msg.trace.is_empty() || msg.trace == "Preview" {
                        name.into()
                    } else {
                        format!("{name}    ·    {}", msg.trace)
                    };
                    text(&heading, 10., 1, p.accent_text);
                    if text(&msg.body, 31., 2, p.fg_primary)
                        && b.on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Read full message")
                            .clicked()
                    {
                        self.expanded = Some(i);
                    }
                }
            });
        if let Some(msg) = self.expanded.and_then(|i| messages.get(i)) {
            ui.label(&msg.body);
            if ui.small_button("Collapse message").clicked() {
                self.expanded = None;
            }
        }
    }
}

fn row(
    ui: &mut Ui,
    p: Palette,
    icon: &str,
    name: &str,
    meter: Option<&str>,
    active: bool,
) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
    let paint = ui.painter();
    if active || b.hovered() {
        paint.rect_filled(r, 9, if active { p.bg_selected } else { p.bg_hover });
    }
    let ink = if active { p.accent_text } else { p.fg_primary };
    paint.text(
        r.left_center() + vec2(17., 0.),
        Align2::CENTER_CENTER,
        icon,
        icons(17.),
        if active { ink } else { p.fg_secondary },
    );
    let mut job = egui::text::LayoutJob::simple(
        name.to_owned(),
        FontId::proportional(13.),
        ink,
        r.width() - if meter.is_some() { 115. } else { 44. },
    );
    job.wrap.max_rows = 1;
    let g = paint.layout_job(job);
    let clipped = g.elided;
    paint.galley(r.left_center() + vec2(34., -g.size().y / 2.), g, ink);
    if let Some(text) = meter {
        paint.text(
            r.right_center() - vec2(8., 0.),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(11.),
            p.fg_secondary,
        );
    }
    let b = if clipped { b.on_hover_text(name) } else { b };
    b.on_hover_cursor(CursorIcon::PointingHand)
}

fn approval(ui: &mut Ui, room: &mut Room, p: Palette) -> bool {
    let b = room.bridge.as_mut().unwrap();
    let enabled = b.blocked().is_none();
    let body = b.approval.as_mut().unwrap();
    let mut changed = false;
    let mut decision = None;
    Frame::new()
        .inner_margin(11)
        .corner_radius(10)
        .fill(p.bg_card)
        .stroke(Stroke::new(1_f32, p.border_default))
        .show(ui, |ui| {
            ui.colored_label(p.status_warn, format!("{}  Review draft", ic::SHIELD_CHECK));
            changed |= ui
                .add(
                    TextEdit::multiline(body)
                        .margin(8)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                )
                .changed();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        enabled && !body.trim().is_empty(),
                        Button::new(RichText::new("Approve & Send").color(p.accent_on_primary))
                            .fill(p.accent_primary)
                            .corner_radius(7),
                    )
                    .on_hover_text("Simulate sending locally")
                    .clicked()
                {
                    decision = Some(true);
                }
                if ui.button("Discard").clicked() {
                    decision = Some(false);
                }
            });
        });
    decision.is_some_and(|approve| room.resolve(approve)) || changed
}

#[derive(Clone, Copy)]
enum Suggestion<'a> {
    Agent(&'a Agent),
    Ticket,
    Override(bool),
}

impl Suggestion<'_> {
    fn label(self) -> String {
        match self {
            Self::Agent(a) => format!("@{}", a.name),
            Self::Ticket => "/ticket".into(),
            Self::Override(false) => "/override".into(),
            Self::Override(true) => "/override off".into(),
        }
    }
    fn detail(&self) -> &str {
        match self {
            Self::Agent(a) if !a.role.trim().is_empty() => a.role.trim(),
            Self::Agent(_) => "Team agent",
            Self::Ticket => "Create an Org Board ticket from a title",
            Self::Override(false) => "Pause agent replies in this channel",
            Self::Override(true) => "Resume agent replies in this channel",
        }
    }
    fn insert(self, draft: &mut String) {
        if matches!(self, Self::Agent(_)) {
            draft.truncate(draft.rfind('@').unwrap_or(0));
        } else {
            draft.clear();
        }
        draft.push_str(&self.label());
        draft.push(' ');
    }
}

fn suggestions<'a>(
    draft: &str,
    agents: &'a [Agent],
    external: bool,
    manual: bool,
) -> Vec<Suggestion<'a>> {
    if draft.starts_with('/') && !draft.contains(char::is_whitespace) {
        let prefix = draft.to_lowercase();
        return [Suggestion::Ticket, Suggestion::Override(manual)]
            .into_iter()
            .filter(|s| s.label().starts_with(&prefix))
            .collect();
    }
    if !external
        && let Some((before, query)) = draft.rsplit_once('@')
        && (before.is_empty() || before.ends_with(char::is_whitespace))
    {
        let prefix = query.to_lowercase();
        return agents
            .iter()
            .filter(|a| a.name.to_lowercase().starts_with(&prefix))
            .map(Suggestion::Agent)
            .collect();
    }
    vec![]
}

fn suggestion_row(
    ui: &mut Ui,
    item: Suggestion<'_>,
    renderer: &Renderer,
    p: Palette,
    active: bool,
) -> Response {
    let (r, b) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
    let paint = ui.painter();
    if active || b.hovered() {
        paint.rect_filled(
            r,
            9,
            if b.hovered() {
                p.bg_hover
            } else {
                p.bg_selected
            },
        );
    }
    let center = r.left_center() + vec2(23., 0.);
    match item {
        Suggestion::Agent(a) => {
            renderer.draw_thumbnail(ui, Rect::from_center_size(center, Vec2::splat(34.)), a.look)
        }
        _ => {
            paint.rect_filled(
                Rect::from_center_size(center, Vec2::splat(30.)),
                9,
                p.bg_panel,
            );
            paint.text(
                center,
                Align2::CENTER_CENTER,
                if matches!(item, Suggestion::Ticket) {
                    ic::TICKET
                } else {
                    ic::FADERS_HORIZONTAL
                },
                icons(18.),
                p.accent_text,
            );
        }
    }
    for (text, y, size, color) in [
        (item.label(), 7., 13.5, p.fg_primary),
        (item.detail().into(), 26., 11.5, p.fg_secondary),
    ] {
        let mut job = egui::text::LayoutJob::simple(
            text,
            FontId::proportional(size),
            color,
            (r.width() - 78.).max(1.),
        );
        job.wrap.max_rows = 1;
        let g = paint.layout_job(job);
        paint.galley(r.min + vec2(47., y), g, color);
    }
    if active || b.hovered() {
        paint.text(
            r.right_center() - vec2(17., 0.),
            Align2::CENTER_CENTER,
            ic::ARROW_BEND_DOWN_LEFT,
            icons(15.),
            p.fg_secondary,
        );
    }
    b.on_hover_cursor(CursorIcon::PointingHand)
}

fn focus_end(ui: &Ui, id: Id, draft: &str) {
    ui.memory_mut(|m| m.request_focus(id));
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(draft.chars().count()),
            )));
        state.store(ui.ctx(), id);
    }
}

fn composer(
    ui: &mut Ui,
    room: &mut Room,
    agents: &[Agent],
    renderer: &Renderer,
    p: Palette,
    out: &mut Outcome,
) -> bool {
    let mut toggle = false;
    let draft = &mut room.thread.draft;
    let mut send = false;
    let external = room.bridge.is_some();
    let locked = room.bridge.as_ref().and_then(Bridge::blocked);
    let placeholder = if !external {
        "Message or @mention an agent"
    } else if locked.is_some() {
        "Use /ticket to create a local task"
    } else {
        "Write a reply for review"
    };
    let input_id = ui.make_persistent_id("channel-compose");
    let menu = input_id.with("suggestions");
    let mut index = ui.data(|d| d.get_temp::<usize>(menu)).unwrap_or(0);
    let mut moved = false;
    if Popup::is_id_open(ui.ctx(), menu) && ui.memory(|m| m.has_focus(input_id)) {
        let items = suggestions(draft, agents, external, room.manual);
        if !items.is_empty() {
            index = index.min(items.len() - 1);
            let accept = ui.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    index = (index + 1) % items.len();
                    moved = true;
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    index = (index + items.len() - 1) % items.len();
                    moved = true;
                }
                i.consume_key(Modifiers::NONE, Key::Tab)
                    || (!matches!(draft.trim(), "/override" | "/override off")
                        && i.consume_key(Modifiers::NONE, Key::Enter))
            });
            if accept {
                items[index].insert(draft);
                focus_end(ui, input_id, draft);
                Popup::close_id(ui.ctx(), menu);
                out.changed = true;
            }
        }
    }
    let mut refresh = false;
    let focused = ui.memory(|m| m.has_focus(input_id));
    let bar = Frame::new()
        .fill(p.bg_card)
        .inner_margin(8)
        .corner_radius(17)
        .stroke(Stroke::new(
            1_f32,
            if focused {
                p.border_focus
            } else {
                p.border_default
            },
        ))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.horizontal(|ui| {
                ui.set_height(34.);
                ui.spacing_mut().button_padding = vec2(3., 3.);
                let shortcut = ui
                    .add_sized(
                        [30., 30.],
                        Button::new(glyph(ic::PLUS, 19.).color(p.fg_secondary))
                            .corner_radius(15)
                            .fill(p.bg_elevated)
                            .stroke(Stroke::NONE),
                    )
                    .on_hover_text("Channel commands");
                Popup::menu(&shortcut).width(210.).show(|ui| {
                    ui.set_width(194.);
                    if ui.button("/ticket     Create a ticket").clicked() {
                        draft.insert_str(0, "/ticket ");
                        ui.memory_mut(|m| m.request_focus(input_id));
                        out.changed = true;
                        ui.close();
                    }
                    if ui
                        .button(if room.manual {
                            "/override off     Resume"
                        } else {
                            "/override     Take control"
                        })
                        .clicked()
                    {
                        toggle = true;
                        out.changed = true;
                        ui.close();
                    }
                });
                let at = !external && ui.available_width() > 210.;
                let space = ui.available_width() - 39. - if at { 35. } else { 0. };
                let edit = ui.add_sized(
                    [space.max(40.), 34.],
                    TextEdit::singleline(draft)
                        .id(input_id)
                        .frame(false)
                        .margin(Margin::symmetric(4, 0))
                        .vertical_align(Align::Center)
                        .hint_text(RichText::new(placeholder).color(p.fg_secondary)),
                );
                out.changed |= edit.changed();
                refresh |= edit.changed() || edit.clicked();
                send = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if send {
                    edit.request_focus();
                }
                if at
                    && ui
                        .add_sized(
                            [30., 30.],
                            Button::new(glyph(ic::AT, 19.).color(p.fg_secondary)).frame(false),
                        )
                        .on_hover_text("Mention an agent")
                        .clicked()
                {
                    if !draft.is_empty() && !draft.ends_with(' ') {
                        draft.push(' ');
                    }
                    draft.push('@');
                    focus_end(ui, input_id, draft);
                    refresh = true;
                    out.changed = true;
                }
                let enabled = !draft.trim().is_empty();
                let (r, b) = ui.allocate_exact_size(
                    Vec2::splat(34.),
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                ui.painter().circle_filled(
                    r.center(),
                    17.,
                    if enabled {
                        p.accent_primary
                    } else {
                        p.bg_elevated
                    },
                );
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    ic::ARROW_UP,
                    icons(19.),
                    if enabled {
                        p.accent_on_primary
                    } else {
                        p.fg_muted
                    },
                );
                if enabled {
                    send |= b
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(if external {
                            "Prepare local reply"
                        } else {
                            "Send message"
                        })
                        .clicked();
                }
            });
        });
    if refresh {
        index = 0;
        Popup::open_id(ui.ctx(), menu);
    }
    if Popup::is_id_open(ui.ctx(), menu) {
        let items = suggestions(draft, agents, external, room.manual);
        if items.is_empty() || send {
            Popup::close_id(ui.ctx(), menu);
        } else {
            index = index.min(items.len() - 1);
            let width = bar.response.rect.width().min(378.);
            let mut selected = None;
            Popup::new(menu, ui.ctx().clone(), bar.response.rect, ui.layer_id())
                .open_memory(None)
                .align(egui::emath::RectAlign::TOP_START)
                .gap(7.)
                .width(width)
                .frame(
                    Frame::new()
                        .fill(p.bg_card)
                        .corner_radius(14)
                        .inner_margin(6)
                        .stroke(Stroke::new(1_f32, p.border_default)),
                )
                .show(|ui| {
                    ui.set_width(width - 14.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ScrollArea::vertical()
                        .id_salt("matches")
                        .max_height(248.)
                        .show(ui, |ui| {
                            for (i, item) in items.iter().copied().enumerate() {
                                let b = suggestion_row(ui, item, renderer, p, i == index);
                                if i == index && (moved || refresh) {
                                    b.scroll_to_me(None);
                                }
                                if b.clicked() {
                                    selected = Some(item);
                                }
                            }
                        });
                });
            ui.data_mut(|d| d.insert_temp(menu, index));
            if let Some(item) = selected {
                item.insert(draft);
                focus_end(ui, input_id, draft);
                Popup::close_id(ui.ctx(), menu);
                out.changed = true;
            }
        }
    }
    if toggle {
        let command = if room.manual {
            "/override off"
        } else {
            "/override"
        };
        let _ = room.submit(agents, "", command);
    }
    send
}

fn filters(ui: &mut Ui, b: &mut Bridge, p: Palette) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(p.bg_card)
        .corner_radius(12)
        .inner_margin(13)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong("Bridge filters");
            ui.weak("Outbound policy");
            for policy in [Policy::ReadOnly, Policy::Review, Policy::Auto] {
                changed |= ui
                    .radio_value(&mut b.policy, policy, policy.label())
                    .changed();
            }
            ui.label(
                RichText::new(match b.policy {
                    Policy::ReadOnly => "Replies are disabled.",
                    Policy::Review => "Review every reply before sending.",
                    Policy::Auto => {
                        "Only “Thanks!” is automatic. All other replies require review."
                    }
                })
                .size(12.)
                .color(p.fg_secondary),
            );
            ui.separator();
            ui.spacing_mut().slider_width = ui.available_width() - 6.;
            ui.visuals_mut().widgets.inactive.bg_fill = p.border_strong;
            ui.strong(format!("Daily cap   ${:.3}", b.cap as f64 / 1000.));
            changed |= ui
                .add(
                    Slider::new(&mut b.cap, 0..=250)
                        .trailing_fill(true)
                        .show_value(false),
                )
                .changed();
            ui.weak(format!(
                "${:.3} used · Resets at 00:00 UTC",
                b.spent as f64 / 1000.
            ));
            ui.separator();
            ui.label(b.meter());
            ui.label(format!("{} triage tokens", b.triaged * 150));
            if ui
                .add_enabled(!b.paused, Button::new("Simulate activity"))
                .on_hover_text("Filter 12 sample events and triage one if the budget allows")
                .clicked()
            {
                b.sample();
                changed = true;
            }
        });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stack_stays_internal() {
        let mut state = State::default();
        // Seed a standalone project instruction through the persisted schema.
        state.taste.vault=serde_json::from_value(serde_json::json!({
            "project":"Workspace","sources":[{"name":"Project only","url":"","version":"","notes":"Private design tokens","kind":"General","policy":"Prefer","project":"Workspace","always":true,"paused":false,"uses":0}]
        })).unwrap();
        let mut view = Channels::default();
        for key in ["engineering", "Discord"] {
            view.select(key.into());
            state.channels.rooms.get_mut(key).unwrap().thread.draft = "Build a form".into();
            view.send(&mut state).unwrap();
        }
        let internal = &state.channels.rooms["engineering"]
            .thread
            .messages
            .last()
            .unwrap()
            .body;
        assert!(internal.contains("Private design tokens"));
        let external = state.channels.rooms["Discord"].bridge.as_ref().unwrap();
        assert_eq!(external.approval.as_deref(), Some("Build a form"));
    }
    #[test]
    fn channel_commands_are_scoped() {
        let mut state = State::default();
        let mut view = Channels::default();
        view.select("engineering".into());
        let original = state.tickets.len();
        for text in [
            "@Scout compare options",
            "/override",
            "Manual note",
            "/ticket Review launch plan",
        ] {
            state
                .channels
                .rooms
                .get_mut("engineering")
                .unwrap()
                .thread
                .draft = text.into();
            view.send(&mut state).unwrap();
        }
        let room = &state.channels.rooms["engineering"];
        assert_eq!(room.thread.messages[4].from, 2);
        assert!(room.manual);
        assert_eq!(room.thread.messages.len(), 8);
        assert_eq!(state.tickets.len(), original + 1);
        assert_eq!(state.tickets.last().unwrap().thread_key(), view.key);
        assert_eq!(state.channels.rooms[&view.key].thread.messages.len(), 1);
        let loaded: State = serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        assert!(loaded.channels.rooms["engineering"].manual);
        assert!(!loaded.channels.rooms["finance-ops"].manual);
    }
    #[test]
    fn external_reply_controls() {
        let mut room = Workspace::default().rooms.remove("Slack").unwrap();
        room.bridge.as_mut().unwrap().paused = true;
        assert!(!room.resolve(true));
        let b = room.bridge.as_mut().unwrap();
        assert!(!b.sample());
        b.paused = false;
        b.policy = Policy::ReadOnly;
        assert!(!room.resolve(true));
        let b = room.bridge.as_mut().unwrap();
        b.policy = Policy::Review;
        b.cap = b.spent;
        assert!(!b.sample());
        assert!(!room.resolve(true));
        room.bridge.as_mut().unwrap().cap = 100;
        assert!(room.resolve(false));
        room.submit(&[], "Slack", "New draft").unwrap();
        assert_eq!(room.thread.messages.len(), 1);
        assert!(room.resolve(true));
        assert_eq!(room.thread.messages.last().unwrap().body, "New draft");
        room.bridge.as_mut().unwrap().policy = Policy::Auto;
        room.submit(&[], "Slack", "Thanks!").unwrap();
        assert_eq!(room.thread.messages.len(), 3);
        room.submit(&[], "Slack", "Other").unwrap();
        assert_eq!(room.thread.messages.len(), 3);
    }
}
