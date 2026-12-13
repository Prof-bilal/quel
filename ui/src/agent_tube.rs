//! Local lesson browser. No execution or permission grants.
use crate::{design::Palette, taste::form};
use egui::*;
use egui_phosphor::regular as ic;

struct Lesson {
    title: &'static str,
    file: &'static str,
    category: &'static str,
    glyph: &'static str,
    steps: [&'static str; 3],
    check: &'static str,
    read: &'static str,
    write: &'static str,
    scores: [u8; 3],
    meta: &'static str,
}
const LESSONS: [Lesson; 6] = [
    Lesson {
        title: "Draft release notes",
        file: "release-notes",
        category: "Engineering",
        glyph: ic::CODE,
        steps: [
            "Read merged changes",
            "Keep user-facing changes",
            "Draft the changelog",
        ],
        check: "Every change cites a merged pull request",
        read: "Merged pull requests",
        write: "Changelog drafts",
        scores: [89, 82, 75],
        meta: "2.3k views · 2 days ago",
    },
    Lesson {
        title: "Compare references",
        file: "compare-sources",
        category: "Research",
        glyph: ic::BOOK_OPEN,
        steps: [
            "Collect saved references",
            "Flag conflicting claims",
            "Write a cited comparison",
        ],
        check: "Each claim has a source link",
        read: "Research sources",
        write: "Research notes",
        scores: [91, 80, 72],
        meta: "1.8k views · 5 days ago",
    },
    Lesson {
        title: "Plan a launch",
        file: "launch-plan",
        category: "Content",
        glyph: ic::CALENDAR,
        steps: [
            "Read the launch brief",
            "Select relevant channels",
            "Draft a posting calendar",
        ],
        check: "Each draft has a channel and a date",
        read: "Launch brief",
        write: "Social Hub drafts",
        scores: [93, 85, 79],
        meta: "3.1k views · 1 week ago",
    },
    Lesson {
        title: "Triage issues",
        file: "issue-triage",
        category: "Engineering",
        glyph: ic::KANBAN,
        steps: [
            "Load open issues",
            "Identify duplicates",
            "Prepare ticket summaries",
        ],
        check: "Each ticket references its original issue",
        read: "Issue list",
        write: "Board drafts",
        scores: [92, 83, 76],
        meta: "1.2k views · 1 week ago",
    },
    Lesson {
        title: "Summarize interviews",
        file: "interviews",
        category: "Research",
        glyph: ic::BRAIN,
        steps: [
            "Read interview notes",
            "Group recurring requests",
            "Summarize product themes",
        ],
        check: "Each theme cites two interviews",
        read: "Interview notes",
        write: "Research summaries",
        scores: [86, 77, 69],
        meta: "940 views · 2 weeks ago",
    },
    Lesson {
        title: "Write a weekly update",
        file: "weekly-update",
        category: "Content",
        glyph: ic::HASH,
        steps: [
            "Read completed tickets",
            "Select milestones",
            "Draft the weekly update",
        ],
        check: "Only completed tickets appear",
        read: "Completed tickets",
        write: "Channel drafts",
        scores: [95, 88, 83],
        meta: "2.7k views · 2 weeks ago",
    },
];

const CATEGORIES: [&str; 4] = ["All", "Engineering", "Research", "Content"];

pub struct AgentTube {
    selected: Option<usize>,
    query: String,
    category: usize,
    tab: usize,
    step: usize,
    permissions: bool,
    copied: Option<std::time::Instant>,
}

impl Default for AgentTube {
    fn default() -> Self {
        Self {
            selected: Some(0),
            query: String::new(),
            category: 0,
            tab: 0,
            step: 0,
            permissions: true,
            copied: None,
        }
    }
}

fn icon(code: &str, size: f32) -> RichText {
    RichText::new(code).font(FontId::new(size, FontFamily::Name("icons".into())))
}

fn surface(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1_f32, p.border_subtle))
        .inner_margin(14)
        .corner_radius(12)
}

