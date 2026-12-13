use super::*;
use egui_phosphor::regular as icon;

impl App {
    pub(super) fn about_panel(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.set_width(ui.available_width() - 5.);
        ui.spacing_mut().item_spacing.y = 8.;
        let muted = |text: &str| {
            RichText::new(text.to_owned())
                .size(13.)
                .color(p.fg_secondary)
        };
        let block = || {
            Frame::new()
                .fill(p.bg_card)
                .corner_radius(13)
                .inner_margin(13)
        };
        ui.add_space(3.);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(150., 60.), Sense::hover());
            for (i, offset, size) in [(1, -44., 44.), (2, 44., 44.), (0, 0., 60.)] {
                if let Some(a) = self.state.agents.get(i) {
                    self.renderer.draw_thumbnail(
                        ui,
                        Rect::from_center_size(
                            r.center() + vec2(offset, (60. - size) * 0.45),
                            Vec2::splat(size),
                        ),
                        a.look,
                    );
                }
            }
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(RichText::new("Quel").size(24.).strong());
            ui.label(muted(concat!(
                "Desktop preview   ·   v",
                env!("CARGO_PKG_VERSION")
            )));
        });
        ui.add_space(3.);
        block().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::DESKTOP)
                        .family(FontFamily::Name("icons".into()))
                        .size(18.)
                        .color(p.accent_text),
                );
                ui.strong("Local workspace");
            });
            ui.label(muted(
                "Chat replies are simulated. No model or cloud service is connected.",
            ));
            ui.separator();
            let mode = if self.state.mode == UiMode::Alive {
                "Animated"
            } else {
                "Low memory"
            };
            let platform = format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH);
            for (key, val) in [
                ("Agents", self.state.agents.len().to_string()),
                ("Default model", MODELS[self.state.default_model].to_owned()),
                ("Performance", mode.to_owned()),
                ("Platform", platform),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(muted(key));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(val).size(13.));
                    });
                });
            }
        });
        ui.add_space(3.);
        block().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::COMMAND)
                        .family(FontFamily::Name("icons".into()))
                        .color(p.accent_text),
                );
                ui.strong("Quick guide");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(muted("BASICS"));
                });
            });
            ui.add_space(5.);
            for (glyph, key, detail) in [
                (icon::CURSOR, "Hover", "Show mascot actions"),
                (icon::ARROWS_OUT_CARDINAL, "Drag", "Move a mascot"),
                (icon::MOUSE_RIGHT_CLICK, "Right-click", "Edit an agent"),
                (icon::AT, "@name", "Mention an agent in chat"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(glyph)
                            .family(FontFamily::Name("icons".into()))
                            .size(15.)
                            .color(p.accent_text),
                    );
                    ui.add_sized(
                        [84., 22.],
                        Label::new(RichText::new(key).size(12.).strong()).halign(Align::Min),
                    );
                    ui.add(Label::new(muted(detail)).wrap());
                });
            }
        });
        ui.add_space(3.);
        block().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::FLAG)
                        .family(FontFamily::Name("icons".into()))
                        .color(p.accent_text),
                );
                ui.strong("Beta build");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(muted("SETUP"));
                });
            });
            ui.label(muted(
                "Lab, AgentTube, and REA Studio are disabled in this beta.",
            ));
            ui.add_space(4.);
            if ui.button("Replay setup").clicked() {
                self.replay_setup();
            }
        });
        ui.separator();
        ui.columns(2, |cols| {
            for (i, label) in ["Settings", "Quit Quel"].into_iter().enumerate() {
                let col = &mut cols[i];
                let color = if i == 0 {
                    p.fg_primary
                } else {
                    p.status_danger
                };
                if col
                    .add_sized(
                        [col.available_width(), 32.],
                        Button::new(RichText::new(label).color(color))
                            .corner_radius(9)
                            .fill(p.bg_card),
                    )
                    .clicked()
                {
                    if i == 0 {
                        self.panel = Some(6);
                    } else {
                        self.quit = true;
                    }
                }
            }
        });
    }
}
