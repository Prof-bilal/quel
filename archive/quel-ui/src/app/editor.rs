use super::*;
use egui_phosphor::regular as icon;

fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).size(13.).strong());
}

fn select(ui: &mut Ui, label: &str, index: &mut usize, choices: &[&str]) {
    caption(ui, label);
    ComboBox::from_id_salt(label)
        .width(ui.available_width())
        .truncate()
        .show_index(ui, index, choices.len(), |i| choices[i]);
}

fn profile(ui: &mut Ui, a: &mut Agent, catalog: &[CustomSkill], enabled: &[bool], hint: Color32) {
    caption(ui, "Name");
    ui.add(
        TextEdit::singleline(&mut a.name)
            .hint_text(RichText::new("e.g. Nova").color(hint))
            .char_limit(24)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(11, 10)),
    );
    ui.add_space(7.);
    caption(ui, "Role");
    ui.add(
        TextEdit::singleline(&mut a.role)
            .hint_text(RichText::new("e.g. Research assistant").color(hint))
            .char_limit(55)
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(11, 10)),
    );
    ui.add_space(7.);
    ui.columns(2, |cols| {
        caption(&mut cols[0], "Model");
        ComboBox::from_id_salt("Model")
            .width(cols[0].available_width())
            .selected_text(MODELS[a.model])
            .show_ui(&mut cols[0], |ui| {
                for (i, name) in MODELS.iter().enumerate() {
                    if enabled[i] {
                        ui.selectable_value(&mut a.model, i, *name);
                    }
                }
            });
        caption(&mut cols[1], "Skill");
        skills::picker(&mut cols[1], a, catalog);
    });
    ui.add_space(7.);
    caption(ui, "Instructions");
    ui.add(
        TextEdit::multiline(&mut a.prompt)
            .desired_rows(5)
            .margin(Margin::symmetric(11, 10))
            .desired_width(f32::INFINITY)
            .hint_text(
                RichText::new("What should this agent do? How should it respond?").color(hint),
            )
            .char_limit(2000),
    );
}

impl App {
    pub(super) fn editor_fields(&mut self, ui: &mut Ui, a: &mut Agent, t: f64) {
        let p = self.palette;
        let height = (ui.available_height() - ui.spacing().item_spacing.y - 40.).max(60.);
        ScrollArea::vertical()
            .id_salt(("agent-editor", a.id, self.appearance))
            .max_height(height)
            .min_scrolled_height(40.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 3.).max(120.));
                ui.spacing_mut().item_spacing = vec2(10., 6.);
                ui.spacing_mut().button_padding = vec2(10., 6.);
                ui.spacing_mut().interact_size.y = 36.;
                ui.spacing_mut().combo_width = 60.;
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.corner_radius = CornerRadius::same(10);
                widgets.hovered.corner_radius = CornerRadius::same(10);
                widgets.active.corner_radius = CornerRadius::same(10);
                widgets.inactive.bg_fill = p.bg_card;
                widgets.inactive.weak_bg_fill = p.bg_card;
                ui.visuals_mut().text_edit_bg_color = Some(p.bg_card);

