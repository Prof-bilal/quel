use super::*;
const BRANDS: [&str; 4] = ["Ollama", "Claude", "Codex", "Gemini"];
const SOURCES: [(&str, &str, &str); 5] = [
    ("Ollama", "ollama", "http://localhost:11434/v1"),
    ("Llama.cpp", "llama", "http://localhost:8080/v1"),
    ("OmniRoute", "omniroute", ""),
    ("FreeLLM", "freellm", ""),
    ("Custom OpenAI-compatible", "", ""),
];

impl App {
    pub(super) fn providers(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.spacing_mut().item_spacing.y = 9.;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Model access").color(p.fg_secondary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new("Scan PC for agents")
                            .corner_radius(9)
                            .min_size(vec2(0., 30.)),
                    )
                    .clicked()
                {
                    self.scan_results = Some(scan_local_runtimes());
                }
            });
        });
        for i in [1, 2, 3, 0] {
            let usage = [8, 37, 61, 21][i];
            let accent = [
                p.fg_primary,
                Color32::from_rgb(239, 138, 98),
                Color32::from_rgb(105, 181, 255),
                Color32::from_rgb(181, 150, 255),
            ][i];
            let w = ui.available_width() - 6.;
            let (r, response) = ui.allocate_exact_size(vec2(w, 93.), Sense::click());
            let paint = ui.painter();
            let hover = response.hovered();
            paint.rect(
                r,
                14,
                if hover { p.bg_hover } else { p.bg_card },
                Stroke::new(1_f32, if hover { accent } else { p.border_default }),
                StrokeKind::Inside,
            );
            let pos = |x, y| r.min + vec2(x, y);
            paint.rect_filled(
                Rect::from_min_size(pos(13., 12.), vec2(38., 38.)),
                11,
                accent.linear_multiply(0.12),
            );
            paint.image(
                self.icons[8 + i].id(),
                Rect::from_min_size(pos(19., 18.), vec2(26., 26.)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                accent,
            );
            let count = (0..MODELS.len())
                .filter(|&j| MODEL_PROVIDER[j] == i && self.state.enabled[j])
                .count();
            let default = MODEL_PROVIDER[self.state.default_model] == i;
            for (x, y, align, label, size, color) in [
                (
                    62.,
                    21.,
                    Align2::LEFT_CENTER,
                    BRANDS[i].to_string(),
                    16.,
                    p.fg_primary,
                ),
                (
                    62.,
                    42.,
                    Align2::LEFT_CENTER,
                    format!("{count} of 4 models enabled"),
                    12.,
                    p.fg_secondary,
                ),
                (
                    w - 15.,
                    27.,
                    Align2::RIGHT_CENTER,
                    if default { "Default  ›" } else { "›" }.into(),
                    if default { 13. } else { 20. },
                    if default { accent } else { p.fg_secondary },
                ),
                (
                    14.,
                    66.,
                    Align2::LEFT_CENTER,
                    "Simulated usage".into(),
                    11.,
                    p.fg_secondary,
                ),
                (
                    w - 14.,
                    66.,
                    Align2::RIGHT_CENTER,
                    format!("{usage}%"),
                    12.,
                    p.fg_primary,
                ),
            ] {
                paint.text(pos(x, y), align, label, FontId::proportional(size), color);
            }
            for (fraction, color) in [(1., p.border_default), (usage as f32 / 100., accent)] {
                paint.rect_filled(
                    Rect::from_min_size(pos(14., 78.), vec2((w - 28.) * fraction, 4.)),
                    2,
                    color,
                );
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.provider_models = Some(i);
            }
        }
        for (i, e) in self.state.endpoints.iter().enumerate() {
            if ui
                .add_sized(
                    [ui.available_width() - 6., 44.],
                    Button::new(format!("{}   ·   {}", e.name, e.label)).truncate(),
                )
                .clicked()
            {
                self.draft = e.clone();
                self.provider_setup = Some(i);
            }
        }
        if primary(ui, "+  Connect another provider").clicked() {
            self.provider_dialog = true;
        }
        let family = MODEL_PROVIDER[self.state.default_model];
        if self.provider_row(
            ui,
            Some(family),
            "Workspace default",
            MODELS[self.state.default_model],
            "Change",
            icon::STAR,
        ) {
            self.provider_models = Some(family);
        }
    }

    fn provider_row(
        &self,
        ui: &mut Ui,
        brand: Option<usize>,
        title: &str,
        detail: &str,
        action: &str,
        glyph: &str,
    ) -> bool {
        let p = self.palette;
        let active = action != "Found";
        let (r, res) = ui.allocate_exact_size(
            vec2(ui.available_width(), 56.),
            if active {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let paint = ui.painter();
        let accent = match brand {
            Some(1) => Color32::from_rgb(239, 138, 98),
            Some(2) => Color32::from_rgb(105, 181, 255),
            Some(3) => Color32::from_rgb(181, 150, 255),
            Some(_) => p.fg_primary,
            None => p.accent_text,
        };
        paint.rect_filled(
            r,
            11,
            if active && res.hovered() {
                p.bg_hover
            } else {
                p.bg_card
            },
        );
        let center = r.left_center() + vec2(27., 0.);
        paint.rect_filled(
            Rect::from_center_size(center, Vec2::splat(34.)),
            10,
            accent.linear_multiply(0.12),
        );
        if let Some(i) = brand {
            paint.image(
                self.icons[8 + i].id(),
                Rect::from_center_size(center, Vec2::splat(22.)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                accent,
            );
        } else {
            paint.text(
                center,
                Align2::CENTER_CENTER,
                glyph,
                FontId::new(20., FontFamily::Name("icons".into())),
                accent,
            );
        }
        let end = paint.text(
            r.right_center() - vec2(13., 0.),
            Align2::RIGHT_CENTER,
            action,
            FontId::proportional(if action == "›" { 22. } else { 12. }),
            if active { p.accent_text } else { p.status_pass },
        );
        let labels =
            paint.with_clip_rect(Rect::from_min_max(r.min, pos2(end.left() - 6., r.bottom())));
        for (y, label, size, color) in [
            (-10., title, 14., p.fg_primary),
            (10., detail, 12., p.fg_secondary),
        ] {
            labels.text(
                r.left_center() + vec2(55., y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(size),
                color,
            );
        }
        active && res.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    pub(super) fn provider_modal(&mut self, ctx: &Context) {
        let setup = self.provider_setup;
        let (title, subtitle, glyph) = if let Some(i) = self.provider_models {
            (
                format!("{} models", BRANDS[i]),
                "Choose which models agents can use.",
                icon::SLIDERS,
            )
        } else if self.scan_results.is_some() {
            (
                "Local agents and runtimes".into(),
                "Commands and model folders found on this PC.",
                icon::DESKTOP,
            )
        } else if setup.is_some() {
            (
                "Configure provider".into(),
                "Local preview · Keys and headers last one session.",
                icon::PLUG,
            )
        } else if self.provider_dialog {
            (
                "Connect a provider".into(),
                "Choose a local runtime or an API gateway.",
                icon::PLUG,
            )
        } else {
            return;
        };
        self.regions.push(ctx.screen_rect());
        let p = self.palette;
        let mut close = false;
        let screen = ctx.screen_rect();
        let id = Id::new(("provider-settings", title.as_str()));
        let modal = Modal::new(id)
            .area(Modal::default_area(id).default_height(screen.height() - 36.))
            .frame(
                Frame::popup(&ctx.style())
                    .fill(p.bg_panel)
                    .inner_margin(19)
                    .corner_radius(18)
                    .stroke(Stroke::new(1_f32, p.border_default)),
            )
            .show(ctx, |ui| {
                ui.set_width((screen.width() - 58.).min(if setup.is_some() { 500. } else { 400. }));
                ui.set_max_height(screen.height() - 58.);
                ui.spacing_mut().item_spacing = vec2(9., 9.);
                ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(9);
                ui.visuals_mut().text_edit_bg_color = Some(p.bg_card);
                ui.horizontal(|ui| {
                    if let Some(i) = self.provider_models {
                        ui.add(
                            Image::new(&self.icons[8 + i])
                                .fit_to_exact_size(Vec2::splat(24.))
                                .tint(p.fg_primary),
                        );
                    } else {
                        ui.label(
                            RichText::new(glyph)
                                .family(FontFamily::Name("icons".into()))
                                .size(23.)
                                .color(p.accent_text),
                        );
                    }
                    ui.label(RichText::new(title).size(18.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.add_sized([27., 27.], Button::new("×")).clicked();
                    });
                });
                ui.label(RichText::new(subtitle).size(13.).color(p.fg_secondary));
                ui.separator();
                let limit = (ui.available_height() - 65.).max(50.);
                ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .max_height(limit)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 7.);
                        if let Some(i) = self.provider_models {
                            for (j, name) in MODELS
                                .iter()
                                .enumerate()
                                .filter(|(j, _)| MODEL_PROVIDER[*j] == i)
                            {
                                let current = self.state.default_model == j;
                                Frame::new()
                                    .fill(if current { p.bg_selected } else { p.bg_card })
                                    .corner_radius(11)
                                    .inner_margin(11)
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(
                                                !current,
                                                Checkbox::new(&mut self.state.enabled[j], *name),
                                            )
                                            .on_disabled_hover_text(
                                                "Select another default first.",
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let label = if current {
                                                        "Default"
                                                    } else {
                                                        "Set default"
                                                    };
                                                    if ui
                                                        .add(
                                                            Button::new(
                                                                RichText::new(label)
                                                                    .size(12.)
                                                                    .color(if current {
                                                                        p.accent_text
                                                                    } else {
                                                                        p.fg_secondary
                                                                    }),
                                                            )
                                                            .min_size(vec2(84., 26.))
                                                            .fill(p.bg_panel),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.state.enabled[j] = true;
                                                        self.state.default_model = j;
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }
                            let fallback = self.state.default_model;
                            for a in &mut self.state.agents {
                                if !self.state.enabled[a.model] {
                                    a.model = fallback;
                                }
                            }
                            for t in self.state.chats.values_mut() {
                                if t.team_model.is_some_and(|j| !self.state.enabled[j]) {
                                    t.team_model = None;
                                }
                            }
                            ui.small(format!(
                                "Agents using a disabled model switch to {}.",
                                MODELS[fallback]
                            ));
                        } else if let Some(found) = &self.scan_results {
                            if found.is_empty() {
                                ui.weak("No supported tools found.");
                            }
                            for item in found {
                                let cmd = item.strip_suffix(" executable");
                                let name = cmd.unwrap_or(item);
                                let brand =
                                    BRANDS.iter().position(|b| b.eq_ignore_ascii_case(name));
                                let label = brand.map(|i| BRANDS[i]).unwrap_or(match name {
                                    "omniroute" => "OmniRoute",
                                    _ => name,
                                });
                                self.provider_row(
                                    ui,
                                    brand,
                                    label,
                                    if cmd.is_some() {
                                        "Command-line tool"
                                    } else {
                                        "Model folder"
                                    },
                                    "Found",
                                    if cmd.is_some() {
                                        icon::TERMINAL
                                    } else {
                                        icon::FOLDER_OPEN
                                    },
                                );
                            }
                        } else if setup.is_some() {
                            let e = &mut self.draft;
                            section(ui, "Provider");
                            ui.columns(2, |c| {
                                field(&mut c[0], "Provider ID", &mut e.id, "my-provider", false);
                                field(&mut c[1], "Display name", &mut e.name, "My provider", false);
                            });
                            field(ui, "Base URL", &mut e.url, "https://example.com/v1", false);
                            section(ui, "Authentication · optional");
                            field(ui, "API key", &mut e.key, "Enter a key", true);
                            field(
                                ui,
                                "Custom header",
                                &mut e.header,
                                "Header name: value",
                                true,
                            );
                            section(ui, "Model");
                            ui.columns(2, |c| {
                                field(&mut c[0], "Model ID", &mut e.model, "llama3.2", false);
                                field(&mut c[1], "Model name", &mut e.label, "Llama 3.2", false);
                            });
                            if self
                                .state
                                .endpoints
                                .iter()
                                .enumerate()
                                .any(|(i, v)| Some(i) != setup && v.id == e.id)
                            {
                                ui.colored_label(
                                    p.status_warn,
                                    "That provider ID is already in use.",
                                );
                            }
                        } else {
                            for (i, (name, key, url)) in SOURCES.into_iter().enumerate() {
                                let (hint, mark) = [
                                    ("Run models on this PC", icon::DESKTOP),
                                    ("Connect a local inference server", icon::CPU),
                                    ("Route requests across providers", icon::TREE_STRUCTURE),
                                    ("Use a FreeLLM endpoint", icon::CLOUD),
                                    ("Enter your own API address", icon::PLUG),
                                ][i];
                                if self.provider_row(
                                    ui,
                                    (i == 0).then_some(0),
                                    name,
                                    hint,
                                    "›",
                                    mark,
                                ) {
                                    self.draft = Endpoint {
                                        id: key.into(),
                                        name: if key.is_empty() {
                                            String::new()
                                        } else {
                                            name.into()
                                        },
                                        url: url.into(),
                                        ..Default::default()
                                    };
                                    self.provider_setup = Some(self.state.endpoints.len());
                                    self.provider_dialog = false;
                                }
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(index) = setup {
                            let e = &self.draft;
                            let valid = [&e.id, &e.name, &e.model, &e.label]
                                .iter()
                                .all(|v| !v.trim().is_empty())
                                && e.url.split_once("://").is_some_and(|(scheme, host)| {
                                    matches!(scheme, "http" | "https")
                                        && !host.is_empty()
                                        && !host.contains(['@', '?', '#', ' '])
                                })
                                && !self
                                    .state
                                    .endpoints
                                    .iter()
                                    .enumerate()
                                    .any(|(i, v)| i != index && v.id == e.id);
                            if ui
                                .add_enabled(valid, action("Save provider", p))
                                .on_disabled_hover_text(
                                    "Enter a unique ID, name, HTTP(S) URL and both model fields.",
                                )
                                .clicked()
                            {
                                if index == self.state.endpoints.len() {
                                    self.state.endpoints.push(e.clone());
                                } else {
                                    self.state.endpoints[index] = e.clone();
                                }
                                close = true;
                            }
                            if index == self.state.endpoints.len()
                                && ui.add_sized([72., 34.], Button::new("Back")).clicked()
                            {
                                self.provider_setup = None;
                                self.provider_dialog = true;
                                self.draft = Default::default();
                            }
                        } else if self.provider_models.is_some() || self.scan_results.is_some() {
                            close |= ui.add(action("Done", p)).clicked();
                            if self.scan_results.is_some()
                                && ui
                                    .add_sized([100., 34.], Button::new("Scan again"))
                                    .clicked()
                            {
                                self.scan_results = Some(scan_local_runtimes());
                            }
                        } else {
                            close |= ui.add_sized([88., 34.], Button::new("Cancel")).clicked();
                        }
                    });
                });
            });
        if close || modal.should_close() {
            self.provider_dialog = false;
            self.provider_setup = None;
            self.provider_models = None;
            self.scan_results = None;
            self.draft = Default::default();
        }
    }
}
use egui_phosphor::regular as icon;
fn action(label: &str, p: design::Palette) -> Button<'static> {
    Button::new(RichText::new(label.to_owned()).color(p.accent_on_primary))
        .fill(p.accent_primary)
        .corner_radius(9)
        .min_size(vec2(104., 34.))
}
fn section(ui: &mut Ui, label: &str) {
    ui.add_space(3.);
    ui.label(
        RichText::new(label)
            .strong()
            .color(ui.visuals().hyperlink_color),
    );
}
fn field(ui: &mut Ui, label: &str, val: &mut String, hint: &str, secret: bool) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.;
        ui.label(RichText::new(label).size(13.));
        ui.add(
            TextEdit::singleline(val)
                .password(secret)
                .hint_text(hint)
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10, 9)),
        );
    });
}
