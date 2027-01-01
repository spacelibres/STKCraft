//! Read conditional timing evidence from a computed access context.
//! No access search runs here. The caller supplies the expected solve identity,
//! epoch and analysis range, not a name or a position in a sorted source list.
use super::{BRACKET_MODEL, access_digest};
use serde::Deserialize;
use serde_json::{Value, json};
use stkcraft_mathlib::formulas::access::{bracket_bounds_ns, window_duration_ns};
use stkcraft_modules::access::{GeometryUsage, MAX_WINDOWS};
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::function_result;
mod probes;
pub use probes::checked_probe_usage;

#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryEvidence {
    /// Signed minutes since the scenario's TAI epoch.
    pub estimate_minutes: f64,
    /// Lower probe, quantized midpoint and upper probe. Equal for a clip.
    pub tai: [Epoch; 3],
    pub width_ns: u128,
    /// None fixes an analysis limit. A crossing radius is conditional on
    /// the crossing lying in the bracket, with no bound on model errors.
    pub radius_ns: Option<u128>,
    /// Rejections on the nonvisible side, in the producer's canonical order.
    pub failed_conditions: Vec<&'static str>,
    /// Zero-based positions in this exact solve's constraints array.
    pub constraint_indices: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowEvidence {
    pub start: BoundaryEvidence,
    pub stop: BoundaryEvidence,
    pub min_ns: u128,
    pub estimate_ns: u128,
    pub max_ns: u128,
}

#[derive(Clone, Copy)]
struct Domain {
    epoch: Epoch,
    range: (f64, f64),
    tolerance_s: f64,
    constraints: usize,
}

fn instant(epoch: Epoch, minutes: f64) -> Option<Epoch> {
    let result = TimeSpan::from_seconds_f64(minutes * 60.).ok().and_then(|dt| epoch.checked_add(dt).ok());
    function_result("compute_api::evidence::instant", || {
        json!({"input":{"epoch_tai":epoch.parts().ok(),"minutes":minutes},
        "output":{"tai":result.and_then(|v|v.parts().ok())},"error":result.is_none()})
    });
    result
}

fn boundary(edge: &Value, start: bool, domain: Domain) -> Option<BoundaryEvidence> {
    const CONDITIONS: [&str; 5] = ["degenerate", "fromMask", "toMask", "fromFov", "toFov"];
    let result = (|| {
        let lo = edge.get("lowerMinutes")?.as_f64()?;
        let hi = edge.get("upperMinutes")?.as_f64()?;
        let width_s = (hi - lo) * 60.;
        if !(domain.range.0 <= lo && lo <= hi && hi <= domain.range.1 && width_s <= domain.tolerance_s)
            || edge.get("widthSeconds")?.as_f64()? != width_s
        {
            return None;
        }
        let mid = lo.midpoint(hi);
        let tai = [instant(domain.epoch, lo)?, instant(domain.epoch, mid)?, instant(domain.epoch, hi)?];
        let [lower, estimate, upper] = tai;
        let names = edge.get("failedConditions")?.as_array()?;
        let indices = edge.get("constraintIndices")?.as_array()?;
        if names.len() > CONDITIONS.len() || indices.len() > domain.constraints {
            return None;
        }
        let mut allowed = CONDITIONS.into_iter();
        let failed_conditions = names
            .iter()
            .map(|v| {
                let name = v.as_str()?;
                allowed.find(|s| *s == name)
            })
            .collect::<Option<Vec<_>>>()?;
        let constraint_indices = indices.iter().map(|v| usize::try_from(v.as_u64()?).ok()).collect::<Option<Vec<_>>>()?;
        let mut next = 0;
        for &index in &constraint_indices {
            if index < next || index >= domain.constraints {
                return None;
            }
            next = index + 1;
        }
        let cause = edge.get("cause")?.as_str()?;
        let failed = !failed_conditions.is_empty() || !constraint_indices.is_empty();
        let (width_ns, radius_ns) = match cause {
            "analysisStart" if start && !failed && lo == hi && lo == domain.range.0 => (0, None),
            "analysisStop" if !start && !failed && lo == hi && hi == domain.range.1 => (0, None),
            "timeInterval" if failed_conditions.is_empty() && !constraint_indices.is_empty() && lo == hi => (0, Some(0)),
            "constraints" if failed && lower < upper => {
                let (width, radius) = bracket_bounds_ns(lower.tai_nanoseconds(), estimate.tai_nanoseconds(), upper.tai_nanoseconds())?;
                (width, Some(radius))
            }
            _ => return None,
        };
        // Both the pre-quantization bracket and the actual integer clock
        // must meet the tolerance. A clipped boundary has no search radius.
        if width_ns as f64 / 1e9 > domain.tolerance_s
            || edge.get("tai")?
                != &json!({
                    "lower":lower.parts().ok()?,"estimate":estimate.parts().ok()?,"upper":upper.parts().ok()?,
                    "widthNs":width_ns.to_string(),"radiusNs":radius_ns.map(|n|n.to_string())
                })
        {
            return None;
        }
        Some(BoundaryEvidence { estimate_minutes: mid, tai, width_ns, radius_ns, failed_conditions, constraint_indices })
    })();
    function_result("compute_api::evidence::boundary", || {
        json!({
        "input":{"start":start,"epoch_tai":domain.epoch.parts().ok(),"range_min":domain.range,"tolerance_s":domain.tolerance_s,"constraints":domain.constraints,
        "lower_min":edge.get("lowerMinutes").and_then(Value::as_f64),"upper_min":edge.get("upperMinutes").and_then(Value::as_f64)},
        "output":result.as_ref().map(|v|json!({"width_ns":v.width_ns.to_string(),"radius_ns":v.radius_ns.map(|n|n.to_string()),"conditions":v.failed_conditions.len(),"indices":v.constraint_indices})),
        "error":result.is_none()})
    });
    result
}

