#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use chrono::{DateTime, TimeZone, Utc};
use stkcraft_time::{ClockReading, ClockScale, Epoch, EpochParts, TimeFormat, TimeSpan, format_epoch};

fn utc(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
}

#[test]
fn utc_round_trips_exact_nanoseconds_across_the_supported_range() {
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
}

#[test]
fn leap_second_is_a_distinct_exact_instant() {
    let before = Epoch::from_utc(utc("2016-12-31T23:59:59.999999999Z")).unwrap();
    let leap = Epoch::from_utc(utc("2016-12-31T23:59:60.000000000Z")).unwrap();
    let after = Epoch::from_utc(utc("2017-01-01T00:00:00.000000000Z")).unwrap();
    assert_eq!(leap.duration_since(before).unwrap().as_nanoseconds(), 1);
    assert_eq!(after.duration_since(leap).unwrap().as_nanoseconds(), 1_000_000_000);
    assert_eq!(leap.to_utc().unwrap(), utc("2016-12-31T23:59:60Z"));
    assert!(Epoch::from_utc(utc("2027-12-31T23:59:60Z")).is_err());
}

#[test]
fn every_published_positive_leap_has_three_distinct_adjacent_instants() {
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
}

#[test]
fn continuous_scale_readings_are_explicit_and_reversible() {
    let epoch = Epoch::from_utc(utc("2000-01-01T00:00:00.000000037Z")).unwrap();
    for (scale, value) in [(ClockScale::Tai, 32_000_000_037_i128), (ClockScale::Tt, 64_184_000_037_i128), (ClockScale::Gps, 13_000_000_037_i128)] {
        let reading = epoch.reading(scale).unwrap();
        assert_eq!(reading.nanoseconds_since_2000_midnight(), value);
        assert_eq!(reading.to_epoch().unwrap(), epoch);
        assert_eq!(ClockReading::from_nanoseconds(scale, value).to_epoch().unwrap(), epoch);
    }
}

#[test]
fn arithmetic_rejects_overflow() {
    let maximum = Epoch::from_tai_nanoseconds(i128::MAX);
    assert!(maximum.checked_add(TimeSpan::from_nanoseconds(1)).is_err());
    assert!(Epoch::from_tai_nanoseconds(i128::MIN).checked_sub(TimeSpan::from_nanoseconds(1)).is_err());
    assert!(maximum.duration_since(Epoch::from_tai_nanoseconds(i128::MIN)).is_err());
    assert!(TimeSpan::from_seconds_f64(f64::NAN).is_err());
    assert!(TimeSpan::from_seconds_f64(f64::MAX).is_err());
}

#[test]
fn floating_duration_boundary_does_not_round_the_base_epoch() {
    let original = Epoch::from_utc(utc("2026-11-10T12:34:56.000000037Z")).unwrap();
    assert_eq!(format_epoch(original, TimeFormat::Iso8601).unwrap(), "2026-11-10T12:34:56.000000037Z");
    let advanced = original.checked_add(TimeSpan::from_seconds_f64(60.5).unwrap()).unwrap();
    assert_eq!(advanced.to_utc().unwrap(), utc("2026-11-10T12:35:56.500000037Z"));
    assert_eq!(TimeSpan::from_seconds_f64(-0.5).unwrap().as_nanoseconds(), -500_000_000);
}

#[test]
fn storage_parts_preserve_fraction_before_and_after_origin() {
    for nanos in [-1_000_000_001_i128, -1, 0, 1, 1_000_000_001] {
        let epoch = Epoch::from_tai_nanoseconds(nanos);
        let parts = epoch.parts().unwrap();
        assert!(parts.nanoseconds < 1_000_000_000);
        assert_eq!(Epoch::from_parts(parts).unwrap(), epoch);
    }
    assert_eq!(Epoch::from_tai_nanoseconds(-1).parts().unwrap(), EpochParts { seconds: -1, nanoseconds: 999_999_999 });
    assert!(Epoch::from_parts(EpochParts { seconds: 0, nanoseconds: 1_000_000_000 }).is_err());
    assert!(Epoch::from_tai_nanoseconds(i128::MAX).parts().is_err());
}

#[test]
fn decimal_input_preserves_nanoseconds_without_float_rounding() {
    assert_eq!(Epoch::from_tai_seconds_decimal("800000000.000000037").unwrap().tai_nanoseconds(), 800_000_000_000_000_037);
    assert_eq!(Epoch::from_tai_seconds_decimal("-0.000000001").unwrap().tai_nanoseconds(), -1);
    for invalid in ["", "1.", "1e3", "1.1234567890", "99999999999999999999"] {
        assert!(Epoch::from_tai_seconds_decimal(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn ordinal_day_does_not_silently_cross_a_date_when_rounded() {
    let day = f64::from_bits(2.0_f64.to_bits() - 1);
    assert!(stkcraft_time::epoch_from_utc_ordinal(2024, day).is_err());
    assert!(stkcraft_time::epoch_from_utc_ordinal(2024, 366.99999999).is_ok());
    assert!(stkcraft_time::epoch_from_utc_ordinal(2023, 366.0).is_err());
}

#[test]
fn julian_decimal_rounds_once_at_the_half_tick_in_utc() {
    // One nanoday is 86,400 ns. Compare strings so f64 cannot hide a one-tick error.
    for (ns, digits) in [(43_199, 0), (43_200, 0), (43_201, 1), (129_599, 1), (129_600, 2), (129_601, 2), (215_999, 2), (216_000, 2), (216_001, 3)] {
        let t = Epoch::from_tai_nanoseconds(ns);
        assert_eq!(format_epoch(t, TimeFormat::JulianDate).unwrap(), format!("2451544.{:09}", 500_000_000 + digits), "ns={ns}");
        assert_eq!(format_epoch(t, TimeFormat::Mjd).unwrap(), format!("51544.{digits:09}"), "ns={ns}");
    }
}

#[test]
fn julian_carry_at_noon_and_midnight_preserves_the_original_instant() {
    for (iso, jd, mjd) in [
        ("2000-01-01T11:59:59.999956799Z", "2451544.999999999", "51544.499999999"),
        ("2000-01-01T11:59:59.999956800Z", "2451545.000000000", "51544.500000000"),
        ("2016-12-31T23:59:59.999956799Z", "2457754.499999999", "57753.999999999"),
        ("2016-12-31T23:59:59.999956800Z", "2457754.500000000", "57754.000000000"),
    ] {
        let instant = Epoch::from_utc(utc(iso)).unwrap();
        assert_eq!(format_epoch(instant, TimeFormat::JulianDate).unwrap(), jd);
        assert_eq!(format_epoch(instant, TimeFormat::Mjd).unwrap(), mjd);
        assert_eq!(instant.to_utc().unwrap(), utc(iso));
    }
}

#[test]
fn utc_julian_formats_do_not_alias_a_leap_second_to_next_midnight() {
    let leap = Epoch::from_utc(utc("2016-12-31T23:59:60Z")).unwrap();
    for format in [TimeFormat::JulianDate, TimeFormat::Mjd] {
        assert!(format_epoch(leap, format).is_err());
    }
    let after = Epoch::from_utc(utc("2017-01-01T00:00:00Z")).unwrap();
    assert_eq!(format_epoch(after, TimeFormat::JulianDate).unwrap(), "2457754.500000000");
    assert_eq!(format_epoch(after, TimeFormat::Mjd).unwrap(), "57754.000000000");
}
