//! Replay the integer durations in one externally pinned compact timeline.
//! This checks evidence for the supplied solves. It neither authenticates the
//! archive nor establishes the original scene, filters or event completeness.
pub use super::transitions::filter::DurationFilter;
pub use super::transitions::ordinal::{IntervalEnd, IntervalLimit, OrdinalSelection};
use super::{
    COINCIDENCE_ALGORITHM, INTERVAL_ALGORITHM,
    evidence::{WindowEvidence, checked_access_events},
    groups::GapRule,
    report_digest,
    transitions::{
        Input, Lane, Schedule, Source, TRACKS, Transitions, WINDOWS,
        difference::SourcePair,
        offset::{TimeOffset, source_queries},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_time::{Epoch, EpochParts, TimeSpan};
use stkcraft_trace::function_result;

/// Parse a TAI duration in seconds exactly. A blank field means no limit.
// A 39 digit ns limit needs at most 40 characters with a decimal point.
// Keep an overflow character so a pasted value cannot be truncated to a valid one.
pub fn parse_duration_seconds(text: &str) -> Result<Option<u128>, &'static str> {
    let result = (|| {
        if text.is_empty() {
            return Ok(None);
        }
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        if text.len() > 40
            || whole.is_empty()
            || text.ends_with('.')
            || fraction.len() > 9
            || !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit())
        {
            return Err("expected decimal seconds with up to nine fractional digits");
        }
        format!("{whole}{fraction:0<9}").parse().map(Some).map_err(|_| "duration exceeds u128 nanoseconds")
    })();
    function_result("compute_api::durations::parse_duration_seconds", || {
        json!({
            "input":{"bytes":text.len(),"time_scale":"TAI","unit":"s"},
            "output":{"ns":result.ok().flatten().map(|n:u128|n.to_string())},"error":result.is_err()
        })
    });
    result
}

impl DurationFilter {
    /// Exact, editable seconds for the native and browser controls.
    pub fn seconds_text(self) -> [String; 2] {
        let fields = [self.minimum, self.maximum].map(|limit| {
            limit.map_or_else(String::new, |ns| {
                format!("{}.{:09}", ns / 1_000_000_000, ns % 1_000_000_000).trim_end_matches('0').trim_end_matches('.').to_owned()
            })
        });
        function_result("compute_api::DurationFilter::seconds_text", || {
            json!({"input":{"time_scale":"TAI","bounds_ns":([self.minimum,self.maximum]).map(|v|v.map(|n|n.to_string()))},
                   "output":{"seconds":fields}})
        });
        fields
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start_ns: i128,
    pub stop_ns: i128,
    pub width_ns: u128,
}

#[derive(Debug)]
pub struct Series {
    pub label: &'static str,
    pub spans: Vec<Span>,
    pub total_ns: u128,
}

/// Source series follow the canonical report.sources order. Derived series
/// follow in the order any, all, gaps, then coincidence when requested.
#[derive(Debug)]
pub struct DurationAudit {
    pub result_sha256: String,
    pub source_set_sha256: String,
    pub formula_inputs_sha256: String,
    pub domain: Span,
    pub series: Vec<Series>,
}

fn track(
    row: &Value,
    spec: &Value,
    report: &Value,
    epoch: Epoch,
    range: (f64, f64),
    remaining: usize,
) -> Option<(Source, Vec<WindowEvidence>, Series)> {
    let result = (|| {
        let ctx = row.get("stateContext")?;
        let digest = ctx.pointer("/access/contextSha256")?.as_str()?;
        let from_id = u32::try_from(spec.get("fromId")?.as_u64()?).ok()?;
        let to_id = u32::try_from(spec.get("toId")?.as_u64()?).ok()?;
        let windows = row.get("windows")?.as_array()?;
        if windows.len() > remaining
            || row.get("count")?.as_u64()? != windows.len() as u64
            || ctx.pointer("/sources/0/objectId")?.as_u64()? != u64::from(from_id)
            || ctx.pointer("/sources/1/objectId")?.as_u64()? != u64::from(to_id)
            || row.get("startMinutes")?.as_f64()? != range.0
            || row.get("stopMinutes")?.as_f64()? != range.1
            || row.get("eopSource")? != report.get("eopSource")?
        {
            return None;
        }
        for key in ["stepSeconds", "toleranceSeconds"] {
            let seconds = report.get(key)?.as_f64()?;
            if seconds <= 0. || row.get(key)?.as_f64()? != seconds || ctx.get("access")?.get(key)?.as_f64()? != seconds {
                return None;
            }
        }
        let events = checked_access_events(ctx, epoch, range, digest)?;
        if events.len() != windows.len() {
            return None;
        }
        let mut spans = Vec::with_capacity(events.len());
        let mut total_ns = 0;
        for (window, event) in windows.iter().zip(&events) {
            let start_ns = event.start.tai.get(1)?.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds())?;
            let stop_ns = event.stop.tai.get(1)?.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds())?;
            let (width_ns, sum) = accumulate_interval_ns(total_ns, start_ns, stop_ns)?;
            if width_ns != event.estimate_ns
                || window.get("startMinutes")?.as_f64()? != event.start.estimate_minutes
                || window.get("endMinutes")?.as_f64()? != event.stop.estimate_minutes
            {
                return None;
            }
            total_ns = sum;
            spans.push(Span { start_ns, stop_ns, width_ns });
        }
        Some((Source { from_id, to_id, context_sha256: digest.to_owned() }, events, Series { label: "source", spans, total_ns }))
    })();
    function_result("compute_api::durations::track", || {
        json!({
            "input":{"time_scale":"TAI","epoch":epoch.parts().ok(),"range_min":range,"remaining":remaining},
            "output":result.as_ref().map(|(s,_,v)|json!({"source_sha256":s.context_sha256,"rows":v.spans.len(),"total_ns":v.total_ns.to_string()})),
            "error":result.is_none()
        })
    });
    result
}

