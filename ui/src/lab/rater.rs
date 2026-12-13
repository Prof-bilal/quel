//! UI & Backend Rater: Stage 1 deterministic checks ($0) + Stage 2 cross-family judge ($0.002).
//! Fixture data only; nothing is measured, patched or written except a Taste rule on request.
use crate::design::Palette;
use crate::ui_kit::{card, chip, field, ghost, inset, meter, pill, primary};
use egui::*;
use egui_phosphor::regular as ic;

#[derive(Clone, Copy)]
struct Check {
    name: &'static str,
    pass: bool,
    detail: &'static str,
}

#[derive(Clone, Copy)]
struct Fix {
    check: usize,
    detail: &'static str,
    diff: [&'static str; 2],
    scores: [u8; 5],
}

#[derive(Clone, Copy)]
struct Target {
    name: &'static str,
    kind: &'static str,
    checks: [Check; 6],
    scores: [u8; 5],
    fix: Option<Fix>,
}

const LENSES: [(&str, f32); 5] = [
    ("Quality", 0.35),
    ("Clarity", 0.20),
    ("Consistency", 0.20),
    ("Accessibility", 0.15),
    ("Specificity", 0.10),
];

const TARGETS: [Target; 3] = [
    Target {
        name: "Lab panel",
        kind: "UI",
        checks: [
            Check {
                name: "Text contrast",
                pass: true,
                detail: "AA 4.8:1",
            },
            Check {
                name: "Layout overflow",
                pass: true,
                detail: "0 px",
            },
            Check {
                name: "Focus trap",
                pass: true,
                detail: "none",
            },
            Check {
                name: "Keyboard access",
                pass: true,
                detail: "ok",
            },
            Check {
                name: "Theme colors",
                pass: true,
                detail: "All use tokens",
            },
            Check {
                name: "Bundle size",
                pass: true,
                detail: "128 KB",
            },
        ],
        scores: [95, 90, 92, 96, 80],
        fix: None,
    },
    Target {
        name: "POST /tickets",
        kind: "Backend",
        checks: [
            Check {
                name: "clippy",
                pass: true,
                detail: "0 warnings",
            },
            Check {
                name: "SQL EXPLAIN",
                pass: false,
                detail: "seq scan",
            },
            Check {
                name: "p95 latency",
                pass: true,
                detail: "84 ms",
            },
            Check {
                name: "serde round-trip",
                pass: true,
                detail: "ok",
            },
            Check {
                name: "schema drift",
                pass: true,
                detail: "none",
            },
            Check {
                name: "panic paths",
                pass: true,
                detail: "0 unwrap",
            },
        ],
        scores: [94, 90, 88, 84, 90],
        fix: Some(Fix {
            check: 1,
            detail: "index scan",
            diff: [
                "FAIL_BEFORE  Seq Scan on tickets (rows=412k, cost=9,120)",
                "PASS_AFTER   Index Scan using tickets_created_idx (0.31 ms)",
            ],
            scores: [96, 94, 95, 90, 94],
        }),
    },
    Target {
        name: "Onboarding modal",
        kind: "UI",
        checks: [
            Check {
                name: "Text contrast",
                pass: false,
                detail: "3.1:1",
            },
            Check {
                name: "Layout overflow",
                pass: true,
                detail: "0 px",
            },
            Check {
                name: "Focus trap",
                pass: false,
                detail: "trapped",
            },
            Check {
                name: "Keyboard access",
                pass: true,
                detail: "ok",
            },
            Check {
                name: "reduced motion",
                pass: true,
                detail: "ok",
            },
            Check {
                name: "copy clarity",
                pass: true,
                detail: "ok",
            },
        ],
        scores: [70, 66, 74, 52, 58],
        fix: None,
    },
];

fn passed(t: &Target, i: usize, fixed: bool) -> bool {
    t.checks[i].pass || (fixed && t.fix.is_some_and(|f| f.check == i))
}

fn pass_count(t: &Target, fixed: bool) -> usize {
    (0..t.checks.len()).filter(|i| passed(t, *i, fixed)).count()
}

fn score(t: &Target, fixed: bool) -> u8 {
    let scores = match (fixed, t.fix) {
        (true, Some(f)) => f.scores,
        _ => t.scores,
    };
    let total: f32 = scores
        .iter()
        .zip(LENSES)
        .map(|(v, (_, w))| *v as f32 * w)
        .sum();
    total.round() as u8
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Verdict {
    Ship,
    FixThenShip,
    Reject,
}

fn verdict(score: u8) -> Verdict {
    if score >= 90 {
        Verdict::Ship
    } else if score >= 75 {
        Verdict::FixThenShip
    } else {
        Verdict::Reject
    }
}

impl Verdict {
    fn label(self) -> &'static str {
        match self {
            Verdict::Ship => "Ship",
            Verdict::FixThenShip => "Fix then ship",
            Verdict::Reject => "Reject",
        }
    }

    fn color(self, p: Palette) -> Color32 {
        match self {
            Verdict::Ship => p.status_pass,
            Verdict::FixThenShip => p.status_warn,
            Verdict::Reject => p.status_danger,
        }
    }
}

#[derive(Default)]
pub(crate) struct Rater {
    target: usize,
    judged: bool,
    fixed: bool,
    mobile: bool,
    teaching: Option<usize>,
    rule: String,
    notice: Option<String>,
    teach: Option<String>,
}

impl Rater {
    pub(crate) fn back(&mut self) -> bool {
        if self.teaching.take().is_some() {
            true
        } else {
            self.notice.take().is_some()
        }
    }

