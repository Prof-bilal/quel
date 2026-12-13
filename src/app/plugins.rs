use super::*;
use egui_phosphor::regular as icon;
use std::time::Instant;
mod approval;
use approval::Approval;

const PLUGINS: [(&str, &str, &str); 3] = [
    (
        "GitHub",
        "Review pull requests and track issues across repositories.",
        icon::GITHUB_LOGO,
    ),
    (
        "Calendar",
        "Check upcoming meetings and find time for new events.",
        icon::CALENDAR_BLANK,
    ),
    (
        "Local files",
        "Find documents and summarize files in a workspace folder.",
        icon::FOLDER_OPEN,
    ),
];

pub(super) struct Setup {
    index: usize,
    session: Option<Approval>,
    error: String,
    copy: CopyFeedback,
}

fn logo(ui: &mut Ui, index: usize, p: design::Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(42.), Sense::hover());
    let color = [
        p.fg_primary,
        p.accent_text,
        if p.is_dark {
            Color32::from_rgb(249, 190, 92)
        } else {
            Color32::from_rgb(158, 93, 10)
        },
    ][index];
    ui.painter()
        .rect_filled(r, 12, p.bg_card.lerp_to_gamma(color, 0.10));
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        PLUGINS[index].2,
        FontId::new(26., FontFamily::Name("icons".into())),
        color,
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Code,
    Link,
}

#[derive(Default)]
struct CopyFeedback {
    pending: Option<Target>,
    copied: Option<(Target, Instant)>,
}

impl CopyFeedback {
    fn request(&mut self, ctx: &Context, target: Target, text: &str) {
        self.pending = Some(target);
        self.copied = None;
        ctx.copy_text(text.to_owned());
        ctx.request_repaint();
    }

    fn confirmed(&self, target: Target, now: Instant) -> bool {
        self.copied
            .is_some_and(|(item, until)| item == target && now < until)
    }
}

#[derive(Clone, Copy)]
enum Style {
    Primary,
    Secondary,
    Success,
    Danger,
}

