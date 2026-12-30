//! Lighting changes on the continuous TAI axis. Each retained interval has
//! at least two distinct observed instants. Discovery is sampling-limited.
use super::{AccessError, BoundaryTiming, MAX_SAMPLES, WindowTiming};
use stkcraft_mathlib::formulas::access::{bracket_bounds_ns, window_duration_ns};
use stkcraft_modules::access::{DISCOVERY_LIMIT_S, MAX_WINDOWS};
pub use stkcraft_modules::propagation::lunisolar::Lighting;
use stkcraft_scenario::AccessSettings;
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
    pub state: Lighting,
    pub timing: WindowTiming,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    pub intervals: Vec<Interval>,
    pub evaluations: u64,
    pub refinements: u64,
    pub discovery_step_ns: i128,
    pub tolerance_ns: i128,
}

fn append(intervals: &mut Vec<Interval>, state: Lighting, start: BoundaryTiming, stop: BoundaryTiming) -> Result<(), AccessError> {
    let result = (|| {
        if intervals.len() >= MAX_WINDOWS {
            return Err(AccessError::TooManySamples);
        }
        let ticks = |b: BoundaryTiming| [b.lower, b.estimate, b.upper].map(|v| v.tai_nanoseconds());
        let [minimum_ns, estimate_ns, maximum_ns] =
            window_duration_ns(ticks(start), ticks(stop)).ok_or(AccessError::InvalidRequest("lighting phase has no distinct observed endpoints"))?;
        intervals.push(Interval { state, timing: WindowTiming { start, stop, minimum_ns, estimate_ns, maximum_ns } });
        Ok(())
    })();
    function_result("access::lighting::append", || {
        json!({"input":{"state":state,"start_tai":start.estimate.parts().ok(),
        "stop_tai":stop.estimate.parts().ok()},"output":{"count":intervals.len()},"error":result.is_err()})
    });
    result
}

