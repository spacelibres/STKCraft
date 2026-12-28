use super::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Capture(Mutex<Vec<serde_json::Value>>);
impl stkcraft_trace::Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
        if fields["function"] == "mathlib::partition::checked_partition" {
            self.0.lock().unwrap().push(fields);
        }
    }
}

#[test]
fn reject_equal_totals_with_overlap_and_omission() {
    let sink = Arc::new(Capture::default());
    let _trace = stkcraft_trace::install(sink.clone());
    let check = |any: &[(i128, i128, u128)], gaps: &[(i128, i128, u128)]| checked_partition(-2, 2, any.iter().copied(), gaps.iter().copied());
    let a = [(-2, 0, 2)];
    let ok = check(&a, &[(0, 2, 2)]).unwrap();
    assert_eq!(ok, Partition { first_covered: true, rows: 2, covered_ns: 2, gap_ns: 2 });
    for gap in [[(-1, 1, 2)], [(1, 3, 2)], [(-2, 0, 2)], [(0, 2, 1)], [(0, 0, 0)], [(0, -1, 1)]] {
        assert_eq!(check(&a, &gap), None);
    }
    assert_eq!(check(&[], &[]), None);
    assert_eq!(check(&[(-2, -1, 1), (-1, 0, 1)], &[(0, 2, 2)]), None);
    assert_eq!(check(&[(1, 2, 1), (-2, 0, 2)], &[(0, 1, 1)]), None);
    assert_eq!(check(&a, &[(0, 2, 2), (2, 3, 1)]), None);
    let logs = sink.0.lock().unwrap();
    assert_eq!(logs[0]["error"], false);
    assert_eq!(logs[0]["input"]["time_scale"], "TAI");
    assert_eq!(logs[0]["output"]["coverage_ns"], "2");
    assert!(logs.iter().skip(1).all(|r| r["error"] == true));
}

// Enumerate two independent subsets of the same eight integer ticks.
// The reference uses their bitwise complement, never the merge procedure.
#[test]
fn every_subset_has_exactly_one_complement() {
    let runs = |mask: u8| {
        let mut spans = Vec::new();
        let mut start = None;
        for i in 0..=8 {
            let tick = i128::from(i) - 4;
            if i < 8 && mask & (1 << i) != 0 {
                start.get_or_insert(tick);
            } else if let Some(a) = start.take() {
                spans.push((a, tick, (tick - a) as u128));
            }
        }
        spans
    };
    let sets: Vec<_> = (0..=255).map(runs).collect();
    for (a, any) in sets.iter().enumerate() {
        for (b, gaps) in sets.iter().enumerate() {
            let result = checked_partition(-4, 4, any.iter().copied(), gaps.iter().copied());
            assert_eq!(result.is_some(), a ^ b == 255, "{a} {b}");
            if let Some(p) = result {
                assert_eq!(p.covered_ns, u128::from(a.count_ones()));
                assert_eq!(p.gap_ns, u128::from(b.count_ones()));
                assert_eq!(p.first_covered, a & 1 != 0);
                assert_eq!(p.rows, any.len() + gaps.len());
            }
        }
    }
}

#[test]
fn signed_extremes_and_row_limits_are_exact() {
    use std::iter::empty;
    assert!(checked_partition(0, 0, empty(), empty()).is_none());
    assert!(checked_partition(1, 0, empty(), empty()).is_none());
    let full = [(i128::MIN, i128::MAX, u128::MAX)].into_iter();
    assert_eq!(checked_partition(i128::MIN, i128::MAX, empty(), full).unwrap().gap_ns, u128::MAX);
    let check = |n: i128, offset: i128| {
        let lane = |k| (k..n).step_by(2).map(|a| (a, a + 1, 1));
        checked_partition(0, n, lane(offset), lane(1 - offset))
    };
    assert_eq!(check(40001, 1).unwrap().rows, 40001);
    assert!(check(40001, 0).is_none());
    assert!(check(40002, 1).is_none());
}