/// Resolve a built-in formula once for all producers and replay consumers.
/// An input digest does not certify the output of a numerical algorithm.
pub fn formula_reference(id: &'static str) -> Option<Value> {
    use stkcraft_mathlib::evidence::{ScopedProof, records};
    static RECORDS: std::sync::OnceLock<Option<Vec<ScopedProof>>> = std::sync::OnceLock::new();
    let row = RECORDS.get_or_init(|| records().ok()).as_ref().and_then(|rows| rows.iter().find(|r| r.formula_id == id));
    let result = row.map(|r| json!({"id":id,"inputsSha256":r.inputs_sha256}));
    function_result(
        "compute_api::evidence::formula_reference",
        || json!({"input":{"id_bytes":id.len(),"source":"builtin"},"output":result,"error":result.is_none()}),
    );
    result
}

/// Select only the formulas used by the recorded probe counters. The order
/// is part of the wire identity. Never iterate an untrusted reference list.
pub fn probe_formulas(geometry: &Value) -> Option<Value> {
    let result = (|| {
        if geometry.get("scope")? != "probeGeometry" || geometry.get("algorithmStatus")? != "unproved" {
            return None;
        }
        let g = GeometryUsage::deserialize(geometry).ok()?;
        let active = [
            ("frames.geodetic.inverse", g.satellite_inverses > 0),
            ("access.aer.localHorizontal", g.local_elevations > 0 || g.sun_ground_elevation_tests > 0),
            ("access.aer.localRates", g.station_rates > 0),
            ("access.range.rate", g.station_rates > 0 || g.range_rate_filters > 0),
            ("access.visibility.lineOfSight", g.line_of_sight > 0),
            (stkcraft_mathlib::formulas::sensor::CONE_FORMULA, g.conic > 0),
            ("sensor.fov.rectangular", g.rectangular > 0),
            ("sensor.pointing.nadir", g.nadir > 0 || g.orbital_azimuth_tests > 0),
        ];
        let mut rows = Vec::new();
        for (id, present) in active {
            if present {
                rows.push(formula_reference(id)?);
            }
        }
        Some(Value::Array(rows))
    })();
    function_result("compute_api::evidence::probe_formulas", || {
        let count = |key: &str| geometry.get(key).and_then(Value::as_u64);
        json!({"input":{"frame":"ecef","inverses":count("satelliteInverses"),"elevations":count("localElevationTests"),
            "rates":count("stationRateTests"),"filters":count("rangeRateFilterTests"),"los":count("lineOfSightTests"),
            "cones":count("conicTests"),"rectangles":count("rectangularTests"),"nadir":count("nadirEvaluations"),"coincident":count("coincidentProbes")},
            "output":{"formulas":result.as_ref().and_then(Value::as_array).map(Vec::len)},"error":result.is_none()})
    });
    result
}

