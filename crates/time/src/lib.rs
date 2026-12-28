//! Time scales. Internal time is an exact `Epoch` (integer TAI nanoseconds); UTC is derived through a
//! versioned leap-second table. TT and GPS are fixed offsets from TAI, TDB adds a small periodic term.
//! See docs/leap-seconds.md and docs/adr/0006-leap-second-policy.md.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Timelike, Utc};
use stkcraft_modules::time as provider;
use stkcraft_trace::{function_result, json};
use thiserror::Error;

mod epoch;
mod lsk;
mod spice_model;
mod ut1;
pub use epoch::{ClockReading, ClockScale, Epoch, EpochParts, ModelUtc, TimeSpan};
pub use lsk::LskLeap;
pub use provider::{EtEvaluation, julian, tle};
pub use spice_model::SpiceTimeModel;
pub use ut1::{DailyUt1, DailyUt1Sample, MAX_DUT1_SECONDS, MAX_FINALS_BYTES, MAX_UT1_DAYS, Ut1Support, Ut1Window};

pub const TAI_EPOCH_UNIX: i64 = 946_684_800; // 2000-01-01T00:00:00Z
pub const TAI_EPOCH_OFFSET: i32 = 32;

/// 2027-05-20T00:00:00Z, the CGPM-2026 leap-second freeze date (UTC unix seconds).
pub const FROZEN_AFTER_UNIX: i64 = 1_810_771_200;
pub const FROZEN_OFFSET: i32 = 37;
pub const POLICY_ID: &str = "CGPM-2026";
pub const POLICY_VERSION: u32 = 1;

pub const TT_MINUS_TAI_SECONDS: f64 = 32.184;
pub const TAI_MINUS_GPS_SECONDS: f64 = 19.0;
/// 1980-01-06T00:00:00Z, the GPS epoch.
pub const GPS_EPOCH_UNIX: i64 = 315_964_800;

/// Amplitude of the leading TDB-TT periodic term (seconds).
pub const TDB_MINUS_TT_AMPLITUDE_SECONDS: f64 = 0.001_657;

include!(concat!(env!("OUT_DIR"), "/transitions.rs"));

// The independent library owns the IERS table. The mission policy fixes its
// applicability and origin. Never reinterpret a saved scenario on a data update.
fn mission_lsk() -> Result<&'static provider::LeapSecondTable, TimeError> {
    static TABLE: std::sync::OnceLock<Option<provider::LeapSecondTable>> = std::sync::OnceLock::new();
    let result = TABLE
        .get_or_init(|| {
            let freeze = provider::gregorian_to_jdn(2027, 5, 20);
            let table =
                provider::LeapSecondTable::new(LEAP_ENTRIES.to_vec()).ok()?.with_policy(provider::LeapSecondPolicy::FrozenAfter { jdn: freeze });
            (table.delta_at_for_jdn(freeze) == Some(FROZEN_OFFSET)
                && table.delta_at_for_jdn(provider::gregorian_to_jdn(2000, 1, 1)) == Some(TAI_EPOCH_OFFSET)
                && table.entries().last().is_some_and(|entry| entry.jdn <= freeze))
            .then_some(table)
        })
        .as_ref()
        .ok_or(TimeError::OutOfRange);
    function_result("time::mission_lsk", || {
        json!({
            "input":{"policy":POLICY_ID,"source":"stkcraft-time/builtin","freeze_utc_unix_s":FROZEN_AFTER_UNIX},
            "output":{"entries":result.as_ref().ok().map(|t|t.entries().len())},"error":result.is_err()
        })
    });
    result
}

/// Immutable compatibility view of the provider's post-1972 transitions.
pub fn leap_transitions() -> &'static [(i64, i32)] {
    function_result("time::leap_transitions", || json!({"input":{"policy":POLICY_ID},"output":{"entries":UTC_TRANSITIONS.len()}}));
    UTC_TRANSITIONS
}