/// Tint pair for a lesson thumbnail: (background, glow/ink).
fn art(i: usize) -> (Color32, Color32) {
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    [
        (c(22, 42, 82), c(120, 178, 255)),
        (c(14, 56, 52), c(112, 232, 194)),
        (c(66, 44, 14), c(255, 205, 110)),
        (c(44, 31, 74), c(190, 165, 255)),
        (c(68, 22, 44), c(255, 168, 194)),
        (c(13, 47, 66), c(116, 214, 255)),
    ][i]
}

/// Paint a 16:9 thumbnail. `compact` drops the caption for small thumbs.
fn thumbnail(paint: &Painter, rect: Rect, i: usize, l: &Lesson, compact: bool) {
    let (bg, bright) = art(i);
    let h = rect.height();
    paint.rect_filled(rect, 12, bg);
    paint.circle_filled(
        rect.left_top() + vec2(rect.width() * 0.84, h * 0.14),
        h * 0.72,
        bright.gamma_multiply(0.16),
    );
    paint.circle_filled(
        rect.left_bottom() + vec2(rect.width() * 0.06, h * 1.02),
        h * 0.58,
        bright.gamma_multiply(0.12),
    );
    if !compact {
        let slide = Rect::from_min_size(
            rect.min + vec2(rect.width() * 0.56, h * 0.17),
            vec2(rect.width() * 0.36, h * 0.66),
        );
        paint.rect_filled(slide, 4, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
        paint.rect_stroke(
            slide,
            4,
            Stroke::new(1_f32, bright.gamma_multiply(0.55)),
            StrokeKind::Inside,
        );
        for n in 0..3 {
            let y = slide.top() + 10. + n as f32 * 10.;
            paint.rect_filled(
                Rect::from_min_size(
                    pos2(slide.left() + 8., y),
                    vec2(slide.width() - 20. - n as f32 * 8., 4.),
                ),
                2,
                bright.gamma_multiply(0.35),
            );
        }
        paint.text(
            rect.left_top() + vec2(14., 14.),
            Align2::LEFT_TOP,
            l.category.to_uppercase(),
            FontId::proportional(10.5),
            bright,
        );
        let mut caption = text::LayoutJob::simple(
            l.title.into(),
            FontId::proportional((h * 0.13).clamp(13., 20.)),
            Color32::WHITE,
            (rect.width() - 96.).max(40.),
        );
        caption.wrap.max_rows = 1;
        let galley = paint.layout_job(caption);
        paint.galley(
            pos2(rect.left() + 14., rect.bottom() - 14. - galley.size().y),
            galley,
            Color32::WHITE,
        );
        let badge = Rect::from_min_max(
            rect.right_bottom() + vec2(-72., -30.),
            rect.right_bottom() + vec2(-8., -8.),
        );
        paint.rect_filled(badge, 4, Color32::from_black_alpha(205));
        paint.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "3 steps",
            FontId::proportional(10.5),
            Color32::WHITE,
        );
    }
}

impl AgentTube {
    pub fn back(&mut self) -> bool {
        std::mem::take(&mut self.permissions) || self.selected.take().is_some()
    }

