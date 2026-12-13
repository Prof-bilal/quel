use super::*;
use egui_phosphor::regular as icon;

pub(super) struct Setup {
    step: usize,
}

pub(super) fn home_panel(home: Home) -> usize {
    match home {
        Home::Social => 5,
        Home::Chat => 0,
        Home::Board => BOARD,
    }
}

fn card_option(
    ui: &mut Ui,
    p: design::Palette,
    glyph: &str,
    title: &str,
    detail: &str,
    selected: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(w, 86.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, title));
    let painter = ui.painter();
    painter.rect(
        rect,
        13,
        if selected { p.bg_selected } else { p.bg_card },
        Stroke::new(
            1_f32,
            if selected {
                p.border_focus
            } else {
                p.border_default
            },
        ),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(rect.left_center() + vec2(30., 0.), Vec2::splat(36.));
    painter.rect_filled(icon_rect, 10, p.bg_elevated);
    painter.text(
        icon_rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(19., FontFamily::Name("icons".into())),
        if selected {
            p.accent_text
        } else {
            p.fg_secondary
        },
    );
    painter.text(
        rect.left_top() + vec2(60., 20.),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(14.5),
        p.fg_primary,
    );
    painter.text(
        rect.left_top() + vec2(60., 42.),
        Align2::LEFT_TOP,
        detail,
        FontId::proportional(12.5),
        p.fg_secondary,
    );
    painter.text(
        rect.right_center() - vec2(22., 0.),
        Align2::CENTER_CENTER,
        if selected { "✓" } else { "" },
        FontId::proportional(15.),
        p.accent_text,
    );
    response.clicked()
}

fn heading(ui: &mut Ui, p: design::Palette, title: &str, detail: &str) {
    ui.label(RichText::new(title).size(24.).strong().color(p.fg_primary));
    ui.add_space(4.);
    ui.label(RichText::new(detail).size(13.5).color(p.fg_secondary));
    ui.add_space(14.);
}

impl App {
    fn beta_preferences(&self) -> settings::Preferences {
        settings::Preferences {
            home: self.state.home.unwrap_or_default(),
            mode: self.state.mode,
            model: self.state.default_model,
        }
    }

    fn start_onboarding(&mut self) {
        self.preferences = self.beta_preferences();
        self.setup = Some(Setup { step: 0 });
        self.panel = None;
        self.editor = None;
        self.quick = None;
        self.error.clear();
    }

    pub(super) fn replay_setup(&mut self) {
        self.start_onboarding();
    }

    fn finish_onboarding(&mut self, providers: bool) {
        let prefs = self.preferences;
        self.state.home = Some(prefs.home);
        self.state.default_model = prefs.model.min(MODELS.len() - 1);
        if self.state.mode != prefs.mode {
            self.switch_mode = Some(prefs.mode);
        }
        self.setup = None;
        self.panel = if providers {
            Some(4)
        } else {
            Some(home_panel(prefs.home))
        };
        if providers {
            self.provider_dialog = false;
        }
        self.error.clear();
        self.persist();
    }

