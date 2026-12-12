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
    stkcraft_trace::function(
        "access::resolve",
        || serde_json::json!({"object_name_redacted":true,"minutes":minutes}),
        || {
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
        },
        |value| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","position_km":[v.position.x,v.position.y,v.position.z],"boresight":v.boresight.map(|b| [b.x,b.y,b.z]),"tracking":v.tracking,"elevation_mask_deg":v.elevation_mask_deg})
            }
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    stkcraft_trace::function(
        "access::dot",
        || serde_json::json!({"a":[a.x,a.y,a.z],"b":[b.x,b.y,b.z]}),
        || a.x * b.x + a.y * b.y + a.z * b.z,
        |value| serde_json::json!({"value":value}),
    )
}

fn angle_between_deg(a: Vec3, b: Vec3) -> Option<f64> {
    stkcraft_trace::function(
        "access::angle_between_deg",
        || serde_json::json!({"a":[a.x,a.y,a.z],"b":[b.x,b.y,b.z]}),
        || {
            let na = a.norm();
            let nb = b.norm();
            if na <= 1e-12 || nb <= 1e-12 {
                return None;
            }
            Some((dot(a, b) / (na * nb)).clamp(-1.0, 1.0).acos().to_degrees())
        },
        |value| serde_json::json!({"angle_deg":value}),
    )
}

fn los_clear(a: Vec3, b: Vec3) -> bool {
    stkcraft_trace::function(
        "access::los_clear",
        || serde_json::json!({"a":[a.x,a.y,a.z],"b":[b.x,b.y,b.z]}),
        || {
            let d = b - a;
            let dd = dot(d, d);
            let t = if dd <= 0.0 { 0.0 } else { (-dot(a, d) / dd).clamp(0.0, 1.0) };
            let closest = a + d.scale(t);
            let (_, _, altitude_km) = ecef_to_geodetic(closest);
            altitude_km >= -1e-6
        },
        |value| serde_json::json!({"clear":value}),
    )
}

fn rect_fov_ok(boresight: Vec3, target: Vec3, up_ref: Vec3, half_width_deg: f64, half_height_deg: f64) -> bool {
    stkcraft_trace::function(
        "access::rect_fov_ok",
        || serde_json::json!({"boresight":[boresight.x,boresight.y,boresight.z],"target":[target.x,target.y,target.z],"up_ref":[up_ref.x,up_ref.y,up_ref.z],"half_width_deg":half_width_deg,"half_height_deg":half_height_deg}),
        || {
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
        },
        |value| serde_json::json!({"inside":value}),
    )
}

fn fov_visible(fov: &SensorFov, point: &Point, target: Vec3) -> bool {
    stkcraft_trace::function(
        "access::fov_visible",
        || serde_json::json!({"fov":format!("{fov:?}"),"boresight":point.boresight.map(|b|[b.x,b.y,b.z]),"target":[target.x,target.y,target.z]}),
        || {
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
        },
        |value| serde_json::json!({"visible":value}),
    )
}