    pub fn show(&mut self, ui: &mut Ui, p: Palette, overlay: bool) -> bool {
        let mut close = false;
        ui.spacing_mut().item_spacing = vec2(10., 10.);
        let wide = ui.available_width() >= 700.;
        ui.horizontal(|ui| {
            let (logo, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
            ui.painter()
                .rect_filled(logo, 8, Color32::from_rgb(229, 40, 40));
            ui.painter().text(
                logo.center() + vec2(1., 0.),
                Align2::CENTER_CENTER,
                ic::PLAY,
                FontId::new(15., FontFamily::Name("icons".into())),
                Color32::WHITE,
            );
            ui.label(RichText::new("AgentTube").size(19.).strong());
            if wide && overlay {
                let avail = ui.available_width();
                let w = (avail - 220.).clamp(220., 460.);
                ui.add_space(((avail - w - 150.) / 2.).max(8.));
                self.search(ui, w);
            }
            if overlay {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = ui
                        .add(Button::new(icon(ic::X, 15.)).frame(false).corner_radius(15))
                        .on_hover_text("Close")
                        .clicked();
                });
            } else {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    form::label(ui, p, "Sample lessons");
                });
            }
        });
        ui.add_space(2.);
        ui.separator();
        let selected = self.selected;
        let header_search = overlay && ui.available_width() >= 700.;
        let body = |ui: &mut Ui| {
            if let Some(i) = selected {
                self.detail(ui, p, &LESSONS[i], i);
            } else {
                self.gallery(ui, p, !header_search);
            }
        };
        if overlay {
            ScrollArea::vertical()
                .id_salt(("agent-tube", selected))
                .show(ui, body);
        } else {
            let mut body = body;
            body(ui);
        }
        close
    }

    fn search(&mut self, ui: &mut Ui, w: f32) {
        let p = ui.visuals().widgets.inactive.bg_stroke.color;
        Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .corner_radius(19)
            .stroke(ui.visuals().widgets.inactive.bg_stroke)
            .inner_margin(Margin::symmetric(13, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_width(w - 28.);
                    ui.label(RichText::new(ic::MAGNIFYING_GLASS).size(16.).color(p));
                    ui.add(
                        TextEdit::singleline(&mut self.query)
                            .desired_width((w - 96.).max(80.))
                            .frame(false)
                            .hint_text("Search lessons"),
                    );
                    if !self.query.is_empty()
                        && ui
                            .add(Button::new(icon(ic::X, 13.)).frame(false))
                            .on_hover_text("Clear search")
                            .clicked()
                    {
                        self.query.clear();
                    }
                });
            });
    }

    fn gallery(&mut self, ui: &mut Ui, p: Palette, show_search: bool) {
        ui.add_space(6.);
        ui.label(
            RichText::new("Learn once. Reuse the skill.")
                .size(18.)
                .strong(),
        );
        form::label(
            ui,
            p,
            "Browse verified procedures, examples and evaluation rubrics for agent workflows.",
        );
        if show_search {
            ui.add_space(4.);
            let search_w = ui.available_width().min(520.);
            self.search(ui, search_w);
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(12., 6.);
            for (i, label) in CATEGORIES.iter().enumerate() {
                let active = self.category == i;
                let fg = if active { p.bg_canvas } else { p.fg_primary };
                let bg = if active { p.fg_primary } else { p.bg_elevated };
                if ui
                    .add(
                        Button::new(RichText::new(*label).size(13.).color(fg))
                            .fill(bg)
                            .stroke(Stroke::NONE)
                            .corner_radius(8),
                    )
                    .clicked()
                {
                    self.category = i;
                }
            }
        });
        ui.add_space(8.);
        let query = self.query.trim().to_lowercase();
        let items: Vec<_> = LESSONS
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                (self.category == 0 || l.category == CATEGORIES[self.category])
                    && format!("{} {}.qlesson {}", l.title, l.file, l.category)
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        if items.is_empty() {
            ui.add_space(30.);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(ic::MAGNIFYING_GLASS)
                        .size(28.)
                        .color(p.fg_muted),
                );
                ui.label(RichText::new("No lessons match your search.").size(15.));
                form::label(ui, p, "Try a different word or category.");
                if ui
                    .add(
                        Button::new("Clear filters")
                            .fill(p.bg_elevated)
                            .corner_radius(16),
                    )
                    .clicked()
                {
                    self.query.clear();
                    self.category = 0;
                }
            });
            return;
        }
        ui.spacing_mut().item_spacing = vec2(18., 22.);
        let cols = (ui.available_width() / 290.).floor().clamp(1., 4.) as usize;
        for row in items.chunks(cols) {
            ui.columns(cols, |cells| {
                for (cell, &(i, lesson)) in cells.iter_mut().zip(row) {
                    if video_card(cell, p, lesson, i).clicked() {
                        self.selected = Some(i);
                        self.step = 0;
                        self.tab = 0;
                        self.copied = None;
                    }
                }
            });
        }
    }

    fn detail(&mut self, ui: &mut Ui, p: Palette, l: &Lesson, idx: usize) {
        if ui
            .add(Button::new("‹  All lessons").frame(false).corner_radius(6))
            .clicked()
        {
            self.selected = None;
            return;
        }
        player(ui, p, l, idx);
        ui.add_space(6.);
        ui.label(RichText::new(l.title).size(20.).strong());
        form::label(
            ui,
            p,
            &format!("{}  ·  {}  ·  Sample lesson", l.meta, l.category),
        );
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let (avatar, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
            avatar_circle(ui.painter(), avatar.center(), 19., &l.glyph, idx);
            ui.add_space(2.);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.label(RichText::new("Quel AgentTube").size(14.).strong());
                ui.label(
                    RichText::new("Sample library · 6 lessons")
                        .size(12.)
                        .color(p.fg_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new("Review permissions")
                                .size(13.)
                                .color(p.bg_canvas),
                        )
                        .fill(p.fg_primary)
                        .corner_radius(18)
                        .min_size(vec2(0., 32.)),
                    )
                    .clicked()
                {
                    self.permissions = true;
                }
                if ui
                    .add(
                        Button::new(RichText::new(ic::ARROW_SQUARE_OUT).size(15.))
                            .fill(p.bg_elevated)
                            .stroke(Stroke::NONE)
                            .corner_radius(16)
                            .min_size(Vec2::splat(32.)),
                    )
                    .on_hover_text("This lesson grants no access")
                    .clicked()
                {
                    self.permissions = true;
                }
            });
        });
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = vec2(13., 7.);
            for (i, name) in ["Workflow", "Model results", "Rubric"].iter().enumerate() {
                let active = self.tab == i;
                let fg = if active { p.bg_canvas } else { p.fg_primary };
                let bg = if active { p.fg_primary } else { p.bg_elevated };
                if ui
                    .add(
                        Button::new(RichText::new(*name).size(13.).color(fg))
                            .fill(bg)
                            .stroke(Stroke::NONE)
                            .corner_radius(8),
                    )
                    .clicked()
                {
                    self.tab = i;
                }
            }
        });
        ui.add_space(6.);
        match self.tab {
            0 => {
                surface(p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    workflow(ui, p, l, &mut self.step);
                });
                ui.add_space(8.);
                surface(p).fill(p.bg_elevated).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(icon(ic::BOOK_OPEN, 16.).color(p.accent_text));
                        ui.label(
                            RichText::new(format!("{}.qlesson", l.file))
                                .monospace()
                                .size(12.5)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("· Read {} · Write {}", l.read, l.write))
                                .size(12.5)
                                .color(p.fg_secondary),
                        );
                    });
                });
            }
            1 => results(ui, p, l),
            _ => self.rubric(ui, p, l),
        }
        ui.add_space(10.);
        self.up_next(ui, p, idx);
        if self.permissions {
            self.permissions_modal(ui, p, l);
        }
    }

    fn up_next(&mut self, ui: &mut Ui, p: Palette, current: usize) {
        form::label(ui, p, "Up next");
        ui.spacing_mut().item_spacing.y = 6.;
        let mut pick = None;
        for (i, lesson) in LESSONS.iter().enumerate() {
            if i == current {
                continue;
            }
            if related_row(ui, p, lesson, i).clicked() {
                pick = Some(i);
            }
        }
        if let Some(i) = pick {
            self.selected = Some(i);
            self.step = 0;
            self.tab = 0;
            self.copied = None;
            self.permissions = false;
        }
    }

    fn permissions_modal(&mut self, ui: &mut Ui, p: Palette, l: &Lesson) {
        let response = Modal::new(Id::new("lesson-permissions"))
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .stroke(Stroke::new(1_f32, p.border_default))
                    .corner_radius(14)
                    .inner_margin(20),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().screen_rect().width() - 90.).clamp(200., 420.));
                ui.label(RichText::new("Permission changes").size(16.5).strong());
                ui.label(RichText::new(l.title).size(13.5).color(p.fg_primary));
                ui.label(
                    RichText::new("Preview · signature not verified")
                        .size(12.5)
                        .color(p.status_warn),
                );
                ui.add_space(6.);
                ui.separator();
                form::label(ui, p, "Existing access");
                ui.horizontal(|ui| {
                    ui.label(icon(ic::BOOK_OPEN, 17.).color(p.fg_secondary));
                    ui.label(
                        RichText::new(format!("Read · {}", l.read))
                            .size(13.5)
                            .color(p.fg_primary),
                    );
                });
                ui.separator();
                form::label(ui, p, "Requested in this version");
                ui.horizontal(|ui| {
                    ui.label(icon(ic::PLUS, 17.).color(p.status_warn));
                    ui.label(
                        RichText::new(format!("Write · {}", l.write))
                            .size(13.5)
                            .color(p.status_warn),
                    );
                });
                ui.separator();
                ui.label(
                    RichText::new("Preview only. Closing this review grants no access.")
                        .size(12.5)
                        .color(p.fg_secondary),
                );
                ui.add_space(6.);
                ui.add_sized(
                    [ui.available_width(), 34.],
                    Button::new(RichText::new("Done").size(13.5).color(p.bg_canvas))
                        .fill(p.fg_primary)
                        .corner_radius(17),
                )
                .clicked()
            });
        if response.inner || response.should_close() {
            self.permissions = false;
        }
    }

    fn rubric(&mut self, ui: &mut Ui, p: Palette, l: &Lesson) {
        let source = format!(
            "[lesson]\nid = \"{}\"\n\n[[checks]]\nrule = \"{}\"\nrequired = true\non_failure = \"review\"",
            l.file, l.check
        );
        surface(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(icon(ic::CHECK_CIRCLE, 18.).color(p.status_pass));
                ui.label(RichText::new("Pass condition").size(15.5).strong());
                form::label(ui, p, "Required");
            });
            ui.label(RichText::new(l.check).size(14.5));
            form::label(
                ui,
                p,
                "If this check fails, the result goes to human review.",
            );
        });
        ui.add_space(8.);
        surface(p).fill(p.bg_canvas).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let copied = self.copied.is_some_and(|t| t.elapsed().as_secs_f32() < 2.);
            ui.horizontal(|ui| {
                ui.label(icon(ic::CODE, 16.).color(p.accent_text));
                ui.label(RichText::new("rubric.toml").monospace().size(12.5).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(if copied { "Copied" } else { "Copy rubric" })
                                .fill(p.bg_elevated)
                                .corner_radius(15)
                                .min_size(vec2(0., 28.)),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(source.clone());
                        self.copied = Some(std::time::Instant::now());
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs(2));
                    }
                });
            });
            ui.separator();
            ui.spacing_mut().item_spacing.y = 3.;
            for (i, line) in source.lines().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.label(
                        RichText::new(format!("{:2}", i + 1))
                            .monospace()
                            .size(12.5)
                            .color(p.fg_muted),
                    );
                    let mut job = text::LayoutJob::default();
                    let split = line.find(" = ").map_or(line.len(), |n| n + 3);
                    let key = if line.starts_with('[') {
                        p.accent_text
                    } else {
                        p.fg_primary
                    };
                    job.append(
                        &line[..split],
                        0.,
                        TextFormat::simple(FontId::monospace(12.5), key),
                    );
                    job.append(
                        &line[split..],
                        0.,
                        TextFormat::simple(FontId::monospace(12.5), p.status_pass),
                    );
                    ui.add(Label::new(job).wrap());
                });
            }
        });
    }
}

