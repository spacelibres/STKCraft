//! Visibility/access interval solving (M5 skeleton). Samples a deterministic grid, refines
//! interval boundaries by bisection, merges/clips windows, and evaluates geometric constraints
//! against scenario object states (ECEF via frames). No panics on hostile parameters.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use stkcraft_frames::{Frame, ecef_to_enu, ecef_to_geodetic, enu_to_ecef};
use stkcraft_math::Vec3;
use stkcraft_scenario::{BodyId, Boresight, ObjectRef, Scenario, ScenarioError, SensorFov, StateResolver, resolve_checked};
use thiserror::Error;

const MAX_SAMPLES: u64 = 1_000_000;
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
    #[error("tracking target {0} is missing")]
    TrackingTargetMissing(String),
    #[error("access unavailable for non-Earth host of object {0}: the current geometry uses Earth ECEF and ellipsoid")]
    NonEarthHost(String),
    #[error("access request exceeds the sample limit")]
    TooManySamples,
    /// An endpoint state is unavailable at a window bound, found before any interior sampling.
    #[error("access dependency unavailable at the {bound} bound ({minutes} min): {source}")]
    Dependency { bound: &'static str, minutes: f64, source: Box<AccessError> },
    /// A state became unavailable inside the window after both bounds passed the preflight, for
    /// example where a host's SPK chain has a hole; no windows are returned.
    #[error("access dependency unavailable inside the interval at {minutes} min: {source}")]
    InteriorDependency { minutes: f64, source: Box<AccessError> },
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
    RangeKm {
        min: f64,
        max: f64,
    },
    LineOfSight,
    /// Uses the sensor's configured SensorFov and Boresight; from must be a Sensor.
    SensorFov,
    /// Requires a tracking-boresight sensor and the target inside its sensor FOV.
    Tracking,
    /// Explicit cone override (kept for callers that are not scenario Sensors).
    ConeHalfAngleDeg(f64),
    /// Explicit rectangular override (kept for callers that are not scenario Sensors).
    RectangularFov {
        half_width_deg: f64,
        half_height_deg: f64,
    },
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
    fov: Option<SensorFov>,
    tracking: bool,
    elevation_mask_deg: Option<f64>,
}

fn resolve(scenario: &Scenario, name: &str, minutes: f64, resolver: &StateResolver<'_>) -> Result<Point, AccessError> {
    let object = scenario.object(name).ok_or_else(|| AccessError::UnknownObject(name.to_string()))?;
    match object {
        ObjectRef::Sensor(sensor) => {
            let parent_name = sensor.parent.clone();
            let parent = resolve(scenario, &parent_name, minutes, resolver)?;
            let (lat, lon) = parent.lat_lon.ok_or(AccessError::NoState(parent_name.clone()))?;
            let boresight = match &sensor.boresight {
                Boresight::Fixed { az_deg, el_deg } => {
                    let (az, el) = (az_deg.to_radians(), el_deg.to_radians());
                    let enu = Vec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin());
                    Some(enu_to_ecef(enu, lat, lon))
                }
                Boresight::Tracking { target } => {
                    if scenario.object(target).is_none() {
                        return Err(AccessError::TrackingTargetMissing(target.clone()));
                    }
                    let target_point = resolve(scenario, target, minutes, resolver)?;
                    (target_point.position - parent.position).normalized()
                }
            };
            Ok(Point {
                position: parent.position,
                boresight,
                lat_lon: Some((lat, lon)),
                fov: Some(sensor.fov.clone()),
                tracking: matches!(sensor.boresight, Boresight::Tracking { .. }),
                elevation_mask_deg: parent.elevation_mask_deg,
            })
        }
        ObjectRef::Satellite(satellite) => {
            if satellite.body != BodyId::Earth {
                return Err(AccessError::NonEarthHost(name.to_string()));
            }
            let state = resolve_checked(resolver, name, Frame::Ecef, minutes)?;
            let (lat, lon, _) = ecef_to_geodetic(state.position);
            Ok(Point {
                position: state.position,
                boresight: state.velocity.normalized(),
                lat_lon: Some((lat, lon)),
                fov: None,
                tracking: false,
                elevation_mask_deg: None,
            })
        }
        ObjectRef::Facility(facility) => {
            if facility.body != BodyId::Earth {
                return Err(AccessError::NonEarthHost(name.to_string()));
            }
            let state = resolve_checked(resolver, name, Frame::Ecef, minutes)?;
            let (lat, lon, _) = scenario.object_subpoint(name, minutes)?;
            Ok(Point {
                position: state.position,
                boresight: None,
                lat_lon: Some((lat.to_radians(), lon.to_radians())),
                fov: None,
                tracking: false,
                elevation_mask_deg: Some(facility.elevation_mask_deg),
            })
        }
        ObjectRef::Target(target) => {
            if target.body != BodyId::Earth {
                return Err(AccessError::NonEarthHost(name.to_string()));
            }
            let state = resolve_checked(resolver, name, Frame::Ecef, minutes)?;
            let (lat, lon, _) = scenario.object_subpoint(name, minutes)?;
            Ok(Point {
                position: state.position,
                boresight: None,
                lat_lon: Some((lat.to_radians(), lon.to_radians())),
                fov: None,
                tracking: false,
                elevation_mask_deg: Some(target.elevation_mask_deg),
            })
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
    let (_, _, altitude_km) = ecef_to_geodetic(closest);
    altitude_km >= -1e-6
}

fn rect_fov_ok(boresight: Vec3, target: Vec3, up_ref: Vec3, half_width_deg: f64, half_height_deg: f64) -> bool {
    let f = match boresight.normalized() {
        Some(value) => value,
        None => return false,
    };
    let t = match target.normalized() {
        Some(value) => value,
        None => return false,
    };
    let reference = match up_ref.normalized() {
        Some(value) => value,
        None => return false,
    };
    let right = match f.cross(reference).normalized() {
        Some(value) => value,
        None => return false,
    };
    let up = right.cross(f);
    let az = dot(t, right).atan2(dot(t, f)).to_degrees();
    let el = dot(t, up).atan2(dot(t, f)).to_degrees();
    az.abs() <= half_width_deg && el.abs() <= half_height_deg
}

fn fov_visible(fov: &SensorFov, point: &Point, target: Vec3) -> bool {
    let boresight = match point.boresight {
        Some(value) => value,
        None => return false,
    };
    match fov {
        SensorFov::Cone { half_angle_deg } => angle_between_deg(boresight, target).is_some_and(|angle| angle <= *half_angle_deg),
        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
            rect_fov_ok(boresight, target, point.position, *half_width_deg, *half_height_deg)
        }
    }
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
            AccessConstraint::LineOfSight | AccessConstraint::Tracking | AccessConstraint::SensorFov => {}
        }
    }
    Ok(())
}

