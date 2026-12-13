//! Drive the real overlay with egui events, including rail navigation and Arena.
use super::*;
use crate::sw_paint::SwPainter;

struct Desktop {
    app: App,
    ctx: Context,
    size: Vec2,
    time: f64,
    painter: SwPainter,
    labels: Vec<(String, Pos2)>,
}
impl Desktop {
    fn new(width: f32, height: f32, theme: ThemeMode) -> Self {
        let ctx = Context::default();
        let mut app = App::init(&ctx, Renderer::headless(), false, UiMode::Low);
        app.state.theme = theme;
        app.state.show = false;
        app.palette = design::Palette::for_theme(theme);
        design::apply_style(&ctx, app.palette, UiMode::Low, true);
        let mut d = Self {
            ctx,
            app,
            size: vec2(width, height),
            time: 0.,
            painter: Default::default(),
            labels: vec![],
        };
        d.frame(vec![], None);
        // AgentTube opens with a permission dialog on first launch.
        d.key(Key::Escape);
        d.rail(REA);
        d
    }
    fn frame(&mut self, events: Vec<Event>, capture: Option<&str>) {
        self.time += 0.1;
        let output = self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ctx| self.app.ui(ctx),
        );
        self.labels = output
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text(t) = &s.shape {
                    let pos = t.visual_bounding_rect().center();
                    s.clip_rect
                        .contains(pos)
                        .then(|| (t.galley.text().to_owned(), pos))
                } else {
                    None
                }
            })
            .collect();
        self.painter.update_textures(&output.textures_delta);
        if let (Some(name), Some(dir)) = (capture, std::env::var_os("QUEL_REA_SHOTS")) {
            let (w, h) = (self.size.x as usize, self.size.y as usize);
            let mut pixels = vec![0; w * h * 4];
            let shapes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
            self.painter
                .paint(&mut pixels, w, h, output.pixels_per_point, &shapes);
            let theme = if self.app.palette.is_dark {
                "dark"
            } else {
                "light"
            };
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("{w}x{h}-{theme}-{name}.bgra")),
                pixels,
            )
            .unwrap();
        }
    }
    fn shot(&mut self, name: &str) {
        self.frame(vec![], Some(name));
    }
    fn locate(&self, s: &str) -> Pos2 {
        self.labels
            .iter()
            .find(|(v, _)| v == s)
            .or_else(|| self.labels.iter().find(|(v, _)| v.contains(s)))
            .unwrap_or_else(|| panic!("Missing {s} in {:?}", self.labels))
            .1
    }
    fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)], None);
        for pressed in [true, false] {
            self.frame(
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                }],
                None,
            );
        }
        self.frame(vec![], None);
    }
    fn tap(&mut self, label: &str) {
        self.click(self.locate(label));
    }
    fn rail(&mut self, id: usize) {
        let rect = self.ctx.read_response(Id::new(("rail", id))).unwrap().rect;
        self.click(rect.center());
        assert_eq!(self.app.panel, Some(id));
    }
    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                None,
            );
        }
        self.frame(vec![], None);
    }
}

