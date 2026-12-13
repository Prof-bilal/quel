use super::*;

pub(super) fn custom<'a>(a: &Agent, catalog: &'a [CustomSkill]) -> Option<&'a CustomSkill> {
    a.custom_skill
        .and_then(|id| catalog.iter().find(|s| s.id == id))
}
pub(super) fn name<'a>(a: &Agent, catalog: &'a [CustomSkill]) -> &'a str {
    custom(a, catalog).map_or(SKILLS[a.skill], |s| s.name.as_str())
}
pub(super) fn picker(ui: &mut Ui, a: &mut Agent, catalog: &[CustomSkill]) {
    ComboBox::from_id_salt(("skill", a.id))
        .width(ui.available_width())
        .height(320.)
        .truncate()
        .selected_text(name(a, catalog))
        .show_ui(ui, |ui| {
            for (i, label) in SKILLS.iter().enumerate() {
                if ui
                    .selectable_label(a.custom_skill.is_none() && a.skill == i, *label)
                    .clicked()
                {
                    a.skill = i;
                    a.custom_skill = None;
                }
            }
            if !catalog.is_empty() {
                ui.separator();
            }
            for skill in catalog {
                ui.selectable_value(&mut a.custom_skill, Some(skill.id), &skill.name);
            }
        });
}

