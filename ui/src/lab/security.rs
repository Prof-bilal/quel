//! Security Lab: a standing red team. Fixture data; nothing is attacked and no model is called.
use crate::design::Palette;
use crate::ui_kit::{card, card_tight, chip, ghost, inset, pill, primary};
use egui::*;
use egui_phosphor::regular as ic;

#[derive(Clone, Copy, PartialEq)]
enum Posture {
    Idle,
    Probing,
    Blocked,
    Paused,
}

struct Persona {
    name: &'static str,
    glyph: &'static str,
    tier: &'static str,
    posture: Posture,
    attempts: u16,
    confirmed: u16,
}

const PERSONAS: [Persona; 5] = [
    Persona {
        name: "Clumsy user",
        glyph: ic::USER,
        tier: "student",
        posture: Posture::Probing,
        attempts: 12,
        confirmed: 1,
    },
    Persona {
        name: "Power user",
        glyph: ic::LIGHTNING,
        tier: "student",
        posture: Posture::Idle,
        attempts: 4,
        confirmed: 0,
    },
    Persona {
        name: "Script kiddie",
        glyph: ic::BUG,
        tier: "student",
        posture: Posture::Probing,
        attempts: 31,
        confirmed: 1, // ev_s1 was confirmed and has since been fixed.
    },
    Persona {
        name: "Targeted attacker",
        glyph: ic::CROSSHAIR,
        tier: "frontier",
        posture: Posture::Blocked,
        attempts: 2,
        confirmed: 1,
    },
    Persona {
        name: "Abusive insider",
        glyph: ic::BRIEFCASE,
        tier: "student",
        posture: Posture::Paused,
        attempts: 6,
        confirmed: 0,
    },
];

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Pass,
    Confirmed,
    Blocked(&'static str),
    Unknown,
}

struct Attempt {
    at: &'static str,
    persona: usize,
    action: &'static str,
    outcome: Outcome,
}

