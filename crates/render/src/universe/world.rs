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
    pub body_to_icrf: Mat3,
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
}
#[derive(Clone, Debug)]
pub struct WorldSnapshot {
    pub eop: stkcraft_frames::Eop,
    pub time: TaiSeconds,
    pub bodies: Vec<WorldBody>,
    pub objects: Vec<WorldObject>,
    pub paths: Vec<Path3d>,
    pub notes: Vec<String>,
}
/// Geocentric ICRF host position at minutes after the scenario epoch.
pub type HostPositionResolver<'a> = dyn Fn(stkcraft_ephem::BodyId, f64) -> Result<Vec3, ScenarioError> + 'a;

fn resolved_object(objects: &StateResolver<'_>, name: &str, host: stkcraft_ephem::BodyId, minutes: f64) -> Result<ObjectState, ScenarioError> {
    let state = resolve_checked(objects, name, stkcraft_frames::Frame::Icrf, minutes)?;
    if state.parent_body != host {
        return Err(ScenarioError::InvalidValue(format!("state resolver returned the wrong host for {name}")));
    }
    Ok(state)
}

fn check_host_position(
    world: &WorldSnapshot,
    hosts: &HostPositionResolver<'_>,
    body: stkcraft_ephem::BodyId,
    minutes: f64,
) -> Result<(), ScenarioError> {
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
}

impl WorldSnapshot {
    pub fn build(scenario: &Scenario, minutes: f64, options: &SceneOptions) -> Result<Self, UniverseError> {
        Self::build_internal(scenario, minutes, options, None)
    }

    /// Consume geocentric ICRF mission and host states supplied by the session.
    pub fn build_with_resolvers(
        scenario: &Scenario,
        minutes: f64,
        options: &SceneOptions,
        objects: &StateResolver<'_>,
        hosts: &HostPositionResolver<'_>,
    ) -> Result<Self, UniverseError> {
        Self::build_internal(scenario, minutes, options, Some((objects, hosts)))
    }