/// Summarize only detected event brackets on the TAI nanosecond grid.
/// A clip has no crossing radius. Every crossing must supply one.
pub fn timing_metadata(count: usize, crossings: usize, max_radius_ns: Option<u128>) -> Option<Value> {
    let result = (|| {
        let clips = count.checked_mul(2)?.checked_sub(crossings)?;
        if (crossings > 0) != max_radius_ns.is_some() {
            return None;
        }
        let mut formulas = Vec::new();
        if crossings > 0 {
            formulas.push(formula_reference("access.event.bracket")?);
        }
        if count > 0 {
            formulas.push(formula_reference("access.window.duration")?);
        }
        Some(json!({"algorithm":BRACKET_MODEL,"timeScale":"TAI","unit":"ns","encoding":"decimalString",
            "estimate":"quantizedMinuteMidpoint","scope":"conditionalOnCrossingInBracket",
            "crossings":crossings,"clips":clips,"maxRadiusNs":max_radius_ns.map(|n|n.to_string()),
            "algorithmStatus":if count==0{"notEvaluated"}else{"unproved"},"formulas":formulas}))
    })();
    function_result("compute_api::evidence::timing_metadata", || {
        json!({"input":{"model":BRACKET_MODEL,"time_scale":"TAI","events":count,"crossings":crossings,"max_radius_ns":max_radius_ns.map(|v|v.to_string())},
            "output":{"clips":result.as_ref().and_then(|v|v.get("clips"))},"error":result.is_none()})
    });
    result
}

