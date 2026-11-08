//! Code-drawn ArtCraft-style line icons. No assets, icon fonts or external icon libraries:
//! every glyph is painted from egui shapes so it follows the albatross line-cut language and the
//! current theme colour.

use egui::{Color32, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    // Objects and celestial bodies
    Satellite,
    Facility,
    Target,
    Sensor,
    Planet,
    Moon,
    Galaxy,
    Sun,
    // Menu / document
    New,
    Open,
    Save,
    Undo,
    Redo,
    Settings,
    Help,
    Theme,
    // Tools and navigation
    Play,
    Pause,
    Time,
    ZoomIn,
    ZoomOut,
    View,
    Fullscreen,
    Export,
    Search,
    // Status
    Visible,
    Hidden,
    Selected,
    Warning,
    Success,
    // Generic
    Add,
    Brand,
}

pub const ALL: [Icon; 32] = [
    Icon::Satellite,
    Icon::Facility,
    Icon::Target,
    Icon::Sensor,
    Icon::Planet,
    Icon::Moon,
    Icon::Galaxy,
    Icon::Sun,
    Icon::New,
    Icon::Open,
    Icon::Save,
    Icon::Undo,
    Icon::Redo,
    Icon::Settings,
    Icon::Help,
    Icon::Theme,
    Icon::Play,
    Icon::Pause,
    Icon::Time,
    Icon::ZoomIn,
    Icon::ZoomOut,
    Icon::View,
    Icon::Fullscreen,
    Icon::Export,
    Icon::Search,
    Icon::Visible,
    Icon::Hidden,
    Icon::Selected,
    Icon::Warning,
    Icon::Success,
    Icon::Add,
    Icon::Brand,
];

fn arc_points(c: egui::Pos2, radius: f32, start: f32, end: f32, steps: u32) -> Vec<egui::Pos2> {
    let mut points = Vec::with_capacity(steps as usize + 1);
    for index in 0..=steps {
        let t = start + (end - start) * index as f32 / steps as f32;
        points.push(c + Vec2::new(t.cos(), t.sin()) * radius);
    }
    points
}

fn stroke_width(r: f32) -> f32 {
    (r * 0.14).max(1.0)
}

