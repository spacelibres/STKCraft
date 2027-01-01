//! Cross-check successful solver observations without running a second search.
use super::{GeometryUsage, probe_formulas};
use serde::Deserialize;
use serde_json::{Value, json};
use stkcraft_modules::access::{DISCOVERY_LIMIT_S, MAX_SAMPLES, SearchMode, grid_intervals, line_of_sight_contract};
use stkcraft_time::TimeSpan;
use stkcraft_trace::function_result;

fn budget(access: &Value, range: (f64, f64)) -> Option<(SearchMode, u64)> {
    let search = access.get("search");
    let result = (|| {
        let s = search?;
        let mode = [SearchMode::Fixed, SearchMode::Adaptive].into_iter().find(|m| {
            let (name, algorithm) = m.identity();
            s.get("mode").and_then(Value::as_str) == Some(name) && s.get("algorithm").and_then(Value::as_str) == Some(algorithm)
        })?;
        let n = s.get("evaluations")?.as_u64()?;
        let splits = s.get("subdivisions")?.as_u64()?;
        let refine = s.get("refinements")?.as_u64()?;
        let gap = s.get("maxProbeGapSeconds")?.as_f64()?;
        let tol = access.get("toleranceSeconds")?.as_f64()?;
        let step = access.get("stepSeconds")?.as_f64()?;
        let intervals = grid_intervals(range, step)?;
        let start = TimeSpan::from_seconds_f64(range.0 * 60.).ok()?;
        let stop = TimeSpan::from_seconds_f64(range.1 * 60.).ok()?;
        let span_ns = stop.as_nanoseconds().checked_sub(start.as_nanoseconds())?;
        if !(2..=MAX_SAMPLES).contains(&n)
            || s.get("evaluationLimit")?.as_u64()? != MAX_SAMPLES
            || !(1e-9..=step).contains(&tol)
            || gap <= 0.
            || gap > span_ns as f64 / 1e9
            || s.get("completeness")? != "unverified"
            || s.get("toleranceScope")? != "detectedBrackets"
        {
            return None;
        }
        match mode {
            SearchMode::Fixed if splits != 0 || s.get("elevationSubdivisions").is_some() => return None,
            SearchMode::Adaptive if s.get("elevationSubdivisions")?.as_u64()? > splits || gap > DISCOVERY_LIMIT_S => return None,
            _ => {}
        }
        // Both endpoints are preflight probes. Compare the final regular
        // point in the same minute and TAI grids as the search loop.
        let tail = range.0 + (intervals - 1) as f64 * (step / 60.);
        let snapped = intervals > 1 && (tail >= range.1 || TimeSpan::from_seconds_f64(tail * 60.).ok()? == stop);
        let regular = intervals + 1 - u64::from(snapped);
        (n.checked_sub(splits)?.checked_sub(refine)? == regular).then_some((mode, n))
    })();
    function_result("compute_api::probes::budget", || {
        json!({"input":{"range_min":range,"scale":"TAI","step_s":access.get("stepSeconds").and_then(Value::as_f64),
        "splits":search.and_then(|s|s.get("subdivisions")).and_then(Value::as_u64),"refinements":search.and_then(|s|s.get("refinements")).and_then(Value::as_u64)},
        "output":result.map(|(m,n)|json!({"adaptive":m==SearchMode::Adaptive,"evaluations":n})),"error":result.is_none()})
    });
    result
}

#[derive(Default)]
struct Endpoint {
    station: bool,
    tracking_satellite: bool,
    nadir: bool,
    cone: bool,
    rectangle: bool,
}

fn endpoint(source: &Value, spec: &Value) -> Option<Endpoint> {
    let result = (|| {
        let station = |v: &Value| match v.get("kind")?.as_str()? {
            "surface" => Some(true),
            "tle" | "oem" | "elements" => Some(false),
            _ => None,
        };
        let mut out = Endpoint { station: station(source)?, ..Endpoint::default() };
        let mask = spec.get("elevationMaskDeg")?;
        if (out.station && !(-90.0..=90.0).contains(&mask.as_f64()?)) || (!out.station && !mask.is_null()) {
            return None;
        }
        let sensor = source.get("objectId")?.as_u64()? != source.get("positionSourceId")?.as_u64()?;
        if !sensor {
            return (spec.get("fov").is_none() && spec.get("boresight").is_none()).then_some(out);
        }
        match spec.pointer("/fov/type")?.as_str()? {
            "cone" => out.cone = true,
            "rect" => out.rectangle = true,
            _ => return None,
        }
        match spec.pointer("/boresight/mode")?.as_str()? {
            "tracking" => out.tracking_satellite = !station(spec.pointer("/boresight/trackingSource")?)?,
            "nadirEci" | "nadirEcf" => out.nadir = true,
            "fixed" => {}
            _ => return None,
        }
        Some(out)
    })();
    function_result("compute_api::probes::endpoint", || {
        json!({"input":{"object_id":source.get("objectId").and_then(Value::as_u64),
        "position_source_id":source.get("positionSourceId").and_then(Value::as_u64),"frame":"ECEF","mask_deg":spec.get("elevationMaskDeg").and_then(Value::as_f64)},
        "output":result.as_ref().map(|e|json!({"station":e.station,"tracking_satellite":e.tracking_satellite,"cone":e.cone,"rect":e.rectangle,"nadir":e.nadir})),
        "error":result.is_none()})
    });
    result
}