fn query(lane: &Value, inputs: &[Input<'_>], hash: &str) -> Option<(u32, usize)> {
    let result = (|| {
        let anchor = u32::try_from(lane.get("anchorId")?.as_u64()?).ok()?;
        let minimum = usize::try_from(lane.get("minimumObjects")?.as_u64()?).ok()?;
        let role = if inputs.iter().all(|t| t.source.from_id == anchor) {
            "from"
        } else if inputs.iter().all(|t| t.source.to_id == anchor) {
            "to"
        } else {
            return None;
        };
        let mut ids: Vec<_> = inputs.iter().map(|t| if role == "from" { t.source.to_id } else { t.source.from_id }).collect();
        ids.sort_unstable();
        ids.dedup();
        let identity = serde_json::to_vec(&(hash, anchor, role, minimum, &ids)).ok()?;
        (lane.get("algorithm")? == COINCIDENCE_ALGORITHM
            && lane.get("anchorRole")? == role
            && (1..=ids.len()).contains(&minimum)
            && lane.get("memberIds")? == &json!(ids)
            && lane.get("contextSha256")?.as_str()? == report_digest(&identity, true)?)
        .then_some((anchor, minimum))
    })();
    function_result("compute_api::durations::query", || {
        json!({
            "input":{"source_set_sha256":hash,"tracks":inputs.len()},"output":{"anchor_and_minimum":result},"error":result.is_none()
        })
    });
    result
}

fn derived(report: &Value, transitions: &Transitions, lane: Lane, label: &'static str, limit: usize) -> Option<Series> {
    let result = (|| {
        let group = report.get(label)?;
        let rows = group.get("windows")?.as_array()?;
        if rows.len() > limit || group.get("count")?.as_u64()? != rows.len() as u64 {
            return None;
        }
        let mut windows = Vec::with_capacity(rows.len());
        let mut spans = Vec::with_capacity(rows.len());
        let mut total_ns = 0;
        let mut largest = 0;
        let mut longest = None;
        let mut previous = None;
        for (index, row) in rows.iter().enumerate() {
            let a = row.get("startMinutes")?.as_f64()?;
            let b = row.get("endMinutes")?.as_f64()?;
            let start_ns = TimeSpan::from_seconds_f64(a * 60.).ok()?.as_nanoseconds();
            let stop_ns = TimeSpan::from_seconds_f64(b * 60.).ok()?.as_nanoseconds();
            let (width_ns, sum) = accumulate_interval_ns(total_ns, start_ns, stop_ns)?;
            if previous.is_some_and(|end| start_ns <= end)
                || row.get("number")?.as_u64()? != index as u64 + 1
                || row.get("startOffsetNs")?.as_str()? != start_ns.to_string()
                || row.get("endOffsetNs")?.as_str()? != stop_ns.to_string()
                || row.get("durationNs")?.as_str()? != width_ns.to_string()
                || row.get("durationSeconds")?.as_f64()? != width_ns as f64 / 1e9
            {
                return None;
            }
            if width_ns > largest {
                largest = width_ns;
                longest = Some(index + 1);
            }
            previous = Some(stop_ns);
            total_ns = sum;
            spans.push(Span { start_ns, stop_ns, width_ns });
            windows.push((a, b));
        }
        (transitions.matches(lane, windows)
            && group.get("totalNs")?.as_str()? == total_ns.to_string()
            && group.get("totalSeconds")?.as_f64()? == total_ns as f64 / 1e9
            && group.get("longestNumber")? == &json!(longest))
            .then_some(Series { label, spans, total_ns })
    })();
    function_result("compute_api::durations::derived", || {
        json!({
            "input":{"lane":label,"time_scale":"TAI","max_rows":limit},
            "output":result.as_ref().map(|s|json!({"rows":s.spans.len(),"total_ns":s.total_ns.to_string()})),"error":result.is_none()
        })
    });
    result
}

/// Check compact timeline.compute bytes including transitions against a SHA-256
/// obtained independently by the caller. Reject reformatting, missing contexts,
/// unknown proof inputs and substituted times even if their totals agree.
/// A successful replay is a Rust check only. Formal instance proofs run offline.
pub fn checked_durations(bytes: &[u8], expected_sha256: &str) -> Option<DurationAudit> {
    let result = replay(bytes, expected_sha256, None, None, None).map(|r| r.audit);
    function_result("compute_api::durations::checked_durations", || {
        json!({"input":{"bytes":bytes.len(),"time_scale":"TAI","model":INTERVAL_ALGORITHM},
            "output":result.as_ref().map(|a|json!({"result_sha256":a.result_sha256,"source_set_sha256":a.source_set_sha256,
                "span_ns":a.domain.width_ns.to_string(),"series":a.series.len(),"partition_checked":true})),"error":result.is_none()})
    });
    result
}

/// Select from a pinned, unfiltered timeline or verify a selected response
/// against independently supplied bounds. The full partition is checked first.
/// Requires includeTransitions just like checked_durations.
pub fn selected_durations(bytes: &[u8], expected_sha256: &str, filter: DurationFilter) -> Option<Value> {
    let result = replay(bytes, expected_sha256, Some(filter), None, None).and_then(|r| r.selected);
    function_result("compute_api::durations::selected_durations", || {
        json!({
            "input":{"bytes":bytes.len(),"unit":"ns","time_scale":"TAI","minimum_ns":filter.minimum.map(|n|n.to_string()),"maximum_ns":filter.maximum.map(|n|n.to_string())},
            "output":result.as_ref().and_then(|s|s.get("contextSha256")),"error":result.is_none()
        })
    });
    result
}

/// Replay a first/last query on pinned compact bytes with transitions.
/// When an index is already present, the caller must supply its exact
/// count, direction and optional duration bounds. A duration-only archive
/// may be cut further if its bounds agree with the request.
pub fn selected_intervals(bytes: &[u8], expected_sha256: &str, limit: IntervalLimit, duration: Option<DurationFilter>) -> Option<Value> {
    let result = replay(bytes, expected_sha256, duration, Some(limit), None).and_then(|r| r.selected);
    function_result("compute_api::durations::selected_intervals", || {
        json!({
            "input":{"bytes":bytes.len(),"time_scale":"TAI","limit":format!("{limit:?}"),
                "minimum_ns":duration.and_then(|f|f.minimum).map(|n|n.to_string()),"maximum_ns":duration.and_then(|f|f.maximum).map(|n|n.to_string())},
            "output":result.as_ref().and_then(|s|s.get("contextSha256")),"error":result.is_none()
        })
    });
    result
}

/// Verify a grouped timeline reply against the original command arguments
/// and an independently trusted source set. Retain the exact compact response
/// and its SHA-256 separately. This requires includeTransitions and a declared
/// group index. A missing index is never synthesized to satisfy a request.
pub fn checked_grouping(bytes: &[u8], expected_sha256: &str, params: &Value, expected_source_set: &str) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Group(params, expected_source_set))).and_then(|r| r.selected);
    function_result("compute_api::durations::checked_grouping", || {
        json!({
            "input":{"bytes":bytes.len(),"time_scale":"TAI","unit":"ns","at_least":params.get("keepGapsAtLeastNs").is_some(),
                "at_most":params.get("keepGapsAtMostNs").is_some(),"source_set_sha256":(expected_source_set.len()==64).then_some(expected_source_set).filter(|s|s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()))},
            "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()
        })
    });
    result
}

