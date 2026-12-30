//! Positive-duration set operations on completed access windows.
//! Minutes are signed offsets from the common TAI epoch. A gap describes
//! the complement of the solved windows, never a guarantee of no missed pass.
use crate::{ReportError, error_class};
use stkcraft_mathlib::formulas::access::accumulate_interval_ns;
use stkcraft_scenario::timeline::{MAX_PINNED_INTERVALS, MAX_TRACKS};
use stkcraft_time::TimeSpan;
use stkcraft_trace::{function_result, json};

mod routing;
pub use routing::{DurationOrder, DurationRoute, RouteStep, SampledRoute, StrandGrid, StrandSample, analyze_duration, route_by_duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Any,
    All,
    Gaps,
}

/// Signed TAI offsets from the common epoch and their elapsed duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start_ns: i128,
    pub end_ns: i128,
    pub duration_ns: u128,
}

#[derive(Default, Debug)]
pub struct Series {
    pub windows: Vec<(f64, f64)>,
    /// One exact span per merged window, in the same order.
    pub spans: Vec<Span>,
    pub total_ns: u128,
    /// Display projection of the integer sum.
    pub total_seconds: f64,
    pub longest: Option<usize>,
}

impl Series {
    /// Measure ordered episodes without merging touches. A complement of
    /// N intervals can have N+1 rows when both outer gaps are present.
    pub fn from_windows(windows: Vec<(f64, f64)>) -> Result<Self, ReportError> {
        let count = windows.len();
        let result = (|| {
            if count > MAX_PINNED_INTERVALS + 1 {
                return Err(ReportError::TooManyRows);
            }
            let mut series = Self { windows, spans: Vec::with_capacity(count), ..Default::default() };
            let tick = |m: f64| {
                TimeSpan::from_seconds_f64(m * 60.)
                    .map(TimeSpan::as_nanoseconds)
                    .map_err(|_| ReportError::InvalidRequest("interval outside TAI clock range"))
            };
            let mut previous = None;
            let mut longest = 0;
            for (index, &(a, b)) in series.windows.iter().enumerate() {
                let (start_ns, end_ns) = (tick(a)?, tick(b)?);
                if previous.is_some_and(|(m, t)| a < m || (a > m && start_ns <= t)) {
                    return Err(ReportError::InvalidRequest("unordered windows or gap below TAI resolution"));
                }
                let (duration_ns, total_ns) =
                    accumulate_interval_ns(series.total_ns, start_ns, end_ns).ok_or(ReportError::InvalidRequest("invalid TAI interval"))?;
                series.spans.push(Span { start_ns, end_ns, duration_ns });
                series.total_ns = total_ns;
                // Equal tick counts keep the first row, even when the
                // floating minute differences differ.
                if duration_ns > longest {
                    series.longest = Some(index);
                    longest = duration_ns;
                }
                previous = Some((b, end_ns));
            }
            series.total_seconds = series.total_ns as f64 / 1e9;
            Ok(series)
        })();
        function_result("report::intervals::Series::from_windows", || {
            json!({"input":{"windows":count,"time_scale":"TAI","unit":"min"},
            "output":result.as_ref().ok().map(|s|json!({"total_ns":s.total_ns.to_string(),"longest":s.longest})),
            "error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

#[derive(Debug)]
pub struct Table {
    pub range: (f64, f64),
    pub count: usize,
    pub span_ns: u128,
    /// Same order as the input, before merging tracks or grouping members.
    pub track_totals_ns: Vec<u128>,
    pub any: Series,
    pub all: Series,
    pub gaps: Series,
}

/// Ordinary set operations treat each filter track independently.
pub fn combine(range: (f64, f64), tracks: &[&[(f64, f64)]]) -> Result<Table, ReportError> {
    let keyed: Vec<_> = (0_u32..).zip(tracks.iter().copied()).take(MAX_TRACKS + 1).collect();
    let result = sweep(range, &keyed, None).map(|(t, _)| t);
    function_result("report::intervals::combine", || {
        json!({
            "input":{"time_scale":"TAI","range_minutes":range,"tracks":tracks.len()},
            "output":result.as_ref().ok().map(|t|json!({"any":t.any.windows.len(),"all":t.all.windows.len(),"gaps":t.gaps.windows.len(),"coverage_ns":t.any.total_ns.to_string(),"span_ns":t.span_ns.to_string()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

type MemberTrack<'a> = (u32, &'a [(f64, f64)]);

/// Count distinct counterpart IDs. Overlapping filters of a member contribute
/// only one vote. The caller establishes a common directed endpoint and epoch.
/// Returns the ordinary per-track table and the distinct-object series in one sweep.
pub fn combine_at_least(range: (f64, f64), tracks: &[MemberTrack<'_>], minimum: usize) -> Result<(Table, Series), ReportError> {
    let result = sweep(range, tracks, Some(minimum));
    function_result("report::intervals::combine_at_least", || {
        json!({
            "input":{"time_scale":"TAI","range_minutes":range,"tracks":tracks.len(),"minimum_objects":minimum,
                "member_ids":tracks.iter().take(MAX_TRACKS).map(|(m,_)|*m).collect::<Vec<_>>()},
            "output":result.as_ref().ok().map(|(_,s)|json!({"count":s.windows.len(),"seconds":s.total_seconds,"total_ns":s.total_ns.to_string()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// O(n log n) time and O(n) space. Group all starts and stops at each
/// distinct time before deciding whether the next open span is covered.
/// This also counts a track ending exactly as another starts without
/// introducing a spurious gap or an instantaneous simultaneous interval.
fn sweep(range: (f64, f64), tracks: &[MemberTrack<'_>], minimum: Option<usize>) -> Result<(Table, Series), ReportError> {
    let (start, stop) = range;
    let mut n = 0usize;
    let result = (|| {
        if !(1..=MAX_TRACKS).contains(&tracks.len()) || start >= stop || !((stop - start) * 60.0).is_finite() {
            return Err(ReportError::InvalidRequest("expected completed tracks on a finite positive time span"));
        }
        let mut members = std::collections::BTreeMap::new();
        for &(member, row) in tracks {
            if minimum.is_some() {
                members.insert(member, 0_i32);
            }
            n = n.checked_add(row.len()).filter(|n| *n <= MAX_PINNED_INTERVALS).ok_or(ReportError::TooManyRows)?;
        }
        if minimum.is_some_and(|n| !(1..=members.len()).contains(&n)) {
            return Err(ReportError::InvalidRequest("minimum must be between one and the distinct member count"));
        }
        // Apply the scenario clock convention to each endpoint. Quantizing
        // a difference instead would introduce a different rounding error.
        let tick = |minutes: f64| {
            TimeSpan::from_seconds_f64(minutes * 60.)
                .map(TimeSpan::as_nanoseconds)
                .map_err(|_| ReportError::InvalidRequest("interval outside TAI clock range"))
        };
        let (first, last) = (tick(start)?, tick(stop)?);
        let resolution = || ReportError::InvalidRequest("distinct interval endpoints coincide at TAI nanosecond resolution");
        let (span_ns, _) = accumulate_interval_ns(0, first, last).ok_or_else(resolution)?;
        let mut track_totals_ns = Vec::with_capacity(tracks.len());
        let mut edges = Vec::with_capacity(n * 2);
        for &(member, row) in tracks {
            let mut previous = start;
            let mut total = 0;
            for &(a, b) in row {
                if !(previous <= a && a < b && b <= stop) {
                    return Err(ReportError::InvalidRequest("unordered, overlapping or out-of-range intervals"));
                }
                previous = b;
                let (lo, hi) = (tick(a)?, tick(b)?);
                (_, total) = accumulate_interval_ns(total, lo, hi).ok_or_else(resolution)?;
                edges.push((lo, a, member, 1_i32));
                edges.push((hi, b, member, -1_i32));
            }
            track_totals_ns.push(total);
        }
        edges.sort_unstable_by_key(|edge| edge.0);
        let mut any = Vec::<(f64, f64)>::new();
        let mut all = Vec::<(f64, f64)>::new();
        let mut gaps = Vec::<(f64, f64)>::new();
        let mut qualified = Vec::<(f64, f64)>::new();
        let mut active = 0i32;
        let (mut left_tick, mut left) = (first, start);
        // All edges at a boundary are consumed before the next positive span.
        // Intra-boundary ordering (including signed zero) cannot create a row.
        for (right_tick, right, member, delta) in edges.into_iter().chain([(last, stop, 0, 0)]) {
            // Never infer a positive gap or overlap from two offsets which
            // the solver clock cannot distinguish. True touches remain valid.
            if left_tick == right_tick && left != right {
                return Err(resolution());
            }
            if left_tick < right_tick {
                let enough = minimum.is_some_and(|n| members.values().filter(|v| **v > 0).count() >= n);
                for (enabled, series) in
                    [(active > 0, &mut any), (active == tracks.len() as i32, &mut all), (active == 0, &mut gaps), (enough, &mut qualified)]
                {
                    if enabled {
                        if let Some(last) = series.last_mut().filter(|last| last.1 == left) {
                            last.1 = right;
                        } else {
                            series.push((left, right));
                        }
                    }
                }
            }
            if let Some(count) = members.get_mut(&member) {
                *count += delta;
            }
            active += delta;
            left = right;
            left_tick = right_tick;
        }
        let any = Series::from_windows(any)?;
        let all = Series::from_windows(all)?;
        let gaps = Series::from_windows(gaps)?;
        let qualified = Series::from_windows(qualified)?;
        // Re-read the final lanes in TAI ticks. An equal total alone could
        // conceal a duplicated tick and an omitted tick elsewhere.
        let row = |v: &Span| (v.start_ns, v.end_ns, v.duration_ns);
        let partition = stkcraft_mathlib::partition::checked_partition(first, last, any.spans.iter().map(row), gaps.spans.iter().map(row));
        if !partition.is_some_and(|p| p.covered_ns == any.total_ns && p.gap_ns == gaps.total_ns)
            || all.total_ns > any.total_ns
            || qualified.total_ns > any.total_ns
            || active != 0
        {
            return Err(ReportError::InvalidRequest("inconsistent TAI interval partition"));
        }
        Ok((Table { range, count: tracks.len(), span_ns, track_totals_ns, any, all, gaps }, qualified))
    })();
    function_result("report::intervals::sweep", || {
        json!({
            "input":{"time_scale":"TAI","range_minutes":range,"tracks":tracks.len(),"intervals":n,"minimum_objects":minimum},
            "output":result.as_ref().ok().map(|(v,s)|json!({"any":v.any.windows.len(),"all":v.all.windows.len(),"gaps":v.gaps.windows.len(),
                "span_ns":v.span_ns.to_string(),"coverage_ns":v.any.total_ns.to_string(),"gap_ns":v.gaps.total_ns.to_string(),
                "gap_seconds":v.gaps.total_seconds,"qualified":s.windows.len(),"partition_checked":true})),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quantization_rejects_false_windows_and_ambiguous_endpoint_order() {
        let after = f64::from_bits(1.0_f64.to_bits() + 1);
        let range = (0., 2.);
        assert!(Series::from_windows(vec![(1., after)]).is_err());
        assert!(Series::from_windows(vec![(0., 1.), (after, 2.)]).is_err());
        assert!(Series::from_windows(vec![(0., 1.), (0.5, 2.)]).is_err());
        assert!(Series::from_windows(vec![(0., f64::NAN)]).is_err());
        assert!(Series::from_windows(vec![(0., 1.); MAX_PINNED_INTERVALS + 2]).is_err());
        assert!(combine(range, &[&[(1., after)]]).is_err());
        assert!(combine(range, &[&[(0., 1.)], &[(after, 2.)]]).is_err());
        assert!(combine(range, &[&[(0., after)], &[(1., 2.)]]).is_err());
        assert!(combine((1., after), &[&[]]).is_err());
        assert!(combine(range, &[&[(1e-13, 1.)]]).is_err());
    }

    #[test]
    fn exact_ties_across_zero_and_duplicate_filters_use_integer_durations() {
        let m = |ns: f64| ns / 60e9;
        // Widths before quantization differ. Both pairs of endpoints
        // resolve to three ticks of separation. The first wins the tie.
        let a = [(m(-2.8), -0.), (m(4.8), m(8.2))];
        let b = [(0., m(2.))];
        let c = [(m(-2.), m(1.))];
        let domain = (m(-5.), m(12.));
        let table = combine(domain, &[&a]).unwrap();
        assert_eq!(table.any.longest, Some(0));
        assert_eq!(table.any.total_ns, 6);
        let (t, co) = combine_at_least(domain, &[(1, &a), (1, &c), (2, &b)], 2).unwrap();
        assert_eq!(t.track_totals_ns, [6, 3, 2]);
        assert_eq!(t.span_ns, 17);
        assert_eq!(t.any.total_ns, 8);
        assert_eq!(t.gaps.total_ns, 9);
        assert_eq!(t.all.total_ns, 0);
        assert_eq!(co.spans, [Span { start_ns: 0, end_ns: 1, duration_ns: 1 }]);
        assert_eq!(co.total_ns, 1);
        // A machine-readable total can exceed the exact integer range
        // of a binary64 JSON number even in a single long observation.
        let long = combine((-100_000., 100_000.), &[&[(-100_000., 0.), (m(1.), 100_000.)]]).unwrap();
        assert_eq!(long.any.total_ns, 11_999_999_999_999_999);
        assert_eq!(long.gaps.total_ns, 1);
        assert_eq!(long.any.total_ns + long.gaps.total_ns, long.span_ns);
    }

    #[test]
    fn exact_partition_including_range_edges_touching_and_nested_windows() {
        let a = [(-1.0, 0.0), (1.0, 4.0), (5.0, 6.0)];
        let b = [(0.0, 0.5), (2.0, 3.0), (3.0, 5.0)];
        let t = combine((-2.0, 7.0), &[&a, &b]).unwrap();
        assert_eq!(t.any.windows, [(-1.0, 0.5), (1.0, 6.0)]);
        assert_eq!(t.all.windows, [(2.0, 4.0)]);
        assert_eq!(t.gaps.windows, [(-2.0, -1.0), (0.5, 1.0), (6.0, 7.0)]);
        assert_eq!(t.gaps.total_seconds, 150.0);
        assert_eq!(t.gaps.longest, Some(0));
        let all = combine((0.0, 1.0), &[&[(0.0, 1.0)], &[]]).unwrap();
        assert!(all.all.windows.is_empty() && all.gaps.longest.is_none());
        let empty = combine((0.0, 1.0), &[&[]]).unwrap();
        assert_eq!(empty.gaps.windows, [(0.0, 1.0)]);
        let after = f64::from_bits(1.0_f64.to_bits() + 1);
        // An adjacent floating value is not a resolvable gap on the TAI grid.
        assert!(combine((0.0, 2.0), &[&[(0.0, 1.0), (after, 2.0)]]).is_err());
        let next = 1. + 1. / 60e9;
        let short = combine((0., 2.), &[&[(0., 1.), (next, 2.)]]).unwrap();
        assert_eq!(short.gaps.total_ns, 1);
        assert_eq!(short.gaps.windows, [(1., next)]);
        assert_eq!(short.any.windows, short.all.windows);
    }

    #[test]
    fn reject_unknown_or_invalid_coverage_before_deriving_any_gaps() {
        let span = (0.0, 1.0);
        for n in [0, 2, usize::MAX] {
            assert!(combine_at_least(span, &[(1, &[]), (1, &[span])], n).is_err());
        }
        assert!(combine_at_least(span, &[(1, &[span] as &[(f64, f64)]); MAX_TRACKS + 1], 1).is_err());
        assert!(combine_at_least(span, &[(1, &vec![span; MAX_PINNED_INTERVALS + 1])], 1).is_err());
        assert!(combine(span, &[]).is_err());
        assert!(combine(span, &[&[] as &[(f64, f64)]; MAX_TRACKS + 1]).is_err());
        assert!(combine(span, &[&vec![span; MAX_PINNED_INTERVALS + 1]]).is_err());
        for invalid in [(f64::NAN, 1.0), (0.0, f64::INFINITY), (0.0, 0.0), (2.0, 1.0), (-f64::MAX, f64::MAX)] {
            assert!(combine(invalid, &[&[]]).is_err());
            assert!(combine(span, &[&[invalid]]).is_err());
        }
        for invalid in [&[(-1.0, 0.5), (0.5, 1.0)], &[(0.0, 0.5), (0.25, 0.6)], &[(0.0, 0.1), (0.2, 2.0)]] {
            assert!(combine(span, &[&[], invalid]).is_err());
        }
    }

    #[test]
    fn exhaustively_compare_three_tracks_to_a_discrete_set_oracle() {
        // All 4096 subsets of three tracks over four adjacent unit cells.
        for mask in 0..4096_u16 {
            let tracks: [Vec<_>; 3] =
                std::array::from_fn(|i| (0..4).filter(|j| mask & (1 << (4 * i + j)) != 0).map(|j| (j as f64, j as f64 + 1.0)).collect());
            let t = combine((0.0, 4.0), &tracks.each_ref().map(Vec::as_slice)).unwrap();
            let [a, b, c] = tracks.each_ref().map(Vec::as_slice);
            let (_, two) = combine_at_least((0., 4.), &[(1, a), (2, b), (3, c)], 2).unwrap();
            let (_, repeated) = combine_at_least((0., 4.), &[(1, a), (2, b), (1, c)], 2).unwrap();
            for j in 0..4 {
                let count = (0..3).filter(|i| mask & (1 << (i * 4 + j)) != 0).count();
                let at = f64::from(j) + 0.5;
                for (series, want) in [
                    (&t.any, count > 0),
                    (&t.all, count == 3),
                    (&t.gaps, count == 0),
                    (&two, count >= 2),
                    (&repeated, count >= 2 && mask & (1 << (4 + j)) != 0),
                ] {
                    assert_eq!(series.windows.iter().any(|&(a, b)| a < at && at < b), want);
                }
            }
            assert_eq!(t.gaps.total_seconds + t.any.total_seconds, 240.0);
            assert_eq!(t.gaps.total_ns + t.any.total_ns, t.span_ns);
            for s in [&t.any, &t.all, &t.gaps, &two, &repeated] {
                let ticks = s.windows.iter().map(|(a, b)| ((b - a) as u128) * 60_000_000_000).sum::<u128>();
                assert_eq!(s.total_ns, ticks);
                assert_eq!(s.spans.len(), s.windows.len());
            }
        }
    }
}