fn button(
    ui: &mut Ui,
    size: Vec2,
    label: &str,
    glyph: &str,
    style: Style,
    p: design::Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let (bg, fg, border) = match style {
        Style::Primary => (p.accent_primary, p.accent_on_primary, p.accent_primary),
        Style::Secondary => (p.bg_elevated, p.fg_primary, p.border_strong),
        Style::Success => (
            p.bg_card.lerp_to_gamma(p.status_pass, 0.12),
            p.status_pass,
            p.status_pass,
        ),
        Style::Danger => (
            p.bg_card.lerp_to_gamma(p.status_danger, 0.12),
            p.status_danger,
            p.status_danger,
        ),
    };
    let fill = if response.is_pointer_button_down_on() {
        bg.lerp_to_gamma(fg, 0.19)
    } else if response.hovered() {
        bg.lerp_to_gamma(fg, 0.08)
    } else {
        bg
    };
    ui.painter().rect(
        rect,
        10,
        fill,
        Stroke::new(
            1_f32,
            if response.has_focus() {
                p.border_focus
            } else {
                border
            },
        ),
        StrokeKind::Inside,
    );
    let font = FontId::proportional(if size.x < 90. {
        12.
    } else if size.y <= 34. {
        13.
    } else {
        14.
    });
    let text = ui.painter().layout_no_wrap(label.into(), font, fg);
    let icon_width = if glyph.is_empty() || text.size().x + 33. > rect.width() {
        0.
    } else {
        23.
    };
    let left = rect.center().x - (text.size().x + icon_width) / 2.;
    if icon_width > 0. {
        ui.painter().text(
            pos2(left + 8., rect.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(17., FontFamily::Name("icons".into())),
            fg,
        );
    }
    ui.painter().galley(
        pos2(left + icon_width, rect.center().y - text.size().y / 2.),
        text,
        fg,
    );
    response.clicked()
}

fn action(ui: &mut Ui, label: &str, glyph: &str, style: Style, p: design::Palette) -> bool {
    button(ui, vec2(ui.available_width(), 42.), label, glyph, style, p)
}

fn surface(p: design::Palette) -> Frame {
    Frame::new()
        .fill(p.bg_card)
        .inner_margin(15)
        .corner_radius(16)
        .stroke(Stroke::new(1_f32, p.border_default))
}

impl App {
    pub(super) fn plugins(&mut self, ui: &mut Ui) {
        let p = self.palette;
        ui.set_width((ui.available_width() - 3.).max(150.));
        ui.spacing_mut().item_spacing.y = 10.;
        if let Some(mut setup) = self.connection.take() {
            if setup.show(ui, p, &mut self.state.plugins[setup.index]) {
                self.connection = Some(setup);
            } else {
                self.persist();
                ui.ctx().request_repaint();
            }
            return;
        }
        let count = self.state.plugins.iter().filter(|&&v| v).count();
        ui.label(
            RichText::new(format!(
                "{count} of {} connected  ·  Local demo",
                PLUGINS.len()
            ))
            .size(13.)
            .color(p.fg_secondary),
        );
        ui.add_space(2.);
        for (i, (name, desc, _)) in PLUGINS.iter().enumerate() {
            let connected = self.state.plugins[i];
            let width = ui.available_width() - 32.;
            surface(p).show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.;
                    logo(ui, i, p);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.label(RichText::new(*name).size(16.).strong());
                        ui.label(
                            RichText::new(if connected {
                                "Connected"
                            } else {
                                "Not connected"
                            })
                            .size(12.)
                            .color(if connected {
                                p.status_pass
                            } else {
                                p.fg_secondary
                            }),
                        );
                    });
                });
                ui.add(Label::new(RichText::new(*desc).size(13.).color(p.fg_secondary)).wrap());
                let text = if connected { "Disconnect" } else { "Connect" };
                let style = if connected {
                    Style::Secondary
                } else {
                    Style::Primary
                };
                if button(ui, vec2(width, 34.), text, icon::PLUG, style, p) {
                    self.connection = Some(Setup {
                        index: i,
                        session: None,
                        error: String::new(),
                        copy: CopyFeedback::default(),
                    });
                    ui.ctx().request_repaint();
                }
            });
        }
        ui.label(
            RichText::new("Demo connections don’t access your accounts or files.")
                .size(12.)
                .color(p.fg_secondary),
        );
    }
}

impl App {
    pub(crate) fn plugin_copy_result(&mut self, success: bool) {
        if let Some(setup) = &mut self.connection
            && let Some(target) = setup.copy.pending.take()
        {
            if success {
                setup.copy.copied = Some((target, Instant::now() + Duration::from_secs(2)));
                setup.error.clear();
            } else {
                setup.error = "Couldn’t copy to the clipboard. Try again.".into();
            }
        }
    }
}

fn step(ui: &mut Ui, p: design::Palette, number: &str, title: &str, detail: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(26.), Sense::hover());
        ui.painter().circle_filled(r.center(), 13., p.bg_selected);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            number,
            FontId::proportional(13.),
            p.accent_text,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(RichText::new(title).size(14.).strong());
            ui.add(Label::new(RichText::new(detail).size(13.).color(p.fg_secondary)).wrap());
        });
    });
}

