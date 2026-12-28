//! Electric Orbit colors shared by native and WebAssembly workspaces.
//! Controls, quiet surfaces and data lanes have separate semantic roles.

use std::cell::Cell;

use egui::{Color32, FontFamily, FontId, TextStyle, Theme, Visuals, vec2};

/// The interface theme the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemePref {
    /// Follow the operating system's light/dark appearance.
    #[default]
    System,
    Light,
    Dark,
}

/// Used when the OS reports no appearance.
pub const SYSTEM_FALLBACK: Theme = Theme::Dark;

impl ThemePref {
    pub const ALL: [ThemePref; 3] = [ThemePref::System, ThemePref::Light, ThemePref::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|pref| pref.as_str().eq_ignore_ascii_case(text.trim()))
    }

    pub fn resolve(self, system: Option<Theme>) -> Theme {
        match self {
            Self::System => system.unwrap_or(SYSTEM_FALLBACK),
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
        }
    }
}

thread_local! {
    static ACTIVE: Cell<Theme> = const { Cell::new(Theme::Dark) };
    static PREF: Cell<ThemePref> = const { Cell::new(ThemePref::System) };
    static LAST_SYSTEM: Cell<Option<Theme>> = const { Cell::new(None) };
}

pub fn active() -> Theme {
    ACTIVE.with(Cell::get)
}

pub fn set_active(theme: Theme) {
    ACTIVE.with(|cell| cell.set(theme));
}

pub fn theme_pref() -> ThemePref {
    PREF.with(Cell::get)
}

pub fn set_theme_pref(pref: ThemePref) {
    PREF.with(|cell| cell.set(pref));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub chrome: Color32,
    pub chrome_dark: Color32,
    pub panel: Color32,
    pub tab_active: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub border: Color32,
    pub canvas: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub icon: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub hover: Color32,
    pub field: Color32,
    pub select_bg: Color32,
    pub list_bg: Color32,
    pub list_row: Color32,
    pub warn: Color32,
    pub danger: Color32,
    // Electric Orbit contextual roles. The high-contrast track remains
    // legible over both the map and the dark three-dimensional view.
    pub track: Color32,
    pub track_text: Color32,
    pub interval: Color32,
    pub interval_active: Color32,
    pub playhead: Color32,
    pub tracks: [Color32; 4],
    pub clip_ink: Color32,
    pub active_ink: Color32,
}

impl Tokens {
    pub const DARK: Tokens = Tokens {
        chrome: Color32::from_rgb(0x11, 0x1f, 0x2e),
        chrome_dark: Color32::from_rgb(0x0d, 0x17, 0x21),
        panel: Color32::from_rgb(0x13, 0x23, 0x31),
        tab_active: Color32::from_rgb(0x1e, 0x45, 0x67),
        control: Color32::from_rgb(0x20, 0x34, 0x46),
        control_hover: Color32::from_rgb(0x2a, 0x46, 0x60),
        border: Color32::from_rgb(0x2b, 0x40, 0x53),
        canvas: Color32::from_rgb(0x0d, 0x17, 0x21),
        text: Color32::from_rgb(0xf1, 0xf5, 0xf9),
        text_dim: Color32::from_rgb(0xb8, 0xc9, 0xd8),
        text_faint: Color32::from_rgb(0x96, 0xab, 0xc1),
        icon: Color32::from_rgb(0xc9, 0xd9, 0xe6),
        accent: Color32::from_rgb(0x00, 0x7b, 0xff),
        selection: Color32::from_rgb(0x24, 0x7a, 0xcc),
        hover: Color32::from_rgb(0x86, 0xc5, 0xff),
        field: Color32::from_rgb(0x0d, 0x19, 0x25),
        select_bg: Color32::from_rgb(0x17, 0x4e, 0x7e),
        list_bg: Color32::from_rgb(0x0f, 0x1d, 0x2a),
        list_row: Color32::from_rgb(0x19, 0x2c, 0x3d),
        warn: Color32::from_rgb(0xf4, 0xf7, 0x64),
        danger: Color32::from_rgb(0xff, 0x86, 0x84),
        track: Color32::from_rgb(0x0d, 0x17, 0x21),
        track_text: Color32::from_rgb(0xf1, 0xf5, 0xf9),
        interval: Color32::from_rgb(0x00, 0x7b, 0xff),
        interval_active: Color32::from_rgb(0xf4, 0xf7, 0x64),
        playhead: Color32::from_rgb(0xff, 0x37, 0x33),
        tracks: [
            Color32::from_rgb(0x70, 0xda, 0xbb),
            Color32::from_rgb(0xf4, 0xf7, 0x64),
            Color32::from_rgb(0x86, 0xc5, 0xff),
            Color32::from_rgb(0xff, 0x86, 0x84),
        ],
        clip_ink: Color32::from_rgb(0x0d, 0x17, 0x21),
        active_ink: Color32::from_rgb(0x0d, 0x17, 0x21),
    };