#[derive(Debug, Error)]
pub enum TimeError {
    #[error("timestamp out of range")]
    OutOfRange,
    #[error("UTC is before the supported 1972 leap-second table")]
    BeforeUtcTable,
    #[error("UTC leap second is not in the published table")]
    InvalidLeapSecond,
    #[error("UTC Julian date cannot represent a leap second unambiguously")]
    AmbiguousUtcJulianDate,
    #[error("UT1 prediction requires explicit permission")]
    PredictedUt1,
    #[error("unsupported leap-second policy version {0}")]
    PolicyNewer(u32),
}

/// Versioned leap-second policy. The frozen table is data, not an algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeapSecondPolicy {
    pub id: &'static str,
    pub version: u32,
    pub frozen_after_unix: i64,
    pub frozen_offset: i32,
}

pub fn leap_policy() -> LeapSecondPolicy {
    LeapSecondPolicy { id: POLICY_ID, version: POLICY_VERSION, frozen_after_unix: FROZEN_AFTER_UNIX, frozen_offset: FROZEN_OFFSET }
}

/// Resolve a policy version; requesting a newer version returns PolicyNewer.
pub fn leap_policy_version(version: u32) -> Result<LeapSecondPolicy, TimeError> {
    if version > POLICY_VERSION {
        return Err(TimeError::PolicyNewer(version));
    }
    if version == 0 {
        return Err(TimeError::OutOfRange);
    }
    Ok(leap_policy())
}

/// Legacy tuple form: (policy id, frozen-after unix seconds, frozen TAI-UTC offset).
pub fn leap_second_policy() -> (String, i64, i32) {
    (POLICY_ID.to_string(), FROZEN_AFTER_UNIX, FROZEN_OFFSET)
}

/// TAI-UTC offset for a UTC unix timestamp, using the frozen policy after 2027-05-20.
pub fn tai_minus_utc(unix: i64) -> Result<i32, TimeError> {
    let result = mission_lsk().and_then(|table| {
        if unix < 63_072_000 {
            return Err(TimeError::BeforeUtcTable);
        }
        let utc = DateTime::from_timestamp(unix.min(FROZEN_AFTER_UNIX), 0).ok_or(TimeError::OutOfRange)?;
        use chrono::Datelike;
        let day = provider::gregorian_to_jdn(utc.year(), utc.month() as u8, utc.day() as u8);
        table.delta_at_for_jdn(day).ok_or(TimeError::BeforeUtcTable)
    });
    function_result(
        "time::tai_minus_utc",
        || json!({"input":{"utc_unix_s":unix,"policy":POLICY_ID},"output":{"tai_minus_utc_s":result.as_ref().ok()},"error":result.is_err()}),
    );
    result
}

pub fn utc_date(year: i32, month: u32, day: u32) -> Result<DateTime<Utc>, TimeError> {
    let date = NaiveDate::from_ymd_opt(year, month, day).ok_or(TimeError::OutOfRange)?;
    Ok(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?))
}

/// Convert a UTC year and one-based fractional ordinal day (as used in TLEs)
/// into the shared TAI timeline, applying the leap offset at the actual date.
pub fn epoch_from_utc_ordinal(year: i32, day: f64) -> Result<Epoch, TimeError> {
    let result = (|| {
        let date = julian::ordinal(year, day).ok_or(TimeError::OutOfRange)?;
        let midnight = date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?;
        let nanos = (day.fract() * 86_400.0 * 1e9).round() as i64;
        let instant = midnight.checked_add_signed(Duration::nanoseconds(nanos)).ok_or(TimeError::OutOfRange)?;
        // A rounded ordinal must not select another calendar day or skip a leap second.
        if instant.date() != date {
            return Err(TimeError::OutOfRange);
        }
        Epoch::from_utc(Utc.from_utc_datetime(&instant))
    })();
    function_result("time::epoch_from_utc_ordinal", || {
        json!({
            "input":{"year_utc":year,"ordinal_day_utc":day,"source":"Gregorian"},
            "output":{"tai_ns":result.as_ref().ok().map(|e| e.tai_nanoseconds().to_string())},"error":result.is_err()
        })
    });
    result
}

