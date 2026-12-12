//! ArtCraft design tokens: dark slate chrome, near-black canvas, blue accent. The palette
//! values follow the ArtCraft suite's measured look (cadcraft Tokens); every widget reads them
//! from here. Two themes are installed and the user preference (dark/light/system) selects one.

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
        let __trace = stkcraft_trace::begin("ui::theme::as_str", || serde_json::json!({"preference":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"preference":value})
        });
        __result
    }

    pub fn parse(text: &str) -> Option<Self> {
        let __trace = stkcraft_trace::begin("ui::theme::parse", || serde_json::json!({"input_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::ALL.into_iter().find(|pref| pref.as_str().eq_ignore_ascii_case(text.trim())))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"preference":value.map(|v|v.as_str())})
        });
        __result
    }

    pub fn resolve(self, system: Option<Theme>) -> Theme {
        let __trace = stkcraft_trace::begin("ui::theme::resolve", || serde_json::json!({"preference":self.as_str(),"system":format!("{:?}",system)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::System => system.unwrap_or(SYSTEM_FALLBACK),
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"theme":format!("{:?}",value)})
        });
        __result
    }
}

thread_local! {
    static ACTIVE: Cell<Theme> = const { Cell::new(Theme::Dark) };
    static PREF: Cell<ThemePref> = const { Cell::new(ThemePref::System) };
    static LAST_SYSTEM: Cell<Option<Theme>> = const { Cell::new(None) };
}

pub fn active() -> Theme {
    let __trace = stkcraft_trace::begin("ui::theme::active", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| ACTIVE.with(Cell::get))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"theme":format!("{:?}",value)})
    });
    __result
}

pub fn set_active(theme: Theme) {
    let __trace = stkcraft_trace::begin("ui::theme::set_active", || serde_json::json!({"theme":format!("{:?}",theme)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        ACTIVE.with(|cell| cell.set(theme));
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"theme":format!("{:?}",ACTIVE.with(Cell::get))})
    });
    __result
}

pub fn theme_pref() -> ThemePref {
    let __trace = stkcraft_trace::begin("ui::theme::theme_pref", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| PREF.with(Cell::get))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"preference":value.as_str()})
    });
    __result
}

pub fn set_theme_pref(pref: ThemePref) {
    let __trace = stkcraft_trace::begin("ui::theme::set_theme_pref", || serde_json::json!({"preference":pref.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        PREF.with(|cell| cell.set(pref));
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"preference":PREF.with(Cell::get).as_str()})
    });
    __result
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
}

impl Tokens {
    pub const DARK: Tokens = Tokens {
        chrome: Color32::from_rgb(0x3b, 0x44, 0x53),
        chrome_dark: Color32::from_rgb(0x31, 0x38, 0x44),
        panel: Color32::from_rgb(0x3c, 0x44, 0x52),
        tab_active: Color32::from_rgb(0x4e, 0x5a, 0x6e),
        control: Color32::from_rgb(0x50, 0x5a, 0x6d),
        control_hover: Color32::from_rgb(0x5c, 0x67, 0x7c),
        border: Color32::from_rgb(0x23, 0x29, 0x30),
        canvas: Color32::from_rgb(0x22, 0x28, 0x2f),
        text: Color32::from_rgb(0xd7, 0xdb, 0xe0),
        text_dim: Color32::from_rgb(0xa3, 0xaa, 0xb4),
        text_faint: Color32::from_rgb(0x87, 0x8d, 0x96),
        icon: Color32::from_rgb(0xcf, 0xd4, 0xdb),
        accent: Color32::from_rgb(0x3d, 0x8b, 0xfd),
        selection: Color32::from_rgb(0x4a, 0x8f, 0xff),
        hover: Color32::from_rgb(0x9c, 0xc6, 0xff),
        field: Color32::from_rgb(0x31, 0x38, 0x44),
        select_bg: Color32::from_rgb(0x3d, 0x8b, 0xfd),
        list_bg: Color32::from_rgb(0x2b, 0x31, 0x3b),
        list_row: Color32::from_rgb(0x3a, 0x42, 0x50),
        warn: Color32::from_rgb(0xff, 0xd0, 0x80),
    };

