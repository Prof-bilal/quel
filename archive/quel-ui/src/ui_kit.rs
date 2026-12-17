//! Small shared widget kit for overlay panels. Colors always come from `design::Palette`.
use crate::design::Palette;
use egui::*;

/// Rounded card. `emphasized` uses the strong border (selected / best).
pub fn card<R>(ui: &mut Ui, p: Palette, emphasized: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(
            1.0_f32,
            if emphasized {
                p.border_strong
            } else {
                p.border_default
            },
        ))
        .corner_radius(12)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Card for dense rows (findings, feeds) with tighter padding.
pub fn card_tight<R>(
    ui: &mut Ui,
    p: Palette,
    emphasized: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(
            1.0_f32,
            if emphasized {
                p.border_strong
            } else {
                p.border_default
            },
        ))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Inset surface for read-only content (output, previews).
pub fn inset<R>(ui: &mut Ui, p: Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p.bg_canvas)
        .corner_radius(8)
        .inner_margin(Margin::same(9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Single-line input with a hint and focus ring. Returns true on Enter.
pub fn field(
    ui: &mut Ui,
    p: Palette,
    id: Id,
    text: &mut String,
    hint: &str,
    editable: bool,
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    let active = ui.memory(|m| m.has_focus(id));
    let mut submitted = false;
    Frame::new()
        .fill(p.bg_canvas)
        .stroke(Stroke::new(
            1.0_f32,
            if active {
                p.border_focus
            } else {
                p.border_default
            },
        ))
        .corner_radius(9)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 108.0).max(120.0);
                let r = ui.add_sized(
                    [w, 22.0],
                    TextEdit::singleline(text)
                        .id(id)
                        .interactive(editable)
                        .hint_text(hint)
                        .frame(false)
                        .desired_width(f32::INFINITY),
                );
                submitted = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                add_contents(ui);
            });
        });
    submitted
}

/// Toggleable filter/contestant chip.
pub fn chip(ui: &mut Ui, p: Palette, text: &str, on: bool) -> Response {
    let (fill, fg, stroke) = if on {
        (p.bg_selected, p.fg_primary, p.border_strong)
    } else {
        (Color32::TRANSPARENT, p.fg_secondary, p.border_default)
    };
    ui.add(
        Button::new(RichText::new(text).size(12.5).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(7)
            .min_size(vec2(0.0, 24.0)),
    )
}

/// Label/value row on a thin bar.
pub fn meter(ui: &mut Ui, p: Palette, name: &str, fraction: f32, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(12.5).color(p.fg_secondary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.5).color(p.fg_primary));
        });
    });
    if value == "—" {
        return;
    }
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().rect_filled(track, 2, p.bg_canvas);
    ui.painter().rect_filled(
        Rect::from_min_size(
            track.min,
            vec2(track.width() * fraction.clamp(0.0, 1.0), 3.0),
        ),
        2,
        color,
    );
}

pub fn primary(text: &str, p: Palette) -> Button<'static> {
    Button::new(
        RichText::new(text.to_owned())
            .color(p.accent_on_primary)
            .size(12.5),
    )
    .min_size(vec2(96.0, 30.0))
    .corner_radius(9)
    .fill(p.accent_primary)
}

pub fn ghost(text: &str, p: Palette) -> Button<'static> {
    Button::new(
        RichText::new(text.to_owned())
            .size(12.0)
            .color(p.fg_secondary),
    )
    .min_size(vec2(0.0, 30.0))
    .corner_radius(9)
    .fill(Color32::TRANSPARENT)
    .stroke(Stroke::new(1.0_f32, p.border_default))
}

/// Small colored label in a rounded capsule.
pub fn pill(ui: &mut Ui, p: Palette, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(if p.is_dark { 0.16 } else { 0.10 }))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(color));
        });
}