    pub(crate) fn take_teach(&mut self) -> Option<String> {
        self.teach.take()
    }

    fn select(&mut self, index: usize) {
        if index == self.target {
            return;
        }
        self.target = index;
        self.judged = false;
        self.fixed = false;
        self.teaching = None;
        self.rule.clear();
        self.notice = None;
    }

    pub(crate) fn body(&mut self, ui: &mut Ui, p: Palette) {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Review work").size(21.0).strong());
            ui.add_space(14.0);
            for (i, t) in TARGETS.iter().enumerate() {
                if chip(ui, p, t.name, self.target == i).clicked() {
                    self.select(i);
                }
            }
        });
        ui.add_space(8.0);
        if ui.available_width() > 760.0 {
            ui.columns(2, |cols| {
                self.checks(&mut cols[0], p);
                self.review(&mut cols[1], p);
            });
        } else {
            self.checks(ui, p);
            self.review(ui, p);
        }
        if let Some(lens) = self.teaching {
            self.teach_card(ui, p, lens);
        }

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
    }

    fn checks(&self, ui: &mut Ui, p: Palette) {
        let t = TARGETS[self.target];
        card(ui, p, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Local checks").strong().size(16.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let n = pass_count(&t, self.fixed);
                    pill(
                        ui,
                        p,
                        &format!("{n} of {} passed", t.checks.len()),
                        if n == t.checks.len() {
                            p.status_pass
                        } else {
                            p.status_warn
                        },
                    );
                });
            });
            ui.add_space(4.0);
            for (i, c) in t.checks.iter().enumerate() {
                ui.separator();
                ui.horizontal(|ui| {
                    let ok = passed(&t, i, self.fixed);
                    let detail = t
                        .fix
                        .filter(|f| self.fixed && f.check == i)
                        .map_or(c.detail, |f| f.detail);
                    ui.colored_label(
                        if ok { p.status_pass } else { p.status_danger },
                        if ok { ic::CHECK } else { ic::X },
                    );
                    ui.label(RichText::new(c.name).size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(detail).size(13.0).color(if ok {
                            p.fg_secondary
                        } else {
                            p.status_danger
                        }));
                    });
                });
            }
            if let Some(fix) = t.fix {
                inset(ui, p, |ui| {
                    for line in fix.diff {
                        ui.label(
                            RichText::new(line)
                                .monospace()
                                .size(12.0)
                                .color(p.fg_secondary),
                        );
                    }
                });
            }
        });
    }

    fn review(&mut self, ui: &mut Ui, p: Palette) {
        let t = TARGETS[self.target];
        card(ui, p, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Model review").size(16.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !self.judged {
                        if ui.add(primary("Run judge", p)).clicked() {
                            self.judged = true;
                        }
                    } else {
                        let total = score(&t, self.fixed);
                        let v = if pass_count(&t, self.fixed) < t.checks.len() && total >= 90 {
                            Verdict::FixThenShip
                        } else {
                            verdict(total)
                        };
                        pill(ui, p, v.label(), v.color(p));
                        ui.label(RichText::new(format!("{total}/100")).strong().size(19.0));
                    }
                });
            });
            if !self.judged {
                ui.label(
                    RichText::new("Preview a weighted score across five criteria.")
                        .size(14.0)
                        .color(p.fg_secondary),
                );
                ui.label(
                    RichText::new("Estimated cost $0.002   ·   Free in this preview")
                        .size(12.5)
                        .color(p.fg_secondary),
                );
                ui.add_space(6.0);
                if t.kind == "UI" {
                    ui.horizontal(|ui| {
                        ui.label("Layout preview");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if chip(ui, p, "Mobile", self.mobile).clicked() {
                                self.mobile = true;
                            }
                            if chip(ui, p, "Desktop", !self.mobile).clicked() {
                                self.mobile = false;
                            }
                        });
                    });
                    preview(ui, p, self.mobile);
                }
                ui.collapsing("Scoring criteria", |ui| {
                    for (name, w) in LENSES {
                        ui.label(format!("{name}   {:.0}%", 100.0 * w));
                    }
                });
            } else {
                let scores = t.fix.filter(|_| self.fixed).map_or(t.scores, |f| f.scores);
                for ((name, w), v) in LENSES.into_iter().zip(scores) {
                    meter(
                        ui,
                        p,
                        &format!("{name}   ·   {:.0}%", w * 100.0),
                        v as f32 / 100.0,
                        &v.to_string(),
                        p.accent_primary,
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if t.fix.is_some() && !self.fixed && ui.add(primary("Preview fix", p)).clicked()
                    {
                        self.fixed = true;
                        self.notice = Some("Updated the sample checks and scores.".into());
                    }
                    if ui.add(ghost("Teach taste", p)).clicked() {
                        self.teaching = Some(0);
                        self.notice = None;
                    }
                    if ui.add(ghost("Back to preview", p)).clicked() {
                        self.judged = false;
                        self.teaching = None;
                    }
                });
            }
        });
    }

    fn teach_card(&mut self, ui: &mut Ui, p: Palette, lens: usize) {
        card(ui, p, true, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(ic::CHALKBOARD)
                        .size(16.0)
                        .color(p.accent_text),
                );
                ui.label(
                    RichText::new("Teach Taste")
                        .strong()
                        .size(12.5)
                        .color(p.fg_primary),
                );
                ui.label(
                    RichText::new("one rule, applied to future outputs")
                        .size(12.0)
                        .color(p.fg_secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(ic::X).clicked() {
                        self.teaching = None;
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (i, (name, _)) in LENSES.iter().enumerate() {
                    if chip(ui, p, name, i == lens).clicked() {
                        self.teaching = Some(i);
                    }
                }
            });
            ui.add_space(4.0);
            let ready = !self.rule.trim().is_empty();
            let mut clicked = false;
            let submitted = field(
                ui,
                p,
                ui.make_persistent_id("rater-rule"),
                &mut self.rule,
                "e.g. Always show the failing check before the score",
                true,
                |ui| {
                    ui.add_space(2.0);
                    clicked = ui.add_enabled(ready, primary("Save rule", p)).clicked();
                },
            );
            if submitted || clicked {
                self.save(lens);
            }
        });
    }

    fn save(&mut self, lens: usize) {
        let rule = self.rule.trim();
        if rule.is_empty() {
            return;
        }
        let name = LENSES[lens].0;
        self.teach = Some(format!("Rater · {name}: {rule}"));
        self.notice = Some(format!("Taste rule saved · {name}"));
        self.teaching = None;
        self.rule.clear();
    }
}