    pub const LIGHT: Tokens = Tokens {
        chrome: Color32::from_rgb(0xe4, 0xe7, 0xeb),
        chrome_dark: Color32::from_rgb(0xd5, 0xd9, 0xdf),
        panel: Color32::from_rgb(0xee, 0xf0, 0xf3),
        tab_active: Color32::from_rgb(0xc8, 0xd3, 0xe2),
        control: Color32::from_rgb(0xdc, 0xe0, 0xe6),
        control_hover: Color32::from_rgb(0xcb, 0xd2, 0xdc),
        border: Color32::from_rgb(0xb3, 0xba, 0xc4),
        canvas: Color32::from_rgb(0x22, 0x28, 0x2f),
        text: Color32::from_rgb(0x1d, 0x23, 0x2b),
        text_dim: Color32::from_rgb(0x47, 0x50, 0x5c),
        text_faint: Color32::from_rgb(0x62, 0x6a, 0x76),
        icon: Color32::from_rgb(0x34, 0x3c, 0x48),
        accent: Color32::from_rgb(0x2f, 0x7c, 0xf6),
        selection: Color32::from_rgb(0xb6, 0xd3, 0xfb),
        hover: Color32::from_rgb(0x9c, 0xc6, 0xff),
        field: Color32::from_rgb(0xff, 0xff, 0xff),
        select_bg: Color32::from_rgb(0xb6, 0xd3, 0xfb),
        list_bg: Color32::from_rgb(0xfb, 0xfc, 0xfd),
        list_row: Color32::from_rgb(0xe3, 0xe8, 0xef),
        warn: Color32::from_rgb(0x8a, 0x53, 0x00),
    };

    pub fn of(theme: Theme) -> Tokens {
        let __trace = stkcraft_trace::begin("ui::theme::of", || serde_json::json!({"theme":format!("{:?}",theme)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match theme {
            Theme::Dark => Tokens::DARK,
            Theme::Light => Tokens::LIGHT,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"tokens":format!("{:?}",value)})
        });
        __result
    }

    pub fn get() -> Tokens {
        let __trace = stkcraft_trace::begin("ui::theme::get", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Tokens::of(active()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"tokens":format!("{:?}",value)})
        });
        __result
    }
}

fn body() -> FontId {
    let __trace = stkcraft_trace::begin("ui::theme::body", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| FontId::new(13.0, FontFamily::Proportional))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"font":format!("{:?}",value)})
    });
    __result
}

fn small() -> FontId {
    let __trace = stkcraft_trace::begin("ui::theme::small", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| FontId::new(11.0, FontFamily::Proportional))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"font":format!("{:?}",value)})
    });
    __result
}

fn mono() -> FontId {
    let __trace = stkcraft_trace::begin("ui::theme::mono", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| FontId::new(12.0, FontFamily::Monospace))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"font":format!("{:?}",value)})
    });
    __result
}

fn heading() -> FontId {
    let __trace = stkcraft_trace::begin("ui::theme::heading", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| FontId::new(18.0, FontFamily::Proportional))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"font":format!("{:?}",value)})
    });
    __result
}

fn visuals(theme: Theme) -> Visuals {
    let __trace = stkcraft_trace::begin("ui::theme::visuals", || serde_json::json!({"theme":format!("{:?}",theme)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        v.error_fg_color = Color32::from_rgb(0xe0, 0x5a, 0x5a);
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
        v
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"visuals_created":true})
    });
    __result
}

/// Install both theme styles and apply the user preference (system by default).
pub fn install(ctx: &egui::Context) {
    let __trace = stkcraft_trace::begin("ui::theme::install", || serde_json::json!({"context":"provided"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let pref = std::env::var("STKCRAFT_THEME").ok().and_then(|value| ThemePref::parse(&value)).unwrap_or(ThemePref::System);
        set_theme_pref(pref);
        apply(ctx, pref);
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"theme":format!("{:?}",ACTIVE.with(Cell::get)),"preference":PREF.with(Cell::get).as_str()})
    });
    __result
}

/// Apply the preference, resolving System from the OS.
pub fn apply(ctx: &egui::Context, pref: ThemePref) {
    let __trace = stkcraft_trace::begin("ui::theme::apply", || serde_json::json!({"preference":pref.as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"theme":format!("{:?}",ACTIVE.with(Cell::get)),"preference":PREF.with(Cell::get).as_str()})
    });
    __result
}

/// Keep the active tokens in sync when the OS appearance changes under System.
pub fn refresh(ctx: &egui::Context) {
    let __trace = stkcraft_trace::begin("ui::theme::refresh", || serde_json::json!({"preference":PREF.with(Cell::get).as_str()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let pref = theme_pref();
        let system = ctx.system_theme();
        let stale = LAST_SYSTEM.with(|cell| cell.get()) != system;
        if pref == ThemePref::System && stale {
            apply(ctx, pref);
        } else {
            set_active(pref.resolve(system));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"theme":format!("{:?}",ACTIVE.with(Cell::get)),"preference":PREF.with(Cell::get).as_str()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_distinct_and_theme_preference_resolves() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::theme::palettes_are_distinct_and_theme_preference_resolves", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
