//! A chronological cut through the matches of each completed lane.
//! Neither the source sweep nor the coverage partition is recomputed.
use super::{LANES, Lane, Transitions, WINDOWS, filter::DurationFilter};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

pub const ALGORITHM: &str = "ordinal-selection-tai-v1";
/// At most one more gap than the aggregate budget for source windows.
pub const MAX_INTERVALS: usize = WINDOWS + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalEnd {
    First,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntervalLimit {
    end: IntervalEnd,
    count: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OrdinalSelection {
    pub original_count: usize,
    pub eligible_count: usize,
    /// One-based ordinals in the original lane, including for a tail cut.
    pub numbers: Vec<usize>,
    pub total_ns: u128,
}

impl IntervalLimit {
    pub fn new(end: IntervalEnd, count: usize) -> Option<Self> {
        let ok = (1..=MAX_INTERVALS).contains(&count);
        function_result("compute_api::IntervalLimit::new", || {
            json!({
                "input":{"last":end==IntervalEnd::Last,"count":count},"output":{"accepted":ok},"error":!ok
            })
        });
        ok.then_some(Self { end, count })
    }

    /// Read exactly one optional JSON integer. Reject null and lossy coercions.
    pub fn from_params(params: &Value) -> Result<Option<Self>, &'static str> {
        let first = params.get("firstIntervals");
        let last = params.get("lastIntervals");
        let result = (|| {
            let (end, n) = match (first, last) {
                (None, None) => return Ok(None),
                (Some(n), None) => (IntervalEnd::First, n),
                (None, Some(n)) => (IntervalEnd::Last, n),
                (Some(_), Some(_)) => return Err("firstIntervals and lastIntervals are mutually exclusive"),
            };
            n.as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .and_then(|v| Self::new(end, v))
                .map(Some)
                .ok_or("expected an integer interval count from 1 to 20001")
        })();
        function_result("compute_api::IntervalLimit::from_params", || {
            json!({
                "input":{"first":first.is_some(),"last":last.is_some()},
                "output":{"count":result.ok().flatten().map(|q|q.count)},"error":result.is_err()
            })
        });
        result
    }

    /// Offsets are signed TAI nanoseconds. Check the complete lane even for
    /// a single leading match, so a bad suffix cannot evade validation.
    pub fn select(self, rows: impl IntoIterator<Item = (i128, i128)>, duration: Option<DurationFilter>) -> Option<OrdinalSelection> {
        let mut offsets = Vec::new();
        let result = (|| {
            let filter = match duration {
                Some(filter) => filter,
                None => DurationFilter::new(Some(0), None)?,
            };
            // select consumes at most MAX_INTERVALS + one rejection sentinel.
            // Do not reserve from the size hint of an external iterator.
            let eligible = filter.select(rows.into_iter().inspect(|pair| offsets.push(*pair)))?;
            let n = eligible.numbers.len();
            let take = self.count.min(n);
            let start = match self.end {
                IntervalEnd::First => 0,
                IntervalEnd::Last => n.checked_sub(take)?,
            };
            let numbers = eligible.numbers.get(start..start.checked_add(take)?)?;
            let mut total_ns = 0;
            for &number in numbers {
                let &(a, b) = offsets.get(number.checked_sub(1)?)?;
                total_ns = accumulate_interval_ns(total_ns, a, b)?.1;
            }
            Some(OrdinalSelection { original_count: eligible.original_count, eligible_count: n, numbers: numbers.to_vec(), total_ns })
        })();
        function_result("compute_api::IntervalLimit::select", || {
            json!({
                "input":{"time_scale":"TAI","last":self.end==IntervalEnd::Last,"count":self.count,"rows_read":offsets.len(),
                    "minimum_ns":duration.and_then(|f|f.minimum).map(|n|n.to_string()),"maximum_ns":duration.and_then(|f|f.maximum).map(|n|n.to_string())},
                "output":result.as_ref().map(|v|json!({"eligible":v.eligible_count,"count":v.numbers.len(),"total_ns":v.total_ns.to_string()})),
                "error":result.is_none()
            })
        });
        result
    }
}

impl Transitions {
    /// Construct an index over the immutable directed edges of this sweep.
    /// The caller supplies the checked parent report and optional query digests.
    pub fn ordinal_selection(
        &self,
        limit: IntervalLimit,
        duration: Option<DurationFilter>,
        source_set: &str,
        coincidence: Option<&str>,
    ) -> Option<Value> {
        let digest = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        let result = (|| {
            if !digest(source_set) || self.query.is_some() != coincidence.is_some() || coincidence.is_some_and(|s| !digest(s)) {
                return None;
            }
            let encode = |s: OrdinalSelection| {
                json!({
                    "numbers":s.numbers,"count":s.numbers.len(),"eligibleCount":s.eligible_count,
                    "originalCount":s.original_count,"totalNs":s.total_ns.to_string()
                })
            };
            let mut sources = Vec::with_capacity(self.sources.len());
            for (i, source) in self.sources.iter().enumerate() {
                // At a shared tick the close and open retain separate source ordinals.
                let edges = |start| {
                    self.changes.iter().flat_map(move |p| p.edges.iter().filter(move |e| e.source == i && e.start == start).map(move |_| p.offset_ns))
                };
                let mut lane = encode(limit.select(edges(true).zip(edges(false)), duration)?);
                lane["source"] = json!(i + 1);
                lane["fromId"] = json!(source.from_id);
                lane["toId"] = json!(source.to_id);
                lane["contextSha256"] = json!(source.context_sha256);
                sources.push(lane);
            }
            let mut output = json!({
                "algorithm":ALGORITHM,"timeScale":"TAI","unit":"ns","order":"chronological","durationFirst":true,
                "sourceSetSha256":source_set,"sources":sources,
                "evidence":{"theorem":crate::timeline::ORDINAL_THEOREM,"proofSha256":crate::timeline::ORDINAL_PROOF_SHA256,
                    "partitionTheorem":crate::timeline::ORDINAL_PARTITION_THEOREM,"partitionProofSha256":stkcraft_mathlib::PARTITION_PROOF_SHA256,
                    "rustSourceSha256":crate::timeline::ORDINAL_RUST_SHA256,
                    "durationProofSha256":crate::timeline::DURATION_PROOF_SHA256,"durationRustSha256":crate::timeline::DURATION_RUST_SHA256,
                    "algorithmStatus":"unproved","rustCorrespondence":"unverified"}
            });
            let key = match limit.end {
                IntervalEnd::First => "firstIntervals",
                IntervalEnd::Last => "lastIntervals",
            };
            output[key] = json!(limit.count);
            if let Some(n) = duration.and_then(|f| f.minimum) {
                output["minimumDurationNs"] = json!(n.to_string());
            }
            if let Some(n) = duration.and_then(|f| f.maximum) {
                output["maximumDurationNs"] = json!(n.to_string());
            }
            for (lane, name) in LANES {
                if lane == Lane::Coincidence && self.query.is_none() {
                    continue;
                }
                let starts = self.changes.iter().filter(|p| p.opens.contains(&lane)).map(|p| p.offset_ns);
                let stops = self.changes.iter().filter(|p| p.closes.contains(&lane)).map(|p| p.offset_ns);
                output[name] = encode(limit.select(starts.zip(stops), duration)?);
            }
            if let Some(id) = coincidence {
                output["coincidence"]["contextSha256"] = json!(id);
            }
            output.sort_all_objects();
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &output).ok()?;
            output["contextSha256"] = json!(format!("{:x}", hash.finalize()));
            Some(output)
        })();
        function_result("compute_api::Transitions::ordinal_selection", || {
            json!({
                "input":{"source_set_sha256":digest(source_set).then_some(source_set),"time_scale":"TAI","tracks":self.sources.len(),
                    "last":limit.end==IntervalEnd::Last,"count":limit.count,"duration":duration.is_some(),
                    "coincidence_sha256":coincidence.filter(|id|digest(id))},
                "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()
            })
        });
        result
    }
}

#[cfg(test)]
mod tests;
