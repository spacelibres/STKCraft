//! Deterministic access events and Earth-fixed geometric constraints.
//! Discovery and boundary refinement share a bounded evaluation budget.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use stkcraft_frames::{Frame, SensorAxes, ecef_to_enu};
use stkcraft_math::Vec3;
use stkcraft_scenario::{BodyId, Boresight, ObjectRef, Scenario, ScenarioError, SensorFov, StateResolver, resolve_for_body};
use thiserror::Error;

mod angles;
mod illumination;
pub use illumination::lighting_source;
pub use stkcraft_modules::access::{AccessEndpoint, LightingCondition, LightingFilter, SunSource};
pub use stkcraft_modules::access::{AngleFilter, TemporalFilter, TemporalPlan, WindowAction};
pub mod lighting;
mod search;
mod timing;
use search::Sample;
pub use search::{AccessSolution, EventBoundary, Rejections, WindowEvents, solve_access_with_resolver, solve_access_with_sun};
pub use stkcraft_modules::access::{ADAPTIVE_ALGORITHM, FIXED_ALGORITHM, GeometryUsage, LOS_ALLOWANCE_KM, MAX_SAMPLES, SearchMode};
pub use timing::{BoundaryTiming, WindowTiming};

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
    Temporal(TemporalFilter),
    Angle(AngleFilter),
    Lighting(LightingFilter),
    MinElevationDeg(f64),
    RangeKm {
        min: f64,
        max: f64,
    },
    /// Simultaneous geometric range derivative per TAI second. Either
    /// inclusive bound can be omitted. Positive means receding.
    RangeRateKmS {
        min: Option<f64>,
        max: Option<f64>,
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
    velocity: Vec3,
    epoch: stkcraft_time::Epoch,
    boresight: Option<Vec3>,
    axes: Option<SensorAxes>,
    axes_model: &'static str,
    lat_lon: Option<(f64, f64)>,
    fov: Option<SensorFov>,
    tracking: bool,
    elevation_mask_deg: Option<f64>,
}

