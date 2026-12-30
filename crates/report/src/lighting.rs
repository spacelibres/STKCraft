//! Chronological lighting intervals and three section indexes into that
//! same sequence. All duration arithmetic is on the original TAI ticks.
use crate::{MAX_REPORT_ROWS, Report, ReportError};
use serde_json::{Value, json};
use stkcraft_access::{BoundaryTiming, lighting::Solution};
use stkcraft_mathlib::formulas::access::{accumulate_interval_ns, bracket_bounds_ns, window_duration_ns};
use stkcraft_time::Epoch;
use stkcraft_trace::function_result;
mod playback;
pub use playback::{Clip, Lighting, Playback, context_digest};

#[derive(Debug)]
pub struct LightingTable {
    pub report: Report,
    pub intervals: Vec<Value>,
    pub sections: Value,
}

/// Preserve exact timestamps in the JSON and standalone CSV. UTC is
/// presentation only and may include a leap second.
pub fn table(epoch: Epoch, solution: &Solution) -> Result<LightingTable, ReportError> {
    let result = (|| {
        let rows = &solution.intervals;
        if rows.is_empty() {
            return Err(ReportError::Empty);
        }
        if rows.len() > MAX_REPORT_ROWS {
            return Err(ReportError::TooManyRows);
        }
        let invalid = || ReportError::InvalidRequest("invalid lighting time evidence");
        let mut report = Report {
            title: "Satellite lighting times".into(),
            columns: [
                "state",
                "start_utc",
                "stop_utc",
                "duration_s",
                "start_tai_offset_ns",
                "stop_tai_offset_ns",
                "minimum_duration_ns",
                "maximum_duration_ns",
                "start_radius_ns",
                "stop_radius_ns",
            ]
            .map(str::to_owned)
            .to_vec(),
            rows: Vec::with_capacity(rows.len()),
        };
        let mut intervals = Vec::with_capacity(rows.len());
        let mut groups: [(Vec<usize>, u128); 3] = Default::default();
        let mut previous = None;
        let ticks = |b: BoundaryTiming| [b.lower, b.estimate, b.upper].map(|v| v.tai_nanoseconds());
        let offset = |t: Epoch| t.duration_since(epoch).map(|v| v.as_nanoseconds()).map_err(|_| invalid());
        let boundary = |b: BoundaryTiming, clip: bool| -> Result<Value, ReportError> {
            let [lo, mid, hi] = ticks(b);
            let (width, radius) = bracket_bounds_ns(lo, mid, hi).ok_or_else(invalid)?;
            if width != b.width_ns
                || (width == 0) != clip
                || b.radius_ns != (!clip).then_some(radius)
                || width > u128::try_from(solution.tolerance_ns).map_err(|_| invalid())?
            {
                return Err(invalid());
            }
            Ok(json!({"lowerOffsetNs":offset(b.lower)?.to_string(),"upperOffsetNs":offset(b.upper)?.to_string(),
                "radiusNs":b.radius_ns.map(|n|n.to_string()),"clipped":clip}))
        };
        for (i, row) in rows.iter().enumerate() {
            let t = row.timing;
            if let Some((state, edge)) = previous
                && (edge != t.start || state == row.state || (state != Lighting::Penumbra && row.state != Lighting::Penumbra))
            {
                return Err(invalid());
            }
            previous = Some((row.state, t.stop));
            if window_duration_ns(ticks(t.start), ticks(t.stop)) != Some([t.minimum_ns, t.estimate_ns, t.maximum_ns]) {
                return Err(invalid());
            }
            let (label, group) = match row.state {
                Lighting::Sunlight => ("sunlight", 0),
                Lighting::Penumbra => ("penumbra", 1),
                Lighting::Umbra => ("umbra", 2),
            };
            let (indices, total) = groups.get_mut(group).ok_or_else(invalid)?;
            let a = offset(t.start.estimate)?;
            let b = offset(t.stop.estimate)?;
            *total = accumulate_interval_ns(*total, a, b).ok_or_else(invalid)?.1;
            indices.push(i);
            let utc = |at: Epoch| at.to_utc().map(|v| v.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()).map_err(|_| invalid());
            let start = utc(t.start.estimate)?;
            let stop = utc(t.stop.estimate)?;
            let seconds = format!("{}.{:09}", t.estimate_ns / 1_000_000_000, t.estimate_ns % 1_000_000_000);
            let radius = |edge: BoundaryTiming| edge.radius_ns.map(|n| n.to_string()).unwrap_or_default();
            intervals.push(json!({"state":row.state,"startUtc":start,"stopUtc":stop,"startTai":t.start.estimate,"stopTai":t.stop.estimate,
                "startOffsetNs":a.to_string(),"stopOffsetNs":b.to_string(),"durationNs":t.estimate_ns.to_string(),
                "minimumDurationNs":t.minimum_ns.to_string(),"maximumDurationNs":t.maximum_ns.to_string(),
                "startBoundary":boundary(t.start,i==0)?,"stopBoundary":boundary(t.stop,i+1==rows.len())?}));
            report.rows.push(vec![
                label.into(),
                start,
                stop,
                seconds,
                a.to_string(),
                b.to_string(),
                t.minimum_ns.to_string(),
                t.maximum_ns.to_string(),
                radius(t.start),
                radius(t.stop),
            ]);
        }
        let [sunlight, penumbra, umbra] = groups.map(|(indices, total)| json!({"indices":indices,"durationNs":total.to_string()}));
        Ok(LightingTable { report, intervals, sections: json!({"sunlight":sunlight,"penumbra":penumbra,"umbra":umbra}) })
    })();
    function_result("report::lighting::table", || {
        json!({"input":{"epoch_tai":epoch.parts().ok(),"intervals":solution.intervals.len(),
        "tolerance_ns":solution.tolerance_ns.to_string()},"output":{"rows":result.as_ref().ok().map(|v|v.intervals.len())},"error":result.is_err()})
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_leap_does_not_shorten_the_report_and_damaged_evidence_fails() {
        let a = Epoch::from_iso_utc("2016-12-31T23:59:60Z").unwrap();
        let b = Epoch::from_iso_utc("2017-01-01T00:00:00Z").unwrap();
        let mut answer = stkcraft_access::lighting::solve(a, b, Default::default(), |_| Ok(Lighting::Umbra)).unwrap();
        let data = table(b, &answer).unwrap();
        assert_eq!(data.report.rows[0][1], "2016-12-31T23:59:60.000000000Z");
        assert_eq!(data.report.rows[0][3], "1.000000000");
        assert_eq!(data.intervals[0]["startOffsetNs"], "-1000000000");
        assert_eq!(data.sections["penumbra"]["indices"], json!([]));
        assert_eq!(data.sections["umbra"]["durationNs"], "1000000000");
        answer.intervals[0].timing.start.radius_ns = Some(0);
        assert!(table(a, &answer).is_err());
        answer.intervals[0].timing.start.radius_ns = None;
        answer.intervals[0].timing.maximum_ns += 1;
        assert!(table(a, &answer).is_err());
        answer.intervals.clear();
        assert!(table(a, &answer).is_err());
    }
}
