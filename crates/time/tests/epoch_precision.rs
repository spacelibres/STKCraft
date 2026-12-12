#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use chrono::{DateTime, TimeZone, Utc};
use stkcraft_time::{ClockReading, ClockScale, Epoch, EpochParts, TimeFormat, TimeSpan, format_epoch, format_time, tai_from_utc};

fn utc(text: &str) -> DateTime<Utc> {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::utc", || stkcraft_trace::json!({"text":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn utc_round_trips_exact_nanoseconds_across_the_supported_range() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::utc_round_trips_exact_nanoseconds_across_the_supported_range", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        for text in [
            "1972-01-01T00:00:00.000000037Z",
            "2000-01-01T00:00:00.000000001Z",
            "2026-11-10T12:34:56.000000037Z",
            "2027-05-19T23:59:59.999999999Z",
            "2027-05-20T00:00:00.000000001Z",
            "2500-01-01T00:00:00.999999999Z",
        ] {
            let instant = utc(text);
            assert_eq!(Epoch::from_utc(instant).unwrap().to_utc().unwrap(), instant, "{text}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn leap_second_is_a_distinct_exact_instant() {
    let __trace =
        stkcraft_trace::begin("crates::time::tests::epoch_precision::leap_second_is_a_distinct_exact_instant", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let before = Epoch::from_utc(utc("2016-12-31T23:59:59.999999999Z")).unwrap();
        let leap = Epoch::from_utc(utc("2016-12-31T23:59:60.000000000Z")).unwrap();
        let after = Epoch::from_utc(utc("2017-01-01T00:00:00.000000000Z")).unwrap();
        assert_eq!(leap.duration_since(before).unwrap().as_nanoseconds(), 1);
        assert_eq!(after.duration_since(leap).unwrap().as_nanoseconds(), 1_000_000_000);
        assert_eq!(leap.to_utc().unwrap(), utc("2016-12-31T23:59:60Z"));
        assert!(Epoch::from_utc(utc("2027-12-31T23:59:60Z")).is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn every_published_positive_leap_has_three_distinct_adjacent_instants() {
    let __trace =
        stkcraft_trace::begin("crates::time::tests::epoch_precision::every_published_positive_leap_has_three_distinct_adjacent_instants", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        for &(at, _) in stkcraft_time::leap_transitions().iter().skip(1) {
            let before = Utc.timestamp_opt(at - 1, 999_999_999).single().unwrap();
            let leap = Utc.timestamp_opt(at - 1, 1_000_000_000).single().unwrap();
            let after = Utc.timestamp_opt(at, 0).single().unwrap();
            let before_epoch = Epoch::from_utc(before).unwrap();
            let leap_epoch = Epoch::from_utc(leap).unwrap();
            let after_epoch = Epoch::from_utc(after).unwrap();
            assert_eq!(leap_epoch.duration_since(before_epoch).unwrap().as_nanoseconds(), 1);
            assert_eq!(after_epoch.duration_since(leap_epoch).unwrap().as_nanoseconds(), 1_000_000_000);
            assert_eq!(leap_epoch.to_utc().unwrap(), leap);
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn continuous_scale_readings_are_explicit_and_reversible() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::continuous_scale_readings_are_explicit_and_reversible", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let epoch = Epoch::from_utc(utc("2000-01-01T00:00:00.000000037Z")).unwrap();
        for (scale, value) in [(ClockScale::Tai, 32_000_000_037_i128), (ClockScale::Tt, 64_184_000_037_i128), (ClockScale::Gps, 13_000_000_037_i128)]
        {
            let reading = epoch.reading(scale).unwrap();
            assert_eq!(reading.nanoseconds_since_2000_midnight(), value);
            assert_eq!(reading.to_epoch().unwrap(), epoch);
            assert_eq!(ClockReading::from_nanoseconds(scale, value).to_epoch().unwrap(), epoch);
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn arithmetic_rejects_overflow() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::arithmetic_rejects_overflow", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let maximum = Epoch::from_tai_nanoseconds(i128::MAX);
        assert!(maximum.checked_add(TimeSpan::from_nanoseconds(1)).is_err());
        assert!(Epoch::from_tai_nanoseconds(i128::MIN).checked_sub(TimeSpan::from_nanoseconds(1)).is_err());
        assert!(maximum.duration_since(Epoch::from_tai_nanoseconds(i128::MIN)).is_err());
        assert!(TimeSpan::from_seconds_f64(f64::NAN).is_err());
        assert!(TimeSpan::from_seconds_f64(f64::MAX).is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn floating_duration_boundary_does_not_round_the_base_epoch() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::floating_duration_boundary_does_not_round_the_base_epoch", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let original = Epoch::from_utc(utc("2026-11-10T12:34:56.000000037Z")).unwrap();
        assert_eq!(format_epoch(original, TimeFormat::Iso8601).unwrap(), "2026-11-10T12:34:56.000000037Z");
        let advanced = original.checked_add(TimeSpan::from_seconds_f64(60.5).unwrap()).unwrap();
        assert_eq!(advanced.to_utc().unwrap(), utc("2026-11-10T12:35:56.500000037Z"));
        assert_eq!(TimeSpan::from_seconds_f64(-0.5).unwrap().as_nanoseconds(), -500_000_000);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn storage_parts_preserve_fraction_before_and_after_origin() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::storage_parts_preserve_fraction_before_and_after_origin", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        for nanos in [-1_000_000_001_i128, -1, 0, 1, 1_000_000_001] {
            let epoch = Epoch::from_tai_nanoseconds(nanos);
            let parts = epoch.parts().unwrap();
            assert!(parts.nanoseconds < 1_000_000_000);
            assert_eq!(Epoch::from_parts(parts).unwrap(), epoch);
        }
        assert_eq!(Epoch::from_tai_nanoseconds(-1).parts().unwrap(), EpochParts { seconds: -1, nanoseconds: 999_999_999 });
        assert!(Epoch::from_parts(EpochParts { seconds: 0, nanoseconds: 1_000_000_000 }).is_err());
        assert!(Epoch::from_tai_nanoseconds(i128::MAX).parts().is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn decimal_input_preserves_nanoseconds_without_float_rounding() {
    let __trace = stkcraft_trace::begin("crates::time::tests::epoch_precision::decimal_input_preserves_nanoseconds_without_float_rounding", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        assert_eq!(Epoch::from_tai_seconds_decimal("800000000.000000037").unwrap().tai_nanoseconds(), 800_000_000_000_000_037);
        assert_eq!(Epoch::from_tai_seconds_decimal("-0.000000001").unwrap().tai_nanoseconds(), -1);
        for invalid in ["", "1.", "1e3", "1.1234567890", "99999999999999999999"] {
            assert!(Epoch::from_tai_seconds_decimal(invalid).is_err(), "{invalid}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn utc_julian_formats_do_not_alias_a_leap_second_to_next_midnight() {
    let __trace =
        stkcraft_trace::begin("crates::time::tests::epoch_precision::utc_julian_formats_do_not_alias_a_leap_second_to_next_midnight", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let leap = tai_from_utc(utc("2016-12-31T23:59:60Z")).unwrap();
        for format in [TimeFormat::JulianDate, TimeFormat::Mjd] {
            assert!(format_time(leap, format).is_err());
        }
        let after = tai_from_utc(utc("2017-01-01T00:00:00Z")).unwrap();
        assert!(format_time(after, TimeFormat::JulianDate).is_ok());
        assert!(format_time(after, TimeFormat::Mjd).is_ok());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
