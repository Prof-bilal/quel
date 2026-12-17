//! Premium Graphite Grey Native Dashboard & Sidebar (Phase F2).
//! Focused strictly on Dashboard + Sidebar + Top Command Bar (no chat/mascots).

use crate::{
    design::{self, Palette, ThemeWatcher},
    state::{State, ThemeMode, UiMode},
};
use egui::{
    Align, Button, CentralPanel, Color32, Context, CornerRadius, FontData, FontDefinitions,
    FontFamily, Frame, Key, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, SidePanel,
    Stroke, StrokeKind, TopBottomPanel, Ui, Vec2, pos2, vec2,
};
use egui_phosphor::regular as ic;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NavItem {
    Dashboard,
    OrgBoard,
    Channels,
    MindTaste,
    DocsVault,
    Providers,
    Settings,
}

impl NavItem {
    fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::OrgBoard => "Org Board",
            Self::Channels => "Channels",
            Self::MindTaste => "Mind & Taste",
            Self::DocsVault => "Docs Vault",
            Self::Providers => "Providers & Quota",
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Dashboard => ic::SQUARES_FOUR,
            Self::OrgBoard => ic::KANBAN,
            Self::Channels => ic::HASH,
            Self::MindTaste => ic::BRAIN,
            Self::DocsVault => ic::BOOK_OPEN,
            Self::Providers => ic::PLUGS_CONNECTED,
            Self::Settings => ic::GEAR,
        }
    }

    fn section_hint(self) -> &'static str {
        match self {
            Self::Dashboard => "Overview",
            Self::OrgBoard => "Phase F3 · Agent-Native Kanban & WIP Leases",
            Self::Channels => "Phase F4 · Internal Org & External Bridges",
            Self::MindTaste => "Phase F4 · Cognitive Twin & Taste Principles",
            Self::DocsVault => "Phase F4 · Pinned UI/Backend Docs & Research Ledger",
            Self::Providers => "Phase F6 · BYOK Cloud & Local Model Quotas",
            Self::Settings => "Appearance and performance",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BriefStatus {
    NeedsApproval,
    Approved,
    Rejected,
}

struct BriefItem {
    badge: &'static str,
    badge_kind: u8, // 0=info, 1=pass, 2=warn
    title: &'static str,
    domain: &'static str,
    meta: &'static str,
    cost: &'static str,
    status: BriefStatus,
}

const ROLE_PACKS: [&str; 5] = [
    "Founder",
    "Engineering",
    "YouTube Studio",
    "Instagram Creator",
    "Finance Ops",
];

pub struct DashboardApp {
    board: crate::board::Board,
    channels: crate::channels::Channels,
    taste: crate::taste::Taste,
    portraits: crate::mascot::Renderer,
    state: State,
    palette: Palette,
    theme_watcher: ThemeWatcher,
    active_nav: NavItem,
    sidebar_collapsed: bool,
    role_pack: usize,
    paused_all: bool,
    brief_filter: usize, // 0=All, 1=Needs Approval, 2=Resolved
    briefs: Vec<BriefItem>,
    cmd_open: bool,
    cmd_query: String,
    pss_mib: Option<f32>,
    next_pss_read: f64,
    toast: Option<(String, f64)>,
}

impl DashboardApp {
    pub fn new(ctx: &Context, initial_mode: UiMode) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "JetBrains Mono".into(),
            FontData::from_static(include_bytes!("../assets/JetBrainsMono.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "JetBrains Mono".into());
        fonts.font_data.insert(
            "Inter".into(),
            FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf")).into(),
        );
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        fonts
            .families
            .insert(FontFamily::Name("icons".into()), vec!["phosphor".into()]);
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "Inter".into());
        ctx.set_fonts(fonts);
        ctx.set_zoom_factor(1.0);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let mut state = State::load();
        state.mode = initial_mode;
        let theme_watcher = ThemeWatcher::default();
        let palette = theme_watcher.resolve(state.theme);
        design::apply_style(ctx, palette, state.mode, state.reduced);

        let briefs = vec![
            BriefItem {
                badge: "PR READY",
                badge_kind: 0,
                title: "Fix OAuth refresh race condition & add regression test",
                domain: "Engineering",
                meta: "14/14 tests pass",
                cost: "$0.018",
                status: BriefStatus::NeedsApproval,
            },
            BriefItem {
                badge: "SOCIAL DRAFT",
                badge_kind: 1,
                title: "Review this week’s social posts",
                domain: "Social Hub",
                meta: "Draft captions and schedule ready for review",
                cost: "$0.004",
                status: BriefStatus::NeedsApproval,
            },
            BriefItem {
                badge: "LOCAL net=none",
                badge_kind: 2,
                title: "December API & SaaS P&L reconciliation (1 anomaly flagged)",
                domain: "Finance Ops",
                meta: "0 network calls · +28% uncached spend caught · PDF ready",
                cost: "$0.000",
                status: BriefStatus::Approved,
            },
        ];

        Self {
            board: Default::default(),
            channels: Default::default(),
            taste: Default::default(),
            portraits: crate::mascot::Renderer::software(),
            state,
            palette,
            theme_watcher,
            active_nav: NavItem::Dashboard,
            sidebar_collapsed: false,
            role_pack: 0,
            paused_all: false,
            brief_filter: 0,
            briefs,
            cmd_open: false,
            cmd_query: String::new(),
            pss_mib: read_pss_mib(),
            next_pss_read: 0.0,
            toast: None,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now + 3.5));
    }

    fn apply_theme(&mut self, ctx: &Context) {
        self.palette = self.theme_watcher.resolve(self.state.theme);
        design::apply_style(ctx, self.palette, self.state.mode, self.state.reduced);
        let _ = self.state.save();
    }
}

