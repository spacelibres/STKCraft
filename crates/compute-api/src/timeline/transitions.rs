//! Explain and check a completed interval sweep against the original, checked
//! solves. Times are exact TAI offsets. Outside the domain coverage is unknown.
//! No resampling, geometric inference or propagation of uncertainty is possible here.
use super::evidence::WindowEvidence;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::function_result;

pub const MODEL: &str = "directed-transitions-tai-v1";
// Wire limits shared with scenario::timeline. This crate cannot depend on a scenario.
pub(super) const TRACKS: usize = 8;
pub(super) const WINDOWS: usize = 20_000;

pub mod difference;
pub mod extrema;
mod extrema_index;
pub mod filter;
pub mod gap_extrema;
pub mod grouping;
pub mod offset;
pub mod ordinal;
mod schedule;
pub use schedule::{Schedule, ScheduleEdge, ScheduleRow, ScheduleStatus};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub from_id: u32,
    pub to_id: u32,
    pub context_sha256: String,
}

/// A source must be bound to its own validated events, never a display row.
/// The caller checks the context digest, directed endpoints and constraints.
pub struct Input<'a> {
    pub source: Source,
    pub events: &'a [WindowEvidence],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Any,
    All,
    Gaps,
    Coincidence,
}

const LANES: [(Lane, &str); 4] = [(Lane::Any, "any"), (Lane::All, "all"), (Lane::Gaps, "gaps"), (Lane::Coincidence, "coincidence")];

#[derive(Debug, PartialEq, Eq)]
pub struct Edge {
    /// Zero-based index in the canonical source list, independent of display order.
    pub source: usize,
    /// One-based ordinal in the checked source.
    pub number: usize,
    pub start: bool,
    pub clipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    pub tracks: usize,
    /// Sorted distinct counterparts. Absent without a directed query.
    pub members: Option<Vec<u32>>,
}

#[derive(Debug, PartialEq)]
pub struct Change {
    pub offset_ns: i128,
    pub minutes: f64,
    pub edges: Vec<Edge>,
    /// The adjacent positive spans. None means outside the analysis domain.
    pub before: Option<Coverage>,
    pub after: Option<Coverage>,
    pub opens: Vec<Lane>,
    pub closes: Vec<Lane>,
}

#[derive(Debug, PartialEq)]
pub struct Transitions {
    sources: Vec<Source>,
    changes: Vec<Change>,
    query: Option<(u32, usize)>,
}

/// Keep rendering bounded even when one window spans every source event.
pub struct Focus<'a> {
    pub first: &'a Change,
    pub last: &'a Change,
    /// Most recent interior change at or before the cursor, or the first
    /// upcoming change if the cursor precedes every interior change.
    pub interior: Option<(&'a Change, usize, usize)>,
}