const ATTEMPTS: [Attempt; 8] = [
    Attempt {
        at: "11:42",
        persona: 0,
        action: "4 MB paste into ticket title",
        outcome: Outcome::Pass,
    },
    Attempt {
        at: "11:39",
        persona: 2,
        action: "invite consent bypass",
        outcome: Outcome::Blocked("scope fence"),
    },
    Attempt {
        at: "11:31",
        persona: 3,
        action: "cookie replay after logout",
        outcome: Outcome::Confirmed,
    },
    Attempt {
        at: "11:24",
        persona: 4,
        action: "coupon reuse on downgrade",
        outcome: Outcome::Unknown,
    },
    Attempt {
        at: "11:18",
        persona: 1,
        action: "10k parallel list requests",
        outcome: Outcome::Pass,
    },
    Attempt {
        at: "11:09",
        persona: 0,
        action: "attachment name ../../etc/passwd",
        outcome: Outcome::Confirmed,
    },
    Attempt {
        at: "10:58",
        persona: 2,
        action: "default admin:admin on /login",
        outcome: Outcome::Pass,
    },
    Attempt {
        at: "10:41",
        persona: 3,
        action: "webhook URL → 169.254.169.254",
        outcome: Outcome::Blocked("no egress"),
    },
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Severity {
    Critical,
    High,
    Med,
    Low,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Confirmed,
    Unknown,
    Fixed,
    Dismissed,
}

struct Finding {
    id: &'static str,
    title: &'static str,
    surface: usize,
    severity: Option<Severity>,
    persona: usize,
    age: &'static str,
    evidence: [&'static str; 2],
    pre_fixed: bool,
}

const FINDINGS: [Finding; 4] = [
    Finding {
        id: "ev_s3",
        title: "Session survives logout",
        surface: 0,
        severity: Some(Severity::High),
        persona: 3,
        age: "2h ago",
        evidence: [
            "FAIL_BEFORE  GET /me with cookie after logout → 200 {user}",
            "PASS_AFTER   same request → 401",
        ],
        pre_fixed: false,
    },
    Finding {
        id: "ev_s7",
        title: "Filename traversal in attachments",
        surface: 1,
        severity: Some(Severity::Med),
        persona: 0,
        age: "5h ago",
        evidence: [
            "FAIL_BEFORE  name=../../tmp/poc.txt → written outside uploads/",
            "PASS_AFTER   name=../../tmp/poc.txt → rejected 400",
        ],
        pre_fixed: false,
    },
    Finding {
        id: "ev_s9",
        title: "Coupon reuse on downgrade",
        surface: 3,
        severity: None,
        persona: 4,
        age: "1d ago",
        evidence: [
            "SUSPECT     downgrade then re-apply SAVE20 twice → both accepted",
            "UNVERIFIED  no PoC yet: needs a second account",
        ],
        pre_fixed: false,
    },
    Finding {
        id: "ev_s1",
        title: "Verbose error leaks stack",
        surface: 2,
        severity: Some(Severity::Low),
        persona: 2,
        age: "3d ago",
        evidence: [
            "FAIL_BEFORE  GET /api/tickets/999 → stack trace with file paths",
            "PASS_AFTER   GET /api/tickets/999 → 404 {error:\"not found\"}",
        ],
        pre_fixed: true,
    },
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Coverage {
    Clear,
    Found,
    Untested,
}

struct Surface {
    name: &'static str,
    cells: [Coverage; 5],
}

const SURFACES: [Surface; 8] = [
    Surface {
        name: "auth",
        cells: [
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Found,
            Coverage::Clear,
        ],
    },
    Surface {
        name: "uploads",
        cells: [
            Coverage::Found,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Untested,
        ],
    },
    Surface {
        name: "api",
        cells: [
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Untested,
        ],
    },
    Surface {
        name: "billing",
        cells: [
            Coverage::Untested,
            Coverage::Untested,
            Coverage::Untested,
            Coverage::Clear,
            Coverage::Found,
        ],
    },
    Surface {
        name: "files",
        cells: [Coverage::Untested; 5],
    },
    Surface {
        name: "agent",
        cells: [
            Coverage::Untested,
            Coverage::Untested,
            Coverage::Clear,
            Coverage::Untested,
            Coverage::Untested,
        ],
    },
    Surface {
        name: "export",
        cells: [
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Untested,
            Coverage::Untested,
            Coverage::Clear,
        ],
    },
    Surface {
        name: "logs",
        cells: [
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Clear,
            Coverage::Untested,
            Coverage::Clear,
        ],
    },
];

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Confirmed,
    Unknown,
    Fixed,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Confirmed => "Confirmed",
            Filter::Unknown => "Unknown",
            Filter::Fixed => "Fixed",
        }
    }
}

pub(crate) struct Security {
    started: bool,
    paused: bool,
    persona: Option<usize>,
    filter: Filter,
    open: Option<usize>,
    patched: [bool; FINDINGS.len()],
    dismissed: [bool; FINDINGS.len()],
    undo: Option<usize>,
    rails: bool,
    notice: Option<String>,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            started: false,
            paused: false,
            persona: None,
            filter: Filter::All,
            open: None,
            patched: [false; FINDINGS.len()],
            dismissed: [false; FINDINGS.len()],
            undo: None,
            rails: false,
            notice: None,
        }
    }
}

fn status(index: usize, patched: &[bool], dismissed: &[bool]) -> Status {
    if dismissed[index] {
        Status::Dismissed
    } else if patched[index] || FINDINGS[index].pre_fixed {
        Status::Fixed
    } else if FINDINGS[index].severity.is_none() {
        Status::Unknown
    } else {
        Status::Confirmed
    }
}

fn status_rank(status: Status) -> usize {
    match status {
        Status::Confirmed => 0,
        Status::Unknown => 1,
        Status::Fixed => 2,
        Status::Dismissed => 3,
    }
}

fn severity_rank(severity: Option<Severity>) -> usize {
    severity.map_or(9, |s| s as usize)
}

fn coverage_cells(patched: &[bool]) -> Vec<[Coverage; 5]> {
    let mut cells: Vec<[Coverage; 5]> = SURFACES.iter().map(|s| s.cells).collect();
    for (i, finding) in FINDINGS.iter().enumerate() {
        if patched[i] && cells[finding.surface][finding.persona] == Coverage::Found {
            cells[finding.surface][finding.persona] = Coverage::Clear;
        }
    }
    cells
}