impl Setup {
    fn show(&mut self, ui: &mut Ui, p: design::Palette, connected: &mut bool) -> bool {
        let name = PLUGINS[self.index].0;
        let now = Instant::now();
        if let Some(session) = &self.session {
            if session.approved.try_recv().is_ok() {
                *connected = true;
                return false;
            }
            if now >= session.expires {
                self.session = None;
                self.copy = CopyFeedback::default();
                self.error = "Code expired. Generate a new code to continue.".into();
            }
        }
        let mut keep = true;
        let width = ui.available_width() - 32.;
        surface(p).show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(10., 12.);
            ui.horizontal(|ui| {
                logo(ui, self.index, p);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(RichText::new(name).size(17.).strong());
                    let status = if *connected {
                        "Connected"
                    } else if self.index == 2 {
                        "Sample workspace"
                    } else {
                        "Browser approval"
                    };
                    ui.label(RichText::new(status).size(12.).color(p.fg_secondary));
                });
            });
            ui.separator();
            if *connected {
                ui.label(format!("Disconnect {name} from this demo?"));
                if action(ui, "Disconnect", icon::PLUG, Style::Danger, p) {
                    *connected = false;
                    keep = false;
                }
            } else if self.index == 2 {
                ui.label("Use a sample folder");
                ui.label(
                    RichText::new("Quel won’t read or change files on your computer.")
                        .color(p.fg_secondary),
                );
                if action(
                    ui,
                    "Connect sample folder",
                    icon::FOLDER_OPEN,
                    Style::Primary,
                    p,
                ) {
                    *connected = true;
                    keep = false;
                }
            } else if let Some(session) = &self.session {
                keep = approval_controls(ui, session, p, now, &mut self.copy, &mut self.error);
            } else {
                step(
                    ui,
                    p,
                    "1",
                    "Generate a one-time code",
                    "The code is valid for five minutes.",
                );
                step(
                    ui,
                    p,
                    "2",
                    "Approve in your browser",
                    "Paste the code on Quel’s local page, then return here.",
                );
                ui.add_space(2.);
                if action(ui, "Generate code", icon::KEY, Style::Primary, p) {
                    match Approval::start(name) {
                        Ok(session) => {
                            self.error.clear();
                            self.session = Some(session);
                        }
                        Err(_) => {
                            self.error = "Couldn’t start the local approval page. Try again.".into()
                        }
                    }
                    ui.ctx().request_repaint();
                }
            }
            if !self.error.is_empty() {
                ui.colored_label(p.status_danger, &self.error);
            }
            if self.session.is_none() && action(ui, "Cancel", "", Style::Secondary, p) {
                keep = false;
            }
        });
        ui.horizontal_top(|ui| {
            ui.label(
                RichText::new(icon::SHIELD_CHECK)
                    .font(FontId::new(16., FontFamily::Name("icons".into())))
                    .color(p.fg_secondary),
            );
            ui.add(
                Label::new(
                    RichText::new("Local demo only. No account or file access.")
                        .size(12.)
                        .color(p.fg_secondary),
                )
                .wrap(),
            );
        });
        keep
    }
}

