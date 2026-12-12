//! Host-centered ICRF XY orthographic orbital view.

use crate::universe::{UniverseError, WorldSnapshot};
use crate::{Label, Line, Point, Scene};

pub fn build(world: &WorldSnapshot, host_id: &str, width: u32, height: u32, zoom: f64) -> Result<Scene, UniverseError> {
    let __trace = stkcraft_trace::begin(
        "render::orbit2d::build",
        || stkcraft_trace::json!({"host_redacted":true,"width":width,"height":height,"zoom":stkcraft_trace::number(zoom),"bodies":world.bodies.len(),"objects":world.objects.len(),"paths":world.paths.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if width == 0 || height == 0 || !zoom.is_finite() || !(0.05..=1000.0).contains(&zoom) {
            return Err(UniverseError::Invalid("invalid 2D orbital viewport".into()));
        }
        let host = world.body(host_id).ok_or_else(|| UniverseError::Invalid(format!("{host_id}: host state unavailable")))?;
        let origin = host.position;
        if ![origin.x, origin.y, origin.z].iter().all(|value| value.is_finite()) {
            return Err(UniverseError::Invalid("non-finite 2D origin".into()));
        }
        let mut extent = host.radii.x.max(1.0) * 2.0;
        for body in world.bodies.iter().filter(|body| body.parent == Some(host.id)) {
            let relative = body.position - origin;
            let radius = relative.x.hypot(relative.y);
            if radius.is_finite() {
                extent = extent.max(radius);
            }
        }
        for object in world.objects.iter().filter(|object| object.parent == host_id) {
            let relative = object.position - origin;
            let radius = relative.x.hypot(relative.y);
            if radius.is_finite() {
                extent = extent.max(radius);
            }
        }
        let paths = world.paths.iter().filter(|path| path.host_id.as_deref() == Some(host_id));
        let mut points_seen = 0usize;
        for path in paths.clone() {
            points_seen = points_seen.saturating_add(path.points.len());
            if points_seen > 262_144 {
                return Err(UniverseError::Invalid("2D trajectory point limit exceeded".into()));
            }
            for point in &path.points {
                let relative = *point - origin;
                let radius = relative.x.hypot(relative.y);
                if radius.is_finite() {
                    extent = extent.max(radius);
                }
            }
        }
        if !extent.is_finite() || extent <= 0.0 {
            return Err(UniverseError::Invalid("invalid 2D orbital extent".into()));
        }
        let scale = 0.42 * f64::from(width.min(height)) * zoom / extent;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(UniverseError::Invalid("invalid 2D orbital scale".into()));
        }
        let project = |point: stkcraft_math::Vec3| {
            let relative = point - origin;
            (f64::from(width) * 0.5 + relative.x * scale, f64::from(height) * 0.5 - relative.y * scale)
        };
        let inside =
            |p: (f64, f64)| p.0.is_finite() && p.1.is_finite() && p.0 >= 0.0 && p.0 <= f64::from(width) && p.1 >= 0.0 && p.1 <= f64::from(height);
        let mut scene = Scene::default();
        scene.notices.clone_from(&world.notices);
        for path in paths {
            for pair in path.points.windows(2) {
                if let [a, b] = pair
                    && let Some((a, b)) = clip(project(*a), project(*b), width, height)
                {
                    scene.lines.push(Line { points: vec![(a.0 as f32, a.1 as f32), (b.0 as f32, b.1 as f32)], color: path.color, width: path.width });
                }
            }
        }
        let mut mark = |position, name: &str, color| {
            let p = project(position);
            if inside(p) {
                scene.points.push(Point { x: p.0 as f32, y: p.1 as f32, radius: 4.0, color });
                scene.labels.push(Label { x: p.0 as f32 + 6.0, y: p.1 as f32 - 4.0, text: name.to_string(), color });
            }
        };
        mark(origin, host.name, host.color);
        for body in world.bodies.iter().filter(|body| body.parent == Some(host.id)) {
            mark(body.position, body.name, body.color);
        }
        for object in world.objects.iter().filter(|object| object.parent == host_id) {
            mark(object.position, &object.id, object.color);
        }
        scene.notes.push(format!("{} · ICRF XY · {:.3} km/pixel · markers not to scale", host.name, 1.0 / scale));
        if !world.paths.iter().any(|path| path.host_id.as_deref() == Some(host_id)) {
            scene.notes.push(format!("{host_id}: no orbit trajectories available"));
        }
        scene.notes.extend(
            world
                .notes
                .iter()
                .filter(|note| {
                    note.contains("SPK samples")
                        || note.contains("trajectory unavailable")
                        || note.contains("trajectories unavailable")
                        || note.contains("host GM")
                        || note.contains("PCK GM")
                        || note.contains("PCK verification")
                        || note.contains("two-body orbit")
                })
                .cloned(),
        );
        Ok(scene)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                stkcraft_trace::json!({"status":"ok","lines":v.lines.len(),"points":v.points.len(),"labels":v.labels.len(),"notices":v.notices.len()})
            }
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Liang–Barsky clipping bounds projected coordinates before conversion to f32.
fn clip(a: (f64, f64), b: (f64, f64), width: u32, height: u32) -> Option<((f64, f64), (f64, f64))> {
    let __trace = stkcraft_trace::begin("render::orbit2d::clip", || stkcraft_trace::json!({"first":a,"last":b,"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if ![a.0, a.1, b.0, b.1].iter().all(|n| n.is_finite()) {
            return None;
        }
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        if !dx.is_finite() || !dy.is_finite() {
            return None;
        }
        let mut lower: f64 = 0.0;
        let mut upper: f64 = 1.0;
        for (p, q) in [(-dx, a.0), (dx, f64::from(width) - a.0), (-dy, a.1), (dy, f64::from(height) - a.1)] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else {
                let ratio = q / p;
                if p < 0.0 {
                    lower = lower.max(ratio);
                } else {
                    upper = upper.min(ratio);
                }
                if lower > upper {
                    return None;
                }
            }
        }
        Some(((a.0 + lower * dx, a.1 + lower * dy), (a.0 + upper * dx, a.1 + upper * dy)))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"clipped":value})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::universe::{Path3d, StateQuality, WorldBody};
    use stkcraft_math::Vec3;

    #[test]
    fn element_gm_failure_is_not_misreported_as_an_spk_requirement() {
        let __trace = stkcraft_trace::begin("crates::render::src::orbit2d::element_gm_failure_is_not_misreported_as_an_spk_requirement", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = stkcraft_scenario::Scenario::sample();
            let mut world = WorldSnapshot::build_with_resolvers(
                &scenario,
                0.0,
                &crate::SceneOptions::new(),
                &|name, frame, t| scenario.object_state(name, frame, t),
                &|body, t| scenario.body_origin_icrf(body, t),
            )
            .unwrap();
            world.paths.clear();
            world.notes.push("Probe: interactive element state unavailable pending background PCK verification".into());
            let scene = build(&world, "earth", 800, 400, 1.0).unwrap();
            assert!(scene.notes.iter().any(|note| note.contains("PCK verification")));
            assert!(!scene.notes.iter().any(|note| note.contains("load covered SPK")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn projection_is_host_centered_equal_scale_and_does_not_join_gaps() {
        let __trace = stkcraft_trace::begin("crates::render::src::orbit2d::projection_is_host_centered_equal_scale_and_does_not_join_gaps", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = stkcraft_scenario::Scenario::sample();
            let mut world = WorldSnapshot::build_with_resolvers(
                &scenario,
                0.0,
                &crate::SceneOptions::new(),
                &|name, frame, t| scenario.object_state(name, frame, t),
                &|body, t| scenario.body_origin_icrf(body, t),
            )
            .unwrap();
            world.bodies.retain(|body| body.id == "sun");
            world.bodies.push(WorldBody {
                id: "saturn",
                name: "Saturn",
                parent: Some("sun"),
                position: Vec3::new(1.0e9, 2.0e9, 0.0),
                radii: Vec3::new(1.0, 1.0, 1.0),
                body_to_icrf: None,
                quality: StateQuality::Kernel,
                color: [200, 180, 130],
            });
            let host = world.body("saturn").unwrap().position;
            world.bodies.push(WorldBody {
                id: "titan",
                name: "Titan",
                parent: Some("saturn"),
                position: host + Vec3::new(100.0, 0.0, 0.0),
                radii: Vec3::new(1.0, 1.0, 1.0),
                body_to_icrf: None,
                quality: StateQuality::Kernel,
                color: [200, 200, 200],
            });
            world.objects.clear();
            world.paths = vec![
                Path3d {
                    points: vec![host, host + Vec3::new(100.0, 0.0, 0.0)],
                    color: [9, 50, 70],
                    width: 1.0,
                    host_id: Some("saturn".into()),
                    object_id: Some("titan".into()),
                },
                Path3d {
                    points: vec![host + Vec3::new(0.0, 50.0, 0.0), host + Vec3::new(0.0, 100.0, 0.0)],
                    color: [9, 50, 70],
                    width: 1.0,
                    host_id: Some("saturn".into()),
                    object_id: Some("titan".into()),
                },
                Path3d {
                    points: vec![Vec3::ZERO, Vec3::new(10.0, 10.0, 0.0)],
                    color: [99, 0, 0],
                    width: 1.0,
                    host_id: Some("earth".into()),
                    object_id: Some("other".into()),
                },
            ];
            let scene = build(&world, "saturn", 1000, 500, 1.0).unwrap();
            assert_eq!(scene.lines.len(), 2);
            let a = &scene.lines[0].points;
            let b = &scene.lines[1].points;
            assert!((a[1].0 - a[0].0 - 2.0 * (b[0].1 - b[1].1)).abs() < 1e-3);
            assert!(scene.labels.iter().any(|label| label.text == "Titan"));
            assert!(scene.notes.iter().any(|note| note.contains("ICRF XY")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