    pub const LIGHT: Tokens = Tokens {
        chrome: Color32::from_rgb(0xfc, 0xfd, 0xfe),
        chrome_dark: Color32::from_rgb(0xf1, 0xf5, 0xf9),
        panel: Color32::from_rgb(0xfc, 0xfd, 0xfe),
        tab_active: Color32::from_rgb(0xe0, 0xee, 0xff),
        control: Color32::from_rgb(0xed, 0xf3, 0xf9),
        control_hover: Color32::from_rgb(0xde, 0xec, 0xfa),
        border: Color32::from_rgb(0xc9, 0xd0, 0xd8),
        canvas: Color32::from_rgb(0x0d, 0x17, 0x21),
        text: Color32::from_rgb(0x12, 0x2a, 0x44),
        text_dim: Color32::from_rgb(0x46, 0x5c, 0x71),
        text_faint: Color32::from_rgb(0x54, 0x66, 0x78),
        icon: Color32::from_rgb(0x24, 0x43, 0x5d),
        accent: Color32::from_rgb(0x00, 0x6c, 0xe0),
        selection: Color32::from_rgb(0xa6, 0xcf, 0xff),
        hover: Color32::from_rgb(0x00, 0x6c, 0xe0),
        field: Color32::from_rgb(0xff, 0xff, 0xff),
        select_bg: Color32::from_rgb(0xd7, 0xea, 0xff),
        list_bg: Color32::from_rgb(0xff, 0xff, 0xff),
        list_row: Color32::from_rgb(0xf1, 0xf5, 0xf9),
        warn: Color32::from_rgb(0x84, 0x5a, 0x0b),
        danger: Color32::from_rgb(0xc0, 0x1c, 0x34),
        track: Color32::from_rgb(0xfc, 0xfd, 0xfe),
        track_text: Color32::from_rgb(0x12, 0x2a, 0x44),
        interval: Color32::from_rgb(0x00, 0x6c, 0xe0),
        interval_active: Color32::from_rgb(0x17, 0x6e, 0x55),
        playhead: Color32::from_rgb(0xe0, 0x04, 0x00),
        tracks: [
            Color32::from_rgb(0x17, 0x6e, 0x55),
            Color32::from_rgb(0x84, 0x5a, 0x0b),
            Color32::from_rgb(0x12, 0x2a, 0x44),
            Color32::from_rgb(0xc0, 0x1c, 0x34),
        ],
        clip_ink: Color32::WHITE,
        active_ink: Color32::WHITE,
    };

    pub fn of(theme: Theme) -> Tokens {
        match theme {
            Theme::Dark => Tokens::DARK,
            Theme::Light => Tokens::LIGHT,
        }
    }

    pub fn get() -> Tokens {
        Tokens::of(active())
    }
}

fn body() -> FontId {
    FontId::new(13.0, FontFamily::Proportional)
}

fn small() -> FontId {
    FontId::new(11.0, FontFamily::Proportional)
}

fn mono() -> FontId {
    FontId::new(12.0, FontFamily::Monospace)
}

fn heading() -> FontId {
    FontId::new(18.0, FontFamily::Proportional)
}

/// Keep the scene/window controls reachable at narrow widths. Layer and
/// range actions can also start a second row at explicit group boundaries.
pub(crate) fn tool_row(ui: &mut egui::Ui, strip: &'static str, contents: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width();
    let draw = |ui: &mut egui::Ui| {
        let style = ui.style_mut();
        style.spacing.item_spacing = vec2(4., 4.);
        style.spacing.button_padding = vec2(8., 4.);
        style.spacing.interact_size.y = 24.;
        style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        ui.set_min_height(24.);
        contents(ui);
    };
    let (height, scroll) = if matches!(strip, "timeline-layers" | "timeline-marks")
        || (strip == "workspace-tools" && width < 820.)
        || (strip == "timeline-clock" && width < 800.)
        || (strip == "timeline-transport" && width < 440.)
    {
        (ui.horizontal_wrapped(draw).response.rect.height(), false)
    } else {
        let out = egui::ScrollArea::horizontal().id_salt(strip).auto_shrink([false, true]).show(ui, |ui| ui.horizontal(draw));
        (out.inner_rect.height(), out.content_size.x > out.inner_rect.width())
    };
    stkcraft_trace::function_result("ui::theme::tool_row", || {
        stkcraft_trace::json!({
            "input":{"strip":strip,"width_pt":width},"output":{"height_pt":height,"scroll":scroll}
        })
    });
}

