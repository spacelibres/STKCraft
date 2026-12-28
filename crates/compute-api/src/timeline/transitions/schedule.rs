//! Typed view of a recomputed fixed offset. No caller-supplied JSON is
//! accepted here. Keep the solver's minutes separate from its rounded ticks.
use super::{Source, TRACKS, Transitions, WINDOWS, offset::TimeOffset};
use crate::timeline::durations::Span;
use serde_json::{Value, json};
use stkcraft_trace::function_result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleStatus {
    Inside,
    ClippedStart,
    ClippedStop,
    BeforeDomain,
    AfterDomain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScheduleEdge {
    /// One-based change in the original transition index.
    pub change: usize,
    /// TAI nanoseconds from the report epoch.
    pub offset_ns: i128,
    /// Original solver estimate, in minutes from the same epoch.
    pub minutes: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleRow {
    /// One-based window number in the complete, unfiltered source.
    pub number: usize,
    /// Start and stop before translation, including excluded rows.
    pub original: [ScheduleEdge; 2],
    /// Unclipped start and stop, TAI nanoseconds from the report epoch.
    pub shifted: [i128; 2],
    pub status: ScheduleStatus,
    /// Half-open intersection with the analysis domain, never a new solve.
    pub retained: Option<Span>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    /// One-based canonical source. Display order may differ.
    pub source: usize,
    pub identity: Source,
    pub source_set: String,
    /// Signed displacement in TAI nanoseconds.
    pub offset: i128,
    /// SHA-256 of the schedule context, distinct from the result byte pin.
    pub digest: String,
    pub rows: Vec<ScheduleRow>,
    /// Retained windows only.
    pub count: usize,
    pub total_ns: u128,
    tracks: Vec<(String, usize)>,
}

impl Schedule {
    /// Bind to a complete set of already checked (context SHA-256, window
    /// count) pairs. Reject stale and duplicate tracks even on other lanes.
    /// Returns the zero-based position in the supplied order.
    pub fn track_index<'a>(&self, tracks: impl IntoIterator<Item = (&'a str, usize)>) -> Option<usize> {
        let mut checked = 0usize;
        let result = (|| {
            let mut seen = [false; TRACKS];
            let mut selected = None;
            for (i, (context, count)) in tracks.into_iter().take(TRACKS + 1).enumerate() {
                checked += 1;
                let k = self.tracks.iter().position(|(key, n)| key == context && *n == count)?;
                let matched = seen.get_mut(k)?;
                if *matched {
                    return None;
                }
                *matched = true;
                if context == self.identity.context_sha256 {
                    selected = Some(i);
                }
            }
            selected.filter(|_| checked == self.tracks.len())
        })();
        function_result("compute_api::Schedule::track_index", || {
            json!({
                "input":{"tracks":checked,"expected":self.tracks.len(),"source":self.source},
                "output":{"index":result},"error":result.is_none()
            })
        });
        result
    }
}

impl Transitions {
    /// For a live solve use the actual source-set SHA-256 of its checked
    /// report. For archived replies use durations::checked_schedule.
    pub fn schedule(&self, query: &TimeOffset, source_set: &str) -> Option<Schedule> {
        let result = self.fixed_time_offset(query, source_set).and_then(|index| self.bind_schedule(&index));
        function_result("compute_api::Transitions::schedule", || {
            json!({
                "input":{"changes":self.changes.len(),"sources":self.sources.len(),"time_scale":"TAI"},
                "output":result.as_ref().map(|s|json!({"sha256":s.digest,"source":s.source,"offset_ns":s.offset.to_string(),"rows":s.rows.len()})),
                "error":result.is_none()
            })
        });
        result
    }

    // Only called with the result of fixed_time_offset on these transitions.
    // Archive replay compares every declared field before exposing this view.
    pub(in crate::timeline) fn bind_schedule(&self, index: &Value) -> Option<Schedule> {
        let result = (|| {
            let number = |v: &Value, key: &str| usize::try_from(v.get(key)?.as_u64()?).ok();
            let ns = |v: &Value, key: &str| v.get(key)?.as_str()?.parse::<i128>().ok();
            let source = number(index, "offsetSource")?;
            let selected = source.checked_sub(1)?;
            let identity = self.sources.get(selected)?;
            let mut tracks = Vec::with_capacity(self.sources.len());
            for s in &self.sources {
                // A context must name exactly one solve, including empty lists.
                if tracks.iter().any(|(key, _)| key == &s.context_sha256) {
                    return None;
                }
                tracks.push((s.context_sha256.clone(), 0usize));
            }
            for edge in self.changes.iter().flat_map(|c| &c.edges).filter(|e| e.start) {
                let count = &mut tracks.get_mut(edge.source)?.1;
                *count = count.checked_add(1)?;
            }
            let items = index.get("rows")?.as_array()?;
            if items.len() > WINDOWS || items.len() != tracks.get(selected)?.1 {
                return None;
            }
            let mut rows = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let ordinal = number(item, "number")?;
                if i.checked_add(1)? != ordinal {
                    return None;
                }
                let edge = |key: &str, start: bool| {
                    let change = number(item, key)?;
                    let point = self.change(change)?;
                    point.edges.iter().any(|e| e.source == selected && e.number == ordinal && e.start == start).then_some(ScheduleEdge {
                        change,
                        offset_ns: point.offset_ns,
                        minutes: point.minutes,
                    })
                };
                let original = [edge("sourceStartChange", true)?, edge("sourceStopChange", false)?];
                let shifted = [ns(item, "shiftedStartNs")?, ns(item, "shiftedStopNs")?];
                let status = match item.get("status")?.as_str()? {
                    "inside" => ScheduleStatus::Inside,
                    "clippedStart" => ScheduleStatus::ClippedStart,
                    "clippedStop" => ScheduleStatus::ClippedStop,
                    "beforeDomain" => ScheduleStatus::BeforeDomain,
                    "afterDomain" => ScheduleStatus::AfterDomain,
                    _ => return None,
                };
                let w = item.get("window")?;
                let retained = match status {
                    ScheduleStatus::BeforeDomain | ScheduleStatus::AfterDomain if w.is_null() => None,
                    ScheduleStatus::BeforeDomain | ScheduleStatus::AfterDomain => return None,
                    _ => Some(Span {
                        start_ns: ns(w, "startOffsetNs")?,
                        stop_ns: ns(w, "stopOffsetNs")?,
                        width_ns: w.get("durationNs")?.as_str()?.parse().ok()?,
                    }),
                };
                rows.push(ScheduleRow { number: ordinal, original, shifted, status, retained });
            }
            Some(Schedule {
                source,
                identity: identity.clone(),
                tracks,
                rows,
                source_set: index.get("sourceSetSha256")?.as_str()?.into(),
                offset: ns(index, "timeOffsetNs")?,
                digest: index.get("contextSha256")?.as_str()?.into(),
                count: number(index, "count")?,
                total_ns: index.get("totalNs")?.as_str()?.parse().ok()?,
            })
        })();
        function_result("compute_api::Transitions::bind_schedule", || {
            json!({
                "input":{"changes":self.changes.len(),"sources":self.sources.len(),"time_scale":"TAI"},
                "output":result.as_ref().map(|s|json!({"sha256":s.digest,"source_set_sha256":s.source_set,"count":s.count,"total_ns":s.total_ns.to_string()})),
                "error":result.is_none()
            })
        });
        result
    }
}