fn preview(ui: &mut Ui, p: Palette, mobile: bool) {
    inset(ui, p, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
        let w = if mobile {
            86.0
        } else {
            rect.width().min(260.0)
        };
        let area = Rect::from_center_size(rect.center(), vec2(w, 96.0));
        let painter = ui.painter();
        painter.rect_filled(area, 5, p.bg_panel);
        painter.rect_stroke(
            area,
            5,
            Stroke::new(1.0_f32, p.border_default),
            StrokeKind::Inside,
        );
        let nav = Rect::from_min_size(area.min + vec2(6.0, 6.0), vec2(area.width() - 12.0, 10.0));
        painter.rect_filled(nav, 2, p.bg_elevated);
        let gap = 4.0;
        let card_w = (area.width() - 12.0 - gap * 2.0) / 3.0;
        for i in 0..3 {
            let min = area.min + vec2(6.0 + (card_w + gap) * i as f32, 22.0);
            painter.rect_filled(
                Rect::from_min_size(min, vec2(card_w, 44.0)),
                3,
                if i == 1 { p.bg_selected } else { p.bg_elevated },
            );
        }
        let footer = Rect::from_min_size(
            area.min + vec2(6.0, area.height() - 14.0),
            vec2(area.width() - 12.0, 8.0),
        );
        painter.rect_filled(footer, 2, p.bg_elevated);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_verdicts_and_fixes() {
        assert_eq!(score(&TARGETS[0], false), 92);
        assert_eq!(pass_count(&TARGETS[0], false), 6);
        assert!(!TARGETS[0].fix.is_some());

        let tickets = TARGETS[1];
        assert_eq!(score(&tickets, false), 90);
        assert_eq!(pass_count(&tickets, false), 5);
        assert!(passed(&tickets, 1, false) == false);
        assert!(passed(&tickets, 1, true));
        assert_eq!(pass_count(&tickets, true), 6);
        assert_eq!(score(&tickets, true), 94);

        let modal = TARGETS[2];
        assert_eq!(score(&modal, false), 66);
        assert_eq!(pass_count(&modal, false), 4);

        assert_eq!(verdict(92), Verdict::Ship);
        assert_eq!(verdict(90), Verdict::Ship);
        assert_eq!(verdict(89), Verdict::FixThenShip);
        assert_eq!(verdict(75), Verdict::FixThenShip);
        assert_eq!(verdict(74), Verdict::Reject);
    }
}