fn approval_controls(
    ui: &mut Ui,
    session: &Approval,
    p: design::Palette,
    now: Instant,
    copy: &mut CopyFeedback,
    error: &mut String,
) -> bool {
    let width = ui.available_width();
    let remaining = session.expires.saturating_duration_since(now).as_secs_f32() / 300.;
    let secs = (remaining * 300.).ceil() as u64;
    ui.label(RichText::new("One-time code").size(15.).strong());
    let copied = copy.confirmed(Target::Code, now);
    let compact = width < 225.;
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, if compact { 98. } else { 56. }), Sense::hover());
    ui.painter().rect(
        rect,
        12,
        p.bg_canvas,
        Stroke::new(1_f32, p.border_default),
        StrokeKind::Inside,
    );
    let code_center = if compact {
        rect.center_top() + vec2(0., 25.)
    } else {
        rect.center() - vec2(50., 0.)
    };
    ui.painter().text(
        code_center,
        Align2::CENTER_CENTER,
        &session.code,
        FontId::monospace(if width >= 270. { 23. } else { 18. }),
        p.fg_primary,
    );
    let copy_rect = if compact {
        Rect::from_min_size(rect.left_bottom() + vec2(9., -43.), vec2(width - 18., 34.))
    } else {
        Rect::from_center_size(rect.right_center() - vec2(55., 0.), vec2(92., 34.))
    };
    let mut code_ui = child(ui, "copy-code", copy_rect);
    if copy_button(
        &mut code_ui,
        copy_rect.size(),
        "Copy",
        icon::COPY_SIMPLE,
        copied,
        p,
    ) {
        copy.request(ui.ctx(), Target::Code, &session.code);
    }
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(9., 15.), Sense::hover());
        ui.painter()
            .circle_filled(dot.center(), 3.5, p.accent_primary);
        ui.label(
            RichText::new("Waiting for approval")
                .size(12.)
                .color(p.fg_secondary),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{}:{:02}", secs / 60, secs % 60))
                    .monospace()
                    .size(12.)
                    .color(p.accent_text),
            );
        });
    });
    ui.add(
        ProgressBar::new(remaining)
            .desired_height(3.)
            .fill(p.accent_primary),
    );
    ui.add(
        Label::new(
            RichText::new(
                "Paste the code on the approval page and choose “Approve demo connection”.",
            )
            .size(13.)
            .color(p.fg_secondary),
        )
        .wrap(),
    );
    if action(
        ui,
        "Open approval page",
        icon::ARROW_SQUARE_OUT,
        Style::Primary,
        p,
    ) && webbrowser::open(&session.url).is_err()
    {
        *error = "Couldn’t open your browser. Copy the link to open it manually.".into();
    }
    let mut cancel = false;
    let size = vec2((width - 10.) / 2., 38.);
    ui.horizontal(|ui| {
        if copy_button(
            ui,
            size,
            "Copy link",
            icon::LINK_SIMPLE,
            copy.confirmed(Target::Link, now),
            p,
        ) {
            copy.request(ui.ctx(), Target::Link, &session.url);
        }
        cancel = button(ui, size, "Cancel", "", Style::Secondary, p);
    });
    ui.ctx().request_repaint_after(Duration::from_millis(250));
    !cancel
}

fn copy_button(
    ui: &mut Ui,
    size: Vec2,
    title: &str,
    glyph: &str,
    copied: bool,
    p: design::Palette,
) -> bool {
    if copied {
        button(ui, size, "Copied", icon::CHECK, Style::Success, p)
    } else {
        button(ui, size, title, glyph, Style::Secondary, p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_buttons_report_only_successful_writes() {
        let ctx = Context::default();
        let mut app = App::init(&ctx, Renderer::headless(), false, UiMode::Low);
        app.panel = Some(2);
        app.connection = Some(Setup {
            index: 0,
            session: Some(Approval::sample()),
            error: String::new(),
            copy: Default::default(),
        });
        let frame = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            )
        };
        let click = |app: &mut App, pos| {
            frame(app, vec![Event::PointerMoved(pos)]);
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(app, vec![event(true)]);
            frame(app, vec![event(false)]).platform_output.commands
        };
        frame(&mut app, vec![]);
        for (pos, target, expected) in [
            (pos2(354., 213.), Target::Code, "1234-5678"),
            (
                pos2(186., 425.),
                Target::Link,
                "http://127.0.0.1:12345/approve/sample",
            ),
        ] {
            let commands = click(&mut app, pos);
            assert!(
                commands
                    .iter()
                    .any(|c| matches!(c,OutputCommand::CopyText(s) if s==expected))
            );
            let pending = &app.connection.as_ref().unwrap().copy;
            assert_eq!(pending.pending, Some(target));
            assert!(pending.copied.is_none());
            app.plugin_copy_result(true);
            let copied = &app.connection.as_ref().unwrap().copy;
            assert!(copied.confirmed(target, Instant::now()));
            assert!(!copied.confirmed(target, Instant::now() + Duration::from_secs(3)));
        }
        click(&mut app, pos2(354., 213.));
        app.plugin_copy_result(false);
        let setup = app.connection.as_ref().unwrap();
        assert!(setup.copy.copied.is_none());
        assert!(setup.error.contains("clipboard"));
        click(&mut app, pos2(340., 425.));
        assert!(app.connection.is_none());
        assert!(!app.state.plugins[0]);
    }
}
