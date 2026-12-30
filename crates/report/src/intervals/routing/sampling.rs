//! Sample the duration policy on an integer TAI grid. See Ansys STK
//! Strand Analysis, "Strand Analysis Time Samples". Edges refer to complete
//! path windows, not to the individual connections in a path.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrandGrid {
    pub step_ns: u64,
    pub include_edges: bool,
}

#[derive(Debug)]
pub struct StrandSample {
    pub offset_ns: i128,
    pub regular: bool,
    pub edge: bool,
    /// Index into display steps. None means that no path was valid.
    pub step: Option<usize>,
    /// Instantaneous ranking. A valid held path need not rank first.
    pub ranked: Vec<usize>,
}

#[derive(Debug)]
pub struct SampledRoute {
    pub grid: StrandGrid,
    pub origin_ns: i128,
    pub regular_count: usize,
    pub samples: Vec<StrandSample>,
    /// Only selected paths produce display spans. A span may outlive its
    /// original window. valid_until_ns is clipped at that window's end.
    pub steps: Vec<RouteStep>,
    pub spans: Vec<Span>,
    pub valid_until_ns: Vec<i128>,
    /// Presentation in TAI minutes. Use spans for all calculations.
    pub windows: Vec<(f64, f64)>,
    pub valid_ns: u128,
    pub missed_ns: u128,
    pub expired_ns: u128,
}

