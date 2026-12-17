use super::*;

pub(super) struct Picker<'a> {
    agents: &'a [Agent],
    options: Vec<&'a Agent>,
    renderer: &'a Renderer,
    palette: design::Palette,
}

impl<'a> Picker<'a> {
    pub(super) fn new(
        agents: &'a [Agent],
        draft: &str,
        renderer: &'a Renderer,
        palette: design::Palette,
    ) -> Self {
        let query = draft.rsplit_once('@').map(|(_, q)| q.to_lowercase());
        let options = agents
            .iter()
            .filter(|a| {
                query
                    .as_ref()
                    .is_some_and(|q| a.name.to_lowercase().starts_with(q))
            })
            .collect();
        Self {
            agents,
            options,
            renderer,
            palette,
        }
    }

    pub(super) fn activity_height(rows: &[(u64, activity::Stage)]) -> f32 {
        if rows.is_empty() {
            0.
        } else {
            rows.len().min(4) as f32 * MENTION_ROW + 10.
        }
    }

    pub(super) fn activity(
        &self,
        ui: &mut Ui,
        list: Rect,
        rows: &[(u64, activity::Stage)],
        reduced: bool,
    ) {
        ui.painter().rect(
            list,
            14,
            self.palette.bg_card,
            Stroke::new(1_f32, self.palette.border_default),
            StrokeKind::Inside,
        );
        let mut menu = child(ui, "work-status", list.shrink(5.));
        menu.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical()
            .id_salt("work-rows")
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
            .show(&mut menu, |ui| {
                for &(id, stage) in rows {
                    if let Some(a) = self.agents.iter().find(|a| a.id == id) {
                        mention_row(
                            ui,
                            self.renderer,
                            a,
                            stage == activity::Stage::Working,
                            self.palette,
                            Some((stage, reduced)),
                        );
                    }
                }
            });
    }

    pub(super) fn height(&self) -> f32 {
        if self.options.is_empty() {
            0.
        } else {
            self.options.len().min(4) as f32 * MENTION_ROW + 10.
        }
    }

    pub(super) fn show(
        &self,
        ui: &mut Ui,
        list: Rect,
        input: Id,
        cursor: &mut usize,
        draft: &mut String,
    ) -> bool {
        let options = &self.options;
        let p = self.palette;
        let mut choice = None;
        if !options.is_empty() {
            *cursor %= options.len();
            let mut moved = false;
            if ui.memory(|m| m.has_focus(input)) {
                ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        moved = true;
                        *cursor = (*cursor + 1) % options.len();
                    }
                    if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        moved = true;
                        *cursor = (*cursor + options.len() - 1) % options.len();
                    }
                    if i.consume_key(Modifiers::NONE, Key::Tab)
                        || i.consume_key(Modifiers::NONE, Key::Enter)
                    {
                        choice = Some(*cursor);
                    }
                });
            }
            ui.painter().rect(
                list,
                14,
                p.bg_card,
                Stroke::new(1_f32, p.border_default),
                StrokeKind::Inside,
            );
            let mut menu = child(ui, "mentions", list.shrink(5.));
            menu.spacing_mut().item_spacing.y = 0.;
            ScrollArea::vertical()
                .id_salt("mention-options")
                .min_scrolled_height(0.)
                .auto_shrink([false, false])
                .show(&mut menu, |ui| {
                    for (i, a) in options.iter().enumerate() {
                        let row = mention_row(ui, self.renderer, a, i == *cursor, p, None);
                        if row.clicked() {
                            choice = Some(i);
                        }
                        if i == *cursor && moved {
                            row.scroll_to_me(None);
                        }
                    }
                });
        }
        if let Some(i) = choice {
            draft.truncate(draft.rfind('@').unwrap());
            draft.push_str(&format!("@{} ", options[i].name));
            *cursor = 0;
            ui.memory_mut(|m| m.request_focus(input));
        }

        choice.is_some()
    }

    pub(super) fn finish_edit(
        &self,
        ui: &mut Ui,
        output: egui::text_edit::TextEditOutput,
        completed: bool,
    ) {
        if completed {
            let mut state = output.state;
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(output.galley.text().chars().count()),
                )));
            state.store(ui.ctx(), output.response.id);
        }
        ui.shrink_clip_rect(output.text_clip_rect);
        let mut avatars = matched(self.agents, output.galley.text());
        for row in &output.galley.rows {
            for glyph in &row.glyphs {
                if glyph.chr != '@' {
                    continue;
                }
                if let Some((_, Some(a))) = avatars.next() {
                    let center = output.galley_pos
                        + vec2(row.pos.x + glyph.pos.x - 12., row.rect().center().y);
                    self.renderer.draw_thumbnail(
                        ui,
                        Rect::from_center_size(center, Vec2::splat(21.)),
                        a.look,
                    );
                }
            }
        }
    }
}

