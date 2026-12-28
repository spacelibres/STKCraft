//! Reference rows come from the split TAI event estimates and independent
//! interval membership test in the parent module. No production extrema or
//! accumulation results are used to choose the expected rows.
use super::*;
use stkcraft_compute_api::timeline::{durations::Series, transitions::extrema::IntervalSummary};

pub(super) fn verify(series: &Series, rows: &[(i128, i128)]) -> IntervalSummary {
    let result = IntervalSummary::from_intervals(series.spans.iter().map(|s| (s.start_ns, s.stop_ns))).unwrap();
    let wire = result.as_json();
    verify_adjacent(series, rows, result);
    assert_eq!(result.count, rows.len());
    assert_eq!(wire["count"], rows.len());
    let total: i128 = rows.iter().map(|(a, b)| b - a).sum();
    assert_eq!(result.total_ns, u128::try_from(total).unwrap());
    assert_eq!(wire["totalNs"], total.to_string());
    if rows.is_empty() {
        assert!(result.extrema.is_none());
        for name in ["span", "shortest", "longest"] {
            assert_eq!(wire.get(name), Some(&Value::Null));
        }
    } else {
        let e = result.extrema.unwrap();
        let first = rows[0].0;
        let last = rows.last().unwrap().1;
        let gaps: i128 = rows.windows(2).map(|pair| pair[1].0 - pair[0].1).sum();
        assert_eq!(e.span.start_ns, first);
        assert_eq!(e.span.stop_ns, last);
        assert_eq!(e.span.width_ns, (last - first) as u128);
        assert_eq!(wire["span"], json!({"startOffsetNs":first.to_string(),"stopOffsetNs":last.to_string(),"durationNs":(last-first).to_string()}));
        assert_eq!(wire["interiorGapNs"], gaps.to_string());
        assert_eq!(e.interior_gap_ns, gaps as u128);
        let mut by_width = rows.iter().map(|(a, b)| b - a).collect::<Vec<_>>();
        by_width.sort_unstable();
        for (name, pick, w) in [("shortest", e.shortest, by_width[0]), ("longest", e.longest, *by_width.last().unwrap())] {
            let i = rows.iter().position(|(a, b)| b - a == w).unwrap();
            assert_eq!(pick.number, i + 1);
            assert_eq!((pick.span.start_ns, pick.span.stop_ns), rows[i]);
            assert_eq!(pick.span.width_ns, w as u128);
            assert_eq!(
                wire[name],
                json!({"number":i+1,"startOffsetNs":rows[i].0.to_string(),"stopOffsetNs":rows[i].1.to_string(),"durationNs":w.to_string()})
            );
        }
        let invalid = rows.iter().copied().chain(rows.iter().copied());
        assert!(IntervalSummary::from_intervals(invalid).is_none());
    }
    result
}

fn verify_adjacent(series: &Series, rows: &[(i128, i128)], intervals: IntervalSummary) {
    use stkcraft_compute_api::timeline::transitions::gap_extrema::GapSummary;
    let stats = GapSummary::from_intervals(series.spans.iter().map(|s| (s.start_ns, s.stop_ns))).unwrap();
    let mut candidates = rows
        .windows(2)
        .enumerate()
        .filter_map(|(i, w)| {
            let (a, b) = (w[0].1, w[1].0);
            (a < b).then_some((b - a, i + 1, i + 2, a, b))
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    let sum = candidates.iter().map(|r| r.0).sum::<i128>();
    assert_eq!(stats.total_ns, u128::try_from(sum).unwrap());
    assert_eq!(stats.total_ns, intervals.extrema.map_or(0, |e| e.interior_gap_ns));
    assert_eq!((stats.interval_count, stats.count), (rows.len(), candidates.len()));
    let wire = stats.as_json();
    if let (Some(first), Some(last)) = (candidates.first(), candidates.last()) {
        let longest = candidates.iter().find(|g| g.0 == last.0).unwrap();
        for (key, (width, before, after, a, b)) in [("longest", longest), ("shortest", first)] {
            assert_eq!(
                wire[key],
                json!({"before":before,"after":after,"startOffsetNs":a.to_string(),"stopOffsetNs":b.to_string(),"durationNs":width.to_string()})
            );
        }
    } else {
        assert_eq!(stats.extrema, None);
        assert_eq!(wire.get("longest"), Some(&Value::Null));
        assert_eq!(wire.get("shortest"), Some(&Value::Null));
    }
}