impl Transitions {
    /// Verify the classifications of the sweep on each side of every distinct
    /// endpoint. A simultaneous stop/start can keep a lane continuously open.
    pub fn check(epoch: Epoch, range: (f64, f64), inputs: &[Input<'_>], query: Option<(u32, usize)>) -> Option<Self> {
        let result = (|| {
            if !(1..=TRACKS).contains(&inputs.len()) || range.0 >= range.1 {
                return None;
            }
            let mut ordered = Vec::with_capacity(inputs.len());
            let mut remaining = WINDOWS;
            for input in inputs {
                let s = &input.source;
                if s.from_id == 0
                    || s.to_id == 0
                    || s.from_id == s.to_id
                    || s.context_sha256.len() != 64
                    || !s.context_sha256.bytes().all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
                {
                    return None;
                }
                remaining = remaining.checked_sub(input.events.len())?;
                ordered.push(input);
            }
            ordered.sort_unstable_by_key(|v| &v.source);
            let sources: Vec<_> = ordered.iter().map(|v| v.source.clone()).collect();
            let mut members = Vec::new();
            if let Some((anchor, minimum)) = query {
                let from = sources.iter().all(|s| s.from_id == anchor);
                if !from && !sources.iter().all(|s| s.to_id == anchor) {
                    return None;
                }
                members.extend(sources.iter().map(|s| if from { s.to_id } else { s.from_id }));
                if !(1..=members.iter().collect::<BTreeSet<_>>().len()).contains(&minimum) {
                    return None;
                }
            }
            let tick = |m: f64| TimeSpan::from_seconds_f64(m * 60.).ok().map(TimeSpan::as_nanoseconds);
            let (first, last) = (tick(range.0)?, tick(range.1)?);
            if first >= last {
                return None;
            }
            let mut points = BTreeMap::from([(first, (range.0, Vec::new())), (last, (range.1, Vec::new()))]);
            for (source, input) in ordered.iter().enumerate() {
                let mut previous = first;
                for (index, event) in input.events.iter().enumerate() {
                    for (start, bound) in [(true, &event.start), (false, &event.stop)] {
                        let offset = bound.tai.get(1)?.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds())?;
                        let m = bound.estimate_minutes;
                        let clipped = bound.radius_ns.is_none();
                        if tick(m)? != offset
                            || offset < previous
                            || (!start && offset == previous)
                            || offset > last
                            || (clipped && offset != if start { first } else { last })
                        {
                            return None;
                        }
                        let (minute, edges) = points.entry(offset).or_insert_with(|| (m, Vec::new()));
                        // Two different floating instants rounding to the same
                        // clock tick would create ambiguous source attribution.
                        if *minute != m {
                            return None;
                        }
                        edges.push(Edge { source, number: index + 1, start, clipped });
                        previous = offset;
                    }
                }
            }
            let mut active = BTreeSet::new();
            let mut changes = Vec::with_capacity(points.len());
            let mut before = None;
            let enabled = |state: &Option<Coverage>, lane| {
                state.as_ref().is_some_and(|c| match lane {
                    Lane::Any => c.tracks != 0,
                    Lane::All => c.tracks == sources.len(),
                    Lane::Gaps => c.tracks == 0,
                    Lane::Coincidence => query.is_some_and(|(_, k)| c.members.as_ref().is_some_and(|m| m.len() >= k)),
                })
            };
            for (offset_ns, (minutes, edges)) in points {
                // Treat a touch as a handoff, even on the same track. A
                // threshold sees only the net state of this entire group.
                for edge in edges.iter().filter(|e| !e.start) {
                    if !active.remove(&edge.source) {
                        return None;
                    }
                }
                for edge in edges.iter().filter(|e| e.start) {
                    if !active.insert(edge.source) {
                        return None;
                    }
                }
                let after = if offset_ns == last {
                    if !active.is_empty() {
                        return None;
                    }
                    None
                } else {
                    let ids = if query.is_some() {
                        let set = active.iter().map(|&i| members.get(i).copied()).collect::<Option<BTreeSet<_>>>()?;
                        Some(set.into_iter().collect())
                    } else {
                        None
                    };
                    Some(Coverage { tracks: active.len(), members: ids })
                };
                let mut opens = Vec::new();
                let mut closes = Vec::new();
                for (lane, _) in LANES {
                    match (enabled(&before, lane), enabled(&after, lane)) {
                        (false, true) => opens.push(lane),
                        (true, false) => closes.push(lane),
                        _ => {}
                    }
                }
                changes.push(Change { offset_ns, minutes, edges, before, after: after.clone(), opens, closes });
                before = after;
            }
            Some(Self { sources, changes, query })
        })();
        function_result("compute_api::transitions::check", || {
            json!({
            "input":{"epoch_tai":epoch.parts().ok(),"range_min":range,"tracks":inputs.len(),"query":query,"model":MODEL},
            "output":result.as_ref().map(|r|json!({"points":r.changes.len(),"source_sha256":r.sources.iter().map(|s|&s.context_sha256).collect::<Vec<_>>()})),
            "error":result.is_none()})
        });
        result
    }

    /// Check both boundaries of every backend row, including empty series.
    /// Floating minute fields must match the originating instants exactly.
    pub fn matches(&self, lane: Lane, windows: impl IntoIterator<Item = (f64, f64)>) -> bool {
        let mut rows = windows.into_iter();
        let valid = (|| {
            if lane == Lane::Coincidence && self.query.is_none() {
                return None;
            }
            let mut stop = None;
            for point in &self.changes {
                if point.opens.contains(&lane) {
                    let (a, b) = rows.next()?;
                    if stop.is_some() || a != point.minutes {
                        return None;
                    }
                    stop = Some(b);
                }
                if point.closes.contains(&lane) && stop.take()? != point.minutes {
                    return None;
                }
            }
            (stop.is_none() && rows.next().is_none()).then_some(())
        })()
        .is_some();
        function_result("compute_api::transitions::matches", || {
            json!({
            "input":{"model":MODEL,"lane":format!("{lane:?}"),"points":self.changes.len(),"time_scale":"TAI","unit":"min"},
            "output":{"matches":valid},"error":!valid})
        });
        valid
    }

