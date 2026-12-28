//! A bounded, one-epoch snapshot, independent of GUI state and GPU resources.
use super::{StateQuality, UniverseError};
use crate::SceneOptions;
use stkcraft_ephem::{BodyCatalog, BodyFrame};
use stkcraft_math::{Mat3, Vec3};
use stkcraft_scenario::{Propagator, Scenario, ScenarioError, StateResolver, resolve_for_body};

pub use stkcraft_ephem::AU_KM as AU;
pub const LIGHT_YEAR_KM: f64 = 9.460_730_472_580_8e12;
// Structural overview only, not a galactic dynamics model. Sources: ESA Guide to our
// galaxy (~100000 ly disc diameter), GRAVITY 2019 DOI 10.1051/0004-6361/201935656 (R0=8178 pc).
pub const GALAXY_RADIUS: f64 = 50_000.0 * LIGHT_YEAR_KM;
pub const SOLAR_GALACTIC_RADIUS: f64 = 8178.0 * 3.085_677_581_491_367e13;

#[derive(Clone, Debug)]
pub struct WorldBody {
    pub id: &'static str,
    pub name: &'static str,
    pub parent: Option<&'static str>,
    pub position: Vec3,
    pub radii: Vec3,
    /// Body-fixed to ICRF rotation, absent when no attitude model is available.
    pub body_to_icrf: Option<Mat3>,
    pub quality: StateQuality,
    pub color: [u8; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorKind {
    Body,
    Satellite,
    Facility,
    Target,
    Sensor,
    System,
}
#[derive(Clone, Debug)]
pub struct WorldObject {
    pub id: String,
    pub parent: String,
    pub position: Vec3,
    pub color: [u8; 3],
    pub kind: AnchorKind,
}
#[derive(Clone, Debug)]
pub struct Path3d {
    pub points: Vec<Vec3>,
    pub color: [u8; 3],
    pub width: f32,
    /// Present only for a trajectory about a specific host.
    pub host_id: Option<String>,
    pub object_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct WorldSnapshot {
    pub eop: stkcraft_frames::Eop,
    /// EOP policy class of the scenario this snapshot was built from (`Scenario::eop_source`); views,
    /// exports and screenshots label `zero_default`.
    pub eop_source: &'static str,
    /// Source and quality of the Earth rotation at this instant only.
    pub orientation: stkcraft_scenario::OrientationAt,
    /// Exact TAI instant of this snapshot; frames rotations use it directly.
    pub time: stkcraft_time::Epoch,
    pub epoch_et: Option<f64>,
    pub bodies: Vec<WorldBody>,
    pub objects: Vec<WorldObject>,
    /// Requested, visible mission objects without a usable state at the displayed instant.
    pub unresolved_objects: usize,
    pub paths: Vec<Path3d>,
    /// Validated, source-tagged host-relative samples shared with the 2D view.
    pub body_trajectories: Vec<stkcraft_ephem::trajectory::BodyTrajectory>,
    /// Verified GM identities for element tracks keyed by spacecraft name.
    pub orbit_gm_sources: std::collections::HashMap<String, stkcraft_scenario::GmBinding>,
    /// Unavailable scene content and its machine-readable reason.
    pub notices: Vec<crate::SceneNotice>,
    pub notes: Vec<String>,
}
/// Geocentric ICRF host position at minutes after the scenario epoch.
pub type HostPositionResolver<'a> = dyn Fn(stkcraft_ephem::BodyId, f64) -> Result<Vec3, ScenarioError> + 'a;

fn check_host_position(
    world: &WorldSnapshot,
    hosts: &HostPositionResolver<'_>,
    body: stkcraft_ephem::BodyId,
    minutes: f64,
) -> Result<(), ScenarioError> {
    let result = (|| {
        let expected = hosts(body, minutes)?;
        let displayed =
            world.body(body.catalog_id()).ok_or_else(|| ScenarioError::InvalidValue(format!("{} host position unavailable", body.name())))?.position;
        // Do not attach an otherwise valid state to a body resolved from another source.
        if !super::camera::finite(expected) || !super::camera::finite(displayed) || (expected - displayed).norm() > 1e-6 {
            return Err(ScenarioError::InvalidValue(format!("{} host position differs from mission state", body.name())));
        }
        Ok(())
    })();
    stkcraft_trace::function_result("render::check_host_position", || {
        stkcraft_trace::json!({"input":{"naif_id":body.naif_id(),"catalog_id":body.catalog_id(),"minutes":minutes,
           "time_scale":"TAI","frame":"ICRF","origin":"geocentric","tolerance_km":1e-6,"source":"mission_host"},
           "output":{"matched":result.is_ok()},"error":result.is_err()})
    });
    result
}

impl WorldSnapshot {
    /// Consume geocentric ICRF mission and host states supplied by the session.
    pub fn build_with_resolvers(
        scenario: &Scenario,
        minutes: f64,
        options: &SceneOptions,
        objects: &StateResolver<'_>,
        hosts: &HostPositionResolver<'_>,
    ) -> Result<Self, UniverseError> {
        let frame = stkcraft_frames::Frame::Icrf;
        let finish = |response: Result<Self, UniverseError>| {
            stkcraft_trace::function_result("render::WorldSnapshot::build_with_resolvers", || {
                stkcraft_trace::json!({"input":{"minutes":minutes,"time_scale":"TAI","frame":frame.as_str(),"origin":"geocentric","units":"km",
                    "objects":scenario.total_objects(),"hidden":options.hidden_objects.len(),"eop":scenario.eop_source(),"rotation":scenario.earth_rotation().model(),"site_axes":"BodyId::surface_axes_km"},
                    "output":response.as_ref().ok().map(|world|stkcraft_trace::json!({"objects":world.objects.len(),"paths":world.paths.len(),
                    "notes":world.notes.len(),"unresolved_objects":world.unresolved_objects,"epoch_tai":world.orientation.epoch_tai,"quality":world.orientation.quality})), "error":response.is_err()})
            });
            response
        };
        if !minutes.is_finite() {
            return finish(Err(UniverseError::Invalid("non-finite time".into())));
        }
        let epoch = match crate::time_at(scenario, minutes) {
            Ok(epoch) => epoch,
            Err(error) => return finish(Err(UniverseError::Invalid(error.to_string()))),
        };
        let time = epoch;
        let orientation = match scenario.orientation_at(epoch) {
            Ok(eop) => eop,
            Err(error) => return finish(Err(UniverseError::Invalid(error.to_string()))),
        };
        let eop = orientation.value.clone();
        let mut result = Self {
            eop: eop.clone(),
            eop_source: orientation.eop_source,
            orientation,
            time: epoch,
            epoch_et: options.epoch_et,
            bodies: Vec::new(),
            objects: Vec::new(),
            unresolved_objects: 0,
            paths: Vec::new(),
            body_trajectories: Vec::new(),
            orbit_gm_sources: std::collections::HashMap::new(),
            notices: Vec::new(),
            notes: Vec::new(),
        };
        let mut omitted = 0usize;
        for body in BodyCatalog::all() {
            let state = match body_position(body.id, time, options, 0) {
                Ok(state) => state,
                Err(BodyPositionUnavailable::MixedScale(parent)) => {
                    result.notices.push(crate::SceneNotice::IncompatibleAnalyticBody { body_id: body.id, kernel_parent_id: parent });
                    continue;
                }
                Err(BodyPositionUnavailable::KernelUncovered(kernel_body_id)) => {
                    result.notices.push(crate::SceneNotice::KernelStateUnavailable { body_id: body.id, kernel_body_id });
                    continue;
                }
                // Bodies with no sourced model (no kernel, no analytic ephemeris) are counted in the trace.
                Err(BodyPositionUnavailable::Missing) => {
                    omitted += 1;
                    continue;
                }
            };
            if !super::camera::finite(state.position_km) {
                omitted += 1;
                continue;
            }
            let body_to_icrf = if body.id == "earth" {
                match result.orientation.rotation.matrix(epoch, &eop) {
                    Ok(matrix) => Some(matrix.transpose()),
                    Err(error) => return finish(Err(UniverseError::Invalid(error.to_string()))),
                }
            } else {
                body.body_id().and_then(|id| BodyFrame::body_fixed(id).rotation_from_icrf(time).ok()).map(Mat3::transpose)
            };
            let (equatorial, polar) = body.body_id().map(|id| id.surface_axes_km()).unwrap_or((body.radius_km, body.radius_km));
            result.bodies.push(WorldBody {
                id: body.id,
                name: body.name,
                parent: body.parent,
                position: state.position_km,
                radii: Vec3::new(equatorial, equatorial, polar),
                body_to_icrf,
                quality: state.quality,
                color: crate::body_style(body.id).map(|s| s.color).unwrap_or([170, 180, 195]),
            });
        }
        trace_scene_bodies(&result, epoch, omitted);
        for trajectories in &options.body_trajectories {
            add_body_trajectories(&mut result, trajectories);
        }
        let visible = |name: &str| !options.hidden_objects.contains(name);
        let object_count = scenario
            .satellites
            .iter()
            .map(|o| &o.name)
            .chain(scenario.facilities.iter().map(|o| &o.name))
            .chain(scenario.targets.iter().map(|o| &o.name))
            .chain(scenario.sensors.iter().map(|o| &o.name))
            .filter(|name| visible(name))
            .take(4097)
            .count();
        if object_count > 4096 {
            return finish(Err(UniverseError::Invalid("scene object limit is 4096".into())));
        }
        let resolve = |name: &str, host, t| resolve_for_body(scenario, objects, name, frame, t, host);
        for sat in scenario.satellites.iter().filter(|sat| visible(&sat.name)) {
            let position = match check_host_position(&result, hosts, sat.body, minutes).and_then(|()| resolve(&sat.name, sat.body, minutes)) {
                Ok(state) => Some(state.position),
                Err(error) => {
                    result.notes.push(format!("{}: {error}", sat.name));
                    None
                }
            };
            if let Some(position) = position {
                result.objects.push(WorldObject {
                    id: sat.name.clone(),
                    parent: sat.body.catalog_id().to_owned(),
                    position,
                    color: sat.color,
                    kind: AnchorKind::Satellite,
                });
            }
            if position.is_none() {
                continue;
            }
            if sat.orbit_source.spk_target().is_some() {
                continue;
            }
            if let Some(source) = sat.orbit_source.oem() {
                // A sampled ephemeris has no period: draw its whole coverage inside the scenario span
                // about the host's current position, one path per run between gaps without data.
                match crate::oem_track_minutes(scenario, source) {
                    Ok(times) => {
                        let host_now = result.body(sat.body.catalog_id()).map(|b| b.position);
                        let (mut runs, mut run, mut failed) = (Vec::new(), Vec::new(), 0_usize);
                        let mut previous = None;
                        let mut discrete = false;
                        for t in times {
                            let point = resolve(&sat.name, sat.body, t).ok().and_then(|state| {
                                let then = hosts(sat.body, t).ok()?;
                                let point = state.position - then + host_now?;
                                (super::camera::finite(then) && super::camera::finite(point)).then_some((point, state.identity.oem_sample))
                            });
                            match point {
                                Some((point, sample)) => {
                                    discrete |= sample.is_none_or(|s| s.model.is_none());
                                    crate::push_oem_sample(&mut runs, &mut run, &mut previous, point, sample);
                                }
                                None => {
                                    failed += 1;
                                    if !run.is_empty() {
                                        runs.push(std::mem::take(&mut run));
                                    }
                                }
                            }
                        }
                        if !run.is_empty() {
                            runs.push(run);
                        }
                        if discrete {
                            result.notes.push(format!("{}: OEM path excludes samples without interpolation", sat.name));
                        }
                        if runs.is_empty() && !discrete {
                            result.notes.push(format!("{}: OEM path unavailable: no state inside the coverage", sat.name));
                        } else if failed > 0 {
                            result.notes.push(format!("{}: OEM path has gaps without data", sat.name));
                        }
                        for points in runs.into_iter().filter(|run| run.len() > 1) {
                            if result.paths.len() >= 128 {
                                break;
                            }
                            result.paths.push(Path3d {
                                points,
                                color: sat.color,
                                width: 1.7,
                                host_id: Some(sat.body.catalog_id().to_owned()),
                                object_id: Some(sat.name.clone()),
                            });
                        }
                    }
                    Err("no_overlap") => result.notes.push(format!("{}: OEM path outside the scenario time span", sat.name)),
                    Err(class) => result.notes.push(format!("{}: OEM path unavailable: {class}", sat.name)),
                }
                continue;
            }
            if result.paths.len() >= 128 {
                continue;
            }
            let period = match (sat.orbit_source.tle(), options.orbit_periods_minutes.get(&sat.name)) {
                (Some(tle), _) => tle.period_minutes(),
                (None, Some(period)) => *period,
                (None, None) => {
                    result.notes.push(format!("{}: track unavailable without verified host GM", sat.name));
                    continue;
                }
            };
            if !period.is_finite() || period <= 0.0 {
                continue;
            }
            let samples = if sat.orbit_source.tle_model().is_some_and(|(propagator, _)| propagator == Propagator::Hpop) { 48 } else { 180 };
            let mut points = Vec::new();
            let host_now = result.body(sat.body.catalog_id()).map(|b| b.position);
            for i in 0..=samples {
                let sample_minutes = minutes + period * f64::from(i) / f64::from(samples);
                let state = resolve(&sat.name, sat.body, sample_minutes);
                if let Ok(state) = state {
                    // Plot an osculating track about the host at this frame's epoch; never
                    // translate the host twice or mix sample epochs in a surface transform.
                    let host_then = hosts(sat.body, sample_minutes).ok();
                    if let (Some(now), Some(then)) = (host_now, host_then)
                        && super::camera::finite(then)
                    {
                        let point = state.position - then + now;
                        if super::camera::finite(point) {
                            points.push(point);
                        }
                    }
                }
            }
            if points.len() != samples as usize + 1 {
                result.notes.push(format!("{}: track state unavailable", sat.name));
            } else if points.len() > 1 {
                if let Some(source) = options.orbit_gm_sources.get(&sat.name) {
                    result.orbit_gm_sources.insert(sat.name.clone(), source.clone());
                    result
                        .notes
                        .push(format!("{}: two-body orbit, no perturbations; user-supplied {} SHA-256 {}", sat.name, source.variable, source.sha256));
                }
                result.paths.push(Path3d {
                    points,
                    color: sat.color,
                    width: 1.7,
                    host_id: Some(sat.body.catalog_id().to_owned()),
                    object_id: Some(sat.name.clone()),
                });
            }
        }
        for (name, body, color, kind) in scenario
            .facilities
            .iter()
            .map(|o| (&o.name, o.body, o.color, AnchorKind::Facility))
            .chain(scenario.targets.iter().map(|o| (&o.name, o.body, o.color, AnchorKind::Target)))
            .filter(|(name, ..)| visible(name))
        {
            let state = check_host_position(&result, hosts, body, minutes).and_then(|()| resolve(name, body, minutes));
            match state {
                Ok(state) => {
                    result.objects.push(WorldObject { id: name.clone(), parent: body.catalog_id().to_owned(), position: state.position, color, kind })
                }
                Err(error) => result.notes.push(format!("{name}: {error}")),
            }
        }
        for sensor in scenario.sensors.iter().filter(|sensor| visible(&sensor.name)) {
            let Some(parent) = result.objects.iter().find(|o| o.id == sensor.parent) else {
                continue;
            };
            // A sensor has its own identity even when it shares its mount's position.
            let state = scenario.state_identity(&sensor.name, minutes).and_then(|expected| resolve(&sensor.name, expected.parent_body, minutes));
            match state {
                Ok(state) if state.position == parent.position => result.objects.push(WorldObject {
                    id: sensor.name.clone(),
                    parent: parent.parent.clone(),
                    position: state.position,
                    color: sensor.color,
                    kind: AnchorKind::Sensor,
                }),
                Ok(_) => result.notes.push(format!("{}: sensor position differs from its mount", sensor.name)),
                Err(error) => result.notes.push(format!("{}: {error}", sensor.name)),
            }
        }
        result.unresolved_objects = object_count.saturating_sub(result.objects.len());
        add_sensor_paths(&mut result, scenario, minutes, objects);
        if options.body_positions.is_empty() {
            result.notes.push("Analytic ephemerides; bodies without sourced states are unavailable".into());
        }
        finish(Ok(result))
    }
    pub fn add_access(&mut self, from: &str, to: &str, color: [u8; 3]) -> Result<(), UniverseError> {
        let a =
            self.objects.iter().find(|o| o.id == from).ok_or_else(|| UniverseError::Invalid(format!("access endpoint {from} unavailable")))?.position;
        let b = self.objects.iter().find(|o| o.id == to).ok_or_else(|| UniverseError::Invalid(format!("access endpoint {to} unavailable")))?.position;
        self.paths.push(Path3d { points: vec![a, b], color, width: 2.0, host_id: None, object_id: None });
        Ok(())
    }
    pub fn body(&self, id: &str) -> Option<&WorldBody> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// Catalog ids drawn from the analytic ephemeris (accuracy unverified) beside kernel bodies.
    /// Empty when no body is kernel-backed (the labelled all-analytic scene); Earth is the exact
    /// geocentric origin, not an analytic estimate, and is never listed.
    pub fn analytic_body_ids(&self) -> Vec<&'static str> {
        if !self.bodies.iter().any(|body| body.quality == StateQuality::Kernel) {
            return Vec::new();
        }
        self.bodies.iter().filter(|body| body.quality == StateQuality::Analytic && body.id != "earth").map(|body| body.id).collect()
    }
    pub fn focus(&self, id: &str) -> Result<(Vec3, f64), UniverseError> {
        if id == "milky-way" {
            return Ok((galactic_center(), GALAXY_RADIUS));
        }
        if id == "solar-system" {
            return self
                .body("sun")
                .map(|b| (b.position, 20.0 * AU))
                .ok_or_else(|| UniverseError::Invalid("solar-system ephemeris unavailable".into()));
        }
        if let Some(body) = self.body(id) {
            return Ok((body.position, body.radii.x));
        }
        if let Some(object) = self.objects.iter().find(|o| o.id == id) {
            return Ok((object.position, 100.0));
        }
        Err(UniverseError::Invalid(format!("{id}: no ephemeris available")))
    }
}

/// Draw the engine's body trajectories about one host into the world. A trajectory whose body or
/// host is not in the world (it has no kernel state at the epoch) is never dropped silently: it gets
/// a note, and so does every body the engine could not sample because a loaded SPK describes it but
/// gives no state at the epoch (`uncovered_at_epoch`). DEBUG contract `render::add_body_trajectories`:
/// the host catalog id and trajectory/unavailable counts in; drawn trajectories, paths, trajectories
/// whose body or host is missing and notes added out.
fn add_body_trajectories(world: &mut WorldSnapshot, trajectories: &stkcraft_ephem::trajectory::BodyTrajectories) {
    let (notes_before, paths_before, drawn_before) = (world.notes.len(), world.paths.len(), world.body_trajectories.len());
    let missing = add_body_trajectories_untraced(world, trajectories);
    stkcraft_trace::function_result("render::add_body_trajectories", || {
        let uncovered = trajectories.unavailable.iter().filter(|item| item.reason_class == "uncovered_at_epoch").count();
        stkcraft_trace::json!({
            "input": {"host": trajectories.host_id, "trajectories": trajectories.trajectories.len(),
                "unavailable": trajectories.unavailable.len(), "uncovered_at_epoch": uncovered},
            "output": {"drawn": world.body_trajectories.len().saturating_sub(drawn_before), "paths": world.paths.len().saturating_sub(paths_before),
                "missing_body_or_host": missing, "notes": world.notes.len().saturating_sub(notes_before)},
        })
    });
}

/// Returns the number of trajectories whose body or host is not in the world.
fn add_body_trajectories_untraced(world: &mut WorldSnapshot, trajectories: &stkcraft_ephem::trajectory::BodyTrajectories) -> usize {
    const MAX_TRAJECTORIES: usize = 256;
    const MAX_SAMPLES: usize = 8193;
    let Some(epoch_et) = world.epoch_et.filter(|value| value.is_finite()) else {
        world.notes.push("SPK trajectories unavailable: invalid scene time".into());
        return 0;
    };
    if !trajectories.epoch_et.is_finite() || (trajectories.epoch_et - epoch_et).abs() > 1e-5 || trajectories.trajectories.len() > MAX_TRAJECTORIES {
        world.notes.push("SPK trajectories unavailable: epoch or count mismatch".into());
        return 0;
    }
    let mut missing = 0usize;
    for trajectory in &trajectories.trajectories {
        let Some(body) = world.body(&trajectory.body_id).cloned() else {
            world.notes.push(format!("{}: SPK trajectory not drawn (body has no kernel state at the epoch)", trajectory.body_id));
            missing += 1;
            continue;
        };
        let Some(host) = world.body(&trajectory.host_id).cloned() else {
            world
                .notes
                .push(format!("{}: SPK trajectory not drawn (host {} has no kernel state at the epoch)", trajectory.body_id, trajectory.host_id));
            missing += 1;
            continue;
        };
        if trajectory.host_id != trajectories.host_id
            || body.parent != Some(host.id)
            || body.quality != StateQuality::Kernel
            || host.quality != StateQuality::Kernel
            || !trajectory.epoch_et.is_finite()
            || (trajectory.epoch_et - epoch_et).abs() > 1e-5
            || !trajectory.start_et.is_finite()
            || !trajectory.stop_et.is_finite()
            || trajectory.start_et > epoch_et
            || trajectory.stop_et < epoch_et
            || trajectory.samples.len() < 2
            || trajectory.samples.len() > MAX_SAMPLES
            || trajectory.sources.is_empty()
        {
            world.notes.push(format!("{}: SPK trajectory unavailable (invalid source or host)", trajectory.body_id));
            continue;
        }
        let mut previous = f64::NEG_INFINITY;
        let mut current = None;
        let mut valid = true;
        if trajectory.samples.first().is_none_or(|sample| (sample.et - trajectory.start_et).abs() > 1e-5)
            || trajectory.samples.last().is_none_or(|sample| (sample.et - trajectory.stop_et).abs() > 1e-5)
        {
            valid = false;
        }
        for sample in &trajectory.samples {
            if !sample.et.is_finite() || sample.et <= previous || sample.position_km.is_some_and(|p| !super::camera::finite(p)) {
                valid = false;
                break;
            }
            if (sample.et - epoch_et).abs() <= 1e-5 {
                current = sample.position_km;
            }
            previous = sample.et;
        }
        let relative = body.position - host.position;
        let tolerance = 1e-3_f64.max(relative.norm() * 1e-10);
        if !valid || current.is_none_or(|position| (position - relative).norm() > tolerance) {
            world.notes.push(format!("{}: SPK trajectory unavailable (epoch or state mismatch)", trajectory.body_id));
            continue;
        }
        let host_position = host.position;
        let orbit_color = if BodyCatalog::get(body.id).is_some_and(|spec| spec.is_planet()) { body.color } else { [93, 142, 168] };
        let paths_before = world.paths.len();
        let mut part = Vec::new();
        for sample in &trajectory.samples {
            if let Some(position) = sample.position_km {
                let absolute = host_position + position;
                if super::camera::finite(absolute) {
                    part.push(absolute);
                    continue;
                }
            }
            if part.len() > 1 {
                world.paths.push(Path3d {
                    points: std::mem::take(&mut part),
                    color: orbit_color,
                    width: 1.0,
                    host_id: Some(trajectory.host_id.clone()),
                    object_id: Some(trajectory.body_id.clone()),
                });
            } else {
                part.clear();
            }
        }
        if part.len() > 1 {
            world.paths.push(Path3d {
                points: part,
                color: orbit_color,
                width: 1.0,
                host_id: Some(trajectory.host_id.clone()),
                object_id: Some(trajectory.body_id.clone()),
            });
        }
        if world.paths.len() == paths_before {
            world.notes.push(format!("{}: SPK trajectory unavailable (no continuous samples)", body.name));
            continue;
        }
        let source = trajectory
            .sources
            .iter()
            .filter_map(|name| std::path::Path::new(name).file_name())
            .filter_map(|name| name.to_str())
            .collect::<Vec<_>>()
            .join(", ");
        world.notes.push(format!("{}: SPK samples ET {:.0}–{:.0}; interval estimated; {source}", body.name, trajectory.start_et, trajectory.stop_et));
        world.body_trajectories.push(trajectory.clone());
    }
    for item in trajectories.unavailable.iter().filter(|item| item.reason_class == "uncovered_at_epoch") {
        world.notes.push(format!(
            "{}: SPK trajectory unavailable (no kernel state at the epoch; loaded SPK data describes it at other times or through another edge)",
            item.body_id
        ));
    }
    if !trajectories.unavailable.is_empty() {
        world.notes.push(format!("{} body trajectories unavailable", trajectories.unavailable.len()));
    }
    missing
}

fn add_sensor_paths(world: &mut WorldSnapshot, scenario: &Scenario, minutes: f64, objects: &StateResolver<'_>) {
    use stkcraft_frames::SensorAxes;
    use stkcraft_scenario::{Boresight, ObjectRef, SensorFov};
    let notes_before = world.notes.len();
    let paths_before = world.paths.len();
    let mut geodetic_axes = 0;
    let mut nadir_axes = 0;
    for sensor in &scenario.sensors {
        // A hidden or rejected sensor must not leave its cone in the scene.
        if !world.objects.iter().any(|o| o.kind == AnchorKind::Sensor && o.id == sensor.name) {
            continue;
        }
        let Some(parent) = world.objects.iter().find(|o| o.id == sensor.parent).cloned() else {
            continue;
        };
        let Some(body) = world.body(&parent.parent).cloned() else {
            continue;
        };
        let Ok(links) = scenario.bound_sensor_links(sensor) else {
            world.notes.push(format!("{}: invalid sensor links", sensor.name));
            continue;
        };
        // A hidden target must not leave its pointing ray in an export.
        let tracked = links
            .tracking
            .and_then(|target| world.objects.iter().find(|o| o.id == target.name()).and_then(|o| (o.position - parent.position).normalized()));
        let (direction, transverse) = if let Some(rotation) = body.body_to_icrf {
            let mut local_angles = || {
                let fixed = rotation.transpose().mul_vec(parent.position - body.position);
                Some(match links.parent {
                    ObjectRef::Facility(s) => (s.lat_deg.to_radians(), s.lon_deg.to_radians()),
                    ObjectRef::Target(s) => (s.lat_deg.to_radians(), s.lon_deg.to_radians()),
                    _ if body.id == "earth" => {
                        let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(fixed);
                        geodetic_axes += 1;
                        (lat, lon)
                    }
                    _ => {
                        let angles = stkcraft_modules::latitudinal_km([fixed.x, fixed.y, fixed.z])?;
                        (angles.latitude_rad, angles.longitude_rad)
                    }
                })
            };
            let axes = match sensor.boresight {
                Boresight::Fixed { az_deg, el_deg } => {
                    local_angles().and_then(|(lat, lon)| SensorAxes::fixed(lat, lon, az_deg.to_radians(), el_deg.to_radians()))
                }
                Boresight::NadirEci | Boresight::NadirEcf => {
                    nadir_axes += 1;
                    scenario.nadir_sensor_axes(&sensor.name, minutes, objects).ok()
                }
                Boresight::Tracking { .. } => {
                    local_angles().zip(tracked).and_then(|((lat, lon), d)| SensorAxes::directed(lat, lon, rotation.transpose().mul_vec(d)))
                }
            };
            let Some(axes) = axes else {
                world.notes.push(format!("{}: sensor direction unavailable", sensor.name));
                continue;
            };
            (rotation.mul_vec(axes.boresight), axes.transverse.map(|(w, h)| (rotation.mul_vec(w), rotation.mul_vec(h))))
        } else if let Some(d) = tracked {
            // A tracked line of sight is still meaningful without body rotation.
            (d, None)
        } else {
            world.notes.insert(0, format!("{}: {} attitude unavailable for sensor", sensor.name, body.name));
            continue;
        };
        let length = (body.radii.x * 0.25).clamp(10.0, 5000.0);
        world.paths.push(Path3d {
            points: vec![parent.position, parent.position + direction * length],
            color: sensor.color,
            width: 1.,
            host_id: None,
            object_id: None,
        });
        let mut rim = Vec::new();
        match sensor.fov {
            SensorFov::Cone { half_angle_deg } => {
                let (u, v) = crate::perpendicular_basis(direction);
                let angle = half_angle_deg.to_radians();
                for i in 0..=32 {
                    let phase = std::f64::consts::TAU * f64::from(i) / 32.0;
                    rim.push(parent.position + (direction * angle.cos() + (u * phase.cos() + v * phase.sin()) * angle.sin()) * length);
                }
            }
            SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                let Some((u, v)) = transverse else {
                    world.notes.push(format!("{}: rectangular roll unavailable, showing boresight only", sensor.name));
                    continue;
                };
                // A finite forward projection has no corners at or beyond 90°.
                // Clamping these limits would draw an unrelated aperture.
                if half_width_deg >= 90. || half_height_deg >= 90. {
                    world.notes.push(format!("{}: rectangular half-angle at least 90 deg, showing boresight only", sensor.name));
                    continue;
                }
                let w = half_width_deg.to_radians().tan();
                let h = half_height_deg.to_radians().tan();
                for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                    if let Some(edge) = (direction + u * (x * w) + v * (y * h)).normalized() {
                        rim.push(parent.position + edge * length);
                    }
                }
            }
        }
        for i in (0..rim.len().saturating_sub(1)).step_by((rim.len() / 4).max(1)) {
            if let Some(point) = rim.get(i) {
                world.paths.push(Path3d { points: vec![parent.position, *point], color: sensor.color, width: 1.0, host_id: None, object_id: None });
            }
        }
        world.paths.push(Path3d { points: rim, color: sensor.color, width: 1.0, host_id: None, object_id: None });
    }
    stkcraft_trace::function_result("render::add_sensor_paths", || {
        stkcraft_trace::json!({"input":{"sensors":scenario.sensors.len(),"minutes":minutes,"epoch_tai":world.time.parts().ok(),"time_scale":"TAI",
            "frame":"icrf","units":"km","non_earth_angles":"stkcraft-geocalc","local_model":stkcraft_frames::SENSOR_AXES_MODEL,"nadir_model":stkcraft_frames::NADIR_AXES_MODEL},"output":{"paths":world.paths.len().saturating_sub(paths_before),"geodetic_spacecraft_axes":geodetic_axes,"nadir_axes":nadir_axes,"omission_notes":world.notes.len().saturating_sub(notes_before)}})
    });
}

