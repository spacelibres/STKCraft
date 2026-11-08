//! Hierarchical exploration; schematic decoration is separate from catalog states.
use super::*;
use crate::universe_catalog::{DataStatus, UniverseCatalog, UniverseKind, UniverseNode};

// Budgets prevent imported scenario sizes from multiplying particle/path/raster work.
const MAX_NODES: usize = 4352;
const BELT_PARTICLES: u32 = 720;
const GALAXY_PARTICLES: u32 = 1800;

fn category(focus: &str) -> Option<UniverseKind> {
    match focus {
        "spacecraft" => Some(UniverseKind::Spacecraft),
        "artificial-satellites" => Some(UniverseKind::ArtificialSatellite),
        "comets" => Some(UniverseKind::Comet),
        _ => None,
    }
}

/// Scope membership includes unavailable objects, so navigation never loses a catalog entry.
/// Drawing and picking require a usable state separately.
pub fn universe_visible_nodes<'a>(catalog: &'a UniverseCatalog, focus: &str) -> Vec<&'a UniverseNode> {
    let kind = category(focus);
    let node = catalog.get(focus);
    if node.is_none() && kind.is_none() {
        return Vec::new();
    }
    catalog
        .nodes()
        .iter()
        .filter(|n| {
            if let Some(kind) = kind {
                if kind == UniverseKind::ArtificialSatellite {
                    return n.kind == kind || n.id == "earth";
                }
                return n.kind == kind || n.id == "sun" || (n.kind == UniverseKind::Planet && n.host.as_deref() == Some("sun"));
            }
            match focus {
                "milky-way" => n.kind == UniverseKind::StarSystem,
                "solar-system" | "sun" => {
                    n.id == "sun"
                        || (n.parent.as_deref() == Some("sun")
                            && matches!(n.kind, UniverseKind::Planet | UniverseKind::DwarfPlanet | UniverseKind::Belt))
                }
                "kuiper-belt" => n.id == "sun" || n.id == "kuiper-belt" || n.id == "pluto" || n.id == "neptune",
                _ => {
                    n.id == focus
                        || n.parent.as_deref() == Some(focus)
                        || (node.is_some_and(|v| v.kind == UniverseKind::StarSystem)
                            && n.parent.as_deref().and_then(|p| catalog.get(p)).is_some_and(|p| p.parent.as_deref() == Some(focus)))
                }
            }
        })
        .take(MAX_NODES)
        .collect()
}

fn origin(focus: &str) -> &str {
    // TLE mission states are geocentric. Including outer planets in this scope's
    // fit would compress every mission satellite into the same sub-pixel location.
    if focus == "artificial-satellites" {
        "earth"
    } else if category(focus).is_some() || matches!(focus, "solar-system" | "kuiper-belt") {
        "sun"
    } else {
        focus
    }
}

fn position(catalog: &UniverseCatalog, focus: &str, node: &UniverseNode) -> Option<Vec3> {
    if node.status == DataStatus::Unavailable || node.kind == UniverseKind::Belt {
        return None;
    }
    catalog.position_relative_to(&node.id, origin(focus)).filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
}

fn extent(catalog: &UniverseCatalog, focus: &str, nodes: &[&UniverseNode]) -> f64 {
    if focus == "milky-way" {
        return 5.0e17;
    }
    if matches!(focus, "solar-system" | "sun" | "kuiper-belt") {
        return 55.0 * AU_KM;
    }
    // Virtual categories still have a physical origin: without any available
    // satellites, fit that host instead of treating its globe as a 1 km scene.
    let radius = catalog.get(origin(focus)).map_or(0.0, |n| n.radius_km);
    let mut extent = if radius.is_finite() { (radius * 4.0).max(1.0) } else { 1.0 };
    for node in nodes {
        if let Some(p) = position(catalog, focus, node) {
            // hypot avoids overflow for finite but extreme imported coordinates.
            let distance = p.x.hypot(p.y).hypot(p.z);
            if distance.is_finite() {
                extent = extent.max(distance);
            }
        }
    }
    (extent * 1.2).min(1.0e100)
}

