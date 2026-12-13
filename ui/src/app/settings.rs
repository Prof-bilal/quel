use super::*;
use egui_phosphor::regular as icon;

#[derive(Clone, Copy, Default)]
pub struct Preferences {
    pub home: Home,
    pub mode: UiMode,
    pub model: usize,
}

fn choices(
    ui: &mut Ui,
    p: design::Palette,
    title: &str,
    items: [(&str, &str); 2],
    selected: usize,
) -> bool {
    ui.label(RichText::new(title).size(13.).color(p.fg_secondary));
    let mut changed = false;
    Frame::new()
        .fill(p.bg_canvas)
        .corner_radius(11)
        .inner_margin(4)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 4.) / 2.;
                for (i, (glyph, name)) in items.into_iter().enumerate() {
                    let on = i == selected;
                    let mut text = egui::text::LayoutJob::default();
                    let color = if on { p.fg_primary } else { p.fg_secondary };
                    if w > 116. {
                        text.append(
                            glyph,
                            0.,
                            TextFormat::simple(
                                FontId::new(16., FontFamily::Name("icons".into())),
                                if on { p.accent_text } else { color },
                            ),
                        );
                    }
                    text.append(
                        name,
                        if w > 116. { 7. } else { 0. },
                        TextFormat::simple(FontId::proportional(13.), color),
                    );
                    let btn = Button::new(text)
                        .corner_radius(8)
                        .stroke(Stroke::NONE)
                        .fill(if on {
                            p.bg_elevated
                        } else {
                            Color32::TRANSPARENT
                        })
                        .truncate();
                    if ui.add_sized([w, 33.], btn).clicked() && !on {
                        changed = true;
                    }
                }
            });
        });
    changed
}

fn toggle(ui: &mut Ui, p: design::Palette, label: &str, value: &mut bool) -> bool {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *value, label));
    let painter = ui.painter();
    painter.text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.),
        p.fg_primary,
    );
    let center = rect.right_center() - vec2(19., 0.);
    let track = Rect::from_center_size(center, vec2(36., 21.));
    painter.rect_filled(
        track,
        11,
        if *value {
            p.accent_primary
        } else {
            p.border_strong
        },
    );
    painter.circle_filled(
        center + vec2(if *value { 7.5 } else { -7.5 }, 0.),
        7.5,
        Color32::WHITE,
    );
    if response.hovered() || response.has_focus() {
        painter.rect_stroke(
            track.expand(2.),
            12,
            Stroke::new(1_f32, p.border_focus),
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand).changed()
}

impl App {
    pub(super) fn settings_panel(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.set_width(ui.available_width() - 4.);
        ui.spacing_mut().item_spacing.y = 7.;
        ui.add_space(5.);
        let dark = self.state.theme == ThemeMode::Dark;
        let theme = choices(
            ui,
            p,
            "Appearance",
            [(icon::MOON, "Graphite Dark"), (icon::SUN, "Stone Light")],
            usize::from(!dark),
        );
        if theme {
            self.state.theme = if dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            self.palette = self.theme_watcher.resolve(self.state.theme);
        }
        ui.add_space(6.);
        let alive = self.state.mode == UiMode::Alive;
        if choices(
            ui,
            p,
            "Performance",
            [(icon::SPARKLE, "Animated"), (icon::LEAF, "Low memory")],
            usize::from(!alive),
        ) {
            self.switch_mode = Some(if alive { UiMode::Low } else { UiMode::Alive });
        }
        ui.label(
            RichText::new(if alive {
                "Mascots animate on your desktop."
            } else {
                "Static mascots use less memory."
            })
            .size(12.)
            .color(p.fg_secondary),
        );
        ui.add_space(5.);
        Frame::new()
            .fill(p.bg_card)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 8))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                toggle(ui, p, "Show desktop mascots", &mut self.state.show);
                ui.separator();
                let motion = toggle(ui, p, "Reduce motion", &mut self.state.reduced);
                if theme || motion {
                    design::apply_style(
                        ui.ctx(),
                        self.palette,
                        self.state.mode,
                        self.state.reduced,
                    );
                    self.persist();
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Mascot positions");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(RichText::new("Reset").color(p.accent_text))
                                    .frame(false)
                                    .min_size(vec2(46., 29.)),
                            )
                            .clicked()
                        {
                            for a in &mut self.state.agents {
                                a.pos = position(a.id);
                            }
                        }
                    });
                });
            });
        ui.add_space(7.);
        ui.label(RichText::new("Workspace").size(13.).color(p.fg_secondary));
        Frame::new()
            .fill(p.bg_card)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 8))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                ui.horizontal(|ui| {
                    ui.label("Home");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let names = ["Social Hub", "Chat", "Org Board"];
                        ComboBox::from_id_salt("settings-home")
                            .selected_text(names[self.preferences.home as usize])
                            .show_ui(ui, |ui| {
                                for (i, name) in names.iter().enumerate() {
                                    if ui
                                        .selectable_label(
                                            self.preferences.home as usize == i,
                                            *name,
                                        )
                                        .clicked()
                                    {
                                        self.preferences.home = match i {
                                            1 => Home::Chat,
                                            2 => Home::Board,
                                            _ => Home::Social,
                                        };
                                        self.panel =
                                            Some(onboarding::home_panel(self.preferences.home));
                                        ui.close();
                                    }
                                }
                            });
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Beta").color(p.fg_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Replay setup").clicked() {
                            self.replay_setup();
                        }
                        if ui.button("Reset onboarding").clicked() {
                            self.setup = None;
                            self.preferences = Default::default();
                            self.panel = Some(onboarding::home_panel(Home::Social));
                            self.persist();
                        }
                    });
                });
            });
        ui.add_space(7.);
        ui.columns(2, |cols| {
            for (i, label) in ["Hide Quel", "Quit Quel"].into_iter().enumerate() {
                let col = &mut cols[i];
                let button = Button::new(RichText::new(label).color(if i == 0 {
                    p.fg_primary
                } else {
                    p.status_danger
                }))
                .corner_radius(9)
                .fill(p.bg_card)
                .stroke(Stroke::new(1_f32, p.border_default));
                if col
                    .add_sized([col.available_width(), 34.], button)
                    .clicked()
                {
                    if i == 0 {
                        self.hidden = true;
                        col.ctx().request_repaint();
                    } else {
                        self.quit = true;
                    }
                }
            }
        });
        ui.label(
            RichText::new("After hiding, reopen Quel to show the rail.")
                .size(12.)
                .color(p.fg_secondary),
        );
    }
}