impl eframe::App for DashboardApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);

        if self.theme_watcher.poll_changed() {
            self.palette = self.theme_watcher.resolve(self.state.theme);
            design::apply_style(ctx, self.palette, self.state.mode, self.state.reduced);
        }

        // Refresh PSS every 4 seconds in Alive Mode; on interaction only in Low Mode.
        if now >= self.next_pss_read {
            self.pss_mib = read_pss_mib();
            self.next_pss_read = now + 4.0;
        }
        if self.state.mode == UiMode::Alive {
            ctx.request_repaint_after(Duration::from_secs(4));
        }
        if let Some((_, until)) = &self.toast
            && now >= *until
        {
            self.toast = None;
        }

        // Global shortcuts: Ctrl+K command palette, Ctrl+B toggle sidebar, Esc closes palette.
        ctx.input(|i| {
            if i.modifiers.command && i.key_pressed(Key::K) {
                self.cmd_open = !self.cmd_open;
                self.cmd_query.clear();
            }
            if i.modifiers.command && i.key_pressed(Key::B) {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            if i.key_pressed(Key::Escape) && self.cmd_open {
                self.cmd_open = false;
            }
        });

        self.render_sidebar(ctx);
        self.render_topbar(ctx, now);
        self.render_main(ctx, now);

        if self.cmd_open {
            self.render_command_palette(ctx, now);
        }
    }
}