/// Resolve a normalized TLE epoch without depending on the original lines.
/// The TLE grid is much coarser than a binary64 ulp throughout [1, 367).
/// Only recover integer ticks if converting back gives the identical day.
/// Preserve the general ordinal conversion for off-grid edits to public fields.
pub fn epoch_from_tle(year: i32, day: f64) -> Result<Epoch, TimeError> {
    let scale = f64::from(tle::TICKS_PER_DAY);
    let fraction = if (1.0..367.0).contains(&day) {
        let tick = (day * scale).round();
        (tick / scale == day).then(|| (tick as u64 % u64::from(tle::TICKS_PER_DAY)) as u32)
    } else {
        None
    };
    let result = if let Some(ticks) = fraction {
        epoch_from_utc_ordinal(year, day.floor())
            .and_then(|midnight| midnight.checked_add(TimeSpan::from_nanoseconds(i128::from(ticks) * tle::NS_PER_TICK)))
    } else {
        epoch_from_utc_ordinal(year, day)
    };
    function_result("time::epoch_from_tle", || {
        json!({
            "input":{"source":"TLE","year_utc":year,"ordinal_day_utc":day,"fraction_ticks":fraction,"ns_per_tick":tle::NS_PER_TICK},
            "output":{"tai_ns":result.as_ref().ok().map(|t|t.tai_nanoseconds().to_string())},"error":result.is_err()
        })
    });
    result
}

// ---------- TT and TDB relative to J2000.0 (derived from exact epochs; never stored) ----------

/// TAI nanoseconds from the epoch origin (2000-01-01T00:00:00 UTC, when TT read 00:01:04.184)
/// to J2000.0 TT (2000-01-01T12:00:00 TT).
pub const J2000_TT_TAI_NANOSECONDS: i128 = 43_200_000_000_000 - 64_184_000_000;

fn tt_seconds_untraced(epoch: Epoch) -> f64 {
    TimeSpan::from_nanoseconds(epoch.tai_nanoseconds().saturating_sub(J2000_TT_TAI_NANOSECONDS)).seconds_f64()
}

fn tdb_mean_anomaly_from_tt_seconds(tt_seconds: f64) -> f64 {
    // Simplified Earth mean anomaly: g = 357.53 deg + 0.9856003 deg per TT day since J2000.0.
    (357.53 + 0.985_600_3 * (tt_seconds / 86_400.0)).to_radians()
}

/// TT seconds since J2000.0 TT, differenced in integer nanoseconds before one f64 conversion.
pub fn tt_seconds_since_j2000(epoch: Epoch) -> f64 {
    let seconds = tt_seconds_untraced(epoch);
    stkcraft_trace::function_result(
        "time::tt_seconds_since_j2000",
        || stkcraft_trace::json!({"input": {"epoch_tai": epoch.parts().ok(), "time_scale": "TAI"}, "output": {"tt_seconds_since_j2000": seconds}}),
    );
    seconds
}

/// TDB seconds since J2000.0 TDB (SPICE ET) using this crate's single-sine TDB-TT model.
/// Its physical accuracy and valid date range have not been independently verified.
pub fn tdb_seconds_since_j2000(epoch: Epoch) -> f64 {
    let tt = tt_seconds_untraced(epoch);
    let tdb = tt + TDB_MINUS_TT_AMPLITUDE_SECONDS * tdb_mean_anomaly_from_tt_seconds(tt).sin();
    stkcraft_trace::function_result("time::tdb_seconds_since_j2000", || {
        stkcraft_trace::json!({
            "input": {"epoch_tai": epoch.parts().ok(), "time_scale": "TAI"},
            "output": {"tdb_seconds_since_j2000": tdb, "model": "single-sine TDB-TT, unverified"},
        })
    });
    tdb
}