#[test]
fn rea_to_arena() {
    for (w, h) in [(1280., 720.), (1536., 864.), (800., 720.)] {
        for theme in [ThemeMode::Dark, ThemeMode::Light] {
            let mut d = Desktop::new(w, h, theme);
            d.shot("welcome");
            d.tap("Open sample");
            d.tap("Cancel");
            d.tap("Open sample");
            d.key(Key::Escape);
            d.tap("Open sample");
            d.tap("Explore sample");
            d.shot("overview");
            d.tap("ev_102   ·   Sample");
            d.locate("Note saved");
            d.shot("artifacts");
            d.key(Key::Escape);
            d.tap("Back to overview");
            d.tap("Diff");
            d.shot("diff");
            d.locate("Added");
            d.tap("View source");
            d.locate("without a message");
            if w < 900. {
                d.tap("Evidence");
            }
            d.tap("Refresh list");
            d.tap("Diff");
            d.locate("Removed ·");
            if w < 900. {
                d.tap("Evidence");
            }
            d.tap("Edit title");
            d.tap("Diff");
            d.locate("Unchanged");
            if w < 900. {
                d.tap("Evidence");
            }
            d.tap("All evidence");
            d.tap("Unknown (1)");
            if w < 900. && d.labels.iter().any(|(s, _)| s == "Back") {
                d.tap("Back");
            }
            d.tap("Overview");
            d.locate("Source unavailable");
            d.tap("Artifacts");
            d.locate("No artifacts");
            d.rail(6);
            d.rail(7);
            d.rail(REA);
            d.locate("No artifacts");
            d.tap("Ask REA");
            d.tap("What changed after Save?");
            d.shot("chat");
            d.tap("Show evidence");
            d.locate("Both versions save");
            d.shot("citation");
            d.tap("AgentEnv");
            d.shot("composer");
            d.locate("Expected result");
            d.tap("ev_103");
            d.locate("The list appears");
            d.tap("AgentEnv");
            d.tap("Compare how");
            d.frame(vec![Event::Text("EDITED".into())], None);
            d.tap("Diff");
            d.tap("AgentEnv");
            d.locate("EDITED");
            d.shot("task");
            d.tap("Open sample in Lab");
            assert_eq!(d.app.panel, Some(LAB));
            d.locate("EDITED");
            d.locate("Notes app · v1");
            d.shot("arena");
            d.tap("Release notes");
            d.rail(REA);
            d.tap("Open sample in Lab");
            d.key(Key::Escape);
            d.tap("Open sample in Lab");
            d.tap("Keep current");
            d.rail(LAB);
            d.locate("Draft release notes");
            d.tap("Compare");
            d.time += 10.;
            d.frame(vec![], None);
            d.locate("Which is better");
            d.rail(REA);
            d.tap("Open sample in Lab");
            d.tap("Replace");
            d.locate("EDITED");
            d.locate("Compare");
            d.tap("Compare");
            d.time += 10.;
            d.frame(vec![], None);
            d.tap("Variant A");
            d.locate("Vote recorded");
            d.rail(REA);
            d.locate("EDITED");
            d.tap("Ask REA");
            d.key(Key::Escape);
            d.locate("Ask REA");
            d.key(Key::Escape);
            assert!(d.app.panel.is_none());
        }
    }
}
#[test]
fn rea_long_task_and_keyboard() {
    let mut d = Desktop::new(800., 720., ThemeMode::Light);
    d.tap("Open sample");
    d.tap("Explore sample");
    d.tap("Ask REA");
    d.key(Key::Escape);
    d.key(Key::Enter);
    d.locate("Choose a sample question");
    d.key(Key::Escape);
    d.tap("AgentEnv");
    d.tap("Compare how");
    d.frame(vec![Event::Paste("Long sample text ".repeat(300))], None);
    d.frame(vec![], None);
    d.shot("long");
    d.tap("Open sample in Lab");
    d.locate("Notes app · v1");
    d.locate("Compare");
    d.rail(REA);
    d.tap(egui_phosphor::regular::X);
    assert!(d.app.panel.is_none());
}

#[test]
fn rea_chat_follow_up_and_search() {
    let mut d = Desktop::new(1280., 720., ThemeMode::Dark);
    d.tap("Open sample");
    d.tap("Explore sample");
    d.tap("Ask REA");
    d.shot("questions");
    d.tap("Find a question");
    d.frame(vec![Event::Text("unavailable".into())], None);
    d.frame(vec![], None);
    d.locate("No sample questions found");
    for _ in 0..11 {
        d.key(Key::Backspace);
    }
    d.frame(vec![Event::Text("sync".into())], None);
    d.frame(vec![], None);
    d.key(Key::Enter);
    d.locate("Neither recording");
    d.tap("Find a question");
    d.frame(vec![Event::Text("save".into())], None);
    d.frame(vec![], None);
    d.tap("What changed after Save?");
    d.time += 1.;
    d.frame(vec![], None);
    d.shot("followup");
    d.locate("Show evidence   ·   ev_102");
    d.tap("New chat");
    d.locate("Choose a sample question.");
}

#[test]
fn rea_project_setup() {
    let mut d = Desktop::new(1280., 720., ThemeMode::Dark);
    d.shot("start");
    d.tap("Create project");
    d.locate("Enter a location");
    d.tap("Website");
    d.tap("https://example.com");
    d.frame(vec![Event::Text("invalid".into())], None);
    d.tap("Create project");
    d.locate("Enter a full URL");
    d.tap("Web app");
    d.tap("http://localhost:3000");
    d.frame(vec![Event::Text("http://localhost:4444".into())], None);
    d.tap("Understand how");
    d.frame(vec![Event::Text("Trace saves".into())], None);
    d.tap("Create project");
    d.locate("No evidence yet");
    d.locate("Trace saves");
    d.shot("project");
    d.tap("Edit project");
    d.tap("Desktop app");
    d.locate("Application path");
    d.tap("Local project");
    d.tap("~/Projects/my-app");
    d.frame(vec![Event::Text("~/Projects/notes".into())], None);
    d.key(Key::Enter);
    d.locate("No evidence yet");
    d.tap("Open sample");
    d.tap("Explore sample");
    d.tap("Projects");
    d.locate("~/Projects/notes");
}
