//! Read conditional timing evidence from a computed access context.
//! No access search runs here. The caller supplies the expected solve identity,
//! epoch and analysis range, not a name or a position in a sorted source list.
use super::{BRACKET_MODEL, access_digest};
use serde_json::{Value, json};
use stkcraft_mathlib::formulas::access::{bracket_bounds_ns, window_duration_ns};
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::function_result;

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

fn timing_matches(timing: &Value, count: usize, crossings: usize, max_radius: Option<u128>) -> bool {
    use stkcraft_mathlib::evidence::{ScopedProof, records};
    static RECORDS: std::sync::OnceLock<Option<Vec<ScopedProof>>> = std::sync::OnceLock::new();
    let result = (|| {
        let rows = RECORDS.get_or_init(|| records().ok()).as_ref()?;
        let mut formulas = Vec::new();
        for (id, used) in [("access.event.bracket", crossings > 0), ("access.window.duration", count > 0)] {
            if used {
                let entry = rows.iter().find(|r| r.formula_id == id)?;
                formulas.push(json!({"id":id,"inputsSha256":entry.inputs_sha256}));
            }
        }
        let clips = count.checked_mul(2)?.checked_sub(crossings)?;
        Some(
            timing
                == &json!({"algorithm":BRACKET_MODEL,"timeScale":"TAI","unit":"ns","encoding":"decimalString",
            "estimate":"quantizedMinuteMidpoint","scope":"conditionalOnCrossingInBracket",
            "crossings":crossings,"clips":clips,"maxRadiusNs":max_radius.map(|n|n.to_string()),
            "algorithmStatus":if count==0{"notEvaluated"}else{"unproved"},"formulas":formulas}),
        )
    })() == Some(true);
    function_result("compute_api::evidence::timing_matches", || {
        json!({
        "input":{"model":BRACKET_MODEL,"events":count,"crossings":crossings,"max_radius_ns":max_radius.map(|v|v.to_string())},
        "output":{"matches":result},"error":!result})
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
            || constraints > 64
            || events.len() > 10_000
            || range.0 >= range.1
            || tolerance_s <= 0.
            || access_digest(context)? != expected_context_sha256
            || context.get("frame")? != "ecef"
            || context.get("timeScale")? != "TAI"
            || context.get("accuracy")? != "unverified"
            || access.pointer("/search/completeness")? != "unverified"
            || access.pointer("/search/toleranceScope")? != "detectedBrackets"
            || context.get("startTai")? != &json!(instant(epoch, range.0)?.parts().ok()?)
            || context.get("stopTai")? != &json!(instant(epoch, range.1)?.parts().ok()?)
        {
            return None;
        }
        // A self-consistent digest can still refer to an obsolete
        // projection. Only sampled local elevations carry this binding.
        let geometry = access.get("geometry")?;
        let sampled = geometry.get("localElevationTests")?.as_u64()? > 0;
        let model = sampled.then(stkcraft_mathlib::formulas::access::horizontal_contract);
        if geometry.get("localHorizontal") != model.as_ref() {
            return None;
        }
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
            if event.get("duration")? != &json!({"minNs":min_ns.to_string(),"estimateNs":estimate_ns.to_string(),"maxNs":max_ns.to_string()}) {
                return None;
            }
            for radius in [start.radius_ns, stop.radius_ns].into_iter().flatten() {
                crossings += 1;
                max_radius = max_radius.max(Some(radius));
            }
            out.push(WindowEvidence { start, stop, min_ns, estimate_ns, max_ns });
        }
        timing_matches(access.get("timing")?, out.len(), crossings, max_radius).then_some(out)
    })();
    function_result("compute_api::evidence::checked_access_events", || {
        json!({"input":{"epoch_tai":epoch.parts().ok(),"range_min":range,
        "expected_sha256":(expected_context_sha256.len()==64&&expected_context_sha256.bytes().all(|v|v.is_ascii_hexdigit())).then_some(expected_context_sha256)},
        "output":{"windows":result.as_ref().map(Vec::len),"local_angles":result.is_some() && context.pointer("/access/geometry/localHorizontal").is_some()},"error":result.is_none()})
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