fn epoch_from_tdb_untraced(tdb_seconds: f64) -> Result<Epoch, TimeError> {
    if !tdb_seconds.is_finite() {
        return Err(TimeError::OutOfRange);
    }
    // Fixed-point iteration converges at once: the periodic term's slope is below 1e-9.
    let mut tt = tdb_seconds;
    for _ in 0..3 {
        tt = tdb_seconds - TDB_MINUS_TT_AMPLITUDE_SECONDS * tdb_mean_anomaly_from_tt_seconds(tt).sin();
    }
    Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS).checked_add(TimeSpan::from_seconds_f64(tt)?)
}

/// Inverse of [`tdb_seconds_since_j2000`]: the epoch at which the same single-sine model reads
/// `tdb_seconds` TDB seconds past J2000.0 TDB (SPICE ET). The model itself is unverified.
pub fn epoch_from_tdb_seconds_since_j2000(tdb_seconds: f64) -> Result<Epoch, TimeError> {
    let result = epoch_from_tdb_untraced(tdb_seconds);
    stkcraft_trace::function_result("time::epoch_from_tdb_seconds_since_j2000", || match &result {
        Ok(epoch) => stkcraft_trace::json!({
            "input": {"tdb_seconds_since_j2000": tdb_seconds, "time_scale": "TDB"},
            "output": {"epoch_tai": epoch.parts().ok(), "model": "single-sine TDB-TT, unverified"},
        }),
        Err(error) => stkcraft_trace::json!({
            "input": {"tdb_seconds_finite": tdb_seconds.is_finite(), "time_scale": "TDB"},
            "error": error.to_string(),
        }),
    });
    result
}

/// Derivative dTDB/dTAI of the same single-sine model at an epoch.
pub fn tdb_rate(epoch: Epoch) -> f64 {
    let angle = tdb_mean_anomaly_from_tt_seconds(tt_seconds_untraced(epoch));
    let rate = 1.0 + TDB_MINUS_TT_AMPLITUDE_SECONDS * angle.cos() * (0.985_600_3_f64.to_radians() / 86_400.0);
    stkcraft_trace::function_result(
        "time::tdb_rate",
        || stkcraft_trace::json!({"input": {"epoch_tai": epoch.parts().ok(), "time_scale": "TAI"}, "output": {"tdb_per_tai_rate": rate}}),
    );
    rate
}

// ---------- formats ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeFormat {
    Iso8601,
    UtcG,
    JulianDate,
    Mjd,
}

/// Format an exact epoch without first converting it to floating-point seconds.
/// UTC is used for ISO 8601, UTCG, JD and MJD. The last two round to
/// the nearest nanoday (ties to even) and cannot encode a leap label.
pub fn format_epoch(epoch: Epoch, format: TimeFormat) -> Result<String, TimeError> {
    let result = epoch.to_utc().and_then(|dt| match format {
        TimeFormat::Iso8601 => Ok(dt.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()),
        TimeFormat::UtcG => Ok(dt.format("%Y-%m-%d %H:%M:%S%.9f").to_string()),
        TimeFormat::JulianDate | TimeFormat::Mjd => julian_text(dt, format == TimeFormat::Mjd),
    });
    function_result("time::format_epoch", || {
        json!({
            "input":{"epoch_tai":epoch.parts().ok(),"format":format!("{format:?}"),"policy":POLICY_ID},
            "output":{"utc":result.as_ref().ok()},"error":result.as_ref().err().map(ToString::to_string)
        })
    });
    result
}