fn evaluate(scenario: &Scenario, request: &AccessRequest, minutes: f64, resolver: &StateResolver<'_>) -> Result<bool, AccessError> {
    let from = resolve(scenario, &request.from, minutes, resolver)?;
    let to = resolve(scenario, &request.to, minutes, resolver)?;
    let delta = to.position - from.position;
    let range = delta.norm();
    let elevation = match from.lat_lon {
        Some((lat, lon)) => {
            let enu = ecef_to_enu(delta, lat, lon);
            Some(enu.z.atan2(enu.x.hypot(enu.y)).to_degrees())
        }
        None => None,
    };
    if let Some(mask) = from.elevation_mask_deg {
        if elevation.is_none_or(|value| value < mask) {
            return Ok(false);
        }
    }
    for constraint in &request.constraints {
        let ok = match constraint {
            AccessConstraint::MinElevationDeg(minimum) => elevation.is_some_and(|value| value >= *minimum),
            AccessConstraint::RangeKm { min, max } => range >= *min && range <= *max,
            AccessConstraint::LineOfSight => los_clear(from.position, to.position),
            AccessConstraint::SensorFov => from.fov.as_ref().is_some_and(|fov| fov_visible(fov, &from, delta)),
            AccessConstraint::Tracking => from.tracking && from.fov.as_ref().is_some_and(|fov| fov_visible(fov, &from, delta)),
            AccessConstraint::ConeHalfAngleDeg(half) => {
                from.boresight.is_some_and(|boresight| angle_between_deg(boresight, delta).is_some_and(|angle| angle <= *half))
            }
            AccessConstraint::RectangularFov { half_width_deg, half_height_deg } => {
                from.boresight.is_some_and(|boresight| rect_fov_ok(boresight, delta, from.position, *half_width_deg, *half_height_deg))
            }
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn refine(
    scenario: &Scenario,
    request: &AccessRequest,
    lo: f64,
    hi: f64,
    lo_ok: bool,
    tolerance_min: f64,
    resolver: &StateResolver<'_>,
) -> Result<f64, AccessError> {
    let mut a = lo;
    let mut b = hi;
    for _ in 0..BISECTION_STEPS {
        if b - a <= tolerance_min {
            break;
        }
        let mid = 0.5 * (a + b);
        let mid_ok = evaluate(scenario, request, mid, resolver).map_err(|error| interior_dependency(mid, error))?;
        if mid_ok == lo_ok {
            a = mid;
        } else {
            b = mid;
        }
    }
    Ok(0.5 * (a + b))
}

/// Test shorthand only. Production callers pass the engine's mission-state resolver to
/// [`compute_access_with_resolver`], so access never sees a second state source.
#[cfg(test)]
fn compute_access(scenario: &Scenario, request: &AccessRequest) -> Result<Vec<AccessWindow>, AccessError> {
    compute_access_with_resolver(scenario, request, &|name, frame, minutes| scenario.object_state(name, frame, minutes))
}

/// Error class for traces; object names inside errors are user data and are never traced.
fn error_class(error: &AccessError) -> &'static str {
    match error {
        AccessError::UnknownObject(_) => "unknown_object",
        AccessError::NoState(_) => "no_state",
        AccessError::InvalidRequest(_) => "invalid_request",
        AccessError::InvalidConstraint(_) => "invalid_constraint",
        AccessError::TrackingTargetMissing(_) => "tracking_target_missing",
        AccessError::NonEarthHost(_) => "non_earth_host",
        AccessError::TooManySamples => "too_many_samples",
        AccessError::Dependency { .. } | AccessError::InteriorDependency { .. } => "dependency",
        AccessError::Scenario(_) => "scenario",
    }
}

/// Evaluate both endpoints at the window start and stop before any interior sample or refinement,
/// through the same path sampling uses, so a missing state dependency (GM, host source, kernel
/// coverage, non-Earth host) fails at once and names the bound instead of surfacing mid-sampling.
fn preflight(scenario: &Scenario, request: &AccessRequest, resolver: &StateResolver<'_>) -> Result<(), AccessError> {
    for (bound, minutes) in [("start", request.start_minutes), ("stop", request.stop_minutes)] {
        let result = evaluate(scenario, request, minutes, resolver).map(|_| ());
        stkcraft_trace::function_result("access::preflight", || {
            let input = stkcraft_trace::json!({
                "bound": bound, "minutes_from_scenario_epoch": minutes, "time_scale": "TAI", "frame": "ECEF",
                "constraints": request.constraints.len(),
            });
            match &result {
                Ok(()) => stkcraft_trace::json!({"input": input, "output": {"available": true}}),
                Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error)}),
            }
        });
        // Only a failed state resolution is a missing dependency; structural errors (non-Earth host,
        // missing tracking target or parent position) keep their own variant.
        result.map_err(|source| match source {
            AccessError::Scenario(_) => AccessError::Dependency { bound, minutes, source: Box::new(source) },
            other => other,
        })?;
    }
    Ok(())
}

