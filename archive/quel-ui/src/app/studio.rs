use super::*;
const EDGE: Color32 = Color32::from_rgb(72, 72, 72);
const MUTED: Color32 = Color32::from_rgb(180, 180, 180);
const MINT: Color32 = Color32::from_rgb(195, 195, 195);
const VIOLET: Color32 = Color32::from_rgb(175, 175, 175);
#[derive(Default)]
pub(super) struct Studio {
    memory: Option<f32>,
    next: f64,
    filter: usize,
    decision: Option<bool>,
    pub library: String,
    pub title: String,
    pub description: String,
}
pub(super) fn surface() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .inner_margin(16)
        .corner_radius(14)
        .stroke(Stroke::new(1_f32, EDGE))
}
fn caption(txt: &str) -> RichText {
    RichText::new(txt).size(12.).color(MUTED)
}
fn action(txt: &str) -> Button<'_> {
    Button::new(RichText::new(txt).strong().color(BG))
        .fill(CYAN)
        .corner_radius(9)
}
// Sample the four straight edges and quarter arcs at constant distance.
pub(super) fn beam(ui: &Ui, r: Rect, t: f64) {
    let radius = 9_f32.min(r.height() / 2.);
    let arc = radius * std::f32::consts::FRAC_PI_2;
    let sides = [r.width() - 2. * radius, r.height() - 2. * radius];
    let length = 2. * (sides[0] + sides[1]) + 4. * arc;
    let point = |mut d: f32| {
        d = d.rem_euclid(length);
        let mut start = r.left_top() + vec2(radius, 0.);
        for i in 0..4 {
            let dir = [Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT, Vec2::UP][i];
            let n = vec2(-dir.y, dir.x);
            let side = sides[i % 2];
            if d <= side {
                return start + dir * d;
            }
            start += dir * side;
            d -= side;
            if d <= arc {
                let theta = d / radius;
                return start + radius * (dir * theta.sin() + n * (1. - theta.cos()));
            }
            start += radius * (dir + n);
            d -= arc;
        }
        start
    };
    for i in 0..90 {
        let f = i as f32 / 90.;
        let d = (t % 4.) as f32 * length / 4. - i as f32 * 2.;
        let c = Color32::from_rgb((90. + 110. * f) as u8, (240. - 125. * f) as u8, 255);
        let segment = [point(d), point(d - 2.2)];
        for (width, alpha) in [(9_f32, 0.09), (4., 0.22), (1.6, 1.)] {
            ui.painter().line_segment(
                segment,
                Stroke::new(width, c.gamma_multiply(alpha * (1. - f))),
            );
        }
    }
    ui.ctx().request_repaint_after(Duration::from_millis(50));
}
fn avatar(ui: &mut Ui, a: &Agent) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
    let c = shade(a.look.color);
    let p = ui.painter();
    let m = r.center();
    p.rect_filled(r, 12, c.gamma_multiply(0.12));
    p.circle_filled(m - vec2(0., 1.), 10., c);
    p.rect_filled(
        Rect::from_center_size(m + vec2(0., 4.), vec2(20., 10.)),
        3,
        c,
    );
    for dx in [-7., 0., 7.] {
        p.circle_filled(m + vec2(dx, 8.), 3., c);
    }
    for dx in [-3., 4.] {
        p.rect_filled(
            Rect::from_center_size(m + vec2(dx, 0.), vec2(3., 5.)),
            2,
            BG,
        );
    }
}
impl App {
    pub(super) fn sidebar_only(&mut self, ctx: &Context) {
        let p = self.palette;
        let rail = p.bg_rail;
        let canvas = p.bg_panel;
        SidePanel::left("icon_rail")
            .exact_width(62.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(10, 9)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(1.);
                    ui.add_sized(
                        [36., 36.],
                        Button::new(
                            RichText::new(egui_phosphor::regular::GHOST)
                                .size(22.)
                                .color(p.accent_on_primary),
                        )
                        .fill(p.accent_primary)
                        .corner_radius(8),
                    );
                    ui.add_space(5.);
                    let primary = [
                        (1, egui_phosphor::regular::ROBOT),
                        (0, egui_phosphor::regular::SQUARES_FOUR),
                        (2, egui_phosphor::regular::TREE_STRUCTURE),
                        (3, egui_phosphor::regular::KANBAN),
                        (13, egui_phosphor::regular::HASH),
                        (14, egui_phosphor::regular::BRAIN),
                        (4, egui_phosphor::regular::CALENDAR_BLANK),
                        (5, egui_phosphor::regular::CHART_LINE),
                        (6, egui_phosphor::regular::STACK),
                        (7, egui_phosphor::regular::SPARKLE),
                    ];
                    for (index, glyph) in primary {
                        let selected = self.panel == Some(index);
                        let button = ui.add_sized(
                            [38., 36.],
                            Button::new(
                                RichText::new(glyph)
                                    .family(FontFamily::Name("icons".into()))
                                    .size(19.)
                                    .color(if selected {
                                        p.accent_text
                                    } else {
                                        p.fg_secondary
                                    }),
                            )
                            .fill(if selected { p.bg_selected } else { rail })
                            .stroke(Stroke::NONE)
                            .corner_radius(6),
                        );
                        if button.on_hover_text(DASH_PAGES[index]).clicked() {
                            self.panel = Some(index);
                        }
                        ui.add_space(2.);
                    }
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        let is_low = self.state.mode == UiMode::Low;
                        if ui
                            .add_sized(
                                [40., 24.],
                                Button::new(
                                    RichText::new(if is_low { "LOW" } else { "ALIVE" })
                                        .monospace()
                                        .size(10.5)
                                        .color(if is_low { p.status_pass } else { p.accent_text }),
                                )
                                .fill(p.bg_card)
                                .stroke(Stroke::new(1.0_f32, p.border_default))
                                .corner_radius(5),
                            )
                            .on_hover_text("Toggle Alive (Animated) / Low (Static) Mode")
                            .clicked()
                        {
                            self.switch_mode =
                                Some(if is_low { UiMode::Alive } else { UiMode::Low });
                        }
                        ui.add_space(4.);
                        for (index, glyph, label) in [
                            (11, egui_phosphor::regular::GEAR, "Settings"),
                            (12, egui_phosphor::regular::QUESTION, "Help"),
                            (7, egui_phosphor::regular::STOREFRONT, "Marketplace"),
                        ] {
                            let selected = self.panel == Some(index);
                            let button = ui.add_sized(
                                [38., 36.],
                                Button::new(
                                    RichText::new(glyph)
                                        .family(FontFamily::Name("icons".into()))
                                        .size(19.)
                                        .color(if selected {
                                            p.accent_text
                                        } else {
                                            p.fg_secondary
                                        }),
                                )
                                .fill(if selected { p.bg_selected } else { rail })
                                .stroke(Stroke::NONE)
                                .corner_radius(6),
                            );
                            if button.on_hover_text(label).clicked() {
                                self.panel = Some(index);
                            }
                            ui.add_space(3.);
                        }
                    });
                });
            });
        CentralPanel::default()
            .frame(Frame::new().fill(canvas).inner_margin(Margin::same(24)))
            .show(ctx, |ui| {
                if self.panel == Some(14) {
                    if self.taste.show(ui, &mut self.state.taste, p, false).changed {
                        self.persist();
                    }
                    return;
                }
                if self.panel == Some(13) {
                    if self
                        .channels
                        .show(ui, &mut self.state, &self.renderer, p, false)
                        .changed
                    {
                        self.persist();
                    }
                    return;
                }
                if self.panel == Some(3) {
                    if self
                        .board
                        .show(ui, &mut self.state, &self.renderer, p, false)
                        .changed
                    {
                        self.persist();
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Quel")
                            .size(18.0)
                            .strong()
                            .color(p.fg_primary),
                    );
                    ui.label(
                        RichText::new(format!(
                            "·  Phase F1  ·  {} Mode  ·  {}",
                            if self.state.mode == UiMode::Low {
                                "Low (Static)"
                            } else {
                                "Alive (Animated)"
                            },
                            if self.state.theme == ThemeMode::Dark {
                                "Graphite Dark"
                            } else {
                                "Stone Light"
                            }
                        ))
                        .size(12.5)
                        .color(p.fg_secondary),
                    );
                });
                ui.add_space(12.);
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_default))
                    .corner_radius(7)
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Mode:").strong().color(p.fg_primary));
                            let alive = self.state.mode == UiMode::Alive;
                            if ui.selectable_label(alive, "Alive (Animated)").clicked() && !alive {
                                self.switch_mode = Some(UiMode::Alive);
                            }
                            if ui.selectable_label(!alive, "Low (Static)").clicked() && alive {
                                self.switch_mode = Some(UiMode::Low);
                            }
                            ui.add_space(16.);
                            ui.label(RichText::new("Theme:").strong().color(p.fg_primary));
                            let dark = self.state.theme == ThemeMode::Dark;
                            if ui.selectable_label(dark, "Graphite Dark").clicked() && !dark {
                                self.state.theme = ThemeMode::Dark;
                                self.palette = self.theme_watcher.resolve(ThemeMode::Dark);
                                design::apply_style(
                                    ui.ctx(),
                                    self.palette,
                                    self.state.mode,
                                    self.state.reduced,
                                );
                                self.persist();
                            }
                            if ui.selectable_label(!dark, "Stone Light").clicked() && dark {
                                self.state.theme = ThemeMode::Light;
                                self.palette = self.theme_watcher.resolve(ThemeMode::Light);
                                design::apply_style(
                                    ui.ctx(),
                                    self.palette,
                                    self.state.mode,
                                    self.state.reduced,
                                );
                                self.persist();
                            }
                        });
                    });
                ui.add_space(16.);
                ui.horizontal(|ui| {
                    for a in &self.state.agents {
                        Frame::new()
                            .fill(p.bg_card)
                            .stroke(Stroke::new(1.0_f32, p.border_default))
                            .corner_radius(7)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                                    if self.state.mode == UiMode::Low {
                                        self.renderer.draw_thumbnail(ui, r, a.look);
                                    } else {
                                        let t = ui.input(|i| i.time) as f32;
                                        self.renderer.draw(ui, r, a.look, 0.0, t, false);
                                    }
                                    ui.add_space(4.);
                                    ui.label(RichText::new(&a.name).strong().color(p.fg_primary));
                                    ui.label(
                                        RichText::new(&a.role).size(12.0).color(p.fg_secondary),
                                    );
                                });
                            });
                    }
                });
            });
    }

    pub(super) fn shell(&mut self, ctx: &Context, t: f64) {
        if self.studio.next <= t {
            self.studio.memory = std::fs::read_to_string("/proc/self/smaps_rollup")
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|l| {
                        l.strip_prefix("Pss:")?
                            .split_whitespace()
                            .next()?
                            .parse::<f32>()
                            .ok()
                    })
                })
                .map(|n| n / 1024.);
            self.studio.next = t + 4.;
        }
        ctx.request_repaint_after(Duration::from_secs(4));
        ctx.style_mut(|s| {
            s.visuals.window_fill = SURFACE;
            s.visuals.faint_bg_color = SURFACE;
            s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, EDGE);
            s.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(29, 40, 57);
            s.visuals.extreme_bg_color = BG;
            s.visuals.override_text_color = Some(Color32::from_rgb(235, 235, 235));
            s.visuals.selection.bg_fill = Color32::from_rgb(86, 86, 86);
            for w in [
                &mut s.visuals.widgets.hovered,
                &mut s.visuals.widgets.active,
            ] {
                w.bg_stroke = Stroke::new(1_f32, CYAN);
            }
            s.spacing.item_spacing = vec2(9., 10.);
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !Popup::is_any_open(ctx) {
            if self.provider_dialog || self.publish_dialog {
                self.provider_dialog = false;
                self.publish_dialog = false
            } else if !self.search.is_empty() {
                self.search.clear()
            } else {
                self.editor = None;
                self.error.clear();
            }
        }
        let narrow = ctx.screen_rect().width() < 860.;
        let mini = narrow || self.compact_sidebar;
        SidePanel::left("studio")
            .exact_width(if mini { 64. } else { 198. })
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(34, 34, 34))
                    .inner_margin(12)
                    .stroke(Stroke::new(1_f32, EDGE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, response) = ui.allocate_exact_size(Vec2::splat(36.), Sense::click());
                    ui.painter().rect_filled(r, 11, CYAN);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "Q",
                        FontId::proportional(23.),
                        BG,
                    );
                    if response.clicked() && !narrow {
                        self.compact_sidebar = !mini
                    }
                    if !mini {
                        ui.label(RichText::new("Quel").size(22.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("‹").clicked() {
                                self.compact_sidebar = true
                            }
                        });
                    }
                });
                ui.add_space(6.);
                ScrollArea::vertical().id_salt("nav").show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    for (i, name) in DASH_PAGES.iter().enumerate() {
                        if [0, 6, 11].contains(&i) && !mini {
                            ui.add_space(12.);
                            ui.label(caption(match i {
                                0 => "  WORKSPACE",
                                6 => "  RESOURCES",
                                _ => "  SYSTEM",
                            }));
                            ui.add_space(5.);
                        }
                        let on = self.panel == Some(i);
                        let (r, b) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
                        let p = ui.painter();
                        if on || b.hovered() {
                            p.rect_filled(
                                r,
                                8,
                                if on {
                                    Color32::from_rgb(68, 68, 68)
                                } else {
                                    SURFACE
                                },
                            );
                        }
                        let c = if on { CYAN } else { MUTED };
                        let center = r.left_center() + vec2(19., 0.);
                        if let Some(icon) = [
                            None,
                            Some(1),
                            None,
                            None,
                            None,
                            None,
                            None,
                            Some(5),
                            Some(2),
                            Some(3),
                            Some(4),
                            Some(6),
                            Some(7),
                        ][i]
                        {
                            p.image(
                                self.icons[icon].id(),
                                Rect::from_center_size(center, Vec2::splat(17.)),
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                c,
                            );
                        } else {
                            let stroke = Stroke::new(1.4_f32, c);
                            match i {
                                0 => {
                                    for x in [-4., 4.] {
                                        for y in [-4., 4.] {
                                            p.rect_stroke(
                                                Rect::from_center_size(
                                                    center + vec2(x, y),
                                                    Vec2::splat(6.),
                                                ),
                                                1,
                                                stroke,
                                                StrokeKind::Inside,
                                            );
                                        }
                                    }
                                }
                                2 => {
                                    p.line_segment(
                                        [center - vec2(5., 5.), center + vec2(5., 5.)],
                                        stroke,
                                    );
                                    for d in [-5., 5.] {
                                        p.circle(center + vec2(d, d), 3., BG, stroke);
                                    }
                                }
                                5 => {
                                    for (x, h) in [(-5., 6.), (0., 14.), (5., 10.)] {
                                        p.line_segment(
                                            [center + vec2(x, 7.), center + vec2(x, 7. - h)],
                                            Stroke::new(2.4_f32, c),
                                        );
                                    }
                                }
                                _ => {
                                    p.rect_stroke(
                                        Rect::from_center_size(center, vec2(15., 15.)),
                                        3,
                                        stroke,
                                        StrokeKind::Inside,
                                    );
                                    for y in if i == 4 {
                                        &[-3.][..]
                                    } else {
                                        &[-3., 1., 5.][..]
                                    } {
                                        p.line_segment(
                                            [center + vec2(-4., *y), center + vec2(4., *y)],
                                            stroke,
                                        );
                                    }
                                }
                            }
                        }
                        if !mini {
                            p.text(
                                r.left_center() + vec2(38., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::proportional(14.),
                                c,
                            );
                        }
                        if b.on_hover_text(*name).clicked() {
                            self.panel = Some(i);
                            self.editor = None;
                            self.search.clear();
                            self.error.clear();
                        }
                    }
                });
            });
        TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(22, 14))
                    .stroke(Stroke::new(1_f32, EDGE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let search = ui.add_sized(
                        [(ui.available_width() - 280.).clamp(90., 360.), 32.],
                        TextEdit::singleline(&mut self.search)
                            .margin(8)
                            .background_color(SURFACE)
                            .hint_text("Search workspace      Ctrl K"),
                    );
                    if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
                        search.request_focus();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("+  Connect provider").clicked() {
                            self.provider_dialog = true;
                        }
                        if let Some(m) = self.studio.memory
                            && ui.available_width() > 100.
                        {
                            ui.label(
                                RichText::new(format!("{m:.1} MiB"))
                                    .monospace()
                                    .size(12.)
                                    .color(MINT),
                            )
                            .on_hover_text("Process memory · PSS");
                        }
                    });
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(if narrow { 14 } else { 26 }),
            )
            .show(ctx, |_ui| {});
    }
    fn overview(&mut self, ui: &mut Ui, _t: f64) {
        let active = !self.queue.is_empty();
        surface().fill(SURFACE).inner_margin(21).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new("●   LOCAL WORKSPACE").color(MINT).size(11.));
            ui.label(
                RichText::new(if active {
                    "Team at work"
                } else {
                    "Ready for your next task"
                })
                .size(21.)
                .strong(),
            );
            ui.label(caption(&format!(
                "{} agents   /   {} replies queued",
                self.state.agents.len(),
                self.queue.len()
            )));
            if ui.button("Open team chat   →").clicked() {
                self.panel = Some(1);
                self.selected = 0;
            }
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Agent inbox").size(18.).strong());
            ui.add_space(8.);
            for (i, name) in ["All", "Needs review", "Completed"].iter().enumerate() {
                ui.selectable_value(&mut self.studio.filter, i, *name);
            }
        });
        let mut jump = None;
        surface().show(ui,|ui|{
        ui.set_min_width(ui.available_width());
        let mut shown=0;
        for (i,a) in self.state.agents.iter().enumerate(){
            let pending=i==0&&self.studio.decision.is_none();
            let busy=self.queue.iter().any(|q|q.from==a.id);
            if self.studio.filter==1&&!pending||self.studio.filter==2&&(pending||busy||i>2||i==0&&self.studio.decision==Some(false)){continue}
            if shown>0{ui.separator();}
            shown+=1;
            ui.push_id(a.id,|ui|{
                ui.horizontal(|ui|{
                    avatar(ui,a);
                    let w=(ui.available_width()-115.).max(85.);
                    ui.vertical(|ui|{
                        ui.set_width(w);
                        ui.add(Label::new(RichText::new(&a.name).strong()).truncate());
                        ui.add(Label::new(caption(match i{0=>"Friday launch plan",1=>"Compare beta feedback",2=>"Verify signup form",_=>&a.role})).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        let (label,c)=if pending{("Review",AMBER)}else if busy{("Working",CYAN)}else if i==0&&self.studio.decision==Some(false){("Declined",DIM)}else if i<3{("Completed",MINT)}else{("Available",VIOLET)};
                        if ui.add(Button::new(RichText::new(label).color(c).size(12.)).fill(c.gamma_multiply(0.12))).on_hover_text("Open conversation").clicked(){jump=Some(a.id);}
                    });
                });
                if pending{
                    Frame::new().fill(BG).inner_margin(13).corner_radius(10).show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.label("Add the launch checklist to the team chat?");
                        ui.horizontal(|ui|{
                            for (answer,name) in [(true,"Approve"),(false,"Decline")]{
                                if ui.add(if answer{action(name)}else{Button::new(name)}).clicked(){
                                    self.studio.decision=Some(answer);
                                    if answer{self.state.chats.entry(0).or_default().push(a.id,"Launch checklist · Review beta feedback, verify signup, then open the waitlist.","Approved locally");}
                                }
                            }
                        });
                    });
                }else if i==0&&ui.small_button("Request another review").clicked(){self.studio.decision=None;}
            });
        }
        if shown==0{ui.label(caption("No tasks in this view."));}
    });
        if let Some(id) = jump {
            self.open(id);
        }
        ui.add_space(5.);
        ui.label(RichText::new("Recent activity").size(18.).strong());
        if let Some(team) = self.state.chats.get(&0) {
            for msg in team.messages.iter().rev().take(5) {
                ui.horizontal(|ui| {
                    let agent = self.state.agents.iter().find(|a| a.id == msg.from);
                    ui.colored_label(
                        agent.map_or(CYAN, |a| shade(a.look.color)),
                        agent.map_or("You", |a| a.name.as_str()),
                    );
                    ui.add(Label::new(caption(&msg.body)).truncate());
                });
            }
        }
    }
}
