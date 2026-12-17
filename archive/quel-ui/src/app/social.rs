use super::*;
use egui_phosphor::regular as icon;

const DAYS: [&str; 8] = [
    "Unplanned",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const CHANNELS: [&str; 5] = ["LinkedIn", "X", "Bluesky", "Instagram", "YouTube"];
const TEMPLATES: [(&str, &str, &str); 3] = [
    (
        "Friday launch",
        "Scout  ·  Workflow",
        "Compare three launch channels, recommend one and write the first announcement.",
    ),
    (
        "Weekly review",
        "Core  ·  Prompt",
        "Summarize this week's highlights, risks and next steps. Give each next step an owner.",
    ),
    (
        "Release notes",
        "Builder  ·  Workflow",
        "Turn recent changes into a short release post. Lead with what users can do now and include a practical example.",
    ),
];

#[derive(Default)]
pub(super) struct Hub {
    tab: usize,
    composing: bool,
    editing: Option<usize>,
    draft: SocialPost,
    source: String,
    channel: usize,
}

const TABS: [(&str, &str); 5] = [
    ("Queue", icon::STACK),
    ("Calendar", icon::CALENDAR_BLANK),
    ("Repurpose", icon::TREE_STRUCTURE),
    ("Brand voice", icon::MICROPHONE),
    ("Community", icon::USERS),
];
fn action(ui: &mut Ui, text: &str, p: design::Palette) -> bool {
    ui.add(
        Button::new(RichText::new(text).size(13.).color(p.accent_on_primary))
            .fill(p.accent_primary)
            .corner_radius(9)
            .min_size(vec2(90., 32.)),
    )
    .clicked()
}
fn glyph(s: &str) -> RichText {
    RichText::new(s)
        .family(FontFamily::Name("icons".into()))
        .size(18.)
}
fn editor(ui: &mut Ui, value: &mut String, hint: &str) {
    ui.add(
        TextEdit::multiline(value)
            .desired_width(f32::INFINITY)
            .desired_rows(9)
            .hint_text(hint)
            .margin(Margin::same(14)),
    );
}
fn pick(ui: &mut Ui, id: &str, val: &mut String, choices: &[&str]) {
    ComboBox::from_id_salt(id)
        .width(130.)
        .selected_text(val.as_str())
        .show_ui(ui, |ui| {
            for &v in choices {
                ui.selectable_value(val, v.into(), v);
            }
        });
}
impl App {
    pub(super) fn social_dashboard(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let hub = &mut self.social;
        let posts = &mut self.state.posts;
        let voice = &mut self.state.voice;
        let wide = ui.available_width() > 600.;
        ui.spacing_mut().item_spacing = vec2(8., 10.);
        ui.spacing_mut().button_padding = vec2(10., 6.);
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(8);
        ui.visuals_mut().text_edit_bg_color = Some(p.bg_card);
        ui.horizontal(|ui| {
            ui.label(glyph(icon::SHARE_NETWORK).color(p.accent_text));
            ui.label(RichText::new("Social Hub").size(17.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::new("×").frame(false).min_size(Vec2::splat(28.)))
                    .clicked()
                {
                    self.panel = None;
                }
                if !(hub.tab == 0 && hub.composing)
                    && action(
                        ui,
                        if hub.composing {
                            "Resume post"
                        } else {
                            "+  New post"
                        },
                        p,
                    )
                {
                    hub.tab = 0;
                    hub.composing = true;
                }
            });
        });
        ui.separator();
        let mut area = ui.available_rect_before_wrap();
        if wide {
            let mut nav = child(
                ui,
                "social-nav",
                Rect::from_min_size(area.min, vec2(157., area.height())),
            );
            nav.spacing_mut().item_spacing.y = 4.;
            for (i, (label, mark)) in TABS.iter().enumerate() {
                if i == 4 {
                    nav.add_space(8.);
                    nav.separator();
                    nav.add_space(8.);
                }
                let (r, res) = nav.allocate_exact_size(vec2(157., 37.), Sense::click());
                let active = hub.tab == i;
                let paint = nav.painter();
                if active || res.hovered() {
                    paint.rect_filled(r, 9, if active { p.bg_selected } else { p.bg_hover });
                }
                let color = if active {
                    p.accent_text
                } else {
                    p.fg_secondary
                };
                paint.text(
                    r.left_center() + vec2(20., 0.),
                    Align2::CENTER_CENTER,
                    *mark,
                    FontId::new(17., FontFamily::Name("icons".into())),
                    color,
                );
                paint.text(
                    r.left_center() + vec2(40., 0.),
                    Align2::LEFT_CENTER,
                    *label,
                    FontId::proportional(14.),
                    if active { p.fg_primary } else { color },
                );
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    hub.tab = i;
                }
            }
            area.min.x += 172.;
            ui.painter().vline(
                area.left(),
                area.y_range(),
                Stroke::new(1_f32, p.border_subtle),
            );
            area.min.x += 20.;
        } else {
            ui.horizontal_wrapped(|ui| {
                for (i, (label, _)) in TABS.iter().enumerate() {
                    ui.selectable_value(&mut hub.tab, i, *label);
                }
            });
            area = ui.available_rect_before_wrap();
        }
        let mut body = child(ui, "social-content", area);
        let mut prompt = None;
        ScrollArea::vertical()
            .id_salt((hub.tab, hub.composing))
            .auto_shrink([false, true])
            .show(&mut body, |ui| {
                ui.set_width(ui.available_width() - 9.);
                ui.add_space(5.);
                let composing = hub.tab == 0 && hub.composing;
                let title = if composing {
                    if hub.editing.is_some() {
                        "Edit post"
                    } else {
                        "New post"
                    }
                } else {
                    [
                        "Post queue",
                        "Weekly calendar",
                        "Repurpose content",
                        "Brand voice",
                        "Community templates",
                    ][hub.tab]
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(21.).strong());
                    if hub.tab == 0 && !composing && !posts.is_empty() {
                        ui.weak(posts.len().to_string());
                    }
                });
                ui.add_space(3.);
                match hub.tab {
                    0 if composing => {
                        let d = &mut hub.draft;
                        if d.channel.is_empty() {
                            d.channel = CHANNELS[0].into();
                        }
                        if d.day.is_empty() {
                            d.day = DAYS[0].into();
                        }
                        ui.horizontal_wrapped(|ui| {
                            pick(ui, "channel", &mut d.channel, &CHANNELS);
                            pick(ui, "day", &mut d.day, &DAYS);
                        });
                        editor(ui, &mut d.body, "What would you like to share?");
                        if !voice.is_empty() {
                            ui.collapsing("Voice guide", |ui| {
                                ui.label(voice.as_str());
                            });
                        }
                        let mut exit = false;
                        ui.horizontal_wrapped(|ui| {
                            let valid = !d.body.trim().is_empty();
                            if ui
                                .add_enabled_ui(valid, |ui| action(ui, "Save draft", p))
                                .inner
                            {
                                d.approved = false;
                                if let Some(i) = hub.editing {
                                    posts[i] = d.clone();
                                } else {
                                    posts.push(d.clone());
                                }
                                exit = true;
                            }
                            exit |= ui.button("Cancel").clicked();
                            ui.small(format!("{} characters", d.body.chars().count()));
                        });
                        if exit {
                            hub.composing = false;
                            hub.editing = None;
                            hub.draft = Default::default();
                        }
                    }
                    0 if posts.is_empty() => {
                        ui.add_space(52.);
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(58.), Sense::hover());
                            ui.painter().circle_filled(r.center(), 29., p.bg_selected);
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                icon::STACK,
                                FontId::new(27., FontFamily::Name("icons".into())),
                                p.accent_text,
                            );
                            ui.label(RichText::new("Your queue is empty").size(17.).strong());
                            ui.weak("Create a post or start with a community template.");
                            if ui.button("Browse templates").clicked() {
                                hub.tab = 4;
                            }
                        });
                    }
                    0 => {
                        ui.weak("Drafts and approvals stay on this device.");
                        for (i, d) in posts.iter_mut().enumerate().rev() {
                            ui.push_id(i, |ui| {
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(&d.channel);
                                    ui.weak(&d.day);
                                    ui.colored_label(
                                        if d.approved {
                                            p.status_pass
                                        } else {
                                            p.accent_text
                                        },
                                        if d.approved { "Approved" } else { "Draft" },
                                    );
                                });
                                ui.add(Label::new(&d.body).wrap());
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("Edit").clicked() {
                                        hub.editing = Some(i);
                                        hub.draft = d.clone();
                                        hub.composing = true;
                                    }
                                    if ui
                                        .button(if d.approved {
                                            "Move to drafts"
                                        } else {
                                            "Approve"
                                        })
                                        .clicked()
                                    {
                                        d.approved = !d.approved;
                                    }
                                    if ui.button("Copy").clicked() {
                                        ui.ctx().copy_text(d.body.clone());
                                    }
                                });
                            });
                        }
                    }
                    1 => {
                        ui.spacing_mut().item_spacing.y = 5.;
                        for &day in DAYS[1..].iter().chain(&DAYS[..1]) {
                            ui.push_id(day, |ui| {
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.add_sized([91., 26.], Label::new(day).halign(Align::Min));
                                    ui.vertical(|ui| {
                                        let mut empty = true;
                                        for (i, d) in
                                            posts.iter().enumerate().filter(|(_, d)| d.day == day)
                                        {
                                            empty = false;
                                            if ui
                                                .add_enabled(
                                                    !hub.composing,
                                                    Button::new(format!(
                                                        "{}    {}",
                                                        d.channel, d.body
                                                    ))
                                                    .truncate(),
                                                )
                                                .on_hover_text(&d.body)
                                                .clicked()
                                            {
                                                hub.editing = Some(i);
                                                hub.draft = d.clone();
                                                hub.composing = true;
                                                hub.tab = 0;
                                            }
                                        }
                                        if empty
                                            && ui
                                                .add(
                                                    Button::new(
                                                        RichText::new("+  Add post")
                                                            .color(p.fg_secondary)
                                                            .size(12.),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                        {
                                            hub.draft.day = day.into();
                                            hub.tab = 0;
                                            hub.composing = true;
                                        }
                                    });
                                });
                            });
                        }
                    }
                    2 => {
                        ui.weak("Choose a channel and prepare a brief for your team.");
                        ui.horizontal_wrapped(|ui| {
                            for (i, name) in CHANNELS.iter().enumerate() {
                                ui.selectable_value(&mut hub.channel, i, *name);
                            }
                        });
                        editor(
                            ui,
                            &mut hub.source,
                            "Paste an article, release notes or an existing post…",
                        );
                        if ui
                            .add_enabled_ui(!hub.source.trim().is_empty(), |ui| {
                                action(ui, "Open in team chat", p)
                            })
                            .inner
                        {
                            prompt = Some(format!(
                                "Adapt this for {}. Preserve the original facts.\n\n{}",
                                CHANNELS[hub.channel], hub.source
                            ));
                        }
                    }
                    3 => {
                        ui.weak("Set the tone for posts and team briefs.");
                        editor(
                            ui,
                            voice,
                            "Describe your audience, preferred tone and words to avoid…",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.weak("Add a cue");
                            for cue in ["Conversational", "Concise", "Use examples"] {
                                if ui
                                    .add_enabled(!voice.contains(cue), Button::new(cue))
                                    .clicked()
                                {
                                    if !voice.is_empty() {
                                        voice.push('\n');
                                    }
                                    voice.push_str(cue);
                                }
                            }
                        });
                        ui.small("Saved locally as you type.");
                    }
                    _ => {
                        ui.weak("Open a template in team chat to customize it.");
                        for (title, author, text) in TEMPLATES {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(title).size(15.).strong());
                                ui.label(RichText::new(author).size(12.).color(p.accent_text));
                                if ui.button("Use template").clicked() {
                                    prompt = Some(text.to_owned());
                                }
                            });
                            ui.label(RichText::new(text).color(p.fg_secondary).size(13.));
                        }
                    }
                }
            });
        if let Some(mut text) = prompt {
            if !voice.trim().is_empty() {
                text.push_str(&format!("\nVoice guide: {voice}"));
            }
            let draft = &mut self.state.chats.entry(0).or_default().draft;
            if !draft.is_empty() {
                draft.push_str("\n\n");
            }
            draft.push_str(&text);
            self.panel = Some(0);
            self.selected = 0;
        }
    }
}
