//! Checked client projection of a single full-period lighting report.
//! The enclosing session authenticates the response. The digest detects
//! inconsistent fields, not a malicious producer who can replace both.
use super::{MAX_REPORT_ROWS, Value, function_result, json, table};
use sha2::{Digest, Sha256};
pub use stkcraft_access::lighting::Lighting;
use stkcraft_access::{
    BoundaryTiming, WindowTiming,
    lighting::{Interval, Solution},
};
use stkcraft_mathlib::formulas::access::{bracket_bounds_ns, window_duration_ns};
use stkcraft_modules::propagation::lunisolar as model;
use stkcraft_time::{Epoch, TimeSpan};

#[derive(Debug)]
pub struct Clip {
    pub state: Lighting,
    pub start_ns: i128,
    pub stop_ns: i128,
    pub info: String,
    observed_center_ns: i128,
}

impl Clip {
    /// Use a point inside the observed phase, away from uncertain contacts.
    pub fn center(&self) -> f64 {
        let value = self.observed_center_ns as f64 / 60e9;
        function_result(
            "report::lighting::Clip::center",
            || json!({"input":{"state":self.state,"start_ns":self.start_ns.to_string(),"stop_ns":self.stop_ns.to_string()},"output":{"tai_min":value}}),
        );
        value
    }
}

#[derive(Debug)]
pub struct Playback {
    pub object_id: u32,
    pub target: String,
    pub analytic: bool,
    pub digest: String,
    pub clips: Vec<Clip>,
}

/// Hash the unsigned context, ordered evidence and section totals identically
/// at generation and presentation. Never hash the digest itself.
pub fn context_digest(unsigned: &Value, intervals: &[Value], sections: &Value) -> Option<String> {
    let result = (|| {
        if !unsigned["lighting"].is_object()
            || unsigned["lighting"].get("contextSha256").is_some()
            || intervals.is_empty()
            || intervals.len() > MAX_REPORT_ROWS
        {
            return None;
        }
        let mut h = Sha256::new();
        serde_json::to_writer(&mut h, &(unsigned, intervals, sections)).ok()?;
        Some(format!("{:x}", h.finalize()))
    })();
    function_result(
        "report::lighting::context_digest",
        || json!({"input":{"intervals":intervals.len()},"output":{"sha256":result},"error":result.is_none()}),
    );
    result
}

impl Playback {
    pub fn request(target: &str, analytic: bool, format: &str) -> Value {
        let params = json!({"kind":"lighting","target":target,"sunSource":if analytic {"analyticPreview"}else{"de440s"},"format":format});
        function_result(
            "report::lighting::Playback::request",
            || json!({"input":{"target_bytes":target.len(),"analytic":analytic,"csv":format=="csv"},"output":{"fields":4}}),
        );
        params
    }