/// A state resolution that failed at `minutes` inside the window, after the preflight passed both
/// bounds, becomes `InteriorDependency` naming that minute; structural errors keep their variant.
/// DEBUG contract `access::interior_dependency`: the minutes from the scenario epoch (TAI) and the
/// source error class in; the resulting class out. Object names and error texts are never traced.
fn interior_dependency(minutes: f64, error: AccessError) -> AccessError {
    let source_class = error_class(&error);
    let result = match error {
        AccessError::Scenario(_) => AccessError::InteriorDependency { minutes, source: Box::new(error) },
        other => other,
    };
    stkcraft_trace::function_result("access::interior_dependency", || {
        stkcraft_trace::json!({"input": {"minutes_from_scenario_epoch": minutes, "time_scale": "TAI", "source": source_class},
            "output": {"class": error_class(&result)}})
    });
    result
}

/// Minutes at which a dependency failed, for traces.
fn failed_minutes(error: &AccessError) -> Option<f64> {
    match error {
        AccessError::Dependency { minutes, .. } | AccessError::InteriorDependency { minutes, .. } => Some(*minutes),
        _ => None,
    }
}

pub fn compute_access_with_resolver(
    scenario: &Scenario,
    request: &AccessRequest,
    resolver: &StateResolver<'_>,
) -> Result<Vec<AccessWindow>, AccessError> {
    let result = compute_access_untraced(scenario, request, resolver);
    stkcraft_trace::function_result("access::compute_access_with_resolver", || {
        let input = stkcraft_trace::json!({
            "start_minutes": request.start_minutes, "stop_minutes": request.stop_minutes, "time_scale": "TAI",
            "step_s": request.step_s, "tolerance_s": request.tolerance_s, "constraints": request.constraints.len(),
        });
        match &result {
            Ok(windows) => stkcraft_trace::json!({"input": input, "output": {"windows": windows.len()}}),
            Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error), "failed_at_minutes": failed_minutes(error)}),
        }
    });
    result
}