struct Projection {
    camera: Camera,
    width: u32,
    height: u32,
    scale: f64,
}
impl Projection {
    fn new(catalog: &UniverseCatalog, focus: &str, nodes: &[&UniverseNode], camera: Camera, width: u32, height: u32) -> Option<Self> {
        if width < 64
            || height < 64
            || ![camera.yaw, camera.pitch, camera.zoom, camera.pan_x, camera.pan_y].iter().all(|v| v.is_finite())
            || camera.zoom <= 0.0
        {
            return None;
        }
        let camera = Camera {
            zoom: camera.zoom.clamp(0.001, 1.0e6),
            pan_x: camera.pan_x.clamp(-1.0e7, 1.0e7),
            pan_y: camera.pan_y.clamp(-1.0e7, 1.0e7),
            ..camera
        };
        Some(Self { camera, width, height, scale: f64::from(width.min(height)) * 0.42 / extent(catalog, focus, nodes) })
    }
    fn point(&self, p: Vec3) -> Option<(f32, f32)> {
        let (x, y, _) = project(p, self.camera, self.width, self.height, self.scale);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }
}

/// Picking uses the exact same local origin, deterministic fit and projection as drawing.
pub fn universe_screen_position(catalog: &UniverseCatalog, focus: &str, id: &str, camera: Camera, width: u32, height: u32) -> Option<(f32, f32)> {
    let nodes = universe_visible_nodes(catalog, focus);
    let node = nodes.iter().find(|n| n.id == id)?;
    let projection = Projection::new(catalog, focus, &nodes, camera, width, height)?;
    projection.point(position(catalog, focus, node)?)
}

/// Project one scope in a single bounded pass. Reuse this for hit-testing instead
/// of rebuilding scope membership and fitting the camera once for every object.
pub fn universe_projected_nodes<'a>(
    catalog: &'a UniverseCatalog,
    focus: &str,
    camera: Camera,
    width: u32,
    height: u32,
) -> Vec<(&'a UniverseNode, (f32, f32))> {
    let nodes = universe_visible_nodes(catalog, focus);
    let Some(projection) = Projection::new(catalog, focus, &nodes, camera, width, height) else { return Vec::new() };
    nodes.into_iter().filter_map(|node| projection.point(position(catalog, focus, node)?).map(|point| (node, point))).collect()
}

fn belt_position(index: u32) -> Vec3 {
    // Deterministic area-uniform annulus; decorative particles have no object identities.
    let t = f64::from(index) * 2.399_963_229_728_653;
    let fraction = f64::from((index * 137 + 59) % BELT_PARTICLES) / f64::from(BELT_PARTICLES);
    let radius = (30.0_f64.powi(2) + fraction * (50.0_f64.powi(2) - 30.0_f64.powi(2))).sqrt() * AU_KM;
    Vec3::new(radius * t.cos(), radius * t.sin(), 0.0)
}

fn decoration(scene: &mut Scene, focus: &str, projection: &Projection) {
    if matches!(focus, "solar-system" | "sun" | "kuiper-belt") {
        for index in 0..BELT_PARTICLES {
            if let Some((x, y)) = projection.point(belt_position(index)) {
                scene.stars.push(Point { x, y, radius: 0.7, color: [99, 131, 147] });
            }
        }
    }
    if focus == "milky-way" {
        for index in 0..GALAXY_PARTICLES {
            let f = f64::from(index / 4) / f64::from(GALAXY_PARTICLES / 4);
            let angle = f64::from(index % 4) * std::f64::consts::FRAC_PI_2 + f * 8.0;
            let jitter = (f64::from(index) * 1.618).sin() * 0.14;
            let radius = f.sqrt() * 4.3e17;
            let p = Vec3::new(radius * (angle + jitter).cos(), radius * (angle + jitter).sin(), jitter * radius * 0.12);
            if let Some((x, y)) = projection.point(p) {
                scene.stars.push(Point { x, y, radius: 0.8 + (1.0 - f) as f32, color: [119, 143, 183] });
            }
        }
    }
}

