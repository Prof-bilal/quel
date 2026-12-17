use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Waiting,
    Working,
    Done,
    Error,
}

pub(super) struct ResultRow {
    pub chat: u64,
    pub from: u64,
    pub stage: Stage,
    pub until: f64,
}

impl App {
    pub(super) fn activity(&self, chat: u64) -> Vec<(u64, Stage)> {
        let mut rows = Vec::new();
        for (index, q) in self.queue.iter().enumerate() {
            if q.chat == chat && !rows.iter().any(|&(id, _)| id == q.from) {
                rows.push((
                    q.from,
                    if index == 0 {
                        Stage::Working
                    } else {
                        Stage::Waiting
                    },
                ));
            }
        }
        for result in self.results.iter().rev() {
            if result.chat == chat && !rows.iter().any(|&(id, _)| id == result.from) {
                rows.push((result.from, result.stage));
            }
        }
        rows
    }

    pub(super) fn record_result(&mut self, q: &Reply, t: f64) {
        self.results
            .retain(|r| r.chat != q.chat || r.from != q.from);
        let error = q.status == "Error";
        self.results.push(ResultRow {
            chat: q.chat,
            from: q.from,
            stage: if error { Stage::Error } else { Stage::Done },
            until: t + if error { 6. } else { 3. },
        });
        if !self.queue.iter().any(|pending| pending.chat == q.chat) {
            for row in self.results.iter_mut().filter(|r| r.chat == q.chat) {
                row.until = row.until.max(t + 3.);
            }
        }
    }
}

impl Stage {
    pub(super) fn badge(self, ui: &Ui, right: Pos2, p: design::Palette, reduced: bool) -> f32 {
        let (text, color) = match self {
            Self::Working => ("Working", p.accent_text),
            Self::Waiting => ("Waiting", p.fg_secondary),
            Self::Done => ("Done", p.status_pass),
            Self::Error => ("Error", p.status_danger),
        };
        let label = ui
            .painter()
            .layout_no_wrap(text.into(), FontId::proportional(12.), color);
        let inset = if self == Self::Working { 31. } else { 18. };
        let width = label.size().x + inset + 10.;
        let rect = Rect::from_center_size(right - vec2(width / 2., 0.), vec2(width, 23.));
        ui.painter()
            .rect_filled(rect, 12, p.bg_card.lerp_to_gamma(color, 0.14));
        if self == Self::Working {
            let tick = (ui.input(|i| i.time) * 4.) as usize;
            for i in 0..3 {
                let bright = reduced || tick % 3 == i;
                ui.painter().circle_filled(
                    rect.left_center() + vec2(10. + i as f32 * 6., 0.),
                    2.,
                    if bright {
                        color
                    } else {
                        color.gamma_multiply(0.4)
                    },
                );
            }
        } else {
            ui.painter()
                .circle_filled(rect.left_center() + vec2(10., 0.), 3., color);
        }
        ui.painter().galley(
            rect.left_center() + vec2(inset, -label.size().y / 2.),
            label,
            color,
        );
        rect.left()
    }
}
