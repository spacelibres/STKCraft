//! Code-drawn icons (no assets, no font glyphs). Every icon is painted from primitives.

use egui::{Color32, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Satellite,
    Facility,
    Target,
    Sensor,
    Eye,
    EyeOff,
    Add,
    Play,
    Pause,
    Settings,
    Brand,
}

/// Paint one icon into a square rect.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let stroke = Stroke::new((r * 0.16).max(1.0), color);
    match icon {
        Icon::Satellite => {
            painter.add(Shape::convex_polygon(
                vec![
                    c + Vec2::new(-r * 0.35, -r * 0.25),
                    c + Vec2::new(r * 0.35, -r * 0.25),
                    c + Vec2::new(r * 0.35, r * 0.25),
                    c + Vec2::new(-r * 0.35, r * 0.25),
                ],
                color,
                Stroke::NONE,
            ));
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(-r * 0.62, 0.0), Vec2::new(r * 0.35, r * 0.5)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(c + Vec2::new(r * 0.62, 0.0), Vec2::new(r * 0.35, r * 0.5)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([c + Vec2::new(-r * 0.45, 0.0), c + Vec2::new(r * 0.45, 0.0)], Stroke::new(1.0, Color32::TRANSPARENT));
        }
        Icon::Facility => {
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(0.0, r * 0.25), Vec2::new(r * 1.15, r * 0.8)), 2.0, color);
            painter.add(Shape::convex_polygon(
                vec![c + Vec2::new(-r * 0.75, -r * 0.15), c + Vec2::new(0.0, -r * 0.75), c + Vec2::new(r * 0.75, -r * 0.15)],
                color,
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
        Icon::Eye | Icon::EyeOff => {
            let mut points = Vec::new();
            for i in 0..=16 {
                let t = std::f32::consts::TAU * i as f32 / 16.0;
                points.push(c + Vec2::new(t.cos() * r * 0.9, t.sin() * r * 0.45));
            }
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_filled(c, r * 0.25, color);
            if icon == Icon::EyeOff {
                painter.line_segment(
                    [c + Vec2::new(-r, -r * 0.8), c + Vec2::new(r, r * 0.8)],
                    Stroke::new(stroke.width.max(1.2), Color32::from_rgb(220, 110, 110)),
                );
            }
        }
        Icon::Add => {
            painter.line_segment([c + Vec2::new(-r * 0.8, 0.0), c + Vec2::new(r * 0.8, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -r * 0.8), c + Vec2::new(0.0, r * 0.8)], stroke);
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
        Icon::Settings => {
            painter.circle_stroke(c, r * 0.45, stroke);
            painter.circle_filled(c, r * 0.16, color);
            for i in 0..8 {
                let angle = std::f32::consts::TAU * i as f32 / 8.0;
                let inner = c + Vec2::new(angle.cos(), angle.sin()) * r * 0.55;
                let outer = c + Vec2::new(angle.cos(), angle.sin()) * r * 0.9;
                painter.line_segment([inner, outer], stroke);
            }
        }
        Icon::Brand => {
            painter.circle_stroke(c, r * 0.55, Stroke::new((r * 0.12).max(1.4), color));
            painter.circle_filled(c + Vec2::new(r * 0.55, -r * 0.2), r * 0.18, Color32::from_rgb(255, 210, 120));
            let mut orbit = Vec::new();
            for i in 0..=48 {
                let angle = std::f32::consts::TAU * i as f32 / 48.0;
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

/// Convenience for drawing a brand mark into a given rect.
pub fn brand(painter: &egui::Painter, rect: Rect, color: Color32) {
    paint(painter, rect, Icon::Brand, color);
}