fn symbol(scene: &mut Scene, node: &UniverseNode, x: f32, y: f32, sun: Option<(f32, f32)>) {
    if matches!(node.kind, UniverseKind::Spacecraft | UniverseKind::ArtificialSatellite) {
        for points in [
            vec![(x - 4.0, y), (x, y - 4.0), (x + 4.0, y), (x, y + 4.0), (x - 4.0, y)],
            vec![(x - 12.0, y - 3.0), (x - 5.0, y - 3.0), (x - 5.0, y + 3.0), (x - 12.0, y + 3.0), (x - 12.0, y - 3.0)],
            vec![(x + 5.0, y - 3.0), (x + 12.0, y - 3.0), (x + 12.0, y + 3.0), (x + 5.0, y + 3.0), (x + 5.0, y - 3.0)],
        ] {
            scene.lines.push(Line { points, color: node.color, width: 1.2 });
        }
    }
    if node.kind == UniverseKind::Comet {
        if let Some((sx, sy)) = sun {
            let length = (x - sx).hypot(y - sy);
            if length > 0.01 {
                let (dx, dy) = ((x - sx) / length, (y - sy) / length);
                for spread in [-0.12, 0.0, 0.12] {
                    scene.lines.push(Line {
                        points: vec![(x, y), (x + 32.0 * (dx - spread * dy), y + 32.0 * (dy + spread * dx))],
                        color: node.color.map(|v| v / 2),
                        width: 1.0,
                    });
                }
            }
        }
    }
}

