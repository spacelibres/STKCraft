//! Heliocentric overview. Distances retain linear km scaling; dots are visibility markers.
use super::*;

const EXTENT_KM: f64 = 34.0 * AU_KM;
// Rounded sidereal periods (days), used only to choose the preview track sampling window.
// Source: JPL Solar System Dynamics, https://ssd.jpl.nasa.gov/planets/phys_par.html.
pub(super) const PERIODS: &[(&str, f64)] = &[
    ("mercury", 87.969),
    ("venus", 224.701),
    ("earth", 365.256),
    ("mars", 686.980),
    ("jupiter", 4332.589),
    ("saturn", 10759.22),
    ("uranus", 30685.4),
    ("neptune", 60189.0),
];

fn scale(width: u32, height: u32) -> f64 {
    f64::from(width.min(height)) * 0.44 / EXTENT_KM
}

/// The same projection used for drawing and picking, including SPK position overrides.
#[allow(clippy::too_many_arguments)]
pub fn solar_system_body_screen_position(
    id: &str,
    scenario: &Scenario,
    minutes: f64,
    camera: Camera,
    options: &SceneOptions,
    width: u32,
    height: u32,
) -> Option<(f32, f32)> {
    let position = body_heliocentric_position_with_options(id, time_at(scenario, minutes), options)?;
    let (x, y, _) = project(position, camera, width, height, scale(width, height));
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Whole solar system at the scenario time. Tracks are analytic previews even with an SPK
/// position override: a single kernel state does not describe the full orbit.
pub fn build_solar_system(scenario: &Scenario, minutes: f64, camera: Camera, options: &SceneOptions, width: u32, height: u32) -> Scene {
    let mut scene = Scene::default();
    // Edge-arrow labels need a minimum canvas; smaller panels must not reach their clamps.
    if width < 200 || height < 64 {
        return scene;
    }
    let tai = time_at(scenario, minutes);
    let scale = scale(width, height);
    add_stars(&mut scene, camera, width, height);
    for &(id, period) in PERIODS {
        let Some(spec) = BodyCatalog::get(id) else { continue };
        let mut points = Vec::with_capacity(181);
        for index in 0..180 {
            let sample = TaiSeconds(tai.0 + period * 86_400.0 * f64::from(index) / 180.0);
            if let Some(position) = body_heliocentric_position_icrf(id, sample) {
                let (x, y, _) = project(position, camera, width, height, scale);
                if x.is_finite() && y.is_finite() {
                    points.push((x, y));
                }
            }
        }
        if points.len() == 180 {
            if let Some(first) = points.first().copied() {
                points.push(first);
            }
            scene.lines.push(Line {
                points,
                color: body_style(spec.id).map(|style| style.color.map(|channel| (f32::from(channel) * 0.45) as u8)).unwrap_or([80, 80, 80]),
                width: 1.0,
            });
        }
    }
    for spec in std::iter::once(BodyCatalog::get("sun")).flatten().chain(BodyCatalog::planets()).chain(BodyCatalog::dwarf_planets()) {
        let Some(position) = body_heliocentric_position_with_options(spec.id, tai, options) else {
            scene.notes.push(format!("{}: ephemeris unavailable", spec.name));
            continue;
        };
        add_body_marker(
            &mut scene,
            spec.name,
            position,
            spec.radius_km,
            body_style(spec.id).map(|style| style.color).unwrap_or([160, 160, 160]),
            camera,
            width,
            height,
            scale,
            false,
        );
        // Overview labels stay compact; the scale bar carries units. Picking uses the actual
        // body position, never the displaced label or an offscreen arrow.
        if let Some(label) = scene.labels.last_mut() {
            label.text = if spec.orbit.is_some() { format!("{} (approx)", spec.name) } else { spec.name.to_string() };
        }
        if spec.id == "sun" {
            if let Some(point) = scene.points.last_mut() {
                point.radius = 6.0;
            }
        }
    }
    scene.notes.push("True distance scale · body markers enlarged · orbit tracks: analytic preview".to_string());
    let mut scene = finish_astronomy_scene(scene, options, camera, width, height, scale);
    for label in &scene.labels {
        let Some(spec) = BodyCatalog::by_name(&label.text) else { continue };
        let Some((x, y)) = solar_system_body_screen_position(spec.id, scenario, minutes, camera, options, width, height) else { continue };
        if x < 0.0 || y < 0.0 || x > width as f32 || y > height as f32 {
            continue;
        }
        if (label.x - x).hypot(label.y - y) > 18.0 {
            scene.lines.push(Line { points: vec![(x, y), (label.x, label.y - 8.0)], color: label.color.map(|channel| channel / 2), width: 0.7 });
        }
    }
    scene
}
