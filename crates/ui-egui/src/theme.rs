//! Product visual tokens and the egui style derived from them.

use egui::{Color32, CornerRadius, FontFamily, FontId, TextStyle, vec2};

#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub raised: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub border: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

pub const DARK: Tokens = Tokens {
    bg: Color32::from_rgb(10, 16, 24),
    panel: Color32::from_rgb(14, 22, 32),
    panel_alt: Color32::from_rgb(18, 28, 40),
    raised: Color32::from_rgb(24, 36, 50),
    text: Color32::from_rgb(222, 232, 240),
    muted: Color32::from_rgb(139, 158, 176),
    accent: Color32::from_rgb(45, 189, 200),
    accent_hover: Color32::from_rgb(82, 214, 224),
    border: Color32::from_rgb(38, 54, 70),
    success: Color32::from_rgb(92, 200, 132),
    warning: Color32::from_rgb(235, 178, 74),
    danger: Color32::from_rgb(232, 98, 92),
};

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = DARK.panel;
    visuals.window_fill = DARK.panel_alt;
    visuals.extreme_bg_color = DARK.bg;
    visuals.faint_bg_color = DARK.panel_alt;
    visuals.override_text_color = Some(DARK.text);
    visuals.selection.bg_fill = DARK.accent.gamma_multiply(0.35);
    visuals.selection.stroke = egui::Stroke::new(1.0, DARK.accent);
    visuals.hyperlink_color = DARK.accent;
    visuals.warn_fg_color = DARK.warning;
    visuals.error_fg_color = DARK.danger;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = egui::Stroke::new(1.0, DARK.border);
    visuals.widgets.noninteractive.bg_fill = DARK.panel;
    visuals.widgets.noninteractive.weak_bg_fill = DARK.panel;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, DARK.border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, DARK.muted);
    visuals.widgets.inactive.bg_fill = DARK.raised;
    visuals.widgets.inactive.weak_bg_fill = DARK.raised;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, DARK.border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, DARK.text);
    visuals.widgets.hovered.bg_fill = DARK.raised;
    visuals.widgets.hovered.weak_bg_fill = DARK.raised;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, DARK.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    visuals.widgets.active.bg_fill = DARK.accent.gamma_multiply(0.28);
    visuals.widgets.active.weak_bg_fill = DARK.accent.gamma_multiply(0.28);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, DARK.accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, DARK.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);
    visuals.widgets.open.bg_fill = DARK.raised;
    visuals.widgets.open.weak_bg_fill = DARK.raised;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, DARK.border);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, DARK.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);

    style.visuals = visuals;
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size = vec2(28.0, 24.0);
    style.spacing.indent = 16.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(10);
    style.text_styles.insert(TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
    ctx.set_theme(egui::Theme::Dark);
}