/// Rebuild the effective schedule from bounded, canonical filter rows.
pub(super) fn temporal(a: &Value, range: (f64, f64)) -> Option<stkcraft_modules::access::TemporalPlan> {
    use stkcraft_modules::access::{TemporalFilter, TemporalPlan};
    let result = (|| {
        let constraints = a.get("constraints")?.as_array()?;
        if constraints.len() > u64::BITS as usize {
            return None;
        }
        let mut filters = Vec::new();
        for (i, c) in constraints.iter().enumerate() {
            if matches!(c.get("type").and_then(Value::as_str), Some("intervals" | "duration")) {
                let f = TemporalFilter::parse(c)?;
                if json!(f) != *c {
                    return None;
                }
                filters.push((i, f));
            }
        }
        let plan =
            TemporalPlan::compile(range, filters.iter().map(|(i, f)| (*i, f)), |s| TimeSpan::from_seconds_f64(s).ok().map(|v| v.as_nanoseconds()))?;
        (a.get("temporal") == plan.metadata().as_ref()).then_some(plan)
    })();
    function_result(
        "compute_api::probes::temporal",
        || json!({"input":{"scale":"TAI","range_min":range},"output":result.as_ref().map(|p|p.cuts.len()),"error":result.is_none()}),
    );
    result
}