                self.preview(ui, &mut a.look, t);
                ui.add_space(5.);
                let (tabs, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
                ui.painter().rect_filled(tabs, 12, p.bg_canvas);
                let inner = tabs.shrink(4.);
                for (right, title) in [(false, "Profile"), (true, "Appearance")] {
                    let size = vec2(inner.width() / 2., inner.height());
                    let r = Rect::from_min_size(
                        inner.min + vec2(if right { size.x } else { 0. }, 0.),
                        size,
                    );
                    let b = ui
                        .interact(r, ui.id().with(title), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if b.clicked() {
                        self.appearance = right;
                    }
                    let selected = self.appearance == right;
                    if selected || b.hovered() {
                        ui.painter().rect_filled(
                            r,
                            9,
                            if selected { p.bg_elevated } else { p.bg_hover },
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        title,
                        FontId::proportional(14.),
                        if selected {
                            p.fg_primary
                        } else {
                            p.fg_secondary
                        },
                    );
                }
                ui.add_space(7.);
                if self.appearance {
                    self.look_controls(ui, &mut a.look);
                } else {
                    profile(
                        ui,
                        a,
                        &self.state.skills,
                        &self.state.enabled,
                        p.fg_secondary,
                    );
                    if a.id > 3 && a.id != self.state.next && !self.delete {
                        ui.add_space(3.);
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Remove agent…")
                                        .color(p.status_danger)
                                        .size(13.),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.delete = true;
                        }
                    }
                }
            });
    }

    fn preview(&mut self, ui: &mut Ui, look: &mut Look, t: f64) {
        let p = self.palette;
        let (r, drag) = ui.allocate_exact_size(vec2(ui.available_width(), 146.), Sense::drag());
        let tint = shade(look.color);
        let center = r.center();
        let base = p.bg_card.lerp_to_gamma(tint, 0.055);
        ui.painter().rect_filled(r, 15, base);
        for (radius, mix) in [(67., 0.045), (54., 0.09)] {
            ui.painter()
                .circle_filled(center, radius, base.lerp_to_gamma(tint, mix));
        }
        if self.state.mode == UiMode::Alive {
            self.angle += drag.drag_delta().x * 0.019;
            drag.on_hover_cursor(CursorIcon::Grab)
                .on_hover_text("Drag to rotate");
        }
        self.renderer.draw(
            ui,
            Rect::from_center_size(center, Vec2::splat(125.)),
            *look,
            self.angle,
            if self.state.reduced { 0. } else { t as f32 },
            false,
        );
        for (index, hint) in ["Randomize appearance", "Reset appearance"]
            .into_iter()
            .enumerate()
        {
            let c = r.right_top() + vec2(-25., 25. + index as f32 * 36.);
            let b = ui
                .interact(
                    Rect::from_center_size(c, Vec2::splat(31.)),
                    ui.id().with(hint),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(hint);
            ui.painter()
                .circle_filled(c, 15., if b.hovered() { p.bg_hover } else { p.bg_panel });
            if index == 0 {
                ui.painter().text(
                    c,
                    Align2::CENTER_CENTER,
                    icon::SHUFFLE,
                    FontId::proportional(17.),
                    p.fg_primary,
                );
            } else {
                let stroke = Stroke::new(1.6_f32, p.fg_primary);
                let arc = (0..=24)
                    .map(|i| c + Vec2::angled(-2.8 + i as f32 * 0.22) * 6.)
                    .collect();
                ui.painter().add(Shape::line(arc, stroke));
                ui.painter().add(Shape::line(
                    vec![c - vec2(6., 7.), c - vec2(6., 2.), c - vec2(1., 2.)],
                    stroke,
                ));
            }
            if b.clicked() {
                self.angle = 0.;
                *look = if index == 0 {
                    let mut rng = rand::thread_rng();
                    Look {
                        shape: rng.gen_range(0..SHAPES.len()),
                        color: COLORS[rng.gen_range(0..COLORS.len())],
                        hat: rng.gen_range(0..HATS.len()),
                        eyes: rng.gen_range(0..EYES.len()),
                        prop: rng.gen_range(0..PROPS.len()),
                        mood: rng.gen_range(0..MOODS.len()),
                    }
                } else {
                    preset(3)
                };
            }
        }
    }

    fn look_controls(&self, ui: &mut Ui, look: &mut Look) {
        let p = self.palette;
        caption(ui, "Preset");
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 59.), Sense::hover());
        let w = (strip.width() - 18.) / 4.;
        for (i, name) in ["Core", "Scout", "Builder", "Studio"].iter().enumerate() {
            let r = Rect::from_min_size(
                strip.min + vec2((w + 6.) * i as f32, 0.),
                vec2(w, strip.height()),
            );
            let b = ui
                .interact(r, ui.id().with(("preset", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if b.clicked() {
                *look = preset(i);
            }
            let active = *look == preset(i);
            ui.painter().rect(
                r,
                11,
                if active {
                    p.bg_selected
                } else if b.hovered() {
                    p.bg_hover
                } else {
                    p.bg_card
                },
                Stroke::new(
                    1_f32,
                    if active {
                        p.border_focus
                    } else {
                        p.border_default
                    },
                ),
                StrokeKind::Inside,
            );
            self.renderer.draw_thumbnail(
                ui,
                Rect::from_center_size(r.center_top() + vec2(0., 20.), Vec2::splat(34.)),
                preset(i),
            );
            ui.painter().text(
                r.center_bottom() - vec2(0., 13.),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(12.),
                p.fg_primary,
            );
        }
        ui.add_space(5.);
        caption(ui, "Color");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            for (i, color) in COLORS.into_iter().enumerate() {
                let (r, b) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
                let b = b.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(
                    [
                        "Gold", "Mint", "Lilac", "Coral", "Pink", "Sky", "Lime", "Ivory",
                    ][i],
                );
                if b.clicked() {
                    look.color = color;
                }
                ui.painter().circle_filled(r.center(), 10., shade(color));
                if look.color == color || b.hovered() {
                    ui.painter().circle_stroke(
                        r.center(),
                        12.5,
                        Stroke::new(
                            1.5_f32,
                            if look.color == color {
                                p.fg_primary
                            } else {
                                p.fg_muted
                            },
                        ),
                    );
                }
            }
            ui.color_edit_button_srgb(&mut look.color)
                .on_hover_text("Custom color");
        });
        ui.add_space(4.);
        ui.columns(2, |cols| {
            select(&mut cols[0], "Shape", &mut look.shape, &SHAPES);
            select(&mut cols[1], "Expression", &mut look.mood, &MOODS);
        });
        ui.add_space(4.);
        ui.columns(2, |cols| {
            select(&mut cols[0], "Headwear", &mut look.hat, &HATS);
            select(&mut cols[1], "Eyewear", &mut look.eyes, &EYES);
        });
        ui.add_space(4.);
        select(ui, "Prop", &mut look.prop, &PROPS);
    }
}
