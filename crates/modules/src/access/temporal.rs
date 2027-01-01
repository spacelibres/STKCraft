//! STK Temporal Constraints (constraints-03). Simultaneous endpoint
//! clocks, half-open TAI intervals and duration after splitting.
//! The caller supplies the host's checked seconds-to-nanoseconds adapter.
use super::{AccessEndpoint, Value, function_result, json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TEMPORAL_LEMMA: &str = "Stkcraft.access_temporal";
pub const MAX_LIST: usize = 128;
pub const MAX_FILTERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Include,
    Exclude,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum TemporalFilter {
    Intervals {
        endpoint: AccessEndpoint,
        action: WindowAction,
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
        #[serde(deserialize_with = "crate::bounded_items::<_,_,MAX_LIST>")]
        windows_minutes: Vec<[f64; 2]>,
    },
    Duration {
        endpoint: AccessEndpoint,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "limit")]
        min_seconds: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "limit")]
        max_seconds: Option<f64>,
    },
}

// A missing limit is optional. Explicit null would silently remove a limit.
fn limit<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    let result = f64::deserialize(d).map(Some);
    function_result("modules::temporal::limit", || json!({"input":{"unit":"s"},"output":result.as_ref().ok(),"error":result.is_err()}));
    result
}

impl TemporalFilter {
    pub fn parse(v: &Value) -> Option<Self> {
        let out = (|| {
            let map = v.as_object()?;
            if map.len() > 4 || map.get("windowsMinutes").is_some_and(|a| a.as_array().is_none_or(|w| w.len() > MAX_LIST)) {
                return None;
            }
            let f = Self::deserialize(v).ok()?;
            f.valid().then_some(f)
        })();
        function_result(
            "modules::TemporalFilter::parse",
            || json!({"input":{"fields":v.as_object().map(|m|m.len())},"output":{"accepted":out.is_some()},"error":out.is_none()}),
        );
        out
    }

    pub fn valid(&self) -> bool {
        let valid = match self {
            Self::Intervals { windows_minutes: rows, .. } => {
                (1..=MAX_LIST).contains(&rows.len()) && rows.iter().all(|[a, b]| a.is_finite() && b.is_finite() && a < b)
            }
            Self::Duration { min_seconds: a, max_seconds: b, .. } => {
                (a.is_some() || b.is_some())
                    && [*a, *b].into_iter().flatten().all(|x| x.is_finite() && x >= 0.)
                    && a.zip(*b).is_none_or(|(x, y)| x <= y)
            }
        };
        function_result(
            "modules::TemporalFilter::valid",
            || json!({"input":{"scale":"TAI","rows":match self{Self::Intervals{windows_minutes,..}=>windows_minutes.len(),_=>0}},"output":{"valid":valid}}),
        );
        valid
    }

    pub fn caption(&self, [from, to, include, exclude, duration]: [&str; 5]) -> String {
        let end = |ep: &AccessEndpoint| if *ep == AccessEndpoint::From { from } else { to };
        let text = match self {
            Self::Intervals { endpoint, action, windows_minutes } => {
                let mode = if *action == WindowAction::Include { include } else { exclude };
                let rows = windows_minutes.iter().take(MAX_LIST).map(|[a, b]| format!("[{a}, {b})")).collect::<Vec<_>>().join(", ");
                format!("{} · {mode} {rows} TAI min", end(endpoint))
            }
            Self::Duration { endpoint, min_seconds, max_seconds } => {
                let lower = min_seconds.map_or(String::new(), |v| format!(" ≥ {v} s"));
                let upper = max_seconds.map_or(String::new(), |v| format!(" ≤ {v} s"));
                format!("{} · {duration}{lower}{upper}", end(endpoint))
            }
        };
        function_result("modules::TemporalFilter::caption", || json!({"input":{"scale":"TAI","valid":self.valid()},"output":{"bytes":text.len()}}));
        text
    }
}

/// A transition of the combined availability, with the constraints on
/// its blocked side. No transition is emitted inside a continuous blackout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub minutes: f64,
    pub tick: i128,
    pub entering: bool,
    pub rejected: u64,
}

#[derive(Clone, Debug)]
pub struct TemporalPlan {
    pub initially_open: bool,
    pub cuts: Vec<Cut>,
    pub mask: u64,
    minimum: u128,
    maximum: u128,
}

