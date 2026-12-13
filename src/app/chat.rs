use super::*;

pub(super) fn send_button(ui: &mut Ui, rect: Rect, ready: bool, p: design::Palette) -> Response {
    let send = ui
        .put(
            rect,
            Button::new("")
                .sense(if ready {
                    Sense::click()
                } else {
                    Sense::hover()
                })
                .fill(if ready {
                    p.accent_primary
                } else {
                    p.bg_elevated
                })
                .corner_radius(18),
        )
        .on_hover_text("Send task (Enter)");
    let c = send.rect.center();
    let stroke = Stroke::new(
        2_f32,
        if ready {
            p.accent_on_primary
        } else {
            p.fg_secondary
        },
    );
    let tip = c - vec2(0., 7.);
    ui.painter().line_segment([tip, c + vec2(0., 7.)], stroke);
    ui.painter().add(Shape::line(
        vec![c - vec2(6., 1.), tip, c + vec2(6., -1.)],
        stroke,
    ));

    send
}

impl App {
    pub(super) fn chat_header(&mut self, ui: &mut Ui) -> bool {
        let p = self.palette;
        let Some(a) = self.state.agents.iter().find(|a| a.id == self.selected) else {
            return false;
        };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
        let avatar = Rect::from_center_size(row.left_center() + vec2(21., 0.), Vec2::splat(42.));
        ui.painter()
            .circle_filled(avatar.center(), 21., p.bg_elevated);
        self.renderer.draw_thumbnail(ui, avatar.shrink(2.), a.look);
        let mut title = child(
            ui,
            "chat-title",
            Rect::from_min_max(row.min + vec2(52., 0.), row.max - vec2(76., 0.)),
        );
        title.spacing_mut().item_spacing.y = 2.;
        title.add(Label::new(RichText::new(&a.name).size(18.).strong()).truncate());
        title.add(
            Label::new(
                RichText::new(format!("{}  ·  Demo", MODELS[a.model]))
                    .size(12.)
                    .color(p.fg_secondary),
            )
            .truncate(),
        );
        let mut controls = child(ui, "chat-controls", row);
        controls.spacing_mut().button_padding = Vec2::ZERO;
        let mut action = |offset, icon: &str, label: &str| {
            let r = Rect::from_center_size(row.right_center() - vec2(offset, 0.), Vec2::splat(32.));
            controls
                .put(
                    r,
                    Button::new(RichText::new(icon).size(18.).color(p.fg_secondary))
                        .fill(p.bg_elevated)
                        .stroke(Stroke::NONE)
                        .corner_radius(16),
                )
                .on_hover_text(label)
                .clicked()
        };
        let edit = action(54., egui_phosphor::regular::PENCIL_SIMPLE, "Edit agent");
        if action(16., egui_phosphor::regular::X, "Close chat") {
            self.panel = None;
            self.error.clear();
        }
        edit
    }
    pub(super) fn chat(&mut self, ui: &mut Ui, t: f64) {
        let channel = self.selected;
        let agents = &self.state.agents;
        let direct = agents.iter().find(|a| a.id == channel);
        let p = self.palette;
        if direct.is_none() {
            ui.colored_label(
                p.fg_secondary,
                format!("{} agents  ·  Local demo", agents.len()),
            );
        }
        ui.separator();
        let rows = self.activity(channel);
        let thread = self.state.chats.entry(channel).or_default();
        let mut to = None;
        let mentions = mentions::Picker::new(agents, &thread.draft, &self.renderer, p);
        let bar_height = 86.;
        let gap = ui.spacing().item_spacing.y;
        let available = ui.available_height() - bar_height - gap;
        let list_height = mentions.height().min((available - 32. - gap).max(0.));
        let reserve = if list_height > 0. {
            list_height + gap
        } else {
            0.
        };
        let work_height =
            mentions::Picker::activity_height(&rows).min((available - reserve - 32. - gap).max(0.));
        let height = (available
            - reserve
            - if work_height > 0. {
                work_height + gap
            } else {
                0.
            })
        .max(0.);
        ScrollArea::vertical()
            .id_salt(("messages", channel))
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                ui.add_space(5.);
                for (i, m) in thread.messages.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        let width = ui.available_width();
                        if m.from == 0 {
                            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                ui.add_space(6.);
                                Frame::new()
                                    .fill(if p.is_dark {
                                        Color32::from_rgb(46, 69, 108)
                                    } else {
                                        p.bg_selected
                                    })
                                    .inner_margin(Margin::symmetric(13, 9))
                                    .corner_radius(CornerRadius {
                                        se: 5,
                                        ..CornerRadius::same(15)
                                    })
                                    .show(ui, |ui| {
                                        ui.set_max_width(width * 0.72);
                                        ui.add(
                                            Label::new(
                                                RichText::new(&m.body)
                                                    .size(14.)
                                                    .color(p.fg_primary),
                                            )
                                            .wrap(),
                                        );
                                    });
                            });
                        } else {
                            let agent = agents.iter().find(|a| a.id == m.from);
                            Frame::new()
                                .fill(if p.is_dark { p.bg_elevated } else { p.bg_hover })
                                .corner_radius(CornerRadius {
                                    nw: 5,
                                    ..CornerRadius::same(16)
                                })
                                .inner_margin(Margin::symmetric(13, 10))
                                .show(ui, |ui| {
                                    ui.set_width((width - 48.).max(90.));
                                    if let Some(a) = agent {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.;
                                            let (r, b) = ui.allocate_exact_size(
                                                Vec2::splat(24.),
                                                Sense::click(),
                                            );
                                            self.renderer.draw_thumbnail(ui, r, a.look);
                                            let name = RichText::new(&a.name)
                                                .size(13.)
                                                .strong()
                                                .color(if p.is_dark {
                                                    shade(a.look.color)
                                                } else {
                                                    p.accent_text
                                                });
                                            if ui
                                                .add(
                                                    Label::new(name)
                                                        .truncate()
                                                        .sense(Sense::click()),
                                                )
                                                .clicked()
                                                || b.clicked()
                                            {
                                                to = Some(a.id);
                                            }
                                        });
                                    }
                                    ui.add(
                                        Label::new(
                                            RichText::new(&m.body).size(14.).color(p.fg_primary),
                                        )
                                        .wrap(),
                                    );
                                    if !m.trace.is_empty() {
                                        ui.spacing_mut().interact_size.y = 19.;
                                        ui.collapsing(
                                            RichText::new(if m.trace.contains("\n\nStack · ") {
                                                "Task activity · Stack attached"
                                            } else {
                                                "Task activity"
                                            })
                                            .size(12.)
                                            .color(p.fg_secondary),
                                            |ui| {
                                                ui.add(
                                                    Label::new(
                                                        RichText::new(&m.trace)
                                                            .size(12.)
                                                            .color(p.fg_secondary),
                                                    )
                                                    .wrap(),
                                                );
                                            },
                                        );
                                    }
                                });
                        }
                        ui.add_space(3.);
                    });
                }
            });
        if work_height > 10. {
            let (area, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), work_height), Sense::hover());
            mentions.activity(ui, area, &rows, self.state.reduced);
        }
        let input = Id::new(("composer", channel));
        let completed = if list_height > 0. {
            let (list, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), list_height), Sense::hover());
            mentions.show(ui, list, input, &mut self.cursor, &mut thread.draft)
        } else {
            false
        };
        let mut send = ui.memory(|m| m.has_focus(input))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), bar_height), Sense::hover());
        let focused = ui.memory(|m| m.has_focus(input));
        ui.painter().rect(
            bar,
            19,
            p.bg_card,
            Stroke::new(
                1_f32,
                if focused {
                    p.border_focus
                } else {
                    p.border_strong
                },
            ),
            StrokeKind::Inside,
        );
        let field = Rect::from_min_max(bar.min + vec2(14., 7.), bar.max - vec2(14., 39.));
        let mut draft_ui = child(ui, "chat-draft", field);
        let mut layout = mentions::layout(agents, p, true);
        let output = ScrollArea::vertical()
            .id_salt(("draft", channel))
            .max_height(field.height())
            .auto_shrink([false, false])
            .show(&mut draft_ui, |ui| {
                TextEdit::multiline(&mut thread.draft)
                    .id(input)
                    .layouter(&mut layout)
                    .frame(false)
                    .margin(0)
                    .desired_rows(1)
                    .char_limit(4000)
                    .desired_width(field.width())
                    .min_size(field.size())
                    .vertical_align(Align::Center)
                    .hint_text(if let Some(a) = direct {
                        format!("Message {}…", a.name)
                    } else {
                        "Ask the team or @mention…".into()
                    })
                    .show(ui)
            })
            .inner;
        mentions.finish_edit(&mut draft_ui, output, completed);
        drop(layout);
        let button = Rect::from_center_size(
            pos2(bar.right() - 27., bar.bottom() - 25.),
            Vec2::splat(36.),
        );
        send |= send_button(ui, button, !thread.draft.trim().is_empty(), p).clicked();
        let send = send && !thread.draft.trim().is_empty();
        let mut model = direct
            .map(|a| a.model)
            .or(thread.team_model)
            .unwrap_or(self.state.default_model);
        if self.model_picker.show(
            ui,
            bar,
            channel,
            &mut model,
            &mut thread.effort,
            p,
            &self.state.enabled,
        ) {
            if let Some(a) = self.state.agents.iter_mut().find(|a| a.id == channel) {
                a.model = model;
            } else {
                thread.team_model = Some(model);
            }
            ui.memory_mut(|m| m.request_focus(input));
            ui.ctx().request_repaint();
        }
        if send {
            self.send_draft(channel, t);
            ui.memory_mut(|m| m.request_focus(input));
            ui.ctx().request_repaint();
        }
        if let Some(id) = to {
            self.open(id);
        }
    }
}