fn visuals(theme: Theme) -> Visuals {
    let t = Tokens::of(theme);
    let mut v = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    v.panel_fill = t.chrome;
    v.window_fill = t.panel;
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.chrome_dark;
    v.override_text_color = Some(t.text);
    v.selection.bg_fill = t.selection.gamma_multiply(0.55);
    v.selection.stroke = egui::Stroke::new(1.0, t.selection);
    v.hyperlink_color = t.accent;
    v.warn_fg_color = t.warn;
    v.error_fg_color = if theme == Theme::Light { Color32::from_rgb(0xc0, 0x1c, 0x34) } else { Color32::from_rgb(0xff, 0x92, 0x8f) };
    v.window_corner_radius = egui::CornerRadius::same(6);
    v.menu_corner_radius = egui::CornerRadius::same(4);
    v.window_stroke = egui::Stroke::new(1.0, t.border);
    v.widgets.noninteractive.bg_fill = t.chrome_dark;
    v.widgets.noninteractive.weak_bg_fill = t.chrome_dark;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, t.border);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, t.text_dim);
    v.widgets.inactive.bg_fill = t.control;
    v.widgets.inactive.weak_bg_fill = t.control;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, t.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, t.text);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(3);
    v.widgets.hovered.bg_fill = t.control_hover;
    v.widgets.hovered.weak_bg_fill = t.control_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, t.accent);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, t.text);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(3);
    v.widgets.active.bg_fill = t.tab_active;
    v.widgets.active.weak_bg_fill = t.tab_active;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, t.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, t.text);
    v.widgets.active.corner_radius = egui::CornerRadius::same(3);
    v.widgets.open.bg_fill = t.control;
    v.widgets.open.weak_bg_fill = t.control;
    v.widgets.open.bg_stroke = egui::Stroke::new(1.0, t.border);
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, t.text);
    stkcraft_trace::function_result(
        "ui::theme::visuals",
        || stkcraft_trace::json!({"input":{"dark":theme==Theme::Dark},"output":{"palette":"electric-orbit","dark_mode":v.dark_mode}}),
    );
    v
}

/// Install both theme styles and apply the user preference (system by default).
pub fn install(ctx: &egui::Context) {
    let pref = std::env::var("STKCRAFT_THEME").ok().and_then(|value| ThemePref::parse(&value)).unwrap_or(ThemePref::System);
    set_theme_pref(pref);
    apply(ctx, pref);
}

/// Apply the preference, resolving System from the OS.
pub fn apply(ctx: &egui::Context, pref: ThemePref) {
    let system = ctx.system_theme();
    let theme = pref.resolve(system);
    set_active(theme);
    LAST_SYSTEM.with(|cell| cell.set(system));
    ctx.set_visuals_of(Theme::Dark, visuals(Theme::Dark));
    ctx.set_visuals_of(Theme::Light, visuals(Theme::Light));
    ctx.set_theme(if pref == ThemePref::System { egui::ThemePreference::System } else { egui::ThemePreference::from(theme) });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(6.0, 4.0);
        style.spacing.button_padding = vec2(6.0, 3.0);
        style.spacing.interact_size.y = 20.0;
        style.spacing.indent = 16.0;
        style.spacing.menu_margin = egui::Margin::same(4);
        style.spacing.window_margin = egui::Margin::same(8);
        style.text_styles.insert(TextStyle::Heading, heading());
        style.text_styles.insert(TextStyle::Body, body());
        style.text_styles.insert(TextStyle::Button, body());
        style.text_styles.insert(TextStyle::Small, small());
        style.text_styles.insert(TextStyle::Monospace, mono());
    });
}

/// Keep the active tokens in sync when the OS appearance changes under System.
pub fn refresh(ctx: &egui::Context) {
    let pref = theme_pref();
    let system = ctx.system_theme();
    let stale = LAST_SYSTEM.with(|cell| cell.get()) != system;
    if pref == ThemePref::System && stale {
        apply(ctx, pref);
    } else {
        set_active(pref.resolve(system));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_distinct_and_theme_preference_resolves() {
        assert_ne!(Tokens::DARK.text, Tokens::LIGHT.text);
        assert_ne!(Tokens::DARK.chrome, Tokens::LIGHT.chrome);
        assert_eq!(Tokens::of(Theme::Dark), Tokens::DARK);
        assert_eq!(Tokens::of(Theme::Light), Tokens::LIGHT);
        assert_eq!(ThemePref::parse("System"), Some(ThemePref::System));
        assert_eq!(ThemePref::parse("light"), Some(ThemePref::Light));
        assert_eq!(ThemePref::parse("nope"), None);
        assert_eq!(ThemePref::System.resolve(None), SYSTEM_FALLBACK);
        assert_eq!(ThemePref::System.resolve(Some(Theme::Light)), Theme::Light);
        assert_eq!(ThemePref::Dark.resolve(Some(Theme::Light)), Theme::Dark);
    }
}