fn julian_text(dt: DateTime<Utc>, modified: bool) -> Result<String, TimeError> {
    // NAIF JDUTC has no representation for an instant inside a leap second.
    // Reject it rather than aliasing it to the following day.
    // https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html
    use julian::{MJD_ZERO_JDN, NS_PER_TICK, TICKS_PER_DAY, midnight};
    let result = if dt.nanosecond() >= 1_000_000_000 {
        Err(TimeError::AmbiguousUtcJulianDate)
    } else {
        let day = midnight(dt.date_naive());
        let ns = i64::from(dt.num_seconds_from_midnight()) * 1_000_000_000 + i64::from(dt.nanosecond());
        let (q, r) = (ns / NS_PER_TICK, ns % NS_PER_TICK);
        // Both origins have even tick counts. Round once, before adding
        // the origin. A carry at midnight or noon is then ordinary addition.
        let tick = q + i64::from(2 * r > NS_PER_TICK || (2 * r == NS_PER_TICK && q % 2 == 1));
        let offset = if modified { 0 } else { MJD_ZERO_JDN * TICKS_PER_DAY - TICKS_PER_DAY / 2 };
        // Supported UTC starts in 1972. Chrono bounds the day number
        // below 100 million, so both nonnegative tick counts fit in i64.
        let ticks = day.mjd * TICKS_PER_DAY + offset + tick;
        Ok(format!("{}.{:09}", ticks / TICKS_PER_DAY, ticks % TICKS_PER_DAY))
    };
    function_result("time::julian_text", || {
        json!({
            "input":{"utc":[dt.timestamp(),dt.nanosecond()],"modified":modified,"source":julian::THEOREM},
            "output":{"days":result.as_ref().ok(),"ns_per_tick":NS_PER_TICK},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_model_inputs_never_roll_over_to_a_different_coefficient_year() {
        let at = |s| Epoch::from_iso_utc(s).unwrap().model_utc();
        for (text, day, seconds, year) in [
            ("2024-01-01T00:00:00Z", 1, 0., 2024.),
            ("2024-07-02T00:00:00Z", 184, 0., 2024.5),
            ("2025-07-02T12:00:00Z", 183, 43200., 2025.5),
            ("2027-05-20T12:00:00Z", 140, 43200., 2027. + 139.5 / 365.),
        ] {
            assert_eq!(at(text).unwrap(), ModelUtc { day_of_year: day, seconds_of_day: seconds, decimal_year: Some(year) });
        }
        assert!(at("2016-12-31T23:59:60Z").is_err());
        let last = at("2024-12-31T23:59:59.999999999Z").unwrap();
        assert_eq!(last.day_of_year, 366);
        assert!(last.seconds_of_day < 86400.);
        assert!(last.decimal_year.is_none());
    }

    fn parse(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    fn round_trip(utc: DateTime<Utc>) -> DateTime<Utc> {
        Epoch::from_utc(utc).unwrap().to_utc().unwrap()
    }

    #[test]
    fn utc_fractional_seconds_survive_both_conversion_directions() {
        for text in ["2000-01-01T00:00:00.125Z", "2000-01-01T00:00:00.750Z", "1999-12-31T23:59:59.750Z", "2026-11-09T12:34:56.875Z"] {
            assert_eq!(round_trip(parse(text)), parse(text), "{text}");
        }
        assert_eq!(Epoch::from_tai_nanoseconds(750_000_000).to_utc().unwrap().timestamp_subsec_nanos(), 750_000_000);
    }

    #[test]
    fn leap_seconds_are_validated_and_round_trip_without_aliasing() {
        let before = Epoch::from_utc(parse("2016-12-31T23:59:59Z")).unwrap();
        let leap = Epoch::from_utc(parse("2016-12-31T23:59:60.5Z")).unwrap();
        let after = Epoch::from_utc(parse("2017-01-01T00:00:00Z")).unwrap();
        assert_eq!(leap.duration_since(before).unwrap().as_nanoseconds(), 1_500_000_000);
        assert_eq!(after.duration_since(leap).unwrap().as_nanoseconds(), 500_000_000);
        assert_eq!(leap.to_utc().unwrap(), parse("2016-12-31T23:59:60.5Z"));
        assert!(Epoch::from_utc(parse("2027-12-31T23:59:60Z")).is_err());
        assert!(Epoch::from_utc(parse("1971-12-31T00:00:00Z")).is_err());
    }

    fn unix_at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
        let date = NaiveDate::from_ymd_opt(year, month, day).unwrap();
        let dt = date.and_hms_opt(hour, minute, second).unwrap();
        Utc.from_utc_datetime(&dt).timestamp()
    }

    #[test]
    fn leap_offsets_are_versioned() {
        assert!(tai_minus_utc(0).is_err());
        assert_eq!(tai_minus_utc(1_483_228_800).unwrap(), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX).unwrap(), 37);
    }

    #[test]
    fn frozen_constant_is_2027_05_20() {
        assert_eq!(FROZEN_AFTER_UNIX, 1_810_771_200);
        assert_eq!(utc_date(2027, 5, 20).unwrap().timestamp(), FROZEN_AFTER_UNIX);
    }

    #[test]
    fn round_trip_utc() {
        let dt = utc_date(2026, 11, 8).unwrap();
        assert_eq!(round_trip(dt), dt);
    }

    #[test]
    fn freeze_is_after_2027_05_20() {
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX - 1).unwrap(), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX + 86_400 * 365).unwrap(), 37);
    }

    #[test]
    fn freeze_boundaries_do_not_add_leaps() {
        let mut previous: Option<Epoch> = None;
        for (year, month, day) in [(2027, 5, 19), (2027, 5, 20), (2027, 5, 21)] {
            let unix = unix_at(year, month, day, 0, 0, 0);
            assert_eq!(tai_minus_utc(unix).unwrap(), FROZEN_OFFSET);
            let dt = utc_date(year, month, day).unwrap();
            assert_eq!(round_trip(dt), dt);
            let epoch = Epoch::from_utc(dt).unwrap();
            if let Some(previous) = previous {
                assert_eq!(epoch.duration_since(previous).unwrap().as_nanoseconds(), 86_400_000_000_000);
            }
            previous = Some(epoch);
        }
    }

    #[test]
    fn historical_leap_round_trip() {
        for (hour, minute, second) in [(23, 59, 59), (0, 0, 0)] {
            let date = if hour == 23 { NaiveDate::from_ymd_opt(2016, 12, 31).unwrap() } else { NaiveDate::from_ymd_opt(2017, 1, 1).unwrap() };
            let utc = Utc.from_utc_datetime(&date.and_hms_opt(hour, minute, second).unwrap());
            assert_eq!(round_trip(utc), utc);
        }
    }

    #[test]
    fn historical_leap_2016_last_second() {
        assert_eq!(tai_minus_utc(unix_at(2016, 12, 31, 23, 59, 59)).unwrap(), 36);
        assert_eq!(tai_minus_utc(unix_at(2017, 1, 1, 0, 0, 0)).unwrap(), 37);
        assert_eq!(tai_minus_utc(unix_at(2017, 1, 2, 0, 0, 0)).unwrap(), 37);
    }

    #[test]
    fn tt_and_gps_offsets() {
        let origin = Epoch::from_tai_nanoseconds(0);
        assert_eq!(origin.reading(ClockScale::Tai).unwrap().nanoseconds_since_2000_midnight(), 32_000_000_000);
        assert_eq!(origin.reading(ClockScale::Tt).unwrap().nanoseconds_since_2000_midnight(), 64_184_000_000);
        assert_eq!(origin.reading(ClockScale::Gps).unwrap().nanoseconds_since_2000_midnight(), 13_000_000_000);
        assert!((tt_seconds_since_j2000(origin) + 43_135.816).abs() < 1e-9);
    }

    #[test]
    fn gps_epoch_is_january_6_1980() {
        assert_eq!(utc_date(1980, 1, 6).unwrap().timestamp(), GPS_EPOCH_UNIX);
        assert_eq!(tai_minus_utc(GPS_EPOCH_UNIX).unwrap(), 19);
        let gps_epoch = Epoch::from_utc(utc_date(1980, 1, 6).unwrap()).unwrap();
        assert_eq!(gps_epoch.tai_nanoseconds(), -630_720_013_000_000_000);
        // The GPS clock reads exactly 7300 days before its own 2000-01-01 midnight at the GPS epoch.
        assert_eq!(gps_epoch.reading(ClockScale::Gps).unwrap().nanoseconds_since_2000_midnight(), -630_720_000_000_000_000);
    }

    #[test]
    fn formats_at_epoch_origin() {
        let origin = Epoch::from_tai_nanoseconds(0); // 2000-01-01T00:00:00Z
        assert_eq!(format_epoch(origin, TimeFormat::Iso8601).unwrap(), "2000-01-01T00:00:00.000000000Z");
        assert_eq!(format_epoch(origin, TimeFormat::UtcG).unwrap(), "2000-01-01 00:00:00.000000000");
        assert_eq!(format_epoch(origin, TimeFormat::JulianDate).unwrap(), "2451544.500000000");
        assert_eq!(format_epoch(origin, TimeFormat::Mjd).unwrap(), "51544.000000000");
    }

    #[test]
    fn formats_at_freeze_boundary() {
        let frozen = Epoch::from_utc(utc_date(2027, 5, 20).unwrap()).unwrap();
        assert_eq!(format_epoch(frozen, TimeFormat::UtcG).unwrap(), "2027-05-20 00:00:00.000000000");
        let before = frozen.checked_sub(TimeSpan::from_nanoseconds(1_000_000_000)).unwrap();
        assert_eq!(format_epoch(before, TimeFormat::UtcG).unwrap(), "2027-05-19 23:59:59.000000000");
    }

    #[test]
    fn policy_is_versioned() {
        let policy = leap_policy();
        assert_eq!(policy.id, POLICY_ID);
        assert_eq!(policy.version, POLICY_VERSION);
        assert_eq!(policy.frozen_after_unix, FROZEN_AFTER_UNIX);
        assert_eq!(policy.frozen_offset, FROZEN_OFFSET);
        assert!(matches!(leap_policy_version(POLICY_VERSION + 1), Err(TimeError::PolicyNewer(_))));
        assert!(leap_policy_version(0).is_err());
        assert!(leap_policy_version(POLICY_VERSION).is_ok());
        let legacy = leap_second_policy();
        assert_eq!(legacy.0, POLICY_ID);
        assert_eq!(legacy.1, FROZEN_AFTER_UNIX);
        assert_eq!(legacy.2, FROZEN_OFFSET);
    }

    #[test]
    fn invalid_inputs_are_errors() {
        assert!(format_epoch(Epoch::from_tai_nanoseconds(i128::MAX), TimeFormat::Iso8601).is_err());
        for bad in [f64::NAN, f64::INFINITY, -f64::INFINITY, f64::MAX] {
            assert!(epoch_from_tdb_seconds_since_j2000(bad).is_err());
        }
    }
}