/// Check a source's `stateContext` from access, timeline or report preview.
/// Supply the epoch, elapsed TAI minutes and a previously pinned context hash.
/// If the hash comes from this same response, the check establishes internal
/// consistency only. An empty event list is distinct from missing evidence.
/// No duration bound can be transferred to an aggregate or to missed events.
pub fn checked_access_events(context: &Value, epoch: Epoch, range: (f64, f64), expected_context_sha256: &str) -> Option<Vec<WindowEvidence>> {
    let result = (|| {
        let access = context.get("access")?;
        let constraints = access.get("constraints")?.as_array()?.len();
        let events = access.get("events")?.as_array()?;
        let tolerance_s = access.get("toleranceSeconds")?.as_f64()?;
        if expected_context_sha256.len() != 64
            || access.get("contextSha256")?.as_str()? != expected_context_sha256
            || constraints > u64::BITS as usize
            || events.len() > MAX_WINDOWS
            || range.0 >= range.1
            || access_digest(context)? != expected_context_sha256
            || context.get("accuracy")? != "unverified"
            || context.get("startTai")? != &json!(instant(epoch, range.0)?.parts().ok()?)
            || context.get("stopTai")? != &json!(instant(epoch, range.1)?.parts().ok()?)
        {
            return None;
        }
        checked_probe_usage(context, range)?;
        let plan = probes::temporal(access, range)?;
        let scheduled = |edge: &BoundaryEvidence| -> Option<u64> {
            let bits = edge.constraint_indices.iter().try_fold(0u64, |m, &i| Some(m | 1u64.checked_shl(u32::try_from(i).ok()?)?))?;
            if edge.radius_ns == Some(0) { (bits != 0 && bits & !plan.mask == 0).then_some(bits) } else { (bits & plan.mask == 0).then_some(0) }
        };
        let domain = Domain { epoch, range, tolerance_s, constraints };
        let mut out = Vec::with_capacity(events.len());
        let mut crossings = 0;
        let mut max_radius = None;
        let mut last = None;
        for event in events {
            let start = boundary(event.get("start")?, true, domain)?;
            let stop = boundary(event.get("stop")?, false, domain)?;
            let [a, _, _] = start.tai;
            let [_, _, b] = stop.tai;
            if last.is_some_and(|v| v > a) {
                return None;
            }
            last = Some(b);
            let [min_ns, estimate_ns, max_ns] = window_duration_ns(start.tai.map(Epoch::tai_nanoseconds), stop.tai.map(Epoch::tai_nanoseconds))?;
            if !plan.accepts_duration(estimate_ns)
                || !plan.covers(
                    a.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds())?,
                    b.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds())?,
                    scheduled(&start)?,
                    scheduled(&stop)?,
                )
            {
                return None;
            }
            if event.get("duration")? != &json!({"minNs":min_ns.to_string(),"estimateNs":estimate_ns.to_string(),"maxNs":max_ns.to_string()}) {
                return None;
            }
            for radius in [start.radius_ns, stop.radius_ns].into_iter().flatten() {
                crossings += 1;
                max_radius = max_radius.max(Some(radius));
            }
            out.push(WindowEvidence { start, stop, min_ns, estimate_ns, max_ns });
        }
        (access.get("timing")? == &timing_metadata(out.len(), crossings, max_radius)?).then_some(out)
    })();
    function_result("compute_api::evidence::checked_access_events", || {
        json!({"input":{"epoch_tai":epoch.parts().ok(),"range_min":range,
        "expected_sha256":(expected_context_sha256.len()==64&&expected_context_sha256.bytes().all(|v|v.is_ascii_hexdigit())).then_some(expected_context_sha256)},
        "output":{"windows":result.as_ref().map(Vec::len),"cone_model":result.is_some() && context.pointer("/access/geometry/coneModel").is_some(),"local_angles":result.is_some() && context.pointer("/access/geometry/localHorizontal").is_some()},"error":result.is_none()})
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_time::EpochParts;

    #[test]
    fn ziml_crossing_and_fixed_end_cannot_exchange_roles() {
        // P2aw clip.json (818..819 TAI min), ZIML -> ISS, event 1.
        let epoch = Epoch::from_tai_nanoseconds(850_910_405_000_000_000);
        assert_eq!(epoch.parts().ok(), Some(EpochParts { seconds: 850910405, nanoseconds: 0 }));
        let domain = Domain { epoch, range: (818., 819.), tolerance_s: 0.001, constraints: 1 };
        let mut start = json!({"cause":"constraints","constraintIndices":[],"failedConditions":["fromMask"],
            "lowerMinutes":818.3123626708984,"upperMinutes":818.3123779296875,"widthSeconds":0.00091552734375,
            "tai":{"lower":{"seconds":850959503,"nanoseconds":741760254},"estimate":{"seconds":850959503,"nanoseconds":742218018},
            "upper":{"seconds":850959503,"nanoseconds":742675781},"radiusNs":"457764","widthNs":"915527"}});
        let limit = json!({"seconds":850959545,"nanoseconds":0});
        let mut stop = json!({"cause":"analysisStop","constraintIndices":[],"failedConditions":[],"lowerMinutes":819.0,"upperMinutes":819.0,"widthSeconds":0.0,
            "tai":{"lower":limit,"estimate":limit,"upper":limit,"radiusNs":null,"widthNs":"0"}});
        assert_eq!(boundary(&start, true, domain).map(|v| (v.width_ns, v.radius_ns)), Some((915_527, Some(457_764))));
        assert_eq!(boundary(&stop, false, domain).map(|v| (v.width_ns, v.radius_ns)), Some((0, None)));
        assert!(boundary(&stop, true, domain).is_none());
        assert!(boundary(&stop, false, Domain { range: (818., 1440.), ..domain }).is_none());
        stop["tai"]["radiusNs"] = json!("0");
        assert!(boundary(&stop, false, domain).is_none());
        start["tai"]["radiusNs"] = json!("457763");
        assert!(boundary(&start, true, domain).is_none());
        assert!(instant(epoch, f64::NAN).is_none());
    }
}