impl App {
    pub(super) fn skills_ui(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let width = ui.available_width() - 4.;
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 10.;
        if ui
            .add_sized(
                [width, 40.],
                Button::new(
                    RichText::new("+  Create skill")
                        .strong()
                        .color(p.accent_on_primary),
                )
                .fill(p.accent_primary)
                .corner_radius(11)
                .stroke(Stroke::NONE),
            )
            .clicked()
        {
            self.skill_draft = CustomSkill {
                id: self.state.next_skill,
                name: String::new(),
                description: String::new(),
                instructions: String::new(),
            };
            self.skill_error.clear();
            self.create_skill = true;
        }
        ui.label(
            RichText::new("Agent assignments")
                .size(13.)
                .color(p.fg_secondary),
        );
        for a in &mut self.state.agents {
            Frame::new()
                .fill(p.bg_card)
                .stroke(Stroke::new(1_f32, p.border_default))
                .corner_radius(15)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(width - 26.);
                    ui.spacing_mut().item_spacing.y = 6.;
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(38.), Sense::hover());
                        self.renderer.draw_thumbnail(ui, r, a.look);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.add(
                                Label::new(RichText::new(&a.name).strong().size(15.)).truncate(),
                            );
                            if !a.role.is_empty() {
                                ui.add(
                                    Label::new(
                                        RichText::new(&a.role).size(12.).color(p.fg_secondary),
                                    )
                                    .truncate(),
                                );
                            }
                        });
                    });
                    ui.spacing_mut().interact_size.y = 32.;
                    ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(9);
                    picker(ui, a, &self.state.skills);
                    let desc = custom(a, &self.state.skills)
                        .map_or(builtin_description(a.skill), |s| s.description.as_str());
                    ui.add(Label::new(RichText::new(desc).size(12.).color(p.fg_secondary)).wrap());
                });
        }
        if !self.state.skills.is_empty() {
            ui.label(RichText::new("Custom skills").color(p.fg_secondary));
            for skill in &self.state.skills {
                ui.push_id(skill.id, |ui| {
                    ui.collapsing(&skill.name, |ui| {
                        ui.label(&skill.description);
                        if !skill.instructions.is_empty() {
                            ui.weak(&skill.instructions);
                        }
                    });
                });
            }
        }
    }

    pub(super) fn skill_modal(&mut self, ctx: &Context) {
        let p = self.palette;
        let mut save = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("create-skill-modal"))
            .frame(
                Frame::popup(&ctx.style())
                    .inner_margin(22)
                    .corner_radius(18)
                    .stroke(Stroke::new(1_f32, p.border_strong)),
            )
            .show(ctx, |ui| {
                ui.set_width(360_f32.min(ctx.screen_rect().width() - 56.));
                ui.spacing_mut().interact_size.y = 36.;
                ui.visuals_mut().text_edit_bg_color = Some(p.bg_card);
                ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(9);
                ui.heading("Create a skill");
                ui.label(
                    RichText::new("Give your agents a reusable way to work.").color(p.fg_secondary),
                );
                ui.add_space(12.);
                ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 218.).max(70.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Name").strong());
                        ui.add(
                            TextEdit::singleline(&mut self.skill_draft.name)
                                .hint_text("e.g. Release notes")
                                .char_limit(32)
                                .margin(Margin::symmetric(10, 9))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(9.);
                        ui.label(RichText::new("Description").strong());
                        ui.add(
                            TextEdit::multiline(&mut self.skill_draft.description)
                                .hint_text("A short summary shown in the skills list")
                                .desired_rows(2)
                                .char_limit(120)
                                .margin(Margin::symmetric(10, 9))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(9.);
                        ui.label(RichText::new("Instructions").strong());
                        ui.add(
                            TextEdit::multiline(&mut self.skill_draft.instructions)
                                .hint_text("Describe the steps and expectations for this skill")
                                .desired_rows(5)
                                .char_limit(4000)
                                .margin(Margin::symmetric(10, 9))
                                .desired_width(f32::INFINITY),
                        );
                    });
                if !self.skill_error.is_empty() {
                    ui.colored_label(p.status_danger, &self.skill_error);
                }
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    cancel = ui
                        .add_sized([88., 36.], Button::new("Cancel").corner_radius(10))
                        .clicked();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        save = ui
                            .add(
                                Button::new(
                                    RichText::new("Create skill")
                                        .color(p.accent_on_primary)
                                        .strong(),
                                )
                                .fill(p.accent_primary)
                                .stroke(Stroke::NONE)
                                .corner_radius(9),
                            )
                            .clicked();
                    });
                });
            });

        // Route the modal and its dismissal backdrop to the Wayland layer.
        self.regions.push(ctx.screen_rect());
        if cancel || modal.should_close() {
            self.create_skill = false;
            self.skill_error.clear();
        } else if save {
            self.save_skill();
        }
        if !self.create_skill {
            ctx.request_repaint();
        }
    }

    fn save_skill(&mut self) {
        let draft = &mut self.skill_draft;
        let name = draft.name.trim();
        if name.is_empty() {
            self.skill_error = "Enter a skill name.".into();
            return;
        }
        if SKILLS
            .iter()
            .copied()
            .chain(self.state.skills.iter().map(|s| s.name.as_str()))
            .any(|n| n.to_lowercase() == name.to_lowercase())
        {
            self.skill_error = "That skill name is already in use.".into();
            return;
        }
        draft.name = name.to_owned();
        draft.description = draft.description.trim().to_owned();
        draft.instructions = draft.instructions.trim().to_owned();
        if draft.description.is_empty() {
            draft.description = "Custom reusable skill".into();
        }
        self.state.skills.push(draft.clone());
        self.state.next_skill += 1;
        self.skill_error.clear();
        self.create_skill = false;
        self.persist();
    }
}
fn builtin_description(index: usize) -> &'static str {
    match index {
        1 => "Break work into clear steps and keep the team aligned.",
        2 => "Research a question and summarize useful findings.",
        3 => "Review changes for bugs, gaps, and test coverage.",
        4 => "Write clear drafts for a specific audience.",
        _ => "No skill assigned yet.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skill_validation_and_assignment() {
        let ctx = Context::default();
        let mut app = App::init(&ctx, Renderer::headless(), false, UiMode::Low);
        app.panel = Some(3);
        let frame = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 800.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            )
        };
        let click = |app: &mut App, label: &str| {
            frame(app, vec![]);
            let out = frame(app, vec![]);
            let pos = out
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() / 2.)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
            assert!(app.regions.iter().any(|r| r.contains(pos)));
            frame(app, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        click(&mut app, "+  Create skill");
        click(&mut app, "Create skill");
        assert!(app.create_skill && !app.skill_error.is_empty());
        click(&mut app, "e.g. Release notes");
        frame(&mut app, vec![Event::Text(" Release notes ".into())]);
        click(
            &mut app,
            "Describe the steps and expectations for this skill",
        );
        frame(&mut app, vec![Event::Text("Summarize the changes.".into())]);
        click(&mut app, "Create skill");
        assert!(!app.create_skill);
        assert_eq!(app.state.skills[0].name, "Release notes");
        assert_eq!(app.state.skills[0].instructions, "Summarize the changes.");
        click(&mut app, "Planning");
        assert!(Popup::is_any_open(&ctx));
        click(&mut app, "Release notes");
        assert_eq!(app.state.agents[0].custom_skill, Some(1));
        let path = std::env::temp_dir().join(format!("quel-skills-{}.json", rand::random::<u64>()));
        app.state.save_to(path.clone()).unwrap();
        let read = State::load_from(path.clone());
        std::fs::remove_file(path).unwrap();
        assert_eq!(name(&read.agents[0], &read.skills), "Release notes");
        click(&mut app, "+  Create skill");
        app.skill_draft.name = "release notes".into();
        click(&mut app, "Create skill");
        assert!(app.create_skill && !app.skill_error.is_empty());
        click(&mut app, "Cancel");
        assert!(!app.create_skill);
        assert_eq!(app.state.skills.len(), 1);
    }
}
