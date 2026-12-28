//! Read-only duration selection over completed lanes. The unfiltered
//! transition sweep always determines coverage, gaps and membership.
use super::{LANES, Lane, Transitions, WINDOWS};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_trace::function_result;

pub const ALGORITHM: &str = "duration-selection-tai-v1";

/// Inclusive limits on elapsed TAI nanoseconds. At least one must be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationFilter {
    pub(in crate::timeline) minimum: Option<u128>,
    pub(in crate::timeline) maximum: Option<u128>,
}

/// Numbers are one-based ordinals in the original lane. An empty selection
/// does not imply an empty source or lack of coverage.
#[derive(Debug, PartialEq, Eq)]
pub struct Selected {
    pub original_count: usize,
    pub numbers: Vec<usize>,
    pub total_ns: u128,
}

impl DurationFilter {
    pub fn new(minimum: Option<u128>, maximum: Option<u128>) -> Option<Self> {
        let ok = (minimum.is_some() || maximum.is_some()) && minimum.unwrap_or(0) <= maximum.unwrap_or(u128::MAX);
        function_result("compute_api::DurationFilter::new", || {
            json!({
                "input":{"time_scale":"TAI","minimum_ns":minimum.map(|n|n.to_string()),"maximum_ns":maximum.map(|n|n.to_string())},
                "output":{"valid":ok},"error":!ok
            })
        });
        ok.then_some(Self { minimum, maximum })
    }

    /// Read optional command keys without accepting rounding, null, signs,
    /// leading zeroes, exponent notation or a reversed range.
    pub fn from_params(params: &Value) -> Result<Option<Self>, &'static str> {
        let result = (|| {
            let parse = |key: &str| {
                params
                    .get(key)
                    .map(|v| {
                        let s = v.as_str().ok_or("duration limits must be decimal nanosecond strings")?;
                        if !(1..=39).contains(&s.len()) || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|c| c.is_ascii_digit()) {
                            return Err("noncanonical duration in nanoseconds");
                        }
                        s.parse::<u128>().map_err(|_| "duration exceeds u128 nanoseconds")
                    })
                    .transpose()
            };
            let minimum = parse("minimumDurationNs")?;
            let maximum = parse("maximumDurationNs")?;
            if minimum.is_none() && maximum.is_none() {
                return Ok(None);
            }
            Self::new(minimum, maximum).map(Some).ok_or("minimumDurationNs exceeds maximumDurationNs")
        })();
        function_result("compute_api::DurationFilter::from_params", || {
            json!({
                "input":{"minimum":params.get("minimumDurationNs").is_some(),"maximum":params.get("maximumDurationNs").is_some(),"unit":"ns","time_scale":"TAI"},
                "output":{"enabled":matches!(&result,Ok(Some(_)))},"error":result.is_err()
            })
        });
        result
    }

    /// Select a bounded chronological lane of signed (start, stop) offsets.
    /// Adjacent source windows stay separate. Derived runs are already merged.
    pub fn select(self, rows: impl IntoIterator<Item = (i128, i128)>) -> Option<Selected> {
        let mut count = 0;
        let result = (|| {
            let mut previous = None;
            let mut numbers = Vec::new();
            let mut total_ns = 0;
            for (start, stop) in rows {
                // The complement can have one more row than the source budget.
                if count > WINDOWS || previous.is_some_and(|end| start < end) {
                    return None;
                }
                count += 1;
                previous = Some(stop);
                let (width, next) = accumulate_interval_ns(total_ns, start, stop)?;
                if self.minimum.unwrap_or(0) <= width && width <= self.maximum.unwrap_or(u128::MAX) {
                    numbers.push(count);
                    total_ns = next;
                }
            }
            Some(Selected { original_count: count, numbers, total_ns })
        })();
        function_result("compute_api::DurationFilter::select", || {
            json!({
                "input":{"time_scale":"TAI","rows":count,"minimum_ns":self.minimum.map(|n|n.to_string()),"maximum_ns":self.maximum.map(|n|n.to_string())},
                "output":result.as_ref().map(|s|json!({"count":s.numbers.len(),"total_ns":s.total_ns.to_string()})),"error":result.is_none()
            })
        });
        result
    }
}

impl Transitions {
    /// Build a compact index from the original, checked transition groups.
    /// The caller must bind the parent report identities to this sweep.
    pub fn duration_selection(&self, filter: DurationFilter, source_set: &str, coincidence: Option<&str>) -> Option<Value> {
        let digest = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        let result = (|| {
            if !digest(source_set) || coincidence.is_some() != self.query.is_some() || coincidence.is_some_and(|s| !digest(s)) {
                return None;
            }
            let encode =
                |s: Selected| json!({"numbers":s.numbers,"count":s.numbers.len(),"originalCount":s.original_count,"totalNs":s.total_ns.to_string()});
            let mut sources = Vec::with_capacity(self.sources.len());
            // Only checked transitions can construct this private edge list.
            // Separate start/stop streams retain both ordinals at a touch.
            for (i, source) in self.sources.iter().enumerate() {
                let edges = |start| {
                    self.changes.iter().flat_map(move |p| p.edges.iter().filter(move |e| e.source == i && e.start == start).map(move |_| p.offset_ns))
                };
                let mut selected = encode(filter.select(edges(true).zip(edges(false)))?);
                selected["source"] = json!(i + 1);
                selected["fromId"] = json!(source.from_id);
                selected["toId"] = json!(source.to_id);
                selected["contextSha256"] = json!(source.context_sha256);
                sources.push(selected);
            }
            let mut output = json!({"algorithm":ALGORITHM,"timeScale":"TAI","unit":"ns","inclusive":true,
                "sourceSetSha256":source_set,"sources":sources,
                "evidence":{"theorem":crate::timeline::DURATION_THEOREM,"proofSha256":crate::timeline::DURATION_PROOF_SHA256,
                    "rustSourceSha256":crate::timeline::DURATION_RUST_SHA256,"algorithmStatus":"unproved","rustCorrespondence":"unverified"}});
            if let Some(min) = filter.minimum {
                output["minimumDurationNs"] = json!(min.to_string());
            }
            if let Some(max) = filter.maximum {
                output["maximumDurationNs"] = json!(max.to_string());
            }
            for (lane, name) in LANES {
                if lane == Lane::Coincidence && self.query.is_none() {
                    continue;
                }
                let starts = self.changes.iter().filter(|p| p.opens.contains(&lane)).map(|p| p.offset_ns);
                let stops = self.changes.iter().filter(|p| p.closes.contains(&lane)).map(|p| p.offset_ns);
                output[name] = encode(filter.select(starts.zip(stops))?);
            }
            if let Some(id) = coincidence {
                output["coincidence"]["contextSha256"] = json!(id);
            }
            // Cargo feature unification may enable serde_json/preserve_order
            // in a consumer. Keep identity independent of object insertion order.
            output.sort_all_objects();
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &output).ok()?;
            output["contextSha256"] = json!(format!("{:x}", hash.finalize()));
            Some(output)
        })();
        function_result("compute_api::Transitions::duration_selection", || {
            json!({
                "input":{"time_scale":"TAI","source_set_sha256":digest(source_set).then_some(source_set),"tracks":self.sources.len(),
                    "minimum_ns":filter.minimum.map(|n|n.to_string()),"maximum_ns":filter.maximum.map(|n|n.to_string())},
                "output":result.as_ref().and_then(|v|v.get("contextSha256")),"error":result.is_none()
            })
        });
        result
    }
}

#[cfg(test)]
mod tests;