/// Find sampled changes and retain a disjoint bracket for every transition.
/// A jump between full light and total shadow must resolve a partial phase.
/// Equal endpoint states do not exclude shorter events within the grid cell.
pub fn solve(
    start: Epoch,
    stop: Epoch,
    settings: AccessSettings,
    mut resolve: impl FnMut(Epoch) -> Result<Lighting, AccessError>,
) -> Result<Solution, AccessError> {
    let mut evaluations = 0;
    let mut refinements = 0;
    let result = (|| {
        settings.validate()?;
        let invalid = || AccessError::InvalidRequest("invalid TAI lighting grid");
        let ns = |s| TimeSpan::from_seconds_f64(s).map(|v| v.as_nanoseconds()).map_err(|_| invalid());
        let step = ns(settings.step_seconds.min(DISCOVERY_LIMIT_S))?;
        let tolerance = ns(settings.tolerance_seconds)?;
        let span = stop.duration_since(start).map_err(|_| invalid())?.as_nanoseconds();
        if span <= 0 || step <= 0 || tolerance <= 0 {
            return Err(invalid());
        }
        if (span - 1) / step + 2 > i128::from(MAX_SAMPLES) {
            return Err(AccessError::TooManySamples);
        }
        let clip = |t| BoundaryTiming { lower: t, estimate: t, upper: t, width_ns: 0, radius_ns: None };
        let mut probe = |t| {
            if evaluations >= MAX_SAMPLES {
                return Err(AccessError::TooManySamples);
            }
            evaluations += 1;
            resolve(t)
        };
        let mut intervals = Vec::new();
        let mut open = clip(start);
        let mut left = (start, probe(start)?);
        let final_state = probe(stop)?;
        let mut pending = Vec::new();
        while left.0 < stop {
            let remaining = stop.duration_since(left.0).map_err(|_| invalid())?.as_nanoseconds();
            let end = left.0.checked_add(TimeSpan::from_nanoseconds(step.min(remaining))).map_err(|_| invalid())?;
            let right = (end, if end == stop { final_state } else { probe(end)? });
            pending.push((left, right));
            // Process earlier halves first. Every split halves a positive
            // integer interval of at most 60 s, also bounded by MAX_SAMPLES.
            while let Some(((lo, before), (hi, after))) = pending.pop() {
                if before == after {
                    continue;
                }
                let a = lo.tai_nanoseconds();
                let b = hi.tai_nanoseconds();
                let mid = a + (b - a) / 2;
                let t = Epoch::from_tai_nanoseconds(mid);
                let (width_ns, radius) = bracket_bounds_ns(a, mid, b).ok_or_else(invalid)?;
                let adjacent = before == Lighting::Penumbra || after == Lighting::Penumbra;
                // A shared witness alone cannot establish a positive duration.
                // Refine again beside an analysis clip or the preceding contact.
                if adjacent && width_ns <= tolerance as u128 && lo > open.upper && hi < stop {
                    let boundary = BoundaryTiming { lower: lo, estimate: t, upper: hi, width_ns, radius_ns: Some(radius) };
                    append(&mut intervals, before, open, boundary)?;
                    open = boundary;
                    continue;
                }
                if t <= lo || t >= hi || pending.len() >= 64 {
                    return Err(AccessError::InvalidRequest("unresolved lighting transition at nanosecond resolution"));
                }
                let sample = (t, probe(t)?);
                refinements += 1;
                pending.push((sample, (hi, after)));
                pending.push(((lo, before), sample));
            }
            left = right;
        }
        append(&mut intervals, final_state, open, clip(stop))?;
        Ok(Solution { intervals, evaluations, refinements, discovery_step_ns: step, tolerance_ns: tolerance })
    })();
    function_result("access::lighting::solve", || {
        json!({"input":{"start_tai":start.parts().ok(),"stop_tai":stop.parts().ok(),
        "step_s":settings.step_seconds,"tolerance_s":settings.tolerance_seconds},
        "output":{"intervals":result.as_ref().ok().map(|v|v.intervals.len()),"evaluations":evaluations,"refinements":refinements},"error":result.is_err()})
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lighting::*;
    const S: i128 = 1_000_000_000;

    #[test]
    fn recovers_both_partial_phases_even_under_coarse_steps() {
        for direction in [-1, 1] {
            let origin = direction * 630_000_000 * S;
            let epoch = |offset| Epoch::from_tai_nanoseconds(origin + offset);
            let exact = [42 * S + 1, 43 * S + 2, 92 * S + 3, 93 * S + 4];
            let classify = |t: Epoch| {
                let i = exact.partition_point(|edge| epoch(*edge) <= t);
                Ok([Sunlight, Penumbra, Umbra, Penumbra, Sunlight][i])
            };
            for tol in [0.001, 1., 60.] {
                let settings = AccessSettings { step_seconds: 90., tolerance_seconds: tol };
                let result = solve(epoch(0), epoch(120 * S), settings, classify).unwrap();
                assert_eq!(result.discovery_step_ns, 60 * S);
                assert_eq!(result.intervals.iter().map(|i| i.state).collect::<Vec<_>>(), [Sunlight, Penumbra, Umbra, Penumbra, Sunlight]);
                for (pair, edge) in result.intervals.windows(2).zip(exact) {
                    let b = pair[0].timing.stop;
                    assert_eq!(pair[1].timing.start, b);
                    assert!(b.lower < epoch(edge) && epoch(edge) <= b.upper);
                    assert!(b.width_ns <= result.tolerance_ns as u128);
                }
                assert_eq!(result.intervals.iter().map(|i| i.timing.estimate_ns).sum::<u128>(), 120 * S as u128);
                assert_eq!(result, solve(epoch(0), epoch(120 * S), settings, classify).unwrap());
                let clipped = solve(epoch(50 * S), epoch(116 * S), settings, classify).unwrap();
                assert_eq!(clipped.intervals.iter().map(|i| i.state).collect::<Vec<_>>(), [Umbra, Penumbra, Sunlight]);
                assert_eq!(clipped.intervals[0].timing.start.radius_ns, None);
            }
        }
    }

    #[test]
    fn rejects_invalid_budget_dependency_gaps_and_unresolved_jumps() {
        let t = Epoch::from_tai_nanoseconds;
        let settings = AccessSettings::default();
        assert!(solve(t(0), t(0), settings, |_| Ok(Sunlight)).is_err());
        assert!(solve(t(0), t(1), AccessSettings { step_seconds: f64::NAN, ..settings }, |_| Ok(Umbra)).is_err());
        assert!(matches!(solve(t(0), t(60 * S * i128::from(MAX_SAMPLES)), settings, |_| panic!()), Err(AccessError::TooManySamples)));
        assert!(solve(t(0), t(120 * S), settings, |x| if x == t(60 * S) { Err(AccessError::InvalidRequest("gap")) } else { Ok(Umbra) }).is_err());
        assert!(solve(t(0), t(60 * S), settings, |x| Ok(if x < t(30 * S) { Sunlight } else { Umbra })).is_err());
        let one = solve(t(-1), t(0), settings, |_| Ok(Penumbra)).unwrap();
        assert_eq!(one.intervals[0].timing.estimate_ns, 1);
        let b = one.intervals[0].timing.start;
        assert!(append(&mut vec![], Umbra, b, b).is_err());
    }
}
