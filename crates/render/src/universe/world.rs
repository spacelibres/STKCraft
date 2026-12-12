//! A bounded, one-epoch snapshot, independent of GUI state and GPU resources.
use super::{StateQuality, UniverseError};
use crate::SceneOptions;
use stkcraft_ephem::{BodyCatalog, BodyFrame};
use stkcraft_math::{Mat3, Vec3};
use stkcraft_scenario::{ObjectState, Propagator, Scenario, ScenarioError, StateResolver, resolve_checked};
use stkcraft_time::TaiSeconds;

pub const AU: f64 = 149_597_870.7;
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
    pub time: TaiSeconds,
    pub epoch_et: Option<f64>,
    pub bodies: Vec<WorldBody>,
    pub objects: Vec<WorldObject>,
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

fn resolved_object(objects: &StateResolver<'_>, name: &str, host: stkcraft_ephem::BodyId, minutes: f64) -> Result<ObjectState, ScenarioError> {
    let __trace = stkcraft_trace::begin(
        "render::world::resolved_object",
        || stkcraft_trace::json!({"name_redacted":true,"host":host.name(),"minutes":stkcraft_trace::number(minutes)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let state = resolve_checked(objects, name, stkcraft_frames::Frame::Icrf, minutes)?;
        if state.parent_body != host {
            return Err(ScenarioError::InvalidValue(format!("state resolver returned the wrong host for {name}")));
        }
        Ok(state)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                stkcraft_trace::json!({"status":"ok","position_km":[v.position.x,v.position.y,v.position.z],"velocity_km_s":[v.velocity.x,v.velocity.y,v.velocity.z],"frame":v.frame.as_str()})
            }
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn check_host_position(
    world: &WorldSnapshot,
    hosts: &HostPositionResolver<'_>,
    body: stkcraft_ephem::BodyId,
    minutes: f64,
) -> Result<(), ScenarioError> {
    let __trace = stkcraft_trace::begin(
        "render::world::check_host_position",
        || stkcraft_trace::json!({"body":body.name(),"minutes":stkcraft_trace::number(minutes),"body_count":world.bodies.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let expected = hosts(body, minutes)?;
        let displayed = world
            .body(&body.name().to_ascii_lowercase())
            .ok_or_else(|| ScenarioError::InvalidValue(format!("{} host position unavailable", body.name())))?
            .position;
        // Do not attach an otherwise valid state to a body resolved from another source.
        if !super::camera::finite(expected) || (expected - displayed).norm() > 1e-6 {
            return Err(ScenarioError::InvalidValue(format!("{} host position differs from mission state", body.name())));
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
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
        let __trace = stkcraft_trace::begin(
            "render::world::build_with_resolvers",
            || stkcraft_trace::json!({"minutes":stkcraft_trace::number(minutes),"object_count":scenario.total_objects(),"epoch_et":options.epoch_et.map(stkcraft_trace::number)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !minutes.is_finite() {
                return Err(UniverseError::Invalid("non-finite time".into()));
            }
            let time = scenario
                .epoch
                .checked_add(stkcraft_time::TimeSpan::from_seconds_f64(minutes * 60.0).map_err(|error| UniverseError::Invalid(error.to_string()))?)
                .map_err(|error| UniverseError::Invalid(error.to_string()))?;
            let time = TaiSeconds(time.tai_seconds_f64());
            if !time.0.is_finite() {
                return Err(UniverseError::Invalid("time out of range".into()));
            }
            let mut result = Self {
                eop: scenario.eop.clone().unwrap_or_default(),
                time,
                epoch_et: options.epoch_et,
                bodies: Vec::new(),
                objects: Vec::new(),
                paths: Vec::new(),
                body_trajectories: Vec::new(),
                orbit_gm_sources: std::collections::HashMap::new(),
                notices: Vec::new(),
                notes: Vec::new(),
            };
            let eop = scenario.eop.clone().unwrap_or_default();
            for body in BodyCatalog::all() {
                let state = match body_position(body.id, time, options, 0) {
                    Ok(state) => state,
                    Err(BodyPositionUnavailable::MixedScale(parent)) => {
                        result.notices.push(crate::SceneNotice::IncompatibleAnalyticBody { body_id: body.id, kernel_parent_id: parent });
                        continue;
                    }
                    Err(BodyPositionUnavailable::Missing) => continue,
                };
                if !super::camera::finite(state.position_km) {
                    continue;
                }
                let body_to_icrf = if body.id == "earth" {
                    let mut axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
                    for axis in &mut axes {
                        *axis = stkcraft_frames::transform(stkcraft_frames::Frame::Ecef, stkcraft_frames::Frame::Icrf, *axis, time, &eop)
                            .map_err(|e| UniverseError::Invalid(e.to_string()))?;
                    }
                    Some(Mat3 { m: [[axes[0].x, axes[1].x, axes[2].x], [axes[0].y, axes[1].y, axes[2].y], [axes[0].z, axes[1].z, axes[2].z]] })
                } else {
                    body.body_id().and_then(|id| BodyFrame::body_fixed(id).rotation_from_icrf(time).ok()).map(Mat3::transpose)
                };
                let (equatorial, polar) = body.body_id().and_then(|id| id.reference_ellipsoid_km()).unwrap_or((body.radius_km, body.radius_km));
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
            for trajectories in &options.body_trajectories {
                add_body_trajectories(&mut result, trajectories);
            }
            let object_count = scenario.satellites.len() + scenario.facilities.len() + scenario.targets.len() + scenario.sensors.len();
            if object_count > 4096 {
                return Err(UniverseError::Invalid("scene object limit is 4096".into()));
            }
            for sat in &scenario.satellites {
                let position = match check_host_position(&result, hosts, sat.body, minutes)
                    .and_then(|()| resolved_object(objects, &sat.name, sat.body, minutes))
                {
                    Ok(state) => Some(state.position),
                    Err(error) => {
                        result.notes.push(format!("{}: {error}", sat.name));
                        None
                    }
                };
                if let Some(position) = position {
                    result.objects.push(WorldObject {
                        id: sat.name.clone(),
                        parent: sat.body.name().to_ascii_lowercase(),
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
                let host_now = result.body(&sat.body.name().to_ascii_lowercase()).map(|b| b.position);
                for i in 0..=samples {
                    let sample_minutes = minutes + period * f64::from(i) / f64::from(samples);
                    let state = resolved_object(objects, &sat.name, sat.body, sample_minutes);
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
                        result.notes.push(format!(
                            "{}: two-body orbit, no perturbations; user-supplied {} SHA-256 {}",
                            sat.name, source.variable, source.sha256
                        ));
                    }
                    result.paths.push(Path3d {
                        points,
                        color: sat.color,
                        width: 1.7,
                        host_id: Some(sat.body.name().to_ascii_lowercase()),
                        object_id: Some(sat.name.clone()),
                    });
                }
            }
            for (name, body, color, kind) in scenario
                .facilities
                .iter()
                .map(|o| (&o.name, o.body, o.color, AnchorKind::Facility))
                .chain(scenario.targets.iter().map(|o| (&o.name, o.body, o.color, AnchorKind::Target)))
            {
                let state = check_host_position(&result, hosts, body, minutes).and_then(|()| resolved_object(objects, name, body, minutes));
                match state {
                    Ok(state) => result.objects.push(WorldObject {
                        id: name.clone(),
                        parent: body.name().to_ascii_lowercase(),
                        position: state.position,
                        color,
                        kind,
                    }),
                    Err(error) => result.notes.push(format!("{name}: {error}")),
                }
            }
            for sensor in &scenario.sensors {
                if let Some(parent) = result.objects.iter().find(|o| o.id == sensor.parent).cloned() {
                    result.objects.push(WorldObject {
                        id: sensor.name.clone(),
                        parent: parent.parent,
                        position: parent.position,
                        color: sensor.color,
                        kind: AnchorKind::Sensor,
                    });
                }
            }
            add_sensor_paths(&mut result, scenario);
            if options.body_positions.is_empty() {
                result.notes.push("Analytic ephemerides; bodies without sourced states are unavailable".into());
            }
            Ok(result)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    stkcraft_trace::json!({"status":"ok","bodies":v.bodies.len(),"objects":v.objects.len(),"paths":v.paths.len(),"notices":v.notices.len(),"body_positions":v.bodies.iter().take(32).map(|b|stkcraft_trace::json!({"body":b.id,"position_km":[b.position.x,b.position.y,b.position.z],"quality":format!("{:?}",b.quality)})).collect::<Vec<_>>(),"truncated":v.bodies.len()>32})
                }
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
    pub fn add_access(&mut self, from: &str, to: &str, color: [u8; 3]) -> Result<(), UniverseError> {
        let __trace = stkcraft_trace::begin(
            "render::world::add_access",
            || stkcraft_trace::json!({"from_redacted":true,"to_redacted":true,"rgb":color,"paths_before":self.paths.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let a = self
                .objects
                .iter()
                .find(|o| o.id == from)
                .ok_or_else(|| UniverseError::Invalid(format!("access endpoint {from} unavailable")))?
                .position;
            let b =
                self.objects.iter().find(|o| o.id == to).ok_or_else(|| UniverseError::Invalid(format!("access endpoint {to} unavailable")))?.position;
            self.paths.push(Path3d { points: vec![a, b], color, width: 2.0, host_id: None, object_id: None });
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => stkcraft_trace::json!({"status":"ok","paths_after":self.paths.len()}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
    pub fn body(&self, id: &str) -> Option<&WorldBody> {
        let __trace = stkcraft_trace::begin("render::world::body", || stkcraft_trace::json!({"id_redacted":true,"body_count":self.bodies.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.bodies.iter().find(|b| b.id == id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Some(v) => stkcraft_trace::json!({"found":true,"body":v.id,"position_km":[v.position.x,v.position.y,v.position.z]}),
                None => stkcraft_trace::json!({"found":false}),
            }
        });
        __result
    }
    pub fn focus(&self, id: &str) -> Result<(Vec3, f64), UniverseError> {
        let __trace = stkcraft_trace::begin("render::world::focus", || stkcraft_trace::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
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
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok((v, r)) => stkcraft_trace::json!({"status":"ok","position_km":[v.x,v.y,v.z],"radius_km":r}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

fn add_body_trajectories(world: &mut WorldSnapshot, trajectories: &stkcraft_ephem::trajectory::BodyTrajectories) {
    let __trace = stkcraft_trace::begin(
        "render::world::add_body_trajectories",
        || stkcraft_trace::json!({"epoch_et":trajectories.epoch_et,"trajectory_count":trajectories.trajectories.len(),"paths_before":world.paths.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const MAX_TRAJECTORIES: usize = 256;
        const MAX_SAMPLES: usize = 8193;
        let Some(epoch_et) = world.epoch_et.filter(|value| value.is_finite()) else {
            world.notes.push("SPK trajectories unavailable: invalid scene time".into());
            return;
        };
        if !trajectories.epoch_et.is_finite() || (trajectories.epoch_et - epoch_et).abs() > 1e-5 || trajectories.trajectories.len() > MAX_TRAJECTORIES
        {
            world.notes.push("SPK trajectories unavailable: epoch or count mismatch".into());
            return;
        }
        for trajectory in &trajectories.trajectories {
            let Some(body) = world.body(&trajectory.body_id).cloned() else { continue };
            let Some(host) = world.body(&trajectory.host_id).cloned() else { continue };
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
            world
                .notes
                .push(format!("{}: SPK samples ET {:.0}–{:.0}; interval estimated; {source}", body.name, trajectory.start_et, trajectory.stop_et));
            world.body_trajectories.push(trajectory.clone());
        }
        if !trajectories.unavailable.is_empty() {
            world.notes.push(format!("{} body trajectories unavailable", trajectories.unavailable.len()));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"paths_after":world.paths.len(),"notices":world.notices.len()})
    });
    __result
}

fn add_sensor_paths(world: &mut WorldSnapshot, scenario: &Scenario) {
    let __trace = stkcraft_trace::begin(
        "render::world::add_sensor_paths",
        || stkcraft_trace::json!({"sensors":scenario.sensors.len(),"paths_before":world.paths.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        use stkcraft_scenario::{Boresight, SensorFov};
        for sensor in &scenario.sensors {
            let Some(parent) = world.objects.iter().find(|o| o.id == sensor.parent).cloned() else {
                continue;
            };
            let Some(body) = world.body(&parent.parent).cloned() else {
                continue;
            };
            let direction = match &sensor.boresight {
                Boresight::Tracking { target } => {
                    world.objects.iter().find(|o| o.id == *target).and_then(|o| (o.position - parent.position).normalized())
                }
                Boresight::Fixed { az_deg, el_deg } => {
                    let Some(rotation) = body.body_to_icrf else {
                        world.notes.insert(0, format!("{}: {} attitude unavailable for fixed sensor", sensor.name, body.name));
                        continue;
                    };
                    let fixed = rotation.transpose().mul_vec(parent.position - body.position);
                    let lat_lon = scenario
                        .facilities
                        .iter()
                        .find(|o| o.name == sensor.parent)
                        .map(|o| (o.lat_deg, o.lon_deg))
                        .or_else(|| scenario.targets.iter().find(|o| o.name == sensor.parent).map(|o| (o.lat_deg, o.lon_deg)))
                        .unwrap_or_else(|| {
                            let lat = fixed.z.atan2(fixed.x.hypot(fixed.y)).to_degrees();
                            let lon = fixed.y.atan2(fixed.x).to_degrees();
                            (lat, lon)
                        });
                    Some(rotation.mul_vec(crate::sensor_direction(lat_lon.0, lat_lon.1, *az_deg, *el_deg)))
                }
            };
            let Some(direction) = direction else {
                continue;
            };
            let (u, v) = crate::perpendicular_basis(direction);
            let length = (body.radii.x * 0.25).clamp(10.0, 5000.0);
            let mut rim = Vec::new();
            match sensor.fov {
                SensorFov::Cone { half_angle_deg } => {
                    let angle = half_angle_deg.to_radians().clamp(0.0, 1.55);
                    for i in 0..=32 {
                        let phase = std::f64::consts::TAU * f64::from(i) / 32.0;
                        rim.push(parent.position + (direction * angle.cos() + (u * phase.cos() + v * phase.sin()) * angle.sin()) * length);
                    }
                }
                SensorFov::Rectangular { half_width_deg, half_height_deg } => {
                    let w = half_width_deg.to_radians().clamp(0.0, 1.4).tan();
                    let h = half_height_deg.to_radians().clamp(0.0, 1.4).tan();
                    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                        if let Some(edge) = (direction + u * (x * w) + v * (y * h)).normalized() {
                            rim.push(parent.position + edge * length);
                        }
                    }
                }
            }
            world.paths.push(Path3d {
                points: vec![parent.position, parent.position + direction * length],
                color: sensor.color,
                width: 1.0,
                host_id: None,
                object_id: None,
            });
            for i in (0..rim.len().saturating_sub(1)).step_by((rim.len() / 4).max(1)) {
                if let Some(point) = rim.get(i) {
                    world.paths.push(Path3d {
                        points: vec![parent.position, *point],
                        color: sensor.color,
                        width: 1.0,
                        host_id: None,
                        object_id: None,
                    });
                }
            }
            world.paths.push(Path3d { points: rim, color: sensor.color, width: 1.0, host_id: None, object_id: None });
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        stkcraft_trace::json!({"paths_after":world.paths.len()})
    });
    __result
}

pub(crate) fn galactic_center() -> Vec3 {
    let __trace = stkcraft_trace::begin("render::world::galactic_center", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| Vec3::new(-SOLAR_GALACTIC_RADIUS, 0.0, 0.0))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"position_km":[value.x,value.y,value.z],"accuracy":"unverified"})
    });
    __result
}
enum BodyPositionUnavailable {
    Missing,
    MixedScale(&'static str),
}

fn body_position(
    id: &str,
    time: TaiSeconds,
    options: &SceneOptions,
    depth: usize,
) -> Result<stkcraft_ephem::universe::Position, BodyPositionUnavailable> {
    let __trace = stkcraft_trace::begin(
        "render::world::body_position",
        || stkcraft_trace::json!({"id_redacted":true,"tai_seconds":stkcraft_trace::number(time.0),"depth":depth}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if depth >= 16 {
            return Err(BodyPositionUnavailable::Missing);
        }
        if let Some(position_km) = options.body_position(id) {
            return Ok(stkcraft_ephem::universe::Position { position_km, quality: StateQuality::Kernel });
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                stkcraft_trace::json!({"status":"ok","position_km":[v.position_km.x,v.position_km.y,v.position_km.z],"quality":format!("{:?}",v.quality)})
            }
            Err(BodyPositionUnavailable::Missing) => stkcraft_trace::json!({"status":"error","kind":"missing"}),
            Err(BodyPositionUnavailable::MixedScale(_)) => stkcraft_trace::json!({"status":"error","kind":"mixed_scale"}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(scenario: &Scenario, options: &SceneOptions) -> WorldSnapshot {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::world::scene", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            WorldSnapshot::build_with_resolvers(
                scenario,
                0.0,
                options,
                &|name, frame, minutes| scenario.object_state(name, frame, minutes),
                &|body, minutes| scenario.body_origin_icrf(body, minutes),
            )
            .unwrap()
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_child_kernel_is_not_reanchored_to_a_kernel_parent() {
        let __trace =
            stkcraft_trace::begin("crates::render::src::universe::world::missing_child_kernel_is_not_reanchored_to_a_kernel_parent", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn complete_kernel_parent_and_child_remain_exact() {
        let __trace =
            stkcraft_trace::begin(
                "crates::render::src::universe::world::complete_kernel_parent_and_child_remain_exact",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let earth = Vec3::new(1000.0, 2000.0, 3000.0);
            let moon = Vec3::new(380_000.0, 400.0, 90.0);
            let world = scene(&scenario, &SceneOptions::new().with_body_position("earth", earth).with_body_position("moon", moon));
            assert_eq!(world.body("earth").unwrap().position, earth);
            let resolved = world.body("moon").unwrap();
            assert_eq!(resolved.position, moon);
            assert_eq!(resolved.quality, StateQuality::Kernel);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn analytic_scene_preserves_original_geocentric_positions() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::world::analytic_scene_preserves_original_geocentric_positions", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = Scenario::sample();
            let world = scene(&scenario, &SceneOptions::new());
            for id in ["earth", "moon", "sun", "mars"] {
                let expected = stkcraft_ephem::universe::position(id, TaiSeconds(scenario.epoch.tai_seconds_f64())).unwrap();
                let body = world.body(id).unwrap();
                assert_eq!(body.position, expected.position_km, "{id}");
                assert_eq!(body.quality, StateQuality::Analytic);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn kernel_sun_does_not_move_the_earth_geocentric_origin() {
        let __trace = stkcraft_trace::begin("crates::render::src::universe::world::kernel_sun_does_not_move_the_earth_geocentric_origin", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            scenario.add_facility("GROUND", 0.0, 0.0, 0.0, None).unwrap();
            let world = scene(&scenario, &SceneOptions::new().with_body_position("sun", Vec3::new(42.0, 43.0, 44.0)));
            let earth = world.body("earth").unwrap();
            assert_eq!(earth.position, Vec3::ZERO);
            assert_eq!(earth.quality, StateQuality::Analytic);
            assert!(world.objects.iter().any(|object| object.id == "GROUND"));
            assert!(world.objects.iter().any(|object| object.kind == AnchorKind::Satellite));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