fn validate_request(request: &AccessRequest) -> Result<(), AccessError> {
    stkcraft_trace::function(
        "access::validate_request",
        || serde_json::json!({"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraint_count":request.constraints.len(),"constraints":request.constraints.iter().take(32).map(|c| format!("{c:?}")).collect::<Vec<_>>(),"object_names_redacted":true}),
        || {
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
        },
        |value| match value {
            Ok(()) => serde_json::json!({"result":"ok"}),
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
}

fn evaluate(scenario: &Scenario, request: &AccessRequest, minutes: f64, resolver: &StateResolver<'_>) -> Result<bool, AccessError> {
    stkcraft_trace::function(
        "access::evaluate",
        || serde_json::json!({"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraint_count":request.constraints.len(),"constraints":request.constraints.iter().take(32).map(|c| format!("{c:?}")).collect::<Vec<_>>(),"object_names_redacted":true,"minutes":minutes}),
        || {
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
            if let Some(mask) = from.elevation_mask_deg
                && elevation.is_none_or(|value| value < mask)
            {
                return Ok(false);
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
        },
        |value| match value {
            Ok(v) => serde_json::json!({"result":"ok","visible":v}),
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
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
    stkcraft_trace::function(
        "access::refine",
        || serde_json::json!({"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraint_count":request.constraints.len(),"constraints":request.constraints.iter().take(32).map(|c| format!("{c:?}")).collect::<Vec<_>>(),"object_names_redacted":true,"lo_minutes":lo,"hi_minutes":hi,"lo_ok":lo_ok,"tolerance_minutes":tolerance_min}),
        || {
            let mut a = lo;
            let mut b = hi;
            for _ in 0..BISECTION_STEPS {
                if b - a <= tolerance_min {
                    break;
                }
                let mid = 0.5 * (a + b);
                let mid_ok = evaluate(scenario, request, mid, resolver)?;
                if mid_ok == lo_ok {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            Ok(0.5 * (a + b))
        },
        |value| match value {
            Ok(v) => serde_json::json!({"result":"ok","boundary_minutes":v}),
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
}

pub fn compute_access(scenario: &Scenario, request: &AccessRequest) -> Result<Vec<AccessWindow>, AccessError> {
    stkcraft_trace::function(
        "access::compute_access",
        || serde_json::json!({"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraint_count":request.constraints.len(),"constraints":request.constraints.iter().take(32).map(|c| format!("{c:?}")).collect::<Vec<_>>(),"object_names_redacted":true}),
        || compute_access_with_resolver(scenario, request, &|name, frame, minutes| scenario.object_state(name, frame, minutes)),
        |value| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","count":v.len(),"windows":v.iter().take(64).map(|w| [w.start_minutes,w.stop_minutes]).collect::<Vec<_>>(),"truncated":v.len()>64})
            }
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
}

pub fn compute_access_with_resolver(
    scenario: &Scenario,
    request: &AccessRequest,
    resolver: &StateResolver<'_>,
) -> Result<Vec<AccessWindow>, AccessError> {
    stkcraft_trace::function(
        "access::compute_access_with_resolver",
        || serde_json::json!({"start_minutes":request.start_minutes,"stop_minutes":request.stop_minutes,"step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraint_count":request.constraints.len(),"constraints":request.constraints.iter().take(32).map(|c| format!("{c:?}")).collect::<Vec<_>>(),"object_names_redacted":true}),
        || {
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
            let mut previous_ok = evaluate(scenario, request, previous_time, resolver)?;
            if previous_ok {
                current_start = Some(previous_time);
            }
            for index in 1..=steps {
                let time = if index == steps { request.stop_minutes } else { request.start_minutes + index as f64 * step_minutes };
                let ok = evaluate(scenario, request, time, resolver)?;
                if ok != previous_ok {
                    let boundary = refine(scenario, request, previous_time, time, previous_ok, tolerance_minutes, resolver)?;
                    if ok {
                        current_start = Some(boundary);
                    } else if let Some(start) = current_start.take()
                        && boundary > start
                    {
                        windows.push(AccessWindow { start_minutes: start, stop_minutes: boundary });
                    }
                }
                previous_time = time;
                previous_ok = ok;
            }
            if let Some(start) = current_start
                && request.stop_minutes > start
            {
                windows.push(AccessWindow { start_minutes: start, stop_minutes: request.stop_minutes });
            }
            let mut merged: Vec<AccessWindow> = Vec::with_capacity(windows.len());
            for window in windows {
                if let Some(last) = merged.last_mut()
                    && window.start_minutes - last.stop_minutes <= tolerance_minutes
                {
                    last.stop_minutes = window.stop_minutes;
                    continue;
                }
                merged.push(window);
            }
            Ok(merged)
        },
        |value| match value {
            Ok(v) => {
                serde_json::json!({"result":"ok","count":v.len(),"windows":v.iter().take(64).map(|w| [w.start_minutes,w.stop_minutes]).collect::<Vec<_>>(),"truncated":v.len()>64})
            }
            Err(e) => serde_json::json!({"result":"error","error_class":format!("{e:?}").split('(').next().unwrap_or("unknown")}),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_scenario::OrbitElements;

    const ISS: &str = "ISS (ZARYA)";

    fn facility_below_iss() -> Scenario {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::facility_below_iss", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = Scenario::sample();
            let (lat, lon, _) = scenario.object_subpoint(ISS, 0.0).unwrap();
            scenario.add_facility("GS", lat, lon, 0.0, None).unwrap();
            scenario
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn access_rejects_a_resolver_returning_the_wrong_frame() {
        let __trace =
            stkcraft_trace::begin("crates::access::src::lib::access_rejects_a_resolver_returning_the_wrong_frame", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn request(from: &str, to: &str, constraints: Vec<AccessConstraint>) -> AccessRequest {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::request", || stkcraft_trace::json!({"from":"redacted", "to":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || AccessRequest {
            from: from.to_string(),
            to: to.to_string(),
            start_minutes: -2.0,
            stop_minutes: 2.0,
            step_s: 10.0,
            tolerance_s: 0.5,
            constraints,
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn non_earth_hosts_are_rejected_even_if_resolver_returns_earth_frame() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::non_earth_hosts_are_rejected_even_if_resolver_returns_earth_frame", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
            for (from, to) in [("MARS-BASE", "MARS-TARGET"), ("GS", "MARS-SAT"), ("MARS-SAT", "GS"), ("MARS-SENSOR", "GS"), ("GS", "MARS-SAT-SENSOR")]
            {
                let error = compute_access_with_resolver(&scenario, &request(from, to, Vec::new()), &resolver).unwrap_err();
                assert!(error.to_string().contains("non-Earth"), "{from} -> {to}: {error}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn non_earth_tracking_target_is_rejected() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::non_earth_tracking_target_is_rejected", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = facility_below_iss();
            scenario.add_target_on_body("MARS-TARGET", BodyId::Mars, 0.0, 0.0, 0.0, None).unwrap();
            scenario
                .add_sensor_with_fov("S", "GS", SensorFov::Cone { half_angle_deg: 10.0 }, Boresight::Tracking { target: "MARS-TARGET".into() }, None)
                .unwrap();
            let resolver = |_: &str, frame: Frame, minutes: f64| scenario.object_state(ISS, frame, minutes);
            let error = compute_access_with_resolver(&scenario, &request("S", ISS, vec![AccessConstraint::Tracking]), &resolver).unwrap_err();
            assert!(error.to_string().contains("non-Earth"), "{error}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn sensor_pointing_at(scenario: &Scenario, from: &str, target: &str) -> (f64, f64) {
        let __trace =
            stkcraft_trace::begin("crates::access::src::lib::sensor_pointing_at", || stkcraft_trace::json!({"from":"redacted", "target":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let from_state = scenario.object_state(from, Frame::Ecef, 0.0).unwrap();
            let target_state = scenario.object_state(target, Frame::Ecef, 0.0).unwrap();
            let (lat, lon, _) = scenario.object_subpoint(from, 0.0).unwrap();
            let enu = ecef_to_enu(target_state.position - from_state.position, lat.to_radians(), lon.to_radians());
            let az = enu.x.atan2(enu.y).to_degrees();
            let el = enu.z.atan2(enu.x.hypot(enu.y)).to_degrees();
            (az, el)
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn satellite_pass_has_elevation_window() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::satellite_pass_has_elevation_window", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = facility_below_iss();
            let windows = compute_access(&scenario, &request("GS", ISS, vec![AccessConstraint::MinElevationDeg(5.0)])).unwrap();
            assert!(!windows.is_empty());
            assert!(windows.iter().any(|w| w.start_minutes <= 0.0 && w.stop_minutes >= 0.0));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn empty_window_is_reported() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::empty_window_is_reported", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = facility_below_iss();
            let windows = compute_access(&scenario, &request("GS", ISS, vec![AccessConstraint::RangeKm { min: 0.0, max: 0.001 }])).unwrap();
            assert!(windows.is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn los_blocks_through_earth() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::los_blocks_through_earth", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(!los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(-7_000.0, 0.0, 0.0)));
            assert!(los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(7_000.0, 0.0, 1_000.0)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn test_point(boresight: Vec3) -> Point {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::test_point", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || Point {
            position: Vec3::new(0.0, 0.0, 7_000.0),
            boresight: Some(boresight),
            lat_lon: None,
            fov: None,
            tracking: false,
            elevation_mask_deg: None,
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn cone_and_rect_boundaries() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::cone_and_rect_boundaries", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn fixed_sensor_fov_access_works() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::fixed_sensor_fov_access_works", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut scenario = facility_below_iss();
            let (az, el) = sensor_pointing_at(&scenario, "GS", ISS);
            scenario
                .add_sensor_with_fov("S", "GS", SensorFov::Cone { half_angle_deg: 5.0 }, Boresight::Fixed { az_deg: az, el_deg: el }, None)
                .unwrap();
            let windows = compute_access(&scenario, &request("S", ISS, vec![AccessConstraint::SensorFov])).unwrap();
            assert!(!windows.is_empty());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn tracking_uses_target_direction_and_missing_target_errors() {
        let __trace =
            stkcraft_trace::begin("crates::access::src::lib::tracking_uses_target_direction_and_missing_target_errors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn elevation_mask_filters_access() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::elevation_mask_filters_access", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn deterministic_results() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::deterministic_results", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let scenario = facility_below_iss();
            let req = request("GS", ISS, vec![AccessConstraint::MinElevationDeg(5.0)]);
            let first = compute_access(&scenario, &req).unwrap();
            let second = compute_access(&scenario, &req).unwrap();
            assert_eq!(first, second);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn invalid_sampling_is_an_error() {
        let __trace = stkcraft_trace::begin("crates::access::src::lib::invalid_sampling_is_an_error", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