    pub(super) fn setup_screen(&mut self, ctx: &Context) {
        let p = self.palette;
        let low = self.state.mode == UiMode::Low || self.state.reduced;
        let step = self.setup.as_ref().map_or(0, |s| s.step);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.finish_onboarding(false);
            return;
        }

        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                if !self.overlay {
                    ui.painter().rect_filled(screen, 0, p.bg_canvas);
                }
                let size = vec2(
                    (screen.width() - 36.).min(560.),
                    (screen.height() - 36.).min(620.),
                );
                let rect = Rect::from_center_size(screen.center(), size);
                self.regions.push(rect);
                card(ui, rect, 18, p, low);
                let mut inner = child(ui, "beta-setup", rect.shrink(24.));
                let ui = &mut inner;
                ui.set_clip_rect(rect.shrink(24.));
                ui.spacing_mut().item_spacing.y = 9.;

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("QUEL")
                            .monospace()
                            .size(11.)
                            .strong()
                            .color(p.accent_text),
                    );
                    ui.label(RichText::new("BETA").monospace().size(11.).color(p.fg_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} / 3", step + 1))
                                .monospace()
                                .size(11.)
                                .color(p.fg_muted),
                        );
                    });
                });
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    for i in 0..3 {
                        let on = i == step;
                        let (r, _) = ui.allocate_exact_size(vec2(34., 5.), Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            3,
                            if on { p.accent_primary } else { p.border_default },
                        );
                    }
                });
                ui.add_space(10.);

                let scroll_h = (ui.available_height() - 78.).max(140.);
                ScrollArea::vertical()
                    .id_salt("beta-setup-scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 4.);
                        match step {
                            0 => {
                                heading(
                                    ui,
                                    p,
                                    "Choose your first screen",
                                    "Beta keeps the daily surfaces simple: social planning, team chat, and the org board.",
                                );
                                for (home, glyph, title, detail) in [
                                    (
                                        Home::Social,
                                        icon::SHARE_NETWORK,
                                        "Social Hub",
                                        "Draft, approve and schedule posts.",
                                    ),
                                    (
                                        Home::Chat,
                                        icon::SQUARES_FOUR,
                                        "Team chat",
                                        "Talk with your desktop agents.",
                                    ),
                                    (
                                        Home::Board,
                                        icon::KANBAN,
                                        "Org Board",
                                        "Plan work and review handoffs.",
                                    ),
                                ] {
                                    if card_option(
                                        ui,
                                        p,
                                        glyph,
                                        title,
                                        detail,
                                        self.preferences.home == home,
                                    ) {
                                        self.preferences.home = home;
                                    }
                                }
                            }
                            1 => {
                                heading(
                                    ui,
                                    p,
                                    "Pick a performance mode",
                                    "Both modes keep the same layout. Low mode trades animation for memory.",
                                );
                                for (mode, glyph, title, detail) in [
                                    (
                                        UiMode::Alive,
                                        icon::SPARKLE,
                                        "Animated",
                                        "Smooth mascots and panel motion.",
                                    ),
                                    (
                                        UiMode::Low,
                                        icon::LEAF,
                                        "Low memory",
                                        "Static mascots, instant panels.",
                                    ),
                                ] {
                                    if card_option(
                                        ui,
                                        p,
                                        glyph,
                                        title,
                                        detail,
                                        self.preferences.mode == mode,
                                    ) {
                                        self.preferences.mode = mode;
                                    }
                                }
                            }
                            _ => {
                                heading(
                                    ui,
                                    p,
                                    "Set the default model",
                                    "Beta replies are simulated locally. Providers can be connected later from Settings.",
                                );
                                for (model, glyph, title, detail) in [
                                    (0, icon::CPU, "Llama 3.2", "Local-style default"),
                                    (1, icon::BRAIN, "Claude Sonnet", "Balanced reasoning"),
                                    (2, icon::CHAT_CIRCLE, "GPT-4o", "Fast general tasks"),
                                    (3, icon::GLOBE, "Gemini Pro", "Multimodal default"),
                                ] {
                                    if card_option(
                                        ui,
                                        p,
                                        glyph,
                                        title,
                                        detail,
                                        self.preferences.model == model,
                                    ) {
                                        self.preferences.model = model;
                                    }
                                }
                            }
                        }
                    });

                ui.add_space(8.);
                ui.separator();
                ui.add_space(4.);
                let mut back = false;
                let mut next = false;
                let mut finish = false;
                let mut skip = false;
                let mut providers = false;
                ui.horizontal(|ui| {
                    if step > 0 {
                        back = ui.button("Back").clicked();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if step == 2 {
                            providers = ui.button("Connect providers").clicked();
                            finish = ui
                                .add(
                                    Button::new(RichText::new("Enter Quel").strong().color(p.accent_on_primary))
                                        .fill(p.accent_primary)
                                        .corner_radius(9)
                                        .min_size(vec2(112., 34.)),
                                )
                                .clicked();
                        } else {
                            next = ui
                                .add(
                                    Button::new(RichText::new("Continue").strong().color(p.accent_on_primary))
                                        .fill(p.accent_primary)
                                        .corner_radius(9)
                                        .min_size(vec2(112., 34.)),
                                )
                                .clicked();
                        }
                        skip = ui.button("Skip setup").clicked();
                    });
                });

                if back {
                    if let Some(s) = self.setup.as_mut() {
                        s.step = s.step.saturating_sub(1);
                    }
                }
                if next {
                    if let Some(s) = self.setup.as_mut() {
                        s.step = (s.step + 1).min(2);
                    }
                }
                if finish {
                    self.finish_onboarding(false);
                }
                if providers {
                    self.finish_onboarding(true);
                }
                if skip {
                    self.finish_onboarding(false);
                }
            });
    }
}