impl DashboardApp {
    fn render_sidebar(&mut self, ctx: &Context) {
        let p = self.palette;
        let collapsed = self.sidebar_collapsed || ctx.screen_rect().width() < 860.0;
        let width = if collapsed { 58.0 } else { 222.0 };

        SidePanel::left("quel_sidebar")
            .exact_width(width)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(p.bg_rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin {
                        left: if collapsed { 9 } else { 12 },
                        right: if collapsed { 9 } else { 12 },
                        top: 12,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                // Brand Header
                ui.horizontal(|ui| {
                    let (mark_rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(mark_rect, 6.0, p.accent_primary);
                    ui.painter().text(
                        mark_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Q",
                        egui::FontId::proportional(14.5),
                        p.accent_on_primary,
                    );
                    if !collapsed {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Quel")
                                .size(15.5)
                                .strong()
                                .color(p.fg_primary),
                        );
                        Frame::new()
                            .fill(p.bg_card)
                            .stroke(Stroke::new(1.0_f32, p.border_default))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("v0.1")
                                        .monospace()
                                        .size(10.0)
                                        .color(p.fg_muted),
                                );
                            });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(ic::SIDEBAR_SIMPLE)
                                            .size(15.0)
                                            .color(p.fg_muted),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                                )
                                .on_hover_text("Collapse sidebar (Ctrl+B)")
                                .clicked()
                            {
                                self.sidebar_collapsed = true;
                            }
                        });
                    }
                });

                if collapsed {
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        if ui
                            .add_sized(
                                [36.0, 26.0],
                                Button::new(
                                    RichText::new(ic::SIDEBAR_SIMPLE)
                                        .size(15.0)
                                        .color(p.fg_muted),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                            )
                            .on_hover_text("Expand sidebar (Ctrl+B)")
                            .clicked()
                        {
                            self.sidebar_collapsed = false;
                        }
                    });
                }

                ui.add_space(12.0);

                // Grouped Navigation
                let groups: [(&str, &[NavItem]); 2] = [
                    (
                        "WORKSPACE",
                        &[NavItem::Dashboard, NavItem::OrgBoard, NavItem::Channels],
                    ),
                    ("INTELLIGENCE", &[NavItem::MindTaste, NavItem::DocsVault]),
                ];

                for (gi, (heading, items)) in groups.iter().enumerate() {
                    if gi > 0 {
                        ui.add_space(10.0);
                    }
                    if !collapsed {
                        ui.label(
                            RichText::new(*heading)
                                .size(10.5)
                                .strong()
                                .color(p.fg_muted),
                        );
                        ui.add_space(4.0);
                    }
                    for &item in *items {
                        self.nav_row(ui, item, collapsed);
                    }
                }

                // Bottom-pinned System & Performance Footer
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(2.0);
                    if !collapsed {
                        Frame::new()
                            .fill(p.bg_card)
                            .stroke(Stroke::new(1.0_f32, p.border_default))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let is_low = self.state.mode == UiMode::Low;
                                    let dot_color =
                                        if is_low { p.status_pass } else { p.accent_text };
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.5, dot_color);
                                    ui.label(
                                        RichText::new(if is_low { "LOW MODE" } else { "ALIVE" })
                                            .monospace()
                                            .size(10.5)
                                            .strong()
                                            .color(p.fg_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(mib) = self.pss_mib {
                                            ui.label(
                                                RichText::new(format!("{mib:.1} MiB"))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(p.status_pass),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let is_low = self.state.mode == UiMode::Low;
                                    if ui
                                        .add_sized(
                                            [86.0, 24.0],
                                            Button::new(
                                                RichText::new(if is_low {
                                                    "Switch Alive"
                                                } else {
                                                    "Switch Low"
                                                })
                                                .size(11.5)
                                                .color(p.fg_primary),
                                            )
                                            .fill(p.bg_elevated)
                                            .stroke(Stroke::new(1.0_f32, p.border_default))
                                            .corner_radius(5),
                                        )
                                        .clicked()
                                    {
                                        self.state.mode =
                                            if is_low { UiMode::Alive } else { UiMode::Low };
                                        self.apply_theme(ctx);
                                    }
                                    let dark = self.state.theme == ThemeMode::Dark;
                                    if ui
                                        .add_sized(
                                            [82.0, 24.0],
                                            Button::new(
                                                RichText::new(if dark {
                                                    format!("{} Light", ic::SUN)
                                                } else {
                                                    format!("{} Dark", ic::MOON)
                                                })
                                                .size(11.5)
                                                .color(p.fg_secondary),
                                            )
                                            .fill(p.bg_panel)
                                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                            .corner_radius(5),
                                        )
                                        .clicked()
                                    {
                                        self.state.theme = if dark {
                                            ThemeMode::Light
                                        } else {
                                            ThemeMode::Dark
                                        };
                                        self.apply_theme(ctx);
                                    }
                                });
                            });
                    } else {
                        let is_low = self.state.mode == UiMode::Low;
                        if ui
                            .add_sized(
                                [38.0, 26.0],
                                Button::new(
                                    RichText::new(if is_low { "LOW" } else { "ALV" })
                                        .monospace()
                                        .size(10.0)
                                        .color(if is_low { p.status_pass } else { p.accent_text }),
                                )
                                .fill(p.bg_card)
                                .stroke(Stroke::new(1.0_f32, p.border_default))
                                .corner_radius(5),
                            )
                            .on_hover_text("Toggle Low / Alive Mode")
                            .clicked()
                        {
                            self.state.mode = if is_low { UiMode::Alive } else { UiMode::Low };
                            self.apply_theme(ctx);
                        }
                    }

                    ui.add_space(8.0);
                    self.nav_row(ui, NavItem::Settings, collapsed);
                    self.nav_row(ui, NavItem::Providers, collapsed);
                    ui.add_space(4.0);
                    ui.separator();
                });
            });
    }

    fn nav_row(&mut self, ui: &mut Ui, item: NavItem, collapsed: bool) {
        let p = self.palette;
        let selected = self.active_nav == item;
        let height = 30.0;
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                item.label(),
            )
        });
        let activate = resp.clicked()
            || (resp.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)));
        let hovered = resp.hovered();

        if selected {
            ui.painter().rect_filled(rect, 6.0, p.bg_selected);
            let bar = Rect::from_min_size(
                pos2(rect.left(), rect.top() + 6.0),
                vec2(3.0, rect.height() - 12.0),
            );
            ui.painter().rect_filled(bar, 2.0, p.accent_primary);
        } else if hovered {
            ui.painter().rect_filled(rect, 6.0, p.bg_hover);
        }

        let icon_color = if selected {
            p.accent_text
        } else if hovered {
            p.fg_primary
        } else {
            p.fg_secondary
        };
        let text_color = if selected || hovered {
            p.fg_primary
        } else {
            p.fg_secondary
        };

        if collapsed {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                item.icon(),
                egui::FontId::new(17.0, FontFamily::Name("icons".into())),
                icon_color,
            );
            if resp.on_hover_text(item.label()).clicked() || activate {
                if matches!(item, NavItem::DocsVault | NavItem::MindTaste) {
                    self.taste.stack = item == NavItem::DocsVault;
                }
                self.active_nav = item;
            }
        } else {
            ui.painter().text(
                pos2(rect.left() + 18.0, rect.center().y),
                egui::Align2::CENTER_CENTER,
                item.icon(),
                egui::FontId::new(15.5, FontFamily::Name("icons".into())),
                icon_color,
            );
            ui.painter().text(
                pos2(rect.left() + 34.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                item.label(),
                egui::FontId::proportional(13.0),
                text_color,
            );
            if item == NavItem::Dashboard {
                let pending = self
                    .briefs
                    .iter()
                    .filter(|b| b.status == BriefStatus::NeedsApproval)
                    .count();
                if pending > 0 {
                    let badge = Rect::from_center_size(
                        pos2(rect.right() - 16.0, rect.center().y),
                        vec2(20.0, 17.0),
                    );
                    ui.painter()
                        .rect_filled(badge, 4.0, p.accent_primary.gamma_multiply(0.22));
                    ui.painter().text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        pending.to_string(),
                        egui::FontId::monospace(10.5),
                        p.accent_text,
                    );
                }
            }
            if activate {
                if matches!(item, NavItem::DocsVault | NavItem::MindTaste) {
                    self.taste.stack = item == NavItem::DocsVault;
                }
                self.active_nav = item;
            }
        }
        ui.add_space(2.0);
    }

    fn render_topbar(&mut self, ctx: &Context, now: f64) {
        let p = self.palette;
        TopBottomPanel::top("quel_topbar")
            .exact_height(46.0)
            .frame(
                Frame::new()
                    .fill(p.bg_rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Breadcrumb
                    ui.label(RichText::new("Quel").size(13.0).color(p.fg_muted));
                    ui.label(RichText::new("/").size(13.0).color(p.border_strong));
                    ui.label(
                        RichText::new(self.active_nav.label())
                            .size(13.5)
                            .strong()
                            .color(p.fg_primary),
                    );

                    ui.add_space(12.0);
                    egui::ComboBox::from_id_salt("role_pack_pick")
                        .selected_text(
                            RichText::new(format!(
                                "{} {}",
                                ic::BRIEFCASE,
                                ROLE_PACKS[self.role_pack]
                            ))
                            .size(12.0)
                            .color(p.fg_secondary),
                        )
                        .width(142.0)
                        .show_ui(ui, |ui| {
                            for (i, pack) in ROLE_PACKS.iter().enumerate() {
                                if ui.selectable_value(&mut self.role_pack, i, *pack).changed() {
                                    self.set_toast(
                                        format!("Switched workspace preset to {pack}"),
                                        now,
                                    );
                                }
                            }
                        });

                    ui.add_space(10.0);

                    // Command Palette Trigger
                    let search_w = (ui.available_width() - 360.0).clamp(160.0, 290.0);
                    let (s_rect, s_resp) =
                        ui.allocate_exact_size(vec2(search_w, 28.0), Sense::click());
                    ui.painter().rect(
                        s_rect,
                        6.0,
                        p.bg_card,
                        Stroke::new(
                            1.0_f32,
                            if s_resp.hovered() {
                                p.border_strong
                            } else {
                                p.border_default
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        pos2(s_rect.left() + 10.0, s_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("{}  Search commands, docs...", ic::MAGNIFYING_GLASS),
                        egui::FontId::proportional(12.0),
                        p.fg_muted,
                    );
                    let kbd = Rect::from_center_size(
                        pos2(s_rect.right() - 26.0, s_rect.center().y),
                        vec2(38.0, 18.0),
                    );
                    ui.painter().rect(
                        kbd,
                        3.0,
                        p.bg_panel,
                        Stroke::new(1.0_f32, p.border_subtle),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        kbd.center(),
                        egui::Align2::CENTER_CENTER,
                        "Ctrl K",
                        egui::FontId::monospace(9.5),
                        p.fg_muted,
                    );
                    if s_resp.clicked() {
                        self.cmd_open = true;
                        self.cmd_query.clear();
                    }

                    // Right Telemetry + Pause All Kill Switch
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let pause_fill = if self.paused_all {
                            p.status_danger
                        } else {
                            p.bg_card
                        };
                        let pause_fg = if self.paused_all {
                            Color32::WHITE
                        } else {
                            p.status_danger
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if self.paused_all {
                                        format!("{}  Paused", ic::PLAY)
                                    } else {
                                        format!("{}  Pause All", ic::PAUSE)
                                    })
                                    .size(12.0)
                                    .strong()
                                    .color(pause_fg),
                                )
                                .fill(pause_fill)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if self.paused_all {
                                        p.status_danger
                                    } else {
                                        p.border_default
                                    },
                                ))
                                .corner_radius(5),
                            )
                            .clicked()
                        {
                            self.paused_all = !self.paused_all;
                            self.set_toast(
                                if self.paused_all {
                                    "All background agents paused (0 tokens/min)"
                                } else {
                                    "Background agents resumed"
                                },
                                now,
                            );
                        }

                        ui.add_space(8.0);
                        // Telemetry Pill
                        Frame::new()
                            .fill(p.bg_card)
                            .stroke(Stroke::new(1.0_f32, p.border_default))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(
                                        RichText::new("$0.04 / $5.00")
                                            .monospace()
                                            .size(11.5)
                                            .color(p.status_pass),
                                    );
                                    ui.label(RichText::new("·").color(p.border_strong));
                                    ui.label(
                                        RichText::new("91% cache")
                                            .monospace()
                                            .size(11.5)
                                            .color(p.fg_secondary),
                                    );
                                    if let Some(mib) = self.pss_mib {
                                        ui.label(RichText::new("·").color(p.border_strong));
                                        ui.label(
                                            RichText::new(format!("{mib:.1} MiB"))
                                                .monospace()
                                                .size(11.5)
                                                .color(p.accent_text),
                                        );
                                    }
                                });
                            });
                    });
                });
            });
    }

    fn render_main(&mut self, ctx: &Context, now: f64) {
        let p = self.palette;
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_panel).inner_margin(Margin::same(0)))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(26, 22))
                        .show(ui, |ui| {
                            if let Some((msg, _)) = &self.toast {
                                Frame::new()
                                    .fill(p.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, p.border_focus))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(ic::CHECK_CIRCLE)
                                                    .color(p.status_pass),
                                            );
                                            ui.label(
                                                RichText::new(msg).size(12.5).color(p.fg_primary),
                                            );
                                        });
                                    });
                                ui.add_space(12.0);
                            }

                            match self.active_nav {
                                NavItem::MindTaste | NavItem::DocsVault => {
                                    if self.taste.show(ui, &mut self.state.taste, p, false).changed
                                        && let Err(e) = self.state.save()
                                    {
                                        self.set_toast(
                                            format!("Could not save preferences · {e}"),
                                            now,
                                        );
                                    }
                                    self.active_nav = if self.taste.stack {
                                        NavItem::DocsVault
                                    } else {
                                        NavItem::MindTaste
                                    };
                                }
                                NavItem::Channels => {
                                    if self
                                        .channels
                                        .show(ui, &mut self.state, &self.portraits, p, false)
                                        .changed
                                        && let Err(e) = self.state.save()
                                    {
                                        self.set_toast(
                                            format!("Could not save channels · {e}"),
                                            now,
                                        );
                                    }
                                }
                                NavItem::OrgBoard => {
                                    if self
                                        .board
                                        .show(ui, &mut self.state, &self.portraits, p, false)
                                        .changed
                                    {
                                        if let Err(err) = self.state.save() {
                                            self.set_toast(
                                                format!("Could not save board · {err}"),
                                                now,
                                            );
                                        }
                                    }
                                }
                                NavItem::Dashboard => self.render_dashboard_body(ui, now),
                                NavItem::Settings => self.render_settings_body(ui, ctx, now),
                                other => self.render_placeholder(ui, other),
                            }
                        });
                });
            });
    }

    fn render_dashboard_body(&mut self, ui: &mut Ui, now: f64) {
        let p = self.palette;
        let pending_count = self
            .briefs
            .iter()
            .filter(|b| b.status == BriefStatus::NeedsApproval)
            .count();

        // Row 1: Header + Action CTAs
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Workspace Overview")
                        .size(20.0)
                        .strong()
                        .color(p.fg_primary),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(if pending_count > 0 {
                        format!(
                            "{pending_count} overnight deliverables waiting for 1-click review · All sandboxes isolated"
                        )
                    } else {
                        "All overnight deliverables reviewed · Background watchers idle at 0 tokens".into()
                    })
                    .size(13.0)
                    .color(p.fg_secondary),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new(format!("{}  Approve Ready", ic::CHECK))
                                .size(12.5)
                                .strong()
                                .color(p.accent_on_primary),
                        )
                        .fill(p.accent_primary)
                        .stroke(Stroke::NONE)
                        .corner_radius(6),
                    )
                    .clicked()
                {
                    for b in &mut self.briefs {
                        if b.status == BriefStatus::NeedsApproval {
                            b.status = BriefStatus::Approved;
                        }
                    }
                    self.set_toast("Approved all ready overnight deliverables", now);
                }
            });
        });

        ui.add_space(18.0);

        // Row 2: 4 KPI Metric Cards with Vector Sparklines
        let pss_str = self
            .pss_mib
            .map_or_else(|| "28.4 MiB".into(), |m| format!("{m:.1} MiB"));
        let kpis: [(&str, &str, &str, Color32, &[f32]); 4] = [
            (
                "OVERNIGHT SPEND",
                "$0.04",
                "-94% vs frontier",
                p.status_pass,
                &[0.85, 0.62, 0.48, 0.35, 0.19, 0.11, 0.08],
            ),
            (
                "MODEL SPEND",
                "$14.80",
                "38 sample tasks",
                p.accent_text,
                &[0.18, 0.25, 0.36, 0.44, 0.62, 0.78, 0.94],
            ),
            (
                "PROMPT CACHE HIT",
                "91.4%",
                "+12.1% this week",
                p.status_pass,
                &[0.54, 0.68, 0.74, 0.81, 0.86, 0.89, 0.91],
            ),
            (
                "PROCESS MEMORY",
                &pss_str,
                "0.0 MiB daemon idle",
                p.status_info,
                &[0.42, 0.40, 0.39, 0.41, 0.38, 0.37, 0.36],
            ),
        ];

        ui.columns(4, |cols| {
            for (i, (label, value, delta, color, pts)) in kpis.iter().enumerate() {
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_default))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(14))
                    .show(&mut cols[i], |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(*label).size(10.5).strong().color(p.fg_muted));
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(*value)
                                    .monospace()
                                    .size(22.0)
                                    .strong()
                                    .color(p.fg_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                draw_sparkline(ui, vec2(58.0, 22.0), pts, *color);
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(*delta).size(11.5).color(*color));
                    });
            }
        });

        ui.add_space(18.0);

        // Row 3: 2-Column Asymmetric Main Grid (Left 64% Brief Queue · Right 36% Efficiency + System)
        let total_w = ui.available_width();
        let left_w = ((total_w - 16.0) * 0.64).max(340.0);
        let right_w = (total_w - 16.0 - left_w).max(240.0);

        ui.horizontal_top(|ui| {
            // Left Column: Morning Executive Brief Queue
            ui.allocate_ui(vec2(left_w, 0.0), |ui| {
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_default))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Morning Executive Brief")
                                    .size(15.0)
                                    .strong()
                                    .color(p.fg_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for (idx, name) in [(2, "Resolved"), (1, "Pending"), (0, "All")] {
                                    let active = self.brief_filter == idx;
                                    if ui
                                        .add(
                                            Button::new(RichText::new(name).size(11.5).color(
                                                if active { p.fg_primary } else { p.fg_muted },
                                            ))
                                            .fill(if active {
                                                p.bg_selected
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if active {
                                                    p.border_default
                                                } else {
                                                    Color32::TRANSPARENT
                                                },
                                            ))
                                            .corner_radius(5),
                                        )
                                        .clicked()
                                    {
                                        self.brief_filter = idx;
                                    }
                                }
                            });
                        });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(10.0);

                        let mut action_taken: Option<(usize, BriefStatus)> = None;
                        for (idx, item) in self.briefs.iter().enumerate() {
                            let visible = match self.brief_filter {
                                1 => item.status == BriefStatus::NeedsApproval,
                                2 => item.status != BriefStatus::NeedsApproval,
                                _ => true,
                            };
                            if !visible {
                                continue;
                            }

                            Frame::new()
                                .fill(p.bg_panel)
                                .stroke(Stroke::new(1.0_f32, p.border_subtle))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let badge_col = match item.badge_kind {
                                            1 => p.status_pass,
                                            2 => p.status_warn,
                                            _ => p.status_info,
                                        };
                                        pill_badge(ui, item.badge, badge_col, p);
                                        ui.label(
                                            RichText::new(item.domain).size(11.5).color(p.fg_muted),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(item.cost)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(p.status_pass),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(item.title)
                                            .size(13.5)
                                            .strong()
                                            .color(p.fg_primary),
                                    );
                                    ui.add_space(3.0);
                                    ui.label(
                                        RichText::new(item.meta).size(12.0).color(p.fg_secondary),
                                    );
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| match item.status {
                                        BriefStatus::NeedsApproval => {
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new("Approve")
                                                            .size(12.0)
                                                            .strong()
                                                            .color(p.accent_on_primary),
                                                    )
                                                    .fill(p.accent_primary)
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(5),
                                                )
                                                .clicked()
                                            {
                                                action_taken = Some((idx, BriefStatus::Approved));
                                            }
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new("Reject & Teach Taste")
                                                            .size(12.0)
                                                            .color(p.fg_secondary),
                                                    )
                                                    .fill(p.bg_card)
                                                    .stroke(Stroke::new(1.0_f32, p.border_default))
                                                    .corner_radius(5),
                                                )
                                                .clicked()
                                            {
                                                action_taken = Some((idx, BriefStatus::Rejected));
                                            }
                                        }
                                        BriefStatus::Approved => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  Approved",
                                                    ic::CHECK_CIRCLE
                                                ))
                                                .size(12.0)
                                                .color(p.status_pass),
                                            );
                                        }
                                        BriefStatus::Rejected => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  Rejected · View in Mind & Taste",
                                                    ic::X_CIRCLE
                                                ))
                                                .size(12.0)
                                                .color(p.status_warn),
                                            );
                                        }
                                    });
                                });
                            ui.add_space(8.0);
                        }

                        if let Some((idx, st)) = action_taken {
                            self.briefs[idx].status = st;
                            let title = self.briefs[idx].title;
                            let notice = match st {
                                BriefStatus::Approved => format!("Approved: {title}"),
                                BriefStatus::Rejected => {
                                    self.taste.learn(&mut self.state.taste, title);
                                    match self.state.save() {
                                        Ok(()) => {
                                            "Taste updated · Open Mind & Taste to review".into()
                                        }
                                        Err(e) => format!("Could not save Taste rule · {e}"),
                                    }
                                }
                                BriefStatus::NeedsApproval => String::new(),
                            };
                            self.set_toast(notice, now);
                        }
                    });
            });

            ui.add_space(16.0);

            // Right Column: Cost Efficiency Chart + Guardrails Status
            ui.allocate_ui(vec2(right_w, 0.0), |ui| {
                // Card A: Token & Cost Efficiency
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_default))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Token Efficiency")
                                    .size(15.0)
                                    .strong()
                                    .color(p.fg_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("7-day savings").size(11.5).color(p.fg_muted),
                                );
                            });
                        });
                        ui.add_space(10.0);
                        draw_area_chart(
                            ui,
                            vec2(ui.available_width(), 92.0),
                            &[0.32, 0.44, 0.51, 0.64, 0.72, 0.85, 0.91],
                            p,
                        );
                        ui.add_space(12.0);
                        for (label, pct, col) in [
                            ("Prompt Cache Hit", 0.91, p.status_pass),
                            ("Lazy MCP Reduction", 0.88, p.accent_primary),
                        ] {
                            metric_bar(ui, label, pct, col, p);
                            ui.add_space(8.0);
                        }
                    });

                ui.add_space(14.0);

                // Card B: System & Kernel Guardrails
                Frame::new()
                    .fill(p.bg_card)
                    .stroke(Stroke::new(1.0_f32, p.border_default))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            RichText::new("Runtime & Guardrails")
                                .size(15.0)
                                .strong()
                                .color(p.fg_primary),
                        );
                        ui.add_space(10.0);
                        for (name, status, col) in [
                            ("queld Daemon", "0.0 MiB idle", p.status_pass),
                            ("Kernel Sandbox", "bwrap + net=none", p.status_pass),
                            ("Docs Vault", "14 pinned libs", p.accent_text),
                            ("Overnight Cap", "$0.04 / $0.50", p.status_info),
                        ] {
                            ui.horizontal(|ui| {
                                let (d, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                                ui.painter().circle_filled(d.center(), 3.2, col);
                                ui.label(RichText::new(name).size(12.5).color(p.fg_secondary));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(status)
                                            .monospace()
                                            .size(11.5)
                                            .color(p.fg_primary),
                                    );
                                });
                            });
                            ui.add_space(6.0);
                        }
                    });
            });
        });
    }

    fn render_settings_body(&mut self, ui: &mut Ui, ctx: &Context, now: f64) {
        let p = self.palette;
        ui.label(
            RichText::new("Settings")
                .size(20.0)
                .strong()
                .color(p.fg_primary),
        );
        ui.add_space(14.0);
        Frame::new()
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0_f32, p.border_default))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width().min(560.0));
                ui.label(
                    RichText::new("Performance Mode")
                        .strong()
                        .color(p.fg_primary),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let alive = self.state.mode == UiMode::Alive;
                    if ui.selectable_label(alive, "Alive (Animated)").clicked() && !alive {
                        self.state.mode = UiMode::Alive;
                        self.apply_theme(ctx);
                        self.set_toast("Switched to Alive Mode", now);
                    }
                    if ui
                        .selectable_label(!alive, "Low (Static · Minimal RAM/CPU)")
                        .clicked()
                        && alive
                    {
                        self.state.mode = UiMode::Low;
                        self.apply_theme(ctx);
                        self.set_toast("Switched to Low / Static Mode", now);
                    }
                });
                ui.add_space(14.0);
                ui.label(RichText::new("Theme").strong().color(p.fg_primary));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let dark = self.state.theme == ThemeMode::Dark;
                    if ui.selectable_label(dark, "Graphite Dark").clicked() && !dark {
                        self.state.theme = ThemeMode::Dark;
                        self.apply_theme(ctx);
                    }
                    if ui.selectable_label(!dark, "Stone Light").clicked() && dark {
                        self.state.theme = ThemeMode::Light;
                        self.apply_theme(ctx);
                    }
                });
            });
    }

    fn render_placeholder(&mut self, ui: &mut Ui, item: NavItem) {
        let p = self.palette;
        Frame::new()
            .fill(p.bg_card)
            .stroke(Stroke::new(1.0_f32, p.border_default))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width().min(520.0));
                ui.label(
                    RichText::new(format!("{}  {}", item.icon(), item.label()))
                        .size(18.0)
                        .strong()
                        .color(p.fg_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(item.section_hint())
                        .size(13.0)
                        .color(p.fg_secondary),
                );
                ui.add_space(14.0);
                if ui
                    .add(
                        Button::new(
                            RichText::new("Back to Dashboard")
                                .size(12.5)
                                .strong()
                                .color(p.accent_on_primary),
                        )
                        .fill(p.accent_primary)
                        .stroke(Stroke::NONE)
                        .corner_radius(5),
                    )
                    .clicked()
                {
                    self.active_nav = NavItem::Dashboard;
                }
            });
    }

    fn render_command_palette(&mut self, ctx: &Context, now: f64) {
        let p = self.palette;
        egui::Window::new("Command Palette")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 72.0))
            .default_width(460.0)
            .max_width(460.0)
            .frame(
                Frame::new()
                    .fill(p.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                let edit = egui::TextEdit::singleline(&mut self.cmd_query)
                    .hint_text("Jump to a tab or /pin https://…")
                    .desired_width(ui.available_width());
                ui.add(edit).request_focus();
                ui.add_space(8.0);
                let q = self.cmd_query.to_lowercase();
                if let Some(link) = self.cmd_query.strip_prefix("/pin ") {
                    if ui.button("Review link in Stack & Docs").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        self.active_nav = NavItem::DocsVault;
                        self.taste.stack = true;
                        self.taste
                            .library
                            .start(&self.state.taste.vault, link.trim());
                        self.cmd_open = false;
                    }
                }
                for item in [
                    NavItem::Dashboard,
                    NavItem::OrgBoard,
                    NavItem::Channels,
                    NavItem::MindTaste,
                    NavItem::DocsVault,
                    NavItem::Settings,
                ] {
                    if !q.is_empty() && !item.label().to_lowercase().contains(&q) {
                        continue;
                    }
                    if ui
                        .add_sized(
                            [ui.available_width(), 28.0],
                            Button::new(
                                RichText::new(format!("{}   {}", item.icon(), item.label()))
                                    .size(13.0)
                                    .color(p.fg_primary),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        if matches!(item, NavItem::DocsVault | NavItem::MindTaste) {
                            self.taste.stack = item == NavItem::DocsVault;
                        }
                        self.active_nav = item;
                        self.cmd_open = false;
                        self.set_toast(format!("Opened {}", item.label()), now);
                    }
                }
            });
    }
}

