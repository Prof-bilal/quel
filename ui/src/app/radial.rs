use super::*;
use egui_phosphor::regular as icon;
use std::f32::consts::TAU;

pub(super) const GRAPH: usize = 8;
pub(super) const MODEL: usize = 9;
pub(super) const SKILL: usize = 10;
const ACTIONS: [(&str, &str, usize); 5] = [
    ("Chat", icon::CHAT_CIRCLE, 0),
    ("Knowledge graph", icon::GRAPH, GRAPH),
    ("Skills", icon::SPARKLE, SKILL),
    ("Provider", icon::PLUG, 4),
    ("Model", icon::CPU, MODEL),
];

fn buttons(center: Pos2, screen: Rect, rail: Rect, panel: Option<Rect>) -> Vec<Rect> {
    let mut placed = Vec::new();
    for i in 0..ACTIONS.len() {
        // Search either side of the regular pentagon vertex near screen edges.
        let angle = TAU * (i as f32 / 5. - 0.25);
        let mut candidates = [96., 148.].into_iter().flat_map(|radius| {
            (0..60).map(move |step| {
                let offset = ((step + 1) / 2) as f32 * if step % 2 == 0 { -1. } else { 1. };
                let p = center + Vec2::angled(angle + offset * TAU / 60.) * radius;
                Rect::from_center_size(p, Vec2::splat(40.))
            })
        });
        if let Some(r) = candidates.find(|r| {
            screen.shrink(3.).contains_rect(*r)
                && !rail.intersects(*r)
                && !panel.is_some_and(|p| p.intersects(*r))
                && !r.intersects(Rect::from_center_size(
                    center + vec2(0., 57.),
                    vec2(86., 32.),
                ))
                && !placed.iter().any(|other| r.expand(5.).intersects(*other))
        }) {
            placed.push(r);
        }
    }
    // In a narrow strip beside the panel, let shortcuts float above it.
    if placed.len() < ACTIONS.len() && panel.is_some() {
        return buttons(center, screen, rail, None);
    }
    placed
}