pub(crate) fn galactic_center() -> Vec3 {
    Vec3::new(-SOLAR_GALACTIC_RADIUS, 0.0, 0.0)
}
enum BodyPositionUnavailable {
    Missing,
    MixedScale(&'static str),
    /// The body, or an ancestor below Earth, is kernel-described without a state at this epoch.
    KernelUncovered(&'static str),
}

/// DEBUG contract `render::scene_bodies`: scene epoch (TAI) in; per-source counts and catalog ids
/// out (kernel, analytic beside kernel bodies, Earth identity, hidden by notice, omitted). Only
/// catalog ids are recorded, never project object names.
fn trace_scene_bodies(world: &WorldSnapshot, epoch: stkcraft_time::Epoch, omitted: usize) {
    stkcraft_trace::function_result("render::scene_bodies", || {
        let count = |quality: StateQuality| world.bodies.iter().filter(|body| body.quality == quality && body.id != "earth").count();
        let hidden = |reason: &str| -> Vec<&'static str> {
            world.notices.iter().filter(|notice| notice.reason() == reason).map(|notice| notice.bodies().0).collect()
        };
        stkcraft_trace::json!({
            "input": {"epoch_tai": epoch.parts().ok(), "time_scale": "TAI", "frame": "ICRF", "origin": "earth"},
            "output": {
                "kernel": count(StateQuality::Kernel),
                "analytic": count(StateQuality::Analytic),
                "earth_identity": world.body("earth").is_some_and(|earth| earth.quality != StateQuality::Kernel),
                "analytic_beside_kernel": world.analytic_body_ids(),
                "kernel_state_unavailable": hidden("kernel_state_unavailable"),
                "incompatible_analytic": hidden("incompatible_analytic_body"),
                "omitted": omitted,
            },
        })
    });
}

/// The first body on the parent chain up to Earth (inclusive) that the session marked as
/// kernel-described without a state. The chain stops at Earth, the geocentric origin: a body
/// below Earth is placed relative to Earth, not through the Sun. Bounded like `body_position`.
fn kernel_unavailable_ancestor(id: &str, options: &SceneOptions) -> Option<&'static str> {
    if options.kernel_unavailable_bodies.is_empty() {
        return None;
    }
    let mut current = BodyCatalog::get(id)?;
    for _ in 0..16 {
        if options.kernel_unavailable_bodies.contains(current.id) {
            return Some(current.id);
        }
        if current.id == "earth" {
            return None;
        }
        current = BodyCatalog::get(current.parent?)?;
    }
    None
}