fn avatar_circle(paint: &Painter, center: Pos2, radius: f32, glyph: &str, i: usize) {
    let (_, bright) = art(i);
    paint.circle_filled(center, radius, bright.gamma_multiply(0.16));
    paint.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(radius * 1.02, FontFamily::Name("icons".into())),
        bright,
    );
}

fn video_card(ui: &mut Ui, p: Palette, l: &Lesson, i: usize) -> Response {
    let w = ui.available_width();
    let thumb_h = (w * 0.5625).round();
    let height = thumb_h + 78.;
    let (rect, response) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, l.title));
    let paint = ui.painter_at(rect);
    let thumb = Rect::from_min_size(rect.min, vec2(w, thumb_h));
    thumbnail(&paint, thumb, i, l, false);
    if response.hovered() || response.has_focus() {
        paint.rect_filled(thumb, 12, Color32::from_black_alpha(50));
        paint.circle_filled(thumb.center(), 26., Color32::from_black_alpha(170));
        paint.text(
            thumb.center() + vec2(1., 0.),
            Align2::CENTER_CENTER,
            ic::PLAY,
            FontId::new(22., FontFamily::Name("icons".into())),
            Color32::WHITE,
        );
    }
    avatar_circle(
        &paint,
        pos2(rect.left() + 18., thumb.bottom() + 28.),
        17.,
        l.glyph,
        i,
    );
    paint.text(
        pos2(rect.left() + 43., thumb.bottom() + 18.),
        Align2::LEFT_CENTER,
        l.title,
        FontId::proportional(14.5),
        p.fg_primary,
    );
    paint.text(
        pos2(rect.left() + 43., thumb.bottom() + 38.),
        Align2::LEFT_CENTER,
        "Quel AgentTube",
        FontId::proportional(12.),
        p.fg_secondary,
    );
    paint.text(
        pos2(rect.left() + 43., thumb.bottom() + 56.),
        Align2::LEFT_CENTER,
        format!("{} · {}% pass", l.meta, l.scores[2]),
        FontId::proportional(11.5),
        p.fg_muted,
    );
    response
}

