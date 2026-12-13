use super::*;

impl Vault {
    pub(crate) fn research_count(&self) -> usize {
        self.research.len()
    }
}

fn href(site: &str) -> String {
    if site.starts_with("http://") || site.starts_with("https://") {
        site.to_owned()
    } else {
        format!("https://{site}")
    }
}

impl MockResearch {
    fn stage(&self, p: Palette) -> (&'static str, Color32) {
        if self.sites.is_empty() {
            ("Needs sources", p.status_warn)
        } else if self.status == "Reviewed" {
            ("Reviewed", p.status_pass)
        } else if self.status.starts_with("Ready") {
            ("Ready for review", p.accent_text)
        } else {
            ("Researching", p.accent_text)
        }
    }
}

impl Library {
    pub(crate) fn new_research(&mut self) {
        self.creating = true;
        self.adding_link = false;
        self.mock_url.clear();
        self.mock_task.clear();
    }

    pub(super) fn show_ledger(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette, h: f32) -> bool {
        let mut changed = false;
        if let Some((start, label)) = self.copy_notice {
            if ui.input(|i| i.time) - start < 1.6 {
                Area::new(Id::new("research-copy"))
                    .order(Order::Tooltip)
                    .fixed_pos(ui.clip_rect().right_bottom() - vec2(145., 52.))
                    .show(ui.ctx(), |ui| {
                        Frame::new()
                            .fill(p.bg_elevated)
                            .corner_radius(8)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.colored_label(p.status_pass, label);
                            });
                    });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(1600));
            } else {
                self.copy_notice = None;
            }
        }
        let w = ui.available_width();
        let wide = w >= 700.;
        let left = (w * 0.32).clamp(248., 345.);
        ui.spacing_mut().item_spacing = vec2(12., 8.);
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(left, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left);
                    ScrollArea::vertical()
                        .id_salt("research-list")
                        .max_height(h)
                        .show(ui, |ui| self.tasks(ui, v, p));
                });
                let width = ui.available_width();
                ui.allocate_ui_with_layout(vec2(width, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ScrollArea::vertical()
                        .id_salt(("research-detail", self.creating, self.research_target))
                        .max_height(h)
                        .show(ui, |ui| changed = self.detail(ui, v, p));
                });
            });
        } else {
            ScrollArea::vertical()
                .id_salt("research-compact")
                .max_height(h)
                .show(ui, |ui| {
                    if !self.creating && !v.research.is_empty() {
                        ComboBox::from_id_salt("task-picker")
                            .width(ui.available_width())
                            .truncate()
                            .selected_text(
                                v.research
                                    .get(self.research_target)
                                    .map_or("Choose task", |t| &t.title),
                            )
                            .show_ui(ui, |ui| self.tasks(ui, v, p));
                    }
                    changed = self.detail(ui, v, p);
                });
        }
        changed
    }

    fn tasks(&mut self, ui: &mut Ui, v: &Vault, p: Palette) {
        ui.strong("Research tasks");
        form::field(
            ui,
            p,
            &mut self.research_filter,
            "Search tasks or websites",
            100,
        );
        let query = self.research_filter.trim().to_lowercase();
        let mut any = false;
        for (i, t) in v.research.iter().enumerate() {
            if !t.title.to_lowercase().contains(&query)
                && !t.sites.iter().any(|s| s.to_lowercase().contains(&query))
            {
                continue;
            }
            any = true;
            let active = !self.creating && self.research_target == i;
            let (stage, color) = t.stage(p);
            let row = Frame::new()
                .inner_margin(12)
                .corner_radius(10)
                .fill(if active { p.bg_selected } else { p.bg_card })
                .stroke(Stroke::new(
                    1_f32,
                    if active {
                        p.accent_primary
                    } else {
                        p.border_subtle
                    },
                ))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(Label::new(RichText::new(&t.title).strong()).wrap());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(stage).size(12.).color(color));
                        muted(
                            ui,
                            p,
                            format!(
                                "{} {}",
                                t.sites.len(),
                                if t.sites.len() == 1 { "link" } else { "links" }
                            ),
                        );
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if row.clicked() {
                self.research_target = i;
                self.creating = false;
                self.adding_link = false;
                self.mock_url.clear();
            }
        }
        if !any {
            muted(
                ui,
                p,
                if v.research.is_empty() {
                    "No tasks yet"
                } else {
                    "No matching tasks"
                },
            );
        }
    }

    fn detail(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette) -> bool {
        let mut changed = false;
        card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !self.creating && v.research.is_empty() {
                form::tile(ui, p, ic::BOOK_OPEN);
                ui.heading("What do you want to investigate?");
                muted(
                    ui,
                    p,
                    "Create a task to collect websites, record findings and share a brief.",
                );
                if action(ui, p, "Create first task") {
                    self.new_research();
                }
                return;
            }
            if self.creating {
                let close = form::header(ui, p, ic::MAGNIFYING_GLASS, "New research task");
                form::label(ui, p, "Research question");
                form::field(
                    ui,
                    p,
                    &mut self.mock_task,
                    "What should the team investigate?",
                    180,
                );
                form::label(ui, p, "Starting website (optional)");
                form::field(ui, p, &mut self.mock_url, "https://example.com/docs", 2048);
                let link = self.valid_link(ui, p, &[]);
                let (cancel, save) = form::footer(
                    ui,
                    p,
                    "Create task",
                    !self.mock_task.trim().is_empty()
                        && (self.mock_url.trim().is_empty() || link.is_some()),
                );
                if save {
                    v.research.insert(
                        0,
                        MockResearch {
                            title: self.mock_task.trim().into(),
                            status: "Researching".into(),
                            sites: link.into_iter().collect(),
                            finding: String::new(),
                        },
                    );
                    self.research_target = 0;
                    self.research_filter.clear();
                    changed = true;
                }
                if close || cancel || save {
                    self.creating = false;
                    self.mock_url.clear();
                    self.mock_task.clear();
                }
                return;
            }
            let Some(task) = v.research.get_mut(self.research_target) else {
                return;
            };
            let (stage, color) = task.stage(p);
            ui.horizontal_wrapped(|ui| {
                Frame::new()
                    .fill(color.gamma_multiply(0.12))
                    .corner_radius(12)
                    .inner_margin(Margin::symmetric(9, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(stage).size(12.).color(color));
                    });
                muted(ui, p, "Local preview · Websites aren’t fetched");
            });
            ui.add(Label::new(RichText::new(&task.title).size(20.).strong()).wrap());
            ui.add_space(4.);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(icon(ic::LINK_SIMPLE).color(p.accent_text));
                ui.strong(format!("Sources  {}", task.sites.len()));
                if !self.adding_link && ui.button("+  Add link").clicked() {
                    self.adding_link = true;
                    self.mock_url.clear();
                }
            });
            if self.adding_link {
                form::field(ui, p, &mut self.mock_url, "https://example.com/docs", 2048);
                let link = self.valid_link(ui, p, &task.sites);
                let (cancel, save) = form::footer(ui, p, "Save link", link.is_some());
                if save && let Some(link) = link {
                    task.sites.push(link);
                    task.status = "Ready for review".into();
                    changed = true;
                }
                if cancel || save {
                    self.adding_link = false;
                    self.mock_url.clear();
                }
            } else if task.sites.is_empty() {
                muted(ui, p, "Add a website to start collecting evidence.");
            }
            let mut remove = None;
            for (i, site) in task.sites.iter().enumerate() {
                let url = href(site);
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(9)
                    .corner_radius(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            muted(ui, p, format!("[{}]", i + 1));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .button(icon(ic::X))
                                    .on_hover_text("Remove link")
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                                if ui
                                    .button(icon(ic::COPY))
                                    .on_hover_text("Copy link")
                                    .clicked()
                                {
                                    ui.ctx().copy_text(url.clone());
                                    self.copy_notice = Some((ui.input(|i| i.time), "Link copied"));
                                }
                                let w = ui.available_width();
                                ui.allocate_ui_with_layout(
                                    vec2(w, 24.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                Label::new(
                                                    RichText::new(
                                                        url.trim_start_matches("https://"),
                                                    )
                                                    .color(p.accent_text),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(&url)
                                            .clicked()
                                        {
                                            ui.ctx().open_url(OpenUrl::new_tab(&url));
                                        }
                                    },
                                );
                            });
                        });
                    });
            }
            if let Some(i) = remove {
                task.sites.remove(i);
                task.status = "Ready for review".into();
                changed = true;
            }
            ui.add_space(4.);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(icon(ic::BOOK_OPEN).color(p.accent_text));
                ui.strong("Findings");
            });
            if task.status.ends_with(" · mock")
                && task.finding == "Agents are comparing saved references. This is sample activity."
            {
                task.finding.clear();
                task.status = "Researching".into();
                changed = true;
            }
            changed |= ui
                .add(
                    TextEdit::multiline(&mut task.finding)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4)
                        .margin(12)
                        .char_limit(5000)
                        .hint_text(
                            RichText::new("Record what you learned and any open questions…")
                                .color(p.fg_muted),
                        ),
                )
                .changed();
            if changed {
                task.status = "Ready for review".into();
            }
            ui.horizontal_wrapped(|ui| {
                let ready = !task.finding.trim().is_empty() && !task.sites.is_empty();
                if task.status != "Reviewed"
                    && ui
                        .add_enabled(
                            ready,
                            Button::new(RichText::new("Mark reviewed").color(p.accent_on_primary))
                                .fill(p.accent_primary)
                                .corner_radius(8)
                                .min_size(vec2(122., 32.)),
                        )
                        .on_disabled_hover_text("Add a source and a finding first")
                        .clicked()
                {
                    task.status = "Reviewed".into();
                    changed = true;
                }
                if ui.button("Copy brief").clicked() {
                    self.copy_notice = Some((ui.input(|i| i.time), "Brief copied"));
                    let links = task
                        .sites
                        .iter()
                        .enumerate()
                        .map(|(i, s)| format!("[{}] {}", i + 1, href(s)))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx()
                        .copy_text(format!("{}\n\n{}\n\n{}", task.title, task.finding, links));
                }
            });
        });
        changed
    }

    fn valid_link(&self, ui: &mut Ui, p: Palette, sites: &[String]) -> Option<String> {
        if self.mock_url.trim().is_empty() {
            return None;
        }
        let mut source = Source {
            url: self.mock_url.clone(),
            ..Default::default()
        };
        if let Err(error) = source.validate() {
            ui.colored_label(p.status_warn, error);
            return None;
        }
        if sites
            .iter()
            .any(|s| Url::parse(&href(s)).is_ok_and(|u| u.as_str() == source.url))
        {
            ui.colored_label(p.status_warn, "This website is already saved.");
            return None;
        }
        Some(source.url)
    }
}
