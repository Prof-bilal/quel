use crate::state::{ThemeMode, UiMode};
use egui::{Color32, Context, CornerRadius, FontId, Shadow, Stroke, TextStyle, Visuals, vec2};
use std::{fs, path::PathBuf, time::SystemTime};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_rail: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_selected: Color32,
    pub border_subtle: Color32,
    pub border_default: Color32,
    pub border_strong: Color32,
    pub border_focus: Color32,
    pub fg_primary: Color32,
    pub fg_secondary: Color32,
    pub fg_muted: Color32,
    pub accent_primary: Color32,
    pub accent_on_primary: Color32,
    pub accent_text: Color32,
    pub status_pass: Color32,
    pub status_warn: Color32,
    pub status_danger: Color32,
    pub status_info: Color32,
    pub is_dark: bool,
}

impl Palette {
    pub const GRAPHITE_DARK: Self = Self {
        bg_canvas: Color32::from_rgb(17, 18, 20),         // #111214
        bg_rail: Color32::from_rgb(22, 24, 27),           // #16181B
        bg_panel: Color32::from_rgb(27, 29, 33),          // #1B1D21
        bg_card: Color32::from_rgb(34, 37, 42),           // #22252A
        bg_elevated: Color32::from_rgb(42, 46, 53),       // #2A2E35
        bg_hover: Color32::from_rgb(38, 42, 48),          // #262A30
        bg_selected: Color32::from_rgb(48, 53, 61),       // #30353D
        border_subtle: Color32::from_rgb(36, 39, 45),     // #24272D
        border_default: Color32::from_rgb(52, 57, 66),    // #343942
        border_strong: Color32::from_rgb(72, 79, 92),     // #484F5C
        border_focus: Color32::from_rgb(107, 150, 245),   // #6B96F5
        fg_primary: Color32::from_rgb(236, 238, 242),     // #ECEEF2
        fg_secondary: Color32::from_rgb(166, 173, 186),   // #A6ADBA
        fg_muted: Color32::from_rgb(141, 149, 165),       // #8D95A5
        accent_primary: Color32::from_rgb(91, 141, 239),  // #5B8DEF
        accent_on_primary: Color32::from_rgb(14, 17, 22), // #0E1116
        accent_text: Color32::from_rgb(124, 165, 248),    // #7CA5F8
        status_pass: Color32::from_rgb(71, 193, 128),     // #47C180
        status_warn: Color32::from_rgb(224, 164, 62),     // #E0A43E
        status_danger: Color32::from_rgb(236, 112, 112),  // #EC7070
        status_info: Color32::from_rgb(94, 176, 224),     // #5EB0E0
        is_dark: true,
    };

    pub const STONE_LIGHT: Self = Self {
        bg_canvas: Color32::from_rgb(234, 236, 239),   // #EAECEF
        bg_rail: Color32::from_rgb(239, 241, 244),     // #EFF1F4
        bg_panel: Color32::from_rgb(245, 246, 248),    // #F5F6F8
        bg_card: Color32::from_rgb(255, 255, 255),     // #FFFFFF
        bg_elevated: Color32::from_rgb(255, 255, 255), // #FFFFFF
        bg_hover: Color32::from_rgb(229, 232, 238),    // #E5E8EE
        bg_selected: Color32::from_rgb(220, 226, 236), // #DCE2EC
        border_subtle: Color32::from_rgb(223, 227, 232), // #DFE3E8
        border_default: Color32::from_rgb(200, 207, 216), // #C8CFD8
        border_strong: Color32::from_rgb(168, 177, 190), // #A8B1BE
        border_focus: Color32::from_rgb(43, 95, 199),  // #2B5FC7
        fg_primary: Color32::from_rgb(22, 24, 29),     // #16181D
        fg_secondary: Color32::from_rgb(74, 81, 94),   // #4A515E
        fg_muted: Color32::from_rgb(94, 102, 117),     // #5E6675
        accent_primary: Color32::from_rgb(43, 95, 199), // #2B5FC7
        accent_on_primary: Color32::from_rgb(255, 255, 255),
        accent_text: Color32::from_rgb(36, 84, 181), // #2454B5
        status_pass: Color32::from_rgb(26, 122, 70), // #1A7A46
        status_warn: Color32::from_rgb(148, 93, 6),  // #945D06
        status_danger: Color32::from_rgb(190, 52, 52), // #BE3434
        status_info: Color32::from_rgb(27, 107, 154), // #1B6B9A
        is_dark: false,
    };

    pub fn for_theme(theme: ThemeMode) -> Self {
        match theme {
            ThemeMode::Dark => Self::GRAPHITE_DARK,
            ThemeMode::Light => Self::STONE_LIGHT,
        }
    }