pub(super) fn evaluate(
    grid: StrandGrid,
    coverage: &Table,
    inputs: &[Series],
    order: DurationOrder,
    rank: impl Fn(i128) -> Vec<(usize, usize, i128)>,
) -> Result<SampledRoute, ReportError> {
    let result = (|| {
        if grid.step_ns == 0 {
            return Err(ReportError::InvalidRequest("sample step must be positive"));
        }
        let invalid = || ReportError::InvalidRequest("inconsistent sampled duration partition");
        let domain = Series::from_windows(vec![coverage.range])?;
        let range = domain.spans.first().ok_or_else(invalid)?;
        let (origin_ns, stop) = (range.start_ns, range.end_ns);
        let count = range.duration_ns.div_ceil(u128::from(grid.step_ns));
        if count > MAX_PINNED_INTERVALS as u128 {
            return Err(ReportError::TooManyRows);
        }
        let regular_count = usize::try_from(count).map_err(|_| ReportError::TooManyRows)?;
        let mut times = BTreeMap::new();
        for i in 0..regular_count {
            let delta = (i as u128).checked_mul(grid.step_ns.into()).ok_or_else(invalid)?;
            let tick = origin_ns.checked_add_unsigned(delta).filter(|t| *t < stop).ok_or_else(invalid)?;
            times.insert(tick, (true, false));
        }
        // Keep coincident edges and grid instants in a single decision. The
        // domain stop is an exclusive sentinel and cannot start a sample.
        for w in inputs.iter().flat_map(|s| &s.spans) {
            for tick in [w.start_ns, w.end_ns] {
                if tick < stop {
                    if let Some(flags) = times.get_mut(&tick) {
                        flags.1 = true;
                    } else if grid.include_edges {
                        if times.len() >= MAX_PINNED_INTERVALS {
                            return Err(ReportError::TooManyRows);
                        }
                        times.insert(tick, (false, true));
                    }
                }
            }
        }
        let mut steps = Vec::new();
        let mut samples = Vec::with_capacity(times.len());
        let mut held: Option<(usize, i128, i128)> = None;
        let mut spans = Vec::new();
        let mut valid_until_ns = Vec::new();
        let mut windows = Vec::new();
        let mut shown = 0;
        let mut valid_ns = 0;
        let mut times = times.into_iter().peekable();
        while let Some((offset_ns, (regular, edge))) = times.next() {
            let next = times.peek().map_or(stop, |p| p.0);
            let live = rank(offset_ns);
            let ranked: Vec<_> = live.iter().map(|v| v.0).collect();
            if held.is_none_or(|(_, _, end)| end <= offset_ns) {
                let handover = held.is_some_and(|(_, _, end)| end == offset_ns);
                held = live.first().map(|&(strand, window, end)| {
                    let step = steps.len();
                    steps.push(RouteStep { strand, window, ranked: ranked.clone(), handover });
                    (step, offset_ns, end)
                });
            }
            samples.push(StrandSample { offset_ns, regular, edge, step: held.map(|v| v.0), ranked });
            if let Some((_, start_ns, end)) = held
                && (end <= next || next == stop)
            {
                let (duration_ns, total) = accumulate_interval_ns(shown, start_ns, next).ok_or_else(invalid)?;
                shown = total;
                let until = end.min(next);
                valid_ns = accumulate_interval_ns(valid_ns, start_ns, until).ok_or_else(invalid)?.1;
                valid_until_ns.push(until);
                spans.push(Span { start_ns, end_ns: next, duration_ns });
                windows.push((start_ns as f64 / 60e9, next as f64 / 60e9));
            }
        }
        let expired_ns = shown.checked_sub(valid_ns).ok_or_else(invalid)?;
        let missed_ns = coverage.any.total_ns.checked_sub(valid_ns).ok_or_else(invalid)?;
        if spans.len() != steps.len() || shown > coverage.span_ns || grid.include_edges && (expired_ns != 0 || missed_ns != 0) {
            return Err(invalid());
        }
        Ok(SampledRoute { grid, origin_ns, regular_count, samples, steps, spans, valid_until_ns, windows, valid_ns, missed_ns, expired_ns })
    })();
    function_result("report::intervals::sampling::evaluate", || {
        json!({
            "input":{"time_scale":"TAI","order":format!("{order:?}"),"strands":inputs.len(),"step_ns":grid.step_ns.to_string(),"edges":grid.include_edges},
            "output":result.as_ref().ok().map(|s|json!({"samples":s.samples.len(),"segments":s.steps.len(),"missed_ns":s.missed_ns.to_string(),"expired_ns":s.expired_ns.to_string()})),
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
    fn holding_one_window_does_not_bridge_a_reacquisition_or_preempt_it() {
        let minute = 60_000_000_000u64;
        let strands: &[&[(f64, f64)]] = &[&[(-2., 0.), (0.5, 3.)], &[(-1., 4.)]];
        let grid = StrandGrid { step_ns: 3 * minute, include_edges: false };
        let s = analyze_duration((-2., 5.), strands, Longest, Some(grid)).unwrap().sampling.unwrap();
        assert_eq!(s.windows, [(-2., 1.), (1., 4.)]);
        assert_eq!(s.samples.iter().map(|s| s.step).collect::<Vec<_>>(), [Some(0), Some(1), None]);
        assert_eq!(s.steps[1].strand, 1);
        assert!(!s.steps[1].handover);
        assert_eq!((s.expired_ns, s.missed_ns), (minute.into(), minute.into()));
        let s = analyze_duration((-2., 5.), strands, Longest, Some(StrandGrid { include_edges: true, ..grid })).unwrap().sampling.unwrap();
        assert_eq!(s.windows, [(-2., 0.), (0., 4.)]);
        assert_eq!(s.samples[1].ranked, [1, 0]);
        assert_eq!(s.samples[1].step, Some(0));
        assert!(s.samples[0].edge && s.samples[0].regular && !s.samples[1].regular);
        assert_eq!(s.samples.len(), 7);
        assert!(s.steps[1].handover);
    }

    #[test]
    fn single_tick_clips_empty_grids_and_merged_sample_budget() {
        let tick = 1.0 / 60e9;
        let run = |end, step_ns, include_edges| {
            analyze_duration((0., end * tick), &[&[(tick, 2. * tick)]], Shortest, Some(StrandGrid { step_ns, include_edges }))
        };
        let s = run(3., u64::MAX, false).unwrap().sampling.unwrap();
        assert_eq!((s.missed_ns, s.expired_ns), (1, 0));
        assert!(s.steps.is_empty());
        let s = run(3., 2, true).unwrap().sampling.unwrap();
        assert_eq!(s.samples.len(), 3);
        assert_eq!(s.valid_ns, 1);
        assert!(s.samples[2].regular && s.samples[2].edge && s.samples[2].step.is_none());
        assert!(run(4., 0, true).is_err());
        assert!(run(20_001., 1, false).is_err());
        assert!(run(40_000., 2, true).is_err());
        assert_eq!(run(40_000., 2, false).unwrap().sampling.unwrap().regular_count, 20_000);
    }

    #[test]
    fn every_three_path_four_tick_mask_matches_discrete_selection_and_edge_replay() {
        let tick = 1.0 / 60e9;
        for mask in 0u32..4096 {
            let mut paths = [Vec::<(f64, f64)>::new(), Vec::new(), Vec::new()];
            for (id, path) in paths.iter_mut().enumerate() {
                for t in 0..4 {
                    if mask & (1 << (id * 4 + t)) == 0 {
                        continue;
                    }
                    let (l, r) = (t as f64 * tick, (t + 1) as f64 * tick);
                    if let Some(last) = path.last_mut().filter(|w| w.1 == l) {
                        last.1 = r;
                    } else {
                        path.push((l, r));
                    }
                }
            }
            for order in [Longest, Shortest] {
                for include_edges in [false, true] {
                    let route = analyze_duration(
                        (0., 4. * tick),
                        &paths.each_ref().map(Vec::as_slice),
                        order,
                        Some(StrandGrid { step_ns: 2, include_edges }),
                    )
                    .unwrap();
                    let view = route.sampling.unwrap();
                    let mut held = None;
                    let (mut valid, mut stale, mut missing) = (0, 0, 0);
                    for t in 0..4 {
                        let active = |id: usize, slot: usize| slot < 4 && mask & (1 << (id * 4 + slot)) != 0;
                        let mut available = Vec::new();
                        for id in 0..3 {
                            if active(id, t) {
                                let end = (t + 1..=4).find(|&h| !active(id, h)).unwrap();
                                available.push((if order == Longest { 4 - end } else { end }, id, end));
                            }
                        }
                        available.sort_unstable();
                        if (include_edges || t % 2 == 0) && held.is_none_or(|(_, end)| end <= t) {
                            held = available.first().map(|&(_, id, end)| (id, end));
                        }
                        let displayed =
                            view.spans.iter().position(|s| s.start_ns <= t as i128 && (t as i128) < s.end_ns).map(|i| view.steps[i].strand);
                        assert_eq!(displayed, held.map(|v| v.0));
                        let ok = held.is_some_and(|(_, end)| t < end);
                        valid += u128::from(ok);
                        missing += u128::from(!ok && !available.is_empty());
                        stale += u128::from(!ok && held.is_some());
                    }
                    assert_eq!((view.valid_ns, view.missed_ns, view.expired_ns), (valid, missing, stale));
                    if include_edges {
                        assert_eq!(view.spans, route.service.spans);
                        assert_eq!(view.steps.iter().map(|s| s.strand).collect::<Vec<_>>(), route.steps.iter().map(|s| s.strand).collect::<Vec<_>>());
                    }
                }
            }
        }
    }
}
