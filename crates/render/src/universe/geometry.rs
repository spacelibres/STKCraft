//! All finite geometry, visibility and label anchors derive from one camera and epoch.
use super::world::GALAXY_RADIUS;
use super::{AnchorKind, Camera3d, CameraView, StateQuality, UniverseError, WorldBody, WorldSnapshot};
use stkcraft_math::Vec3;

// Rounded sidereal periods (days), used only to choose the preview track sampling window.
// Source: JPL Solar System Dynamics, https://ssd.jpl.nasa.gov/planets/phys_par.html.
const PLANET_PERIODS: &[(&str, f64)] = &[
    ("mercury", 87.969),
    ("venus", 224.701),
    ("earth", 365.256),
    ("mars", 686.980),
    ("jupiter", 4332.589),
    ("saturn", 10759.22),
    ("uranus", 30685.4),
    ("neptune", 60189.0),
];

pub const MAX_VERTICES: usize = 1_500_000;
pub(super) const SATURN_RING_OUTER_KM: f64 = 136_780.0;
const ORBIT_PIXEL_TOLERANCE: f64 = 0.6;
const ORBIT_SAMPLE_LIMIT: usize = 8192;
const ORBIT_MAX_DEPTH: u8 = 12;

#[derive(Clone, Copy)]
struct OrbitSegment {
    start: f64,
    end: f64,
    first: Vec3,
    last: Vec3,
    depth: u8,
}

fn project_unclipped(view: &CameraView, point: Vec3) -> Option<(f64, f64)> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::project_unclipped",
        || stkcraft_trace::json!({"point_km":[point.x,point.y,point.z],"viewport":[view.width,view.height]}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let relative = point - view.eye;
        let depth = relative.dot(view.forward);
        if !super::camera::finite(relative) || !depth.is_finite() || depth <= view.near {
            return None;
        }
        let scale = f64::from(view.height) * 0.5 / (depth * view.tan_half_fov);
        let x = f64::from(view.width) * 0.5 + relative.dot(view.right) * scale;
        let y = f64::from(view.height) * 0.5 - relative.dot(view.up) * scale;
        if x.is_finite() && y.is_finite() { Some((x, y)) } else { None }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"projected":value})
    });
    __result
}

fn projected_chord_error(view: &CameraView, first: Vec3, middle: Vec3, last: Vec3) -> Option<f64> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::projected_chord_error",
        || stkcraft_trace::json!({"first_km":[first.x,first.y,first.z],"middle_km":[middle.x,middle.y,middle.z],"last_km":[last.x,last.y,last.z]}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (ax, ay) = project_unclipped(view, first)?;
        let (mx, my) = project_unclipped(view, middle)?;
        let (bx, by) = project_unclipped(view, last)?;
        let (dx, dy) = (bx - ax, by - ay);
        let length2 = dx * dx + dy * dy;
        let t = if length2 > 1e-20 { (((mx - ax) * dx + (my - ay) * dy) / length2).clamp(0.0, 1.0) } else { 0.0 };
        Some((mx - ax - t * dx).hypot(my - ay - t * dy))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"error_pixels":value.map(stkcraft_trace::number)})
    });
    __result
}

/// Refine only real sampled states. Missing data or an exhausted budget creates a gap,
/// never a straight line joining states across the unknown interval.
fn adaptive_trajectory(view: &CameraView, start: f64, end: f64, sample: &dyn Fn(f64) -> Option<Vec3>) -> (Vec<OrbitSegment>, bool) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::adaptive_trajectory",
        || stkcraft_trace::json!({"parameter_start":stkcraft_trace::number(start),"parameter_end":stkcraft_trace::number(end),"parameter_units":"caller_supplied","sample_limit":ORBIT_SAMPLE_LIMIT,"max_depth":ORBIT_MAX_DEPTH,"tolerance_pixels":ORBIT_PIXEL_TOLERANCE}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const INITIAL: usize = 48;
        let mut output = Vec::new();
        let mut budget = ORBIT_SAMPLE_LIMIT;
        let mut incomplete = false;
        let mut first = sample(start);
        budget -= 1;
        for index in 0..INITIAL {
            let a = start + (end - start) * index as f64 / INITIAL as f64;
            let b = start + (end - start) * (index + 1) as f64 / INITIAL as f64;
            if budget == 0 {
                incomplete = true;
                break;
            }
            let last = sample(b);
            budget -= 1;
            if let (Some(first_point), Some(last_point)) = (first, last) {
                let mut stack = vec![OrbitSegment { start: a, end: b, first: first_point, last: last_point, depth: 0 }];
                while let Some(segment) = stack.pop() {
                    if budget == 0 {
                        incomplete = true;
                        break;
                    }
                    let middle_time = (segment.start + segment.end) * 0.5;
                    let Some(middle) = sample(middle_time) else {
                        budget -= 1;
                        incomplete = true;
                        continue;
                    };
                    budget -= 1;
                    let first_screen = project_unclipped(view, segment.first);
                    let middle_screen = project_unclipped(view, middle);
                    let last_screen = project_unclipped(view, segment.last);
                    if first_screen.is_none() && middle_screen.is_none() && last_screen.is_none() {
                        continue;
                    }
                    let error = projected_chord_error(view, segment.first, middle, segment.last);
                    if error.is_some_and(|value| value <= ORBIT_PIXEL_TOLERANCE) {
                        output.push(segment);
                    } else if segment.depth < ORBIT_MAX_DEPTH {
                        stack.push(OrbitSegment {
                            start: middle_time,
                            end: segment.end,
                            first: middle,
                            last: segment.last,
                            depth: segment.depth + 1,
                        });
                        stack.push(OrbitSegment {
                            start: segment.start,
                            end: middle_time,
                            first: segment.first,
                            last: middle,
                            depth: segment.depth + 1,
                        });
                    } else {
                        incomplete = true;
                    }
                }
            } else {
                incomplete = true;
            }
            first = last;
        }
        (output, incomplete)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"segments":value.0.len(),"incomplete":value.1,"sample_prefix":value.0.iter().take(16).map(|s|[s.start,s.end]).collect::<Vec<_>>(),"truncated":value.0.len()>16})
    });
    __result
}
#[derive(Clone, Debug, Default)]
pub struct Vertex {
    pub clip: [f32; 4],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub direction: [f32; 3],
    pub normal: [f32; 3],
    pub sun_direction: [f32; 3],
    pub view_direction: [f32; 3],
    /// Roughness and PBR-enabled flag; current roughness is an illustrative default.
    pub material: [f32; 2],
}
#[derive(Clone, Debug)]
pub struct DrawBatch {
    pub texture: Option<&'static str>,
    /// Transparent batches depth-test against opaque geometry without writing depth.
    pub transparent: bool,
    pub vertices: Vec<Vertex>,
}
#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: String,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub color: [u8; 3],
    pub radius: f32,
    pub kind: AnchorKind,
    pub depth: f64,
    pub label_visible: bool,
    pub label_x: f32,
    pub label_y: f32,
}
#[derive(Clone, Debug)]
pub struct PreparedFrame {
    pub batches: Vec<DrawBatch>,
    pub anchors: Vec<Anchor>,
    /// Name-only references, without a position, ephemeris or picking target.
    pub reference_labels: Vec<crate::Label>,
    pub notes: Vec<String>,
    /// Machine-readable scene notices, retained independently of textual notes.
    pub notices: Vec<crate::SceneNotice>,
    pub camera: Option<CameraView>,
    pub bodies: Vec<WorldBody>,
}
impl PreparedFrame {
    pub fn pick(&self, x: f32, y: f32) -> Option<&Anchor> {
        let __trace = stkcraft_trace::begin("render::geometry::pick", || stkcraft_trace::json!({"x":x,"y":y,"anchors":self.anchors.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(view) = &self.camera else {
                return None;
            };
            let ray = view.ray(f64::from(x), f64::from(y));
            let hit = self
                .bodies
                .iter()
                .filter_map(|body| intersect(body, view.eye, ray).map(|distance| (body, distance)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let surface_depth = hit.as_ref().map(|(_, d)| *d).unwrap_or(f64::INFINITY);
            if let Some(anchor) = self
                .anchors
                .iter()
                .filter(|a| a.kind != AnchorKind::Body && (a.x - x).hypot(a.y - y) <= a.radius.max(8.0))
                .filter(|a| a.depth / ray.dot(view.forward).max(1e-8) < surface_depth)
                .min_by(|a, b| a.depth.total_cmp(&b.depth))
            {
                return Some(anchor);
            }
            if let Some((body, _)) = hit {
                return self.anchors.iter().find(|a| a.id == body.id);
            }
            // Visibility-tested subpixel bodies are represented by explicit screen markers.
            self.anchors
                .iter()
                .filter(|a| a.kind == AnchorKind::Body && a.radius <= 5.0 && a.label_visible && (a.x - x).hypot(a.y - y) <= 8.0)
                .min_by(|a, b| a.depth.total_cmp(&b.depth))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => stkcraft_trace::json!({"found":true,"x":v.x,"y":v.y,"depth":v.depth,"kind":format!("{:?}",v.kind),"id_redacted":true}),
                None => stkcraft_trace::json!({"found":false}),
            }
        });
        __result
    }
}
fn color(rgb: [u8; 3], alpha: f32) -> [f32; 4] {
    let __trace = stkcraft_trace::begin("render::geometry::color", || stkcraft_trace::json!({"rgb":rgb,"alpha":alpha}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| [f32::from(rgb[0]) / 255.0, f32::from(rgb[1]) / 255.0, f32::from(rgb[2]) / 255.0, alpha])();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"rgba":value})
    });
    __result
}
fn vertex(clip: [f32; 4], rgba: [f32; 4]) -> Vertex {
    let __trace = stkcraft_trace::begin("render::geometry::vertex", || stkcraft_trace::json!({"clip":clip,"rgba":rgba}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| Vertex { clip, uv: [0.5, 0.5], color: rgba, ..Default::default() })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"clip":value.clip,"uv":value.uv,"color":value.color})
    });
    __result
}

