//! Fixed Time Offset on a complete, pinned interval list.
//! Reference: https://help.agi.com/stk/content/stk/timeTool.htm (Interval List).
//! Signed TAI nanoseconds, domain clipping and provenance are local conventions.
//! A schedule is not evidence that access exists at the translated instant.
use super::{TRACKS, Transitions, difference::SourcePair};
use crate::timeline::{OFFSET_PROOF_SHA256, OFFSET_RUST_SHA256, OFFSET_THEOREM};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

pub const ALGORITHM: &str = "source-fixed-offset-tai-v1";

/// A one-based canonical source number and a signed displacement. Positive
/// moves both boundaries later. The original detection domain stays fixed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeOffset {
    source: usize,
    ns: i128,
    expected: String,
}

impl TimeOffset {
    pub fn new(source: usize, ns: i128, expected_source_set: &str) -> Option<Self> {
        let pin = expected_source_set.len() == 64 && expected_source_set.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
        let result = (pin && (1..=TRACKS).contains(&source)).then(|| Self { source, ns, expected: expected_source_set.to_owned() });
        function_result("compute_api::TimeOffset::new", || {
            json!({
            "input":{"source":source,"time_scale":"TAI","offset_ns":ns.to_string(),"source_set_sha256":pin.then_some(expected_source_set)},
            "output":{"valid":result.is_some()},"error":result.is_none()})
        });
        result
    }
}

/// Parse independent optional comparison and scheduling requests sharing
/// one source-set pin. A pin without either complete operation is rejected.
pub fn source_queries(params: &Value) -> Result<(Option<SourcePair>, Option<TimeOffset>), &'static str> {
    let source = params.get("offsetSource");
    let time = params.get("timeOffsetNs");
    let pair = params.get("leftSource").is_some() || params.get("rightSource").is_some();
    let result = (|| {
        if source.is_none() && time.is_none() {
            return Ok((SourcePair::from_params(params)?, None));
        }
        let index = source.and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).ok_or("expected integer offsetSource")?;
        let pin = params.get("expectedSourceSetSha256").and_then(Value::as_str).ok_or("expectedSourceSetSha256 is required for time offsets")?;
        let raw = time.and_then(Value::as_str).filter(|v| (1..=40).contains(&v.len())).ok_or("expected signed decimal timeOffsetNs string")?;
        let ns = raw.parse::<i128>().ok().filter(|n| n.to_string() == raw).ok_or("timeOffsetNs must be canonical signed i128 decimal")?;
        let offset = TimeOffset::new(index, ns, pin).ok_or("expected offsetSource in 1..=8 and lowercase source set SHA-256")?;
        let operands = if pair { SourcePair::from_params(params)? } else { None };
        Ok((operands, Some(offset)))
    })();
    function_result("compute_api::timeline::source_queries", || {
        json!({
        "input":{"source":source.and_then(Value::as_u64),"has_offset":time.is_some(),"pair":pair,"time_scale":"TAI"},
        "output":result.as_ref().ok().map(|(p,o)|json!({"pair":p.is_some(),"offset_ns":o.as_ref().map(|v|v.ns.to_string()),"source_set_sha256":o.as_ref().map(|v|&v.expected)})),
        "error":result.is_err()})
    });
    result
}

impl Transitions {
    /// Supply the actual digest of this solve separately from the request.
    /// Use checked_time_offset for archived bytes. Keep one record per
    /// original window, including exclusions and exact boundary contacts.
    pub fn fixed_time_offset(&self, query: &TimeOffset, source_set: &str) -> Option<Value> {
        let result = (|| {
            if source_set != query.expected {
                return None;
            }
            let i = query.source.checked_sub(1)?;
            let source = self.sources.get(i)?;
            let lo = self.changes.first()?.offset_ns;
            let hi = self.changes.last()?.offset_ns;
            let mut rows = Vec::new();
            let mut open = None;
            let mut count = 0usize;
            let mut total = 0u128;
            for (j, change) in self.changes.iter().enumerate() {
                // A stop and the next start can share one transition. Keep
                // both original numbers and never merge touching schedules.
                for start in [false, true] {
                    for edge in change.edges.iter().filter(|e| e.source == i && e.start == start) {
                        let at = change.offset_ns;
                        let number = j.checked_add(1)?;
                        if start {
                            if open.is_some() || edge.number != rows.len().checked_add(1)? {
                                return None;
                            }
                            open = Some((at, number, edge.number));
                            continue;
                        }
                        let (from, first, original) = open.take()?;
                        if original != edge.number || from >= at {
                            return None;
                        }
                        // Reject the entire query on overflow, even if the
                        // affected window would otherwise be outside the view.
                        let a = from.checked_add(query.ns)?;
                        let b = at.checked_add(query.ns)?;
                        let left = lo.max(a);
                        let right = hi.min(b);
                        let (status, window) = if b <= lo {
                            ("beforeDomain", Value::Null)
                        } else if a >= hi {
                            ("afterDomain", Value::Null)
                        } else {
                            let (width, sum) = accumulate_interval_ns(total, left, right)?;
                            total = sum;
                            count = count.checked_add(1)?;
                            let status = if a < lo {
                                "clippedStart"
                            } else if b > hi {
                                "clippedStop"
                            } else {
                                "inside"
                            };
                            (status, json!({"startOffsetNs":left.to_string(),"stopOffsetNs":right.to_string(),"durationNs":width.to_string()}))
                        };
                        rows.push(json!({"number":original,"sourceStartChange":first,"sourceStopChange":number,
                            "shiftedStartNs":a.to_string(),"shiftedStopNs":b.to_string(),"status":status,"window":window}));
                    }
                }
            }
            if open.is_some() {
                return None;
            }
            let mut index = json!({
                "algorithm":ALGORITHM,"boundary":"[start,stop)","timeScale":"TAI","offsetOrigin":"epochTai",
                "domainStartNs":lo.to_string(),"domainStopNs":hi.to_string(),
                "sourceSetSha256":source_set,"offsetSource":query.source,"timeOffsetNs":query.ns.to_string(),
                "source":{"fromId":source.from_id,"toId":source.to_id,"contextSha256":source.context_sha256},
                "scope":"scheduleOnly","accuracy":"unverified","algorithmStatus":"unproved",
                "rows":rows,"count":count,"totalNs":total.to_string(),
                "evidence":{"theorem":OFFSET_THEOREM,"proofSha256":OFFSET_PROOF_SHA256,"rustSourceSha256":OFFSET_RUST_SHA256,
                    "mathlibRev":stkcraft_mathlib::evidence::MATHLIB_REV,"leanVersion":stkcraft_mathlib::evidence::LEAN_VERSION,
                    "rustCorrespondence":"unverified"}
            });
            index.sort_all_objects();
            let mut digest = Sha256::new();
            serde_json::to_writer(&mut digest, &index).ok()?;
            index["contextSha256"] = json!(format!("{:x}", digest.finalize()));
            Some(index)
        })();
        function_result("compute_api::Transitions::fixed_time_offset", || {
            json!({
            "input":{"source":query.source,"offset_ns":query.ns.to_string(),"time_scale":"TAI","source_set_sha256":query.expected,"matches":query.expected==source_set,"changes":self.changes.len()},
            "output":result.as_ref().map(|v|json!({"context_sha256":v.get("contextSha256"),"count":v.get("count"),"total_ns":v.get("totalNs")})),
            "error":result.is_none()})
        });
        result
    }
}