fn compute_access_untraced(scenario: &Scenario, request: &AccessRequest, resolver: &StateResolver<'_>) -> Result<Vec<AccessWindow>, AccessError> {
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
    preflight(scenario, request, resolver)?;
    let steps = sample_count as u64;
    let step_minutes = request.step_s / 60.0;
    let tolerance_minutes = request.tolerance_s / 60.0;
    let mut windows = Vec::new();
    let mut current_start: Option<f64> = None;
    let mut previous_time = request.start_minutes;
    let mut previous_ok = evaluate(scenario, request, previous_time, resolver).map_err(|error| interior_dependency(previous_time, error))?;
    if previous_ok {
        current_start = Some(previous_time);
    }
    for index in 1..=steps {
        let time = if index == steps { request.stop_minutes } else { request.start_minutes + index as f64 * step_minutes };
        let ok = evaluate(scenario, request, time, resolver).map_err(|error| interior_dependency(time, error))?;
        if ok != previous_ok {
            let boundary = refine(scenario, request, previous_time, time, previous_ok, tolerance_minutes, resolver)?;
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
    use stkcraft_scenario::OrbitElements;

    const ISS: &str = "ISS (ZARYA)";

    fn facility_below_iss() -> Scenario {
        let mut scenario = Scenario::sample();
        let (lat, lon, _) = scenario.object_subpoint(ISS, 0.0).unwrap();
        scenario.add_facility("GS", lat, lon, 0.0, None).unwrap();
        scenario
    }

    #[test]
    fn access_rejects_a_resolver_returning_the_wrong_frame() {
        let scenario = facility_below_iss();
        let request = request("GS", ISS, Vec::new());
        let resolver = |name: &str, _frame: Frame, minutes: f64| scenario.object_state(name, Frame::Icrf, minutes);
        let error = compute_access_with_resolver(&scenario, &request, &resolver).unwrap_err();
        assert!(error.to_string().contains("frame"), "{error}");
        let non_finite = |name: &str, frame: Frame, minutes: f64| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            state.velocity.x = f64::NAN;
            Ok(state)
        };
        let error = compute_access_with_resolver(&scenario, &request, &non_finite).unwrap_err();
        assert!(error.to_string().contains("non-finite"), "{error}");
    }

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn missing_dependency_at_the_stop_bound_fails_before_interior_sampling() {
        let scenario = equator_facility();
        let calls = std::cell::Cell::new(0_usize);
        let failing_late = |name: &str, frame: Frame, minutes: f64| {
            calls.set(calls.get() + 1);
            if name == ISS && minutes > 9.0 {
                return Err(ScenarioError::InvalidValue("SPK host coverage ends".into()));
            }
            straight_pass(name, frame, minutes)
        };
        let request = window_request("EQ", ISS, (-10.0, 10.0), 1.0, 0.5, vec![AccessConstraint::MinElevationDeg(10.0)]);
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let error = compute_access_with_resolver(&scenario, &request, &failing_late).unwrap_err();
        let windows = compute_access_with_resolver(&scenario, &request, &straight_pass).unwrap();
        drop(guard);
        assert!(matches!(&error, AccessError::Dependency { bound: "stop", minutes, .. } if *minutes == 10.0), "{error}");
        assert!(error.to_string().contains("stop bound") && error.to_string().contains("SPK host coverage ends"), "{error}");
        assert!(calls.get() <= 4, "{} resolver calls before the dependency error; interior samples were evaluated", calls.get());
        assert_eq!(windows.len(), 1);
        let records = sink.0.lock().unwrap();
        let named = |name: &str| records.iter().filter(|record| record["function"] == name).cloned().collect::<Vec<_>>();
        let preflight = named("access::preflight");
        assert!(preflight.iter().any(|record| record["input"]["bound"] == "stop" && record["error"] == "scenario"));
        assert!(preflight.iter().any(|record| record["input"]["bound"] == "start" && record["output"]["available"] == true));
        let computed = named("access::compute_access_with_resolver");
        assert!(computed.iter().any(|record| record["error"] == "dependency"));
        assert!(computed.iter().any(|record| record["output"]["windows"] == 1));
        assert!(
            records.iter().all(|record| !record.to_string().contains(ISS) && !record.to_string().contains("\"EQ\"")),
            "object names are not traced"
        );
    }

    /// A state that fails only inside the window (after both bounds passed the preflight) names the
    /// minute it failed at, returns no windows, and is traced by class and minute without names.
    #[test]
    fn a_dependency_failing_inside_the_interval_names_its_minute() {
        let scenario = equator_facility();
        let failing_inside = |name: &str, frame: Frame, minutes: f64| {
            if name == ISS && minutes > 2.0 && minutes < 4.0 {
                return Err(ScenarioError::InvalidValue("SPK host coverage has a hole".into()));
            }
            straight_pass(name, frame, minutes)
        };
        let request = window_request("EQ", ISS, (-10.0, 10.0), 60.0, 0.5, vec![AccessConstraint::MinElevationDeg(10.0)]);
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let error = compute_access_with_resolver(&scenario, &request, &failing_inside).unwrap_err();
        drop(guard);
        let failed = match &error {
            AccessError::InteriorDependency { minutes, source } => {
                assert!(matches!(source.as_ref(), AccessError::Scenario(_)), "{source}");
                *minutes
            }
            other => panic!("expected an interior dependency error, got {other}"),
        };
        assert!(failed > 2.0 && failed <= 4.0, "the failing minute lies in the hole: {failed}");
        let text = error.to_string();
        assert!(text.contains("inside the interval at") && text.contains("SPK host coverage has a hole"), "{text}");
        let records = sink.0.lock().unwrap();
        let named = |name: &str| records.iter().filter(|record| record["function"] == name).cloned().collect::<Vec<_>>();
        let preflight = named("access::preflight");
        assert_eq!(preflight.len(), 2, "{preflight:?}");
        assert!(preflight.iter().all(|record| record["output"]["available"] == true), "both bounds pass: {preflight:?}");
        let computed = named("access::compute_access_with_resolver");
        assert_eq!(computed.len(), 1);
        assert_eq!(computed[0]["error"], "dependency");
        assert_eq!(computed[0]["failed_at_minutes"].as_f64(), Some(failed));
        let interior = named("access::interior_dependency");
        assert_eq!(interior.len(), 1, "{interior:?}");
        assert_eq!(interior[0]["input"]["source"], "scenario");
        assert_eq!(interior[0]["output"]["class"], "dependency");
        assert!(records.iter().all(|record| !record.to_string().contains(ISS) && !record.to_string().contains("hole")), "names or text in traces");
    }

    /// A state that fails only near a window boundary, between two grid samples, fails during the
    /// boundary refinement; the error names the minute the refinement evaluated, not a bracket end.
    #[test]
    fn a_dependency_failing_during_refinement_names_the_refined_minute() {
        let scenario = equator_facility();
        let constraints = vec![AccessConstraint::MinElevationDeg(10.0)];
        let clear =
            compute_access_with_resolver(&scenario, &window_request("EQ", ISS, (-10.0, 10.0), 60.0, 0.5, constraints.clone()), &straight_pass)
                .unwrap();
        let rise = clear.first().expect("one pass").start_minutes;
        // The grid puts the rise exactly halfway between two samples, so only refinement goes near it.
        let request = window_request("EQ", ISS, (rise - 9.5, rise + 10.5), 60.0, 0.5, constraints);
        let failures = std::cell::RefCell::new(Vec::new());
        let failing_near_rise = |name: &str, frame: Frame, minutes: f64| {
            if name == ISS && (minutes - rise).abs() < 0.2 {
                failures.borrow_mut().push(minutes);
                return Err(ScenarioError::InvalidValue("SPK host coverage has a hole".into()));
            }
            straight_pass(name, frame, minutes)
        };
        let error = compute_access_with_resolver(&scenario, &request, &failing_near_rise).unwrap_err();
        let first_failure = *failures.borrow().first().expect("the refinement reached the failing band");
        match &error {
            AccessError::InteriorDependency { minutes, .. } => {
                assert_eq!(*minutes, first_failure, "the error names the minute that failed");
                assert!((minutes - rise).abs() < 0.2, "{minutes} vs rise {rise}");
            }
            other => panic!("expected an interior dependency error, got {other}"),
        }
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
    fn non_earth_hosts_are_rejected_even_if_resolver_returns_earth_frame() {
        let mut scenario = facility_below_iss();
        scenario.add_facility_on_body("MARS-BASE", BodyId::Mars, 0.0, 0.0, 0.0, None).unwrap();
        scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, 0.0, 0.0, 0.0, None).unwrap();
        let elements = OrbitElements {
            dynamical_convention: stkcraft_scenario::DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
            frame: stkcraft_scenario::ElementFrame::Icrf,
            semi_major_axis_km: 4000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        };
        scenario.add_satellite_orbit("MARS-SAT", BodyId::Mars, Some(elements), None, None).unwrap();
        scenario.add_sensor("MARS-SENSOR", "MARS-BASE", 5.0, 0.0, 0.0, None).unwrap();
        scenario.add_sensor("MARS-SAT-SENSOR", "MARS-SAT", 5.0, 0.0, 0.0, None).unwrap();
        // A resolver can return a valid-looking ECEF state even for another body's object.
        let resolver = |_: &str, frame: Frame, minutes: f64| scenario.object_state(ISS, frame, minutes);
        for (from, to) in [("MARS-BASE", "MARS-TARGET"), ("GS", "MARS-SAT"), ("MARS-SAT", "GS"), ("MARS-SENSOR", "GS"), ("GS", "MARS-SAT-SENSOR")] {
            let error = compute_access_with_resolver(&scenario, &request(from, to, Vec::new()), &resolver).unwrap_err();
            assert!(error.to_string().contains("non-Earth"), "{from} -> {to}: {error}");
        }
    }

    #[test]
    fn non_earth_tracking_target_is_rejected() {
        let mut scenario = facility_below_iss();
        scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, 0.0, 0.0, 0.0, None).unwrap();
        scenario
            .add_sensor_with_fov("S", "GS", SensorFov::Cone { half_angle_deg: 10.0 }, Boresight::Tracking { target: "MARS-TARGET".into() }, None)
            .unwrap();
        let resolver = |_: &str, frame: Frame, minutes: f64| scenario.object_state(ISS, frame, minutes);
        let error = compute_access_with_resolver(&scenario, &request("S", ISS, vec![AccessConstraint::Tracking]), &resolver).unwrap_err();
        assert!(error.to_string().contains("non-Earth"), "{error}");
    }

    fn sensor_pointing_at(scenario: &Scenario, from: &str, target: &str) -> (f64, f64) {
        let from_state = scenario.object_state(from, Frame::Ecef, 0.0).unwrap();
        let target_state = scenario.object_state(target, Frame::Ecef, 0.0).unwrap();
        let (lat, lon, _) = scenario.object_subpoint(from, 0.0).unwrap();
        let enu = ecef_to_enu(target_state.position - from_state.position, lat.to_radians(), lon.to_radians());
        let az = enu.x.atan2(enu.y).to_degrees();
        let el = enu.z.atan2(enu.x.hypot(enu.y)).to_degrees();
        (az, el)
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

    fn test_point(boresight: Vec3) -> Point {
        Point {
            position: Vec3::new(0.0, 0.0, 7_000.0),
            boresight: Some(boresight),
            lat_lon: None,
            fov: None,
            tracking: false,
            elevation_mask_deg: None,
        }
    }

    #[test]
    fn cone_and_rect_boundaries() {
        let point = test_point(Vec3::new(1.0, 0.0, 0.0));
        let cone = SensorFov::Cone { half_angle_deg: 10.0 };
        let inside = Vec3::new(1.0, 10.0_f64.to_radians().tan(), 0.0);
        let outside = Vec3::new(1.0, 10.5_f64.to_radians().tan(), 0.0);
        assert!(fov_visible(&cone, &point, inside));
        assert!(!fov_visible(&cone, &point, outside));

        let rect = SensorFov::Rectangular { half_width_deg: 10.0, half_height_deg: 5.0 };
        let inside = Vec3::new(1.0, 9.0_f64.to_radians().tan(), 4.0_f64.to_radians().tan());
        let outside_az = Vec3::new(1.0, 11.0_f64.to_radians().tan(), 4.0_f64.to_radians().tan());
        let outside_el = Vec3::new(1.0, 9.0_f64.to_radians().tan(), 6.0_f64.to_radians().tan());
        assert!(fov_visible(&rect, &point, inside));
        assert!(!fov_visible(&rect, &point, outside_az));
        assert!(!fov_visible(&rect, &point, outside_el));
    }

    #[test]
    fn fixed_sensor_fov_access_works() {
        let mut scenario = facility_below_iss();
        let (az, el) = sensor_pointing_at(&scenario, "GS", ISS);
        scenario.add_sensor_with_fov("S", "GS", SensorFov::Cone { half_angle_deg: 5.0 }, Boresight::Fixed { az_deg: az, el_deg: el }, None).unwrap();
        let windows = compute_access(&scenario, &request("S", ISS, vec![AccessConstraint::SensorFov])).unwrap();
        assert!(!windows.is_empty());
    }

    #[test]
    fn tracking_uses_target_direction_and_missing_target_errors() {
        let mut scenario = facility_below_iss();
        scenario
            .add_sensor_with_fov("S", "GS", SensorFov::Cone { half_angle_deg: 2.0 }, Boresight::Tracking { target: ISS.to_string() }, None)
            .unwrap();
        let windows = compute_access(&scenario, &request("S", ISS, vec![AccessConstraint::Tracking])).unwrap();
        assert!(!windows.is_empty());

        // Simulate a project whose tracking target was removed out-of-band: the sensor still
        // exists but its tracking target cannot be resolved.
        let sensor = scenario.sensors.iter_mut().find(|sensor| sensor.name == "S").unwrap();
        sensor.boresight = Boresight::Tracking { target: "GONE".to_string() };
        let error = compute_access(&scenario, &request("S", ISS, vec![AccessConstraint::Tracking])).unwrap_err();
        assert!(matches!(error, AccessError::TrackingTargetMissing(_)), "unexpected error: {error:?}");
    }

    #[test]
    fn elevation_mask_filters_access() {
        let mut low = facility_below_iss();
        let (lat, lon, _) = low.object_subpoint(ISS, 0.0).unwrap();
        low.set_facility("GS", lat, lon, 0.0, 0.0, None).unwrap();
        let mut high = low.clone();
        high.set_facility("GS", lat, lon, 0.0, 89.0, None).unwrap();
        let low_windows = compute_access(&low, &request("GS", ISS, Vec::new())).unwrap();
        let high_windows = compute_access(&high, &request("GS", ISS, Vec::new())).unwrap();
        let duration = |windows: &[AccessWindow]| windows.iter().map(|w| w.stop_minutes - w.start_minutes).sum::<f64>();
        assert!(!low_windows.is_empty());
        assert!(duration(&high_windows) < duration(&low_windows));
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

    // N4: interval refinement checked against closed-form geometry and brute-force sampling.
    use stkcraft_scenario::ObjectState;

    const EQUATOR_RADIUS_KM: f64 = 6378.137;
    const PASS_ALTITUDE_KM: f64 = 500.0;
    const PASS_SPEED_KM_S: f64 = 7.0;

    fn equator_facility() -> Scenario {
        let mut scenario = Scenario::sample();
        scenario.add_facility("EQ", 0.0, 0.0, 0.0, None).unwrap();
        scenario
    }

    /// Synthetic ECEF geometry: the satellite moves east in a straight line 500 km above a
    /// facility at latitude 0, longitude 0, so elevation is atan2(h, |v t|) and range is
    /// sqrt(h^2 + (v t)^2). Every window boundary therefore has a closed form.
    fn straight_pass(name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        let (position, velocity) = if name == ISS {
            (Vec3::new(EQUATOR_RADIUS_KM + PASS_ALTITUDE_KM, PASS_SPEED_KM_S * minutes * 60.0, 0.0), Vec3::new(0.0, PASS_SPEED_KM_S, 0.0))
        } else {
            (Vec3::new(EQUATOR_RADIUS_KM, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0))
        };
        Ok(ObjectState { position, velocity, frame, parent_body: BodyId::Earth })
    }

    fn window_request(
        from: &str,
        to: &str,
        span_minutes: (f64, f64),
        step_s: f64,
        tolerance_s: f64,
        constraints: Vec<AccessConstraint>,
    ) -> AccessRequest {
        AccessRequest {
            from: from.to_string(),
            to: to.to_string(),
            start_minutes: span_minutes.0,
            stop_minutes: span_minutes.1,
            step_s,
            tolerance_s,
            constraints,
        }
    }

    /// Reference windows from evaluating the constraint predicate on a dense grid; each boundary
    /// is the last/first satisfied grid sample, so it is within one grid step of the true crossing.
    fn brute_force_windows(scenario: &Scenario, request: &AccessRequest, grid_s: f64, resolver: &StateResolver<'_>) -> Vec<AccessWindow> {
        let span_s = (request.stop_minutes - request.start_minutes) * 60.0;
        let count = (span_s / grid_s).ceil() as u64;
        let mut windows = Vec::new();
        let mut open: Option<f64> = None;
        let mut last_true = request.start_minutes;
        for index in 0..=count {
            let minutes = (request.start_minutes + index as f64 * grid_s / 60.0).min(request.stop_minutes);
            let ok = evaluate(scenario, request, minutes, resolver).unwrap();
            match (ok, open) {
                (true, None) => open = Some(minutes),
                (false, Some(start)) => {
                    windows.push(AccessWindow { start_minutes: start, stop_minutes: last_true });
                    open = None;
                }
                _ => {}
            }
            if ok {
                last_true = minutes;
            }
        }
        if let Some(start) = open {
            windows.push(AccessWindow { start_minutes: start, stop_minutes: last_true });
        }
        windows
    }

    #[test]
    fn refined_boundaries_match_closed_form_within_tolerance() {
        let scenario = equator_facility();
        let elevation_cases = [(10.0_f64, 30.0, 0.01), (30.0, 10.0, 0.5), (60.0, 7.0, 1e-3)].map(|(min_elevation_deg, step_s, tolerance_s)| {
            let half_s = PASS_ALTITUDE_KM / (PASS_SPEED_KM_S * min_elevation_deg.to_radians().tan());
            (AccessConstraint::MinElevationDeg(min_elevation_deg), half_s, step_s, tolerance_s)
        });
        let max_range_km = 1_000.0_f64;
        let range_half_s = (max_range_km * max_range_km - PASS_ALTITUDE_KM * PASS_ALTITUDE_KM).sqrt() / PASS_SPEED_KM_S;
        let range_case = (AccessConstraint::RangeKm { min: 0.0, max: max_range_km }, range_half_s, 20.0, 0.05);
        for (constraint, half_s, step_s, tolerance_s) in elevation_cases.into_iter().chain([range_case]) {
            let request = window_request("EQ", ISS, (-10.0, 10.0), step_s, tolerance_s, vec![constraint.clone()]);
            let windows = compute_access_with_resolver(&scenario, &request, &straight_pass).unwrap();
            assert_eq!(windows.len(), 1, "{constraint:?}: {windows:?}");
            let start_error_s = windows[0].start_minutes * 60.0 + half_s;
            let stop_error_s = windows[0].stop_minutes * 60.0 - half_s;
            assert!(start_error_s.abs() <= tolerance_s, "{constraint:?}: start error {start_error_s} s > {tolerance_s} s");
            assert!(stop_error_s.abs() <= tolerance_s, "{constraint:?}: stop error {stop_error_s} s > {tolerance_s} s");
        }
    }

    #[test]
    fn solver_matches_brute_force_sampling_on_sgp4_pass() {
        let scenario = facility_below_iss();
        let resolver = |name: &str, frame: Frame, minutes: f64| scenario.object_state(name, frame, minutes);
        let grid_s = 1.0;
        let constraint_sets = [
            vec![AccessConstraint::MinElevationDeg(5.0)],
            vec![AccessConstraint::MinElevationDeg(20.0), AccessConstraint::RangeKm { min: 0.0, max: 1_500.0 }],
            vec![AccessConstraint::LineOfSight],
        ];
        for constraints in constraint_sets {
            let request = window_request("GS", ISS, (-50.0, 50.0), 60.0, 0.1, constraints.clone());
            let solved = compute_access_with_resolver(&scenario, &request, &resolver).unwrap();
            let brute = brute_force_windows(&scenario, &request, grid_s, &resolver);
            assert!(!brute.is_empty(), "{constraints:?}: reference sampling found no pass");
            assert_eq!(solved.len(), brute.len(), "{constraints:?}: solved {solved:?} brute {brute:?}");
            let bound_s = grid_s + request.tolerance_s;
            for (solved, brute) in solved.iter().zip(&brute) {
                let start_diff_s = (solved.start_minutes - brute.start_minutes) * 60.0;
                let stop_diff_s = (solved.stop_minutes - brute.stop_minutes) * 60.0;
                assert!(start_diff_s.abs() <= bound_s, "{constraints:?}: start differs by {start_diff_s} s");
                assert!(stop_diff_s.abs() <= bound_s, "{constraints:?}: stop differs by {stop_diff_s} s");
            }
        }
    }

    #[test]
    fn windows_shorter_than_the_sampling_step_are_not_guaranteed() {
        // Documented sampling contract: only windows longer than step_s are guaranteed to be
        // detected. An 80 deg pass lasts about 25 s; 120 s samples at -90 s and +30 s miss it.
        let scenario = equator_facility();
        let constraints = vec![AccessConstraint::MinElevationDeg(80.0)];
        let coarse = window_request("EQ", ISS, (-9.5, 10.0), 120.0, 0.5, constraints.clone());
        assert!(compute_access_with_resolver(&scenario, &coarse, &straight_pass).unwrap().is_empty());
        let fine = window_request("EQ", ISS, (-9.5, 10.0), 10.0, 0.5, constraints);
        let windows = compute_access_with_resolver(&scenario, &fine, &straight_pass).unwrap();
        assert_eq!(windows.len(), 1, "{windows:?}");
        let expected_s = 2.0 * PASS_ALTITUDE_KM / (PASS_SPEED_KM_S * 80.0_f64.to_radians().tan());
        let duration_s = (windows[0].stop_minutes - windows[0].start_minutes) * 60.0;
        assert!((duration_s - expected_s).abs() <= 2.0 * fine.tolerance_s, "duration {duration_s} s, expected {expected_s} s");
    }
}