fn related_row(ui: &mut Ui, p: Palette, l: &Lesson, i: usize) -> Response {
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(w, 86.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, l.title));
    let paint = ui.painter_at(rect);
    if response.hovered() {
        paint.rect_filled(rect, 10, p.bg_hover);
    }
    let thumb_h: f32 = 78.;
    let thumb_w = (thumb_h * 16. / 9.).round();
    let thumb = Rect::from_min_size(rect.min + vec2(4., 4.), vec2(thumb_w, thumb_h));
    thumbnail(&paint, thumb, i, l, true);
    paint.text(
        thumb.center(),
        Align2::CENTER_CENTER,
        l.glyph,
        FontId::new(22., FontFamily::Name("icons".into())),
        art(i).1,
    );
    let x = thumb.right() + 12.;
    paint.text(
        pos2(x, rect.top() + 24.),
        Align2::LEFT_CENTER,
        l.title,
        FontId::proportional(14.),
        p.fg_primary,
    );
    paint.text(
        pos2(x, rect.top() + 46.),
        Align2::LEFT_CENTER,
        "Quel AgentTube",
        FontId::proportional(12.),
        p.fg_secondary,
    );
    paint.text(
        pos2(x, rect.top() + 66.),
        Align2::LEFT_CENTER,
        format!("{} · {}% pass", l.meta, l.scores[2]),
        FontId::proportional(11.5),
        p.fg_muted,
    );
    response
}