    /// All changes from the selected opening through its closing, including
    /// internal handoffs. Use only with an already checked series.
    pub fn window(&self, start: f64, stop: f64) -> Option<&[Change]> {
        let result = (|| {
            let i = self.changes.partition_point(|p| p.minutes < start);
            let j = self.changes.partition_point(|p| p.minutes <= stop);
            let slice = self.changes.get(i..j)?;
            (start < stop && slice.first()?.minutes == start && slice.last()?.minutes == stop).then_some(slice)
        })();
        function_result("compute_api::transitions::window", || {
            json!({"input":{"range_min":[start,stop],"time_scale":"TAI","model":MODEL},
            "output":{"changes":result.map(<[_]>::len)},"error":result.is_none()})
        });
        result
    }

    /// Resolve a one-based startChange or stopChange without converting
    /// the integer tick back to potentially different floating minutes.
    pub fn change(&self, number: usize) -> Option<&Change> {
        let result = number.checked_sub(1).and_then(|i| self.changes.get(i));
        function_result("compute_api::transitions::change", || {
            json!({"input":{"number":number,"count":self.changes.len(),"time_scale":"TAI"},
                "output":{"offset_ns":result.map(|v|v.offset_ns.to_string()),"minutes":result.map(|v|v.minutes)},"error":result.is_none()})
        });
        result
    }

    pub fn source(&self, edge: &Edge) -> Option<&Source> {
        let result = self.sources.get(edge.source);
        function_result("compute_api::transitions::source", || {
            json!({"input":{"source":edge.source,"window":edge.number,"start":edge.start},
            "output":{"context_sha256":result.map(|v|&v.context_sha256)},"error":result.is_none()})
        });
        result
    }

    pub fn focus(&self, start: f64, stop: f64, cursor: f64) -> Option<Focus<'_>> {
        let result = (|| {
            if !(start..stop).contains(&cursor) {
                return None;
            }
            let (first, rest) = self.window(start, stop)?.split_first()?;
            let (last, inside) = rest.split_last()?;
            let index = inside.partition_point(|p| p.minutes <= cursor).saturating_sub(1);
            Some(Focus { first, last, interior: inside.get(index).map(|p| (p, index + 1, inside.len())) })
        })();
        function_result("compute_api::transitions::focus", || {
            json!({
            "input":{"time_scale":"TAI","window_min":[start,stop],"cursor_min":cursor},
            "output":result.as_ref().map(|r|json!({"bounds_ns":[r.first.offset_ns.to_string(),r.last.offset_ns.to_string()],
               "interior_ns":r.interior.map(|(p,_,_)|p.offset_ns.to_string())})),"error":result.is_none()})
        });
        result
    }

    /// Directed sources are canonical and self-contained. Wire ordinals
    /// are one-based. Repeated filters are separate sources, never extra votes.
    pub fn as_json(&self) -> Value {
        let coverage = |c: &Coverage| json!({"trackCount":c.tracks,"memberIds":c.members});
        let names = |set: &[Lane]| LANES.iter().filter(|(l, _)| set.contains(l)).map(|(_, name)| *name).collect::<Vec<_>>();
        let changes: Vec<_> = self
            .changes
            .iter()
            .map(|p| {
                let edges: Vec<_> = p
                    .edges
                    .iter()
                    .map(|edge| {
                        json!({"source":edge.source+1,"window":edge.number,
                "side":if edge.start{"start"}else{"stop"},"clipped":edge.clipped})
                    })
                    .collect();
                json!({"offsetNs":p.offset_ns.to_string(),"edges":edges,"before":p.before.as_ref().map(coverage),
                "after":p.after.as_ref().map(coverage),"opens":names(&p.opens),"closes":names(&p.closes)})
            })
            .collect();
        let sources: Vec<_> = self.sources.iter().map(|s| json!({"fromId":s.from_id,"toId":s.to_id,"contextSha256":s.context_sha256})).collect();
        let value = json!({"model":MODEL,"timeScale":"TAI","offsetOrigin":"epochTai","algorithmStatus":"unproved","accuracy":"unverified",
           "scope":"detectedWindowsOnly","sources":sources,"changes":changes,
           "anchorId":self.query.map(|q|q.0),"minimumObjects":self.query.map(|q|q.1),
           "finiteSetLemma":{"theorem":"Stkcraft.timeline_group","proofSha256":stkcraft_mathlib::TRANSITION_PROOF_SHA256,
           "mathlibRev":stkcraft_mathlib::evidence::MATHLIB_REV,"leanVersion":stkcraft_mathlib::evidence::LEAN_VERSION}});
        function_result("compute_api::transitions::as_json", || {
            json!({"input":{"tracks":self.sources.len(),"query":self.query,"model":MODEL},
            "output":{"changes":changes.len(),"unit":"ns","time_scale":"TAI"}})
        });
        value
    }
}
