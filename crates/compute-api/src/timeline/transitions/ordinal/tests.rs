use super::*;
use IntervalEnd::{First, Last};

#[test]
fn typed_counts_and_complete_lane_validation() {
    let parse = IntervalLimit::from_params;
    assert_eq!(parse(&json!({})), Ok(None));
    for (key, end) in [("firstIntervals", First), ("lastIntervals", Last)] {
        for n in [1, MAX_INTERVALS] {
            assert_eq!(parse(&json!({(key):n})), Ok(IntervalLimit::new(end, n)));
        }
        for bad in [json!(0), json!(MAX_INTERVALS + 1), json!(u64::MAX), json!(-1), json!(1.0), json!(true), json!("1"), Value::Null] {
            assert!(parse(&json!({(key):bad})).is_err());
        }
    }
    assert!(parse(&json!({"firstIntervals":1,"lastIntervals":1})).is_err());
    let one = IntervalLimit::new(First, 1).unwrap();
    assert_eq!(one.select([], None).unwrap().total_ns, 0);
    // Structural rejection tests only. Never use a short prefix to hide a bad suffix.
    for bad in [[(0, 1), (1, 1)], [(0, 1), (0, 2)], [(0, 1), (3, 2)]] {
        assert!(one.select(bad, None).is_none());
    }
    let rows = (0_i128..).map(|i| (i, i + 1));
    assert!(one.select(rows.clone(), None).is_none());
    let last = IntervalLimit::new(Last, 1).unwrap();
    let tail = last.select(rows.take(MAX_INTERVALS), None).unwrap();
    assert_eq!(tail.numbers, [MAX_INTERVALS]);
    assert_eq!(tail.eligible_count, MAX_INTERVALS);
    assert_eq!(tail.total_ns, 1);
}

#[test]
fn touching_rows_stay_distinct_and_tail_stays_chronological() {
    // Boundary properties of the integer model, not accuracy measurements.
    let rows = [(-9, -6), (-6, -5), (-5, -1), (-1, 0), (0, 5)];
    let filter = DurationFilter::new(Some(3), None);
    let first = IntervalLimit::new(First, 2).unwrap().select(rows, filter).unwrap();
    let last = IntervalLimit::new(Last, 2).unwrap().select(rows, filter).unwrap();
    assert_eq!(first, OrdinalSelection { original_count: 5, eligible_count: 3, numbers: vec![1, 3], total_ns: 7 });
    assert_eq!(last, OrdinalSelection { original_count: 5, eligible_count: 3, numbers: vec![3, 5], total_ns: 9 });
    assert_eq!(IntervalLimit::new(Last, 8).unwrap().select(rows, filter).unwrap().numbers, [1, 3, 5]);
}
