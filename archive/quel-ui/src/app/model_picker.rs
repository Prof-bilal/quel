use super::*;
use egui_phosphor::regular as icon;

const ICONS: [&str; PROVIDERS.len()] = [icon::DESKTOP, icon::ASTERISK, icon::FLOWER, icon::SPARKLE];

fn provider_icon(ui: &Ui, provider: usize, center: Pos2, size: f32, color: Color32) {
    if provider == 1 {
        for i in 0..12 {
            let ray = Vec2::angled(i as f32 * std::f32::consts::TAU / 12.);
            ui.painter().line_segment(
                [center, center + ray * size * 0.44],
                Stroke::new(size * 0.09, color),
            );
        }
    } else {
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            ICONS[provider],
            FontId::proportional(size),
            color,
        );
    }
}

#[derive(Default)]
pub(super) struct Picker {
    provider: usize,
    search: String,
}

impl Picker {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        bar: Rect,
        channel: u64,
        model: &mut usize,
        effort: &mut Effort,
        p: design::Palette,
        enabled: &[bool],
    ) -> bool {
        let provider = MODEL_PROVIDER[*model];
        let label = ui.painter().layout_no_wrap(
            MODELS[*model].into(),
            FontId::proportional(12.),
            p.fg_primary,
        );
        let width = (label.size().x + 55.).min(bar.width() - 64.);
        let chip = Rect::from_min_size(bar.left_bottom() + vec2(10., -38.), vec2(width, 28.));
        let button = ui
            .interact(chip, Id::new(("model-picker", channel)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!(
                "{} · {effort:?} effort\nChoose provider and model",
                PROVIDERS[provider]
            ));
        if button.clicked() {
            self.provider = provider;
            self.search.clear();
        }
        ui.painter().rect(
            chip,
            14,
            if button.hovered() {
                p.bg_hover
            } else {
                p.bg_elevated
            },
            Stroke::new(1_f32, p.border_default),
            StrokeKind::Inside,
        );
        provider_icon(
            ui,
            provider,
            chip.left_center() + vec2(15., 0.),
            15.,
            p.accent_text,
        );
        ui.painter()
            .with_clip_rect(chip.shrink2(vec2(21., 0.)))
            .galley(
                chip.left_center() + vec2(27., -label.size().y / 2.),
                label,
                p.fg_primary,
            );
        let c = chip.right_center() - vec2(14., 0.);
        ui.painter().add(Shape::line(
            vec![c + vec2(-4., 2.), c - vec2(0., 2.), c + vec2(4., 2.)],
            Stroke::new(1.5_f32, p.fg_secondary),
        ));
        let mut chosen = false;
        let width = 314_f32.min(ui.ctx().screen_rect().width() - 20.);
        Popup::from_toggle_button_response(&button)
            .align(RectAlign::TOP_START)
            .gap(56.)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(width)
            .frame(
                Frame::popup(ui.style())
                    .inner_margin(0)
                    .corner_radius(15)
                    .fill(p.bg_panel)
                    .stroke(Stroke::new(1_f32, p.border_strong)),
            )
            .show(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(width, 266.), Sense::hover());
                let left = area.left() + 47.;
                ui.painter()
                    .vline(left, area.y_range(), Stroke::new(1_f32, p.border_default));
                for (i, name) in PROVIDERS.iter().enumerate() {
                    let center = area.min + vec2(24., 26. + i as f32 * 42.);
                    let r = Rect::from_center_size(center, Vec2::splat(34.));
                    let b = ui
                        .interact(r, ui.id().with(("provider", i)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(*name);
                    if b.clicked() {
                        self.provider = i;
                        self.search.clear();
                    }
                    let on = i == self.provider;
                    if on || b.hovered() {
                        ui.painter().rect_filled(
                            r,
                            10,
                            if on { p.bg_selected } else { p.bg_hover },
                        );
                    }
                    provider_icon(
                        ui,
                        i,
                        center,
                        20.,
                        if on { p.fg_primary } else { p.fg_secondary },
                    );
                    if i == provider {
                        ui.painter()
                            .circle_filled(center + vec2(12., 12.), 3., p.accent_primary);
                    }
                }
                let x = left + 11.;
                let w = area.right() - x - 11.;
                let y = area.top();
                ui.painter().text(
                    pos2(x + 3., y + 18.),
                    Align2::LEFT_CENTER,
                    PROVIDERS[self.provider],
                    FontId::proportional(15.),
                    p.fg_primary,
                );
                ui.painter().text(
                    pos2(x + 3., y + 36.),
                    Align2::LEFT_CENTER,
                    if channel == 0 {
                        "Team chat  ·  Demo"
                    } else {
                        "Agent model  ·  Demo"
                    },
                    FontId::proportional(12.),
                    p.fg_secondary,
                );
                let search = Rect::from_min_size(pos2(x, y + 51.), vec2(w, 32.));
                ui.painter().rect_filled(search, 9, p.bg_elevated);
                ui.painter().text(
                    search.left_center() + vec2(16., 0.),
                    Align2::CENTER_CENTER,
                    icon::MAGNIFYING_GLASS,
                    FontId::proportional(15.),
                    p.fg_secondary,
                );
                let field =
                    Rect::from_min_max(search.min + vec2(29., 0.), search.max - vec2(6., 0.));
                let input = ui.put(
                    field,
                    TextEdit::singleline(&mut self.search)
                        .id_salt("model-search")
                        .frame(false)
                        .vertical_align(Align::Center)
                        .hint_text("Search models"),
                );
                if button.clicked() {
                    input.request_focus();
                }
                let query = self.search.trim().to_lowercase();
                let mut count = 0;
                for (i, name) in MODELS.iter().enumerate() {
                    if !enabled[i]
                        || MODEL_PROVIDER[i] != self.provider
                        || !name.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    let row =
                        Rect::from_min_size(pos2(x, y + 88. + count as f32 * 32.), vec2(w, 32.));
                    count += 1;
                    let response = ui
                        .interact(row, ui.id().with(("model", i)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let selected = i == *model;
                    if response.hovered() || selected {
                        ui.painter().rect_filled(
                            row,
                            8,
                            if selected { p.bg_selected } else { p.bg_hover },
                        );
                    }
                    let center = row.left_center() + vec2(15., 0.);
                    if selected {
                        ui.painter().circle_filled(center, 8., p.fg_primary);
                        ui.painter().text(
                            center,
                            Align2::CENTER_CENTER,
                            icon::CHECK,
                            FontId::proportional(13.),
                            p.bg_panel,
                        );
                    } else {
                        ui.painter()
                            .circle_stroke(center, 7., Stroke::new(1_f32, p.fg_muted));
                    }
                    ui.painter().text(
                        row.left_center() + vec2(31., 0.),
                        Align2::LEFT_CENTER,
                        *name,
                        FontId::proportional(13.),
                        p.fg_primary,
                    );
                    if response.clicked()
                        || (count == 1
                            && input.lost_focus()
                            && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        *model = i;
                        chosen = true;
                        ui.close();
                    }
                }
                if count == 0 {
                    ui.painter().text(
                        pos2(x + w / 2., y + 136.),
                        Align2::CENTER_CENTER,
                        "No matching models",
                        FontId::proportional(13.),
                        p.fg_secondary,
                    );
                }
                ui.painter().hline(
                    left..=area.right(),
                    y + 221.,
                    Stroke::new(1_f32, p.border_default),
                );
                ui.painter().text(
                    pos2(x + 3., y + 243.),
                    Align2::LEFT_CENTER,
                    "Effort",
                    FontId::proportional(12.),
                    p.fg_secondary,
                );
                let mut footer = child(
                    ui,
                    "effort",
                    Rect::from_min_size(pos2(x + 54., y + 228.), vec2(w - 54., 31.)),
                );
                footer.spacing_mut().item_spacing.x = 2.;
                footer.spacing_mut().button_padding.x = 6.;
                footer.horizontal_centered(|ui| {
                    for (level, label) in [
                        (Effort::Low, "Low"),
                        (Effort::Medium, "Medium"),
                        (Effort::High, "High"),
                    ] {
                        ui.selectable_value(effort, level, RichText::new(label).size(12.));
                    }
                });
            });
        chosen
    }
}