/// Earth-fixed unit vectors for the same instant and source used in access.
/// Tracking may constrain only the boresight. No ECEF state is inferred from display paths.
pub fn sensor_pointing_with_resolver(scenario: &Scenario, name: &str, minutes: f64, resolver: &StateResolver<'_>) -> Result<SensorAxes, AccessError> {
    let object = scenario.object(name);
    let result = match object {
        Some(ObjectRef::Sensor(_)) => resolve(scenario, name, minutes, resolver, &mut GeometryUsage::default())
            .and_then(|p| p.axes.ok_or(AccessError::InvalidRequest("sensor axes unavailable"))),
        Some(_) => Err(AccessError::InvalidRequest("expected a sensor")),
        None => Err(AccessError::UnknownObject(name.to_owned())),
    };
    stkcraft_trace::function_result("access::sensor_pointing_with_resolver", || {
        stkcraft_trace::json!({
            "input":{"object_id":object.map(ObjectRef::id),"minutes":minutes,"time_scale":"TAI","frame":"ECEF","model":object.and_then(|o| if let ObjectRef::Sensor(s)=o{Some(s.boresight.axes_model())}else{None})},
            "output":result.as_ref().ok().map(|a|stkcraft_trace::json!({"boresight_unit":[a.boresight.x,a.boresight.y,a.boresight.z],"transverse":a.transverse.is_some()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Resolve at most one sensor edge per terminal. Scenario fields are public,
/// so the file reader's cycle checks alone cannot protect library callers.
/// DEBUG `access::resolve` records the requested object ID, TAI minutes,
/// frame and origin, then the tracking flag and mask or the error class.
fn resolve(scenario: &Scenario, name: &str, minutes: f64, resolver: &StateResolver<'_>, usage: &mut GeometryUsage) -> Result<Point, AccessError> {
    let object = scenario.object(name);
    let result = (|| {
        let object = object.ok_or_else(|| AccessError::UnknownObject(name.to_owned()))?;
        let ObjectRef::Sensor(sensor) = object else {
            return resolve_terminal(scenario, object, object, minutes, resolver, usage);
        };
        let links = scenario.bound_sensor_links(sensor).map_err(|err| match err {
            ScenarioError::UnknownObject(name) => AccessError::TrackingTargetMissing(name),
            _ => AccessError::InvalidRequest("invalid sensor parent or tracking target"),
        })?;
        // Geometry belongs to the mount. Request the sensor's own state so a
        // source unsupported for sensors cannot succeed via its bare parent.
        let mut parent = resolve_terminal(scenario, links.parent, object, minutes, resolver, usage)?;
        let (lat, lon) = parent.lat_lon.ok_or_else(|| AccessError::NoState(sensor.parent.clone()))?;
        let (direction, axes) = match &sensor.boresight {
            Boresight::Fixed { az_deg, el_deg } => {
                let axes = SensorAxes::fixed(lat, lon, az_deg.to_radians(), el_deg.to_radians())
                    .ok_or(AccessError::InvalidRequest("invalid fixed sensor orientation"))?;
                (axes.boresight, axes)
            }
            Boresight::NadirEcf => {
                // The mount state already contains the verified ECEF derivative.
                // Re-querying could mix samples from a stateful resolver.
                let axes = SensorAxes::nadir(parent.position, parent.velocity, Frame::Ecef)
                    .ok_or(AccessError::InvalidRequest("nadir requires nonzero radius and transverse velocity"))?;
                (axes.boresight, axes)
            }
            Boresight::NadirEci => {
                let axes = scenario.nadir_sensor_axes(name, minutes, resolver)?;
                (axes.boresight, axes)
            }
            Boresight::Tracking { .. } => {
                let target = links.tracking.ok_or(AccessError::InvalidRequest("missing sensor tracking target"))?;
                let point = resolve_terminal(scenario, target, target, minutes, resolver, usage)?;
                let delta = point.position - parent.position;
                let distance = delta.norm();
                // A coincident target gives no direction. Reporting "not visible"
                // would turn invalid data into a gap or merge across it.
                if !distance.is_finite() || distance == 0.0 {
                    return Err(AccessError::Scenario(ScenarioError::InvalidValue("sensor tracking direction is undefined".into())));
                }
                // Cone and rectangular tests normalize both rays together.
                // Normalizing this one twice can lose exact zero-angle alignment.
                (delta, SensorAxes::directed(lat, lon, delta).ok_or(AccessError::InvalidRequest("invalid tracking orientation"))?)
            }
        };
        if matches!(sensor.boresight, Boresight::NadirEci | Boresight::NadirEcf) {
            usage.nadir += 1;
        }
        parent.axes = Some(axes);
        parent.axes_model = sensor.boresight.axes_model();
        parent.boresight = Some(direction);
        parent.fov = Some(sensor.fov.clone());
        parent.tracking = links.tracking.is_some();
        Ok(parent)
    })();
    stkcraft_trace::function_result("access::resolve", || {
        stkcraft_trace::json!({
            "input":{"object_id":object.map(ObjectRef::id),"kind":object.map(ObjectRef::kind),"minutes":minutes,
                     "time_scale":"TAI","frame":"ECEF","origin":"geocentric"},
            "output":result.as_ref().ok().map(|p|stkcraft_trace::json!({"tracking":p.tracking,"nadir_evaluations":usage.nadir,"mask_deg":p.elevation_mask_deg,"transverse":p.axes.is_some_and(|a|a.transverse.is_some())})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Each parent and tracking target must match its own query before computing
/// a relative direction. DEBUG `access::resolve_terminal` records the terminal
/// ID, TAI minutes, frame, origin, host and either geometry flags or an error class.
fn resolve_terminal(
    scenario: &Scenario,
    object: ObjectRef<'_>,
    query: ObjectRef<'_>,
    minutes: f64,
    resolver: &StateResolver<'_>,
    usage: &mut GeometryUsage,
) -> Result<Point, AccessError> {
    let result = (|| {
        let (body, site) = match object {
            ObjectRef::Satellite(s) => (s.body, None),
            ObjectRef::Facility(f) => (f.body, Some((f.lat_deg, f.lon_deg, f.elevation_mask_deg))),
            ObjectRef::Target(t) => (t.body, Some((t.lat_deg, t.lon_deg, t.elevation_mask_deg))),
            ObjectRef::Sensor(_) => return Err(AccessError::InvalidRequest("a sensor cannot be a terminal")),
            ObjectRef::Constellation(_) | ObjectRef::Chain(_) => {
                return Err(AccessError::InvalidRequest("expand the group into directed access tracks first"));
            }
        };
        if body != BodyId::Earth {
            return Err(AccessError::NonEarthHost(object.name().to_owned()));
        }
        let state = resolve_for_body(scenario, resolver, query.name(), Frame::Ecef, minutes, body)?;
        let (lat_lon, elevation_mask_deg, boresight) = if let Some((lat, lon, mask)) = site {
            ((lat.to_radians(), lon.to_radians()), Some(mask), None)
        } else {
            let p = state.position;
            let [lat, lon, _] = stkcraft_mathlib::formulas::frames::ecef_to_geodetic(p.x, p.y, p.z)
                .ok_or(AccessError::InvalidRequest("undefined WGS84 satellite normal"))?;
            usage.satellite_inverses += 1;
            ((lat, lon), None, state.velocity.normalized())
        };
        Ok(Point {
            position: state.position,
            velocity: state.velocity,
            epoch: state.identity.epoch_tai,
            boresight,
            axes: None,
            axes_model: stkcraft_frames::SENSOR_AXES_MODEL,
            lat_lon: Some(lat_lon),
            fov: None,
            tracking: false,
            elevation_mask_deg,
        })
    })();
    stkcraft_trace::function_result("access::resolve_terminal", || {
        stkcraft_trace::json!({
            "input":{"object_id":object.id(),"query_id":query.id(),"kind":object.kind(),"minutes":minutes,"time_scale":"TAI","frame":"ECEF",
                     "origin":"geocentric","required_host_naif_id":BodyId::Earth.naif_id()},
            "output":result.as_ref().ok().map(|p|stkcraft_trace::json!({"mask_deg":p.elevation_mask_deg,"has_direction":p.boresight.is_some(),"satellite_inverses":usage.satellite_inverses})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn cone_ok(axis: Vec3, target: Vec3, half_angle_deg: f64, usage: &mut GeometryUsage) -> Result<bool, AccessError> {
    let result = stkcraft_mathlib::formulas::sensor::conic_fov([axis.x, axis.y, axis.z], [target.x, target.y, target.z], half_angle_deg.to_radians())
        .ok_or(AccessError::InvalidConstraint("undefined angular separation"));
    if result.is_ok() {
        usage.conic += 1;
    }
    stkcraft_trace::function_result("access::cone_ok", || {
        stkcraft_trace::json!({"input":{"frame":"ECEF","axis":[axis.x,axis.y,axis.z],"target_km":[target.x,target.y,target.z],"half_angle_deg":half_angle_deg},
            "output":{"visible":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)})
    });
    result
}

fn los_clear(a: Vec3, b: Vec3) -> Result<bool, AccessError> {
    use stkcraft_math::{WGS84_A_KM, WGS84_F};
    let clear = stkcraft_mathlib::formulas::access::line_of_sight([a.x, a.y, a.z], [b.x, b.y, b.z], WGS84_A_KM - LOS_ALLOWANCE_KM, WGS84_F)
        .ok_or(AccessError::InvalidRequest("undefined line of sight"));
    stkcraft_trace::function_result("access::los_clear", || {
        stkcraft_trace::json!({
            "input":{"frame":"ECEF","model":"WGS84","segment_km":(b-a).norm(),"allowance_km":LOS_ALLOWANCE_KM},
            "output":{"clear":clear.as_ref().ok()},"error":clear.as_ref().err().map(error_class)
        })
    });
    clear
}

fn rect_fov_ok(point: &Point, target: Vec3, half_width_deg: f64, half_height_deg: f64, usage: &mut GeometryUsage) -> Result<bool, AccessError> {
    let result = (|| {
        // A bare spacecraft can also carry an explicit velocity-based
        // constraint. Use the same local vertical for that projection.
        let axes = point.axes.or_else(|| {
            let (lat, lon) = point.lat_lon?;
            SensorAxes::directed(lat, lon, point.boresight?)
        });
        let Some(axes) = axes else { return Ok(false) };
        let f = axes.boresight;
        let t = target.normalized().ok_or(AccessError::InvalidRequest("rectangular sightline is undefined"))?;
        // No roll is needed on the boresight. In particular the configured
        // tracking target remains visible through a zenith crossing.
        let projection = if f.cross(t).norm() <= f64::EPSILON {
            [0., 0., dot(target, f)]
        } else {
            let (w, h) = axes.transverse.ok_or(AccessError::InvalidRequest("rectangular roll is undefined at vertical tracking"))?;
            [dot(target, w), dot(target, h), dot(target, f)]
        };
        usage.rectangular += 1;
        stkcraft_mathlib::formulas::sensor::rectangular_fov(projection, half_width_deg.to_radians(), half_height_deg.to_radians())
            .ok_or(AccessError::InvalidConstraint("invalid rectangular projection"))
    })();
    stkcraft_trace::function_result("access::rect_fov_ok", || {
        stkcraft_trace::json!({
            "input":{"frame":"ECEF","model":point.axes_model,"half_width_deg":half_width_deg,"half_height_deg":half_height_deg,"range_km":target.norm()},
            "output":{"visible":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn fov_visible(fov: &SensorFov, point: &Point, target: Vec3, usage: &mut GeometryUsage) -> Result<bool, AccessError> {
    let result = match fov {
        SensorFov::Cone { half_angle_deg } => point.boresight.map_or(Ok(false), |axis| cone_ok(axis, target, *half_angle_deg, usage)),
        SensorFov::Rectangular { half_width_deg, half_height_deg } => rect_fov_ok(point, target, *half_width_deg, *half_height_deg, usage),
    };
    stkcraft_trace::function_result("access::fov_visible", || {
        stkcraft_trace::json!({
            "input":{"frame":"ECEF","epoch_tai":point.epoch.parts().ok(),"tracking":point.tracking,"rectangular":matches!(fov,SensorFov::Rectangular{..}),"range_km":target.norm()},
            "output":{"visible":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn validate_request(request: &AccessRequest) -> Result<(), AccessError> {
    let result = (|| {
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
                AccessConstraint::RangeRateKmS { min, max } => {
                    if min.is_none() && max.is_none()
                        || min.is_some_and(|v| !v.is_finite())
                        || max.is_some_and(|v| !v.is_finite())
                        || min.zip(*max).is_some_and(|(a, b)| a > b)
                    {
                        return Err(AccessError::InvalidConstraint("rangeRate needs at least one finite limit and minKmS <= maxKmS"));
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
                AccessConstraint::Temporal(_) => {} // The solver compiles the joint schedule before its first probe.
                AccessConstraint::Angle(filter) if !filter.valid() => {
                    return Err(AccessError::InvalidConstraint("invalid angular bounds in degrees"));
                }
                AccessConstraint::Angle(_)
                | AccessConstraint::Lighting(_)
                | AccessConstraint::LineOfSight
                | AccessConstraint::Tracking
                | AccessConstraint::SensorFov => {}
            }
        }
        Ok(())
    })();
    stkcraft_trace::function_result("access::validate_request", || {
        stkcraft_trace::json!({
            "input":{"start_min":request.start_minutes,"stop_min":request.stop_minutes,"time_scale":"TAI","step_s":request.step_s,"tolerance_s":request.tolerance_s,"constraints":request.constraints.len()},
            "output":{"valid":result.is_ok()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Each endpoint owns its site mask and sensor aperture. Retain all failed
/// constraints, including ties, rather than depending on evaluation order.
fn evaluate(
    scenario: &Scenario,
    request: &AccessRequest,
    minutes: f64,
    resolver: &StateResolver<'_>,
    mode: SearchMode,
    light: Option<illumination::Probe<'_>>,
    usage: &mut GeometryUsage,
) -> Result<Sample, AccessError> {
    let mut rate_km_s = None;
    let result: Result<Sample, AccessError> = (|| {
        let from = resolve(scenario, &request.from, minutes, resolver, usage)?;
        let to = resolve(scenario, &request.to, minutes, resolver, usage)?;
        let delta = to.position - from.position;
        let range = delta.norm();
        let velocity = to.velocity - from.velocity;
        let radial = delta.dot(velocity);
        if !range.is_finite() || !radial.is_finite() {
            return Err(AccessError::InvalidRequest("non-finite relative geometry"));
        }
        let mut angles = angles::Angles::default();
        let phases = match light {
            Some(l) => l.phases(scenario, &from, &to, usage, &mut angles)?,
            None => [None, None],
        };
        let mut sample = Sample {
            phases,
            angles,
            minutes,
            epoch: from.epoch,
            radial,
            station_rates_rad_s: [None; 2],
            below_minimum: 0,
            rejected: Rejections::default(),
        };
        if range == 0.0 {
            usage.degenerate += 1;
            sample.rejected.degenerate = true;
            return Ok(sample);
        }
        // Only a fixed Earth site (or its sensor) has a stationary ENU
        // basis in ECEF. A spacecraft's moving local vertical would need
        // its own basis derivative. Fixed grid discovery uses no rates.
        let mut elevation_at = |point: &Point, direction, relative_velocity| -> Result<_, AccessError> {
            let Some((lat, lon)) = point.lat_lon else { return Ok((None, None, None)) };
            let enu = ecef_to_enu(direction, lat, lon);
            let (az, el, _) = stkcraft_mathlib::formulas::access::local_aer([enu.x, enu.y, enu.z])
                .ok_or(AccessError::InvalidRequest("invalid elevation sightline"))?;
            usage.local_elevations += 1;
            let elevation = el.to_degrees();
            let rate = if mode == SearchMode::Adaptive && point.elevation_mask_deg.is_some() {
                let v = ecef_to_enu(relative_velocity, lat, lon);
                let (_, slope, _) = stkcraft_mathlib::formulas::access::local_aer_rates([enu.x, enu.y, enu.z], [v.x, v.y, v.z])
                    .ok_or(AccessError::InvalidRequest("invalid ground-relative state"))?;
                usage.station_rates += 1;
                slope
            } else {
                None
            };
            Ok((Some(elevation), rate, az.map(f64::to_degrees)))
        };
        let (elevation, from_rate, from_az) = elevation_at(&from, delta, velocity)?;
        let reverse = delta.scale(-1.);
        let (destination, to_rate, to_az) =
            if to.elevation_mask_deg.is_some() { elevation_at(&to, reverse, velocity.scale(-1.))? } else { (None, None, None) };
        for ((endpoint, name, p, ray, local), slot) in
            [(AccessEndpoint::From, &request.from, &from, delta, from_az), (AccessEndpoint::To, &request.to, &to, reverse, to_az)]
                .into_iter()
                .zip(&mut sample.angles.azimuth)
        {
            if request.constraints.iter().any(|c| matches!(c, AccessConstraint::Angle(AngleFilter::Azimuth{endpoint:e,..}) if *e==endpoint)) {
                usage.azimuth_tests += 1;
                *slot = if p.elevation_mask_deg.is_some() {
                    local
                } else {
                    usage.orbital_azimuth_tests += 1;
                    angles::orbital(scenario, name, minutes, resolver, p, ray)?
                };
            }
        }
        sample.station_rates_rad_s = [from_rate, to_rate];
        sample.rejected.from_mask = from.elevation_mask_deg.is_some_and(|mask| elevation.is_none_or(|el| el < mask));
        sample.rejected.to_mask = to.elevation_mask_deg.is_some_and(|mask| destination.is_none_or(|el| el < mask));
        sample.rejected.from_fov = !from.fov.as_ref().map_or(Ok(true), |fov| fov_visible(fov, &from, delta, usage))?;
        sample.rejected.to_fov = !to.fov.as_ref().map_or(Ok(true), |fov| fov_visible(fov, &to, reverse, usage))?;
        let compare_range = |radius: f64| {
            let radius_squared = radius * radius;
            if !radius_squared.is_finite() || (range - radius).abs() > 4.0 * f64::EPSILON * range {
                return range.total_cmp(&radius);
            }
            // Near a tangent, both the norm and a naive squared residual
            // may round to equality at distinct times. Compensate products
            // and additions in x²+y²+z²-r², including rotated geometries.
            // Ogita, Rump & Oishi (2005), Accurate Sum and Dot Product, §5.
            let mut sum = -radius_squared;
            let mut correction = (-radius).mul_add(radius, radius_squared);
            for component in [delta.x, delta.y, delta.z] {
                let square = component * component;
                let next = sum + square;
                let added = next - sum;
                let lost = (sum - (next - added)) + (square - added);
                correction += component.mul_add(component, -square) + lost;
                sum = next;
            }
            let residual = sum + correction;
            if residual == 0.0 { std::cmp::Ordering::Equal } else { residual.total_cmp(&0.0) }
        };
        for (index, constraint) in request.constraints.iter().enumerate() {
            // The public Rust API must protect the same mask as the command parser.
            let bit = 1u64.checked_shl(index as u32).ok_or(AccessError::InvalidConstraint("at most 64 constraints"))?;
            let ok = match constraint {
                AccessConstraint::Temporal(_) => continue, // Known times split the scan. Duration needs the completed window.
                AccessConstraint::Angle(f) => f.accepts(sample.angles.value(*f)),
                AccessConstraint::Lighting(filter) => {
                    let [a, b] = sample.phases;
                    let phase = match filter.endpoint {
                        AccessEndpoint::From => a,
                        AccessEndpoint::To => b,
                    };
                    filter.condition.accepts(phase.ok_or(AccessError::InvalidConstraint("lighting source required"))?)
                }
                AccessConstraint::MinElevationDeg(minimum) => elevation.is_some_and(|value| value >= *minimum),
                AccessConstraint::RangeKm { min, max } => {
                    let below = compare_range(*min).is_lt();
                    if below {
                        sample.below_minimum |= bit;
                    }
                    !below && !compare_range(*max).is_gt()
                }
                AccessConstraint::RangeRateKmS { min, max } => {
                    let rate = match rate_km_s {
                        Some(rate) => rate,
                        None => {
                            let rate =
                                stkcraft_mathlib::formulas::access::range_rate([delta.x, delta.y, delta.z], [velocity.x, velocity.y, velocity.z])
                                    .ok_or(AccessError::InvalidRequest("undefined geometric range rate"))?;
                            usage.range_rate_filters += 1;
                            rate_km_s = Some(rate);
                            rate
                        }
                    };
                    // Preserve which side failed. Two outside probes can
                    // straddle a short valid band even at the same radial sign.
                    if min.is_some_and(|lo| rate < lo) {
                        sample.below_minimum |= bit;
                        false
                    } else {
                        max.is_none_or(|hi| rate <= hi)
                    }
                }
                AccessConstraint::LineOfSight => {
                    let visible = los_clear(from.position, to.position)?;
                    usage.line_of_sight += 1;
                    visible
                }
                AccessConstraint::SensorFov => from.fov.is_some(),
                AccessConstraint::Tracking => from.tracking && from.fov.is_some(),
                AccessConstraint::ConeHalfAngleDeg(half) => from.boresight.map_or(Ok(false), |axis| cone_ok(axis, delta, *half, usage))?,
                AccessConstraint::RectangularFov { half_width_deg, half_height_deg } => {
                    rect_fov_ok(&from, delta, *half_width_deg, *half_height_deg, usage)?
                }
            };
            if !ok {
                sample.rejected.explicit |= bit;
            }
        }
        Ok(sample)
    })();
    stkcraft_trace::function_result("access::evaluate", || {
        stkcraft_trace::json!({
            "input":{"minutes_from_scenario_epoch":minutes,"time_scale":"TAI","frame":"ECEF","constraints":request.constraints.len(),"adaptive":mode==SearchMode::Adaptive},
            "output":result.as_ref().ok().map(|p|stkcraft_trace::json!({"lighting":p.phases,"elevation_rates_rad_s":p.station_rates_rad_s,"satisfied":p.rejected==Rejections::default(),
                "explicit_failures":p.rejected.explicit.count_ones(),"radial_dot_km2_s":p.radial,"range_rate_km_s":rate_km_s})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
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
fn preflight(
    scenario: &Scenario,
    request: &AccessRequest,
    resolver: &StateResolver<'_>,
    mode: SearchMode,
    light: Option<illumination::Probe<'_>>,
    usage: &mut GeometryUsage,
) -> Result<(Sample, Sample), AccessError> {
    let mut at = |bound: &'static str, minutes| {
        let result = evaluate(scenario, request, minutes, resolver, mode, light, usage);
        stkcraft_trace::function_result("access::preflight", || {
            let input = stkcraft_trace::json!({
                "bound": bound, "minutes_from_scenario_epoch": minutes, "time_scale": "TAI", "frame": "ECEF",
                "constraints": request.constraints.len(),"adaptive":mode==SearchMode::Adaptive,
            });
            match &result {
                Ok(_) => stkcraft_trace::json!({"input": input, "output": {"available": true,"los_tests":usage.line_of_sight}}),
                Err(error) => stkcraft_trace::json!({"input": input, "error": error_class(error)}),
            }
        });
        // Only a failed state resolution is a missing dependency; structural errors (non-Earth host,
        // missing tracking target or parent position) keep their own variant.
        result.map_err(|source| match source {
            AccessError::Scenario(_) => AccessError::Dependency { bound, minutes, source: Box::new(source) },
            other => other,
        })
    };
    Ok((at("start", request.start_minutes)?, at("stop", request.stop_minutes)?))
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
    let result = solve_access_with_resolver(scenario, request, resolver, SearchMode::Adaptive).map(|solution| solution.windows);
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
        let pass = straight_pass(&scenario);
        let calls = std::cell::Cell::new(0_usize);
        let failing_late = |name: &str, frame: Frame, minutes: f64| {
            calls.set(calls.get() + 1);
            if name == ISS && minutes > 9.0 {
                return Err(ScenarioError::InvalidValue("SPK host coverage ends".into()));
            }
            pass(name, frame, minutes)
        };
        let request = window_request("EQ", ISS, (-10.0, 10.0), 1.0, 0.5, vec![AccessConstraint::MinElevationDeg(10.0)]);
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let error = compute_access_with_resolver(&scenario, &request, &failing_late).unwrap_err();
        let windows = compute_access_with_resolver(&scenario, &request, &pass).unwrap();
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
            scenario.object_state(name, frame, minutes)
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
        let pass = straight_pass(&scenario);
        let constraints = vec![AccessConstraint::MinElevationDeg(10.0)];
        let clear =
            compute_access_with_resolver(&scenario, &window_request("EQ", ISS, (-10.0, 10.0), 60.0, 0.5, constraints.clone()), &pass).unwrap();
        let rise = clear.first().expect("one pass").start_minutes;
        // The grid puts the rise exactly halfway between two samples, so only refinement goes near it.
        let request = window_request("EQ", ISS, (rise - 9.5, rise + 10.5), 60.0, 0.5, constraints);
        let failures = std::cell::RefCell::new(Vec::new());
        let failing_near_rise = |name: &str, frame: Frame, minutes: f64| {
            if name == ISS && (minutes - rise).abs() < 0.2 {
                failures.borrow_mut().push(minutes);
                return Err(ScenarioError::InvalidValue("SPK host coverage has a hole".into()));
            }
            pass(name, frame, minutes)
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
    fn range_rate_limits_require_finite_ordered_values_and_preserve_zero() {
        let check = |min, max| validate_request(&request("GS", ISS, vec![AccessConstraint::RangeRateKmS { min, max }]));
        for (lo, hi) in [(None, None), (Some(f64::NAN), None), (None, Some(f64::INFINITY)), (Some(1.), Some(-1.))] {
            assert!(matches!(check(lo, hi), Err(AccessError::InvalidConstraint(_))));
        }
        for (lo, hi) in [(Some(-1.), None), (None, Some(0.)), (Some(0.), Some(0.))] {
            assert!(check(lo, hi).is_ok());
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
        let resolver =
            |name: &str, frame: Frame, minutes: f64| scenario.object_state(if name.starts_with("MARS-") { ISS } else { name }, frame, minutes);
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
        let resolver = |name: &str, frame: Frame, minutes: f64| scenario.object_state(if name == "MARS-TARGET" { ISS } else { name }, frame, minutes);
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
        assert!(!los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(-7_000.0, 0.0, 0.0)).unwrap());
        assert!(los_clear(Vec3::new(7_000.0, 0.0, 0.0), Vec3::new(7_000.0, 0.0, 1_000.0)).unwrap());
    }

    fn test_point(boresight: Vec3) -> Point {
        Point {
            position: Vec3::new(0.0, 0.0, 7_000.0),
            velocity: Vec3::ZERO,
            epoch: stkcraft_time::Epoch::default(),
            boresight: Some(boresight),
            axes: SensorAxes::directed(std::f64::consts::FRAC_PI_2, 0., boresight),
            axes_model: stkcraft_frames::SENSOR_AXES_MODEL,
            lat_lon: None,
            fov: None,
            tracking: false,
            elevation_mask_deg: None,
        }
    }

    #[test]
    fn tracking_roll_is_not_inferred_at_zenith() {
        let mut point = test_point(Vec3::new(0., 0., 1.));
        point.tracking = true;
        assert!(rect_fov_ok(&point, Vec3::new(0., 0., 5.), 12., 5., &mut GeometryUsage::default()).unwrap());
        assert!(rect_fov_ok(&point, Vec3::new(1., 0., 5.), 12., 5., &mut GeometryUsage::default()).is_err());
        assert!(rect_fov_ok(&point, Vec3::ZERO, 12., 5., &mut GeometryUsage::default()).is_err());
    }

    #[test]
    fn cone_and_rect_boundaries() {
        let point = test_point(Vec3::new(1.0, 0.0, 0.0));
        let cone = SensorFov::Cone { half_angle_deg: 10.0 };
        let inside = Vec3::new(1.0, 10.0_f64.to_radians().tan(), 0.0);
        let outside = Vec3::new(1.0, 10.5_f64.to_radians().tan(), 0.0);
        assert!(fov_visible(&cone, &point, inside, &mut GeometryUsage::default()).unwrap());
        assert!(!fov_visible(&cone, &point, outside, &mut GeometryUsage::default()).unwrap());

        let rect = SensorFov::Rectangular { half_width_deg: 10.0, half_height_deg: 5.0 };
        let inside = Vec3::new(1.0, 9.0_f64.to_radians().tan(), 4.0_f64.to_radians().tan());
        let outside_az = Vec3::new(1.0, 11.0_f64.to_radians().tan(), 4.0_f64.to_radians().tan());
        let outside_el = Vec3::new(1.0, 9.0_f64.to_radians().tan(), 6.0_f64.to_radians().tan());
        assert!(fov_visible(&rect, &point, inside, &mut GeometryUsage::default()).unwrap());
        assert!(!fov_visible(&rect, &point, outside_az, &mut GeometryUsage::default()).unwrap());
        assert!(!fov_visible(&rect, &point, outside_el, &mut GeometryUsage::default()).unwrap());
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
    fn straight_pass(scenario: &Scenario) -> impl Fn(&str, Frame, f64) -> Result<ObjectState, ScenarioError> + '_ {
        move |name, frame, minutes| {
            let (position, velocity) = if name == ISS {
                (Vec3::new(EQUATOR_RADIUS_KM + PASS_ALTITUDE_KM, PASS_SPEED_KM_S * minutes * 60.0, 0.0), Vec3::new(0.0, PASS_SPEED_KM_S, 0.0))
            } else {
                (Vec3::new(EQUATOR_RADIUS_KM, 0.0, 0.0), Vec3::ZERO)
            };
            Ok(ObjectState { identity: scenario.state_identity(name, minutes)?, position, velocity, frame, parent_body: BodyId::Earth })
        }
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

    #[test]
    fn mission_foundation_narrow_cone_keeps_a_tracked_point_on_axis() {
        let mut scenario = equator_facility();
        scenario.add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 1e-7 }, Boresight::Tracking { target: ISS.into() }, None).unwrap();
        let resolver = |name: &str, frame, minutes| {
            let mut position = Vec3::new(EQUATOR_RADIUS_KM, 0.0, 0.0);
            if name == ISS {
                position = position + Vec3::new(100.0, 60.0, 0.0);
            }
            Ok(ObjectState { identity: scenario.state_identity(name, minutes)?, position, velocity: Vec3::ZERO, frame, parent_body: BodyId::Earth })
        };
        let req = request("S", ISS, vec![]);
        let windows = compute_access_with_resolver(&scenario, &req, &resolver).unwrap();
        assert_eq!(windows, vec![AccessWindow { start_minutes: req.start_minutes, stop_minutes: req.stop_minutes }]);
    }

    #[test]
    fn mission_foundation_zero_angle_allows_exact_tracking_without_widening() {
        let mut scenario = equator_facility();
        scenario.add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 1.0 }, Boresight::Tracking { target: ISS.into() }, None).unwrap();
        scenario.add_target("OFFSET", 0.0, 0.01, 0.0, None).unwrap();
        let resolver = |name: &str, frame, minutes| {
            let base = Vec3::new(EQUATOR_RADIUS_KM, 0.0, 0.0);
            let position = match name {
                ISS => base + Vec3::new(1.0, 13.0, 0.0),
                "OFFSET" => base + Vec3::new(1.0, 13.0, 1e-10),
                _ => base,
            };
            Ok(ObjectState { identity: scenario.state_identity(name, minutes)?, position, velocity: Vec3::ZERO, frame, parent_body: BodyId::Earth })
        };
        for (target, expected) in [(ISS, 1), ("OFFSET", 0)] {
            let req = request("S", target, vec![AccessConstraint::ConeHalfAngleDeg(0.0)]);
            let windows = compute_access_with_resolver(&scenario, &req, &resolver).unwrap();
            assert_eq!(windows.len(), expected, "{target}");
        }
    }

    #[test]
    fn mission_foundation_cone_resolves_sub_microdegree_offsets() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let axis = Vec3::new(1.0, 0.0, 0.0);
        let point = test_point(axis);
        let cone = SensorFov::Cone { half_angle_deg: 1e-7 };
        // The transverse/axial ratio is tan(theta), independent of range.
        for (angle, inside) in [(5e-8_f64, true), (2e-7, false)] {
            let delta = Vec3::new(100.0, 100.0 * angle.to_radians().tan(), 0.0);
            assert_eq!(fov_visible(&cone, &point, delta, &mut GeometryUsage::default()).unwrap(), inside, "{angle} degrees");
        }
        let mut usage = GeometryUsage::default();
        assert!(cone_ok(axis, axis.scale(-1.), 180., &mut usage).unwrap());
        assert_eq!(usage.conic, 1);
        assert!(cone_ok(axis, Vec3::ZERO, 0., &mut usage).is_err());
        assert!(cone_ok(axis, Vec3::new(f64::INFINITY, 0., 0.), 0., &mut usage).is_err());
        assert!(los_clear(axis, axis).is_err());
        assert!(los_clear(axis, axis.scale(-1.)).is_ok());
        drop(guard);
        let events = sink.0.lock().unwrap();
        for name in ["access::cone_ok", "access::los_clear", "mathlib::sensor::conic_fov", "mathlib::access::line_of_sight"] {
            assert!(events.iter().any(|r| r["function"] == name && r["error"].is_null()), "{name}");
            assert!(events.iter().any(|r| r["function"] == name && r["error"].is_string()), "{name}");
        }
    }

    #[test]
    fn mission_foundation_owner_trace_records_outcomes_without_names() {
        let mut scenario = equator_facility();
        let private = "PRIVATE-TRACKER";
        scenario
            .add_sensor_with_fov(private, "EQ", SensorFov::Cone { half_angle_deg: 12.0 }, Boresight::Tracking { target: ISS.into() }, None)
            .unwrap();
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        assert!(
            resolve(&scenario, private, 0.0, &|name, frame, minutes| scenario.object_state(name, frame, minutes), &mut GeometryUsage::default())
                .is_ok()
        );
        let wrong_host = |name: &str, frame, minutes| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            state.parent_body = BodyId::Mars;
            Ok(state)
        };
        assert!(resolve(&scenario, private, 5.0, &wrong_host, &mut GeometryUsage::default()).is_err());
        drop(guard);
        let events = sink.0.lock().unwrap();
        for function in ["access::resolve", "access::resolve_terminal", "scenario::resolve_for_body"] {
            assert!(events.iter().any(|r| r["function"] == function && r["error"].is_null() && r["input"]["time_scale"] == "TAI"), "{function}");
            assert!(events.iter().any(|r| r["function"] == function && r["error"].is_string() && r["input"]["minutes"] == 5.0), "{function}");
        }
        for (function, name) in [("access::resolve", private), ("access::resolve_terminal", "EQ"), ("access::resolve_terminal", ISS)] {
            let id = scenario.object(name).unwrap().id();
            assert!(events.iter().any(|r| r["function"] == function && r["input"]["object_id"] == id && r["input"]["origin"] == "geocentric"));
        }
        assert!(
            events
                .iter()
                .any(|r| r["error"] == "host_mismatch" && r["input"]["expected_host_naif_id"] == 399 && r["output"]["resolved_host_naif_id"] == 499)
        );
        assert!(events.iter().all(|r| !r.to_string().contains(private) && !r.to_string().contains(ISS)));
    }

    #[test]
    fn mission_state_identity_access_rejects_substituted_terminals_and_tracking_states() {
        let mut scenario = equator_facility();
        let gps = "GPS BIIR-5";
        scenario.add_facility("OTHER", 20.0, 30.0, 0.0, None).unwrap();
        scenario.add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 25.0 }, Boresight::Tracking { target: gps.into() }, None).unwrap();
        let req = window_request("S", ISS, (-1.0, 1.0), 60.0, 0.01, vec![]);
        compute_access(&scenario, &req).unwrap();
        for (queried, substituted) in [(ISS, gps), ("S", "OTHER"), ("S", "EQ"), (gps, ISS)] {
            for (fault, bound) in [(-1.0, Some("start")), (1.0, Some("stop")), (0.0, None)] {
                let resolver = |name: &str, frame, minutes| {
                    let returned = if name == queried && minutes == fault { substituted } else { name };
                    scenario.object_state(returned, frame, minutes)
                };
                let error = compute_access_with_resolver(&scenario, &req, &resolver).unwrap_err();
                assert!(error.to_string().contains("wrong object"), "{error}");
                assert_eq!(failed_minutes(&error), Some(fault));
                match error {
                    AccessError::Dependency { bound: actual, .. } => assert_eq!(bound, Some(actual)),
                    AccessError::InteriorDependency { .. } => assert!(bound.is_none()),
                    other => panic!("unexpected error for {queried} at {fault} min: {other}"),
                }
            }
        }
    }

    #[test]
    fn mission_state_identity_access_rejects_one_nanosecond_epoch_error() {
        let scenario = equator_facility();
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 0.01, vec![]);
        let resolver = |name: &str, frame, minutes| {
            let returned = if name == ISS && minutes == 0.0 { 1e-9 / 60.0 } else { minutes };
            scenario.object_state(name, frame, returned)
        };
        let error = compute_access_with_resolver(&scenario, &req, &resolver).unwrap_err();
        assert!(error.to_string().contains("wrong epoch"), "{error}");
        assert!(matches!(error, AccessError::InteriorDependency { minutes: 0.0, .. }), "{error}");
    }

    #[test]
    fn mission_foundation_access_checks_host_at_both_bounds_and_interior() {
        let mut scenario = equator_facility();
        scenario.add_target("AIM", 0.0, 0.01, 0.0, None).unwrap();
        scenario
            .add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 25.0 }, Boresight::Tracking { target: "AIM".to_owned() }, None)
            .unwrap();
        let req = window_request("S", ISS, (-1.0, 1.0), 60.0, 0.01, Vec::new());
        for bad_name in ["AIM", "S", ISS] {
            for fault in [-1.0, 1.0, 0.0] {
                let resolver = |name: &str, frame, minutes| {
                    let mut state = scenario.object_state(name, frame, minutes)?;
                    if name == bad_name && minutes == fault {
                        state.parent_body = BodyId::Mars;
                    }
                    Ok(state)
                };
                let error = compute_access_with_resolver(&scenario, &req, &resolver).unwrap_err();
                assert!(error.to_string().contains("host"), "{error}");
                assert_eq!(failed_minutes(&error), Some(fault));
                match fault {
                    -1.0 => assert!(matches!(error, AccessError::Dependency { bound: "start", .. })),
                    1.0 => assert!(matches!(error, AccessError::Dependency { bound: "stop", .. })),
                    _ => assert!(matches!(error, AccessError::InteriorDependency { .. })),
                }
            }
        }
    }

    #[test]
    fn mission_foundation_tracking_after_rename_and_reload_matches_closed_form() {
        let mut scenario = equator_facility();
        // A synthetic stationary reference directly above the equator sets
        // the tracker axis. The moving test point crosses it at t = 0.
        scenario.add_target("REFERENCE", 0.0, 0.0, 1.0, None).unwrap();
        scenario
            .add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 45.0 }, Boresight::Tracking { target: "REFERENCE".into() }, None)
            .unwrap();
        scenario.rename_object("REFERENCE", "UP").unwrap();
        scenario.rename_object("EQ", "BASE").unwrap();
        let loaded = Scenario::from_json_bytes(&scenario.to_json_bytes().unwrap()).unwrap();
        let pass = straight_pass(&loaded);
        let resolver = |name: &str, frame, minutes| match name {
            "UP" | "S" => loaded.object_state(name, frame, minutes),
            ISS => pass(name, frame, minutes),
            other => Err(ScenarioError::UnknownObject(other.into())),
        };
        // At 45 degrees, distance east of the local vertical equals height.
        let half_s = PASS_ALTITUDE_KM / PASS_SPEED_KM_S;
        for (from, to) in [("S", ISS), (ISS, "S")] {
            let req = window_request(from, to, (-3.0, 3.0), 10.0, 0.01, vec![]);
            let windows = compute_access_with_resolver(&loaded, &req, &resolver).unwrap();
            let [window] = windows.as_slice() else { panic!("unexpected windows {windows:?}") };
            let errors_s = [window.start_minutes * 60.0 + half_s, window.stop_minutes * 60.0 - half_s];
            assert!(errors_s.iter().all(|e| e.abs() <= req.tolerance_s), "{from} to {to}: {errors_s:?}");
            println!(
                "tracking {from} to {to} start_s={} stop_s={} boundary_errors_s={errors_s:?}",
                window.start_minutes * 60.0,
                window.stop_minutes * 60.0
            );
        }
    }

    #[test]
    fn mission_foundation_coincident_tracking_is_unavailable_not_empty() {
        let mut scenario = equator_facility();
        scenario.add_target("PRIVATE-AIM", 0.0, 0.0, 0.0, None).unwrap();
        scenario
            .add_sensor_with_fov("S", "EQ", SensorFov::Cone { half_angle_deg: 20.0 }, Boresight::Tracking { target: "PRIVATE-AIM".to_owned() }, None)
            .unwrap();
        let req = window_request("S", ISS, (-1.0, 1.0), 60.0, 0.01, Vec::new());
        let resolver = |name: &str, frame, minutes| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            if name == "PRIVATE-AIM" && minutes != 0.0 {
                state.position.z += 1.0;
            }
            Ok(state)
        };
        let error = compute_access_with_resolver(&scenario, &req, &resolver).unwrap_err();
        assert!(matches!(error, AccessError::InteriorDependency { minutes: 0.0, .. }), "{error}");
        assert!(error.to_string().contains("direction"), "{error}");
    }

    #[test]
    fn mission_foundation_sensor_cycles_cannot_recurse() {
        // A stack overflow can abort the executable before catch_unwind. Run
        // these direct library mutations in a child, not the workspace runner.
        const CHILD: &str = "STKCRAFT_TEST_SENSOR_CYCLE";
        if std::env::var_os(CHILD).is_none() {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::mission_foundation_sensor_cycles_cannot_recurse", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stderr));
            assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
            return;
        }
        for mode in 0..3 {
            let mut scenario = equator_facility();
            for name in ["A", "B"] {
                scenario.add_sensor(name, "EQ", 10.0, 0.0, 30.0, None).unwrap();
            }
            match mode {
                0 => scenario.sensors[0].parent = "A".into(),
                1 => {
                    scenario.sensors[0].parent = "B".into();
                    scenario.sensors[1].parent = "A".into();
                }
                _ => {
                    scenario.sensors[0].boresight = Boresight::Tracking { target: "B".into() };
                    scenario.sensors[1].boresight = Boresight::Tracking { target: "A".into() };
                }
            }
            let err = compute_access(&scenario, &request("A", ISS, Vec::new())).unwrap_err();
            assert!(matches!(err, AccessError::InvalidRequest(_)), "{err}");
        }
    }

    #[test]
    fn mission_pair_enforces_site_and_sensor_limits_in_both_directions() {
        let mut scenario = equator_facility();
        scenario.set_facility("EQ", 0.0, 0.0, 0.0, 45.0, None).unwrap();
        scenario.add_target("T", 0.0, 0.0, 0.0, None).unwrap();
        scenario.set_target("T", 0.0, 0.0, 0.0, 45.0, None).unwrap();
        scenario.add_sensor("S", "EQ", 15.0, 0.0, 90.0, None).unwrap();
        scenario.add_sensor("N", "EQ", 5.0, 0.0, 0.0, None).unwrap();
        let sink = std::sync::Arc::new(Capture::default());
        let _guard = stkcraft_trace::install(sink.clone());
        for (endpoint, angle) in [("EQ", 45_f64), ("T", 45.0), ("S", 15.0), ("N", 0.0)] {
            for (from, to) in [(ISS, endpoint), (endpoint, ISS)] {
                let request = window_request(from, to, (-3.0, 3.0), 10.0, 0.01, vec![]);
                let windows = compute_access_with_resolver(&scenario, &request, &straight_pass(&scenario)).unwrap();
                if angle == 0.0 {
                    assert!(windows.is_empty(), "north-facing sensor never sees the east-west pass");
                    continue;
                }
                // The line crosses the edge where |v*t| = h*tan(angle from zenith).
                let half_s = PASS_ALTITUDE_KM * angle.to_radians().tan() / PASS_SPEED_KM_S;
                let [window] = windows.as_slice() else { panic!("unexpected windows {windows:?}") };
                assert!((window.start_minutes * 60.0 + half_s).abs() < 0.01, "{from} -> {to}: {window:?}");
                assert!((window.stop_minutes * 60.0 - half_s).abs() < 0.01);
            }
        }
        assert!(sink.0.lock().unwrap().iter().any(|r| r["function"] == "access::evaluate" && r["input"]["frame"] == "ECEF"));
    }

    #[test]
    fn mission_pair_rectangular_tracking_includes_exact_zenith() {
        let mut scenario = equator_facility();
        scenario
            .add_sensor_with_fov(
                "R",
                "EQ",
                SensorFov::Rectangular { half_width_deg: 20.0, half_height_deg: 5.0 },
                Boresight::Tracking { target: ISS.into() },
                None,
            )
            .unwrap();
        let request = window_request("R", ISS, (-0.1, 0.1), 3.0, 0.01, vec![]);
        let pass = straight_pass(&scenario);
        assert_eq!(
            evaluate(&scenario, &request, 0.0, &pass, SearchMode::Fixed, None, &mut GeometryUsage::default()).unwrap().rejected,
            Rejections::default()
        );
        assert_eq!(compute_access_with_resolver(&scenario, &request, &pass).unwrap(), [AccessWindow { start_minutes: -0.1, stop_minutes: 0.1 }]);
    }

    #[test]
    fn mission_pair_los_detects_shallow_midlatitude_occultation() {
        // A tangent in the meridian plane at parametric latitude 45 degrees,
        // shifted inward by 10 m. Its midpoint is inside the WGS84 ellipsoid.
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let mid = Vec3::new(6378.137 * k, 0.0, 6_356.752_314_245 * k);
        let tangent = Vec3::new(-mid.x, 0.0, mid.z).scale(0.1);
        for (height, expected) in [(-0.010, false), (0.0, true), (0.010, true)] {
            let center = mid.scale(1.0 + height / 6378.137);
            assert_eq!(los_clear(center + tangent, center - tangent).unwrap(), expected, "{height} km");
            assert_eq!(los_clear(center - tangent, center + tangent).unwrap(), expected);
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
            let ok = evaluate(scenario, request, minutes, resolver, SearchMode::Fixed, None, &mut GeometryUsage::default()).unwrap().rejected
                == Rejections::default();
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
            let windows = compute_access_with_resolver(&scenario, &request, &straight_pass(&scenario)).unwrap();
            assert_eq!(windows.len(), 1, "{constraint:?}: {windows:?}");
            let start_error_s = windows[0].start_minutes * 60.0 + half_s;
            let stop_error_s = windows[0].stop_minutes * 60.0 - half_s;
            assert!(start_error_s.abs() <= tolerance_s, "{constraint:?}: start error {start_error_s} s > {tolerance_s} s");
            assert!(stop_error_s.abs() <= tolerance_s, "{constraint:?}: stop error {stop_error_s} s > {tolerance_s} s");
        }
    }

    #[test]
    fn sgp4_elevation_and_visibility_keep_their_brackets_around_a_scheduled_outage() {
        let scenario = facility_below_iss();
        let resolver = |name: &str, frame, minutes| scenario.object_state(name, frame, minutes);
        let geometry = vec![AccessConstraint::MinElevationDeg(5.0), AccessConstraint::LineOfSight];
        let mut request = window_request("GS", ISS, (-20., 20.), 60., 0.1, geometry);
        let reference = brute_force_windows(&scenario, &request, 1., &resolver);
        let [pass] = reference.as_slice() else { panic!("expected one zenith pass") };
        assert!(pass.start_minutes < 0. && pass.stop_minutes > 0.001);
        request.constraints.push(AccessConstraint::Temporal(TemporalFilter::Intervals {
            endpoint: AccessEndpoint::To,
            action: WindowAction::Exclude,
            windows_minutes: vec![[0., 0.001]],
        }));
        for mode in [SearchMode::Fixed, SearchMode::Adaptive] {
            let solved = solve_access_with_resolver(&scenario, &request, &resolver, mode).unwrap();
            let [first, last] = solved.windows.as_slice() else { panic!("outage must split the pass") };
            assert_eq!((first.stop_minutes, last.start_minutes), (0., 0.001));
            let bound_s = 1. + request.tolerance_s;
            assert!((first.start_minutes - pass.start_minutes).abs() * 60. <= bound_s);
            assert!((last.stop_minutes - pass.stop_minutes).abs() * 60. <= bound_s);
            for edge in [solved.events[0].stop, solved.events[1].start] {
                let blocked = edge.rejected.unwrap();
                assert!(blocked.scheduled);
                assert_eq!(blocked.explicit, 1 << 2);
            }
            for edge in [solved.events[0].start, solved.events[1].stop] {
                assert!(!edge.rejected.unwrap().scheduled);
                assert!(edge.lower_minutes < edge.upper_minutes);
            }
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
    fn events_count_the_last_decimal_grid_point_once_at_the_budget_limit() {
        let scenario = equator_facility();
        let req = window_request("EQ", ISS, (0.0, 16_666.65), 1.0, 0.01, vec![]);
        assert_eq!(scenario.time_at(req.stop_minutes).unwrap(), scenario.time_at((MAX_SAMPLES - 1) as f64 / 60.0).unwrap());
        // Stop immediately at the dependency check. An actual additional
        // nanosecond must exhaust the budget before resolving the first state.
        let missing = |_: &str, _: Frame, _: f64| Err(ScenarioError::InvalidValue("not loaded".into()));
        assert!(matches!(compute_access_with_resolver(&scenario, &req, &missing), Err(AccessError::Dependency { .. })));
        let over = AccessRequest { stop_minutes: req.stop_minutes + 1e-9 / 60.0, ..req };
        assert!(matches!(compute_access_with_resolver(&scenario, &over, &missing), Err(AccessError::TooManySamples)));
    }

    #[test]
    fn events_snap_the_last_decimal_grid_point_to_the_preflight_epoch() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        let req = window_request("EQ", ISS, (0.57, 1.07), 30.0, 0.01, vec![]);
        assert_eq!(scenario.time_at(req.start_minutes + 0.5).unwrap(), scenario.time_at(req.stop_minutes).unwrap());
        for mode in [SearchMode::Fixed, SearchMode::Adaptive] {
            let solution = solve_access_with_resolver(&scenario, &req, &pass, mode).unwrap();
            assert_eq!(solution.evaluations, 2);
            assert_eq!(solution.windows, [AccessWindow { start_minutes: 0.57, stop_minutes: 1.07 }]);
        }
    }

    #[test]
    fn events_do_not_discard_a_sustained_pass_around_one_grid_sample() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        let max = PASS_ALTITUDE_KM.hypot(0.75 * PASS_SPEED_KM_S);
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 1.0, vec![AccessConstraint::RangeKm { min: 0.0, max }]);
        for mode in [SearchMode::Fixed, SearchMode::Adaptive] {
            let solution = solve_access_with_resolver(&scenario, &req, &pass, mode).unwrap();
            let [window] = solution.windows.as_slice() else { panic!("{solution:?}") };
            assert!((window.start_minutes * 60.0 + 0.75).abs() <= 0.5);
            assert!((window.stop_minutes * 60.0 - 0.75).abs() <= 0.5);
        }
    }

    #[test]
    fn events_resolve_an_off_grid_pass_and_an_excluded_gap_from_range_alone() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        // On this line r²=h²+(vt)². The same radius defines either a
        // short visible pass or a short invisible gap around closest approach.
        let radius = PASS_ALTITUDE_KM.hypot(PASS_SPEED_KM_S * 0.75);
        let half_s = ((radius - PASS_ALTITUDE_KM) * (radius + PASS_ALTITUDE_KM)).sqrt() / PASS_SPEED_KM_S;
        let span = (-1.37, 1.63);
        for (min, max, expected) in
            [(0.0, radius, vec![(-half_s, half_s)]), (radius, 2_000.0, vec![(span.0 * 60.0, -half_s), (half_s, span.1 * 60.0)])]
        {
            let req = window_request("EQ", ISS, span, 180.0, 0.001, vec![AccessConstraint::RangeKm { min, max }]);
            let found = compute_access_with_resolver(&scenario, &req, &pass).unwrap();
            assert_eq!(found.len(), expected.len(), "{found:?}");
            for (window, (start_s, stop_s)) in found.iter().zip(expected) {
                assert!((window.start_minutes * 60.0 - start_s).abs() <= req.tolerance_s);
                assert!((window.stop_minutes * 60.0 - stop_s).abs() <= req.tolerance_s);
            }
        }
    }

    #[test]
    fn events_reject_a_rotated_tangent_when_rounded_squares_cancel() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        // (3,4) and (-4,3) are orthogonal, so
        // r² = 35785² + 25(t/4096)² km². No positive-duration pass.
        let moving = |name: &str, frame, minutes: f64| {
            let mut state = pass(name, frame, minutes)?;
            if name == ISS {
                let u = minutes * 60.0 / 4096.0;
                state.position = Vec3::new(EQUATOR_RADIUS_KM + (21_471.0 - 4.0 * u), 28_628.0 + 3.0 * u, 0.0);
                state.velocity = Vec3::new(-4.0, 3.0, 0.0).scale(1.0 / 4096.0);
            }
            Ok(state)
        };
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 0.05, vec![AccessConstraint::RangeKm { min: 0.0, max: 35_785.0 }]);
        for mode in [SearchMode::Fixed, SearchMode::Adaptive] {
            let solution = solve_access_with_resolver(&scenario, &req, &moving, mode).unwrap();
            assert!(solution.windows.is_empty(), "{solution:?}");
        }
    }

    #[test]
    fn events_resolve_range_tangency_despite_rounding_at_long_distance() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        let radius = 35_786.0;
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 0.001, vec![AccessConstraint::RangeKm { min: 0.0, max: radius }]);
        for speed in [0.1, 0.0] {
            let resolver = |name: &str, frame, minutes: f64| {
                let mut state = pass(name, frame, minutes)?;
                if name == ISS {
                    state.position = Vec3::new(EQUATOR_RADIUS_KM + radius, speed * minutes * 60.0, 0.0);
                    state.velocity = Vec3::new(0.0, speed, 0.0);
                }
                Ok(state)
            };
            let result = compute_access_with_resolver(&scenario, &req, &resolver).unwrap();
            if speed == 0.0 {
                assert_eq!(result, [AccessWindow { start_minutes: -1.0, stop_minutes: 1.0 }]);
            } else {
                // (h²+(vt)²) <= h² holds only at t=0, even when the norm rounds to h.
                assert!(result.is_empty(), "{result:?}");
            }
        }
    }

    #[test]
    fn bracket_timing_preserves_signed_ticks_clips_and_distinct_visible_samples() {
        let scenario = equator_facility();
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let edge = |a: f64, b: f64| EventBoundary {
            lower_minutes: a / 60e9,
            upper_minutes: b / 60e9,
            rejected: Some(Rejections { explicit: 1, ..Default::default() }),
        };
        let start = edge(-2., 1.);
        let stop = edge(5., 8.);
        let event = WindowEvents { start, stop };
        let t = event.timing(&scenario).unwrap();
        assert_eq!(t.start.lower.tai_nanoseconds() - scenario.epoch.tai_nanoseconds(), -2);
        assert_eq!((t.start.width_ns, t.start.radius_ns), (3, Some(2)));
        assert_eq!((t.minimum_ns, t.maximum_ns), (4, 10));
        assert_eq!(t.estimate_ns, t.stop.estimate.tai_nanoseconds().abs_diff(t.start.estimate.tai_nanoseconds()));
        let clip = EventBoundary { rejected: None, ..edge(5., 5.) };
        let clipped = WindowEvents { start, stop: clip }.timing(&scenario).unwrap();
        assert_eq!((clipped.stop.width_ns, clipped.stop.radius_ns), (0, None));
        assert_eq!((clipped.minimum_ns, clipped.maximum_ns), (4, 7));
        for invalid in [
            edge(0., 0.1),
            edge(f64::NAN, 1.),
            edge(1., -2.),
            EventBoundary { rejected: None, ..start },
            EventBoundary { rejected: Some(Rejections::default()), ..stop },
        ] {
            assert!(invalid.timing(&scenario).is_err());
        }
        assert!(WindowEvents { start, stop: edge(1., 2.) }.timing(&scenario).is_err());
        assert_eq!(stkcraft_mathlib::formulas::access::bracket_bounds_ns(1, 0, 2), None);
        drop(guard);
        let rows = sink.0.lock().unwrap();
        for name in [
            "access::EventBoundary::timing",
            "access::WindowEvents::timing",
            "mathlib::access::bracket_bounds_ns",
            "mathlib::access::window_duration_ns",
        ] {
            assert!(rows.iter().any(|r| r["function"] == name && r["output"].is_object()), "{name} ok");
            assert!(rows.iter().any(|r| r["function"] == name && r["error"].is_string()), "{name} error");
        }
    }

    #[test]
    fn events_indivisible_bracket_never_reprobes_a_tai_endpoint() {
        // The two grid samples straddle the analytic range-rate zero.
        // Their elapsed TAI instants are adjacent ticks even though the
        // floating minute width exceeds the requested nanosecond.
        let scene = equator_facility();
        let base = straight_pass(&scene);
        let req =
            window_request("EQ", ISS, (-1.4e-9 / 60., 0.1e-9 / 60.), 2e-9, 1e-9, vec![AccessConstraint::RangeRateKmS { min: Some(0.), max: None }]);
        let probes = std::cell::Cell::new(0);
        let resolver = |name: &str, frame, t| {
            if name == ISS {
                probes.set(probes.get() + 1);
            }
            base(name, frame, t)
        };
        let err = solve_access_with_resolver(&scene, &req, &resolver, SearchMode::Fixed).unwrap_err();
        assert!(matches!(err, AccessError::InvalidRequest(_)));
        assert_eq!(probes.get(), 2);
    }

    #[test]
    fn events_do_not_turn_a_single_tangent_point_into_a_positive_duration() {
        let scenario = equator_facility();
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 0.05, vec![AccessConstraint::RangeKm { min: 0.0, max: PASS_ALTITUDE_KM }]);
        assert!(compute_access_with_resolver(&scenario, &req, &straight_pass(&scenario)).unwrap().is_empty());
    }

    #[test]
    fn events_keep_both_sides_of_a_thin_range_band_in_one_grid_cell() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        let min = PASS_ALTITUDE_KM.hypot(PASS_SPEED_KM_S * 2.0);
        let max = PASS_ALTITUDE_KM.hypot(PASS_SPEED_KM_S * 2.4);
        let req = window_request("EQ", ISS, (-0.27, 0.6), 60.0, 0.001, vec![AccessConstraint::RangeKm { min, max }]);
        let solution = solve_access_with_resolver(&scenario, &req, &pass, SearchMode::Adaptive).unwrap();
        let half = |r: f64| ((r - PASS_ALTITUDE_KM) * (r + PASS_ALTITUDE_KM)).sqrt() / PASS_SPEED_KM_S;
        assert_eq!(solution.windows.len(), 2);
        assert_eq!(solution.events.len(), 2);
        for (events, (a, b)) in solution.events.iter().zip([(-half(max), -half(min)), (half(min), half(max))]) {
            for (edge, seconds) in [(events.start, a), (events.stop, b)] {
                assert_eq!(edge.rejected.unwrap().explicit, 1);
                assert!(edge.lower_minutes * 60.0 <= seconds && seconds <= edge.upper_minutes * 60.0);
                assert!((edge.upper_minutes - edge.lower_minutes) * 60.0 <= req.tolerance_s);
            }
        }
        assert_eq!(solution.evaluations, 2 + solution.refinements + solution.subdivisions);
        assert!(solution.subdivisions > 0 && solution.refinements > 0);
        assert!(solution.max_probe_gap_s < (req.stop_minutes - req.start_minutes) * 60.0);
    }

    #[test]
    fn events_preserve_an_observed_gap_even_when_shorter_than_the_time_tolerance() {
        let scenario = equator_facility();
        let min = PASS_ALTITUDE_KM.hypot(PASS_SPEED_KM_S * 0.01);
        let req = window_request("EQ", ISS, (-1.0, 1.0), 60.0, 1.0, vec![AccessConstraint::RangeKm { min, max: 2000.0 }]);
        for mode in [SearchMode::Adaptive, SearchMode::Fixed] {
            let solution = solve_access_with_resolver(&scenario, &req, &straight_pass(&scenario), mode).unwrap();
            let [left, right] = solution.windows.as_slice() else { panic!("observed hole erased: {solution:?}") };
            assert!(left.stop_minutes < 0.0 && right.start_minutes > 0.0);
            assert!(solution.events[0].start.rejected.is_none());
            assert!(solution.events[1].stop.rejected.is_none());
        }
    }

    #[test]
    fn events_resolve_a_direction_jump_across_midnight_and_keep_all_blockers() {
        let scenario = equator_facility();
        // Test a discontinuity in a velocity-aligned cone. The direction
        // changes from away to toward the station at UTC midnight, day 2.
        let radial = |name: &str, frame, minutes: f64| {
            let mut state = straight_pass(&scenario)(name, frame, minutes)?;
            if name == ISS {
                let t = (minutes - 1440.0) * 60.0;
                state.position = Vec3::new(EQUATOR_RADIUS_KM + PASS_ALTITUDE_KM - PASS_SPEED_KM_S * t.abs(), 0.0, 0.0);
                state.velocity = Vec3::new(if t < 0.0 { PASS_SPEED_KM_S } else { -PASS_SPEED_KM_S }, 0.0, 0.0);
            }
            Ok(state)
        };
        let mut req = window_request(ISS, "EQ", (1439.7, 1440.41), 60.0, 0.001, vec![AccessConstraint::ConeHalfAngleDeg(1.0); 64]);
        let solution = solve_access_with_resolver(&scenario, &req, &radial, SearchMode::Adaptive).unwrap();
        let [events] = solution.events.as_slice() else { panic!("{solution:?}") };
        assert_eq!(events.start.rejected.unwrap().explicit, u64::MAX);
        assert!(events.start.lower_minutes < 1440.0 && events.start.upper_minutes >= 1440.0);
        assert!((events.start.upper_minutes - events.start.lower_minutes) * 60.0 <= req.tolerance_s);
        assert_eq!(events.stop, EventBoundary { lower_minutes: req.stop_minutes, upper_minutes: req.stop_minutes, rejected: None });
        req.constraints.push(AccessConstraint::LineOfSight);
        assert!(matches!(compute_access_with_resolver(&scenario, &req, &radial), Err(AccessError::InvalidConstraint(_))));
    }

    #[test]
    fn events_distinguish_a_site_mask_from_a_tied_explicit_constraint() {
        let mut scenario = equator_facility();
        scenario.set_facility("EQ", 0.0, 0.0, 0.0, 45.0, None).unwrap();
        let pass = straight_pass(&scenario);
        let req = window_request("EQ", ISS, (-2.0, 2.0), 240.0, 0.01, vec![AccessConstraint::MinElevationDeg(45.0)]);
        let solution = solve_access_with_resolver(&scenario, &req, &pass, SearchMode::Adaptive).unwrap();
        let [events] = solution.events.as_slice() else { panic!("{solution:?}") };
        assert!(solution.max_probe_gap_s <= 60.0);
        for edge in [events.start, events.stop] {
            assert_eq!(edge.rejected, Some(Rejections { from_mask: true, explicit: 1, ..Default::default() }));
        }
        let reverse = window_request(ISS, "EQ", (-2.0, 2.0), 240.0, 0.01, vec![]);
        let solution = solve_access_with_resolver(&scenario, &reverse, &pass, SearchMode::Adaptive).unwrap();
        assert_eq!(solution.events[0].start.rejected, Some(Rejections { to_mask: true, ..Default::default() }));
    }

    #[test]
    fn events_fail_on_a_discovery_hole_and_on_unrepresentable_or_excessive_work() {
        let scenario = equator_facility();
        let pass = straight_pass(&scenario);
        let interrupted = |name: &str, frame, minutes: f64| {
            if name == ISS && minutes.abs() < 0.01 {
                return Err(ScenarioError::InvalidValue("internal-gap-test-detail".into()));
            }
            pass(name, frame, minutes)
        };
        let mut req = window_request("EQ", ISS, (-1.0, 1.0), 120.0, 0.01, vec![]);
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let error = compute_access_with_resolver(&scenario, &req, &interrupted).unwrap_err();
        assert!(matches!(error, AccessError::InteriorDependency { minutes: 0.0, .. }));
        assert_eq!(compute_access_with_resolver(&scenario, &req, &pass).unwrap().len(), 1);
        req.stop_minutes = 1e6;
        assert!(matches!(compute_access_with_resolver(&scenario, &req, &pass), Err(AccessError::TooManySamples)));
        req.stop_minutes = req.start_minutes + 1e-13;
        assert!(matches!(compute_access_with_resolver(&scenario, &req, &pass), Err(AccessError::InvalidRequest(_))));
        req.tolerance_s = 0.5e-9;
        assert!(matches!(compute_access_with_resolver(&scenario, &req, &pass), Err(AccessError::InvalidRequest(_))));
        drop(guard);
        let records = sink.0.lock().unwrap();
        for name in ["access::solve_access_with_resolver", "access::Search::scan", "access::Search::probe", "access::evaluate"] {
            assert!(records.iter().any(|r| r["function"] == name && r["error"].is_null()), "missing success {name}");
            assert!(records.iter().any(|r| r["function"] == name && !r["error"].is_null()), "missing error {name}");
        }
        assert!(records.iter().all(|r| !r.to_string().contains(ISS) && !r.to_string().contains("internal-gap-test-detail")));
    }

    #[test]
    fn fixed_grid_can_miss_an_off_grid_elevation_pass() {
        // Documented sampling contract: only windows longer than step_s are guaranteed to be
        // detected. An 80 deg pass lasts about 25 s; 120 s samples at -90 s and +30 s miss it.
        let scenario = equator_facility();
        let constraints = vec![AccessConstraint::MinElevationDeg(80.0)];
        let coarse = window_request("EQ", ISS, (-9.5, 10.0), 120.0, 0.5, constraints.clone());
        let pass = straight_pass(&scenario);
        assert!(solve_access_with_resolver(&scenario, &coarse, &pass, SearchMode::Fixed).unwrap().windows.is_empty());
        let adaptive = solve_access_with_resolver(&scenario, &coarse, &pass, SearchMode::Adaptive).unwrap();
        assert_eq!(adaptive.windows.len(), 1);
        assert!(adaptive.subdivisions > 0);
        let fine = window_request("EQ", ISS, (-9.5, 10.0), 10.0, 0.5, constraints);
        let windows = compute_access_with_resolver(&scenario, &fine, &pass).unwrap();
        assert_eq!(windows.len(), 1, "{windows:?}");
        let expected_s = 2.0 * PASS_ALTITUDE_KM / (PASS_SPEED_KM_S * 80.0_f64.to_radians().tan());
        let duration_s = (windows[0].stop_minutes - windows[0].start_minutes) * 60.0;
        assert!((duration_s - expected_s).abs() <= 2.0 * fine.tolerance_s, "duration {duration_s} s, expected {expected_s} s");
    }
}