fn player(ui: &mut Ui, _p: Palette, l: &Lesson, i: usize) {
    let w = ui.available_width();
    let h = (w * 0.5625).clamp(160., 430.);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let paint = ui.painter_at(rect);
    let (bg, bright) = art(i);
    paint.rect_filled(rect, 12, Color32::from_rgb(8, 9, 11));
    paint.circle_filled(
        rect.left_top() + vec2(w * 0.72, h * 0.24),
        h * 0.9,
        bg.gamma_multiply(0.9),
    );
    paint.circle_filled(
        rect.left_bottom() + vec2(w * 0.12, h * 0.95),
        h * 0.8,
        bright.gamma_multiply(0.1),
    );
    paint.text(
        rect.left_top() + vec2(20., 18.),
        Align2::LEFT_TOP,
        l.category.to_uppercase(),
        FontId::proportional(11.),
        bright,
    );
    paint.text(
        rect.left_top() + vec2(20., 40.),
        Align2::LEFT_TOP,
        l.title,
        FontId::proportional((h * 0.1).clamp(18., 38.)),
        Color32::WHITE,
    );
    paint.text(
        rect.left_top() + vec2(20., 40. + (h * 0.1).clamp(18., 38.) + 6.),
        Align2::LEFT_TOP,
        format!("{}.qlesson", l.file),
        FontId::monospace(12.),
        bright,
    );
    let center = rect.center();
    paint.circle_filled(center, 30., Color32::from_black_alpha(150));
    paint.circle_stroke(
        center,
        30.,
        Stroke::new(1.5_f32, bright.gamma_multiply(0.8)),
    );
    paint.text(
        center + vec2(2., 0.),
        Align2::CENTER_CENTER,
        ic::PLAY,
        FontId::new(26., FontFamily::Name("icons".into())),
        Color32::WHITE,
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 14., rect.bottom() - 40.),
        pos2(rect.right() - 14., rect.bottom() - 12.),
    );
    paint.rect_filled(bar, 6, Color32::from_black_alpha(135));
    paint.text(
        bar.left_center() + vec2(12., 0.),
        Align2::LEFT_CENTER,
        ic::PLAY,
        FontId::new(13., FontFamily::Name("icons".into())),
        Color32::WHITE,
    );
    let track = Rect::from_min_max(
        pos2(bar.left() + 32., bar.center().y - 1.5),
        pos2(bar.right() - 110., bar.center().y + 1.5),
    );
    paint.rect_filled(track, 2, Color32::from_white_alpha(60));
    paint.rect_filled(
        Rect::from_min_max(
            track.left_top(),
            pos2(track.left() + track.width() * 0.35, track.bottom()),
        ),
        2,
        Color32::WHITE,
    );
    paint.text(
        bar.right_center() + vec2(-12., 0.),
        Align2::RIGHT_CENTER,
        "0:12 / 0:34",
        FontId::proportional(11.),
        Color32::WHITE,
    );
}

