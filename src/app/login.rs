use super::*;

#[derive(Default)]
pub(super) struct Login {
    step: usize,
    email: String,
    code: [String; 6],
    error: String,
    sent_at: f64,
    started: bool,
    focus_code: bool,
}

impl App {
    fn finish_login(&mut self) {
        if let Some(login) = self.login.take() {
            self.state.login = Some(login.email);
        }
        self.error.clear();
        self.persist();
    }

    pub(super) fn login_screen(&mut self, ctx: &Context) {
        let p = self.palette;
        let low = self.state.mode == UiMode::Low || self.state.reduced;
        let accent_btn = |title: &str| {
            Button::new(RichText::new(title).strong().color(p.accent_on_primary))
                .fill(p.accent_primary)
                .corner_radius(9)
        };

        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let screen = ui.max_rect();
            if !self.overlay {
                ui.painter().rect_filled(screen, 0, p.bg_canvas);
            }
            let step = self.login.as_ref().map_or(0, |l| l.step);
            let preferred = if step == 0 {
                vec2(400., 410.)
            } else {
                vec2(430., 540.)
            };
            let size = vec2(
                (screen.width() - 36.).min(preferred.x),
                (screen.height() - 36.).min(preferred.y),
            );
            let rect = Rect::from_center_size(screen.center(), size);
            self.regions.push(rect);
            card(ui, rect, 18, p, low);
            let mut inner = child(ui, "account-login", rect.shrink(24.));
            let ui = &mut inner;
            ui.set_clip_rect(rect.shrink(24.));
            ui.spacing_mut().item_spacing.y = 8.;

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("QUEL")
                        .monospace()
                        .size(11.)
                        .strong()
                        .color(p.accent_text),
                );
                ui.label(
                    RichText::new("ACCOUNT")
                        .monospace()
                        .size(11.)
                        .color(p.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for i in (0..2).rev() {
                        let (dot, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                        if i == step {
                            ui.painter()
                                .circle_filled(dot.center(), 3.5, p.accent_primary);
                        } else {
                            ui.painter().circle_stroke(
                                dot.center(),
                                3.5,
                                Stroke::new(1.2_f32, p.border_default),
                            );
                        }
                        if i > 0 {
                            ui.add_space(6.);
                        }
                    }
                });
            });
            ui.add_space(14.);

            let look = Look {
                mood: if step == 1 { 1 } else { 0 },
                ..preset(0)
            };
            ui.vertical_centered(|ui| {
                let (mascot_rect, _) = ui.allocate_exact_size(vec2(88., 88.), Sense::hover());
                ui.painter()
                    .circle_filled(mascot_rect.center(), 46., p.bg_elevated);
                self.renderer
                    .draw_thumbnail(ui, mascot_rect.shrink(10.), look);
            });
            ui.add_space(12.);

            let mut back = false;
            let mut verify = false;
            ui.vertical_centered(|ui| {
                if let Some(login) = self.login.as_mut() {
                    if step == 0 {
                        ui.label(
                            RichText::new("Sign in to Quel")
                                .size(20.)
                                .strong()
                                .color(p.fg_primary),
                        );
                        ui.label(
                            RichText::new("Use your email to get a sign-in code.")
                                .size(12.5)
                                .color(p.fg_secondary),
                        );
                        ui.add_space(14.);
                        ui.label(RichText::new("Email").size(12.).color(p.fg_secondary));
                        let w = ui.available_width();
                        let id = Id::new("login-email");
                        let focused = ui.memory(|m| m.has_focus(id));
                        let border = if !login.error.is_empty() {
                            p.status_danger
                        } else if focused {
                            p.border_focus
                        } else {
                            p.border_default
                        };
                        let (field_rect, field_resp) =
                            ui.allocate_exact_size(vec2(w, 44.), Sense::click());
                        if field_resp.clicked() {
                            ui.ctx().memory_mut(|m| m.request_focus(id));
                        }
                        ui.painter().rect(
                            field_rect,
                            9,
                            p.bg_card,
                            Stroke::new(1.2_f32, border),
                            StrokeKind::Inside,
                        );
                        let mut sub = ui.new_child(
                            UiBuilder::new()
                                .id_salt("login-email-field")
                                .max_rect(field_rect.shrink2(vec2(14., 0.)))
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        let edit = sub.add(
                            TextEdit::singleline(&mut login.email)
                                .id(id)
                                .frame(false)
                                .margin(Margin::ZERO)
                                .horizontal_align(Align::Center)
                                .vertical_align(Align::Center)
                                .hint_text("you@example.com")
                                .desired_width(f32::INFINITY),
                        );
                        if !login.started {
                            login.started = true;
                            ui.ctx()
                                .memory_mut(|m| m.request_focus(Id::new("login-email")));
                        }
                        if edit.changed() {
                            login.error.clear();
                        }
                        if !login.error.is_empty() {
                            ui.add_space(4.);
                            ui.colored_label(p.status_danger, &login.error);
                        }
                        ui.add_space(12.);
                        let ok = !login.email.trim().is_empty() && login.email.contains('@');
                        let btn = accent_btn("Continue").min_size(vec2(w, 36.));
                        if ui.add_enabled(ok, btn).clicked() {
                            login.step = 1;
                            login.error.clear();
                            login.sent_at = ui.ctx().input(|i| i.time);
                            login.focus_code = true;
                        }
                    } else {
                        ui.label(
                            RichText::new("Check your email")
                                .size(20.)
                                .strong()
                                .color(p.fg_primary),
                        );
                        ui.label(
                            RichText::new(format!("We sent a 6-digit code to {}", login.email))
                                .size(12.5)
                                .color(p.fg_secondary),
                        );
                        ui.add_space(14.);

                        let backspace = ui.input(|i| i.key_pressed(Key::Backspace));
                        let mut focus_at = None;
                        ui.horizontal(|ui| {
                            let bw = 42.;
                            let bh = 50.;
                            let gap = 8.;
                            let dash_w = 18.;
                            let row_w = 6. * bw + 5. * gap + dash_w;
                            ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.));
                            for i in 0..6 {
                                if i == 3 {
                                    ui.add_space(gap * 0.5);
                                    let (dash_rect, _) = ui
                                        .allocate_exact_size(vec2(dash_w, bh), Sense::hover());
                                    ui.painter().hline(
                                        dash_rect.x_range().shrink(3.),
                                        dash_rect.center().y,
                                        Stroke::new(1.5_f32, p.fg_muted),
                                    );
                                    ui.add_space(gap * 0.5);
                                } else if i > 0 {
                                    ui.add_space(gap);
                                }
                                let id = Id::new(("login-code", i));
                                let focused = ui.memory(|m| m.has_focus(id));
                                let border = if focused {
                                    p.border_focus
                                } else {
                                    p.border_default
                                };
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(bw, bh), Sense::click());
                                ui.painter().rect(
                                    rect,
                                    9,
                                    p.bg_elevated,
                                    Stroke::new(1_f32, border),
                                    StrokeKind::Inside,
                                );
                                let mut sub = ui.new_child(
                                    UiBuilder::new()
                                        .id_salt(("login-code-slot", i))
                                        .max_rect(rect.shrink2(vec2(3., 7.)))
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                let edit = sub.add(
                                    TextEdit::singleline(&mut login.code[i])
                                        .id(id)
                                        .frame(false)
                                        .margin(Margin::ZERO)
                                        .char_limit(1)
                                        .horizontal_align(Align::Center)
                                        .vertical_align(Align::Center)
                                        .font(TextStyle::Monospace)
                                        .text_color(p.fg_primary)
                                        .desired_width(f32::INFINITY),
                                );
                                if edit.changed() {
                                    login.error.clear();
                                    login.code[i] = login.code[i]
                                        .chars()
                                        .filter(|c| c.is_ascii_digit())
                                        .take(1)
                                        .collect();
                                    if !login.code[i].is_empty() && i < 5 {
                                        focus_at = Some(i + 1);
                                    }
                                }
                                if edit.has_focus()
                                    && login.code[i].is_empty()
                                    && backspace
                                    && i > 0
                                {
                                    login.code[i - 1].clear();
                                    focus_at = Some(i - 1);
                                }
                            }
                        });
                        if let Some(i) = focus_at {
                            ui.ctx()
                                .memory_mut(|m| m.request_focus(Id::new(("login-code", i))));
                        }
                        if login.focus_code {
                            login.focus_code = false;
                            ui.ctx()
                                .memory_mut(|m| m.request_focus(Id::new(("login-code", 0))));
                        }

                        let pasted = ui.input(|i| {
                            i.events.iter().find_map(|e| match e {
                                Event::Paste(s) => Some(s.clone()),
                                _ => None,
                            })
                        });
                        if let Some(text) = pasted {
                            let digits: Vec<char> = text
                                .chars()
                                .filter(|c| c.is_ascii_digit())
                                .take(6)
                                .collect();
                            if digits.len() == 6 {
                                for (i, d) in digits.iter().enumerate() {
                                    login.code[i] = d.to_string();
                                }
                                login.error.clear();
                            }
                        }

                        if !login.error.is_empty() {
                            ui.add_space(4.);
                            ui.colored_label(p.status_danger, &login.error);
                        }

                        ui.add_space(10.);
                        let now = ui.ctx().input(|i| i.time);
                        let resend_left = (login.sent_at + 20. - now).max(0.);
                        ui.label(
                            RichText::new("Didn't get a code?")
                                .size(12.)
                                .color(p.fg_secondary),
                        );
                        if resend_left > 0. {
                            ui.label(
                                RichText::new(format!("Resend in 0:{:.0}", resend_left.ceil()))
                                    .size(12.)
                                    .color(p.fg_muted),
                            );
                        } else if ui
                            .button(RichText::new("Resend").size(12.).color(p.accent_text))
                            .clicked()
                        {
                            login.sent_at = ui.ctx().input(|i| i.time);
                            for digit in &mut login.code {
                                digit.clear();
                            }
                            login.error.clear();
                        }
                        ui.add_space(12.);
                        let ok = login.code.iter().all(|digit| digit.len() == 1);
                        let w = ui.available_width();
                        let btn = accent_btn("Verify").min_size(vec2(w, 36.));
                        if ui.add_enabled(ok, btn).clicked() {
                            verify = true;
                        }
                        if ok {
                            verify = true;
                        }
                        ui.add_space(8.);
                        if ui
                            .button(
                                RichText::new("Use a different email")
                                    .size(12.)
                                    .color(p.fg_muted),
                            )
                            .clicked()
                        {
                            back = true;
                        }

                        let line_y = rect.bottom() - 44.;
                        let paint = ui.painter().with_clip_rect(rect);
                        paint.hline(rect.x_range(), line_y, Stroke::new(1_f32, p.border_subtle));
                        paint.text(
                            pos2(rect.center().x, line_y + 22.),
                            Align2::CENTER_CENTER,
                            "Demo code: 482 913",
                            FontId::proportional(12.),
                            p.fg_muted,
                        );
                    }
                }
            });

            if back && let Some(login) = self.login.as_mut() {
                login.step = 0;
                login.started = false;
                for digit in &mut login.code {
                    digit.clear();
                }
                login.error.clear();
            }
            if verify {
                self.finish_login();
            }
        });
    }
}
