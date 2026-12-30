//! Duration routing over complete strand windows. See Ansys STK 13,
//! Strand Analysis, Duration (https://help.agi.com/stk/Content/chains/chain_optimalpath.htm).
//! Preserve the exact schedule even when requesting a sampled display.
use super::*;

mod sampling;
pub use sampling::{SampledRoute, StrandGrid, StrandSample};

/// Rank the remaining part of the current window at the decision epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationOrder {
    Longest,
    Shortest,
}

#[derive(Debug)]
pub struct RouteStep {
    /// Zero-based input and window indices. Each input contains maximal windows.
    pub strand: usize,
    pub window: usize,
    /// All currently available strands, best first. Ties keep input order.
    pub ranked: Vec<usize>,
    /// True only for an uninterrupted change of strand, never a restart after a gap.
    pub handover: bool,
}

#[derive(Debug)]
pub struct DurationRoute {
    pub order: DurationOrder,
    pub coverage: Table,
    /// One span per decision. A handover splits an otherwise continuous span.
    pub service: Series,
    pub steps: Vec<RouteStep>,
    pub handovers: usize,
    /// Optional sample-and-hold display. Never substitute its spans for service.
    pub sampling: Option<SampledRoute>,
}

/// Hold each selected strand to loss of access. A newly available strand
/// cannot preempt a valid choice. Each input is a complete path's series
/// of maximal half-open access intervals in TAI minutes from one epoch.
/// Use the ordinary interval sweep to normalize touching runs first.
///
/// With no switching cost, the longest choice minimizes the number of
/// steps on each connected component (Stkcraft.duration_routing). This
/// statement assumes the supplied access windows and instantaneous switches.
pub fn route_by_duration(range: (f64, f64), strands: &[&[(f64, f64)]], order: DurationOrder) -> Result<DurationRoute, ReportError> {
    let result = analyze_duration(range, strands, order, None);
    function_result("report::intervals::route_by_duration", || {
        json!({
            "input":{"range_min":[range.0,range.1],"time_scale":"TAI","strands":strands.len(),"order":format!("{order:?}")},
            "output":result.as_ref().ok().map(|r|json!({"segments":r.steps.len(),"handovers":r.handovers,"total_ns":r.service.total_ns.to_string()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Evaluate the boundary schedule and optional sample-and-hold schedule on
/// the same validated inputs. The grid origin is the analysis range start.
pub fn analyze_duration(
    range: (f64, f64),
    strands: &[&[(f64, f64)]],
    order: DurationOrder,
    grid: Option<StrandGrid>,
) -> Result<DurationRoute, ReportError> {
    let result = (|| {
        // The sweep checks finite endpoints, ordering, total window budget
        // and collisions at the common nanosecond resolution before copying.
        let coverage = combine(range, strands)?;
        let mut inputs = Vec::with_capacity(strands.len());
        for &strand in strands {
            if strand.windows(2).any(|p| p.first().zip(p.last()).is_some_and(|(a, b)| a.1 == b.0)) {
                return Err(ReportError::InvalidRequest("merge touching windows within a strand"));
            }
            inputs.push(Series::from_windows(strand.to_vec())?);
        }
        let invalid = || ReportError::InvalidRequest("inconsistent duration routing partition");
        // A single ranking rule applies to decisions at boundaries and at
        // samples. A newly opened window cannot prolong an earlier one.
        let rank = |now: i128| {
            let mut live = Vec::with_capacity(inputs.len());
            for (i, series) in inputs.iter().enumerate() {
                let index = series.spans.partition_point(|w| w.end_ns <= now);
                if let Some(w) = series.spans.get(index).filter(|w| w.start_ns <= now) {
                    live.push((i, index, w.end_ns));
                }
            }
            // Compare signed end ticks directly, avoiding a difference overflow.
            live.sort_unstable_by(|a, b| {
                match order {
                    DurationOrder::Longest => b.2.cmp(&a.2),
                    DurationOrder::Shortest => a.2.cmp(&b.2),
                }
                .then_with(|| a.0.cmp(&b.0))
            });
            live
        };
        let mut steps = Vec::new();
        let mut windows = Vec::new();
        let mut handovers = 0;
        for (&(start, _), whole) in coverage.any.windows.iter().zip(&coverage.any.spans) {
            let (mut now, mut minutes) = (whole.start_ns, start);
            while now < whole.end_ns {
                // Each decision exhausts one distinct window. Never loop on
                // untrusted clock data if the sweep and the cursors disagree.
                if steps.len() >= MAX_PINNED_INTERVALS {
                    return Err(ReportError::TooManyRows);
                }
                let live = rank(now);
                let &(strand, window, end) = live.first().ok_or_else(invalid)?;
                if end <= now || end > whole.end_ns {
                    return Err(invalid());
                }
                let stop = inputs.get(strand).and_then(|s| s.windows.get(window)).ok_or_else(invalid)?.1;
                let handover = now != whole.start_ns;
                handovers += usize::from(handover);
                steps.push(RouteStep { strand, window, ranked: live.into_iter().map(|v| v.0).collect(), handover });
                windows.push((minutes, stop));
                (now, minutes) = (end, stop);
            }
        }
        let service = Series::from_windows(windows)?;
        if service.total_ns != coverage.any.total_ns || service.windows.len() != steps.len() {
            return Err(invalid());
        }
        let sampling = grid.map(|g| sampling::evaluate(g, &coverage, &inputs, order, rank)).transpose()?;
        Ok(DurationRoute { order, coverage, service, steps, handovers, sampling })
    })();
    function_result("report::intervals::analyze_duration", || {
        json!({
            "input":{"range_min":[range.0,range.1],"time_scale":"TAI","strands":strands.len(),"order":format!("{order:?}"),"sample_step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":result.as_ref().ok().map(|r|json!({"segments":r.steps.len(),"handovers":r.handovers,"total_ns":r.service.total_ns.to_string()})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use DurationOrder::*;

    #[test]
    fn routing_is_nonpreemptive_and_separates_handover_from_reconnection() {
        let a = [(-5., 1.), (4., 7.), (9., 10.)];
        let b = [(-5., 0.), (1., 7.)];
        let c = [(-4., 2.), (5., 8.)];
        let edges = [&a[..], &b[..], &c[..]];
        let long = route_by_duration((-6., 11.), &edges, Longest).unwrap();
        let short = route_by_duration((-6., 11.), &edges, Shortest).unwrap();
        assert_eq!(long.service.windows, [(-5., 1.), (1., 7.), (7., 8.), (9., 10.)]);
        assert_eq!(long.steps.iter().map(|s| s.strand).collect::<Vec<_>>(), [0, 1, 2, 0]);
        assert_eq!(long.steps[1].ranked, [1, 2]);
        assert_eq!(long.steps[1].window, 1);
        assert_eq!(long.steps.iter().map(|s| s.handover).collect::<Vec<_>>(), [false, true, true, false]);
        assert_eq!(long.handovers, 2);
        assert_eq!(short.service.windows, [(-5., 0.), (0., 1.), (1., 2.), (2., 7.), (7., 8.), (9., 10.)]);
        assert_eq!(short.steps[1].ranked, [0, 2]);
        assert_eq!(short.handovers, 4);
        assert_eq!(short.service.total_ns, long.service.total_ns);
        assert_eq!(long.coverage.gaps.windows, [(-6., -5.), (8., 9.), (10., 11.)]);
    }

    #[test]
    fn duration_ties_and_single_ticks_are_deterministic_and_bad_inputs_are_rejected() {
        for order in [Longest, Shortest] {
            let ns = 1.0 / 60e9;
            let one = [(-ns, 0.)];
            let later = [(0., ns)];
            let route = route_by_duration((-ns, ns), &[&one, &one, &later], order).unwrap();
            assert_eq!(route.service.total_ns, 2);
            assert_eq!(route.steps[0].strand, 0);
            assert_eq!(route.steps[0].ranked, [0, 1]);
            assert_eq!(route.steps[1].ranked, [2]);
            assert_eq!(route.handovers, 1);
            let empty = route_by_duration((-1., 1.), &[&[], &[]], order).unwrap();
            assert!(empty.steps.is_empty() && empty.service.windows.is_empty());
            for bad in [&[(0., 1.), (1., 2.)][..], &[(1., 2.), (0., 1.)], &[(0., 1e-30)], &[(0., f64::NAN)], &[(1., 3.)]] {
                assert!(route_by_duration((0., 2.), &[bad], order).is_err());
            }
            assert!(route_by_duration((0., 2.), &[], order).is_err());
            assert!(route_by_duration((0., 2.), &[&[][..]; MAX_TRACKS + 1], order).is_err());
            assert!(route_by_duration((0., 2.), &[&[(0., 1.)], &[(1. + 1e-14, 2.)]], order).is_err());
        }
    }

    #[test]
    fn longest_is_minimal_against_all_assignments_of_three_routes_on_four_ticks() {
        // Independent per-tick dynamic program permits early handovers.
        // Each state counts starts and switches ending on this strand.
        for mask in 0u32..4096 {
            let available = |i: usize, t: usize| mask & (1 << (4 * i + t)) != 0;
            let mut best = [0usize; 3];
            let mut active = false;
            let mut inputs = [Vec::<(f64, f64)>::new(), Vec::new(), Vec::new()];
            for t in 0..4 {
                let least = *best.iter().min().unwrap();
                let mut cost = [99; 3];
                for (i, row) in inputs.iter_mut().enumerate() {
                    if available(i, t) {
                        cost[i] = if active { best[i].min(least + 1) } else { least + 1 };
                        if let Some(last) = row.last_mut().filter(|x| x.1 == t as f64) {
                            last.1 += 1.;
                        } else {
                            row.push((t as f64, t as f64 + 1.));
                        }
                    }
                }
                active = cost != [99; 3];
                best = if active { cost } else { [least; 3] };
            }
            let rows = inputs.each_ref().map(Vec::as_slice);
            for order in [Longest, Shortest] {
                let r = route_by_duration((0., 4.), &rows, order).unwrap();
                if order == Longest {
                    assert_eq!(r.steps.len(), *best.iter().min().unwrap(), "{mask}");
                }
                for t in 0..4 {
                    let picked = r.service.windows.iter().position(|&(a, b)| a <= t as f64 && (t as f64) < b);
                    assert_eq!(picked.is_some(), (0..3).any(|i| available(i, t)));
                    if let Some(k) = picked {
                        assert!(available(r.steps[k].strand, t));
                    }
                }
                for (&(a, b), step) in r.service.windows.iter().zip(&r.steps) {
                    let mut candidates = Vec::new();
                    for i in 0..3 {
                        let mut stop = a as usize;
                        while stop < 4 && available(i, stop) {
                            stop += 1;
                        }
                        if stop > a as usize {
                            candidates.push((if order == Longest { 4 - stop } else { stop }, i));
                        }
                    }
                    candidates.sort();
                    assert_eq!(step.ranked, candidates.iter().map(|p| p.1).collect::<Vec<_>>());
                    assert_eq!(step.strand, candidates[0].1);
                    assert_eq!(b, inputs[step.strand][step.window].1);
                }
            }
        }
    }
}