pub fn prepare(world: &WorldSnapshot, camera: &Camera3d, width: u32, height: u32, selected: Option<&str>) -> Result<PreparedFrame, UniverseError> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::prepare",
        || stkcraft_trace::json!({"width":width,"height":height,"body_count":world.bodies.len(),"object_count":world.objects.len(),"selected_redacted":selected.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut has_analytic_orbit_preview = false;
        let mut missing_kernel_preview = false;
        for body in &world.bodies {
            if body.body_to_icrf.is_none() && (body.radii.x != body.radii.y || body.radii.x != body.radii.z) {
                return Err(UniverseError::Invalid(format!("{}: attitude required for an asymmetric shape", body.name)));
            }
        }
        let view = camera.view(world, width, height)?;
        let galactic_scale = camera.target == "milky-way" || view.distance > 1e14;
        let mut frame = PreparedFrame {
            // The directional sky represents a view from inside the galaxy. Drawing it
            // around the external overview would put the Milky Way around itself.
            batches: if galactic_scale { Vec::new() } else { vec![sky(&view)] },
            anchors: Vec::new(),
            reference_labels: Vec::new(),
            notes: world.notes.clone(),
            notices: world.notices.clone(),
            camera: Some(view.clone()),
            bodies: world.bodies.clone(),
        };
        // Galactic structure is another LOD in this same geocentric chart, not another scene.
        // Solar-system state never acquires a light-year offset; the distant galactic center
        // is placed relative to this local chart and disappears at mission-analysis scales.
        if galactic_scale {
            galaxy(&mut frame, &view, world);
        }

        let mut strokes = DrawBatch { texture: None, transparent: false, vertices: Vec::new() };
        let sun =
            world.body("sun").map(|body| body.position).ok_or_else(|| UniverseError::Invalid("Sun position unavailable for illumination".into()))?;
        for body in &world.bodies {
            let delta = body.position - view.eye;
            let depth = delta.dot(view.forward);
            let radius = body.radii.x;
            let extent = if body.id == "saturn" && body.body_to_icrf.is_some() { SATURN_RING_OUTER_KM } else { radius };
            if depth + extent <= view.near {
                continue;
            }
            let pixel_radius = radius / (depth.max(radius) * view.tan_half_fov) * f64::from(height) * 0.5;
            let center = delta.dot(view.right).abs();
            if center > depth.max(0.0) * view.tan_half_fov * f64::from(width) / f64::from(height) + extent * 2.0 {
                continue;
            }
            if delta.dot(view.up).abs() > depth.max(0.0) * view.tan_half_fov + extent * 2.0 {
                continue;
            }
            if pixel_radius >= 1.5 {
                let segments = if pixel_radius > 160.0 {
                    96
                } else if pixel_radius > 30.0 {
                    48
                } else {
                    20
                };
                frame.batches.push(body_mesh(body, &view, sun, segments)?);
                if body.id == camera.target && body.body_to_icrf.is_none() {
                    frame.notes.insert(0, format!("{}: attitude unavailable; surface orientation is not shown", body.name));
                } else if body.id == camera.target && crate::body_style(body.id).is_none_or(|style| style.texture.is_none()) {
                    frame.notes.push(format!("{}: surface texture unavailable", body.name));
                }
                if body.id == camera.target && body.body_to_icrf.is_some() && pixel_radius > 55.0 {
                    graticule(body, &view, &mut strokes, segments);
                }
            }
            if body.id == "saturn"
                && pixel_radius * extent / radius >= 1.5
                && let Some(rings) = saturn_rings(body, &view, sun)?
            {
                frame.batches.push(rings);
            }
            let clip = view.clip(body.position);
            if clip[3] > 0.0 {
                let x = (clip[0] / clip[3] + 1.0) * 0.5 * width as f32;
                let y = (1.0 - clip[1] / clip[3]) * 0.5 * height as f32;
                let separated = body
                    .parent
                    .and_then(|id| world.body(id))
                    .map(|parent| {
                        let pc = view.clip(parent.position);
                        if pc[3] <= 0.0 {
                            return true;
                        }
                        let px = (pc[0] / pc[3] + 1.0) * 0.5 * width as f32;
                        let py = (1.0 - pc[1] / pc[3]) * 0.5 * height as f32;
                        (x - px).hypot(y - py) >= 12.0 || pixel_radius >= 3.0
                    })
                    .unwrap_or(view.distance < 1e14);
                let overview_planet = camera.target == "solar-system" && body.parent == Some("sun");
                let label_visible = overview_planet
                    || (separated
                        && x >= 0.0
                        && x <= width as f32
                        && y >= 0.0
                        && y <= height as f32
                        && visible(world, &view, body.position, Some(body.id)));
                if pixel_radius < 2.5 && label_visible {
                    marker(&mut strokes, &view, body.position, 3.0, body.color);
                }
                frame.anchors.push(Anchor {
                    id: body.id.into(),
                    label: body.name.to_string(),
                    x,
                    y,
                    color: body.color,
                    radius: (pixel_radius as f32).max(5.0),
                    kind: AnchorKind::Body,
                    depth,
                    label_visible,
                    label_x: 0.0,
                    label_y: 0.0,
                });
            }
        }

        // Natural orbits and spacecraft tracks share the same vertex projection and depth buffer.
        for body in &world.bodies {
            if galactic_scale {
                continue;
            }
            let Some(spec) = crate::BodyCatalog::get(body.id) else {
                continue;
            };
            let Some(period_days) = PLANET_PERIODS.iter().find(|(id, _)| *id == body.id).map(|(_, period)| *period) else {
                continue;
            };
            let Some(parent_id) = body.parent else {
                continue;
            };
            let Some(parent) = world.body(parent_id) else {
                continue;
            };
            if body.quality == StateQuality::Kernel {
                if world.body_trajectories.iter().any(|trajectory| trajectory.body_id == body.id) {
                    continue;
                }
                // A single kernel position cannot establish a trajectory.
                if world.body_trajectories.is_empty() {
                    frame.notes.insert(0, format!("{}: kernel orbit preview unavailable", body.name));
                }
                missing_kernel_preview = true;
                continue;
            }
            let period_seconds = period_days * 86_400.0;
            let Ok((start, end)) = stkcraft_ephem::analytic_planet_preview_interval(world.time, period_seconds) else {
                frame.notes.push(format!("{}: orbit preview unavailable (outside analytic data coverage)", body.name));
                continue;
            };
            let sample = |fraction: f64| {
                let t = stkcraft_time::TaiSeconds(start.0 + (end.0 - start.0) * fraction);
                let state = stkcraft_ephem::universe::position(body.id, t).ok()?;
                let host = stkcraft_ephem::universe::position(parent_id, t).ok()?;
                let position = state.position_km - host.position_km + parent.position;
                super::camera::finite(position).then_some(position)
            };
            // Always sample the current epoch: the marker and its preview share a state.
            let current = ((world.time.0 - start.0) / (end.0 - start.0)).clamp(0.0, 1.0);
            let mut segments = Vec::new();
            let mut incomplete = false;
            for (first, last) in [(0.0, current), (current, 1.0)] {
                if last > first {
                    let (part, partial) = adaptive_trajectory(&view, first, last, &sample);
                    segments.extend(part);
                    incomplete |= partial;
                }
            }
            for segment in segments {
                let orbit_color = if spec.is_planet() { body.color } else { [53, 78, 99] };
                let previous_count = strokes.vertices.len();
                line(&mut strokes, &view, segment.first, segment.last, orbit_color, 1.0);
                has_analytic_orbit_preview |= strokes.vertices.len() > previous_count;
            }
            if incomplete {
                frame.notes.push(format!("{}: orbit preview incomplete (data or refinement limit)", body.name));
            }
        }
        if has_analytic_orbit_preview {
            frame.notes.push("Planetary orbit previews: approximate states across one period".into());
        }
        if missing_kernel_preview {
            frame.notes.push("Some SPK orbit previews are unavailable".into());
        }
        for path in &world.paths {
            for pair in path.points.windows(2) {
                if let [a, b] = pair {
                    line(&mut strokes, &view, *a, *b, path.color, path.width);
                }
            }
        }
        for object in &world.objects {
            let Some((x, y, z)) = view.project(object.position) else {
                continue;
            };
            if let Some(host) = world.body(&object.parent)
                && let Some((hx, hy, hz)) = view.project(host.position)
            {
                let host_pixels = host.radii.x / (hz * view.tan_half_fov) * f64::from(height) * 0.5;
                if host_pixels < 3.0 && (x - hx).hypot(y - hy) < 10.0 {
                    continue;
                }
            }
            if !visible(world, &view, object.position, None) {
                continue;
            }
            let radius = if selected == Some(object.id.as_str()) { 5.5 } else { 3.5 };
            marker(&mut strokes, &view, object.position, radius, object.color);
            if selected == Some(object.id.as_str()) {
                ring(&mut strokes, &view, object.position, 10.0, [245, 248, 250]);
            }
            frame.anchors.push(Anchor {
                id: object.id.clone(),
                label: object.id.clone(),
                x: x as f32,
                y: y as f32,
                color: object.color,
                radius: radius as f32 + 3.0,
                kind: object.kind,
                depth: z,
                label_visible: true,
                label_x: 0.0,
                label_y: 0.0,
            });
        }
        if !strokes.vertices.is_empty() {
            frame.batches.push(strokes);
        }
        place_labels(&mut frame, width, height, selected);
        frame.anchors.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        if frame.batches.iter().map(|b| b.vertices.len()).sum::<usize>() > MAX_VERTICES {
            return Err(UniverseError::Invalid("scene vertex budget exceeded".into()));
        }
        // Opaque geometry must populate depth before transparent rings are blended.
        frame.batches.sort_by_key(|batch| batch.transparent);
        Ok(frame)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","batches":v.batches.len(),"anchors":v.anchors.len(),"notices":v.notices.len()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn place_labels(frame: &mut PreparedFrame, width: u32, height: u32, selected: Option<&str>) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::place_labels",
        || stkcraft_trace::json!({"width":width,"height":height,"anchors":frame.anchors.len(),"selected_redacted":selected.is_some()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut scene = crate::Scene::default();
        for anchor in frame.anchors.iter().filter(|a| a.label_visible) {
            scene.labels.push(crate::Label {
                x: anchor.x + anchor.radius.min(15.0) + 6.0,
                y: anchor.y,
                text: anchor.label.clone(),
                color: anchor.color,
            });
        }
        crate::layout_labels(&mut scene, width, height, selected);
        for anchor in &mut frame.anchors {
            if let Some(label) = scene.labels.iter().find(|label| label.text == anchor.label) {
                anchor.label_x = label.x;
                anchor.label_y = label.y;
            }
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"anchors":frame.anchors.len(),"visible_labels":frame.anchors.iter().filter(|a|a.label_visible).count()})
    });
    __result
}
fn sky(view: &CameraView) -> DrawBatch {
    let __trace = stkcraft_trace::begin("render::geometry::sky", || stkcraft_trace::json!({"viewport":[view.width,view.height]}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut vertices = Vec::new();
        for (x, y) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let ray = view.forward
                + view.right * (f64::from(x) * view.tan_half_fov * f64::from(view.width) / f64::from(view.height))
                + view.up * (f64::from(y) * view.tan_half_fov);
            vertices.push(Vertex {
                clip: [x, y, 0.0, 1.0],
                uv: [0.0; 2],
                color: [1.0, 1.0, 1.0, -1.0],
                direction: [ray.x as f32, ray.y as f32, ray.z as f32],
                ..Default::default()
            });
        }
        DrawBatch { texture: Some("milkyway.jpg"), transparent: false, vertices }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"vertices":value.vertices.len(),"texture_present":value.texture.is_some()})
    });
    __result
}
/// Geodetic position and outward normal share the same ellipsoid used by sites and UVs.
fn surface(body: &WorldBody, lat: f64, lon: f64, lift: f64) -> (Vec3, Vec3) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::surface",
        || stkcraft_trace::json!({"body":body.id,"latitude_rad":lat,"longitude_rad":lon,"lift":lift}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let a = body.radii.x;
        let b = body.radii.z;
        let e2 = 1.0 - b * b / (a * a);
        let n = a / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        let normal = Vec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        let p = Vec3::new(n * normal.x, n * normal.y, n * (1.0 - e2) * normal.z) + normal * lift;
        // A featureless sphere is invariant under rotation; no body-fixed pose is inferred.
        // prepare() rejects asymmetric shapes when their attitude is unavailable.
        let rotation = body.body_to_icrf.unwrap_or(stkcraft_math::Mat3::IDENTITY);
        (body.position + rotation.mul_vec(p), rotation.mul_vec(normal))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"position_km":[value.0.x,value.0.y,value.0.z],"normal":[value.1.x,value.1.y,value.1.z]})
    });
    __result
}