/// Paint one icon into a square rect.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new(stroke_width(r), color);
    let fill = color;
    match icon {
        Icon::Satellite => {
            painter.add(Shape::convex_polygon(
                vec![
                    c + Vec2::new(-r * 0.34, -r * 0.24),
                    c + Vec2::new(r * 0.34, -r * 0.24),
                    c + Vec2::new(r * 0.34, r * 0.24),
                    c + Vec2::new(-r * 0.34, r * 0.24),
                ],
                fill,
                Stroke::NONE,
            ));
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(-r * 0.62, 0.0), Vec2::new(r * 0.34, r * 0.5)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(r * 0.62, 0.0), Vec2::new(r * 0.34, r * 0.5)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Facility => {
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(0.0, r * 0.25), Vec2::new(r * 1.1, r * 0.8)), 2.0, fill);
            painter.add(Shape::convex_polygon(
                vec![c + Vec2::new(-r * 0.72, -r * 0.15), c + Vec2::new(0.0, -r * 0.72), c + Vec2::new(r * 0.72, -r * 0.15)],
                fill,
                Stroke::NONE,
            ));
            painter.rect_filled(
                Rect::from_center_size(c + Vec2::new(0.0, r * 0.45), Vec2::new(r * 0.2, r * 0.4)),
                1.0,
                Color32::from_rgb(10, 16, 24),
            );
        }
        Icon::Target => {
            painter.circle_stroke(c, r * 0.72, stroke);
            painter.circle_stroke(c, r * 0.28, stroke);
            painter.line_segment([c + Vec2::new(-r, 0.0), c + Vec2::new(-r * 0.35, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(r * 0.35, 0.0), c + Vec2::new(r, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -r), c + Vec2::new(0.0, -r * 0.35)], stroke);
            painter.line_segment([c + Vec2::new(0.0, r * 0.35), c + Vec2::new(0.0, r)], stroke);
        }
        Icon::Sensor => {
            painter.line_segment([c + Vec2::new(0.0, -r * 0.8), c + Vec2::new(0.0, r * 0.2)], stroke);
            painter.line_segment([c + Vec2::new(-r * 0.55, r * 0.2), c + Vec2::new(r * 0.55, r * 0.2)], stroke);
            painter.add(Shape::convex_polygon(
                vec![
                    c + Vec2::new(-r * 0.3, -r * 0.55),
                    c + Vec2::new(r * 0.3, -r * 0.55),
                    c + Vec2::new(r * 0.55, r * 0.15),
                    c + Vec2::new(-r * 0.55, r * 0.15),
                ],
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Icon::Planet => {
            painter.circle_stroke(c, r * 0.48, stroke);
            let mut ring = Vec::new();
            for index in 0..=48 {
                let angle = std::f32::consts::TAU * index as f32 / 48.0;
                ring.push(c + Vec2::new(angle.cos() * r * 0.95, angle.sin() * r * 0.3));
            }
            painter.add(Shape::line(ring, Stroke::new(stroke_width(r) * 0.8, color)));
        }
        Icon::Moon => {
            let outer = arc_points(c, r * 0.65, -2.2, 2.2, 24);
            let inner = arc_points(c + Vec2::new(-r * 0.28, 0.0), r * 0.55, 2.0, -2.0, 24);
            let mut points = outer;
            points.extend(inner.into_iter().rev());
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::Galaxy => {
            let mut points = Vec::new();
            for index in 0..54 {
                let t = index as f32;
                let angle = t * 0.32;
                let radius = r * (0.06 + t * 0.016);
                points.push(c + Vec2::new(angle.cos() * radius, angle.sin() * radius * 0.65));
            }
            painter.add(Shape::line(points, Stroke::new(stroke_width(r) * 0.8, color)));
            painter.circle_filled(c, stroke_width(r) * 0.9, color);
        }
        Icon::Sun => {
            painter.circle_stroke(c, r * 0.32, stroke);
            for index in 0..8 {
                let angle = std::f32::consts::TAU * index as f32 / 8.0;
                let direction = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment([c + direction * r * 0.52, c + direction * r * 0.84], stroke);
            }
        }
        Icon::New => {
            let page = Rect::from_center_size(c + Vec2::new(-r * 0.08, 0.0), Vec2::new(r * 0.9, r * 1.25));
            painter.rect_stroke(page, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([c + Vec2::new(r * 0.42, -r * 0.7), c + Vec2::new(r * 0.78, -r * 0.7)], stroke);
            painter.line_segment([c + Vec2::new(r * 0.6, -r * 0.88), c + Vec2::new(r * 0.6, -r * 0.52)], stroke);
        }
        Icon::Open => {
            let folder = Rect::from_center_size(c + Vec2::new(0.0, r * 0.1), Vec2::new(r * 1.35, r * 0.9));
            painter.rect_stroke(folder, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([c + Vec2::new(-r * 0.68, -r * 0.35), c + Vec2::new(-r * 0.22, -r * 0.35)], stroke);
            painter.line_segment([c + Vec2::new(-r * 0.22, -r * 0.35), c + Vec2::new(-r * 0.05, -r * 0.62)], stroke);
            painter.line_segment([c + Vec2::new(-r * 0.05, -r * 0.62), c + Vec2::new(r * 0.2, -r * 0.62)], stroke);
            painter.line_segment([c + Vec2::new(r * 0.2, -r * 0.62), c + Vec2::new(r * 0.32, -r * 0.35)], stroke);
        }
        Icon::Save => {
            let body = Rect::from_center_size(c, Vec2::new(r * 1.1, r * 1.3));
            painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(0.0, -r * 0.44), Vec2::new(r * 0.62, r * 0.36)), 1.0, color);
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(0.0, r * 0.28), Vec2::new(r * 0.62, r * 0.4)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Undo | Icon::Redo => {
            let mirrored = icon == Icon::Redo;
            let direction = if mirrored { -1.0 } else { 1.0 };
            let mut points = Vec::new();
            for index in 0..=20 {
                let angle = -0.9 + 2.6 * index as f32 / 20.0;
                points.push(c + Vec2::new(direction * angle.cos() * r * 0.72, angle.sin() * r * 0.72));
            }
            painter.add(Shape::line(points.clone(), stroke));
            if let Some(end) = points.last().copied() {
                painter.line_segment([end, end + Vec2::new(direction * r * 0.32, -r * 0.28)], stroke);
                painter.line_segment([end, end + Vec2::new(direction * r * 0.08, r * 0.4)], stroke);
            }
        }
        Icon::Settings => {
            painter.circle_stroke(c, r * 0.42, stroke);
            painter.circle_filled(c, r * 0.15, color);
            for index in 0..8 {
                let angle = std::f32::consts::TAU * index as f32 / 8.0;
                let direction = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment([c + direction * r * 0.55, c + direction * r * 0.88], stroke);
            }
        }
        Icon::Help => {
            painter.circle_stroke(c, r * 0.82, stroke);
            let mut curve = Vec::new();
            for index in 0..=14 {
                let angle = -2.4 + 2.6 * index as f32 / 14.0;
                curve.push(c + Vec2::new(angle.cos() * r * 0.34, angle.sin() * r * 0.34 - r * 0.12));
            }
            painter.add(Shape::line(curve, stroke));
            painter.circle_filled(c + Vec2::new(0.0, r * 0.42), stroke_width(r) * 0.9, color);
        }
        Icon::Theme => {
            painter.circle_stroke(c, r * 0.8, stroke);
            let mut half = Vec::new();
            for index in 0..=20 {
                let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * index as f32 / 20.0;
                half.push(c + Vec2::new(angle.cos() * r * 0.8, angle.sin() * r * 0.8));
            }
            painter.add(Shape::convex_polygon(half, color, Stroke::NONE));
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![c + Vec2::new(-r * 0.55, -r * 0.75), c + Vec2::new(-r * 0.55, r * 0.75), c + Vec2::new(r * 0.75, 0.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(-r * 0.4, 0.0), Vec2::new(r * 0.4, r * 1.5)), 1.0, color);
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(r * 0.4, 0.0), Vec2::new(r * 0.4, r * 1.5)), 1.0, color);
        }
        Icon::Time => {
            painter.circle_stroke(c, r * 0.82, stroke);
            painter.line_segment([c, c + Vec2::new(0.0, -r * 0.48)], stroke);
            painter.line_segment([c, c + Vec2::new(r * 0.42, r * 0.2)], stroke);
        }
        Icon::ZoomIn | Icon::ZoomOut | Icon::Search => {
            let lens = c + Vec2::new(-r * 0.16, -r * 0.16);
            painter.circle_stroke(lens, r * 0.55, stroke);
            painter.line_segment(
                [lens + Vec2::new(r * 0.42, r * 0.42), lens + Vec2::new(r * 0.95, r * 0.95)],
                Stroke::new(stroke_width(r) * 1.4, color),
            );
            if icon == Icon::ZoomIn {
                painter.line_segment([lens + Vec2::new(-r * 0.28, 0.0), lens + Vec2::new(r * 0.28, 0.0)], stroke);
            }
            if matches!(icon, Icon::ZoomIn | Icon::ZoomOut) {
                painter.line_segment([lens + Vec2::new(0.0, -r * 0.28), lens + Vec2::new(0.0, r * 0.28)], stroke);
            }
        }
        Icon::View => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::new(r * 1.5, r * 1.1)), 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([c + Vec2::new(-r * 0.75, 0.0), c + Vec2::new(r * 0.75, 0.0)], Stroke::new(1.0, color.gamma_multiply(0.4)));
            painter.line_segment([c + Vec2::new(0.0, -r * 0.55), c + Vec2::new(0.0, r * 0.55)], Stroke::new(1.0, color.gamma_multiply(0.4)));
            painter.circle_filled(c, stroke_width(r), color);
        }
        Icon::Fullscreen => {
            let d = r * 0.75;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = c + Vec2::new(sx * d, sy * d);
                painter.line_segment([corner, corner - Vec2::new(sx * r * 0.32, 0.0)], stroke);
                painter.line_segment([corner, corner - Vec2::new(0.0, sy * r * 0.32)], stroke);
            }
        }
        Icon::Export => {
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(0.0, r * 0.25), Vec2::new(r * 1.2, r * 0.8)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([c + Vec2::new(0.0, r * 0.55), c + Vec2::new(0.0, -r * 0.55)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -r * 0.55), c + Vec2::new(-r * 0.3, -r * 0.22)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -r * 0.55), c + Vec2::new(r * 0.3, -r * 0.22)], stroke);
        }
        Icon::Visible | Icon::Hidden => {
            let mut points = Vec::new();
            for index in 0..=16 {
                let angle = std::f32::consts::TAU * index as f32 / 16.0;
                points.push(c + Vec2::new(angle.cos() * r * 0.9, angle.sin() * r * 0.45));
            }
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_filled(c, r * 0.25, color);
            if icon == Icon::Hidden {
                painter.line_segment(
                    [c + Vec2::new(-r, -r * 0.8), c + Vec2::new(r, r * 0.8)],
                    Stroke::new(stroke_width(r) * 1.2, Color32::from_rgb(220, 110, 110)),
                );
            }
        }
        Icon::Selected => {
            painter.circle_stroke(c, r * 0.7, Stroke::new(stroke_width(r) * 0.7, color.gamma_multiply(0.6)));
            for index in 0..8 {
                let angle = std::f32::consts::TAU * index as f32 / 8.0;
                let direction = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment([c + direction * r * 0.65, c + direction * r * 0.92], Stroke::new(stroke_width(r) * 0.8, color));
            }
            painter.circle_filled(c, stroke_width(r), color);
        }
        Icon::Warning => {
            painter.add(Shape::convex_polygon(
                vec![c + Vec2::new(0.0, -r * 0.82), c + Vec2::new(r * 0.82, r * 0.7), c + Vec2::new(-r * 0.82, r * 0.7)],
                Color32::TRANSPARENT,
                stroke,
            ));
            painter.line_segment([c + Vec2::new(0.0, -r * 0.32), c + Vec2::new(0.0, r * 0.2)], stroke);
            painter.circle_filled(c + Vec2::new(0.0, r * 0.44), stroke_width(r) * 0.85, color);
        }
        Icon::Success => {
            painter.circle_stroke(c, r * 0.82, stroke);
            painter.add(Shape::line(
                vec![c + Vec2::new(-r * 0.42, r * 0.02), c + Vec2::new(-r * 0.08, r * 0.36), c + Vec2::new(r * 0.46, -r * 0.32)],
                Stroke::new(stroke_width(r) * 1.2, color),
            ));
        }
        Icon::Add => {
            painter.line_segment([c + Vec2::new(-r * 0.8, 0.0), c + Vec2::new(r * 0.8, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -r * 0.8), c + Vec2::new(0.0, r * 0.8)], stroke);
        }
        Icon::Brand => {
            painter.circle_stroke(c, r * 0.55, Stroke::new((r * 0.12).max(1.4), color));
            painter.circle_filled(c + Vec2::new(r * 0.55, -r * 0.2), r * 0.18, Color32::from_rgb(255, 210, 120));
            let mut orbit = Vec::new();
            for index in 0..=48 {
                let angle = std::f32::consts::TAU * index as f32 / 48.0;
                orbit.push(c + Vec2::new(angle.cos() * r * 1.05, angle.sin() * r * 0.42));
            }
            painter.add(Shape::line(orbit, Stroke::new((r * 0.08).max(1.0), color)));
        }
    }
}

