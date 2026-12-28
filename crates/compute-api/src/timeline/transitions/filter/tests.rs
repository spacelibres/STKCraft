use super::*;

#[test]
fn parse_bounds_and_preserve_original_ordinals() {
    let parse = DurationFilter::from_params;
    assert_eq!(parse(&json!({})), Ok(None));
    assert_eq!(parse(&json!({"minimumDurationNs":"0"})), Ok(DurationFilter::new(Some(0), None)));
    assert_eq!(parse(&json!({"maximumDurationNs":u128::MAX.to_string()})), Ok(DurationFilter::new(None, Some(u128::MAX))));
    assert!(DurationFilter::new(None, None).is_none());
    assert!(DurationFilter::new(Some(5), Some(4)).is_none());
    for bad in [
        json!(0),
        Value::Null,
        json!(true),
        json!(""),
        json!("0.0"),
        json!("1e3"),
        json!("001"),
        json!(" 1"),
        json!("+1"),
        json!("-1"),
        json!("１"),
        json!("9".repeat(39)),
        json!("1".repeat(40)),
    ] {
        for key in ["minimumDurationNs", "maximumDurationNs"] {
            assert!(parse(&json!({(key):bad})).is_err());
        }
    }
    let filter = DurationFilter::new(Some(2), Some(3)).unwrap();
    assert_eq!(
        filter.select([(-6, -5), (-5, -3), (-3, 0), (0, 4), (4, 6)]),
        Some(Selected { original_count: 5, numbers: vec![2, 3, 5], total_ns: 7 })
    );
    assert!(filter.select([(0, 1), (0, 2)]).is_none());
    assert!(filter.select([(0, 0)]).is_none());
    assert!(filter.select([(1, 0)]).is_none());
    assert!(filter.select((0..).map(|i| (i, i + 1))).is_none());
    let full = DurationFilter::new(Some(u128::MAX), None).unwrap();
    assert_eq!(full.select([(i128::MIN, i128::MAX)]).unwrap().total_ns, u128::MAX);
    let exact = DurationFilter::new(Some(2), Some(2)).unwrap();
    assert_eq!(exact.select([(0, 1), (1, 3), (3, 6)]).unwrap().numbers, [2]);
    assert_eq!(exact.select([]).unwrap().original_count, 0);
}