impl App {
    pub(super) fn radial_menu(
        &mut self,
        ui: &mut Ui,
        hovered: Option<u64>,
        rail: Rect,
        panel: Option<Rect>,
    ) {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let previous = self.hovered_agent.take();
        let Some(pointer) = pointer else { return };
        let screen = ui.max_rect();
        let Some((id, center, targets, radius)) =
            [previous, hovered].into_iter().flatten().find_map(|id| {
                let agent = self.state.agents.iter().find(|a| a.visible && a.id == id)?;
                let center = bounded(agent.pos, screen.size());
                let targets = buttons(center, screen, rail, panel);
                let radius = targets
                    .iter()
                    .map(|r| r.center().distance(center))
                    .fold(96., f32::max)
                    + 31.;
                (pointer.distance(center) <= radius).then_some((id, center, targets, radius))
            })
        else {
            return;
        };
        self.hovered_agent = Some(id);
        // Keep pointer focus across the gaps on the transparent Wayland layer.
        for row in -6..6 {
            let y = row as f32 * radius / 6.;
            let half = (radius.powi(2) - (y + radius / 12.).powi(2)).sqrt() + 4.;
            self.regions.push(Rect::from_min_size(
                center + vec2(-half, y),
                vec2(half * 2., radius / 6. + 1.),
            ));
        }
        let p = self.palette;
        for (r, (label, glyph, action)) in targets.into_iter().zip(ACTIONS) {
            let response = ui
                .interact(r, Id::new(("agent-action", id, action)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let hot = response.hovered() || response.is_pointer_button_down_on();
            let c = r.center();
            ui.painter()
                .circle_filled(c + vec2(0., 2.), 21., Color32::from_black_alpha(55));
            ui.painter().circle(
                c,
                20.,
                if hot { p.accent_primary } else { p.bg_panel },
                Stroke::new(1_f32, if hot { p.accent_text } else { p.border_strong }),
            );
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(21.),
                if hot {
                    p.accent_on_primary
                } else {
                    p.fg_primary
                },
            );
            if response.clicked() {
                self.hovered_agent = None;
                self.error.clear();
                if action == 0 {
                    self.selected = id;
                    self.panel = None;
                    self.quick = Some(quick_chat::Chat::default());
                    ui.ctx().request_repaint();
                } else {
                    self.selected = id;
                    self.panel = Some(action);
                }
                return;
            }
            response.on_hover_text(label);
        }
    }

    pub(super) fn agent_options(&mut self, ui: &mut Ui, panel: usize) {
        let Some(a) = self.state.agents.iter_mut().find(|a| a.id == self.selected) else {
            return;
        };
        ui.heading(&a.name);
        ui.add_space(8.);
        if panel == SKILL {
            skills::picker(ui, a, &self.state.skills);
            if let Some(skill) = skills::custom(a, &self.state.skills) {
                ui.label(&skill.description);
                ui.weak(&skill.instructions);
            }
            return;
        }
        if panel == MODEL {
            for (i, name) in MODELS.iter().enumerate() {
                if !self.state.enabled[i] {
                    continue;
                }
                ui.radio_value(&mut a.model, i, *name);
            }
            return;
        }
        let count = self.state.chats.get(&a.id).map_or(0, |t| t.messages.len());
        let nodes = [
            ("Role", a.role.clone()),
            ("Skill", skills::name(a, &self.state.skills).to_owned()),
            ("Model", MODELS[a.model].to_owned()),
            ("Chat", format!("{count} messages")),
        ];
        let p = self.palette;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 250.), Sense::hover());
        let hub = area.center();
        for ((kind, value), (x, y)) in
            nodes
                .into_iter()
                .zip([(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)])
        {
            let point = hub + vec2(x * area.width() * 0.25, y * 85.);
            ui.painter()
                .line_segment([hub, point], Stroke::new(1.5_f32, p.border_strong));
            let rect = Rect::from_center_size(point, vec2(area.width() * 0.48, 60.));
            ui.painter().rect_filled(rect, 10, p.bg_elevated);
            ui.painter().text(
                point - vec2(0., 11.),
                Align2::CENTER_CENTER,
                kind,
                FontId::proportional(12.),
                p.accent_text,
            );
            let mut node = child(ui, kind, rect.shrink(5.));
            node.add_space(25.);
            node.vertical_centered(|ui| ui.add(Label::new(value).truncate()));
        }
        ui.painter().circle_filled(hub, 25., p.bg_selected);
        ui.painter().text(
            hub,
            Align2::CENTER_CENTER,
            icon::ROBOT,
            FontId::proportional(25.),
            p.accent_text,
        );
        ui.weak("Instructions");
        ui.label(&a.prompt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_buttons_stay_reachable() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let rail = Rect::from_min_size(pos2(16., 16.), vec2(60., 425.));
        let panel = Rect::from_min_size(pos2(88., 16.), vec2(355., 688.));
        for center in [
            pos2(1220., 55.),
            pos2(1220., 638.),
            pos2(60., 638.),
            pos2(450., 55.),
            pos2(450., 638.),
        ] {
            let targets = buttons(center, screen, rail, Some(panel));
            assert_eq!(targets.len(), 5, "{center:?}");
        }
    }

    #[test]
    fn hover_builder_then_click_each_shortcut() {
        let ctx = Context::default();
        let mut app = App::new_software(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
        let center = bounded(app.state.agents[2].pos, screen.size());
        let frame = |app: &mut App, event: Event| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen),
                    events: vec![event],
                    ..Default::default()
                },
                |ctx| app.ui(ctx),
            );
        };
        for (i, (_, _, panel)) in ACTIONS.into_iter().enumerate() {
            app.panel = None;
            frame(&mut app, Event::PointerMoved(center));
            frame(&mut app, Event::PointerMoved(center));
            assert_eq!(app.hovered_agent, Some(3));
            let delta = Vec2::angled(TAU * (i as f32 / 5. - 0.25)) * 96.;
            let pos = center + delta;
            for step in 1..=10 {
                let point = center + delta * (step as f32 / 10.);
                assert!(app.regions.iter().any(|r| r.contains(point)));
                frame(&mut app, Event::PointerMoved(point));
                assert_eq!(app.hovered_agent, Some(3));
            }
            for pressed in [true, false] {
                frame(
                    &mut app,
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                );
            }
            assert_eq!(app.panel, (panel != 0).then_some(panel));
            assert_eq!(app.quick.is_some(), panel == 0);
            app.quick = None;
            assert_eq!(app.selected, 3);
            assert_eq!(app.hovered_agent, None);
        }
        frame(&mut app, Event::PointerMoved(center));
        frame(&mut app, Event::PointerGone);
        assert_eq!(app.hovered_agent, None);
    }
}
