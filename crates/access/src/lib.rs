//! Visibility/access interval solving (M5 skeleton). Samples a deterministic grid, refines
//! interval boundaries by bisection, merges/clips windows, and evaluates geometric constraints
//! against scenario object states (ECEF via frames). No panics on hostile parameters.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use stkcraft_frames::{Frame, ecef_to_enu, enu_to_ecef};
use stkcraft_math::Vec3;
use stkcraft_scenario::{ObjectRef, Scenario, ScenarioError};
use thiserror::Error;

const MAX_SAMPLES: u64 = 1_000_000;
const EARTH_RADIUS_KM: f64 = 6_378.137;
const BISECTION_STEPS: u32 = 64;

#[derive(Debug, Error)]
pub enum AccessError {
    #[error("unknown object {0}")]
    UnknownObject(String),
    #[error("object {0} has no state")]
    NoState(String),
    #[error("invalid access request: {0}")]
    InvalidRequest(&'static str),
    #[error("invalid access constraint: {0}")]
    InvalidConstraint(&'static str),
    #[error("access request exceeds the sample limit")]
    TooManySamples,
    #[error(transparent)]
    Scenario(#[from] ScenarioError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccessRequest {
    pub from: String,
    pub to: String,
    pub start_minutes: f64,
    pub stop_minutes: f64,
    pub step_s: f64,
    pub tolerance_s: f64,
    pub constraints: Vec<AccessConstraint>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AccessConstraint {
    MinElevationDeg(f64),
    RangeKm { min: f64, max: f64 },
    LineOfSight,
    ConeHalfAngleDeg(f64),
    RectangularFov { half_width_deg: f64, half_height_deg: f64 },
    Tracking,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessWindow {
    pub start_minutes: f64,
    pub stop_minutes: f64,
}

struct Point {
    position: Vec3,
    boresight: Option<Vec3>,
    lat_lon: Option<(f64, f64)>,
    sensor_half_angle_deg: Option<f64>,
}

fn resolve(scenario: &Scenario, name: &str, minutes: f64) -> Result<Point, AccessError> {
    let object = scenario.object(name).ok_or_else(|| AccessError::UnknownObject(name.to_string()))?;
    match object {
        ObjectRef::Sensor(sensor) => {
            let parent = sensor.parent.clone();
            let state = scenario.object_state(&parent, Frame::Ecef, minutes)?;
            let (lat, lon, _) = scenario.object_subpoint(&parent, minutes)?;
            let (az, el) = (sensor.az_deg.to_radians(), sensor.el_deg.to_radians());
            let enu = Vec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin());
            Ok(Point {
                position: state.position,
                boresight: Some(enu_to_ecef(enu, lat, lon)),
                lat_lon: Some((lat, lon)),
                sensor_half_angle_deg: Some(sensor.half_angle_deg),
            })
        }
        ObjectRef::Satellite(_) => {
            let state = scenario.object_state(name, Frame::Ecef, minutes)?;
            let (lat, lon, _) = scenario.object_subpoint(name, minutes)?;
            let boresight = state.velocity.normalized();
            Ok(Point { position: state.position, boresight, lat_lon: Some((lat, lon)), sensor_half_angle_deg: None })
        }
        ObjectRef::Facility(_) | ObjectRef::Target(_) => {
            let state = scenario.object_state(name, Frame::Ecef, minutes)?;
            let (lat, lon, _) = scenario.object_subpoint(name, minutes)?;
            Ok(Point { position: state.position, boresight: None, lat_lon: Some((lat, lon)), sensor_half_angle_deg: None })
        }
    }
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn angle_between_deg(a: Vec3, b: Vec3) -> Option<f64> {
    let na = a.norm();
    let nb = b.norm();
    if na <= 1e-12 || nb <= 1e-12 {
        return None;
    }
    Some((dot(a, b) / (na * nb)).clamp(-1.0, 1.0).acos().to_degrees())
}

fn los_clear(a: Vec3, b: Vec3) -> bool {
    let d = b - a;
    let dd = dot(d, d);
    let t = if dd <= 0.0 { 0.0 } else { (-dot(a, d) / dd).clamp(0.0, 1.0) };
    let closest = a + d.scale(t);
    closest.norm() >= EARTH_RADIUS_KM - 1e-6
}

fn fov_ok(boresight: Vec3, target: Vec3, half_width_deg: f64, half_height_deg: f64) -> bool {
    let f = match boresight.normalized() {
        Some(value) => value,
        None => return false,
    };
    let t = match target.normalized() {
        Some(value) => value,
        None => return false,
    };
    let reference = if f.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let right = match f.cross(reference).normalized() {
        Some(value) => value,
        None => return false,
    };
    let up = right.cross(f);
    let az = dot(t, right).atan2(dot(t, f)).to_degrees();
    let el = dot(t, up).atan2(dot(t, f)).to_degrees();
    az.abs() <= half_width_deg && el.abs() <= half_height_deg
}

fn validate_request(request: &AccessRequest) -> Result<(), AccessError> {
    if request.from == request.to {
        return Err(AccessError::InvalidRequest("from and to must differ"));
    }
    if !request.start_minutes.is_finite() || !request.stop_minutes.is_finite() || request.stop_minutes <= request.start_minutes {
        return Err(AccessError::InvalidRequest("time window must be finite and increasing"));
    }
    if !request.step_s.is_finite() || request.step_s <= 0.0 {
        return Err(AccessError::InvalidRequest("step_s must be positive and finite"));
    }
    if !request.tolerance_s.is_finite() || request.tolerance_s <= 0.0 || request.tolerance_s > request.step_s {
        return Err(AccessError::InvalidRequest("tolerance_s must be positive, finite and <= step_s"));
    }
    for constraint in &request.constraints {
        match constraint {
            AccessConstraint::MinElevationDeg(value) => {
                if !value.is_finite() || !(-90.0..=90.0).contains(value) {
                    return Err(AccessError::InvalidConstraint("elevation must be in -90..=90 deg"));
                }
            }
            AccessConstraint::RangeKm { min, max } => {
                if !min.is_finite() || !max.is_finite() || *min < 0.0 || *max < *min {
                    return Err(AccessError::InvalidConstraint("range must be finite and 0 <= min <= max"));
                }
            }
            AccessConstraint::ConeHalfAngleDeg(value) => {
                if !value.is_finite() || !(0.0..=180.0).contains(value) {
                    return Err(AccessError::InvalidConstraint("cone half-angle must be in 0..=180 deg"));
                }
            }
            AccessConstraint::RectangularFov { half_width_deg, half_height_deg } => {
                if !half_width_deg.is_finite()
                    || !half_height_deg.is_finite()
                    || !(0.0..=180.0).contains(half_width_deg)
                    || !(0.0..=180.0).contains(half_height_deg)
                {
                    return Err(AccessError::InvalidConstraint("rectangular FOV must be in 0..=180 deg"));
                }
            }
            AccessConstraint::LineOfSight | AccessConstraint::Tracking => {}
        }
    }
    Ok(())
}

fn evaluate(scenario: &Scenario, request: &AccessRequest, minutes: f64) -> Result<bool, AccessError> {
    let from = resolve(scenario, &request.from, minutes)?;
    let to = resolve(scenario, &request.to, minutes)?;
    let delta = to.position - from.position;
    let range = delta.norm();
    for constraint in &request.constraints {
        let ok = match constraint {
            AccessConstraint::MinElevationDeg(minimum) => {
                let (lat, lon) = from.lat_lon.ok_or(AccessError::NoState(request.from.clone()))?;
                let enu = ecef_to_enu(delta, lat, lon);
                let elevation = enu.z.atan2(enu.x.hypot(enu.y)).to_degrees();
                elevation >= *minimum
            }
            AccessConstraint::RangeKm { min, max } => range >= *min && range <= *max,
            AccessConstraint::LineOfSight => los_clear(from.position, to.position),
            AccessConstraint::ConeHalfAngleDeg(half) => match from.boresight {
                Some(boresight) => angle_between_deg(boresight, delta).is_some_and(|angle| angle <= *half),
                None => false,
            },
            AccessConstraint::RectangularFov { half_width_deg, half_height_deg } => match from.boresight {
                Some(boresight) => fov_ok(boresight, delta, *half_width_deg, *half_height_deg),
                None => false,
            },
            AccessConstraint::Tracking => match (from.boresight, from.sensor_half_angle_deg) {
                (Some(boresight), Some(half)) => angle_between_deg(boresight, delta).is_some_and(|angle| angle <= half),
                _ => true,
            },
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn refine(scenario: &Scenario, request: &AccessRequest, lo: f64, hi: f64, lo_ok: bool, tolerance_min: f64) -> Result<f64, AccessError> {
    let mut a = lo;
    let mut b = hi;
    for _ in 0..BISECTION_STEPS {
        if b - a <= tolerance_min {
            break;
        }
        let mid = 0.5 * (a + b);
        let mid_ok = evaluate(scenario, request, mid)?;
        if mid_ok == lo_ok {
            a = mid;
        } else {
            b = mid;
        }
    }
    Ok(0.5 * (a + b))
}

pub fn compute_access(scenario: &Scenario, request: &AccessRequest) -> Result<Vec<AccessWindow>, AccessError> {
    validate_request(request)?;
    if scenario.object(&request.from).is_none() {
        return Err(AccessError::UnknownObject(request.from.clone()));
    }
    if scenario.object(&request.to).is_none() {
        return Err(AccessError::UnknownObject(request.to.clone()));
    }
    let total_seconds = (request.stop_minutes - request.start_minutes) * 60.0;
    if !total_seconds.is_finite() || total_seconds <= 0.0 {
        return Err(AccessError::InvalidRequest("time window must be positive"));
    }
    let sample_count = (total_seconds / request.step_s).ceil();
    if !sample_count.is_finite() || sample_count > MAX_SAMPLES as f64 {
        return Err(AccessError::TooManySamples);
    }
    let steps = sample_count as u64;
    let step_minutes = request.step_s / 60.0;
    let tolerance_minutes = request.tolerance_s / 60.0;
    let mut windows = Vec::new();
    let mut current_start: Option<f64> = None;
    let mut previous_time = request.start_minutes;
    let mut previous_ok = evaluate(scenario, request, previous_time)?;
    if previous_ok {
        current_start = Some(previous_time);
    }
    for index in 1..=steps {
        let time = if index == steps { request.stop_minutes } else { request.start_minutes + index as f64 * step_minutes };
        let ok = evaluate(scenario, request, time)?;
        if ok != previous_ok {
            let boundary = refine(scenario, request, previous_time, time, previous_ok, tolerance_minutes)?;
            if ok {
                current_start = Some(boundary);
            } else if let Some(start) = current_start.take() {
                if boundary > start {
                    windows.push(AccessWindow { start_minutes: start, stop_minutes: boundary });
                }
            }
        }
        previous_time = time;
        previous_ok = ok;
    }
    if let Some(start) = current_start {
        if request.stop_minutes > start {
            windows.push(AccessWindow { start_minutes: start, stop_minutes: request.stop_minutes });
        }
    }
    let mut merged: Vec<AccessWindow> = Vec::with_capacity(windows.len());
    for window in windows {
        if let Some(last) = merged.last_mut() {
            if window.start_minutes - last.stop_minutes <= tolerance_minutes {
                last.stop_minutes = window.stop_minutes;
                continue;
            }
        }
        merged.push(window);
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISS: &str = "ISS (ZARYA)";

    fn facility_below_iss() -> Scenario {
        let mut scenario = Scenario::sample();
        let (lat, lon, _) = scenario.object_subpoint(ISS, 0.0).unwrap();
        scenario.add_facility("GS", lat.to_degrees(), lon.to_degrees(), 0.0, None).unwrap();
        scenario
    }

    fn request(from: &str, to: &str, constraints: Vec<AccessConstraint>) -> AccessRequest {
        AccessRequest {
            from: from.to_string(),
            to: to.to_string(),
            start_minutes: -2.0,
            stop_minutes: 2.0,
            step_s: 10.0,
            tolerance_s: 0.5,
            constraints,
        }
    }

    #[test]
    fn satellite_pass_has_elevation_window() {
        let scenario = facility_below_iss();
        let windows = compute_access(&scenario, &request("GS", ISS, vec![AccessConstraint::MinElevationDeg(5.0)])).unwrap();
        assert!(!windows.is_empty());
        assert!(windows.iter().any(|w| w.start_minutes <= 0.0 && w.stop_minutes >= 0.0));
    }

    #[test]
    fn empty_window_is_reported() {
        let scenario = facility_below_iss();
        let windows = compute_access(&scenario, &request("GS", ISS, vec![AccessConstraint::RangeKm { min: 0.0, max: 0.001 }])).unwrap();
        assert!(windows.is_empty());
    }

    #[test]
    fn los_blocks_through_earth() {
        assert!(!los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(-7_000.0, 0.0, 0.0)));
        assert!(los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(7_000.0, 0.0, 1_000.0)));
    }

    #[test]
    fn cone_half_angle_is_enforced() {
        let boresight = Vec3::new(1.0, 0.0, 0.0);
        assert!(angle_between_deg(boresight, Vec3::new(1.0, 0.0, 0.0)).unwrap() <= 5.0);
        assert!(angle_between_deg(boresight, Vec3::new(0.0, 1.0, 0.0)).unwrap() > 5.0);
        assert!(!fov_ok(boresight, Vec3::new(0.0, 1.0, 0.0), 5.0, 5.0));
    }

    #[test]
    fn deterministic_results() {
        let scenario = facility_below_iss();
        let req = request("GS", ISS, vec![AccessConstraint::MinElevationDeg(5.0)]);
        let first = compute_access(&scenario, &req).unwrap();
        let second = compute_access(&scenario, &req).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn invalid_sampling_is_an_error() {
        let scenario = facility_below_iss();
        let mut req = request("GS", ISS, Vec::new());
        req.step_s = 0.0;
        assert!(compute_access(&scenario, &req).is_err());
        req.step_s = f64::NAN;
        assert!(compute_access(&scenario, &req).is_err());
        req.step_s = 60.0;
        req.tolerance_s = 0.0;
        assert!(compute_access(&scenario, &req).is_err());
        req.tolerance_s = 1.0;
        req.start_minutes = 2.0;
        req.stop_minutes = -2.0;
        assert!(compute_access(&scenario, &req).is_err());
        req = request("NOPE", ISS, Vec::new());
        assert!(matches!(compute_access(&scenario, &req), Err(AccessError::UnknownObject(_))));
    }
}
