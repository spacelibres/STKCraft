//! Bind summaries to all original lane identities before display filtering.
use super::{LANES, Lane, Transitions, extrema::IntervalSummary, gap_extrema::GapSummary};
use crate::timeline::{
    EXTREMA_PROOF_SHA256, EXTREMA_RUST_SHA256, EXTREMA_THEOREM, GAP_EXTREMA_PROOF_SHA256, GAP_EXTREMA_RUST_SHA256, GAP_EXTREMA_THEOREM,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_trace::function_result;

#[derive(Copy, Clone)]
enum Measure {
    Intervals,
    InternalGaps,
}

impl Transitions {
    /// Build an index for a checked live solve. Pass the report's actual
    /// digests. Use durations::checked_interval_extrema for archived replies.
    pub fn interval_extrema(&self, source_set: &str, coincidence: Option<&str>) -> Option<Value> {
        let result = self.list_index(source_set, coincidence, Measure::Intervals);
        function_result("compute_api::Transitions::interval_extrema", || {
            json!({
            "input":{"time_scale":"TAI","unit":"ns","tracks":self.sources.len(),"directed":coincidence.is_some()},
            "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
        });
        result
    }

    /// Positive internal gaps before any display filtering. Use
    /// durations::checked_gap_extrema to check a pinned archive and request.
    pub fn gap_extrema(&self, source_set: &str, coincidence: Option<&str>) -> Option<Value> {
        let result = self.list_index(source_set, coincidence, Measure::InternalGaps);
        function_result("compute_api::Transitions::gap_extrema", || {
            json!({
            "input":{"time_scale":"TAI","unit":"ns","tracks":self.sources.len(),"directed":coincidence.is_some()},
            "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
        });
        result
    }

    fn list_index(&self, source_set: &str, coincidence: Option<&str>, measure: Measure) -> Option<Value> {
        let (algorithm, theorem, proof, rust) = match measure {
            Measure::Intervals => ("interval-extrema-tai-v1", EXTREMA_THEOREM, EXTREMA_PROOF_SHA256, EXTREMA_RUST_SHA256),
            Measure::InternalGaps => ("internal-gap-extrema-tai-v1", GAP_EXTREMA_THEOREM, GAP_EXTREMA_PROOF_SHA256, GAP_EXTREMA_RUST_SHA256),
        };
        let summarize = |rows: &mut dyn Iterator<Item = (i128, i128)>| match measure {
            Measure::Intervals => IntervalSummary::from_intervals(rows).map(|s| s.as_json()),
            Measure::InternalGaps => GapSummary::from_intervals(rows).map(|s| s.as_json()),
        };
        let valid = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        let result = (|| {
            if !valid(source_set) || coincidence.is_some() != self.query.is_some() || coincidence.is_some_and(|s| !valid(s)) {
                return None;
            }
            let mut sources = Vec::with_capacity(self.sources.len());
            for (i, s) in self.sources.iter().enumerate() {
                // Checked transitions pair all starts and stops in source
                // order. Independent streams preserve contacts at one tick.
                let ends = |start| {
                    self.changes.iter().flat_map(move |p| p.edges.iter().filter(move |e| e.source == i && e.start == start).map(move |_| p.offset_ns))
                };
                let mut row = summarize(&mut ends(true).zip(ends(false)))?;
                row["source"] = json!(i + 1);
                row["fromId"] = json!(s.from_id);
                row["toId"] = json!(s.to_id);
                row["contextSha256"] = json!(s.context_sha256);
                sources.push(row);
            }
            let mut index = json!({"algorithm":algorithm,"timeScale":"TAI","unit":"ns","offsetOrigin":"epochTai",
                "scope":"completeLists","tieBreak":"first","boundary":"[start,stop)","sources":sources,"sourceSetSha256":source_set,
                "evidence":{"theorem":theorem,"proofSha256":proof,"rustSourceSha256":rust,
                    "mathlibRev":stkcraft_mathlib::evidence::MATHLIB_REV, "leanVersion":stkcraft_mathlib::evidence::LEAN_VERSION,
                    "algorithmStatus":"unproved","rustCorrespondence":"unverified"}});
            if matches!(measure, Measure::InternalGaps) {
                index["gapPolicy"] = json!("positiveInternalOnly");
                index["evidence"]["intervalModelSha256"] = json!(EXTREMA_PROOF_SHA256);
            }
            for (lane, label) in LANES {
                if lane == Lane::Coincidence && coincidence.is_none() {
                    continue;
                }
                let starts = self.changes.iter().filter(|p| p.opens.contains(&lane)).map(|p| p.offset_ns);
                let stops = self.changes.iter().filter(|p| p.closes.contains(&lane)).map(|p| p.offset_ns);
                index[label] = summarize(&mut starts.zip(stops))?;
            }
            if let Some(id) = coincidence {
                index["coincidence"]["contextSha256"] = json!(id);
            }
            index.sort_all_objects();
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &index).ok()?;
            index["contextSha256"] = json!(format!("{:x}", hash.finalize()));
            Some(index)
        })();
        function_result("compute_api::Transitions::list_index", || {
            json!({
            "input":{"algorithm":algorithm,"time_scale":"TAI","unit":"ns","source_set_sha256":valid(source_set).then_some(source_set),"tracks":self.sources.len(),"directed":coincidence.is_some()},
            "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()})
        });
        result
    }
}