fn pill_badge(ui: &mut Ui, text: &str, color: Color32, p: Palette) {
    Frame::new()
        .fill(color.gamma_multiply(if p.is_dark { 0.16 } else { 0.12 }))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .monospace()
                    .size(10.0)
                    .strong()
                    .color(color),
            );
        });
}

fn metric_bar(ui: &mut Ui, label: &str, pct: f32, color: Color32, p: Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.fg_secondary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{:.0}%", pct * 100.0))
                    .monospace()
                    .size(11.5)
                    .color(p.fg_primary),
            );
        });
    });
    ui.add_space(3.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, p.bg_canvas);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * pct.clamp(0.0, 1.0), 5.0));
    ui.painter().rect_filled(fill, 3.0, color);
}

fn draw_sparkline(ui: &mut Ui, size: Vec2, pts: &[f32], color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if pts.len() < 2 {
        return;
    }
    let step = rect.width() / (pts.len() - 1) as f32;
    let coords: Vec<Pos2> = pts
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            pos2(
                rect.left() + i as f32 * step,
                rect.bottom() - v.clamp(0.0, 1.0) * rect.height(),
            )
        })
        .collect();
    for seg in coords.windows(2) {
        ui.painter()
            .line_segment([seg[0], seg[1]], Stroke::new(1.6_f32, color));
    }
}