fn workflow(ui: &mut Ui, p: Palette, lesson: &Lesson, step: &mut usize) {
    let stages = [
        (ic::BRAIN, "Teacher", "Claude Opus", "Solve the task"),
        (
            ic::BOOK_OPEN,
            "Distill",
            "Lesson package",
            "Save the method",
        ),
        (ic::CPU, "Student", "Qwen 3B", "Apply the lesson"),
        (ic::CHECK_CIRCLE, "Evaluate", "Rubric", "Check the result"),
    ];
    let columns = match ui.available_width() {
        w if w >= 780. => 4,
        w if w >= 390. => 2,
        _ => 1,
    };
    for row in 0..4 / columns {
        ui.columns(columns, |cells| {
            for (col, cell) in cells.iter_mut().enumerate() {
                let i = row * columns + col;
                let (glyph, role, title, description) = stages[i];
                let selected = *step == i;
                let (rect, response) =
                    cell.allocate_exact_size(vec2(cell.available_width(), 96.), Sense::click());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                response.widget_info(|| {
                    WidgetInfo::selected(
                        WidgetType::Button,
                        true,
                        selected,
                        format!("{role} {title}"),
                    )
                });
                if response.clicked() {
                    *step = i;
                }
                let paint = cell.painter_at(rect);
                let active = selected || response.has_focus();
                let fill = if selected {
                    p.bg_selected
                } else if response.hovered() {
                    p.bg_hover
                } else {
                    p.bg_panel
                };
                paint.rect_filled(rect, 10, fill);
                paint.rect_stroke(
                    rect,
                    10,
                    Stroke::new(
                        1_f32,
                        if active {
                            p.accent_primary
                        } else {
                            p.border_subtle
                        },
                    ),
                    StrokeKind::Inside,
                );
                let start = rect.min + vec2(12., 20.);
                let accent = if selected {
                    p.accent_text
                } else {
                    p.fg_secondary
                };
                paint.text(
                    start,
                    Align2::LEFT_CENTER,
                    glyph,
                    FontId::new(16., FontFamily::Name("icons".into())),
                    accent,
                );
                paint.text(
                    start + vec2(23., 0.),
                    Align2::LEFT_CENTER,
                    format!("0{}   {role}", i + 1),
                    FontId::proportional(11.5),
                    accent,
                );
                paint.text(
                    start + vec2(0., 26.),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(14.5),
                    p.fg_primary,
                );
                paint.text(
                    start + vec2(0., 48.),
                    Align2::LEFT_CENTER,
                    description,
                    FontId::proportional(11.5),
                    p.fg_secondary,
                );
            }
        });
    }
    ui.add_space(2.);
    ui.separator();
    let (glyph, role, title, _) = stages[*step];
    ui.horizontal_wrapped(|ui| {
        ui.label(icon(glyph, 18.).color(p.accent_text));
        ui.label(
            RichText::new(format!("{role}  /  {title}"))
                .size(15.)
                .strong(),
        );
    });
    match *step {
        0 => {
            ui.label(format!(
                "Claude Opus uses {} to demonstrate how to complete this task.",
                lesson.read.to_lowercase()
            ));
            form::label(ui, p, "Example procedure");
            for (i, action) in lesson.steps.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("0{}", i + 1))
                            .size(12.)
                            .color(p.accent_text),
                    );
                    ui.add(Label::new(*action).wrap());
                });
            }
        }
        1 => {
            ui.label(
                RichText::new(format!("{}.qlesson", lesson.file))
                    .monospace()
                    .size(12.5),
            );
            for (kind, action) in ["Execute", "Decide", "Generate"].iter().zip(lesson.steps) {
                ui.label(format!("{kind}   ·   {action}"));
            }
            form::label(ui, p, lesson.check);
        }
        2 => {
            ui.label(format!(
                "Qwen 3B follows the three steps in {}.qlesson.",
                lesson.file
            ));
            ui.label(format!("Input   ·   {}", lesson.read));
            ui.label(format!("Draft   ·   {}", lesson.write));
        }
        _ => {
            form::label(ui, p, "Pass condition");
            ui.strong(lesson.check);
            ui.label(format!(
                "Qwen 3B passes {} of 100 sample tasks. The remaining {} go to review.",
                lesson.scores[2],
                100 - lesson.scores[2]
            ));
        }
    }
}