#[cfg(test)]
mod epoch_scale_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};

    fn tai(seconds: i64) -> Epoch {
        Epoch::from_tai_nanoseconds(i128::from(seconds) * 1_000_000_000)
    }

    #[test]
    fn tt_is_zero_at_j2000_and_keeps_nanoseconds() {
        let j2000 = Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS);
        assert_eq!(tt_seconds_since_j2000(j2000), 0.0);
        assert_eq!(tt_seconds_since_j2000(Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS + 1)), 1e-9);
        assert_eq!(tt_seconds_since_j2000(Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS + 86_400_000_000_000)), 86_400.0);
    }

    #[test]
    fn tdb_at_j2000_tt_is_the_single_sine_term() {
        let j2000 = Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS);
        assert_eq!(tdb_seconds_since_j2000(j2000), TDB_MINUS_TT_AMPLITUDE_SECONDS * 357.53_f64.to_radians().sin());
        // ET = 0 falls about 71.4 microseconds after J2000.0 TT in this model.
        let et_zero = epoch_from_tdb_seconds_since_j2000(0.0).unwrap();
        let offset = et_zero.duration_since(j2000).unwrap().as_nanoseconds();
        assert!((71_000..72_000).contains(&offset), "{offset} ns");
        assert!(tdb_seconds_since_j2000(et_zero).abs() < 1e-9);
    }

    #[test]
    fn tdb_round_trips_within_a_microsecond() {
        for nanos in [0_i128, 1_000_000_000_000_000, 800_000_000_000_000_000, -500_000_000_000_000_000] {
            let epoch = Epoch::from_tai_nanoseconds(nanos);
            let tdb = tdb_seconds_since_j2000(epoch);
            assert!((tdb - tt_seconds_since_j2000(epoch)).abs() <= TDB_MINUS_TT_AMPLITUDE_SECONDS + 1e-6);
            let back = epoch_from_tdb_seconds_since_j2000(tdb).unwrap();
            let error = back.duration_since(epoch).unwrap().as_nanoseconds().abs();
            assert!(error <= 1_000, "{nanos}: {error} ns");
        }
    }

    #[test]
    fn tdb_rate_and_elapsed_use_the_same_single_sine_model() {
        // Model-only vectors; independent of the implementation, not a physical accuracy claim.
        for (seconds, expected) in [(0, 1.000_000_000_329_463), (15_552_000, 0.999_999_999_671_645)] {
            assert!((tdb_rate(tai(seconds)) - expected).abs() < 1e-14);
        }
        let elapsed = tdb_seconds_since_j2000(tai(15_552_000)) - tdb_seconds_since_j2000(tai(0));
        assert!((elapsed - 15_552_000.000_245_996).abs() < 1e-8);
        // NAIF's distinct, more detailed approximation gives 15552000.000245022 s:
        // https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html
        // This checks a reference example, not a global bound on either model's error.
        assert!((elapsed - 15_552_000.000_245_022).abs() < 5e-6);
    }

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn tdb_conversion_traces_exact_input_and_result() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let epoch = Epoch::from_tai_nanoseconds(800_000_000_123_456_789);
        let et = tdb_seconds_since_j2000(epoch);
        drop(guard);
        let records = sink.0.lock().unwrap();
        let record = records.iter().find(|record| record["function"] == "time::tdb_seconds_since_j2000").unwrap();
        assert_eq!(record["input"]["epoch_tai"]["seconds"], 800_000_000);
        assert_eq!(record["input"]["epoch_tai"]["nanoseconds"], 123_456_789);
        assert_eq!(record["output"]["tdb_seconds_since_j2000"].as_f64(), Some(et));
    }

    #[test]
    fn inverse_tdb_conversion_traces_result_and_error() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let epoch = epoch_from_tdb_seconds_since_j2000(0.0).unwrap();
        assert!(epoch_from_tdb_seconds_since_j2000(f64::NAN).is_err());
        drop(guard);
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "time::epoch_from_tdb_seconds_since_j2000").collect();
        assert_eq!(traced.len(), 2);
        let parts = epoch.parts().unwrap();
        assert_eq!(traced[0]["input"]["tdb_seconds_since_j2000"].as_f64(), Some(0.0));
        assert_eq!(traced[0]["output"]["epoch_tai"]["seconds"], parts.seconds);
        assert_eq!(traced[0]["output"]["epoch_tai"]["nanoseconds"], parts.nanoseconds);
        assert_eq!(traced[1]["input"]["tdb_seconds_finite"], false);
        assert_eq!(traced[1]["error"], "timestamp out of range");
    }
}