/// Simplified, depth-tested C/B/A annuli in Saturn's body-fixed equatorial plane.
/// Radial boundaries: NASA NSSDCA, https://nssdc.gsfc.nasa.gov/planetary/factsheet/satringfact.html.
/// The radial texture mapping is illustrative; the Cassini division is left empty.
fn saturn_rings(body: &WorldBody, view: &CameraView, sun: Vec3) -> Result<Option<DrawBatch>, UniverseError> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::saturn_rings",
        || stkcraft_trace::json!({"body":body.id,"position_km":[body.position.x,body.position.y,body.position.z],"sun_km":[sun.x,sun.y,sun.z]}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let Some(rotation) = body.body_to_icrf else { return Ok(None) };
        let normal = rotation.mul_vec(Vec3::new(0.0, 0.0, 1.0));
        let direction = stkcraft_ephem::solar::direction_to_sun(body.position, sun)
            .map_err(|error| UniverseError::Invalid(format!("{}: Sun direction unavailable: {error}", body.name)))?;
        let illumination = normal.dot(direction).abs();
        let light = (0.35 + 0.65 * illumination) as f32;
        let bands = [(74_658.0, 91_975.0), (91_975.0, 117_507.0), (122_340.0, SATURN_RING_OUTER_KM)];
        let mut vertices = Vec::with_capacity(bands.len() * 96 * 6);
        for (inner, outer) in bands {
            for segment in 0..96 {
                let a = std::f64::consts::TAU * f64::from(segment) / 96.0;
                let b = std::f64::consts::TAU * f64::from(segment + 1) / 96.0;
                let point = |radius: f64, angle: f64| body.position + rotation.mul_vec(Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.0));
                for (radius, angle) in [(inner, a), (outer, a), (outer, b), (inner, a), (outer, b), (inner, b)] {
                    let radial_uv = ((radius - 74_658.0) / (SATURN_RING_OUTER_KM - 74_658.0)) as f32;
                    vertices.push(Vertex {
                        clip: view.clip(point(radius, angle)),
                        uv: [radial_uv, 0.5],
                        color: [light, light, light, 1.0],
                        direction: [0.0; 3],
                        ..Default::default()
                    });
                }
            }
        }
        Ok(Some(DrawBatch { texture: Some("saturn-ring.png"), transparent: true, vertices }))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(Some(v)) => stkcraft_trace::json!({"status":"ok","present":true,"vertices":v.vertices.len()}),
            Ok(None) => stkcraft_trace::json!({"status":"ok","present":false}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn body_mesh(body: &WorldBody, view: &CameraView, sun: Vec3, segments: u32) -> Result<DrawBatch, UniverseError> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::body_mesh",
        || stkcraft_trace::json!({"body":body.id,"segments":segments,"position_km":[body.position.x,body.position.y,body.position.z],"sun_km":[sun.x,sun.y,sun.z]}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let lat_segments = segments / 2;
        let mut vertices = Vec::with_capacity((segments * lat_segments * 6) as usize);
        let texture = body.body_to_icrf.and_then(|_| crate::body_style(body.id).and_then(|style| style.texture));
        let tint = if texture.is_some() {
            [1.0, 1.0, 1.0]
        } else {
            [f32::from(body.color[0]) / 255.0, f32::from(body.color[1]) / 255.0, f32::from(body.color[2]) / 255.0]
        };
        for iy in 0..lat_segments {
            for ix in 0..segments {
                for (dx, dy) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
                    let u = f64::from(ix + dx) / f64::from(segments);
                    let v = f64::from(iy + dy) / f64::from(lat_segments);
                    let lat = std::f64::consts::FRAC_PI_2 - v * std::f64::consts::PI;
                    let lon = (u - 0.5) * std::f64::consts::TAU;
                    let (p, normal) = surface(body, lat, lon, 0.0);
                    let (light, eye, material) = if body.id == "sun" {
                        (Vec3::ZERO, Vec3::ZERO, [0.0, 0.0])
                    } else {
                        let light = stkcraft_ephem::solar::direction_to_sun(p, sun)
                            .map_err(|error| UniverseError::Invalid(format!("{}: Sun direction unavailable: {error}", body.name)))?;
                        let eye = (view.eye - p)
                            .normalized()
                            .filter(|v| super::camera::finite(*v))
                            .ok_or_else(|| UniverseError::Invalid(format!("{}: view direction unavailable", body.name)))?;
                        (light, eye, [0.82, 1.0])
                    };
                    vertices.push(Vertex {
                        clip: view.clip(p),
                        uv: [u as f32, v as f32],
                        color: [tint[0], tint[1], tint[2], 1.0],
                        direction: [0.0; 3],
                        normal: [normal.x as f32, normal.y as f32, normal.z as f32],
                        sun_direction: [light.x as f32, light.y as f32, light.z as f32],
                        view_direction: [eye.x as f32, eye.y as f32, eye.z as f32],
                        material,
                    });
                }
            }
        }
        Ok(DrawBatch { texture, transparent: false, vertices })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","vertices":v.vertices.len(),"texture_present":v.texture.is_some()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}
fn graticule(body: &WorldBody, view: &CameraView, out: &mut DrawBatch, segments: u32) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::graticule",
        || stkcraft_trace::json!({"body":body.id,"segments":segments,"vertices_before":out.vertices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let start = out.vertices.len();
        let lift = body.radii.x * 0.00002;
        for lat in [-60.0_f64, -30.0, 0.0, 30.0, 60.0] {
            let mut prev = None;
            for i in 0..=segments {
                let lon = (f64::from(i) / f64::from(segments) - 0.5) * std::f64::consts::TAU;
                let (p, _) = surface(body, lat.to_radians(), lon, lift);
                if let Some(last) = prev {
                    line(out, view, last, p, [40, 87, 119], 1.25);
                }
                prev = Some(p);
            }
        }
        for lon in (0..360).step_by(30) {
            let mut prev = None;
            for i in 0..=segments / 2 {
                let lat = (f64::from(i) / f64::from(segments / 2) - 0.5) * std::f64::consts::PI;
                let (p, _) = surface(body, lat, f64::from(lon).to_radians(), lift);
                if let Some(last) = prev {
                    line(out, view, last, p, [40, 87, 119], 1.25);
                }
                prev = Some(p);
            }
        }
        // Reverse-depth bias keeps the finite-width ribbon above its own tessellated
        // surface at oblique angles; physical surface coordinates are unchanged.
        for vertex in out.vertices.iter_mut().skip(start) {
            vertex.clip[2] *= 1.0002;
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"vertices_after":out.vertices.len()})
    });
    __result
}
fn line(out: &mut DrawBatch, view: &CameraView, a: Vec3, b: Vec3, rgb: [u8; 3], width: f32) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::line",
        || stkcraft_trace::json!({"first_km":[a.x,a.y,a.z],"last_km":[b.x,b.y,b.z],"rgb":rgb,"width":width,"vertices_before":out.vertices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        line_clip(out, view.clip(a), view.clip(b), view.width, view.height, rgb, width);
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"vertices_after":out.vertices.len()})
    });
    __result
}
/// Clip in homogeneous coordinates before expanding a line into screen-width
/// triangles. This prevents far-offscreen or near-plane endpoints from creating
/// huge projected quads when the camera is close to a planetary orbit.
fn clip_segment_to_viewport(a: [f32; 4], b: [f32; 4]) -> Option<([f32; 4], [f32; 4])> {
    let __trace = stkcraft_trace::begin("render::geometry::clip_segment_to_viewport", || stkcraft_trace::json!({"first":a,"last":b}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if a.iter().chain(b.iter()).any(|value| !value.is_finite()) {
            return None;
        }
        let a = a.map(f64::from);
        let b = b.map(f64::from);
        let planes = |p: [f64; 4]| [p[3] - 1.0001e-6, p[3] + p[0], p[3] - p[0], p[3] + p[1], p[3] - p[1]];
        let mut first: f64 = 0.0;
        let mut last: f64 = 1.0;
        for (fa, fb) in planes(a).into_iter().zip(planes(b)) {
            if fa < 0.0 && fb < 0.0 {
                return None;
            }
            if (fa < 0.0) != (fb < 0.0) {
                let crossing = fa / (fa - fb);
                if fa < 0.0 {
                    first = first.max(crossing);
                } else {
                    last = last.min(crossing);
                }
                if first > last {
                    return None;
                }
            }
        }
        let point = |t: f64| std::array::from_fn(|index| (a[index] + (b[index] - a[index]) * t) as f32);
        Some((point(first), point(last)))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"clipped":value})
    });
    __result
}
fn line_clip(out: &mut DrawBatch, a: [f32; 4], b: [f32; 4], w: u32, h: u32, rgb: [u8; 3], width: f32) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::line_clip",
        || stkcraft_trace::json!({"first":a,"last":b,"viewport":[w,h],"rgb":rgb,"width":width,"vertices_before":out.vertices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if out.vertices.len() + 6 > MAX_VERTICES {
            return;
        }
        let Some((a, b)) = clip_segment_to_viewport(a, b) else { return };
        let dx = (b[0] / b[3] - a[0] / a[3]) * w as f32;
        let dy = (b[1] / b[3] - a[1] / a[3]) * h as f32;
        let len = dx.hypot(dy);
        if !len.is_finite() || len < 0.001 {
            return;
        }
        let ox = -dy / len * width / w as f32;
        let oy = dx / len * width / h as f32;
        let mut ap = a;
        let mut am = a;
        let mut bp = b;
        let mut bm = b;
        ap[0] += ox * a[3];
        ap[1] += oy * a[3];
        am[0] -= ox * a[3];
        am[1] -= oy * a[3];
        bp[0] += ox * b[3];
        bp[1] += oy * b[3];
        bm[0] -= ox * b[3];
        bm[1] -= oy * b[3];
        for p in [ap, am, bp, am, bm, bp] {
            out.vertices.push(vertex(p, color(rgb, 1.0)));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"vertices_after":out.vertices.len()})
    });
    __result
}
fn marker(out: &mut DrawBatch, view: &CameraView, p: Vec3, radius: f64, rgb: [u8; 3]) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::marker",
        || stkcraft_trace::json!({"point_km":[p.x,p.y,p.z],"radius":radius,"rgb":rgb,"vertices_before":out.vertices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let center = view.clip(p);
        if center[3] <= 0.0 {
            return;
        }
        for i in 0..16 {
            let mut a = center;
            let mut b = center;
            let t = std::f64::consts::TAU * f64::from(i) / 16.0;
            let n = std::f64::consts::TAU * f64::from(i + 1) / 16.0;
            a[0] += (t.cos() * radius * 2.0 / f64::from(view.width)) as f32 * center[3];
            a[1] += (t.sin() * radius * 2.0 / f64::from(view.height)) as f32 * center[3];
            b[0] += (n.cos() * radius * 2.0 / f64::from(view.width)) as f32 * center[3];
            b[1] += (n.sin() * radius * 2.0 / f64::from(view.height)) as f32 * center[3];
            for clip in [center, a, b] {
                out.vertices.push(vertex(clip, color(rgb, 1.0)));
            }
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"vertices_after":out.vertices.len()})
    });
    __result
}
fn ring(out: &mut DrawBatch, view: &CameraView, p: Vec3, radius: f64, rgb: [u8; 3]) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::ring",
        || stkcraft_trace::json!({"point_km":[p.x,p.y,p.z],"radius":radius,"rgb":rgb,"vertices_before":out.vertices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let center = view.clip(p);
        let mut prev = None;
        for i in 0..=48 {
            let t = std::f64::consts::TAU * f64::from(i) / 48.0;
            let mut c = center;
            c[0] += (t.cos() * radius * 2.0 / f64::from(view.width)) as f32 * c[3];
            c[1] += (t.sin() * radius * 2.0 / f64::from(view.height)) as f32 * c[3];
            if let Some(last) = prev {
                line_clip(out, last, c, view.width, view.height, rgb, 1.5);
            }
            prev = Some(c);
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"vertices_after":out.vertices.len()})
    });
    __result
}
fn visible(world: &WorldSnapshot, view: &CameraView, p: Vec3, exclude: Option<&str>) -> bool {
    let __trace = stkcraft_trace::begin(
        "render::geometry::visible",
        || stkcraft_trace::json!({"point_km":[p.x,p.y,p.z],"excluded_redacted":exclude.is_some(),"bodies":world.bodies.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let delta = p - view.eye;
        let distance = delta.norm();
        if distance <= 0.0 {
            return false;
        }
        let ray = delta * (1.0 / distance);
        for body in &world.bodies {
            if Some(body.id) == exclude {
                continue;
            }
            let rotation = body.body_to_icrf.unwrap_or(stkcraft_math::Mat3::IDENTITY).transpose();
            let eye = rotation.mul_vec(view.eye - body.position);
            let direction = rotation.mul_vec(ray);
            let e = Vec3::new(eye.x / body.radii.x, eye.y / body.radii.y, eye.z / body.radii.z);
            let d = Vec3::new(direction.x / body.radii.x, direction.y / body.radii.y, direction.z / body.radii.z);
            let aa = d.dot(d);
            let bb = e.dot(d);
            let cc = e.dot(e) - 1.0;
            let disc = bb * bb - aa * cc;
            if disc >= 0.0 && aa > 0.0 {
                let t = (-bb - disc.sqrt()) / aa;
                if t > 0.0 && t < distance - (body.radii.x * 1e-7).max(0.001) {
                    return false;
                }
            }
        }
        true
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"visible":value})
    });
    __result
}
fn galaxy(frame: &mut PreparedFrame, view: &CameraView, world: &WorldSnapshot) {
    let __trace = stkcraft_trace::begin(
        "render::geometry::galaxy",
        || stkcraft_trace::json!({"bodies":world.bodies.len(),"batches_before":frame.batches.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        // The user-supplied overview is a flat world-space texture. Its image pixels are
        // illustrative; the mission hierarchy and solar-system chart remain independent.
        frame.notes = vec!["Milky Way — supplied overview image (schematic); solar-system placement approximate".into()];
        let center = super::world::galactic_center();
        let mut image = DrawBatch { texture: Some("milky_way.png"), transparent: false, vertices: Vec::with_capacity(6) };
        for (u, v) in [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 1.0), (1.0, 0.0), (0.0, 0.0)] {
            let position = center + Vec3::new((u - 0.5) * 2.0 * GALAXY_RADIUS, (0.5 - v) * 2.0 * GALAXY_RADIUS, 0.0);
            image.vertices.push(Vertex { clip: view.clip(position), uv: [u as f32, v as f32], color: [1.0; 4], ..Default::default() });
        }
        frame.batches.push(image);
        let mut batch = DrawBatch { texture: None, transparent: false, vertices: Vec::new() };
        let solar = Vec3::ZERO;
        let solar_color = world.body("sun").map(|body| body.color).unwrap_or([255, 220, 120]);
        marker(&mut batch, view, solar, 5.0, solar_color);
        // This screen-facing annotation sits on the overview plane. A small reverse-Z
        // bias keeps the image from cutting it in half without moving its world anchor.
        for vertex in &mut batch.vertices {
            vertex.clip[2] *= 1.02;
        }
        if let Some((x, y, z)) = view.project(solar) {
            frame.anchors.push(Anchor {
                id: "solar-system".into(),
                label: "Solar System".into(),
                x: x as f32,
                y: y as f32,
                color: solar_color,
                radius: 9.0,
                kind: AnchorKind::System,
                depth: z,
                label_visible: true,
                label_x: 0.0,
                label_y: 0.0,
            });
        }
        frame.batches.push(batch);
        // These are names, not arbitrarily positioned objects in the mission chart.
        // In particular, the nebulae below belong inside the Milky Way.
        if view.width >= 360 && view.height >= 300 {
            let wide = view.width >= 640;
            for (x, y, names) in [
                (20.0, if wide { 60.0 } else { 192.0 }, &["Milky Way nebulae", "Orion Nebula (M42)", "Eagle Nebula (M16)", "Lagoon Nebula (M8)"][..]),
                (
                    if wide { view.width as f32 - 290.0 } else { 20.0 },
                    60.0,
                    &["Other galaxies", "Andromeda (M31)", "Triangulum (M33)", "Large Magellanic Cloud", "Small Magellanic Cloud"][..],
                ),
            ] {
                for (row, text) in names.iter().enumerate() {
                    frame.reference_labels.push(crate::Label { x, y: y + row as f32 * 22.0, text: (*text).into(), color: [180, 192, 204] });
                }
            }
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"batches_after":frame.batches.len(),"anchors":frame.anchors.len()})
    });
    __result
}