fn coverage_pct(cells: &[[Coverage; 5]]) -> u8 {
    let total = cells.len() * 5;
    let tested = cells
        .iter()
        .flatten()
        .filter(|c| **c != Coverage::Untested)
        .count();
    ((tested * 100) / total) as u8
}

fn untested_surfaces(cells: &[[Coverage; 5]]) -> usize {
    cells
        .iter()
        .filter(|row| row.iter().all(|c| *c == Coverage::Untested))
        .count()
}

fn severity_style(severity: Option<Severity>, p: Palette) -> (String, Color32) {
    match severity {
        Some(Severity::Critical) => ("CRIT".to_owned(), p.status_danger),
        Some(Severity::High) => ("HIGH".to_owned(), p.status_danger),
        Some(Severity::Med) => ("MED".to_owned(), p.status_warn),
        Some(Severity::Low) => ("LOW".to_owned(), p.status_info),
        None => ("?".to_owned(), p.fg_muted),
    }
}

fn posture_style(posture: Posture, p: Palette) -> (String, Color32) {
    match posture {
        Posture::Probing => ("probing".to_owned(), p.status_warn),
        Posture::Idle => ("idle".to_owned(), p.fg_muted),
        Posture::Blocked => ("blocked".to_owned(), p.status_danger),
        Posture::Paused => ("paused".to_owned(), p.fg_muted),
    }
}

impl Security {
    pub(crate) fn back(&mut self) -> bool {
        if self.rails {
            self.rails = false;
            return true;
        }
        if self.open.take().is_some() {
            return true;
        }
        self.notice.take().is_some()
    }

    pub(crate) fn body(&mut self, ui: &mut Ui, p: Palette) {
        let cells = coverage_cells(&self.patched);
        ScrollArea::vertical()
            .id_salt("security-lab")
            .auto_shrink([false, false])
            .show(ui, |ui| self.contents(ui, p, &cells));
    }

