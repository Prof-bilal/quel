use super::{Palette, icon};
use egui::*;
use egui_phosphor::regular as ic;

pub fn header(ui: &mut Ui, p: Palette, code: &str, title: &str) -> bool {
    ui.spacing_mut().item_spacing = vec2(10., 8.);
    ui.visuals_mut().extreme_bg_color = p.bg_panel;
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1_f32, p.border_default);
    ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(8);
    ui.horizontal(|ui| {
        tile(ui, p, code);
        ui.label(RichText::new(title).strong().size(17.));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Button::new(icon(ic::X, 16.)).frame(false))
                .on_hover_text("Cancel")
                .clicked()
        })
        .inner
    })
    .inner
}
pub fn tile(ui: &mut Ui, p: Palette, code: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(34.), Sense::hover());
    ui.painter()
        .rect_filled(r, 10, p.accent_primary.gamma_multiply(0.15));
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        code,
        FontId::new(19., FontFamily::Name("icons".into())),
        p.accent_text,
    );
}
pub fn label(ui: &mut Ui, p: Palette, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(p.fg_secondary));
}
pub fn field(ui: &mut Ui, p: Palette, value: &mut String, hint: &str, limit: usize) -> Response {
    ui.add(
        TextEdit::singleline(value)
            .margin(Margin::symmetric(11, 9))
            .desired_width(f32::INFINITY)
            .char_limit(limit)
            .hint_text(RichText::new(hint).size(13.).color(p.fg_muted)),
    )
}
pub fn select<T: PartialEq + Copy>(
    ui: &mut Ui,
    p: Palette,
    title: &str,
    current: &mut T,
    options: &[T],
    name: impl Fn(T) -> &'static str,
) {
    label(ui, p, title);
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 35.;
        ui.spacing_mut().button_padding.x = 10.;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = p.bg_panel;
        ComboBox::from_id_salt(title)
            .width(ui.available_width())
            .truncate()
            .selected_text(name(*current))
            .show_ui(ui, |ui| {
                for &x in options {
                    ui.selectable_value(current, x, name(x));
                }
            });
    });
}
pub fn footer(ui: &mut Ui, p: Palette, title: &str, enabled: bool) -> (bool, bool) {
    ui.add_space(4.);
    ui.horizontal(|ui| {
        let cancel = ui
            .add_sized([76., 36.], Button::new("Cancel").corner_radius(9))
            .clicked();
        let save = ui
            .add_enabled_ui(enabled, |ui| {
                ui.add_sized(
                    [ui.available_width().max(85.), 36.],
                    Button::new(RichText::new(title).color(p.accent_on_primary))
                        .corner_radius(9)
                        .fill(p.accent_primary),
                )
                .clicked()
            })
            .inner;
        (cancel, save)
    })
    .inner
}
pub fn choice(
    ui: &mut Ui,
    p: Palette,
    selected: bool,
    code: &str,
    title: &str,
    desc: &str,
) -> bool {
    let (r, b) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
    let paint = ui.painter();
    paint.rect(
        r,
        10,
        if selected {
            p.bg_selected
        } else if b.hovered() {
            p.bg_hover
        } else {
            p.bg_panel
        },
        Stroke::new(
            1_f32,
            if selected {
                p.border_focus
            } else {
                p.border_subtle
            },
        ),
        StrokeKind::Inside,
    );
    for (x, glyph) in [
        (r.left() + 20., code),
        (
            r.right() - 18.,
            if selected {
                ic::CHECK_CIRCLE
            } else {
                ic::CIRCLE
            },
        ),
    ] {
        paint.text(
            pos2(x, r.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(18., FontFamily::Name("icons".into())),
            if selected {
                p.accent_text
            } else {
                p.fg_secondary
            },
        );
    }
    for (text, y, size, color) in [
        (title, 9., 13.5, p.fg_primary),
        (desc, 29., 12., p.fg_secondary),
    ] {
        let mut job = egui::text::LayoutJob::simple(
            text.into(),
            FontId::proportional(size),
            color,
            (r.width() - 70.).max(10.),
        );
        job.wrap.max_rows = 1;
        paint.galley(r.min + vec2(38., y), paint.layout_job(job), color);
    }
    b.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, title));
    b.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(desc)
        .clicked()
}