impl TemporalPlan {
    /// Clip the union of each list to the domain, then intersect all
    /// predicates. Coincident changes are atomic. Abutting rows merge.
    pub fn compile<'a>(
        range: (f64, f64),
        filters: impl IntoIterator<Item = (usize, &'a TemporalFilter)>,
        ticks: impl Fn(f64) -> Option<i128>,
    ) -> Option<Self> {
        let result = (|| {
            let start = ticks(range.0 * 60.)?;
            let stop = ticks(range.1 * 60.)?;
            if start >= stop {
                return None;
            }
            let mut toggles = BTreeMap::<i128, (f64, u64)>::new();
            let mut blocked = 0u64;
            let mut plan = Self { initially_open: true, cuts: Vec::new(), mask: 0, minimum: 0, maximum: u128::MAX };
            for (count, (index, f)) in filters.into_iter().enumerate() {
                if count >= MAX_FILTERS || !f.valid() {
                    return None;
                }
                let bit = 1_u64.checked_shl(u32::try_from(index).ok()?)?;
                if plan.mask & bit != 0 {
                    return None;
                }
                plan.mask |= bit;
                match f {
                    TemporalFilter::Intervals { action, windows_minutes, .. } => {
                        if *action == WindowAction::Include {
                            blocked |= bit;
                        }
                        let mut pairs = Vec::with_capacity(windows_minutes.len());
                        for &[lo, hi] in windows_minutes {
                            let (a, b) = (ticks(lo * 60.)?, ticks(hi * 60.)?);
                            if a >= b {
                                return None;
                            }
                            pairs.push(((a, lo), (b, hi)));
                        }
                        pairs.sort_by_key(|p| (p.0.0, p.1.0));
                        let mut union = Vec::<((i128, f64), (i128, f64))>::new();
                        for (a, b) in pairs {
                            if let Some((_, last)) = union.last_mut().filter(|(_, end)| a.0 <= end.0) {
                                if b.0 > last.0 {
                                    *last = b;
                                }
                            } else {
                                union.push((a, b));
                            }
                        }
                        for (a, b) in union {
                            for (tick, minute) in [a, b] {
                                if tick <= start {
                                    blocked ^= bit;
                                } else if tick < stop {
                                    toggles.entry(tick).or_insert((minute, 0)).1 ^= bit;
                                }
                            }
                        }
                    }
                    TemporalFilter::Duration { min_seconds, max_seconds, .. } => {
                        if let Some(s) = min_seconds {
                            plan.minimum = plan.minimum.max(u128::try_from(ticks(*s)?).ok()?);
                        }
                        if let Some(s) = max_seconds {
                            plan.maximum = plan.maximum.min(u128::try_from(ticks(*s)?).ok()?);
                        }
                    }
                }
            }
            plan.initially_open = blocked == 0;
            for (tick, (minutes, toggle)) in toggles {
                let before = blocked;
                blocked ^= toggle;
                if (before == 0) != (blocked == 0) {
                    plan.cuts.push(Cut { minutes, tick, entering: blocked == 0, rejected: before | blocked });
                }
            }
            Some(plan)
        })();
        function_result(
            "modules::TemporalPlan::compile",
            || json!({"input":{"range_min":range,"scale":"TAI","max_lists":MAX_FILTERS},"output":result.as_ref().map(|p|json!({"filters":p.mask.count_ones(),"open":p.initially_open,"cuts":p.cuts.len()})),"error":result.is_none()}),
        );
        result
    }

    pub fn accepts_duration(&self, ns: u128) -> bool {
        let accepted = (self.minimum..=self.maximum).contains(&ns);
        function_result(
            "modules::TemporalPlan::accepts_duration",
            || json!({"input":{"ns":ns.to_string(),"min_ns":self.minimum.to_string(),"max_ns":self.maximum.to_string()},"output":{"accepted":accepted}}),
        );
        accepted
    }

    /// Check the entire two-bracket hull, not just the two estimates.
    /// A hard cut must coincide with its exact tick and blocked-side mask.
    pub fn covers(&self, lo: i128, hi: i128, entry: u64, exit: u64) -> bool {
        let index = self.cuts.partition_point(|c| c.tick <= lo);
        let before = index.checked_sub(1).and_then(|i| self.cuts.get(i));
        let after = self.cuts.get(index);
        let valid = lo < hi
            && before.map_or(self.initially_open, |c| c.entering)
            && after.is_none_or(|c| hi <= c.tick)
            && (entry == 0 || before.is_some_and(|c| c.tick == lo && c.rejected == entry))
            && (exit == 0 || after.is_some_and(|c| c.tick == hi && c.rejected == exit));
        function_result(
            "modules::TemporalPlan::covers",
            || json!({"input":{"lo_ns":lo.to_string(),"hi_ns":hi.to_string(),"entry":entry.to_string(),"exit":exit.to_string(),"scale":"TAI"},"output":{"covered":valid}}),
        );
        valid
    }