fn body_position(
    id: &str,
    time: stkcraft_time::Epoch,
    options: &SceneOptions,
    depth: usize,
) -> Result<stkcraft_ephem::universe::Position, BodyPositionUnavailable> {
    if depth >= 16 {
        return Err(BodyPositionUnavailable::Missing);
    }
    if let Some(position_km) = options.body_position(id) {
        return Ok(stkcraft_ephem::universe::Position { position_km, quality: StateQuality::Kernel });
    }
    // Same rule as the engine host resolver: a kernel-described body is never drawn analytically.
    if let Some(kernel_body) = kernel_unavailable_ancestor(id, options) {
        return Err(BodyPositionUnavailable::KernelUncovered(kernel_body));
    }
    let state = stkcraft_ephem::universe::position(id, time).map_err(|_| BodyPositionUnavailable::Missing)?;
    // Earth is the exact geocentric origin, independent of the Sun's position.
    if id == "earth" {
        return Ok(state);
    }
    if let Some(parent) = BodyCatalog::get(id).ok_or(BodyPositionUnavailable::Missing)?.parent {
        let resolved = body_position(parent, time, options, depth + 1)?;
        if resolved.quality == StateQuality::Kernel {
            return Err(BodyPositionUnavailable::MixedScale(parent));
        }
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_and_orbit_view_carry_the_scenario_eop_class() {
        let mut scenario = Scenario::sample();
        scenario.eop = None;
        let world = scene(&scenario, &SceneOptions::new());
        assert_eq!(world.eop_source, "zero_default");
        assert_eq!(crate::orbit2d::build(&world, "earth", 400, 300, 1.0).unwrap().eop_source, "zero_default");
        scenario.eop = Some(Default::default());
        let world = scene(&scenario, &SceneOptions::new());
        assert_eq!(world.eop_source, "provided");
        assert_eq!(crate::orbit2d::build(&world, "earth", 400, 300, 1.0).unwrap().eop_source, "provided");
    }

    fn scene(scenario: &Scenario, options: &SceneOptions) -> WorldSnapshot {
        WorldSnapshot::build_with_resolvers(
            scenario,
            0.0,
            options,
            &|name, frame, minutes| scenario.object_state(name, frame, minutes),
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap()
    }

    #[test]
    fn missing_child_kernel_is_not_reanchored_to_a_kernel_parent() {
        let scenario = Scenario::sample();
        let parent = Vec3::new(1000.0, 2000.0, 3000.0);
        let options = SceneOptions::new().with_body_position("earth", parent);
        let world = scene(&scenario, &options);
        let earth = world.body("earth").unwrap();
        assert_eq!(earth.position, parent);
        assert_eq!(earth.quality, StateQuality::Kernel);
        assert!(world.body("moon").is_none(), "an analytic Moon must not be shifted by a kernel Earth");
        let notice = crate::SceneNotice::IncompatibleAnalyticBody { body_id: "moon", kernel_parent_id: "earth" };
        assert!(world.notices.contains(&notice));
        let view = crate::orbit2d::build(&world, "earth", 800, 400, 1.0).unwrap();
        assert!(view.notices.contains(&notice), "2D must carry the structured reason");
        let frame = crate::universe::prepare(&world, &crate::universe::Camera3d::default(), 800, 400, None).unwrap();
        assert!(frame.notices.contains(&notice), "3D must carry the same structured reason");
    }

    #[test]
    fn complete_kernel_parent_and_child_remain_exact() {
        let scenario = Scenario::sample();
        let earth = Vec3::new(1000.0, 2000.0, 3000.0);
        let moon = Vec3::new(380_000.0, 400.0, 90.0);
        let world = scene(&scenario, &SceneOptions::new().with_body_position("earth", earth).with_body_position("moon", moon));
        assert_eq!(world.body("earth").unwrap().position, earth);
        let resolved = world.body("moon").unwrap();
        assert_eq!(resolved.position, moon);
        assert_eq!(resolved.quality, StateQuality::Kernel);
    }

    #[test]
    fn scene_and_surface_objects_use_identical_reference_axes() {
        let scenario = Scenario::sample();
        let world = scene(&scenario, &SceneOptions::new());
        for id in ["earth", "mars", "moon"] {
            let (a, b) = BodyCatalog::get(id).unwrap().body_id().unwrap().surface_axes_km();
            assert_eq!(world.body(id).unwrap().radii, Vec3::new(a, a, b));
        }
        assert!(
            WorldSnapshot::build_with_resolvers(
                &scenario,
                f64::NAN,
                &SceneOptions::new(),
                &|name, frame, minutes| scenario.object_state(name, frame, minutes),
                &|body, minutes| scenario.body_origin_icrf(body, minutes)
            )
            .is_err()
        );
    }

    #[test]
    fn analytic_scene_preserves_original_geocentric_positions() {
        let scenario = Scenario::sample();
        let world = scene(&scenario, &SceneOptions::new());
        for id in ["earth", "moon", "sun", "mars"] {
            let expected = stkcraft_ephem::universe::position(id, scenario.epoch).unwrap();
            let body = world.body(id).unwrap();
            assert_eq!(body.position, expected.position_km, "{id}");
            assert_eq!(body.quality, StateQuality::Analytic);
        }
    }

    #[test]
    fn kernel_sun_does_not_move_the_earth_geocentric_origin() {
        let mut scenario = Scenario::sample();
        scenario.add_facility("GROUND", 0.0, 0.0, 0.0, None).unwrap();
        let world = scene(&scenario, &SceneOptions::new().with_body_position("sun", Vec3::new(42.0, 43.0, 44.0)));
        let earth = world.body("earth").unwrap();
        assert_eq!(earth.position, Vec3::ZERO);
        assert_eq!(earth.quality, StateQuality::Analytic);
        assert!(world.objects.iter().any(|object| object.id == "GROUND"));
        assert!(world.objects.iter().any(|object| object.kind == AnchorKind::Satellite));
    }

    fn kernel_earth_and_moon() -> SceneOptions {
        SceneOptions::new().with_body_position("earth", Vec3::ZERO).with_body_position("moon", Vec3::new(380_000.0, 400.0, 90.0))
    }

    #[test]
    fn analytic_bodies_beside_kernel_bodies_are_kept_and_listed() {
        let scenario = Scenario::sample();
        let all_analytic = scene(&scenario, &SceneOptions::new());
        assert!(all_analytic.analytic_body_ids().is_empty(), "the all-analytic scene keeps its generic note instead");
        assert!(all_analytic.notes.iter().any(|note| note.starts_with("Analytic ephemerides")));
        let world = scene(&scenario, &kernel_earth_and_moon());
        assert!(world.notices.is_empty(), "{:?}", world.notices);
        let analytic = world.analytic_body_ids();
        for id in ["sun", "mars", "jupiter"] {
            assert!(analytic.contains(&id), "{id} missing from {analytic:?}");
            let expected = stkcraft_ephem::universe::position(id, scenario.epoch).unwrap();
            let body = world.body(id).unwrap();
            assert_eq!(body.position, expected.position_km, "{id}");
            assert_eq!(body.quality, StateQuality::Analytic);
        }
        assert!(!analytic.contains(&"earth") && !analytic.contains(&"moon"), "{analytic:?}");
        // Beside a kernel Sun, Earth stays the analytic geocentric origin and is never labelled.
        let kernel_sun = scene(&scenario, &SceneOptions::new().with_body_position("sun", Vec3::new(42.0, 43.0, 44.0)));
        let labelled = kernel_sun.analytic_body_ids();
        assert_eq!(kernel_sun.body("earth").map(|earth| earth.quality), Some(StateQuality::Analytic));
        assert!(!labelled.contains(&"earth") && labelled.contains(&"moon"), "{labelled:?}");
    }

    #[test]
    fn kernel_described_body_without_state_is_hidden_with_its_ancestor() {
        use crate::SceneNotice::KernelStateUnavailable;
        let scenario = Scenario::sample();
        let world = scene(&scenario, &kernel_earth_and_moon().with_kernel_unavailable_body("mars"));
        assert!(world.body("mars").is_none() && world.body("phobos").is_none());
        let mars = KernelStateUnavailable { body_id: "mars", kernel_body_id: "mars" };
        assert!(world.notices.contains(&mars));
        assert!(world.notices.contains(&KernelStateUnavailable { body_id: "phobos", kernel_body_id: "mars" }));
        assert!(world.body("sun").is_some() && world.body("jupiter").is_some(), "undescribed bodies stay");
        let view = crate::orbit2d::build(&world, "earth", 800, 400, 1.0).unwrap();
        assert!(view.notices.contains(&mars), "2D must carry the structured reason");
        let frame = crate::universe::prepare(&world, &crate::universe::Camera3d::default(), 800, 400, None).unwrap();
        assert!(frame.notices.contains(&mars), "3D must carry the same structured reason");
        // An uncovered Sun hides the planets, but Earth and the Moon are placed relative to Earth.
        let sun = scene(&scenario, &kernel_earth_and_moon().with_kernel_unavailable_body("sun"));
        assert!(sun.body("sun").is_none() && sun.body("mars").is_none());
        assert!(sun.notices.contains(&KernelStateUnavailable { body_id: "mars", kernel_body_id: "sun" }));
        assert!(sun.body("earth").is_some() && sun.body("moon").is_some());
        // With an analytic Earth the walk still stops at the geocentric origin: Earth and the Moon stay.
        let analytic_earth = scene(&scenario, &SceneOptions::new().with_kernel_unavailable_body("sun"));
        assert!(analytic_earth.body("earth").is_some() && analytic_earth.body("moon").is_some(), "{:?}", analytic_earth.notices);
        assert!(analytic_earth.body("mars").is_none());
    }

    #[derive(Default)]
    struct TraceCapture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for TraceCapture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn host_catalog_rejects_nonfinite_displayed_positions() {
        let mut world = scene(&Scenario::sample(), &SceneOptions::new());
        let earth = stkcraft_ephem::BodyId::Earth;
        world.bodies.iter_mut().find(|b| b.id == earth.catalog_id()).unwrap().position.x = f64::NAN;
        assert!(check_host_position(&world, &|_, _| Ok(Vec3::ZERO), earth, 0.).is_err());
    }

    #[test]
    fn host_catalog_lookup_traces_matching_and_mismatched_sources() {
        let scenario = Scenario::sample();
        let world = scene(&scenario, &SceneOptions::new());
        let capture = std::sync::Arc::new(TraceCapture::default());
        let guard = stkcraft_trace::install(capture.clone());
        let earth = stkcraft_ephem::BodyId::Earth;
        assert!(check_host_position(&world, &|_, _| Ok(Vec3::ZERO), earth, 0.).is_ok());
        assert!(check_host_position(&world, &|_, _| Ok(Vec3::new(0., 1., 0.)), earth, 0.).is_err());
        drop(guard);
        let records = capture.0.lock().unwrap();
        let checks: Vec<_> = records.iter().filter(|record| record["function"] == "render::check_host_position").collect();
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0]["input"]["catalog_id"], "earth");
        assert_eq!(checks[0]["output"]["matched"], true);
        assert_eq!(checks[1]["error"], true);
    }

    #[test]
    fn scene_body_trace_counts_each_source_class() {
        let scenario = Scenario::sample();
        let sink = std::sync::Arc::new(TraceCapture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let world = scene(&scenario, &kernel_earth_and_moon().with_kernel_unavailable_body("mars"));
        drop(guard);
        let records = sink.0.lock().unwrap();
        let record = records.iter().find(|record| record["function"] == "render::scene_bodies").expect("scene body trace");
        let output = &record["output"];
        assert_eq!(record["input"]["time_scale"], "TAI");
        assert_eq!(output["kernel"], 1, "the kernel Moon; Earth is the origin");
        assert_eq!(output["earth_identity"], false);
        assert_eq!(output["analytic"].as_u64(), Some(world.analytic_body_ids().len() as u64));
        assert!(output["analytic_beside_kernel"].as_array().unwrap().iter().any(|id| id == "sun"));
        let hidden = output["kernel_state_unavailable"].as_array().unwrap();
        assert!(hidden.iter().any(|id| id == "mars") && hidden.iter().any(|id| id == "phobos"), "{hidden:?}");
        assert!(output["incompatible_analytic"].as_array().unwrap().is_empty());
        assert!(output["omitted"].as_u64().is_some());
    }
}