    /// Match the current satellite, epoch and exact analysis period. Rebuild
    /// the report with the same timing gate as the engine before using a row.
    pub fn checked(data: &Value, params: &Value, id: u32, [epoch, start, stop]: [Epoch; 3]) -> Option<Self> {
        let result = (|| {
            let target = params.get("target")?.as_str()?;
            let format = params.get("format")?.as_str()?;
            let analytic = params["sunSource"] == "analyticPreview";
            if id == 0
                || target.is_empty()
                || target.len() > 1024
                || !matches!(format, "csv" | "txt")
                || params != &Self::request(target, analytic, format)
                || data["kind"] != "lighting"
                || data["target"] != target
                || data["format"] != format
                || data.get("path").is_some()
                || start >= stop
            {
                return None;
            }
            let mut context = data.get("stateContext")?.clone();
            let digest = context.get_mut("lighting")?.as_object_mut()?.remove("contextSha256")?.as_str()?.to_owned();
            let src = context["sources"].as_array()?;
            let m = &context["lighting"];
            if src.len() != 1
                || src.first()?["objectId"] != id
                || src.first()?["ownerNaifId"] != 399
                || context["startTai"] != json!(start)
                || context["stopTai"] != json!(stop)
                || context["originNaifId"] != 399
                || context["frame"] != "icrf"
                || context["timeScale"] != "TAI"
                || m["scenarioEpochTai"] != json!(epoch)
                || m["model"] != model::LIGHTING_ID
                || m["sunSource"] != params["sunSource"]
                || m["software"] != env!("CARGO_PKG_VERSION")
                || m["geometryPackageSha256"] != stkcraft_modules::releases::GEOMETRY_SHA256
                || m["shape"] != "sphere"
                || m["occultingBody"] != "earth"
                || m["atmosphere"] != false
                || m["lightTime"] != false
                || m["completeness"] != "unverified"
                || m["timing"]["scope"] != "conditionalOnDetectedCrossing"
                || if analytic {
                    m.get("spkSha256").is_some() || m.get("lskSha256").is_some()
                } else {
                    m["spkSha256"] != model::SPK_SHA256 || m["lskSha256"] != model::LSK_SHA256
                }
            {
                return None;
            }
            let rows = data["intervals"].as_array()?;
            if rows.len() != usize::try_from(data["count"].as_u64()?).ok()? || context_digest(&context, rows, &data["sections"])? != digest {
                return None;
            }
            let tolerance_ns = m["toleranceNs"].as_str()?.parse::<i128>().ok()?;
            let discovery_step_ns = m["discoveryStepNs"].as_str()?.parse::<i128>().ok()?;
            if tolerance_ns <= 0 || !(1..=60_000_000_000).contains(&discovery_step_ns) {
                return None;
            }
            let mut answer = Solution {
                intervals: Vec::with_capacity(rows.len()),
                tolerance_ns,
                discovery_step_ns,
                evaluations: m["evaluations"].as_u64()?,
                refinements: m["refinements"].as_u64()?,
            };
            let instant = |v: &Value| epoch.checked_add(TimeSpan::from_nanoseconds(v.as_str()?.parse().ok()?)).ok();
            let edge = |offset: &Value, b: &Value| {
                let lower = instant(&b["lowerOffsetNs"])?;
                let upper = instant(&b["upperOffsetNs"])?;
                let estimate = instant(offset)?;
                let ticks = [lower, estimate, upper].map(Epoch::tai_nanoseconds);
                let (width_ns, radius) = bracket_bounds_ns(lower.tai_nanoseconds(), estimate.tai_nanoseconds(), upper.tai_nanoseconds())?;
                Some((BoundaryTiming { lower, estimate, upper, width_ns, radius_ns: (width_ns > 0).then_some(radius) }, ticks))
            };
            let mut clips = Vec::with_capacity(rows.len());
            for row in rows {
                let state = match row["state"].as_str()? {
                    "sunlight" => Lighting::Sunlight,
                    "penumbra" => Lighting::Penumbra,
                    "umbra" => Lighting::Umbra,
                    _ => return None,
                };
                let (a, at) = edge(&row["startOffsetNs"], &row["startBoundary"])?;
                let (b, bt) = edge(&row["stopOffsetNs"], &row["stopBoundary"])?;
                let [minimum_ns, estimate_ns, maximum_ns] = window_duration_ns(at, bt)?;
                answer.intervals.push(Interval { state, timing: WindowTiming { start: a, stop: b, minimum_ns, estimate_ns, maximum_ns } });
            }
            if answer.intervals.first()?.timing.start.estimate != start || answer.intervals.last()?.timing.stop.estimate != stop {
                return None;
            }
            let rebuilt = table(epoch, &answer).ok()?;
            if &rebuilt.intervals != rows
                || rebuilt.sections != data["sections"]
                || json!(rebuilt.report.rows) != data["rows"]
                || json!(rebuilt.report.columns) != data["columns"]
            {
                return None;
            }
            for (item, row) in answer.intervals.iter().zip(&rebuilt.report.rows) {
                let info = format!("{} → {} · {} s", row.get(1)?, row.get(2)?, row.get(3)?);
                let left = item.timing.start.upper.duration_since(epoch).ok()?.as_nanoseconds();
                let right = item.timing.stop.lower.duration_since(epoch).ok()?.as_nanoseconds();
                let observed_center_ns = left.checked_add(right.checked_sub(left)? / 2)?;
                clips.push(Clip {
                    state: item.state,
                    observed_center_ns,
                    start_ns: item.timing.start.estimate.duration_since(epoch).ok()?.as_nanoseconds(),
                    stop_ns: item.timing.stop.estimate.duration_since(epoch).ok()?.as_nanoseconds(),
                    info,
                });
            }
            Some(Self { target: target.into(), object_id: id, analytic, digest, clips })
        })();
        function_result(
            "report::lighting::Playback::checked",
            || json!({"input":{"object_id":id,"epoch_tai":epoch.parts().ok(),"start_tai":start.parts().ok(),"stop_tai":stop.parts().ok()},"output":result.as_ref().map(|p|json!({"analytic":p.analytic,"context":p.digest,"clips":p.clips.len()})),"error":result.is_none()}),
        );
        result
    }

    /// Half-open estimates on the same TAI clock as the 3D view.
    pub fn active(&self, minutes: f64) -> Option<usize> {
        let result = TimeSpan::from_seconds_f64(minutes * 60.).ok().and_then(|span| {
            let t = span.as_nanoseconds();
            let i = self.clips.partition_point(|c| c.stop_ns <= t);
            self.clips.get(i).filter(|c| c.start_ns <= t).map(|_| i)
        });
        function_result(
            "report::lighting::Playback::active",
            || json!({"input":{"context":self.digest,"tai_min":minutes},"output":{"index":result},"error":!minutes.is_finite()}),
        );
        result
    }
}
