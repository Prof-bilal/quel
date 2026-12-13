//! A/B model arena body. Local fixture data; no model calls or provider access.
use crate::design::Palette;
use crate::ui_kit::{card, chip, ghost, inset, pill, primary};
use egui::*;
use egui_phosphor::regular as ic;
use std::time::Duration;

struct Variant {
    name: &'static str,
    tag: &'static str,
    model: &'static str,
    quality: u8,
    cost_cents: u16,
    cache: u8,
    secs: u16,
    peak_mib: u16,
    note: &'static str,
    speed: f32,
}

const VARIANTS: [Variant; 3] = [
    Variant {
        name: "Claude Sonnet 4.6",
        tag: "Frontier",
        model: "anthropic/claude-sonnet-4.6",
        quality: 94,
        cost_cents: 38,
        cache: 12,
        secs: 41,
        peak_mib: 620,
        note: "Highest quality, full price on every run.",
        speed: 70.0,
    },
    Variant {
        name: "DeepSeek V3 + .qlesson",
        tag: "Compiled",
        model: "deepseek-v3 + release-notes.qlesson",
        quality: 89,
        cost_cents: 4,
        cache: 88,
        secs: 12,
        peak_mib: 210,
        note: "Compiled workflow replay, 9x cheaper.",
        speed: 110.0,
    },
    Variant {
        name: "Local Qwen 7B",
        tag: "Local",
        model: "ollama/qwen2.5:7b",
        quality: 76,
        cost_cents: 0,
        cache: 71,
        secs: 22,
        peak_mib: 180,
        note: "Runs on this machine, no network.",
        speed: 90.0,
    },
];

const PRODUCTION: &str = "Production: DeepSeek V3 + .qlesson";

fn cost(cents: u16) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

#[cfg(test)]
fn frac(value: f32, max: f32) -> f32 {
    if max <= 0.0 {
        0.0
    } else {
        (value / max).clamp(0.0, 1.0)
    }
}

fn label(variant: &Variant, blind: bool, index: usize) -> &'static str {
    if blind {
        ["Variant A", "Variant B", "Variant C"]
            .get(index)
            .copied()
            .unwrap_or("Variant")
    } else {
        variant.name
    }
}

#[cfg(test)]
fn best(variants: &[Variant]) -> usize {
    let mut winner = 0;
    for (i, v) in variants.iter().enumerate() {
        if v.quality > variants[winner].quality {
            winner = i;
        }
    }
    winner
}

fn estimate(picked: [bool; 3]) -> u16 {
    VARIANTS
        .iter()
        .enumerate()
        .filter(|(i, _)| picked[*i])
        .map(|(_, v)| v.cost_cents)
        .sum()
}

fn visible_chars(elapsed: f32, speed: f32, length: usize) -> usize {
    ((elapsed.max(0.0) * speed) as usize).min(length)
}

fn output(variant: usize, task: &str) -> String {
    let task = if task.trim().is_empty() {
        "your task"
    } else {
        task.trim()
    };
    match variant {
        0 => format!(
            "A careful pass at \"{task}\".\n\nI kept the scope tight, called out the two risky assumptions, and made the rollout steps explicit. Next I would check the numbers against last week's data before anyone signs off."
        ),
        1 => format!(
            "Draft for \"{task}\".\n\nSteps: read the inputs, apply the saved playbook, check the rubric. This run replayed compiled steps, so it stays short and cheap."
        ),
        _ => format!(
            "Quick draft for \"{task}\".\n\nCover the goal, list what changed, note what to verify. Ask for more detail where it matters."
        ),
    }
}

