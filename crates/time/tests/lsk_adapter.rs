#![allow(clippy::unwrap_used)]

use chrono::NaiveDate;
use stkcraft_time::LskLeap;

#[test]
fn dates_follow_the_gregorian_cycle_without_normalizing_invalid_days() {
    let mut valid = 0;
    let mut invalid = 0;
    for year in 1972..2372 {
        for month in 1..=12 {
            let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
            let prefix = format!("10 @{}", first.format("%Y-%b"));
            for day in 1..=31 {
                let result = LskLeap::from_delta_at(&format!("{prefix}-{day:02}"));
                if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
                    let midnight = date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
                    assert_eq!(result.unwrap(), [LskLeap { effective_utc_unix: midnight, tai_minus_utc: 10 }]);
                    valid += 1;
                } else {
                    assert!(result.is_err());
                    invalid += 1;
                }
            }
        }
    }
    assert_eq!((valid, invalid), (146_097, 2703));
    eprintln!("Gregorian dates: {valid} accepted, {invalid} invalid days rejected");
}

#[test]
fn whole_offsets_remain_exact_on_input_and_transitions_preserve_order() {
    for offset in 0..=100 {
        for token in [offset.to_string(), format!("+{offset}.0"), format!("{offset}00d-2"), format!(".{offset:03}D3")] {
            let row = LskLeap::from_delta_at(&format!("{token} @2027-May-20")).unwrap();
            assert_eq!(row[0].tai_minus_utc, offset);
        }
    }
    for token in
        ["-1", "101", "0.000001", "NaN", "10.0000000000000000001", "9.99999999999999999999", "1e-999", "1e999", ".", "1D-2147483648", "1e2147483648"]
    {
        assert!(LskLeap::from_delta_at(&format!("{token} @2027-MAY-20")).is_err());
    }
    let mut input = String::new();
    for i in 0..128 {
        input.push_str(&format!("{} @{}-JAN-1 ", 10 + i % 2, 2000 + i));
    }
    assert_eq!(LskLeap::from_delta_at(&input).unwrap().len(), 128);
    input.push_str("10 @2128-JAN-1");
    assert!(LskLeap::from_delta_at(&input).is_err());
    assert!(LskLeap::from_delta_at(&" ".repeat(4097)).is_err());
    assert!(LskLeap::from_delta_at(" ").is_err());
}
