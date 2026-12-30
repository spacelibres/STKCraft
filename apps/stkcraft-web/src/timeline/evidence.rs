//! Validate the server's committed timing evidence before either display or export.
//! Never synthesize a replacement response or run a local access solver.
use super::{Derived, Kind, Span, Track, common};
use serde_json::{Value, json};
use stkcraft_compute_api::timeline::{COINCIDENCE_ALGORITHM, INTERVAL_ALGORITHM, evidence::checked_access_events, report_digest};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_time::{Epoch, EpochParts, TimeSpan};
use stkcraft_trace::function_result;

/// Each source is consumed once. Identical endpoints can have different masks,
/// and the canonical source set has no positional relation to the saved lanes.
pub(super) fn check_track(row: &Value, track: &mut Track, epoch: Epoch, range: (f64, f64), step: f64, tolerance: f64) -> Option<u128> {
    let ctx = row.get("stateContext");
    let result = (|| {
        let ctx = ctx?;
        let digest = ctx.pointer("/access/contextSha256")?.as_str()?;
        let events = checked_access_events(ctx, epoch, range, digest)?;
        if events.len() != track.windows.len()
            || ctx.pointer("/access/stepSeconds")?.as_f64()? != step
            || ctx.pointer("/access/toleranceSeconds")?.as_f64()? != tolerance
        {
            return None;
        }
        let mut previous = range.0;
        let mut total = 0;
        let mut last_tick = TimeSpan::from_seconds_f64(previous * 60.).ok()?.as_nanoseconds();
        for (index, (span, event)) in track.windows.iter_mut().zip(&events).enumerate() {
            let (a, b) = (span.start_minutes, span.end_minutes);
            if !(previous <= a && a < b && b <= range.1) {
                return None;
            }
            if event.start.estimate_minutes != a || event.stop.estimate_minutes != b {
                return None;
            }
            let first = TimeSpan::from_seconds_f64(a * 60.).ok()?.as_nanoseconds();
            let last = TimeSpan::from_seconds_f64(b * 60.).ok()?.as_nanoseconds();
            let (width, sum) = accumulate_interval_ns(total, first, last)?;
            if (a > previous && first <= last_tick) || event.estimate_ns != width {
                return None;
            }
            span.index = index;
            span.ticks = (first, last);
            span.duration_ns = width;
            total = sum;
            previous = b;
            last_tick = last;
        }
        if previous < range.1 && last_tick >= TimeSpan::from_seconds_f64(range.1 * 60.).ok()?.as_nanoseconds() {
            return None;
        }
        track.events = events;
        track.context_sha256 = digest.to_owned();
        Some(total)
    })();
    function_result("web::timeline::evidence::check_track", || {
        json!({
            "input":{"time_scale":"TAI","range_minutes":range,"step_s":step,"tolerance_s":tolerance,"windows":track.windows.len()},
            "output":{"bound_windows":result.map(|_|track.windows.len()),"total_ns":result.map(|v|v.to_string())},"error":result.is_none()
        })
    });
    result
}

/// Check each reported interval on the same grid as the backend. A group
/// already represents merged intervals, so touching rows cannot remain.
fn group(value: &Value, range: (f64, f64), limit: usize, kind: Kind) -> Option<Derived> {
    let windows = value.get("windows").and_then(Value::as_array);
    let result = (|| {
        let rows = windows?;
        if rows.len() > limit || value.get("count")?.as_u64()? != rows.len() as u64 {
            return None;
        }
        let mut total = 0;
        let mut windows = Vec::with_capacity(rows.len());
        let mut longest = None;
        let mut largest = 0;
        let mut previous = None;
        for (i, row) in rows.iter().enumerate() {
            let a = row.get("startMinutes")?.as_f64()?;
            let b = row.get("endMinutes")?.as_f64()?;
            let first = TimeSpan::from_seconds_f64(a * 60.).ok()?.as_nanoseconds();
            let last = TimeSpan::from_seconds_f64(b * 60.).ok()?.as_nanoseconds();
            let (width, sum) = accumulate_interval_ns(total, first, last)?;
            if !(range.0 <= a && a < b && b <= range.1)
                || previous.is_some_and(|t| first <= t)
                || row.get("number")?.as_u64()? != i as u64 + 1
                || row.get("startOffsetNs")?.as_str()? != first.to_string()
                || row.get("endOffsetNs")?.as_str()? != last.to_string()
                || row.get("durationNs")?.as_str()? != width.to_string()
                || row.get("durationSeconds")?.as_f64()? != width as f64 / 1e9
            {
                return None;
            }
            windows.push(Span { start_minutes: a, end_minutes: b, duration_ns: width, index: i, ticks: (first, last) });
            previous = Some(last);
            total = sum;
            if width > largest {
                largest = width;
                longest = Some(i + 1);
            }
        }
        (value.get("totalNs")?.as_str()? == total.to_string()
            && value.get("totalSeconds")?.as_f64()? == total as f64 / 1e9
            && value.get("longestNumber")? == &json!(longest))
            .then_some(Derived { kind, windows, total_ns: total })
    })();
    function_result("web::timeline::evidence::group", || {
        json!({
            "input":{"time_scale":"TAI","range_minutes":range,"limit":limit,"kind":format!("{kind:?}"),"windows":windows.map(Vec::len)},
            "output":{"bound_windows":result.as_ref().map(|v|v.windows.len()),"total_ns":result.as_ref().map(|v|v.total_ns.to_string())},"error":result.is_none()
        })
    });
    result
}

