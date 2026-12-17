//! Lab: one rail tab, three sub-modes (Arena / Rater / Security).
mod arena;
mod rater;
mod security;

use crate::design::Palette;
use arena::Arena;
use egui::*;
use egui_phosphor::regular as ic;
use rater::Rater;
use security::Security;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Arena,
    Rater,
    Security,
}

pub struct Outcome {
    pub close: bool,
    pub teach: Option<String>,
}

pub struct Lab {
    mode: Mode,
    arena: Arena,
    rater: Rater,
    security: Security,
}

impl Lab {
    pub fn new() -> Self {
        Self {
            mode: Mode::Arena,
            arena: Arena::new(),
            rater: Rater::default(),
            security: Security::default(),
        }
    }

    /// Deep-link the sub-mode from the handoff file (0 Arena, 1 Rater, 2 Security).
    pub fn set_mode(&mut self, mode: u64) {
        self.mode = match mode {
            1 => Mode::Rater,
            2 => Mode::Security,
            _ => Mode::Arena,
        };
    }

    pub fn has_work(&self) -> bool {
        self.arena.has_work()
    }
    pub fn open_sample(&mut self, sample: crate::rea::SampleTask) {
        self.mode = Mode::Arena;
        self.arena.load_sample(sample);
    }
    pub fn back(&mut self) -> bool {
        match self.mode {
            Mode::Arena => self.arena.back(),
            Mode::Rater => {
                self.rater.back() || {
                    self.mode = Mode::Arena;
                    true
                }
            }
            Mode::Security => {
                self.security.back() || {
                    self.mode = Mode::Arena;
                    true
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, p: Palette, overlay: bool) -> Outcome {
        let mut close = false;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.spacing_mut().interact_size.y = 23.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::FLASK).size(22.0).color(p.accent_text));
            ui.heading("Lab");
            ui.add_space(14.0);
            for (mode, title) in [
                (Mode::Arena, "Arena"),
                (Mode::Rater, "Rater"),
                (Mode::Security, "Security"),
            ] {
                let active = self.mode == mode;
                let button =
                    Button::new(RichText::new(title).size(14.0).strong().color(if active {
                        p.accent_text
                    } else {
                        p.fg_secondary
                    }))
                    .min_size(vec2(84.0, 34.0))
                    .corner_radius(8)
                    .fill(if active {
                        p.bg_selected
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE);
                if ui.add(button).clicked() {
                    self.mode = mode;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if overlay && ui.button(ic::X).on_hover_text("Close lab").clicked() {
                    close = true;
                }
                if ui.available_width() > 145.0 {
                    ui.label(
                        RichText::new("Local preview")
                            .size(12.5)
                            .color(p.fg_secondary),
                    )
                    .on_hover_text("Sample results and costs. No model calls or scans.");
                }
            });
        });
        ui.separator();
        match self.mode {
            Mode::Arena => self.arena.body(ui, p),
            Mode::Rater => {
                ScrollArea::vertical()
                    .id_salt("lab-rater")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.rater.body(ui, p));
            }
            Mode::Security => self.security.body(ui, p),
        }
        Outcome {
            close,
            teach: self.rater.take_teach(),
        }
    }
}