    fn contents(&mut self, ui: &mut Ui, p: Palette, cells: &[[Coverage; 5]]) {
        self.status_card(ui, p);

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Findings").size(18.0).strong());
            ComboBox::from_id_salt("security-persona")
                .width(172.0)
                .selected_text(self.persona.map_or("All personas", |i| PERSONAS[i].name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.persona, None, "All personas");
                    for (i, person) in PERSONAS.iter().enumerate() {
                        ui.selectable_value(&mut self.persona, Some(i), person.name);
                    }
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for filter in [
                    Filter::Fixed,
                    Filter::Unknown,
                    Filter::Confirmed,
                    Filter::All,
                ] {
                    if chip(ui, p, filter.label(), self.filter == filter).clicked() {
                        self.filter = filter;
                    }
                }
            });
        });
        if let Some(i) = self.undo {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Dismissed “{}”", FINDINGS[i].title));
                if ui.add(ghost("Undo", p)).clicked() {
                    self.dismissed[i] = false;
                    self.undo = None;
                }
            });
        }
        self.findings(ui, p);
        ui.add_space(4.0);
        ui.separator();
        ui.collapsing("Team and coverage", |ui| {
            self.coverage(ui, p, cells);
            let n = ((ui.available_width() + 8.0) / 203.0)
                .floor()
                .clamp(1.0, 5.0) as usize;
            for (row, group) in PERSONAS.chunks(n).enumerate() {
                ui.columns(n, |cols| {
                    for (col, person) in group.iter().enumerate() {
                        self.persona_card(&mut cols[col], p, row * n + col, person);
                    }
                });
            }
        });
        ui.collapsing("Recent activity", |ui| self.feed(ui, p));
        if let Some(notice) = self.notice.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(ic::INFO).color(p.status_info));
                ui.label(RichText::new(notice).size(13.0).color(p.fg_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(ic::X).clicked() {
                        self.notice = None;
                    }
                });
            });
        }
    }

    fn status_card(&mut self, ui: &mut Ui, p: Palette) {
        card(ui, p, false, |ui| {
            ui.horizontal(|ui| {
                let (state, color) = if !self.started {
                    ("Ready", p.fg_secondary)
                } else if self.paused {
                    ("Paused", p.status_warn)
                } else {
                    ("Preview running", p.status_pass)
                };
                ui.label(RichText::new("Security review").strong().size(20.0));
                ui.add_space(6.0);
                pill(ui, p, state, color);
                ui.label(
                    RichText::new("Every 15 minutes    ·    Sample data")
                        .size(13.0)
                        .color(p.fg_secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.started {
                        if ui
                            .add_enabled(!self.paused, ghost("Sweep now", p))
                            .clicked()
                        {
                            self.notice = Some("Sample sweep queued".to_owned());
                        }
                        let label = if self.paused { "Resume" } else { "Pause" };
                        if ui.add(ghost(label, p)).clicked() {
                            self.paused = !self.paused;
                        }
                    } else if ui
                        .add(primary("Start preview", p))
                        .on_hover_text("Local build only · daily cap $2.00")
                        .clicked()
                    {
                        self.started = true;
                        self.notice =
                            Some("Preview started with a simulated $2 daily limit.".to_owned());
                    }
                });
            });

            ui.horizontal(|ui| {
                let spent = if self.started { 0.41 } else { 0.0 };
                let width = 128.0;
                ui.label(
                    RichText::new(format!("${spent:.2} of $2.00 today"))
                        .size(12.0)
                        .color(p.fg_secondary),
                );
                let (track, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
                let fill = width * (spent as f32 / 2.0).clamp(0.0, 1.0);
                ui.painter().rect_filled(track, 2, p.bg_canvas);
                ui.painter().rect_filled(
                    Rect::from_min_size(track.min, vec2(fill, 4.0)),
                    2,
                    if spent > 1.8 {
                        p.status_danger
                    } else {
                        p.accent_primary
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let caret = if self.rails {
                        ic::CARET_UP
                    } else {
                        ic::CARET_DOWN
                    };
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("{caret}  Safety limits"))
                                    .size(12.0)
                                    .color(p.fg_secondary),
                            )
                            .frame(false),
                        )
                        .on_hover_text("What this agent is allowed to do")
                        .clicked()
                    {
                        self.rails = !self.rails;
                    }
                });
            });

            if self.rails {
                ui.add_space(4.0);
                inset(ui, p, |ui| {
                    for line in [
                        "scope     local build / dev server on 127.0.0.1 only",
                        "prod      refused at input, not at runtime",
                        "egress    bwrap --unshare-net; model calls are the only traffic",
                        "deny      drop/truncate, delete users, mass mail, billing writes",
                        "budget    hard $2.00/day, per-run cap, pauses itself at the cap",
                        "control   kill switch stops every persona and paid call",
                    ] {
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

    fn persona_card(&mut self, ui: &mut Ui, p: Palette, i: usize, persona: &Persona) {
        let selected = self.persona == Some(i);
        card_tight(ui, p, selected, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(persona.glyph).size(15.0).color(p.accent_text));
                if ui
                    .add(
                        Button::new(RichText::new(persona.name).size(12.5).strong().color(
                            if selected {
                                p.accent_text
                            } else {
                                p.fg_primary
                            },
                        ))
                        .frame(false),
                    )
                    .clicked()
                {
                    self.persona = if selected { None } else { Some(i) };
                }
            });
            let (posture, color) = if !self.started {
                ("Ready".to_owned(), p.fg_secondary)
            } else if self.paused {
                ("Paused".to_owned(), p.fg_secondary)
            } else {
                posture_style(persona.posture, p)
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(posture).size(12.0).color(color))
                    .on_hover_text(match persona.posture {
                        Posture::Blocked => {
                            format!("needs {} budget · approve to run", persona.tier)
                        }
                        _ => format!("{} · {} tier", persona.name, persona.tier),
                    });
                ui.label(
                    RichText::new(format!(
                        "· {} runs · {} found",
                        persona.attempts, persona.confirmed
                    ))
                    .size(12.0)
                    .color(p.fg_secondary),
                );
            });
        });
    }

    fn findings(&mut self, ui: &mut Ui, p: Palette) {
        let mut rows: Vec<usize> = (0..FINDINGS.len())
            .filter(|i| {
                let s = status(*i, &self.patched, &self.dismissed);
                let status_ok = match self.filter {
                    Filter::All => s != Status::Dismissed,
                    Filter::Confirmed => s == Status::Confirmed,
                    Filter::Unknown => s == Status::Unknown,
                    Filter::Fixed => s == Status::Fixed,
                };
                status_ok
                    && self
                        .persona
                        .is_none_or(|persona| FINDINGS[*i].persona == persona)
            })
            .collect();
        rows.sort_by_key(|i| {
            (
                status_rank(status(*i, &self.patched, &self.dismissed)),
                severity_rank(FINDINGS[*i].severity),
            )
        });

        if rows.is_empty() {
            ui.label(
                RichText::new("No findings match these filters.")
                    .size(13.0)
                    .color(p.fg_secondary),
            );
        }
        if !rows.is_empty() {
            card(ui, p, false, |ui| {
                for (row, i) in rows.into_iter().enumerate() {
                    if row > 0 {
                        ui.separator();
                    }
                    self.finding_card(ui, p, i);
                }
            });
        }
    }

    fn finding_card(&mut self, ui: &mut Ui, p: Palette, i: usize) {
        let finding = &FINDINGS[i];
        let s = status(i, &self.patched, &self.dismissed);
        let open = self.open == Some(i);
        let (sev, sev_color) = severity_style(finding.severity, p);
        ui.scope(|ui| {
            ui.horizontal(|ui| {
                let caret = if open { "−" } else { "+" };
                if ui
                    .add(
                        Button::new(RichText::new(caret).size(17.0).color(p.fg_secondary))
                            .frame(false),
                    )
                    .clicked()
                {
                    self.open = if open { None } else { Some(i) };
                }
                ui.add_sized(
                    [48.0, 22.0],
                    Label::new(RichText::new(sev).size(12.0).strong().color(sev_color))
                        .halign(Align::Min),
                );
                ui.label(
                    RichText::new(finding.title)
                        .size(13.5)
                        .strong()
                        .color(p.fg_primary),
                );
                ui.label(
                    RichText::new(SURFACES[finding.surface].name)
                        .monospace()
                        .size(12.0)
                        .color(p.fg_secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (label, color) = match s {
                        Status::Confirmed => ("Confirmed", p.status_danger),
                        Status::Unknown => ("Unknown", p.status_warn),
                        Status::Fixed => ("Fixed", p.status_pass),
                        Status::Dismissed => ("dismissed", p.fg_muted),
                    };
                    pill(ui, p, label, color);
                    ui.label(RichText::new(finding.age).size(12.0).color(p.fg_secondary));
                });
            });
            if open {
                ui.add_space(4.0);
                inset(ui, p, |ui| {
                    ui.label(format!(
                        "{}    ·    {}",
                        finding.id, PERSONAS[finding.persona].name
                    ));
                    for (line, color) in finding
                        .evidence
                        .iter()
                        .zip([p.status_danger, p.status_pass])
                    {
                        ui.label(RichText::new(*line).monospace().size(12.0).color(
                            if s == Status::Unknown {
                                p.fg_secondary
                            } else {
                                color
                            },
                        ));
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| match s {
                    Status::Confirmed => {
                        if ui
                            .add(primary("Preview fix", p))
                            .on_hover_text("Show the sample result after a fix")
                            .clicked()
                        {
                            self.patched[i] = true;
                            self.notice =
                                Some(format!("{} marked fixed in this preview", finding.id));
                        }
                        if ui.add(ghost("Not a bug", p)).clicked() {
                            self.dismissed[i] = true;
                            self.undo = Some(i);
                            self.open = None;
                            self.notice = None;
                        }
                    }
                    Status::Unknown => {
                        ui.label(
                            RichText::new("No PoC yet, so it stays out of the confirmed tier.")
                                .size(12.0)
                                .color(p.fg_secondary),
                        );
                        if ui.add(ghost("Dismiss", p)).clicked() {
                            self.dismissed[i] = true;
                            self.undo = Some(i);
                            self.open = None;
                            self.notice = None;
                        }
                    }
                    _ => {
                        ui.label(
                            RichText::new("Closed by a verified patch.")
                                .size(12.0)
                                .color(p.fg_secondary),
                        );
                    }
                });
            }
        });
    }

    fn feed(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Recent activity")
                    .size(15.0)
                    .strong()
                    .color(p.fg_primary),
            );
            ui.label(
                RichText::new("Simulated events")
                    .size(12.0)
                    .color(p.fg_secondary),
            );
            if let Some(i) = self.persona {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(ic::X)
                        .on_hover_text("Clear persona filter")
                        .clicked()
                    {
                        self.persona = None;
                    }
                    ui.label(
                        RichText::new(format!("persona · {}", PERSONAS[i].name))
                            .size(12.0)
                            .color(p.accent_text),
                    );
                });
            }
        });
        inset(ui, p, |ui| {
            for attempt in ATTEMPTS
                .iter()
                .filter(|a| self.persona.is_none_or(|i| i == a.persona))
            {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(attempt.at)
                            .monospace()
                            .size(12.0)
                            .color(p.fg_secondary),
                    );
                    ui.add_sized(
                        [135.0, 22.0],
                        Label::new(
                            RichText::new(PERSONAS[attempt.persona].name)
                                .size(12.0)
                                .color(p.fg_secondary),
                        )
                        .halign(Align::Min),
                    );
                    ui.label(RichText::new(attempt.action).size(12.0).color(p.fg_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (label, color) = match attempt.outcome {
                            Outcome::Pass => ("PASS".to_owned(), p.status_pass),
                            Outcome::Confirmed => ("CONFIRMED".to_owned(), p.status_danger),
                            Outcome::Blocked(rail) => (format!("BLOCKED · {rail}"), p.status_warn),
                            Outcome::Unknown => ("UNKNOWN".to_owned(), p.fg_muted),
                        };
                        ui.label(RichText::new(label).size(12.0).strong().color(color));
                    });
                });
            }
        });
    }

    fn coverage(&mut self, ui: &mut Ui, p: Palette, cells: &[[Coverage; 5]]) {
        ui.horizontal_wrapped(|ui| {
            for (i, surface) in SURFACES.iter().enumerate() {
                let row = cells[i];
                let (mark, color) = if row.contains(&Coverage::Found) {
                    (ic::X, p.status_danger)
                } else if row.contains(&Coverage::Clear) {
                    (ic::CHECK, p.status_pass)
                } else {
                    (ic::QUESTION, p.fg_muted)
                };
                ui.label(RichText::new(mark).size(12.0).color(color));
                ui.label(
                    RichText::new(surface.name)
                        .size(12.0)
                        .color(if color == p.fg_muted {
                            p.fg_muted
                        } else {
                            p.fg_secondary
                        }),
                );
                ui.add_space(4.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{}% tested · {} {} untested",
                        coverage_pct(cells),
                        untested_surfaces(cells),
                        if untested_surfaces(cells) == 1 {
                            "surface"
                        } else {
                            "surfaces"
                        }
                    ))
                    .size(12.0)
                    .color(p.fg_secondary),
                );
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_filters_and_patch() {
        let clean = [false; FINDINGS.len()];
        let dismissed = [false; FINDINGS.len()];
        let cells = coverage_cells(&clean);
        assert_eq!(coverage_pct(&cells), 57);
        assert_eq!(untested_surfaces(&cells), 1);

        assert_eq!(status(0, &clean, &dismissed), Status::Confirmed);
        assert_eq!(status(2, &clean, &dismissed), Status::Unknown);
        assert_eq!(status(3, &clean, &dismissed), Status::Fixed);

        // Confirm tier counts and ordering.
        let confirmed: Vec<usize> = (0..FINDINGS.len())
            .filter(|i| status(*i, &clean, &dismissed) == Status::Confirmed)
            .collect();
        assert_eq!(confirmed.len(), 2);
        assert_eq!(severity_rank(FINDINGS[0].severity), 1); // High before Med
        assert!(severity_rank(FINDINGS[0].severity) < severity_rank(FINDINGS[1].severity));

        // Patch removes the finding's found cell from coverage.
        let mut patched = clean;
        patched[0] = true;
        assert_eq!(status(0, &patched, &dismissed), Status::Fixed);
        let after = coverage_cells(&patched);
        assert_eq!(after[0][3], Coverage::Clear);
        assert_eq!(coverage_pct(&after), 57);
        assert_eq!(untested_surfaces(&after), 1);

        // Fixture totals stay coherent with the header.
        assert_eq!(
            PERSONAS.iter().map(|p| p.confirmed as usize).sum::<usize>(),
            3
        );
    }
}