fn results(ui: &mut Ui, p: Palette, l: &Lesson) {
    ui.label(RichText::new("Model results").size(15.5).strong());
    form::label(ui, p, "Simulated pass rates for 100 tasks per model");
    ui.add_space(4.);
    let rows = [
        ("Claude Opus", "Teacher", "$0.38", p.accent_text),
        ("DeepSeek", "With lesson", "$0.004", p.status_info),
        ("Qwen 3B", "With lesson", "$0.001", p.status_pass),
    ];
    let count = if ui.available_width() >= 660. { 3 } else { 1 };
    for row in 0..3 / count {
        ui.columns(count, |cells| {
            for (col, cell) in cells.iter_mut().enumerate() {
                let i = row * count + col;
                let (name, role, cost, tint) = rows[i];
                surface(p).show(cell, |ui| {
                    ui.set_width(ui.available_width());
                    form::label(ui, p, role);
                    ui.strong(name);
                    ui.label(
                        RichText::new(format!("{}%", l.scores[i]))
                            .size(25.)
                            .color(tint),
                    );
                    ui.add(
                        ProgressBar::new(l.scores[i] as f32 / 100.)
                            .desired_height(6.)
                            .fill(tint),
                    );
                    form::label(ui, p, &format!("{cost} per task"));
                });
            }
        });
    }
    ui.add_space(4.);
    ui.label(format!(
        "Qwen 3B improves from 55% without the lesson to {}% with it (+{} percentage points).",
        l.scores[2],
        l.scores[2] - 55
    ));
    form::label(ui, p, l.check);
}