fn intersect(body: &WorldBody, eye: Vec3, ray: Vec3) -> Option<f64> {
    let __trace = stkcraft_trace::begin(
        "render::geometry::intersect",
        || stkcraft_trace::json!({"body":body.id,"eye_km":[eye.x,eye.y,eye.z],"ray":[ray.x,ray.y,ray.z],"radii_km":[body.radii.x,body.radii.y,body.radii.z]}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let rotation = body.body_to_icrf.unwrap_or(stkcraft_math::Mat3::IDENTITY).transpose();
        let eye = rotation.mul_vec(eye - body.position);
        let direction = rotation.mul_vec(ray);
        let e = Vec3::new(eye.x / body.radii.x, eye.y / body.radii.y, eye.z / body.radii.z);
        let d = Vec3::new(direction.x / body.radii.x, direction.y / body.radii.y, direction.z / body.radii.z);
        let aa = d.dot(d);
        let bb = e.dot(d);
        let cc = e.dot(e) - 1.0;
        let disc = bb * bb - aa * cc;
        if disc < 0.0 || aa <= 0.0 {
            return None;
        }
        let t = (-bb - disc.sqrt()) / aa;
        if t > 0.0 { Some(t) } else { None }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"distance_km":value.map(stkcraft_trace::number)})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SceneOptions;
    use stkcraft_scenario::Scenario;
    #[test]
    fn missing_sun_is_not_replaced_with_a_fabricated_light_source() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::missing_sun_is_not_replaced_with_a_fabricated_light_source", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.bodies.retain(|body| body.id != "sun");
            let error = prepare(&world, &Camera3d::default(), 800, 600, None).unwrap_err();
            assert!(error.to_string().contains("Sun"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn body_day_and_night_follow_the_same_geometric_sun_direction() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::body_day_and_night_follow_the_same_geometric_sun_direction", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let earth = world.bodies.iter_mut().find(|body| body.id == "earth").unwrap();
            earth.position = Vec3::ZERO;
            earth.body_to_icrf = Some(stkcraft_math::Mat3::IDENTITY);
            let earth = earth.clone();
            let camera = Camera3d::default();
            let view = camera.view(&world, 800, 600).unwrap();
            let mesh = body_mesh(&earth, &view, Vec3::new(150_000_000.0, 0.0, 0.0), 20).unwrap();
            let at = |u: f32, v: f32| {
                let vertex = mesh.vertices.iter().find(|vertex| vertex.uv == [u, v]).unwrap();
                vertex.normal.iter().zip(vertex.sun_direction).map(|(normal, sun)| normal * sun).sum::<f32>()
            };
            assert!(at(0.5, 0.5) > 0.99, "subsolar point should face the Sun");
            assert!(at(0.0, 0.5) < -0.99, "opposite point should face away from the Sun");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn body_material_carries_world_normal_sun_and_view_directions() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::body_material_carries_world_normal_sun_and_view_directions", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let earth = world.bodies.iter_mut().find(|body| body.id == "earth").unwrap();
            earth.position = Vec3::ZERO;
            earth.body_to_icrf = Some(stkcraft_math::Mat3::IDENTITY);
            let earth = earth.clone();
            let view = Camera3d::default().view(&world, 800, 600).unwrap();
            let mesh = body_mesh(&earth, &view, Vec3::new(150_000_000.0, 0.0, 0.0), 20).unwrap();
            let subsolar = mesh.vertices.iter().find(|vertex| vertex.uv == [0.5, 0.5]).unwrap();
            assert_eq!(subsolar.normal, [1.0, 0.0, 0.0]);
            assert!(subsolar.sun_direction[0] > 0.999);
            assert!(subsolar.view_direction.iter().any(|value| value.abs() > 0.1));
            assert_eq!(subsolar.material[1], 1.0);
            assert!((0.0..=1.0).contains(&subsolar.material[0]));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn major_planet_orbits_use_their_planet_colors() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::major_planet_orbits_use_their_planet_colors", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.bodies.retain(|body| matches!(body.id, "sun" | "earth" | "mars"));
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("sun", &world).unwrap();
            camera.distance_km = stkcraft_ephem::AU_KM * 7.0;
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            for id in ["earth", "mars"] {
                let expected = color(world.body(id).unwrap().color, 1.0);
                let vertices = frame.batches.iter().flat_map(|batch| &batch.vertices).filter(|v| v.color == expected).count();
                assert!(vertices >= 60, "{id} has too few orbit-color vertices: {vertices}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn planet_focused_views_keep_the_planet_orbit_when_zoomed_out() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::planet_focused_views_keep_the_planet_orbit_when_zoomed_out", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let original = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            for id in ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"] {
                let mut world = original.clone();
                world.bodies.retain(|body| matches!(body.id, "sun") || body.id == id);
                world.objects.clear();
                world.paths.clear();
                let mut camera = Camera3d::default();
                camera.focus(id, &world).unwrap();
                camera.distance_km = (world.body(id).unwrap().position - world.body("sun").unwrap().position).norm() * 2.0;
                let frame = prepare(&world, &camera, 1200, 800, None).unwrap();
                let expected = color(world.body(id).unwrap().color, 1.0);
                let count = frame
                    .batches
                    .iter()
                    .filter(|batch| batch.texture.is_none())
                    .flat_map(|batch| &batch.vertices)
                    .filter(|v| v.color == expected)
                    .count();
                assert!(count > 48, "{id}: focused view has no orbit vertices ({count})");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn orbit_segments_are_clipped_to_the_visible_viewport() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::orbit_segments_are_clipped_to_the_visible_viewport", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut batch = DrawBatch { texture: None, transparent: false, vertices: Vec::new() };
            line_clip(&mut batch, [-1000.0, 0.0, 0.001, 1.0], [1000.0, 0.0, 0.001, 1.0], 1200, 800, [255, 255, 255], 1.0);
            assert_eq!(batch.vertices.len(), 6);
            for vertex in &batch.vertices {
                let [x, y, _, w] = vertex.clip;
                assert!((x / w).abs() <= 1.01 && (y / w).abs() <= 1.01, "unbounded projected line: {:?}", vertex.clip);
            }
            let before = batch.vertices.len();
            line_clip(&mut batch, [3.0, 0.0, 0.001, 1.0], [4.0, 0.2, 0.001, 1.0], 1200, 800, [255, 255, 255], 1.0);
            assert_eq!(batch.vertices.len(), before, "offscreen lines must not generate geometry");
            line_clip(&mut batch, [0.0, 0.0, 0.001, -1.0], [0.2, 0.1, 0.001, 1.0], 1200, 800, [255, 255, 255], 1.0);
            assert_eq!(batch.vertices.len(), before + 6, "a line crossing the near plane remains visible");
            for vertex in &batch.vertices[before..] {
                let [x, y, _, w] = vertex.clip;
                assert!(w > 0.0 && (x / w).abs() <= 1.01 && (y / w).abs() <= 1.01);
            }
            let after = batch.vertices.len();
            line_clip(&mut batch, [f32::NAN, 0.0, 0.001, 1.0], [0.0, 0.0, 0.001, 1.0], 1200, 800, [255, 255, 255], 1.0);
            assert_eq!(batch.vertices.len(), after, "non-finite endpoints are rejected");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn focused_planet_does_not_hide_other_visible_planet_orbits() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::focused_planet_does_not_hide_other_visible_planet_orbits", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("saturn", &world).unwrap();
            camera.distance_km = 5.5e9;
            let frame = prepare(&world, &camera, 1200, 800, None).unwrap();
            for id in ["earth", "mars", "jupiter", "saturn", "uranus"] {
                let expected = color(world.body(id).unwrap().color, 1.0);
                let count = frame
                    .batches
                    .iter()
                    .filter(|batch| batch.texture.is_none())
                    .flat_map(|batch| &batch.vertices)
                    .filter(|v| v.color == expected)
                    .count();
                assert!(count > 48, "{id}: visible orbit was omitted ({count} vertices)");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn solar_overview_labels_major_planets() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::solar_overview_labels_major_planets", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("solar-system", &world).unwrap();
            let frame = prepare(&world, &camera, 1280, 800, None).unwrap();
            for id in ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"] {
                let anchor = frame.anchors.iter().find(|anchor| anchor.id == id).unwrap();
                assert!(anchor.label_visible, "{id} label is hidden in the solar-system overview");
                assert!(anchor.label_x >= 0.0 && anchor.label_x <= 1280.0, "{id} label_x off screen: {}", anchor.label_x);
                assert!(anchor.label_y >= 0.0 && anchor.label_y <= 800.0, "{id} label_y off screen: {}", anchor.label_y);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn solar_overview_shows_complete_planet_paths_at_the_sample_epoch() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::solar_overview_shows_complete_planet_paths_at_the_sample_epoch", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("solar-system", &world).unwrap();
            let frame = prepare(&world, &camera, 1200, 800, None).unwrap();
            for body in ["Mercury", "Venus", "Earth", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune"] {
                assert!(
                    !frame.notes.iter().any(|note| note.contains(body) && note.contains("orbit preview incomplete")),
                    "{body}: {:?}",
                    frame.notes
                );
            }
            for id in ["saturn", "uranus", "neptune"] {
                let expected = color(world.body(id).unwrap().color, 1.0);
                let vertices = frame
                    .batches
                    .iter()
                    .filter(|batch| batch.texture.is_none())
                    .flat_map(|batch| &batch.vertices)
                    .filter(|v| v.color == expected)
                    .count();
                assert!(vertices > 200, "{id} trajectory was truncated: {vertices} colored vertices");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn outer_planet_previews_stay_inside_the_model_near_2050() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::outer_planet_previews_stay_inside_the_model_near_2050", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.satellites.clear();
            scenario.epoch = stkcraft_time::utc_date(2049, 12, 1).and_then(stkcraft_time::Epoch::from_utc).unwrap();
            let world = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("solar-system", &world).unwrap();
            let frame = prepare(&world, &camera, 1200, 800, None).unwrap();
            for body in ["Saturn", "Uranus", "Neptune"] {
                assert!(
                    !frame.notes.iter().any(|note| note.contains(body) && note.contains("orbit preview incomplete")),
                    "{body}: {:?}",
                    frame.notes
                );
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn local_saturn_view_clips_its_heliocentric_orbit_to_the_screen() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::local_saturn_view_clips_its_heliocentric_orbit_to_the_screen", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("saturn", &world).unwrap();
            camera.distance_km = 30_000_000.0;
            let frame = prepare(&world, &camera, 1200, 800, None).unwrap();
            let orbit_color = color(world.body("saturn").unwrap().color, 1.0);
            let gold_track = frame
                .batches
                .iter()
                .filter(|batch| batch.texture.is_none())
                .flat_map(|batch| &batch.vertices)
                .filter(|vertex| vertex.color == orbit_color)
                .count();
            assert!(gold_track > 48, "the planet's orbit should remain visible when it intersects the view");
            for vertex in
                frame.batches.iter().filter(|batch| batch.texture.is_none()).flat_map(|batch| &batch.vertices).filter(|v| v.color == orbit_color)
            {
                let [x, y, _, w] = vertex.clip;
                assert!(w > 0.0 && (x / w).abs() <= 1.01 && (y / w).abs() <= 1.01, "orbit geometry escaped the view");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn saturn_focus_orbit_at_multiple_zoom_levels_renders() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::saturn_focus_orbit_at_multiple_zoom_levels_renders", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            for (label, distance) in [("wide", 5.5e9), ("medium", 3.0e7), ("near", 6.0e5)] {
                let mut camera = Camera3d::default();
                camera.focus("saturn", &world).unwrap();
                camera.distance_km = distance;
                let path = std::env::temp_dir().join(format!("stkcraft-saturn-focus-{label}.png"));
                crate::universe::render_png(&world, &camera, 1200, 800, None, &path).unwrap();
                assert_eq!(image::open(path).unwrap().to_rgba8().dimensions(), (1200, 800));
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn projected_orbit_tessellation_meets_pixel_tolerance_and_does_not_bridge_missing_data() {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::universe::geometry::projected_orbit_tessellation_meets_pixel_tolerance_and_does_not_bridge_missing_data",
            || stkcraft_trace::json!({}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let view = Camera3d::default().view(&world, 1200, 800).unwrap();
            let radius = view.distance * view.tan_half_fov * 1.5;
            let sample = |t: f64| {
                if (1.0..1.4).contains(&t) {
                    return None;
                }
                Some(view.target + view.right * (radius * t.cos()) + view.up * (radius * t.sin()))
            };
            let (segments, exhausted) = adaptive_trajectory(&view, 0.0, std::f64::consts::TAU, &sample);
            assert!(exhausted, "missing data must be reported");
            assert!(!segments.is_empty());
            for segment in segments {
                assert!(segment.end <= 1.0 || segment.start >= 1.4, "segment crosses unavailable interval");
                let middle = sample((segment.start + segment.end) * 0.5).unwrap();
                let error = projected_chord_error(&view, segment.first, middle, segment.last).unwrap();
                assert!(error <= 0.6, "screen-space error {error} pixels");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn saturn_rings_follow_the_equatorial_plane_and_documented_radii() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::saturn_rings_follow_the_equatorial_plane_and_documented_radii", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let saturn = world.body("saturn").unwrap();
            let rotation = saturn.body_to_icrf.unwrap();
            let mut camera = Camera3d::default();
            camera.focus("saturn", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            let view = frame.camera.as_ref().unwrap();
            for angle in (0..360).step_by(5) {
                let a = f64::from(angle).to_radians();
                let point = saturn.position + rotation.mul_vec(Vec3::new(136_780.0 * a.cos(), 136_780.0 * a.sin(), 0.0));
                let (x, y, _) = view.project(point).unwrap();
                assert!((10.0..790.0).contains(&x) && (10.0..590.0).contains(&y), "Saturn rings must fit the default view");
            }
            // NASA's C/B/A boundaries and Cassini gap, in kilometres from Saturn's centre.
            for radius in [74_658.0, 91_975.0, 117_507.0, 122_340.0, 136_780.0] {
                let expected = view.clip(saturn.position + rotation.mul_vec(Vec3::new(radius, 0.0, 0.0)));
                assert!(
                    frame
                        .batches
                        .iter()
                        .filter(|batch| batch.texture == Some("saturn-ring.png"))
                        .flat_map(|batch| &batch.vertices)
                        .any(|vertex| { vertex.clip.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-5) }),
                    "missing Saturn ring boundary at {radius} km"
                );
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn saturn_site_and_rendered_surface_share_the_reference_ellipsoid() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::saturn_site_and_rendered_surface_share_the_reference_ellipsoid", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility_on_body("SATURN-SITE", stkcraft_ephem::BodyId::Saturn, 35.0, 42.0, 0.0, None).unwrap();
            let world = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            let saturn = world.body("saturn").unwrap();
            assert_eq!(saturn.radii, Vec3::new(60_268.0, 60_268.0, 54_364.0));
            let site = world.objects.iter().find(|object| object.id == "SATURN-SITE").unwrap();
            let (surface_point, _) = surface(saturn, 35.0_f64.to_radians(), 42.0_f64.to_radians(), 0.0);
            assert!((site.position - surface_point).norm() < 1e-6);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn saturn_ring_texture_uses_radial_coordinates() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::saturn_ring_texture_uses_radial_coordinates", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("saturn", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            let rings = frame.batches.iter().find(|batch| batch.texture == Some("saturn-ring.png")).unwrap();
            assert!(rings.transparent);
            assert!(frame.batches.iter().skip_while(|batch| !batch.transparent).all(|batch| batch.transparent));
            assert!(rings.vertices.iter().all(|vertex| (0.0..=1.0).contains(&vertex.uv[0])));
            assert!(rings.vertices.iter().any(|vertex| vertex.uv[0] < 0.001));
            assert!(rings.vertices.iter().any(|vertex| vertex.uv[0] > 0.999));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn unknown_attitude_never_implies_a_surface_orientation() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::unknown_attitude_never_implies_a_surface_orientation", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let options = SceneOptions::new().with_body_position("titan", Vec3::new(1.0e8, 2.0e8, 0.0));
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &options).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("titan", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(!frame.batches.iter().any(|batch| batch.texture == Some("titan.jpg")));
            assert!(frame.notes.iter().any(|note| note.contains("Titan") && note.contains("attitude") && note.contains("unavailable")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn asymmetric_body_without_attitude_is_not_drawn_with_a_guessed_rotation() {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::universe::geometry::asymmetric_body_without_attitude_is_not_drawn_with_a_guessed_rotation",
            || stkcraft_trace::json!({}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let options = SceneOptions::new().with_body_position("titan", Vec3::new(1.0e8, 2.0e8, 0.0));
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &options).unwrap();
            let titan = world.bodies.iter_mut().find(|body| body.id == "titan").unwrap();
            assert!(titan.body_to_icrf.is_none());
            titan.radii.z *= 0.8;
            let error = prepare(&world, &Camera3d::default(), 800, 600, None).unwrap_err();
            assert!(error.to_string().contains("attitude required"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn kernel_body_never_receives_an_analytic_orbit_preview() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::kernel_body_never_receives_an_analytic_orbit_preview", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.bodies.retain(|body| matches!(body.id, "sun" | "mars"));
            world.objects.clear();
            world.paths.clear();
            let mut camera = Camera3d::default();
            camera.focus("sun", &world).unwrap();
            camera.distance_km = stkcraft_ephem::AU_KM * 7.0;
            let track_color = color(world.body("mars").unwrap().color, 1.0);
            let count_track =
                |frame: &PreparedFrame| frame.batches.iter().flat_map(|batch| &batch.vertices).filter(|vertex| vertex.color == track_color).count();
            let analytic = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(count_track(&analytic) > 48, "analytic Mars should have its preview orbit as well as its marker");
            world.bodies.iter_mut().find(|body| body.id == "mars").unwrap().quality = StateQuality::Kernel;
            world.notes.extend((0..8).map(|index| format!("other note {index}")));
            let kernel = prepare(&world, &camera, 800, 600, None).unwrap();
            assert_eq!(count_track(&kernel), 48, "only the Mars marker should remain when no kernel trajectory is available");
            assert!(kernel.notes.iter().take(5).any(|note| note.contains("Mars") && note.contains("orbit") && note.contains("unavailable")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn solar_overview_uses_one_world_and_camera_for_planet_anchors() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::solar_overview_uses_one_world_and_camera_for_planet_anchors", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("solar-system", &world).unwrap();
            let frame = prepare(&world, &camera, 1000, 700, None).unwrap();
            let view = frame.camera.as_ref().unwrap();
            for id in ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"] {
                let body = world.body(id).unwrap();
                let anchor = frame.anchors.iter().find(|anchor| anchor.id == id).unwrap();
                let (x, y, _) = view.project(body.position).unwrap();
                assert!((f64::from(anchor.x) - x).abs() < 0.001, "{id} anchor x");
                assert!((f64::from(anchor.y) - y).abs() < 0.001, "{id} anchor y");
                assert!((0.0..1000.0).contains(&x) && (0.0..700.0).contains(&y), "{id} is outside the overview");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn missing_surface_textures_are_identified_in_the_view() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::missing_surface_textures_are_identified_in_the_view", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let options = SceneOptions::new().with_body_position("pluto", Vec3::new(1.0e8, 2.0e8, 0.0));
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &options).unwrap();
            world.bodies.iter_mut().find(|body| body.id == "pluto").unwrap().body_to_icrf = Some(stkcraft_math::Mat3::IDENTITY);
            let mut camera = Camera3d::default();
            camera.focus("pluto", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(frame.notes.iter().any(|note| note.contains("surface texture unavailable")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn galactic_overview_has_no_sky_and_uses_solar_colour() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::galactic_overview_has_no_sky_and_uses_solar_colour", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("milky-way", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(!frame.batches.iter().any(|batch| batch.texture == Some("milkyway.jpg")), "galaxy exterior must have a black background");
            let solar = frame.anchors.iter().find(|a| a.id == "solar-system").unwrap();
            assert_eq!(solar.color, world.body("sun").unwrap().color);
            let near = prepare(&world, &Camera3d::default(), 800, 600, None).unwrap();
            assert!(near.batches.iter().any(|batch| batch.texture == Some("milkyway.jpg")), "near-Earth view retains the directional sky");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn galaxy_references_are_names_only_and_do_not_leak_into_near_views() {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::universe::geometry::galaxy_references_are_names_only_and_do_not_leak_into_near_views",
            || stkcraft_trace::json!({}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("milky-way", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            for name in ["Andromeda (M31)", "Triangulum (M33)", "Orion Nebula (M42)", "Eagle Nebula (M16)", "Lagoon Nebula (M8)"] {
                assert!(frame.reference_labels.iter().any(|label| label.text == name));
                assert!(!frame.anchors.iter().any(|anchor| anchor.label == name));
            }
            assert!(prepare(&world, &Camera3d::default(), 800, 600, None).unwrap().reference_labels.is_empty());
            let narrow = prepare(&world, &camera, 360, 300, None).unwrap();
            assert_eq!(narrow.reference_labels.len(), frame.reference_labels.len());
            assert!(narrow.reference_labels.iter().all(|label| label.x == 20.0 && label.y < 300.0));
            // Focusing the galaxy must not restore the sky when zooming into its image.
            camera.distance_km = 1e13;
            let close = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(!close.batches.iter().any(|batch| batch.texture == Some("milkyway.jpg")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn galaxy_uses_supplied_image_in_the_world_plane() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::galaxy_uses_supplied_image_in_the_world_plane", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let mut camera = Camera3d::default();
            camera.focus("milky-way", &world).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            let image = frame.batches.iter().find(|batch| batch.texture == Some("milky_way.png")).expect("user galaxy image");
            assert_eq!(image.vertices.len(), 6, "one textured world plane replaces procedural spiral strokes");
            assert!(image.vertices.iter().all(|vertex| vertex.color == [1.0; 4]));
            assert!(frame.anchors.iter().any(|anchor| anchor.id == "solar-system"));
            camera.orbit(45.0, 20.0);
            let rotated = prepare(&world, &camera, 800, 600, None).unwrap();
            let other = rotated.batches.iter().find(|batch| batch.texture == Some("milky_way.png")).unwrap();
            assert_ne!(image.vertices[0].clip, other.vertices[0].clip);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn kernel_relative_spacecraft_composes_with_the_resolved_host() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::kernel_relative_spacecraft_composes_with_the_resolved_host", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.satellites[0].orbit_source = stkcraft_scenario::OrbitSource::Spk(-1001);
            let name = scenario.satellites[0].name.clone();
            let shift = Vec3::new(10_000.0, 20_000.0, 30_000.0);
            let offset = Vec3::new(7000.0, 50.0, -10.0);
            let options = SceneOptions::new().with_body_position("earth", shift);
            let objects = |object: &str, frame, minutes| {
                if object == name {
                    Ok(stkcraft_scenario::ObjectState {
                        position: shift + offset,
                        velocity: Vec3::ZERO,
                        frame,
                        body: scenario.central_body,
                        parent_body: stkcraft_ephem::BodyId::Earth,
                    })
                } else {
                    scenario.object_state(object, frame, minutes)
                }
            };
            let hosts = |body, minutes| if body == stkcraft_ephem::BodyId::Earth { Ok(shift) } else { scenario.body_origin_icrf(body, minutes) };
            let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &options, &objects, &hosts).unwrap();
            assert!((world.objects.iter().find(|o| o.id == name).unwrap().position - shift - offset).norm() < 1e-9);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_selected_kernel_never_silently_uses_another_trajectory() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::missing_selected_kernel_never_silently_uses_another_trajectory", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.satellites[0].orbit_source = stkcraft_scenario::OrbitSource::Spk(-1001);
            let name = scenario.satellites[0].name.clone();
            let world = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            assert!(!world.objects.iter().any(|o| o.id == name));
            assert!(world.notes.iter().any(|note| note.contains(&name) && note.contains("SPK")));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn visible_crescent_is_pickable_when_its_center_is_occluded() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::visible_crescent_is_pickable_when_its_center_is_occluded", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            world.bodies.retain(|body| matches!(body.id, "earth" | "moon" | "sun"));
            world.objects.clear();
            world.paths.clear();
            for body in world.bodies.iter_mut().filter(|body| body.id != "sun") {
                body.radii = Vec3::new(1.0, 1.0, 1.0);
                body.body_to_icrf = Some(stkcraft_math::Mat3::IDENTITY);
                body.position = Vec3::ZERO;
            }
            let mut camera = Camera3d::default();
            camera.focus("earth", &world).unwrap();
            let view = camera.view(&world, 800, 600).unwrap();
            let moon = world.bodies.iter_mut().find(|body| body.id == "moon").unwrap();
            moon.position = view.target + view.forward + view.right * 0.8;
            let edge = moon.position + view.right * 0.9;
            let (x, y, _) = view.project(edge).unwrap();
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(!frame.anchors.iter().find(|a| a.id == "moon").unwrap().label_visible);
            assert_eq!(frame.pick(x as f32, y as f32).unwrap().id, "moon");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn resolved_host_moves_attached_objects_but_does_not_shift_analytic_moon() {
        let __trace = stkcraft_trace::begin(
            "crates::render::src::universe::geometry::resolved_host_moves_attached_objects_but_does_not_shift_analytic_moon",
            || stkcraft_trace::json!({}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let base = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            let shift = Vec3::new(10_000.0, 20_000.0, 30_000.0);
            let options = SceneOptions::new().with_body_position("earth", shift);
            let objects = |name: &str, frame, minutes| {
                let mut state = scenario.object_state(name, frame, minutes)?;
                if state.parent_body == stkcraft_ephem::BodyId::Earth {
                    state.position = state.position + shift;
                }
                Ok(state)
            };
            let hosts = |body, minutes| if body == stkcraft_ephem::BodyId::Earth { Ok(shift) } else { scenario.body_origin_icrf(body, minutes) };
            let moved = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &options, &objects, &hosts).unwrap();
            let a = &base.objects[0];
            let b = moved.objects.iter().find(|o| o.id == a.id).unwrap();
            assert!((b.position - a.position - shift).norm() < 1e-6, "hosted mission objects detached from kernel center");
            assert!(moved.body("moon").is_none(), "an analytic Moon cannot be attached to a kernel Earth without a coordinate-scale contract");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn world_sensor_fov_is_physical_geometry() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::world_sensor_fov_is_physical_geometry", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility("Site", 0.0, 0.0, 0.0, None).unwrap();
            let base = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            scenario.add_sensor("Cone", "Site", 15.0, 0.0, 90.0, None).unwrap();
            let world = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            assert!(world.paths.len() > base.paths.len(), "sensor volume must use depth-tested world geometry");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rectangular_sensor_tracks_the_resolved_target_in_world_space() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::rectangular_sensor_tracks_the_resolved_target_in_world_space", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility("Site", 0.0, 0.0, 0.0, None).unwrap();
            scenario.add_target("Target", 10.0, 20.0, 0.0, None).unwrap();
            let color = [241, 12, 73];
            scenario
                .add_sensor_with_fov(
                    "Rect",
                    "Site",
                    stkcraft_scenario::SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 10.0 },
                    stkcraft_scenario::Boresight::Tracking { target: "Target".into() },
                    Some(color),
                )
                .unwrap();
            let world = crate::universe::scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
            let site = world.objects.iter().find(|object| object.id == "Site").unwrap().position;
            let target = world.objects.iter().find(|object| object.id == "Target").unwrap().position;
            let paths: Vec<_> = world.paths.iter().filter(|path| path.color == color).collect();
            let axis = paths.iter().find(|path| path.points.len() == 2).unwrap();
            let direction = (axis.points[1] - axis.points[0]).normalized().unwrap();
            assert!((direction - (target - site).normalized().unwrap()).norm() < 1e-12);
            assert!(paths.iter().any(|path| path.points.len() == 5), "rectangular FOV has four corners and closes");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn planet_occludes_back_objects_but_not_front_objects() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::geometry::planet_occludes_back_objects_but_not_front_objects", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let view = Camera3d::default().view(&world, 800, 600).unwrap();
            let earth = world.body("earth").unwrap();
            assert!(!visible(&world, &view, earth.position + view.forward * 8000.0, None));
            assert!(visible(&world, &view, earth.position - view.forward * 8000.0, None));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn earth_surface_and_grid_share_wgs84() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::geometry::earth_surface_and_grid_share_wgs84", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let earth = world.body("earth").unwrap();
            for (lat, lon) in [(0.0_f64, 0.0_f64), (45.0, 90.0), (-33.0, 155.0), (90.0, 0.0)] {
                let (p, _) = surface(earth, lat.to_radians(), lon.to_radians(), 0.0);
                let expected = earth.body_to_icrf.unwrap().mul_vec(stkcraft_frames::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0));
                assert!((p - earth.position - expected).norm() < 1e-7);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn selection_and_depth_share_rendered_objects() {
        let __trace =
            stkcraft_trace::begin(
                "crates::render::src::universe::geometry::selection_and_depth_share_rendered_objects",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut world = crate::universe::scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
            let camera = Camera3d::default();
            let view = camera.view(&world, 800, 600).unwrap();
            let mut spacecraft = world.objects.iter().find(|o| o.kind == AnchorKind::Satellite).unwrap().clone();
            spacecraft.position = view.target - view.forward * 7000.0;
            world.objects = vec![spacecraft];
            let frame = prepare(&world, &camera, 800, 600, None).unwrap();
            assert!(frame.anchors.iter().any(|a| a.kind == AnchorKind::Satellite));
            for anchor in frame.anchors.iter().filter(|a| a.kind == AnchorKind::Satellite) {
                assert_eq!(frame.pick(anchor.x, anchor.y).unwrap().id, anchor.id);
            }
            assert!(frame.batches.iter().map(|b| b.vertices.len()).sum::<usize>() < MAX_VERTICES);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