/// Check the search and geometry parts of a context, in TAI minutes.
/// This does not authenticate the record or inspect its event brackets.
/// For a complete event replay use [super::checked_access_events].
pub fn checked_probe_usage(context: &Value, range: (f64, f64)) -> Option<GeometryUsage> {
    let result = (|| {
        let a = context.get("access")?;
        let geometry = a.get("geometry")?;
        let constraints = a.get("constraints")?.as_array()?;
        if constraints.len() > u64::BITS as usize || context.get("frame")? != "ecef" || context.get("timeScale")? != "TAI" {
            return None;
        }
        let (mode, n) = budget(a, range)?;
        temporal(a, range)?;
        let [first, second] = context.get("sources")?.as_array()?.as_slice() else { return None };
        let from = endpoint(first, a.get("from")?)?;
        let to = endpoint(second, a.get("to")?)?;
        let g = GeometryUsage::deserialize(geometry).ok()?;
        // Both mount resolutions and any tracking-target resolution precede
        // the zero-range return. Every other operation requires a direction.
        let rays = n.checked_sub(g.degenerate)?;
        let pair = |x: bool, y: bool| u64::from(x) + u64::from(y);
        let stations = pair(from.station, to.station);
        let inverses = 2 - stations + pair(from.tracking_satellite, to.tracking_satellite);
        let mut source = None;
        let (mut at_from, mut at_to) = (false, false);
        let (mut az_from, mut az_to, mut sun_from, mut sun_to) = (false, false, false, false);
        let mut los = 0;
        let mut rates = false;
        let mut cones = 0;
        let mut rects = 0;
        for c in constraints {
            match c.as_str() {
                Some("los") => los += 1,
                Some("sensorFov" | "tracking") => {}
                Some(_) => return None,
                None => match c.get("type")?.as_str()? {
                    "intervals" | "duration" => {}
                    "azimuth" | "sunGroundElevation" => {
                        use stkcraft_modules::access::{AccessEndpoint, AngleFilter};
                        let f = AngleFilter::parse(c)?;
                        if json!(f) != *c {
                            return None;
                        }
                        match f {
                            AngleFilter::Azimuth { endpoint, .. } => match endpoint {
                                AccessEndpoint::From => az_from = true,
                                AccessEndpoint::To => az_to = true,
                            },
                            AngleFilter::SunGroundElevation { endpoint, sun_source, .. } => {
                                if source.is_some_and(|s| s != sun_source) {
                                    return None;
                                }
                                source = Some(sun_source);
                                match endpoint {
                                    AccessEndpoint::From if from.station => sun_from = true,
                                    AccessEndpoint::To if to.station => sun_to = true,
                                    _ => return None,
                                }
                            }
                        }
                    }
                    "lighting" => {
                        use stkcraft_modules::access::{AccessEndpoint, LightingFilter};
                        let filter = LightingFilter::deserialize(c).ok()?;
                        // Replay only canonical records, including the actual solar choice.
                        if json!(filter) != *c || source.is_some_and(|s| s != filter.sun_source) {
                            return None;
                        }
                        source = Some(filter.sun_source);
                        match filter.endpoint {
                            AccessEndpoint::From => at_from = true,
                            AccessEndpoint::To => at_to = true,
                        }
                    }
                    "rangeRate" => rates = true,
                    "cone" => cones += 1,
                    "rect" => rects += 1,
                    "range" | "minElevation" => {}
                    _ => return None,
                },
            }
        }
        let angular = (az_from || az_to || sun_from || sun_to).then(stkcraft_modules::access::angle_contract);
        if g.azimuth_tests != rays * pair(az_from, az_to)
            || g.orbital_azimuth_tests != rays * pair(az_from && !from.station, az_to && !to.station)
            || g.sun_ground_elevation_tests != n * pair(sun_from, sun_to)
            || geometry.get("angles") != angular.as_ref()
            || [
                ("azimuthTests", g.azimuth_tests),
                ("orbitalAzimuthTests", g.orbital_azimuth_tests),
                ("sunGroundElevationTests", g.sun_ground_elevation_tests),
                ("lightingTests", g.lighting_tests),
            ]
            .into_iter()
            .any(|(key, count)| count == 0 && geometry.get(key).is_some())
            || g.lighting_tests != n * pair(at_from, at_to)
            || geometry.get("lighting") != source.map(stkcraft_modules::access::lighting_contract).as_ref()
            || g.satellite_inverses != n * inverses
            || g.nadir != n * pair(from.nadir, to.nadir)
            || g.local_elevations != rays * (1 + u64::from(to.station))
            || g.station_rates != if mode == SearchMode::Adaptive { rays * stations } else { 0 }
            || g.range_rate_filters != rays * u64::from(rates)
            || g.line_of_sight != rays * los
            || a.get("rangeRatePositive") != rates.then(|| json!("receding")).as_ref()
            || (g.station_rates == 0 && a.pointer("/search/elevationSubdivisions").and_then(Value::as_u64).is_some_and(|v| v > 0))
        {
            return None;
        }
        // A mounted sensor always supplies an axis. A bare site never
        // does. A bare satellite may have no usable velocity direction
        // at a subset of probes, shared by all explicit aperture tests.
        let mut directed = if from.cone || from.rectangle {
            Some(rays)
        } else if from.station {
            Some(0)
        } else {
            None
        };
        for (observed, implicit, explicit) in [(g.conic, pair(from.cone, to.cone), cones), (g.rectangular, pair(from.rectangle, to.rectangle), rects)]
        {
            let extra = observed.checked_sub(implicit * rays)?;
            match extra.checked_div(explicit) {
                None if extra == 0 => {}
                Some(count) if count <= rays && count * explicit == extra && directed.is_none_or(|v| v == count) => directed = Some(count),
                _ => return None,
            }
        }
        let local = (g.local_elevations > 0 || g.sun_ground_elevation_tests > 0).then(stkcraft_mathlib::formulas::access::horizontal_contract);
        let line = (g.line_of_sight > 0).then(line_of_sight_contract);
        // A rounded half-chord angle need not reproduce an inclusive cone edge.
        let cone = (g.conic > 0).then(stkcraft_mathlib::formulas::sensor::cone_contract);
        (geometry.get("localHorizontal") == local.as_ref()
            && geometry.get("coneModel") == cone.as_ref()
            && geometry.get("lineOfSight") == line.as_ref()
            && geometry.get("formulas")? == &probe_formulas(geometry)?)
            .then_some(g)
    })();
    function_result("compute_api::probes::checked_probe_usage", || {
        json!({"input":{"range_min":range,"scale":"TAI","frame":"ECEF",
        "evaluations":context.pointer("/access/search/evaluations").and_then(Value::as_u64),
        "constraints":context.pointer("/access/constraints").and_then(Value::as_array).map(Vec::len)},
        "output":result,"error":result.is_none()})
    });
    result
}