fn draw_area_chart(ui: &mut Ui, size: Vec2, pts: &[f32], p: Palette) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        6.0,
        p.bg_canvas,
        Stroke::new(1.0_f32, p.border_subtle),
        StrokeKind::Inside,
    );
    // Subtle horizontal gridlines
    for frac in [0.25_f32, 0.5, 0.75] {
        let y = rect.top() + rect.height() * frac;
        ui.painter().line_segment(
            [pos2(rect.left() + 1.0, y), pos2(rect.right() - 1.0, y)],
            Stroke::new(1.0_f32, p.border_subtle.gamma_multiply(0.6)),
        );
    }
    if pts.len() < 2 {
        return;
    }
    let pad = 10.0;
    let inner = rect.shrink(pad);
    let step = inner.width() / (pts.len() - 1) as f32;
    let coords: Vec<Pos2> = pts
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            pos2(
                inner.left() + i as f32 * step,
                inner.bottom() - v.clamp(0.0, 1.0) * inner.height(),
            )
        })
        .collect();
    for seg in coords.windows(2) {
        ui.painter()
            .line_segment([seg[0], seg[1]], Stroke::new(2.0_f32, p.status_pass));
    }
    for pt in coords {
        ui.painter().circle_filled(pt, 2.8, p.status_pass);
    }
}

fn read_pss_mib() -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/smaps_rollup")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|l| {
                    l.strip_prefix("Pss:")?
                        .split_whitespace()
                        .next()?
                        .parse::<f32>()
                        .ok()
                })
            })
            .map(|kb| kb / 1024.0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn org_board_fits_dashboard() {
        let ctx = Context::default();
        let mut app = DashboardApp::new(&ctx, UiMode::Low);
        app.state = State::default();
        // Keep this render-only test from starting a lease or saving user data.
        crate::board::unassign(&mut app.state, 3);
        app.active_nav = NavItem::OrgBoard;
        for size in [egui::vec2(1240., 780.), egui::vec2(760., 520.)] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    app.render_sidebar(ctx);
                    app.render_topbar(ctx, 0.);
                    app.render_main(ctx, 0.);
                },
            );
            for label in ["Q-101", "New ticket", "Agents  3"] {
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(label) && s.clip_rect.intersect(screen).contains_rect(t.visual_bounding_rect()))),"clipped {label} at {size:?}");
            }
        }
    }
}
