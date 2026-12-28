//! Read-only index over a checked sweep. The original partition and all
//! source rows remain authoritative for coverage and event identity.
use super::{LANES, Lane, Transitions, filter::DurationFilter, ordinal::IntervalLimit};
use crate::timeline::{
    GAP_GROUP_PROOF_SHA256, GAP_GROUP_RUST_SHA256, GAP_GROUP_THEOREM,
    groups::{GapRule, GroupedIntervals},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_trace::function_result;

pub const ALGORITHM: &str = "gap-grouping-tai-v1";

impl GapRule {
    /// Retention is inclusive. An absent key means no grouping, even if a
    /// duration or ordinal filter was requested. Never round a JSON number.
    pub fn from_params(params: &Value) -> Result<Option<Self>, &'static str> {
        let least = params.get("keepGapsAtLeastNs");
        let most = params.get("keepGapsAtMostNs");
        let result = (|| {
            let (value, large) = match (least, most) {
                (None, None) => return Ok(None),
                (Some(x), None) => (x, true),
                (None, Some(x)) => (x, false),
                _ => return Err("keepGapsAtLeastNs and keepGapsAtMostNs are mutually exclusive"),
            };
            let text = value.as_str().ok_or("expected decimal gap nanoseconds as a string")?;
            if !(1..=39).contains(&text.len()) || (text.len() > 1 && text.starts_with('0')) || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err("noncanonical gap threshold in nanoseconds");
            }
            let n = text.parse::<u128>().map_err(|_| "gap threshold exceeds u128 nanoseconds")?;
            Ok(Some(if large { Self::KeepAtLeast(n) } else { Self::KeepAtMost(n) }))
        })();
        function_result("compute_api::GapRule::from_params", || {
            json!({
                "input":{"at_least":least.is_some(),"at_most":most.is_some(),"time_scale":"TAI","unit":"ns"},
                "output":result.ok().flatten().map(|r|format!("{r:?}")),"error":result.is_err()
            })
        });
        result
    }
}

impl Transitions {
    /// Build an index over the complete, immutable lane endpoints. Parent
    /// digests must be from the same validated report. Replay checks them
    /// against the original solves and reconstructs both optional selections.
    pub fn gap_grouping(
        &self,
        rule: GapRule,
        duration: Option<DurationFilter>,
        limit: Option<IntervalLimit>,
        source_set: &str,
        coincidence: Option<&str>,
    ) -> Option<Value> {
        let digest = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        let result = (|| {
            if !digest(source_set) || self.query.is_some() != coincidence.is_some() || coincidence.is_some_and(|s| !digest(s)) {
                return None;
            }
            let encode = |lane: GroupedIntervals| {
                let groups = lane
                    .groups
                    .into_iter()
                    .map(|g| {
                        json!({
                            "numbers":g.numbers,"startOffsetNs":g.start_ns.to_string(),"endOffsetNs":g.stop_ns.to_string(),
                            "gapsNs":g.gaps_ns.iter().map(u128::to_string).collect::<Vec<_>>(),
                            "selectedNs":g.selected_ns.to_string(),"bridgedNs":g.bridged_ns.to_string()
                        })
                    })
                    .collect::<Vec<_>>();
                json!({"originalCount":lane.original_count,"eligibleCount":lane.eligible_count,"groups":groups,
                    "selectedNs":lane.selected_ns.to_string(),"bridgedNs":lane.bridged_ns.to_string()})
            };
            let mut sources = Vec::with_capacity(self.sources.len());
            for (i, source) in self.sources.iter().enumerate() {
                // At a shared tick the source may close and immediately reopen.
                // Pair its edges, never the already merged union windows.
                let edges = |start| {
                    self.changes.iter().flat_map(move |p| p.edges.iter().filter(move |e| e.source == i && e.start == start).map(move |_| p.offset_ns))
                };
                let mut lane = encode(rule.group(edges(true).zip(edges(false)), duration, limit)?);
                lane["source"] = json!(i + 1);
                lane["fromId"] = json!(source.from_id);
                lane["toId"] = json!(source.to_id);
                lane["contextSha256"] = json!(source.context_sha256);
                sources.push(lane);
            }
            let mut output = json!({
                "algorithm":ALGORITHM,"timeScale":"TAI","unit":"ns","offsetOrigin":"epochTai",
                "order":["duration","ordinal","grouping"],"ordinalHoles":"separate","affectsCoverage":false,
                "sourceSetSha256":source_set,"sources":sources,
                "evidence":{"theorem":GAP_GROUP_THEOREM,"proofSha256":GAP_GROUP_PROOF_SHA256,"rustSourceSha256":GAP_GROUP_RUST_SHA256,
                    "algorithmStatus":"unproved","rustCorrespondence":"unverified"}
            });
            let (key, t) = match rule {
                GapRule::KeepAtLeast(n) => ("keepGapsAtLeastNs", n),
                GapRule::KeepAtMost(n) => ("keepGapsAtMostNs", n),
            };
            output[key] = json!(t.to_string());
            // Bind even a redundant constraint that changes no rows. Recompute
            // rather than accepting an arbitrary caller-provided selection hash.
            if let Some(f) = duration {
                output["durationSelectionSha256"] = self.duration_selection(f, source_set, coincidence)?.get("contextSha256")?.clone();
            }
            if let Some(n) = limit {
                output["ordinalSelectionSha256"] = self.ordinal_selection(n, duration, source_set, coincidence)?.get("contextSha256")?.clone();
            }
            for (lane, name) in LANES {
                if lane == Lane::Coincidence && self.query.is_none() {
                    continue;
                }
                let starts = self.changes.iter().filter(|p| p.opens.contains(&lane)).map(|p| p.offset_ns);
                let stops = self.changes.iter().filter(|p| p.closes.contains(&lane)).map(|p| p.offset_ns);
                output[name] = encode(rule.group(starts.zip(stops), duration, limit)?);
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
        function_result("compute_api::Transitions::gap_grouping", || {
            json!({
                "input":{"rule":format!("{rule:?}"),"time_scale":"TAI","unit":"ns","sources":self.sources.len(),
                    "duration":duration.map(DurationFilter::seconds_text),"limit":limit.map(|n|format!("{n:?}")),
                    "source_set_sha256":digest(source_set).then_some(source_set),"coincidence_sha256":coincidence.filter(|s|digest(s))},
                "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()
            })
        });
        result
    }
}