/// Linear physical distances within a scope; minimum-size markers are explicitly enlarged.
pub fn build_universe_scene(catalog: &UniverseCatalog, focus: &str, camera: Camera, width: u32, height: u32) -> Scene {
    let mut scene = Scene::default();
    let nodes = universe_visible_nodes(catalog, focus);
    let Some(projection) = Projection::new(catalog, focus, &nodes, camera, width, height) else { return scene };
    let summary = match focus {
        "milky-way" => "Illustrative Milky Way spiral and system locations · representative systems only, not astrometry",
        "solar-system" | "sun" | "kuiper-belt" => {
            "Linear km distances · enlarged markers · catalog analytic/approximate or SPK states (accuracy unverified) · 30–50 AU belt particles illustrative, not named objects"
        }
        "spacecraft" | "comets" => {
            "Linear heliocentric km · Horizons samples Jan 1–8 2026 TDB or supplied SPK states; unavailable objects omitted · symbols enlarged, comet tails illustrative"
        }
        "artificial-satellites" => "Linear geocentric km · Earth-centered scenario satellites · enlarged symbols · no unavailable states drawn",
        _ => {
            "Linear relative km · physical globe sizes, enlarged visibility markers · catalog states/illustrative exoplanet phases; accuracy unverified · unavailable states omitted"
        }
    };
    scene.notes.push(summary.into());
    decoration(&mut scene, focus, &projection);
    let sun = catalog.get("sun").and_then(|n| position(catalog, focus, n)).and_then(|p| projection.point(p));
    for node in &nodes {
        let Some(p) = position(catalog, focus, node) else { continue };
        let Some((x, y)) = projection.point(p) else { continue };
        let physical_radius = (node.radius_km.max(0.0) * projection.scale * f64::from(projection.camera.zoom)).min(1.0e7) as f32;
        let radius = if physical_radius.is_finite() { physical_radius.max(3.5) } else { 3.5 };
        let mut textured = false;
        // Fixed raster budget caps texture decoding even for very large scenario catalogs.
        if physical_radius >= 2.0 && scene.images.len() < 24 {
            if let Some(mut image) = build_textured_globe_at(&node.id, projection.camera, width, height, projection.scale, 0.0) {
                image.x = x - physical_radius;
                image.y = y - physical_radius;
                image.width = physical_radius * 2.0;
                image.height = physical_radius * 2.0;
                scene.images.push(image);
                textured = true;
            }
        }
        // Images are painted before foreground points by the UI. Put their solid
        // underlay in the disk layer so a visibility marker cannot hide the texture.
        if textured {
            scene.disks.push(Disk { x, y, radius: physical_radius, color: node.color });
        } else {
            scene.points.push(Point { x, y, radius, color: node.color });
        }
        symbol(&mut scene, node, x, y, sun);
        // Limit the quadratic collision pass independently of drawable mission markers.
        if scene.labels.len() < 128 {
            scene.labels.push(Label { x: x + radius.min(40.0) + 7.0, y: y - 8.0, text: node.name.chars().take(80).collect(), color: node.color });
        }
    }
    let unavailable = nodes.iter().filter(|n| n.status == DataStatus::Unavailable).count();
    if unavailable > 0 {
        scene.notes.push(format!("{unavailable} catalog objects have no available state at this time; see hierarchy and sources."));
    }
    layout_labels(&mut scene, width, height, catalog.get(focus).map(|n| n.name.as_str()));
    scene
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn batch_projection_handles_large_mission_catalogs_consistently() {
        let mut scenario = Scenario::sample();
        let prototype = scenario.satellites.first().unwrap().clone();
        scenario.satellites = (0..1024)
            .map(|index| {
                let mut satellite = prototype.clone();
                satellite.name = format!("SAT-{index}");
                satellite
            })
            .collect();
        let catalog = UniverseCatalog::build(Some(&scenario), scenario.epoch, &HashMap::new());
        let projected = universe_projected_nodes(&catalog, "earth", Camera::default(), 1000, 700);
        assert_eq!(projected.iter().filter(|(node, _)| node.kind == UniverseKind::ArtificialSatellite).count(), 1024);
        for id in ["mission:SAT-0", "mission:SAT-512", "mission:SAT-1023"] {
            let (_, point) = projected.iter().find(|(node, _)| node.id == id).unwrap();
            assert_eq!(Some(*point), universe_screen_position(&catalog, "earth", id, Camera::default(), 1000, 700));
        }
    }
    #[test]
    fn mission_satellite_scope_frames_earth_instead_of_the_outer_planets() {
        let scenario = Scenario::sample();
        let catalog = UniverseCatalog::build(Some(&scenario), scenario.epoch, &HashMap::new());
        let nodes = universe_visible_nodes(&catalog, "artificial-satellites");
        assert!(nodes.iter().all(|node| node.kind == UniverseKind::ArtificialSatellite || node.id == "earth"));
        assert_eq!(universe_screen_position(&catalog, "artificial-satellites", "earth", Camera::default(), 1000, 700), Some((500.0, 350.0)));
        let scene = build_universe_scene(&catalog, "artificial-satellites", Camera::default(), 1000, 700);
        assert!(!scene.images.is_empty(), "Earth and its satellites need a useful local scale");
    }
    #[test]
    fn empty_mission_scope_still_fits_its_physical_host() {
        let mut unsupported = Scenario::sample();
        unsupported.central_body = stkcraft_scenario::CentralBody::Sun;
        for scenario in [None, Some(&unsupported)] {
            let epoch = Scenario::sample().epoch;
            let catalog = UniverseCatalog::build(scenario, epoch, &HashMap::new());
            let scene = build_universe_scene(&catalog, "artificial-satellites", Camera::default(), 800, 600);
            assert!(!scene.images.is_empty());
            assert!(scene.images.iter().all(|image| image.width <= 600.0 && image.height <= 600.0));
            assert!(scene.disks.iter().all(|disk| disk.radius <= 300.0));
        }
    }
    fn catalog() -> UniverseCatalog {
        UniverseCatalog::build(None, TaiSeconds(0.0), &HashMap::new())
    }
    #[test]
    fn hierarchy_scopes_contain_all_planets_and_moons() {
        let c = catalog();
        let solar = universe_visible_nodes(&c, "solar-system");
        for p in BodyCatalog::planets() {
            assert!(solar.iter().any(|n| n.id == p.id), "{}", p.id);
            let scope = universe_visible_nodes(&c, p.id);
            assert!(scope.iter().any(|n| n.id == p.id));
            for moon in c.children(p.id) {
                assert!(scope.iter().any(|n| n.id == moon.id));
            }
        }
        assert!(universe_visible_nodes(&c, "trappist-1-system").iter().any(|n| n.id == "trappist-1-e"));
    }
    #[test]
    fn planets_fit_and_drawing_shares_picking_with_camera() {
        let c = catalog();
        for camera in [Camera::default(), Camera { yaw: -1.3, pitch: 0.7, pan_x: 12.0, pan_y: -9.0, ..Camera::default() }] {
            let scene = build_universe_scene(&c, "solar-system", camera, 900, 700);
            for p in BodyCatalog::planets() {
                let (x, y) = universe_screen_position(&c, "solar-system", p.id, camera, 900, 700).unwrap();
                assert!((0.0..900.0).contains(&x) && (0.0..700.0).contains(&y));
                assert!(scene.points.iter().any(|p| p.x == x && p.y == y) || scene.disks.iter().any(|disk| disk.x == x && disk.y == y));
            }
        }
    }
    #[test]
    fn unavailable_states_have_no_origin_marker_or_pick() {
        let c = catalog();
        for node in c.nodes().iter().filter(|n| n.status == DataStatus::Unavailable) {
            let focus = node.parent.as_deref().unwrap_or("sun");
            assert!(universe_screen_position(&c, focus, &node.id, Camera::default(), 800, 600).is_none());
            let scene = build_universe_scene(&c, focus, Camera::default(), 800, 600);
            assert!(!scene.labels.iter().any(|l| l.text == node.name));
        }
    }
    #[test]
    fn close_body_zoom_increases_drawable_globe() {
        let c = catalog();
        for id in ["earth", "phobos", "io"] {
            let base = build_universe_scene(&c, id, Camera::default(), 800, 600);
            let zoom = build_universe_scene(&c, id, Camera { zoom: 8.0, ..Camera::default() }, 800, 600);
            assert!(!base.images.is_empty());
            assert!(zoom.images.first().unwrap().width > base.images.first().unwrap().width * 7.9);
        }
    }
    #[test]
    fn textured_globes_are_not_covered_by_foreground_markers() {
        let c = catalog();
        let scene = build_universe_scene(&c, "io", Camera::default(), 800, 600);
        let image = scene.images.first().unwrap();
        let (x, y) = (image.x + image.width * 0.5, image.y + image.height * 0.5);
        assert!(!scene.points.iter().any(|p| (p.x - x).hypot(p.y - y) < 1.0 && p.radius > image.width * 0.4));
        assert!(scene.disks.iter().any(|p| p.x == x && p.y == y));
    }
    #[test]
    fn belt_is_bounded_annulus_and_is_not_a_false_origin_object() {
        let c = catalog();
        for i in 0..BELT_PARTICLES {
            let radius = belt_position(i).norm() / AU_KM;
            assert!((29.999_999..=50.000_001).contains(&radius));
        }
        let scene = build_universe_scene(&c, "kuiper-belt", Camera::default(), 800, 600);
        assert_eq!(scene.stars.len(), BELT_PARTICLES as usize);
        assert!(scene.notes.first().unwrap().contains("illustrative"));
        assert!(universe_screen_position(&c, "solar-system", "kuiper-belt", Camera::default(), 800, 600).is_none());
        assert!(scene.stars.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
    #[test]
    fn spacecraft_fit_beyond_one_hundred_au_and_mission_satellites_keep_hosts() {
        let scenario = Scenario::sample();
        let c = UniverseCatalog::build(Some(&scenario), scenario.epoch, &HashMap::new());
        assert!(c.position_relative_to("voyager-1", "sun").unwrap().norm() > 100.0 * AU_KM);
        for category in ["spacecraft", "comets", "artificial-satellites"] {
            let scene = build_universe_scene(&c, category, Camera::default(), 800, 600);
            assert!(!scene.lines.is_empty());
            for node in universe_visible_nodes(&c, category) {
                if node.status == DataStatus::Unavailable {
                    continue;
                }
                let (x, y) = universe_screen_position(&c, category, &node.id, Camera::default(), 800, 600).unwrap();
                assert!((0.0..800.0).contains(&x) && (0.0..600.0).contains(&y));
                assert!(scene.points.iter().any(|p| p.x == x && p.y == y) || scene.disks.iter().any(|disk| disk.x == x && disk.y == y));
            }
        }
        for sat in &scenario.satellites {
            assert!(universe_visible_nodes(&c, scenario.central_body.as_str()).iter().any(|n| n.id == format!("mission:{}", sat.name)));
        }
    }
    #[test]
    fn unknown_and_tiny_canvases_are_safe() {
        let c = catalog();
        for (w, h) in [(0, 0), (1, 1), (100, 20)] {
            assert!(build_universe_scene(&c, "sun", Camera::default(), w, h).points.is_empty());
            assert!(universe_screen_position(&c, "sun", "sun", Camera::default(), w, h).is_none());
        }
        assert!(build_universe_scene(&c, "unknown", Camera::default(), 800, 600).points.is_empty());
        let scene = build_universe_scene(
            &c,
            "solar-system",
            Camera { yaw: f32::NAN, pitch: f32::INFINITY, zoom: -1.0, pan_x: f32::MAX, pan_y: f32::NAN },
            800,
            600,
        );
        assert!(scene.points.is_empty());
        assert!(scene.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
}
