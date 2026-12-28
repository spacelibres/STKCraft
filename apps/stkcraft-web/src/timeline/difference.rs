//! Bind the common Rust projection to the original solver instants. A/B
//! numbers address canonical sources, never reordered display positions.
use super::*;

impl Timeline {
    /// This consumes only output from checked_difference or Transitions::difference.
    /// Keep aggregates for the coverage totals, with the pair as a replaceable tail.
    pub fn set_pair(&mut self, value: Option<&Value>, filter: Option<DurationFilter>, limit: Option<IntervalLimit>, gap: Option<GapRule>) -> bool {
        let previous = self.pair.as_ref().map(|p| p.digest.clone());
        let result = (|| {
            let base = self.derived.len().checked_sub(if self.pair.is_some() { 3 } else { 0 })?;
            let first = self.tracks.len() + base;
            let mut rows = Vec::new();
            let (pair, selected) = if let Some(index) = value {
                let number = |v: &Value, key: &str| usize::try_from(v.get(key)?.as_u64()?).ok();
                let left = number(index, "leftSource")?;
                let right = number(index, "rightSource")?;
                let bind = |i: usize| {
                    let digest = index.get("operands")?.get(i)?.get("contextSha256")?.as_str()?;
                    let mut found = self.tracks.iter().enumerate().filter(|(_, t)| t.context_sha256 == digest);
                    let (pos, _) = found.next()?;
                    found.next().is_none().then_some(pos)
                };
                let pair = Pair {
                    left,
                    right,
                    tracks: [bind(0)?, bind(1)?],
                    source_set: index.get("sourceSetSha256")?.as_str()?.to_owned(),
                    digest: index.get("contextSha256")?.as_str()?.to_owned(),
                };
                for (key, kind) in [("minus", Kind::Minus), ("reverseMinus", Kind::Reverse), ("xor", Kind::Xor)] {
                    let lane = index.get(key)?;
                    let total_ns = lane.get("totalNs")?.as_str()?.parse::<u128>().ok()?;
                    let mut windows = Vec::new();
                    for (index, w) in lane.get("windows")?.as_array()?.iter().enumerate() {
                        let edge = |key: &str, tick: &str| {
                            let change = self.transitions.change(number(w, key)?)?;
                            (change.offset_ns == w.get(tick)?.as_str()?.parse::<i128>().ok()?).then_some(change)
                        };
                        let a = edge("startChange", "startOffsetNs")?;
                        let b = edge("stopChange", "stopOffsetNs")?;
                        windows.push(Span {
                            index,
                            start_minutes: a.minutes,
                            end_minutes: b.minutes,
                            duration_ns: w.get("durationNs")?.as_str()?.parse().ok()?,
                            ticks: (a.offset_ns, b.offset_ns),
                        });
                    }
                    rows.push(Derived { kind, windows, total_ns });
                }
                (Some(pair), if self.selected >= first { self.selected } else { first })
            } else {
                let old = self.pair.as_ref()?;
                (None, if self.selected >= first { old.tracks[0] } else { self.selected })
            };
            let old = self.derived.split_off(base);
            self.derived.extend(rows);
            if !self.project_duration(filter, limit, gap) {
                self.derived.truncate(base);
                self.derived.extend(old);
                return None;
            }
            self.pair = pair;
            self.selected = selected;
            Some(())
        })();
        function_result("web::Timeline::set_pair", || {
            json!({
                "input":{"solo":self.solo,"previous":previous,"requested":value.is_some(),"time_scale":"TAI","unit":"ns",
                    "duration":filter.is_some(),"limit":limit.is_some(),"grouping":gap.is_some()},
                "output":{"sha256":self.pair.as_ref().map(|p|&p.digest),"selected":self.selected,"rows":self.derived.len()},"error":result.is_none()
            })
        });
        result.is_some()
    }
}