fn matched<'a>(
    agents: &'a [Agent],
    text: &'a str,
) -> impl Iterator<Item = (usize, Option<&'a Agent>)> {
    text.match_indices('@')
        .map(move |(i, _)| (i, mentioned_agent(agents, &text[i + 1..])))
}

pub(super) fn layout(
    agents: &[Agent],
    p: design::Palette,
    multiline: bool,
) -> impl FnMut(&Ui, &dyn TextBuffer, f32) -> std::sync::Arc<Galley> + '_ {
    move |ui, buf, width| {
        let text = buf.as_str();
        let mut job = text::LayoutJob::default();
        if multiline {
            job.wrap.max_width = width;
        }
        job.break_on_newline = multiline;
        let base = TextFormat {
            font_id: TextStyle::Body.resolve(ui.style()),
            color: p.fg_primary,
            ..Default::default()
        };
        let mut start = 0;
        for (i, agent) in matched(agents, text) {
            let Some(a) = agent else { continue };
            if i > start {
                job.append(&text[start..i], 0., base.clone());
            }
            start = i
                + 1
                + text[i + 1..]
                    .chars()
                    .take(a.name.chars().count())
                    .map(char::len_utf8)
                    .sum::<usize>();
            job.append(
                &text[i..start],
                24.,
                TextFormat {
                    color: p.accent_text,
                    ..base.clone()
                },
            );
        }
        if start < text.len() || text.is_empty() {
            job.append(&text[start..], 0., base);
        }
        ui.fonts(|f| f.layout_job(job))
    }
}

const MENTION_ROW: f32 = 38.;

fn mention_row(
    ui: &mut Ui,
    renderer: &Renderer,
    agent: &Agent,
    selected: bool,
    p: design::Palette,
    stage: Option<(activity::Stage, bool)>,
) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), MENTION_ROW),
        if stage.is_some() {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if selected || response.hovered() {
        ui.painter().rect_filled(
            r.shrink2(vec2(0., 1.)),
            9,
            if response.hovered() {
                p.bg_hover
            } else {
                p.bg_elevated
            },
        );
    }
    let left = r.left_center();
    renderer.draw_thumbnail(
        ui,
        Rect::from_center_size(left + vec2(19., 0.), Vec2::splat(26.)),
        agent.look,
    );
    let role = if agent.role.trim().is_empty() {
        "Assistant"
    } else {
        agent.role.trim()
    };
    let mut end = r.right() - 10.;
    if let Some((stage, reduced)) = stage {
        end = stage.badge(ui, pos2(end, left.y), p, reduced) - 8.;
    } else if r.width() >= 260. {
        let tag = ui.painter().text(
            pos2(end, left.y),
            Align2::RIGHT_CENTER,
            "Agent",
            FontId::proportional(11.),
            p.fg_secondary,
        );
        let icon = ui.painter().text(
            tag.left_center() - vec2(4., 0.),
            Align2::RIGHT_CENTER,
            egui_phosphor::regular::ROBOT,
            FontId::proportional(14.),
            p.fg_secondary,
        );
        end = icon.left() - 9.;
    }
    let start = left + vec2(38., 0.);
    // Paint text without nested selectable labels so the entire row is one target.
    let draw = |origin: Pos2, value: &str, size, color, width| {
        let mut job =
            text::LayoutJob::simple_singleline(value.to_owned(), FontId::proportional(size), color);
        job.wrap = text::TextWrapping::truncate_at_width(width);
        let galley = ui.painter().layout_job(job);
        let size = galley.size();
        ui.painter()
            .galley(origin - vec2(0., size.y / 2.), galley, color);
        size.x
    };
    let name_width = draw(
        start,
        &agent.name,
        14.,
        p.fg_primary,
        (end - start.x) * 0.55,
    );
    let role_start = start + vec2(name_width + 8., 0.);
    draw(role_start, role, 12., p.fg_secondary, end - role_start.x);
    if stage.is_some() {
        return response;
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{} · {}", agent.name, role))
}