pub(super) type Source<'a> = (u32, u32, &'a str, u128);

pub(super) fn check_report(
    report: &Value,
    view: &Value,
    epoch: EpochParts,
    range: (f64, f64),
    sources: &mut [Source<'_>],
    count: usize,
    minimum: Option<u64>,
) -> Option<Vec<Derived>> {
    let result = (|| {
        let timing = report.get("timing")?;
        let formula = timing.get("formula")?;
        let entry = stkcraft_mathlib::evidence::records().ok()?.into_iter().find(|r| r.formula_id == "access.interval.accumulate")?;
        if report.get("algorithm")? != INTERVAL_ALGORITHM
            || report.get("accuracy")? != "unverified"
            || timing.get("unit")? != "ns"
            || timing.get("encoding")? != "decimalString"
            || timing.get("offsetOrigin")? != "epochTai"
            || timing.get("algorithmStatus")? != "unproved"
            || formula != &json!({"id":entry.formula_id,"inputsSha256":entry.inputs_sha256})
        {
            return None;
        }
        sources.sort_unstable();
        let identity = serde_json::to_vec(&(epoch, range, &sources, formula)).ok()?;
        let hash = report_digest(&identity, false)?;
        if report.get("sourceSetSha256")?.as_str()? != hash {
            return None;
        }
        let first = TimeSpan::from_seconds_f64(range.0 * 60.).ok()?.as_nanoseconds();
        let last = TimeSpan::from_seconds_f64(range.1 * 60.).ok()?.as_nanoseconds();
        let (span, _) = accumulate_interval_ns(0, first, last)?;
        let any = group(report.get("any")?, range, count, Kind::Any)?;
        let gaps = group(report.get("gaps")?, range, count.checked_add(1)?, Kind::Gaps)?;
        let all = group(report.get("all")?, range, count, Kind::All)?;
        if report.get("spanNs")?.as_str()? != span.to_string()
            || any.total_ns.checked_add(gaps.total_ns)? != span
            || sources.iter().any(|(_, _, _, ns)| *ns > any.total_ns || *ns < all.total_ns)
        {
            return None;
        }
        // Adjacent rows of the two lists must describe a single partition
        // without holes or overlaps. Equal totals alone cannot detect shifts.
        let mut covered = any.windows.iter();
        let mut empty = gaps.windows.iter();
        let mut cursor = range.0;
        let mut visible = covered.as_slice().first().map(|row| row.start_minutes) == Some(cursor);
        for _ in 0..covered.len() + empty.len() {
            let row = if visible { covered.next()? } else { empty.next()? };
            if row.start_minutes != cursor {
                return None;
            }
            cursor = row.end_minutes;
            visible = !visible;
        }
        if cursor != range.1 {
            return None;
        }
        let bounds = all.total_ns..=any.total_ns;
        let mut series = vec![any, all];
        if let Some(k) = minimum {
            let co = report.get("coincidence")?;
            let (id, n) = common(view)?;
            let role = if sources.iter().all(|s| u64::from(s.0) == id) { "from" } else { "to" };
            let mut members: Vec<_> = sources.iter().map(|s| if role == "from" { s.1 } else { s.0 }).collect();
            members.sort_unstable();
            members.dedup();
            let identity = serde_json::to_vec(&(&hash, id, role, k, &members)).ok()?;
            let simultaneous = group(co, range, count, Kind::Coincidence { minimum: k, members: n })?;
            if k < 2
                || k > n as u64
                || members.len() != n
                || !bounds.contains(&simultaneous.total_ns)
                || co.get("algorithm")? != COINCIDENCE_ALGORITHM
                || co.get("anchorId")?.as_u64()? != id
                || co.get("anchorRole")? != role
                || co.get("minimumObjects")?.as_u64()? != k
                || co.get("memberIds")? != &json!(members)
                || co.get("contextSha256")?.as_str()? != report_digest(&identity, true)?
            {
                return None;
            }
            series.push(simultaneous);
        } else if report.get("coincidence").is_some_and(|c| !c.is_null()) {
            return None;
        }
        series.push(gaps);
        Some(series)
    })();
    function_result("web::timeline::evidence::check_report", || {
        json!({
            "input":{"time_scale":"TAI","epoch":epoch,"range_minutes":range,"sources":sources.len(),"windows":count,"minimum":minimum},
            "output":{"accepted":result.is_some(),"series":result.as_ref().map(Vec::len)},"error":result.is_none()
        })
    });
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the P2at European ISS four-track archive"]
    fn a_consistent_digest_alone_does_not_validate_event_bounds() {
        use stkcraft_compute_api::timeline::access_digest;
        let file = std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2AT_DIR").unwrap()).join("tracks.json");
        let bytes = std::fs::read(file).unwrap();
        use sha2::{Digest, Sha256};
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "f1ce68a79e7212fbf5394ec1daa3f25f627a90cae41070bad1972784fb5c7f8f");
        let (original, _) = crate::tests::replay::solve(&bytes);
        let epoch = Epoch::from_parts(serde_json::from_value(original["intervalReport"]["epochTai"].clone()).unwrap()).unwrap();
        let source = &original["tracks"][0];
        let check = |v: &Value| check_track(v, &mut serde_json::from_value(v.clone()).unwrap(), epoch, (0., 1440.), 60., 0.001);
        assert!(check(source).is_some());
        for (path, bad) in [
            ("/events/0/start/tai/radiusNs", json!("0")),
            ("/events/0/start/tai/widthNs", json!("0")),
            ("/events/0/start/tai/lower/nanoseconds", json!(0)),
            ("/events/0/stop/tai/upper/nanoseconds", json!(0)),
            ("/events/0/start/widthSeconds", json!(0.)),
            ("/events/0/start/cause", json!("analysisStart")),
            ("/events/0/start/failedConditions", json!([])),
            ("/events/0/start/constraintIndices", json!([1])),
            ("/events/0/duration/minNs", json!("0")),
            ("/events/0/duration/maxNs", json!("0")),
            ("/timing/algorithmStatus", json!("proved")),
            ("/timing/maxRadiusNs", Value::Null),
            ("/timing/crossings", json!(0)),
            ("/timing/clips", json!(1)),
            ("/timing/formulas/0/inputsSha256", Value::Null),
            ("/timing/scope", Value::Null),
            ("/search/completeness", json!("verified")),
        ] {
            let mut row = source.clone();
            let ctx = &mut row["stateContext"];
            *ctx["access"].pointer_mut(path).unwrap() = bad;
            ctx["access"]["contextSha256"] = json!(access_digest(ctx).unwrap());
            assert!(check(&row).is_none(), "accepted inconsistent {path} with a recomputed digest");
        }
    }

    #[test]
    fn first_iss_europe_union_row_requires_exact_tick_accounting() {
        // P2at tracks.json, intervalReport.any.windows[0]. Isolate the
        // published row here so CI can exercise the reader without the OEM.
        let mut input = json!({"count":1,"longestNumber":1,"totalNs":"598721008301","totalSeconds":598.721008301,"windows":[{
            "number":1,"startMinutes":815.7046127319336,"endMinutes":825.6832962036133,
            "durationNs":"598721008301","startOffsetNs":"48942276763916","endOffsetNs":"49540997772217","durationSeconds":598.721008301
        }]});
        let range = (0., 1440.);
        assert_eq!(group(&input, range, 1, Kind::Any).map(|g| g.total_ns), Some(598_721_008_301));
        assert_eq!(group(&input, range, 0, Kind::Any).map(|g| g.total_ns), None);
        input["totalNs"] = json!("598721008302");
        assert_eq!(group(&input, range, 1, Kind::Any).map(|g| g.total_ns), None);
        input["totalNs"] = json!("598721008301");
        input["windows"][0]["startOffsetNs"] = json!(48942276763916_u64);
        assert_eq!(group(&input, range, 1, Kind::Any).map(|g| g.total_ns), None);
    }
}