    fn build_internal(
        scenario: &Scenario,
        minutes: f64,
        options: &SceneOptions,
        resolvers: Option<(&StateResolver<'_>, &HostPositionResolver<'_>)>,
    ) -> Result<Self, UniverseError> {
        if !minutes.is_finite() {
            return Err(UniverseError::Invalid("non-finite time".into()));
        }
        let time = TaiSeconds(scenario.epoch.0 + minutes * 60.0);
        if !time.0.is_finite() {
            return Err(UniverseError::Invalid("time out of range".into()));
        }
        let mut result = Self {
            eop: scenario.eop.clone().unwrap_or_default(),
            time,
            bodies: Vec::new(),
            objects: Vec::new(),
            paths: Vec::new(),
            notes: Vec::new(),
        };
        let eop = scenario.eop.clone().unwrap_or_default();
        for body in BodyCatalog::all() {
            let state = body_position(body.id, time, options, 0);
            let Some(state) = state else {
                continue;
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
                Mat3 { m: [[axes[0].x, axes[1].x, axes[2].x], [axes[0].y, axes[1].y, axes[2].y], [axes[0].z, axes[1].z, axes[2].z]] }
            } else {
                body.body_id().and_then(|id| BodyFrame::body_fixed(id).rotation_from_icrf(time).ok()).map(Mat3::transpose).unwrap_or(Mat3::IDENTITY)
            };
            let r = body.radius_km;
            result.bodies.push(WorldBody {
                id: body.id,
                name: body.name,
                parent: body.parent,
                position: state.position_km,
                radii: Vec3::new(r, r, if body.id == "earth" { 6_356.752_314_245 } else { r }),
                body_to_icrf,
                quality: state.quality,
                color: crate::body_style(body.id).map(|s| s.color).unwrap_or([170, 180, 195]),
            });
        }
        let object_count = scenario.satellites.len() + scenario.facilities.len() + scenario.targets.len() + scenario.sensors.len();
        if object_count > 4096 {
            return Err(UniverseError::Invalid("scene object limit is 4096".into()));
        }
        for sat in &scenario.satellites {
            let position = if let Some((objects, hosts)) = resolvers {
                match check_host_position(&result, hosts, sat.body, minutes).and_then(|()| resolved_object(objects, &sat.name, sat.body, minutes)) {
                    Ok(state) => Some(state.position),
                    Err(error) => {
                        result.notes.push(format!("{}: {error}", sat.name));
                        None
                    }
                }
            } else {
                options
                    .object_offsets
                    .get(&sat.name)
                    .and_then(|offset| result.body(&sat.body.name().to_ascii_lowercase()).map(|host| host.position + *offset))
                    .or_else(|| options.object_positions.get(&sat.name).copied())
                    .or_else(|| {
                        if sat.spk_target.is_some() {
                            None
                        } else {
                            scenario
                                .object_state(&sat.name, stkcraft_frames::Frame::Icrf, minutes)
                                .ok()
                                .map(|state| rebase(&result, state.position, state.parent_body, time))
                        }
                    })
            };
            if position.is_none() && sat.spk_target.is_some() && resolvers.is_none() {
                result.notes.push(format!("{}: selected SPK trajectory unavailable", sat.name));
            }
            if let Some(position) = position {
                result.objects.push(WorldObject {
                    id: sat.name.clone(),
                    parent: sat.body.name().to_ascii_lowercase(),
                    position,
                    color: sat.color,
                    kind: AnchorKind::Satellite,
                });
            }
            if position.is_none() && resolvers.is_some() {
                continue;
            }
            if sat.spk_target.is_some() {
                continue;
            }
            if result.paths.len() >= 128 {
                continue;
            }
            let period = if let Some(elements) = sat.elements {
                std::f64::consts::TAU * (elements.semi_major_axis_km.powi(3) / sat.body.mu_km3_s2()).sqrt() / 60.0
            } else {
                sat.tle.period_minutes()
            };
            if !period.is_finite() || period <= 0.0 {
                continue;
            }
            let samples = if sat.propagator == Propagator::Hpop { 48 } else { 180 };
            let mut points = Vec::new();
            let host_now = result.body(&sat.body.name().to_ascii_lowercase()).map(|b| b.position);
            for i in 0..=samples {
                let sample_minutes = minutes + period * f64::from(i) / f64::from(samples);
                let state = if let Some((objects, _)) = resolvers {
                    resolved_object(objects, &sat.name, sat.body, sample_minutes)
                } else {
                    scenario.object_state(&sat.name, stkcraft_frames::Frame::Icrf, sample_minutes)
                };
                if let Ok(state) = state {
                    // Plot an osculating track about the host at this frame's epoch; never
                    // translate the host twice or mix sample epochs in a surface transform.
                    let sample_time = TaiSeconds(scenario.epoch.0 + sample_minutes * 60.0);
                    let host_then = if let Some((_, hosts)) = resolvers {
                        hosts(sat.body, sample_minutes).ok()
                    } else {
                        stkcraft_ephem::universe::position(&sat.body.name().to_ascii_lowercase(), sample_time).ok().map(|state| state.position_km)
                    };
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
            if resolvers.is_some() && points.len() != samples as usize + 1 {
                result.notes.push(format!("{}: track state unavailable", sat.name));
            } else if points.len() > 1 {
                result.paths.push(Path3d { points, color: sat.color, width: 1.7 });
            }
        }
        for (name, body, color, kind) in scenario
            .facilities
            .iter()
            .map(|o| (&o.name, o.body, o.color, AnchorKind::Facility))
            .chain(scenario.targets.iter().map(|o| (&o.name, o.body, o.color, AnchorKind::Target)))
        {
            let state = if let Some((objects, hosts)) = resolvers {
                check_host_position(&result, hosts, body, minutes).and_then(|()| resolved_object(objects, name, body, minutes))
            } else {
                scenario.object_state(name, stkcraft_frames::Frame::Icrf, minutes)
            };
            match state {
                Ok(state) => result.objects.push(WorldObject {
                    id: name.clone(),
                    parent: body.name().to_ascii_lowercase(),
                    position: if resolvers.is_some() { state.position } else { rebase(&result, state.position, state.parent_body, time) },
                    color,
                    kind,
                }),
                Err(error) if resolvers.is_some() => result.notes.push(format!("{name}: {error}")),
                Err(_) => {}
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
            result.notes.push("Analytic ephemerides; approximate natural-satellite orbits are labelled ~".into());
        }
        Ok(result)
    }
    pub fn add_access(&mut self, from: &str, to: &str, color: [u8; 3]) -> Result<(), UniverseError> {
        let a =
            self.objects.iter().find(|o| o.id == from).ok_or_else(|| UniverseError::Invalid(format!("access endpoint {from} unavailable")))?.position;
        let b = self.objects.iter().find(|o| o.id == to).ok_or_else(|| UniverseError::Invalid(format!("access endpoint {to} unavailable")))?.position;
        self.paths.push(Path3d { points: vec![a, b], color, width: 2.0 });
        Ok(())
    }
    pub fn body(&self, id: &str) -> Option<&WorldBody> {
        self.bodies.iter().find(|b| b.id == id)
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

fn add_sensor_paths(world: &mut WorldSnapshot, scenario: &Scenario) {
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
                let fixed = body.body_to_icrf.transpose().mul_vec(parent.position - body.position);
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
                Some(body.body_to_icrf.mul_vec(crate::sensor_direction(lat_lon.0, lat_lon.1, *az_deg, *el_deg)))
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
        world.paths.push(Path3d { points: vec![parent.position, parent.position + direction * length], color: sensor.color, width: 1.0 });
        for i in (0..rim.len().saturating_sub(1)).step_by((rim.len() / 4).max(1)) {
            if let Some(point) = rim.get(i) {
                world.paths.push(Path3d { points: vec![parent.position, *point], color: sensor.color, width: 1.0 });
            }
        }
        world.paths.push(Path3d { points: rim, color: sensor.color, width: 1.0 });
    }
}

pub(crate) fn galactic_center() -> Vec3 {
    Vec3::new(-SOLAR_GALACTIC_RADIUS, 0.0, 0.0)
}
fn body_position(id: &str, time: TaiSeconds, options: &SceneOptions, depth: usize) -> Option<stkcraft_ephem::universe::Position> {
    if depth >= 16 {
        return None;
    }
    if let Some(position_km) = options.body_position(id) {
        return Some(stkcraft_ephem::universe::Position { position_km, quality: StateQuality::Kernel });
    }
    let mut state = stkcraft_ephem::universe::position(id, time).ok()?;
    if let Some(parent) = BodyCatalog::get(id)?.parent {
        let analytic = stkcraft_ephem::universe::position(parent, time).ok()?;
        let resolved = body_position(parent, time, options, depth + 1)?;
        state.position_km = state.position_km - analytic.position_km + resolved.position_km;
    }
    Some(state)
}
fn rebase(world: &WorldSnapshot, global: Vec3, host: stkcraft_ephem::BodyId, time: TaiSeconds) -> Vec3 {
    let id = host.name().to_ascii_lowercase();
    if let (Some(body), Ok(analytic)) = (world.body(&id), stkcraft_ephem::universe::position(&id, time)) {
        global - analytic.position_km + body.position
    } else {
        global
    }
}
