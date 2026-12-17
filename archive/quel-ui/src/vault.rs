//! User-authored stack context. A saved URL conveys no verified facts about its contents.
use crate::{design::Palette, taste::form};
use egui::*;
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Kind {
    #[default]
    Ui,
    Backend,
    Data,
    Design,
    General,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Ui => "UI library",
            Self::Backend => "Backend",
            Self::Data => "Database",
            Self::Design => "Design",
            Self::General => "General",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Ui => ic::BROWSER,
            Self::Backend => ic::CODE,
            Self::Data => ic::DATABASE,
            Self::Design => ic::PALETTE,
            Self::General => ic::BOOK_OPEN,
        }
    }
    fn matches(self, word: &str) -> bool {
        match self {
            Self::Ui | Self::Design => matches!(
                word,
                "ui" | "design"
                    | "frontend"
                    | "interface"
                    | "layout"
                    | "component"
                    | "components"
                    | "screen"
                    | "page"
                    | "button"
                    | "dashboard"
                    | "form"
                    | "modal"
                    | "theme"
                    | "redesign"
                    | "website"
                    | "style"
                    | "css"
            ),
            Self::Backend => matches!(
                word,
                "backend"
                    | "api"
                    | "server"
                    | "endpoint"
                    | "endpoints"
                    | "route"
                    | "routes"
                    | "auth"
                    | "authentication"
                    | "service"
                    | "rest"
                    | "graphql"
            ),
            Self::Data => matches!(
                word,
                "database"
                    | "db"
                    | "schema"
                    | "sql"
                    | "migration"
                    | "migrations"
                    | "query"
                    | "table"
                    | "orm"
                    | "storage"
            ),
            Self::General => true,
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Policy {
    Require,
    #[default]
    Prefer,
    Reference,
    Avoid,
}
impl Policy {
    fn label(self) -> &'static str {
        match self {
            Self::Require => "Require",
            Self::Prefer => "Prefer",
            Self::Reference => "Reference",
            Self::Avoid => "Avoid",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Require => "Use this choice or ask before substituting.",
            Self::Prefer => "Use when compatible with the project.",
            Self::Reference => "Use as an example without adding a dependency.",
            Self::Avoid => "Do not introduce this technology.",
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Source {
    name: String,
    url: String,
    version: String,
    notes: String,
    kind: Kind,
    policy: Policy,
    project: String,
    always: bool,
    paused: bool,
    uses: u32,
}
impl Source {
    fn scope(&self) -> &str {
        if self.project.is_empty() {
            "Global"
        } else {
            &self.project
        }
    }
    fn validate(&mut self) -> Result<(), &'static str> {
        self.name = self.name.trim().into();
        self.url = self.url.trim().trim_start_matches("/pin ").trim().into();
        self.notes = self.notes.trim().into();
        self.version = self.version.trim().into();
        if self.url.len() > 2048 {
            return Err("Use a shorter documentation link.");
        }
        if !self.url.is_empty() {
            let u = Url::parse(&self.url).map_err(|_| "Enter a full https:// link.")?;
            if !matches!(u.scheme(), "http" | "https")
                || u.host_str().is_none()
                || !u.username().is_empty()
                || u.password().is_some()
            {
                return Err("Use a public HTTP or HTTPS link without credentials.");
            }
            if u.query_pairs().any(|(key, _)| {
                matches!(
                    key.to_lowercase().as_str(),
                    "token" | "access_token" | "api_key" | "apikey" | "signature" | "key"
                )
            }) {
                return Err("Remove access tokens and private keys from the link.");
            }
            if self.name.is_empty() {
                self.name = u.host_str().unwrap().into();
            }
            self.url = u.to_string();
        }
        if self.name.is_empty() {
            return Err("Give this instruction a name or add a link.");
        }
        if self.notes.is_empty() && self.url.is_empty() {
            return Err("Add a link or instructions for the agent.");
        }
        Ok(())
    }
    fn summary(&self) -> String {
        let mut line = format!(
            "[{} · {}] {}",
            self.kind.label(),
            self.policy.label(),
            self.name
        );
        if !self.version.is_empty() {
            line.push_str(&format!(" ({})", self.version));
        }
        line
    }
    fn line(&self) -> String {
        let mut line = self.summary();
        line.push_str(" — ");
        line.push_str(self.policy.hint());
        if !self.notes.is_empty() {
            line.push(' ');
            line.push_str(&self.notes);
        }
        if !self.url.is_empty() {
            line.push_str(" · ");
            line.push_str(&self.url);
        }
        line
    }
}

#[derive(Default)]
pub struct Attachment {
    pub summary: String,
    pub instructions: String,
}

#[derive(Serialize, Deserialize)]
pub struct Vault {
    project: String,
    #[serde(default)]
    projects: Vec<String>,
    sources: Vec<Source>,
    #[serde(default)]
    ledger: Vec<LedgerEntry>,
    #[serde(default)]
    research: Vec<MockResearch>,
}
#[derive(Clone, Serialize, Deserialize)]
struct LedgerEntry {
    project: String,
    task: String,
    sources: Vec<String>,
    time: u64,
}
#[derive(Clone, Serialize, Deserialize)]
struct MockResearch {
    title: String,
    status: String,
    sites: Vec<String>,
    finding: String,
}
impl Default for Vault {
    fn default() -> Self {
        Self {
            project: "Workspace".into(),
            sources: vec![],
            projects: vec![],
            ledger: vec![],
            research:vec![
                MockResearch{title:"Compare component libraries for the settings screen".into(),status:"Ready for review · mock".into(),sites:vec!["ui.shadcn.com".into(),"docs.rs/egui".into()],finding:"Both support reusable components. Check the existing project stack before adding dependencies.".into()},
                MockResearch{title:"Find current API authentication guidance".into(),status:"Researching · mock".into(),sites:vec!["spec.openapis.org".into()],finding:"Review the authentication scheme and required headers.".into()}
            ],
        }
    }
}
impl Vault {
    fn save(&mut self, index: Option<usize>, mut s: Source) -> Result<(), &'static str> {
        s.validate()?;
        if self.sources.iter().enumerate().any(|(i, x)| {
            Some(i) != index
                && x.project == s.project
                && ((!s.url.is_empty() && x.url == s.url)
                    || (x.kind == s.kind && x.name.eq_ignore_ascii_case(&s.name)))
        }) {
            return Err("Already saved in this scope. Edit the existing entry.");
        }
        if let Some(i) = index {
            s.uses = self.sources[i].uses;
            self.sources[i] = s;
        } else {
            self.sources.push(s);
        }
        Ok(())
    }
    fn applicable(&self, s: &Source) -> bool {
        s.project.is_empty() || s.project == self.project
    }
    fn matches(&self, task: &str) -> Vec<usize> {
        let query = task
            .trim()
            .to_lowercase()
            .replace("full-stack", "fullstack")
            .replace("full stack", "fullstack");
        if query.is_empty() {
            return vec![];
        }
        let mut items = vec![];
        for (i, s) in self.sources.iter().enumerate() {
            if s.paused || !self.applicable(s) {
                continue;
            }
            if s.project.is_empty()
                && self.sources.iter().any(|x| {
                    !x.paused
                        && x.project == self.project
                        && x.kind == s.kind
                        && x.name.eq_ignore_ascii_case(&s.name)
                })
            {
                continue;
            }
            if s.always
                || s.kind == Kind::General
                || query
                    .match_indices(&s.name.to_lowercase())
                    .any(|(at, found)| {
                        !query[..at].ends_with(char::is_alphanumeric)
                            && !query[at + found.len()..].starts_with(char::is_alphanumeric)
                    })
                || query
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| s.kind.matches(w) || w == "fullstack")
            {
                items.push(i);
            }
        }
        items.sort_by_key(|i| {
            let s = &self.sources[*i];
            (
                s.project.is_empty(),
                !matches!(s.policy, Policy::Require | Policy::Avoid),
            )
        });
        items
    }
    fn format(&self, ids: &[usize]) -> String {
        if ids.is_empty() {
            return String::new();
        }
        let mut text = format!("Stack · {} · User guidance, links unverified", self.project);
        for i in ids {
            text.push_str("\n• ");
            text.push_str(&self.sources[*i].line());
        }
        text
    }
    pub fn preview(&self, task: &str) -> String {
        self.format(&self.matches(task))
    }
    pub fn attach(&mut self, task: &str) -> Attachment {
        let ids = self.matches(task);
        for &i in &ids {
            self.sources[i].uses = self.sources[i].uses.saturating_add(1);
        }
        if !ids.is_empty() {
            self.ledger.push(LedgerEntry {
                project: self.project.clone(),
                task: task.trim().into(),
                sources: ids.iter().map(|i| self.sources[*i].name.clone()).collect(),
                time: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            });
            if self.ledger.len() > 100 {
                self.ledger.remove(0);
            }
        }
        Attachment {
            summary: ids
                .iter()
                .map(|i| self.sources[*i].summary())
                .collect::<Vec<_>>()
                .join("\n"),
            instructions: self.format(&ids),
        }
    }
}

#[derive(Default)]
pub struct Library {
    pub(crate) ledger: bool,
    creating: bool,
    adding_link: bool,
    research_filter: String,
    copy_notice: Option<(f64, &'static str)>,
    mock_task: String,
    mock_url: String,
    research_target: usize,
    edit: Option<(Option<usize>, Source)>,
    error: String,
    search: String,
    task: String,
    project_name: String,
    adding_project: bool,
    confirm: bool,
    copied: Option<f64>,
}
fn icon(code: &str) -> RichText {
    RichText::new(code).font(FontId::new(18., FontFamily::Name("icons".into())))
}
fn muted(ui: &mut Ui, p: Palette, s: impl Into<String>) {
    ui.label(RichText::new(s).size(12.).color(p.fg_secondary));
}
fn card(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_card)
        .corner_radius(13)
        .inner_margin(14)
}
fn line(ui: &mut Ui, text: &mut String, hint: &str, limit: usize) {
    ui.add(
        TextEdit::singleline(text)
            .hint_text(hint)
            .char_limit(limit)
            .margin(Margin::symmetric(10, 9))
            .desired_width(f32::INFINITY),
    );
}
fn action(ui: &mut Ui, p: Palette, text: &str) -> bool {
    ui.add(
        Button::new(RichText::new(text).color(p.accent_on_primary))
            .fill(p.accent_primary)
            .corner_radius(9)
            .min_size(vec2(110., 34.)),
    )
    .clicked()
}
impl Library {
    pub fn start(&mut self, v: &Vault, url: &str) {
        self.ledger = false;
        self.adding_project = false;
        self.confirm = false;
        self.error.clear();
        let kind = if url.contains("figma.com") {
            Kind::Design
        } else if url.contains("openapi") {
            Kind::Backend
        } else {
            Kind::Ui
        };
        self.edit = Some((
            None,
            Source {
                url: url.into(),
                project: v.project.clone(),
                kind,
                ..Default::default()
            },
        ));
    }
    pub fn back(&mut self) -> bool {
        if self.ledger {
            return std::mem::take(&mut self.creating) || std::mem::take(&mut self.adding_link);
        }
        std::mem::take(&mut self.adding_project) || self.edit.take().is_some()
    }
    pub fn editing(&self) -> bool {
        if self.ledger {
            self.creating
        } else {
            self.adding_project || self.edit.is_some()
        }
    }
    pub fn show(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette, h: f32) -> bool {
        let mut changed = false;
        if self.ledger {
            return self.show_ledger(ui, v, p, h);
        }
        let width = ui.available_width();
        let wide = width >= 725.;
        let side = (width * 0.42).clamp(350., 455.);
        let show_detail = wide || self.editing();
        ui.horizontal_top(|ui| {
            if wide || !self.editing() {
                let w = if wide { width - side - 10. } else { width };
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ScrollArea::vertical()
                        .max_height(h)
                        .id_salt("library")
                        .show(ui, |ui| {
                            changed |= self.list(ui, v, p);
                            if !wide && !self.editing() {
                                self.preview(ui, v, p);
                            }
                        });
                });
            }
            if show_detail {
                let w = if wide { side } else { width };
                ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(w);
                    ScrollArea::vertical()
                        .max_height(h)
                        .id_salt((
                            "stack-detail",
                            self.adding_project,
                            self.edit.as_ref().map(|e| e.0),
                        ))
                        .show(ui, |ui| {
                            if self.adding_project {
                                changed |= self.project_form(ui, v, p);
                            } else if self.edit.is_some() {
                                changed |= self.editor(ui, v, p);
                            } else {
                                self.preview(ui, v, p);
                            }
                        });
                });
            }
        });
        changed
    }
    fn project_form(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette) -> bool {
        let mut created = false;
        card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let close = form::header(ui, p, ic::FOLDER_PLUS, "New project");
            muted(
                ui,
                p,
                "Keep libraries and instructions separate for each project.",
            );
            ui.add_space(5.);
            form::label(ui, p, "Project name");
            let field = form::field(ui, p, &mut self.project_name, "e.g. Desktop app", 32);
            let name = self.project_name.trim();
            let duplicate = name.eq_ignore_ascii_case("Workspace")
                || v.project.eq_ignore_ascii_case(name)
                || v.projects
                    .iter()
                    .chain(v.sources.iter().map(|s| &s.project))
                    .any(|s| !s.is_empty() && s.eq_ignore_ascii_case(name));
            if duplicate {
                ui.colored_label(
                    p.status_warn,
                    "This project already exists. Select it in the project list.",
                );
            } else {
                muted(ui, p, "Global sources will also be available here.");
            }
            let valid = !duplicate && !name.is_empty();
            let (cancel, save) = form::footer(ui, p, "Create project", valid);
            if cancel || close {
                self.adding_project = false;
            } else if valid
                && (save || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
            {
                v.project = name.into();
                v.projects.push(v.project.clone());
                self.adding_project = false;
                self.search.clear();
                self.task.clear();
                created = true;
            }
        });
        created
    }
    fn list(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette) -> bool {
        let mut changed = false;
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 34.;
            ui.spacing_mut().button_padding.x = 10.;
            ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(9);
            let mut projects: Vec<_> = v
                .sources
                .iter()
                .map(|s| s.project.clone())
                .filter(|s| !s.is_empty())
                .collect();
            projects.extend(v.projects.iter().cloned());
            projects.extend([v.project.clone(), "Workspace".into()]);
            projects.sort();
            projects.dedup();
            ui.label(icon(ic::FOLDER).color(p.accent_text));
            ComboBox::from_id_salt("stack-project")
                .selected_text(&v.project)
                .truncate()
                .width((width - 174.).max(120.))
                .show_ui(ui, |ui| {
                    for name in projects {
                        changed |= ui
                            .selectable_value(&mut v.project, name.clone(), name)
                            .changed();
                    }
                });
            if ui
                .add_sized([123., 34.], Button::new("+  New project").corner_radius(9))
                .clicked()
            {
                self.edit = None;
                self.project_name.clear();
                self.adding_project = true;
            }
        });
        if changed {
            self.edit = None;
            self.adding_project = false;
            self.search.clear();
            self.task.clear();
        }
        Frame::new()
            .fill(p.bg_card)
            .stroke(Stroke::new(1_f32, p.border_default))
            .inner_margin(Margin::symmetric(11, 6))
            .corner_radius(10)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon(ic::MAGNIFYING_GLASS).color(p.fg_secondary));
                    ui.add(
                        TextEdit::singleline(&mut self.search)
                            .char_limit(2048)
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text(
                                RichText::new("Search sources or paste a link")
                                    .size(13.)
                                    .color(p.fg_secondary),
                            ),
                    );
                });
            });
        let q = self.search.trim().to_lowercase();
        if q.starts_with("/pin ") || q.starts_with("https://") || q.starts_with("http://") {
            if action(ui, p, "Review link") {
                let url = self
                    .search
                    .trim()
                    .trim_start_matches("/pin ")
                    .trim()
                    .to_owned();
                self.start(v, &url);
                self.search.clear();
            }
        }
        let mut count = 0;
        for (i, s) in v.sources.iter_mut().enumerate().rev() {
            if (!s.project.is_empty() && s.project != v.project)
                || !s.line().to_lowercase().contains(&q)
            {
                continue;
            }
            count += 1;
            ui.push_id(i, |ui| {
                card(p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(icon(s.kind.icon()).color(p.accent_text));
                        ui.add_sized(
                            [(ui.available_width() - 98.).max(30.), 24.],
                            Label::new(RichText::new(&s.name).strong()).truncate(),
                        );
                        if ui.button("Edit").clicked() {
                            self.error.clear();
                            self.confirm = false;
                            self.adding_project = false;
                            self.edit = Some((Some(i), s.clone()));
                        }
                        let mut enabled = !s.paused;
                        if ui
                            .checkbox(&mut enabled, "")
                            .on_hover_text("Include in matching tasks")
                            .changed()
                        {
                            s.paused = !enabled;
                            changed = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            if s.paused { p.fg_muted } else { p.accent_text },
                            if s.paused { "Paused" } else { s.policy.label() },
                        );
                        muted(
                            ui,
                            p,
                            format!("{}  ·  {}  ·  {} uses", s.kind.label(), s.scope(), s.uses),
                        );
                        if !s.version.is_empty() {
                            muted(ui, p, &s.version);
                        }
                    });
                    if !s.notes.is_empty() {
                        ui.add(Label::new(&s.notes).wrap());
                    }
                    if !s.url.is_empty() {
                        ui.add(
                            Label::new(RichText::new(&s.url).size(12.).color(p.fg_secondary))
                                .truncate(),
                        )
                        .on_hover_text(&s.url);
                    }
                });
            });
        }
        if count == 0 {
            if !q.is_empty() {
                if !q.starts_with("http") && !q.starts_with("/pin ") {
                    muted(ui, p, "No matching sources.");
                }
                return changed;
            }
            ui.add_space(5.);
            ui.label(RichText::new("Start with a template").size(16.).strong());
            muted(
                ui,
                p,
                "Choose a starting point, then tailor the instructions to your project.",
            );
            for (kind, name, desc, url, note) in [
                (
                    Kind::Ui,
                    "shadcn/ui",
                    "Components and theme tokens",
                    "https://ui.shadcn.com/docs",
                    "Reuse existing components and theme tokens.",
                ),
                (
                    Kind::Backend,
                    "OpenAPI",
                    "Endpoints and request schemas",
                    "https://spec.openapis.org/oas/latest.html",
                    "Follow the project API contract. Ask about missing endpoints.",
                ),
                (
                    Kind::Data,
                    "Database guide",
                    "Migrations and data conventions",
                    "",
                    "Follow the existing schema and include a migration plan.",
                ),
                (
                    Kind::Design,
                    "Design reference",
                    "Layouts, typography and spacing",
                    "",
                    "Match the spacing, typography and component states.",
                ),
                (
                    Kind::General,
                    "Project instructions",
                    "Rules for every task",
                    "",
                    "",
                ),
            ] {
                let selected = self
                    .edit
                    .as_ref()
                    .is_some_and(|(i, s)| i.is_none() && s.name == name);
                let (r, b) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::click());
                let paint = ui.painter();
                paint.rect(
                    r,
                    11,
                    if selected {
                        p.bg_selected
                    } else if b.hovered() {
                        p.bg_hover
                    } else {
                        p.bg_card
                    },
                    Stroke::new(
                        1_f32,
                        if selected {
                            p.border_focus
                        } else {
                            p.border_subtle
                        },
                    ),
                    StrokeKind::Inside,
                );
                let c = r.left_center() + vec2(29., 0.);
                let ink = match kind {
                    Kind::Data => p.status_pass,
                    Kind::Design => p.status_warn,
                    _ => p.accent_text,
                };
                paint.rect_filled(
                    Rect::from_center_size(c, Vec2::splat(36.)),
                    10,
                    ink.gamma_multiply(0.12),
                );
                paint.text(
                    c,
                    Align2::CENTER_CENTER,
                    kind.icon(),
                    FontId::new(20., FontFamily::Name("icons".into())),
                    ink,
                );
                for (text, y, size, color) in [
                    (name, 11., 14., p.fg_primary),
                    (desc, 33., 12., p.fg_secondary),
                ] {
                    let mut job = egui::text::LayoutJob::simple(
                        text.into(),
                        FontId::proportional(size),
                        color,
                        (r.width() - 90.).max(10.),
                    );
                    job.wrap.max_rows = 1;
                    paint.galley(r.min + vec2(59., y), paint.layout_job(job), color);
                }
                paint.text(
                    r.right_center() - vec2(19., 0.),
                    Align2::CENTER_CENTER,
                    ic::CARET_RIGHT,
                    FontId::new(16., FontFamily::Name("icons".into())),
                    p.fg_secondary,
                );
                if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.start(v, url);
                    let s = &mut self.edit.as_mut().unwrap().1;
                    s.name = name.into();
                    s.kind = kind;
                    s.notes = note.into();
                    s.policy = Policy::Reference;
                }
            }
        }
        changed
    }
    fn preview(&mut self, ui: &mut Ui, v: &Vault, p: Palette) {
        card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                form::tile(ui, p, ic::STACK);
                ui.heading("Agent context");
            });
            muted(ui, p, "Try a task to see which instructions Quel attaches.");
            line(ui, &mut self.task, "Build a login form and API", 280);
            ui.horizontal_wrapped(|ui| {
                for task in [
                    "Design a dashboard",
                    "Build an API",
                    "Create a database schema",
                ] {
                    if ui
                        .add(
                            Button::new(RichText::new(task).size(12.))
                                .corner_radius(8)
                                .min_size(vec2(0., 29.)),
                        )
                        .clicked()
                    {
                        self.task = task.into();
                    }
                }
            });
            ui.separator();
            let context = v.preview(&self.task);
            if self.task.trim().is_empty() {
                muted(ui, p, "Choose a sample task or enter your own.");
            } else if context.is_empty() {
                muted(ui, p, "No matching sources for this task.");
            } else {
                ui.add(Label::new(&context).wrap());
                let copied = self.copied.is_some_and(|t| ui.input(|i| i.time) < t);
                if action(
                    ui,
                    p,
                    if copied {
                        "Copied"
                    } else {
                        "Copy task & context"
                    },
                ) {
                    ui.ctx().copy_text(format!("{}\n\n{context}", self.task));
                    self.copied = Some(ui.input(|i| i.time) + 1.6);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(1700));
                }
            }
        });
        muted(
            ui,
            p,
            "Local preview. Links are stored as references. Quel does not fetch pages, verify APIs or install packages.",
        );
    }
    fn editor(&mut self, ui: &mut Ui, v: &mut Vault, p: Palette) -> bool {
        let (id, s) = self.edit.as_mut().unwrap();
        let mut delete = false;
        let (cancel, save) = card(p)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let close = form::header(
                    ui,
                    p,
                    s.kind.icon(),
                    if id.is_some() {
                        "Edit source"
                    } else {
                        "Add source"
                    },
                );
                ui.add_space(3.);
                ui.columns(2, |cols| {
                    form::label(&mut cols[0], p, "Source name");
                    form::field(&mut cols[0], p, &mut s.name, "Library or rule", 60);
                    form::label(&mut cols[1], p, "Version");
                    form::field(&mut cols[1], p, &mut s.version, "Optional", 32);
                });
                ui.horizontal_wrapped(|ui| {
                    form::label(ui, p, "Public link");
                    if let Ok(url) = Url::parse(s.url.trim().trim_start_matches("/pin ")) {
                        let kind = if url.path().ends_with("/llms.txt") {
                            "llms.txt"
                        } else if url.host_str() == Some("docs.rs") {
                            "Rust docs"
                        } else if url.path().contains("openapi") {
                            "API document"
                        } else {
                            "Web"
                        };
                        ui.label(
                            RichText::new(format!("{kind} · Unverified"))
                                .size(11.)
                                .color(p.fg_muted),
                        );
                    } else {
                        muted(ui, p, "No secrets or private keys");
                    }
                });
                form::field(ui, p, &mut s.url, "https://… or /pin <url>", 2048);
                ui.columns(2, |cols| {
                    form::select(
                        &mut cols[0],
                        p,
                        "Category",
                        &mut s.kind,
                        &[
                            Kind::Ui,
                            Kind::Backend,
                            Kind::Data,
                            Kind::Design,
                            Kind::General,
                        ],
                        Kind::label,
                    );
                    form::select(
                        &mut cols[1],
                        p,
                        "Agent usage",
                        &mut s.policy,
                        &[
                            Policy::Require,
                            Policy::Prefer,
                            Policy::Reference,
                            Policy::Avoid,
                        ],
                        Policy::label,
                    );
                });
                muted(ui, p, s.policy.hint());
                form::label(ui, p, "Instructions");
                ui.add(
                    TextEdit::multiline(&mut s.notes)
                        .desired_rows(3)
                        .char_limit(800)
                        .desired_width(f32::INFINITY)
                        .margin(10)
                        .hint_text(
                            RichText::new("Describe what to reuse or paste a short example…")
                                .size(13.)
                                .color(p.fg_muted),
                        ),
                );
                ui.columns(2, |cols| {
                    let mut global = s.project.is_empty();
                    form::select(&mut cols[0], p, "Scope", &mut global, &[false, true], |x| {
                        if x { "All projects" } else { "This project" }
                    });
                    s.project = if global {
                        String::new()
                    } else {
                        v.project.clone()
                    };
                    if s.kind == Kind::General {
                        form::label(&mut cols[1], p, "Attach to");
                        cols[1].label("Every task");
                    } else {
                        form::select(
                            &mut cols[1],
                            p,
                            "Attach to",
                            &mut s.always,
                            &[false, true],
                            |x| if x { "Every task" } else { "Matching tasks" },
                        );
                    }
                });
                if !s.project.is_empty() {
                    ui.add(
                        Label::new(
                            RichText::new(format!("Only in {}", v.project))
                                .size(12.)
                                .color(p.fg_secondary),
                        )
                        .truncate(),
                    );
                }
                if !self.error.is_empty() {
                    ui.colored_label(p.status_warn, &self.error);
                }
                let (cancel, save) = form::footer(
                    ui,
                    p,
                    "Save source",
                    !s.url.trim().is_empty()
                        || (!s.name.trim().is_empty() && !s.notes.trim().is_empty()),
                );
                if id.is_some()
                    && ui
                        .add(
                            Button::new(
                                RichText::new(if self.confirm {
                                    "Confirm removal"
                                } else {
                                    "Remove source"
                                })
                                .color(p.status_danger),
                            )
                            .frame(false),
                        )
                        .clicked()
                {
                    delete = self.confirm;
                    self.confirm = true;
                }
                (cancel || close, save)
            })
            .inner;
        if cancel {
            self.edit = None;
            return false;
        }
        if delete && let Some(i) = id {
            v.sources.remove(*i);
            self.edit = None;
            return true;
        }
        if save {
            if let Err(e) = v.save(*id, s.clone()) {
                self.error = e.into();
                return false;
            }
            self.edit = None;
            self.search.clear();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(name: &str, kind: Kind) -> Source {
        Source {
            name: name.into(),
            kind,
            notes: "Follow project conventions".into(),
            ..Default::default()
        }
    }
    #[test]
    fn routing_scope_and_usage() {
        let mut v = Vault::default();
        v.save(None, source("egui", Kind::Ui)).unwrap();
        v.save(
            None,
            Source {
                project: "Workspace".into(),
                version: "0.32".into(),
                policy: Policy::Require,
                ..source("egui", Kind::Ui)
            },
        )
        .unwrap();
        v.save(None, source("Axum", Kind::Backend)).unwrap();
        v.save(None, source("SQLite", Kind::Data)).unwrap();
        assert!(v.preview("draft an email").is_empty());
        let form = v.preview("Build a login form");
        assert!(form.contains("egui (0.32)") && !form.contains("Axum"));
        assert_eq!(form.matches("egui").count(), 1);
        assert_eq!(v.sources[1].uses, 0);
        let task = v.attach("Build an API and a database schema");
        assert!(task.instructions.contains("SQLite") && task.summary.contains("Axum"));
        assert_eq!(v.sources[2].uses, 1);
        v.project = "Other".into();
        assert!(!v.preview("Build a login form").contains("0.32"));
        v.sources[0].paused = true;
        assert!(v.preview("Build a login form").is_empty());
        let restored: Vault = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(restored.project, "Other");
        assert_eq!(restored.sources[2].uses, 1);
        assert_eq!(restored.matches("Build a full-stack app").len(), 2);
    }
    #[test]
    fn validated_links_and_notes() {
        let mut v = Vault::default();
        for url in [
            "javascript:noop",
            "file:///tmp/note",
            "https://a:b@site.test",
            "https://site.test?token=bad",
            "not a url",
        ] {
            assert!(
                v.save(
                    None,
                    Source {
                        url: url.into(),
                        ..Default::default()
                    }
                )
                .is_err()
            );
        }
        let link = Source {
            url: "/pin https://docs.rs/egui".into(),
            ..Default::default()
        };
        v.save(None, link.clone()).unwrap();
        assert!(v.save(None, link).is_err());
        assert_eq!(v.sources[0].name, "docs.rs");
        v.save(None, source("Architecture", Kind::General)).unwrap();
        assert!(v.preview("Write notes").contains("Architecture"));
    }
}

mod research;