fn status_color(p: Palette, status: Status) -> Color32 {
    match status {
        Status::Streaming => p.status_warn,
        Status::Done => p.status_pass,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Streaming,
    Done,
}

#[derive(Default)]
pub struct Arena {
    blind: bool,
    promote: Option<usize>,
    notice: Option<String>,
    task: String,
    source: Option<String>,
    picked: [bool; 3],
    started: Option<f64>,
    frozen: Option<f32>,
    freeze_request: bool,
    vote: Option<usize>,
    revealed: bool,
}

impl Arena {
    pub(crate) fn new() -> Self {
        Self {
            blind: true,
            picked: [true; 3],
            ..Default::default()
        }
    }

    pub(crate) fn back(&mut self) -> bool {
        if self.started.is_some() && self.frozen.is_none() {
            self.freeze_request = true;
            true
        } else if self.promote.take().is_some() {
            true
        } else {
            self.notice.take().is_some()
        }
    }

    pub(super) fn has_work(&self) -> bool {
        !self.task.is_empty() || self.started.is_some()
    }
    pub(super) fn load_sample(&mut self, sample: crate::rea::SampleTask) {
        *self = Self {
            task: sample.text,
            source: Some(sample.source),
            picked: self.picked,
            blind: self.blind,
            ..Default::default()
        };
    }
    fn setup(&mut self, ui: &mut Ui, p: Palette) {
        let w = ui.available_width().min(720.0);
        let top = ((ui.available_height() - 394.0) * 0.38).clamp(8.0, 86.0);
        ScrollArea::vertical().id_salt("arena-setup").show(ui, |ui| {
            ui.add_space(top);
            ui.horizontal_top(|ui| {
                ui.add_space(((ui.available_width()-w)*0.5-8.0).max(0.0));
                ui.allocate_ui_with_layout(vec2(w,0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ui.label(RichText::new("Compare model responses").strong().size(25.0).color(p.fg_primary));
                    ui.label(RichText::new("Give the models the same task, then vote for the best response.").size(14.0).color(p.fg_secondary));
                    ui.add_space(10.0);
                    if let Some(source)=&self.source{ui.label(RichText::new(source).color(p.accent_text));}
                    let mut run = false;
                    card(ui,p,false,|ui| {
                        let edit = ScrollArea::vertical().id_salt("arena-task-text").max_height(122.).show(ui, |ui| ui.add(TextEdit::multiline(&mut self.task).frame(false).desired_rows(4)
                            .desired_width(f32::INFINITY).hint_text("What would you like the models to do?"))).inner;
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut self.blind,"Blind mode").on_hover_text("Hide model identities and metrics until you vote.");
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                                let count = self.picked.iter().filter(|v| **v).count();
                                let valid = count>=2 && !self.task.trim().is_empty();
                                run = ui.add_enabled(valid,primary("Compare",p)).clicked() ||
                                    (valid && edit.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter)));
                                ui.label(RichText::new(if count < 2 { "Select at least two models".to_string() } else {
                                    format!("{} models   ·   Up to {}",count,cost(estimate(self.picked)))
                                }).size(12.5).color(p.fg_secondary));
                            });
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Models").strong().color(p.fg_primary));
                        for (i,v) in VARIANTS.iter().enumerate() {
                            ui.checkbox(&mut self.picked[i],label(v,self.blind,i));
                        }
                    });
                    ui.add_space(12.0);
                    ui.label(RichText::new("Try an example").size(13.0).color(p.fg_secondary));
                    ui.horizontal_wrapped(|ui| {
                        for (title,task) in [("Release notes","Draft release notes for v0.4 covering faster startup and offline mode."),("Review a design","Review a checkout form for keyboard access and error handling."),("Plan a migration","Plan a database migration with a rollback strategy.")] {
                            if chip(ui,p,title,false).clicked(){ self.source=None;self.task=task.into(); }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("Sample responses and costs. No requests are sent.").size(12.5).color(p.fg_secondary));
                    if run { self.started=Some(ui.input(|i|i.time)); self.frozen=None; self.revealed=false; self.vote=None; self.notice=None; self.promote=None; }
                });
            });
        });
    }

    pub(crate) fn body(&mut self, ui: &mut Ui, p: Palette) {
        if self.started.is_none() {
            self.setup(ui, p);
            return;
        }
        let now = ui.input(|i| i.time);
        if self.freeze_request {
            self.freeze_request = false;
            self.frozen = Some(match self.started {
                Some(s) => (now - s) as f32,
                None => 0.0,
            });
        }
        let hidden = self.blind && !self.revealed;
        let outputs: Vec<String> = (0..VARIANTS.len()).map(|i| output(i, &self.task)).collect();
        let elapsed = match (self.started, self.frozen) {
            (Some(_), Some(f)) => f,
            (Some(s), None) => (now - s) as f32,
            _ => 0.0,
        };
        let visible: Vec<usize> = outputs
            .iter()
            .enumerate()
            .map(|(i, o)| visible_chars(elapsed, VARIANTS[i].speed, o.chars().count()))
            .collect();
        let all_visible = visible
            .iter()
            .enumerate()
            .all(|(i, n)| !self.picked[i] || *n >= outputs[i].chars().count());
        let done = self.frozen.is_some() || all_visible;
        let running = self.started.is_some() && !done;
        if running {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Responses").size(19.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if running {
                    if ui.add(ghost("Stop", p)).clicked() {
                        self.freeze_request = true;
                    }
                } else if ui.add(ghost("Edit task", p)).clicked() {
                    self.started = None;
                    self.promote = None;
                }
                ui.label(
                    RichText::new(if hidden { "Blind mode" } else { PRODUCTION })
                        .size(12.5)
                        .color(p.fg_secondary),
                );
            });
        });
        ui.add(Label::new(RichText::new(&self.task).color(p.fg_secondary)).truncate())
            .on_hover_text(&self.task);
        if let Some(notice) = self.notice.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(ic::CHECK_CIRCLE).color(p.status_pass));
                ui.label(RichText::new(notice).size(13.0).color(p.fg_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(ic::X).clicked() {
                        self.notice = None;
                    }
                });
            });
        }

        if all_visible {
            self.votes(ui, p, hidden);
        }

        if let Some(index) = self.promote
            && let Some(variant) = VARIANTS.get(index)
        {
            self.diff(ui, p, variant, hidden);
        }

        ScrollArea::vertical()
            .id_salt("lab-arena")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let selected: Vec<_> = (0..VARIANTS.len()).filter(|&i| self.picked[i]).collect();
                let n = if ui.available_width() >= 300.0 * selected.len() as f32 {
                    selected.len()
                } else {
                    1
                };
                for group in selected.chunks(n) {
                    ui.columns(n, |cols| {
                        for (col, &i) in group.iter().enumerate() {
                            let text: String = outputs[i].chars().take(visible[i]).collect();
                            let status = if visible[i] >= outputs[i].chars().count() {
                                Status::Done
                            } else {
                                Status::Streaming
                            };
                            self.card(
                                &mut cols[col],
                                p,
                                &VARIANTS[i],
                                i,
                                hidden,
                                Some(&text),
                                status,
                            );
                        }
                    });
                }
            });
    }

    fn votes(&mut self, ui: &mut Ui, p: Palette, hidden: bool) {
        ui.horizontal_wrapped(|ui| {
            if let Some(vote) = self.vote {
                ui.label(RichText::new(ic::CHECK_CIRCLE).color(p.status_pass));
                ui.label(
                    RichText::new(format!("Vote recorded · {}", self.vote_text(vote, hidden)))
                        .size(13.0)
                        .color(p.fg_primary),
                );
            } else {
                ui.label(
                    RichText::new("Which is better for your task?")
                        .size(13.0)
                        .color(p.fg_secondary),
                );
                for (i, text) in ["A", "B", "C", "Tie", "None"].iter().enumerate() {
                    let text = if i < 3 {
                        label(&VARIANTS[i], hidden, i)
                    } else {
                        *text
                    };
                    if i < 3 && !self.picked[i] {
                        continue;
                    }
                    if chip(ui, p, text, false).clicked() {
                        self.vote = Some(i);
                        self.revealed = true;
                    }
                }
            }
        });
    }

    fn vote_text(&self, vote: usize, hidden: bool) -> String {
        match vote {
            0..=2 => label(&VARIANTS[vote], hidden, vote).to_owned(),
            3 => "Tie".to_owned(),
            _ => "None".to_owned(),
        }
    }

    fn diff(&mut self, ui: &mut Ui, p: Palette, variant: &Variant, hidden: bool) {
        let index = self.promote.unwrap_or(0);
        card(ui, p, true, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(ic::ARROW_FAT_LINE_UP)
                        .size(16.0)
                        .color(p.accent_text),
                );
                ui.label(
                    RichText::new(format!(
                        "Promote {} to production",
                        label(variant, hidden, index)
                    ))
                    .strong()
                    .color(p.fg_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(ic::X).clicked() {
                        self.promote = None;
                    }
                });
            });
            ui.add_space(4.0);
            for line in [
                "- model: deepseek-v3 + .qlesson · $0.04/run · 88% cache".to_owned(),
                format!(
                    "+ model: {} · {}/run · {}% cache",
                    variant.model,
                    cost(variant.cost_cents),
                    variant.cache
                ),
            ] {
                ui.label(
                    RichText::new(line)
                        .monospace()
                        .size(12.0)
                        .color(p.fg_secondary),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(primary("Confirm", p))
                    .on_hover_text("Local config choice only")
                    .clicked()
                {
                    self.notice = Some(format!(
                        "{} promoted to production (preview).",
                        label(variant, hidden, index)
                    ));
                    self.promote = None;
                }
                if ui.add(ghost("Cancel", p)).clicked() {
                    self.promote = None;
                }
            });
        });
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        v: &Variant,
        index: usize,
        hidden: bool,
        text: Option<&str>,
        status: Status,
    ) {
        let winner = !hidden
            && status == Status::Done
            && VARIANTS
                .iter()
                .enumerate()
                .all(|(i, other)| !self.picked[i] || other.quality <= v.quality);
        card(ui, p, winner, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(label(v, hidden, index))
                        .size(14.0)
                        .strong()
                        .color(p.fg_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !hidden {
                        pill(
                            ui,
                            p,
                            if winner { "Best quality" } else { v.tag },
                            tag_color(p, v.tag),
                        );
                    }
                });
            });
            ui.horizontal(|ui| {
                let message = if !self.picked[index] {
                    "Excluded"
                } else {
                    match status {
                        Status::Streaming if self.frozen.is_some() => "Stopped",
                        Status::Streaming => "Streaming",
                        Status::Done => "Complete",
                    }
                };
                ui.label(
                    RichText::new(message)
                        .size(12.0)
                        .color(status_color(p, status)),
                );
                if !hidden {
                    ui.label(RichText::new(v.model).size(11.5).color(p.fg_secondary));
                }
            });
            inset(ui, p, |ui| {
                let height = if hidden { 234.0 } else { 112.0 };
                ui.set_min_size(vec2(ui.available_width(), height));
                match text.filter(|_| self.picked[index]) {
                    Some(text) if !text.is_empty() => {
                        ScrollArea::vertical()
                            .id_salt(("lab-output", index))
                            .max_height(height)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).size(14.0).color(p.fg_primary));
                            });
                    }
                    _ => {
                        ui.label(
                            RichText::new("Response will appear here")
                                .size(12.0)
                                .color(p.fg_secondary),
                        );
                    }
                }
            });
            ui.add_space(3.0);
            if hidden || status == Status::Streaming {
                return;
            }
            for (key, value) in [
                ("Quality", format!("{}/100", v.quality)),
                ("Cost per run", cost(v.cost_cents)),
                ("Cache hit", format!("{}%", v.cache)),
                ("Time", format!("{} s", v.secs)),
                ("Peak RAM", format!("{} MiB", v.peak_mib)),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(key).size(13.0).color(p.fg_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.monospace(value);
                    });
                });
            }
            ui.label(RichText::new(v.note).size(12.0).color(p.fg_secondary));
            let w = ui.available_width();
            if ui
                .add_sized([w, 28.0], ghost("Promote", p))
                .on_hover_text("Show the production config diff")
                .clicked()
            {
                self.promote = Some(index);
                self.notice = None;
            }
        });
    }
}

fn tag_color(p: Palette, tag: &str) -> Color32 {
    match tag {
        "Frontier" => p.status_info,
        "Compiled" => p.status_pass,
        "Local" => p.status_warn,
        _ => p.accent_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blind_labels_fractions_and_winner() {
        assert_eq!(label(&VARIANTS[0], true, 0), "Variant A");
        assert_eq!(label(&VARIANTS[1], false, 1), VARIANTS[1].name);
        assert_eq!(best(&VARIANTS), 0);
        assert!((frac(5.0, 10.0) - 0.5).abs() < 1e-6);
        assert_eq!(frac(5.0, 0.0), 0.0);
        assert_eq!(cost(4), "$0.04");
        assert_eq!(cost(0), "$0.00");
    }

    #[test]
    fn estimate_and_stream_math() {
        assert_eq!(estimate([true; 3]), 42);
        assert_eq!(estimate([false, true, false]), 4);
        assert_eq!(estimate([false; 3]), 0);
        assert_eq!(visible_chars(1.0, 10.0, 5), 5);
        assert_eq!(visible_chars(2.0, 100.0, 5), 5);
        assert_eq!(visible_chars(0.0, 100.0, 5), 0);
    }
}
