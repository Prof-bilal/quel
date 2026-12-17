use super::*;

#[derive(Default)]
pub(super) struct Chat {
    focused_once: bool,
    sent: bool,
}

impl App {
    pub(super) fn quick_chat(&mut self, ui: &mut Ui, t: f64) {
        let Some(mut chat) = self.quick.take() else {
            return;
        };
        let id = self.selected;
        let Some(agent) = self.state.agents.iter().find(|a| a.id == id && a.visible) else {
            return;
        };
        let screen = ui.max_rect();
        let center = bounded(agent.pos, screen.size());
        let p = self.palette;
        let low = self.state.mode == UiMode::Low || self.state.reduced;
        let waiting = self.queue.iter().any(|q| q.chat == id);
        let rows = self.activity(id);
        let thread = self.state.chats.entry(id).or_default();
        let mentions = mentions::Picker::new(&self.state.agents, &thread.draft, &self.renderer, p);
        let width = 320_f32.min(screen.width() - 16.);
        let work_height = mentions::Picker::activity_height(&rows);
        let answers = if chat.sent {
            let start = thread
                .messages
                .iter()
                .rposition(|m| m.from == 0)
                .map_or(0, |i| i + 1);
            &thread.messages[start..]
        } else {
            &[]
        };
        let answer = if answers.is_empty() {
            None
        } else {
            let text = answers
                .iter()
                .map(|m| {
                    let author = self.state.agents.iter().find(|a| a.id == m.from);
                    if (m.from != id || answers.len() > 1)
                        && let Some(a) = author
                    {
                        format!("{}  ·  {}", a.name, m.body)
                    } else {
                        m.body.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            Some(
                ui.painter()
                    .layout(text, FontId::proportional(14.), p.fg_primary, width - 32.),
            )
        };
        let answer_height = answer.as_ref().map_or(0., |g| g.size().y.min(116.) + 24.);
        let extra = work_height + answer_height;
        let height = 48. + extra;
        let x = (center.x - width / 2.).clamp(8., screen.width() - width - 8.);
        let y = if center.y < 62. + height {
            center.y + 80.
        } else {
            center.y - 54. - height
        };
        let y = y.clamp(8., (screen.height() - height - 8.).max(8.));
        let rect = Rect::from_min_size(pos2(x, y), vec2(width, height));
        self.regions.push(rect);
        card(ui, rect, 18, p, low);
        if work_height > 0. {
            mentions.activity(
                ui,
                Rect::from_min_size(rect.min, vec2(width, work_height)),
                &rows,
                self.state.reduced,
            );
        }
        if let Some(answer) = answer {
            let area = Rect::from_min_size(
                rect.min + vec2(14., work_height + 12.),
                vec2(width - 28., answer_height - 24.),
            );
            let mut replies = child(ui, "quick-replies", area);
            ScrollArea::vertical()
                .id_salt(("quick-answers", id))
                .stick_to_bottom(true)
                .min_scrolled_height(0.)
                .show(&mut replies, |ui| {
                    let (r, _) = ui.allocate_exact_size(answer.size(), Sense::hover());
                    ui.painter().galley(r.min, answer, p.fg_primary);
                });
        }
        let bar = Rect::from_min_size(rect.min + vec2(0., extra), vec2(width, 48.));
        if extra > 0. {
            ui.painter().hline(
                bar.left() + 12. ..=bar.right() - 12.,
                bar.top(),
                Stroke::new(1_f32, p.border_default),
            );
        }
        let mut inner = child(ui, "quick-chat", bar);
        let input = Id::new(("quick-task", id));
        if !chat.focused_once {
            inner.memory_mut(|m| m.request_focus(input));
            chat.focused_once = true;
        }
        let completed = if mentions.height() > 0. {
            let above = rect.top() - 8.;
            let below = screen.bottom() - rect.bottom() - 8.;
            let h = mentions.height().min(above.max(below));
            let top = if above >= h {
                rect.top() - h
            } else {
                rect.bottom()
            };
            let list = Rect::from_min_size(pos2(x, top), vec2(width, h));
            self.regions.push(list);
            mentions.show(ui, list, input, &mut self.cursor, &mut thread.draft)
        } else {
            false
        };
        let enter = inner.memory(|m| m.has_focus(input))
            && inner.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let field = Rect::from_min_max(bar.min + vec2(14., 6.), bar.max - vec2(84., 6.));
        let mut draft_ui = child(&mut inner, "quick-draft", field);
        let mut layout = mentions::layout(&self.state.agents, p, false);
        let output = TextEdit::singleline(&mut thread.draft)
            .id(input)
            .layouter(&mut layout)
            .min_size(field.size())
            .desired_width(field.width())
            .vertical_align(Align::Center)
            .frame(false)
            .char_limit(4000)
            .hint_text(format!("Ask {}…", agent.name))
            .show(&mut draft_ui);
        mentions.finish_edit(&mut draft_ui, output, completed);
        drop(layout);
        let button = |offset| {
            Rect::from_center_size(pos2(bar.right() - offset, bar.center().y), Vec2::splat(34.))
        };
        let ready = !thread.draft.trim().is_empty() && !waiting;
        let send = super::chat::send_button(&mut inner, button(60.), ready, p);
        if inner
            .put(button(22.), Button::new("×").frame(false))
            .on_hover_text("Close (Esc)")
            .clicked()
        {
            inner.memory_mut(|m| m.surrender_focus(input));
            return;
        }
        if ready && (enter || send.clicked()) {
            self.send_draft(id, t);
            chat.sent = true;
            inner.memory_mut(|m| m.request_focus(input));
            ui.ctx().request_repaint();
        }
        self.quick = Some(chat);
    }
}
