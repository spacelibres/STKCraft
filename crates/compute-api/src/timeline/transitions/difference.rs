//! Two-list Minus and XOR on complete directed sources. Semantics follow
//! https://help.agi.com/stk/content/stk/timeTool.htm (merged interval lists).
//! The half-open convention, evidence links and combined return are local.
use super::{TRACKS, Transitions};
use crate::timeline::{PAIR_PROOF_SHA256, PAIR_RUST_SHA256, PAIR_THEOREM};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

pub const ALGORITHM: &str = "source-difference-tai-v1";

/// One-based positions in the pinned canonical source list, independent
/// of timeline display order, visibility or repeated endpoint names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePair {
    left: usize,
    right: usize,
    expected: String,
}

impl SourcePair {
    pub fn new(left: usize, right: usize, expected_source_set: &str) -> Option<Self> {
        let valid = expected_source_set.len() == 64 && expected_source_set.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
        let result = (valid && (1..=TRACKS).contains(&left) && (1..=TRACKS).contains(&right) && left != right).then(|| Self {
            left,
            right,
            expected: expected_source_set.to_owned(),
        });
        function_result("compute_api::SourcePair::new", || {
            json!({
            "input":{"left":left,"right":right,"source_set_sha256":valid.then_some(expected_source_set)},
            "output":{"valid":result.is_some()},"error":result.is_none()})
        });
        result
    }

    pub fn from_params(params: &Value) -> Result<Option<Self>, &'static str> {
        let left = params.get("leftSource");
        let right = params.get("rightSource");
        let expected = params.get("expectedSourceSetSha256");
        let result = (|| {
            if left.is_none() && right.is_none() && expected.is_none() {
                return Ok(None);
            }
            let number = |v: Option<&Value>| {
                v.and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).ok_or("expected integer leftSource and rightSource")
            };
            let hash = expected.and_then(Value::as_str).ok_or("expectedSourceSetSha256 is required for source differences")?;
            Self::new(number(left)?, number(right)?, hash)
                .map(Some)
                .ok_or("expected different source numbers in 1..=8 and a lowercase source set SHA-256")
        })();
        function_result("compute_api::SourcePair::from_params", || {
            json!({
            "input":{"left":left.and_then(Value::as_u64),"right":right.and_then(Value::as_u64),"has_identity":expected.is_some()},
            "output":{"requested":result.as_ref().is_ok_and(Option::is_some)},"error":result.is_err()})
        });
        result
    }
}

#[derive(Default)]
struct Runs {
    open: Option<(usize, i128)>,
    windows: Vec<Value>,
    total: u128,
}

impl Transitions {
    /// Pass the source set digest of this solve, independently of the request.
    /// Use checked_difference for untrusted archived bytes. Changes and window
    /// numbers in the result refer to the complete pre-filter transition table.
    pub fn difference(&self, pair: &SourcePair, source_set: &str) -> Option<Value> {
        let result = (|| {
            if pair.expected != source_set {
                return None;
            }
            let left = pair.left.checked_sub(1)?;
            let right = pair.right.checked_sub(1)?;
            let operand = |i: usize| {
                let s = self.sources.get(i)?;
                Some(json!({"fromId":s.from_id,"toId":s.to_id,"contextSha256":s.context_sha256}))
            };
            let operands = [operand(left)?, operand(right)?];
            let mut lanes = [Runs::default(), Runs::default(), Runs::default()];
            let (mut a, mut b) = (false, false);
            for (index, change) in self.changes.iter().enumerate() {
                // Close all stops before applying starts at this same tick.
                // A handoff may change the owner without breaking XOR.
                for start in [false, true] {
                    for edge in change.edges.iter().filter(|e| e.start == start) {
                        if edge.source == left {
                            a = start;
                        }
                        if edge.source == right {
                            b = start;
                        }
                    }
                }
                let at = change.offset_ns;
                let number = index.checked_add(1)?;
                for (lane, inside) in lanes.iter_mut().zip([a && !b, b && !a, a ^ b]) {
                    if inside {
                        lane.open.get_or_insert((number, at));
                    } else if let Some((first, from)) = lane.open.take() {
                        let (width, total) = accumulate_interval_ns(lane.total, from, at)?;
                        lane.total = total;
                        lane.windows.push(json!({"startOffsetNs":from.to_string(),"stopOffsetNs":at.to_string(),
                          "durationNs":width.to_string(),"startChange":first,"stopChange":number}));
                    }
                }
            }
            let [minus, reverse, xor] = lanes;
            if a || b || minus.total.checked_add(reverse.total)? != xor.total {
                return None;
            }
            let encode = |v: Runs| json!({"count":v.windows.len(),"windows":v.windows,"totalNs":v.total.to_string()});
            let mut out = json!({
                "algorithm":ALGORITHM,"boundary":"[start,stop)","timeScale":"TAI","offsetOrigin":"epochTai",
                "sourceSetSha256":source_set,"leftSource":pair.left,"rightSource":pair.right,"operands":operands,
                "scope":"completeDetectedSourceWindows","accuracy":"unverified","algorithmStatus":"unproved",
                "minus":encode(minus),"reverseMinus":encode(reverse),"xor":encode(xor),
                "evidence":{"theorem":PAIR_THEOREM,"proofSha256":PAIR_PROOF_SHA256,"rustSourceSha256":PAIR_RUST_SHA256,
                "mathlibRev":stkcraft_mathlib::evidence::MATHLIB_REV,"leanVersion":stkcraft_mathlib::evidence::LEAN_VERSION,
                "rustCorrespondence":"unverified"}
            });
            out.sort_all_objects();
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &out).ok()?;
            out["contextSha256"] = json!(format!("{:x}", hash.finalize()));
            Some(out)
        })();
        function_result("compute_api::Transitions::difference", || {
            json!({
            "input":{"left":pair.left,"right":pair.right,"expected_source_set_sha256":pair.expected,"matches":pair.expected==source_set,"changes":self.changes.len(),"time_scale":"TAI","unit":"ns"},
            "output":result.as_ref().map(|r|json!({"sha256":r.get("contextSha256"),"minus_ns":r.pointer("/minus/totalNs"),"reverse_ns":r.pointer("/reverseMinus/totalNs"),"xor_ns":r.pointer("/xor/totalNs")})),
            "error":result.is_none()})
        });
        result
    }
}