    pub fn with_overrides(mut self, toml_src: &str) -> Self {
        for raw in toml_src.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            let Some(color) = parse_hex(val) else {
                continue;
            };
            match key {
                "bg.canvas" => self.bg_canvas = color,
                "bg.rail" => self.bg_rail = color,
                "bg.panel" => self.bg_panel = color,
                "bg.card" => self.bg_card = color,
                "bg.elevated" => self.bg_elevated = color,
                "border.subtle" => self.border_subtle = color,
                "border.default" => self.border_default = color,
                "border.strong" => self.border_strong = color,
                "border.focus" => self.border_focus = color,
                "fg.primary" => self.fg_primary = color,
                "fg.secondary" => self.fg_secondary = color,
                "fg.muted" => self.fg_muted = color,
                "accent.primary" => self.accent_primary = color,
                "accent.text" => self.accent_text = color,
                "status.pass" => self.status_pass = color,
                "status.warn" => self.status_warn = color,
                "status.danger" => self.status_danger = color,
                "status.info" => self.status_info = color,
                _ => {}
            }
        }
        self
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

pub fn theme_config_path() -> PathBuf {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into())).join(".config")
        });
    dir.join("quel/theme.toml")
}

pub struct ThemeWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
    cached_src: Option<String>,
}

impl Default for ThemeWatcher {
    fn default() -> Self {
        let path = theme_config_path();
        let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let cached_src = fs::read_to_string(&path).ok();
        Self {
            path,
            last_modified,
            cached_src,
        }
    }
}

impl ThemeWatcher {
    pub fn poll_changed(&mut self) -> bool {
        let mtime = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if mtime != self.last_modified {
            self.last_modified = mtime;
            self.cached_src = fs::read_to_string(&self.path).ok();
            true
        } else {
            false
        }
    }

    pub fn resolve(&self, mode: ThemeMode) -> Palette {
        let base = Palette::for_theme(mode);
        if let Some(src) = &self.cached_src {
            base.with_overrides(src)
        } else {
            base
        }
    }
}

pub fn apply_style(ctx: &Context, p: Palette, ui_mode: UiMode, reduced: bool) {
    let low = ui_mode == UiMode::Low || reduced;
    ctx.style_mut(|s| {
        s.visuals = if p.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        s.animation_time = if low { 0.0 } else { 0.12 };
        s.visuals.panel_fill = p.bg_panel;
        s.visuals.window_fill = p.bg_elevated;
        s.visuals.faint_bg_color = p.bg_card;
        s.visuals.extreme_bg_color = p.bg_canvas;
        s.visuals.code_bg_color = p.bg_canvas;
        s.visuals.override_text_color = Some(p.fg_primary);
        s.visuals.hyperlink_color = p.accent_text;
        s.visuals.warn_fg_color = p.status_warn;
        s.visuals.error_fg_color = p.status_danger;

        s.visuals.selection.bg_fill = p.accent_primary.gamma_multiply(0.28);
        s.visuals.selection.stroke = Stroke::new(1.5_f32, p.border_focus);

        s.visuals.window_corner_radius = CornerRadius::same(10);
        s.visuals.window_stroke = Stroke::new(1.0_f32, p.border_default);
        s.visuals.window_shadow = if low {
            Shadow::NONE
        } else {
            Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(112),
            }
        };
        s.visuals.popup_shadow = if low {
            Shadow::NONE
        } else {
            Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: Color32::from_black_alpha(90),
            }
        };

        let r_sm = CornerRadius::same(5);
        s.visuals.widgets.noninteractive.bg_fill = p.bg_panel;
        s.visuals.widgets.noninteractive.weak_bg_fill = p.bg_card;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
        s.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.fg_secondary);
        s.visuals.widgets.noninteractive.corner_radius = r_sm;

        s.visuals.widgets.inactive.bg_fill = p.bg_card;
        s.visuals.widgets.inactive.weak_bg_fill = p.bg_card;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_default);
        s.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.fg_primary);
        s.visuals.widgets.inactive.corner_radius = r_sm;

        s.visuals.widgets.hovered.bg_fill = p.bg_hover;
        s.visuals.widgets.hovered.weak_bg_fill = p.bg_hover;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
        s.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.fg_primary);
        s.visuals.widgets.hovered.corner_radius = r_sm;

        s.visuals.widgets.active.bg_fill = p.bg_selected;
        s.visuals.widgets.active.weak_bg_fill = p.bg_selected;
        s.visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.border_focus);
        s.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.fg_primary);
        s.visuals.widgets.active.corner_radius = r_sm;

        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 28.0;

        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(16.0));
    });
}