/// Project two complete sources from a pinned timeline, without a new solve.
/// If a difference was exported, its ordered operands must also match.
pub fn selected_difference(bytes: &[u8], expected_sha256: &str, pair: &SourcePair) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Project(pair))).and_then(|r| r.selected);
    function_result("compute_api::durations::selected_difference", || {
        json!({
        "input":{"bytes":bytes.len(),"time_scale":"TAI","unit":"ns","pair":format!("{pair:?}")},
        "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
    });
    result
}

/// Verify a declared pair result. Supply the independently retained compact
/// digest and original command arguments including expectedSourceSetSha256.
pub fn checked_difference(bytes: &[u8], expected_sha256: &str, params: &Value) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Difference(params))).and_then(|r| r.selected);
    function_result("compute_api::durations::checked_difference", || {
        json!({
        "input":{"bytes":bytes.len(),"time_scale":"TAI","unit":"ns","left":params.get("leftSource").and_then(Value::as_u64),"right":params.get("rightSource").and_then(Value::as_u64)},
        "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
    });
    result
}

/// Compute a scheduling projection from exact, pinned source evidence.
/// An existing index must agree with the requested source and displacement.
pub fn selected_time_offset(bytes: &[u8], expected_sha256: &str, query: &TimeOffset) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Shift(query))).and_then(|r| r.selected);
    function_result("compute_api::durations::selected_time_offset", || {
        json!({
        "input":{"bytes":bytes.len(),"query":format!("{query:?}"),"time_scale":"TAI","unit":"ns"},
        "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
    });
    result
}

/// Validate a declared schedule against the original command and exact
/// result bytes. A missing schedule never satisfies a submitted request.
pub fn checked_time_offset(bytes: &[u8], expected_sha256: &str, params: &Value) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Schedule(params))).and_then(|r| r.selected);
    function_result("compute_api::durations::checked_time_offset", || {
        json!({
        "input":{"bytes":bytes.len(),"source":params.get("offsetSource").and_then(Value::as_u64),"time_scale":"TAI","unit":"ns","has_offset":params.get("timeOffsetNs").is_some()},
        "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
    });
    result
}

/// Typed equivalent of checked_time_offset. The caller supplies both the
/// external byte pin and the original request, including any other filters.
pub fn checked_schedule(bytes: &[u8], expected_sha256: &str, params: &Value) -> Option<Schedule> {
    let result =
        replay(bytes, expected_sha256, None, None, Some(Intent::Schedule(params))).and_then(|r| r.changes.bind_schedule(r.selected.as_ref()?));
    function_result("compute_api::durations::checked_schedule", || {
        json!({
            "input":{"bytes":bytes.len(),"source":params.get("offsetSource").and_then(Value::as_u64),"time_scale":"TAI"},
            "output":result.as_ref().map(|s|json!({"sha256":s.digest,"offset_ns":s.offset.to_string(),"rows":s.rows.len()})),
            "error":result.is_none()
        })
    });
    result
}

/// Project a typed schedule on a checked parent. A schedule already declared
/// in the bytes must match the query, as with selected_time_offset.
pub fn selected_schedule(bytes: &[u8], expected_sha256: &str, query: &TimeOffset) -> Option<Schedule> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Shift(query))).and_then(|r| r.changes.bind_schedule(r.selected.as_ref()?));
    function_result("compute_api::durations::selected_schedule", || {
        json!({
            "input":{"bytes":bytes.len(),"time_scale":"TAI"},
            "output":result.as_ref().map(|s|json!({"sha256":s.digest,"source":s.source,"offset_ns":s.offset.to_string(),"rows":s.rows.len()})),
            "error":result.is_none()
        })
    });
    result
}