/// Clickable icon button with tooltip.
pub fn button(ui: &mut Ui, icon: Icon, size: f32, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let color = if response.hovered() { Color32::from_rgb(220, 235, 250) } else { Color32::from_rgb(150, 175, 200) };
    paint(ui.painter(), rect, icon, color);
    response.on_hover_text(tooltip)
}

/// Non-interactive icon.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui.painter(), rect, icon, color);
    response
}

pub fn kind_icon(kind: stkcraft_scenario::ObjectKind) -> Icon {
    match kind {
        stkcraft_scenario::ObjectKind::Satellite => Icon::Satellite,
        stkcraft_scenario::ObjectKind::Facility => Icon::Facility,
        stkcraft_scenario::ObjectKind::Target => Icon::Target,
        stkcraft_scenario::ObjectKind::Sensor => Icon::Sensor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_icons_paint_at_requested_size() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for icon in ALL {
                    let response = show(ui, icon, 20.0, Color32::WHITE);
                    assert_eq!(response.rect.width(), 20.0);
                    assert_eq!(response.rect.height(), 20.0);
                }
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn icon_set_covers_objects_menus_tools_and_status() {
        assert_eq!(ALL.len(), 32);
        for icon in [
            Icon::Satellite,
            Icon::Facility,
            Icon::Target,
            Icon::Sensor,
            Icon::Planet,
            Icon::Moon,
            Icon::Galaxy,
            Icon::Sun,
            Icon::New,
            Icon::Open,
            Icon::Save,
            Icon::Undo,
            Icon::Redo,
            Icon::Settings,
            Icon::Help,
            Icon::Theme,
            Icon::Play,
            Icon::Pause,
            Icon::Time,
            Icon::ZoomIn,
            Icon::ZoomOut,
            Icon::View,
            Icon::Fullscreen,
            Icon::Export,
            Icon::Search,
            Icon::Visible,
            Icon::Hidden,
            Icon::Selected,
            Icon::Warning,
            Icon::Success,
        ] {
            assert!(ALL.contains(&icon));
        }
        assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Satellite), Icon::Satellite);
        assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Sensor), Icon::Sensor);
    }
}