    pub fn metadata(&self) -> Option<Value> {
        let result = (self.mask != 0).then(|| {
            json!({"model":"access-temporal-v1","timeScale":"TAI","reference":"scenarioEpoch","intervalUnit":"min",
            "membership":"startInclusiveStopExclusive","combine":"unionPerListThenIntersection","duration":"inclusiveEstimateAfterSplit",
            "durationUnit":"s","initiallyOpen":self.initially_open,"cuts":self.cuts.len(),"lightTime":false,
            "lemma":TEMPORAL_LEMMA,"proofScope":"integer interval relations","algorithmStatus":"unproved"})
        });
        function_result(
            "modules::TemporalPlan::metadata",
            || json!({"input":{"count":self.mask.count_ones()},"output":{"present":result.is_some()}}),
        );
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ticks(s: f64) -> Option<i128> {
        s.is_finite().then(|| (s * 1e9).round() as i128)
    }
    fn at(m: i32) -> i128 {
        i128::from(m) * 60_000_000_000
    }

    #[test]
    fn schedule_matches_pointwise_membership_for_overlaps_and_complements() {
        let rows = [[-3., -1.], [-1., 1.], [0., 2.], [4., 7.], [4., 7.]];
        for a in [WindowAction::Include, WindowAction::Exclude] {
            for b in [WindowAction::Include, WindowAction::Exclude] {
                for left in -4..=6 {
                    let other = [[f64::from(left), f64::from(left + 2)], [1., 4.]];
                    let filters = [
                        TemporalFilter::Intervals { endpoint: AccessEndpoint::From, action: a, windows_minutes: rows.to_vec() },
                        TemporalFilter::Intervals { endpoint: AccessEndpoint::To, action: b, windows_minutes: other.to_vec() },
                    ];
                    let plan = TemporalPlan::compile((-4., 7.), filters.iter().enumerate(), ticks).unwrap();
                    let expected = |t: i32| {
                        let mut mask = 0u64;
                        for (i, (list, mode)) in [(rows.as_slice(), a), (other.as_slice(), b)].into_iter().enumerate() {
                            let member = list.iter().any(|r| (r[0]..r[1]).contains(&f64::from(t)));
                            if member != (mode == WindowAction::Include) {
                                mask |= 1 << i;
                            }
                        }
                        mask
                    };
                    assert_eq!(plan.initially_open, expected(-4) == 0);
                    let changes: Vec<_> = (-3..7)
                        .filter(|&t| (expected(t - 1) == 0) != (expected(t) == 0))
                        .map(|t| (at(t), expected(t) == 0, expected(t - 1) | expected(t)))
                        .collect();
                    assert_eq!(plan.cuts.iter().map(|c| (c.tick, c.entering, c.rejected)).collect::<Vec<_>>(), changes);
                    for lo in -4..7 {
                        for hi in lo + 1..=7 {
                            let before = if lo == -4 { 0 } else { expected(lo - 1) };
                            let after = if hi == 7 { 0 } else { expected(hi) };
                            assert_eq!(plan.covers(at(lo), at(hi), before, after), (lo..hi).all(|t| expected(t) == 0));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn temporal_rejects_ambiguous_empty_and_excessive_limits() {
        for v in [
            json!({"type":"intervals","endpoint":"to","action":"include","windowsMinutes":[]}),
            json!({"type":"intervals","endpoint":"to","action":"all","windowsMinutes":[[1.,2.]]}),
            json!({"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[2.,1.]]}),
            json!({"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":vec![[0.,1.];MAX_LIST+1]}),
            json!({"type":"duration","endpoint":"from"}),
            json!({"type":"duration","endpoint":"from","minSeconds":1.,"maxSeconds":null}),
            json!({"type":"duration","endpoint":"to","minSeconds":2.,"maxSeconds":1.}),
            json!({"type":"duration","endpoint":"from","minSeconds":-1.}),
            json!({"type":"duration","endpoint":"from","maxSeconds":7.,"seconds":8.}),
        ] {
            assert!(TemporalFilter::parse(&v).is_none(), "{v}");
        }
        let f = TemporalFilter::parse(&json!({"type":"duration","endpoint":"to","minSeconds":2.,"maxSeconds":4.})).unwrap();
        let filters = vec![f.clone(); MAX_FILTERS + 1];
        assert!(TemporalPlan::compile((0., 1.), filters.iter().enumerate(), ticks).is_none());
        assert!(TemporalPlan::compile((0., 1.), [(64, &f)], ticks).is_none());
        let plan = TemporalPlan::compile((0., 1.), [(63, &f)], ticks).unwrap();
        assert!(plan.accepts_duration(2_000_000_000) && plan.accepts_duration(4_000_000_000));
        assert!(!plan.accepts_duration(1_999_999_999) && !plan.accepts_duration(4_000_000_001));
        assert!(f.caption(["a", "b", "yes", "no", "length"]).contains("b · length"));
    }
}