/// Check all complete-list summaries against the exact reply bytes and the
/// original request, including other declared projections. Missing evidence
/// never satisfies an explicit request for an interval index.
pub fn checked_interval_extrema(bytes: &[u8], expected_sha256: &str, params: &Value) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::Extrema(params))).and_then(|r| r.selected);
    function_result("compute_api::durations::checked_interval_extrema", || {
        json!({
        "input":{"bytes":bytes.len(),"requested":params.get("includeIntervalExtrema").and_then(Value::as_bool),"time_scale":"TAI","unit":"ns"},
        "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
    });
    result
}

/// Verify the positive internal gaps, neighboring row identities and every
/// other declared index against the pinned bytes and original request.
pub fn checked_gap_extrema(bytes: &[u8], expected_sha256: &str, params: &Value) -> Option<Value> {
    let result = replay(bytes, expected_sha256, None, None, Some(Intent::GapExtrema(params))).and_then(|r| r.selected);
    function_result("compute_api::durations::checked_gap_extrema", || {
        json!({
            "input":{"bytes":bytes.len(),"requested":params.get("includeGapExtrema").and_then(Value::as_bool),"time_scale":"TAI","unit":"ns"},
            "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()
        })
    });
    result
}

struct Replay {
    audit: DurationAudit,
    selected: Option<Value>,
    changes: Transitions,
}

#[derive(Clone, Copy)]
enum Intent<'a> {
    Group(&'a Value, &'a str),
    Difference(&'a Value),
    Project(&'a SourcePair),
    Shift(&'a TimeOffset),
    Schedule(&'a Value),
    Extrema(&'a Value),
    GapExtrema(&'a Value),
}

fn replay(
    bytes: &[u8],
    expected_sha256: &str,
    requested: Option<DurationFilter>,
    limit: Option<IntervalLimit>,
    intent: Option<Intent<'_>>,
) -> Option<Replay> {
    let result = (|| {
        if !(1..=crate::MAX_RESPONSE_BYTES).contains(&bytes.len())
            || expected_sha256.len() != 64
            || format!("{:x}", Sha256::digest(bytes)) != expected_sha256
        {
            return None;
        }
        let data: Value = serde_json::from_slice(bytes).ok()?;
        // Re-encoding also rejects duplicate JSON keys and inexact number replays.
        if crate::remote::encode(&data, bytes.len()).ok()? != bytes {
            return None;
        }
        let report = data.get("intervalReport")?;
        let tracks = data.get("tracks")?.as_array()?;
        let specs = data.pointer("/view/tracks")?.as_array()?;
        let count = tracks.len();
        let parts = EpochParts::deserialize(report.get("epochTai")?).ok()?;
        let epoch = Epoch::from_parts(parts).ok()?;
        let range = (report.get("startMinutes")?.as_f64()?, report.get("stopMinutes")?.as_f64()?);
        let start_ns = TimeSpan::from_seconds_f64(range.0 * 60.).ok()?.as_nanoseconds();
        let stop_ns = TimeSpan::from_seconds_f64(range.1 * 60.).ok()?.as_nanoseconds();
        let (width_ns, _) = accumulate_interval_ns(0, start_ns, stop_ns)?;
        let entry = stkcraft_mathlib::evidence::records().ok()?.into_iter().find(|r| r.formula_id == "access.interval.accumulate")?;
        let formula = json!({"id":entry.formula_id,"inputsSha256":entry.inputs_sha256});
        if !(1..=TRACKS).contains(&count)
            || count != specs.len()
            || report.get("sources")?.as_array()?.len() != count
            || data.get("count")?.as_u64()? != count as u64
            || report.get("trackCount")?.as_u64()? != count as u64
            || report.get("algorithm")? != INTERVAL_ALGORITHM
            || report.get("timeScale")? != "TAI"
            || report.get("accuracy")? != "unverified"
            || report.get("spanNs")?.as_str()? != width_ns.to_string()
            || report.get("timing")?
                != &json!({"unit":"ns","encoding":"decimalString","offsetOrigin":"epochTai","algorithmStatus":"unproved","formula":formula})
        {
            return None;
        }
        let mut solved = Vec::with_capacity(count);
        let mut remaining = WINDOWS;
        for (row, spec) in tracks.iter().zip(specs) {
            let item = track(row, spec, report, epoch, range, remaining)?;
            remaining = remaining.checked_sub(item.1.len())?;
            solved.push(item);
        }
        solved.sort_by(|a, b| a.0.cmp(&b.0));
        let keys: Vec<_> = solved.iter().map(|(s, _, v)| (s.from_id, s.to_id, &s.context_sha256, v.total_ns)).collect();
        for ((a, b, sha, total), wire) in keys.iter().zip(report.get("sources")?.as_array()?) {
            if wire != &json!({"fromId":a,"toId":b,"contextSha256":sha,"totalNs":total.to_string()}) {
                return None;
            }
        }
        let identity = serde_json::to_vec(&(parts, range, &keys, &formula)).ok()?;
        let hash = report_digest(&identity, false)?;
        if report.get("sourceSetSha256")?.as_str()? != hash {
            return None;
        }
        let inputs: Vec<_> = solved.iter().map(|(s, events, _)| Input { source: s.clone(), events }).collect();
        let selection = match report.get("coincidence") {
            Some(co) => Some(query(co, &inputs, &hash)?),
            None => None,
        };
        let changes = Transitions::check(epoch, range, &inputs, selection)?;
        if report.get("transitions")? != &changes.as_json() {
            return None;
        }
        let mut series: Vec<_> = solved.into_iter().map(|(_, _, v)| v).collect();
        let rows = WINDOWS.checked_sub(remaining)?;
        let any = derived(report, &changes, Lane::Any, "any", rows)?;
        let all = derived(report, &changes, Lane::All, "all", rows)?;
        let gaps = derived(report, &changes, Lane::Gaps, "gaps", rows + 1)?;
        let row = |v: &Span| (v.start_ns, v.stop_ns, v.width_ns);
        let partition = stkcraft_mathlib::partition::checked_partition(start_ns, stop_ns, any.spans.iter().map(row), gaps.spans.iter().map(row))?;
        if partition.covered_ns != any.total_ns || partition.gap_ns != gaps.total_ns {
            return None;
        }
        series.extend([any, all, gaps]);
        if selection.is_some() {
            series.push(derived(report, &changes, Lane::Coincidence, "coincidence", rows)?);
        }
        // A supplied index must exactly match the checked sweep even if the
        // caller only wants the full timing evidence. No self-signed subset.
        let by_duration = report.get("durationSelection");
        let by_ordinal = report.get("ordinalSelection");
        let declared = DurationFilter::from_params(by_duration.unwrap_or(&Value::Null)).ok()?;
        let declared_limit = IntervalLimit::from_params(by_ordinal.unwrap_or(&Value::Null)).ok()?;
        if declared.is_some() != by_duration.is_some()
            || declared_limit.is_some() != by_ordinal.is_some()
            || declared_limit.zip(limit).is_some_and(|(a, b)| a != b)
            || ((by_duration.is_some() || by_ordinal.is_some()) && (requested.is_some() || limit.is_some()) && requested != declared)
        {
            return None;
        }
        let by_gap = report.get("gapGrouping");
        let rule = GapRule::from_params(by_gap.unwrap_or(&Value::Null)).ok()?;
        if by_gap.is_some() != rule.is_some() {
            return None;
        }
        let difference = report.get("difference");
        let declared_pair = match difference {
            None => None,
            Some(v) => Some(SourcePair::new(
                usize::try_from(v.get("leftSource")?.as_u64()?).ok()?,
                usize::try_from(v.get("rightSource")?.as_u64()?).ok()?,
                v.get("sourceSetSha256")?.as_str()?,
            )?),
        };
        let schedule = report.get("fixedTimeOffset");
        let declared_shift = match schedule {
            None => None,
            Some(v) => Some(TimeOffset::new(
                usize::try_from(v.get("offsetSource")?.as_u64()?).ok()?,
                // A signed i128 needs at most 40 ASCII bytes including the sign.
                v.get("timeOffsetNs")?.as_str().filter(|raw| raw.len() <= 40)?.parse().ok()?,
                v.get("sourceSetSha256")?.as_str()?,
            )?),
        };
        let extrema = report.get("intervalExtrema");
        let gap_extrema = report.get("gapExtrema");
        let original = match intent {
            Some(Intent::Group(p, trusted)) if rule.is_some() && trusted == hash => Some(p),
            Some(Intent::Difference(p)) if declared_pair.is_some() => Some(p),
            Some(Intent::Schedule(p)) if declared_shift.is_some() => Some(p),
            Some(Intent::Extrema(p)) if extrema.is_some() => Some(p),
            Some(Intent::GapExtrema(p)) if gap_extrema.is_some() => Some(p),
            Some(Intent::Group(..) | Intent::Difference(_) | Intent::Schedule(_) | Intent::Extrema(_) | Intent::GapExtrema(_)) => return None,
            _ => None,
        };
        if let Some(params) = original {
            // The receipt hash authenticates no intent. Match the caller's
            // independent view, directed query, source set and every filter.
            let view = data.pointer("/view/name")?.as_str()?;
            let (pair, shift) = source_queries(params).ok()?;
            if pair != declared_pair
                || shift != declared_shift
                || params.get("name")?.as_str()? != view
                || !params.get("includeTransitions")?.as_bool()?
                || params.get("includeGapExtrema").map_or(Some(false), Value::as_bool)? != gap_extrema.is_some()
                || params.get("includeIntervalExtrema").map_or(Some(false), Value::as_bool)? != extrema.is_some()
                || GapRule::from_params(params).ok()? != rule
                || DurationFilter::from_params(params).ok()? != declared
                || IntervalLimit::from_params(params).ok()? != declared_limit
                || params.get("anchorId") != report.pointer("/coincidence/anchorId")
                || params.get("minimumObjects") != report.pointer("/coincidence/minimumObjects")
                || params.as_object()?.keys().any(|k| {
                    !matches!(
                        k.as_str(),
                        "name"
                            | "includeTransitions"
                            | "includeIntervalExtrema"
                            | "includeGapExtrema"
                            | "anchorId"
                            | "minimumObjects"
                            | "minimumDurationNs"
                            | "maximumDurationNs"
                            | "firstIntervals"
                            | "lastIntervals"
                            | "keepGapsAtLeastNs"
                            | "keepGapsAtMostNs"
                            | "leftSource"
                            | "rightSource"
                            | "expectedSourceSetSha256"
                            | "offsetSource"
                            | "timeOffsetNs"
                    )
                })
            {
                return None;
            }
        }
        let id = report.pointer("/coincidence/contextSha256").and_then(Value::as_str);
        let filter = declared.or(requested);
        let mut selected = None;
        if let Some(f) = filter {
            let expected = changes.duration_selection(f, &hash, id)?;
            if by_duration.is_some_and(|v| v != &expected) {
                return None;
            }
            selected = Some(expected);
        }
        if let Some(cut) = declared_limit.or(limit) {
            let expected = changes.ordinal_selection(cut, filter, &hash, id)?;
            if by_ordinal.is_some_and(|v| v != &expected) {
                return None;
            }
            if limit.is_some() {
                selected = Some(expected);
            }
        }
        if let Some(rule) = rule {
            // Always validate the archived grouping on its declared parents.
            // A local projection must not change what the archive asserted.
            let expected = changes.gap_grouping(rule, declared, declared_limit, &hash, id)?;
            if by_gap != Some(&expected) {
                return None;
            }
            if matches!(intent, Some(Intent::Group(..))) {
                selected = Some(expected);
            }
        }
        let project = if let Some(Intent::Project(pair)) = intent { Some(pair) } else { None };
        if let Some(pair) = declared_pair.as_ref().or(project) {
            let expected = changes.difference(pair, &hash)?;
            if difference.is_some_and(|v| v != &expected) || project.is_some_and(|p| p != pair) {
                return None;
            }
            if matches!(intent, Some(Intent::Project(_) | Intent::Difference(_))) {
                selected = Some(expected);
            }
        }
        let local = if let Some(Intent::Shift(query)) = intent { Some(query) } else { None };
        if let Some(shift) = declared_shift.as_ref().or(local) {
            let expected = changes.fixed_time_offset(shift, &hash)?;
            if schedule.is_some_and(|v| v != &expected) || local.is_some_and(|v| v != shift) {
                return None;
            }
            if matches!(intent, Some(Intent::Shift(_) | Intent::Schedule(_))) {
                selected = Some(expected);
            }
        }
        if let Some(index) = extrema {
            let expected = changes.interval_extrema(&hash, id)?;
            if index != &expected {
                return None;
            }
            if matches!(intent, Some(Intent::Extrema(_))) {
                selected = Some(expected);
            }
        }
        if let Some(index) = gap_extrema {
            let expected = changes.gap_extrema(&hash, id)?;
            if index != &expected {
                return None;
            }
            if matches!(intent, Some(Intent::GapExtrema(_))) {
                selected = Some(expected);
            }
        }
        Some(Replay {
            audit: DurationAudit {
                result_sha256: expected_sha256.to_owned(),
                source_set_sha256: hash,
                formula_inputs_sha256: entry.inputs_sha256,
                domain: Span { start_ns, stop_ns, width_ns },
                series,
            },
            selected,
            changes,
        })
    })();
    function_result("compute_api::durations::replay", || {
        json!({"input":{"bytes":bytes.len(),"time_scale":"TAI","model":INTERVAL_ALGORITHM,"filter_requested":requested.is_some(),"limit_requested":limit.is_some(),"gap_extrema_request":matches!(intent,Some(Intent::GapExtrema(_))),"extrema_request":matches!(intent,Some(Intent::Extrema(_))),"group_request":matches!(intent,Some(Intent::Group(..))),"offset_requested":matches!(intent,Some(Intent::Shift(_)|Intent::Schedule(_))),"difference_request":matches!(intent,Some(Intent::Difference(_)|Intent::Project(_)))},
            "output":result.as_ref().map(|r|json!({"result_sha256":r.audit.result_sha256,"source_set_sha256":r.audit.source_set_sha256,
                "selected":r.selected.is_some(),"partition_checked":true})),"error":result.is_none()})
    });
    result
}
