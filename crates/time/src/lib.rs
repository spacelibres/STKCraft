//! Time scales. Internal time is TAI seconds; UTC is derived through a versioned leap-second table.
//! TT and GPS are fixed offsets from TAI, TDB adds a small periodic term. See docs/leap-seconds.md
//! and docs/adr/0006-leap-second-policy.md.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use thiserror::Error;

mod epoch;
mod spice_model;
pub use epoch::{ClockReading, ClockScale, Epoch, EpochParts, TimeSpan};
pub use spice_model::SpiceTimeModel;

/// Seconds on the TAI timescale since 2000-01-01T00:00:00 UTC (TAI-UTC = 32 s there).
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct TaiSeconds(pub f64);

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
/// TaiSeconds value of the GPS epoch instant (TAI-UTC was 19 s then).
pub const GPS_EPOCH_TAI_SECONDS: f64 = -630_720_013.0;

/// Amplitude of the leading TDB-TT periodic term (seconds).
pub const TDB_MINUS_TT_AMPLITUDE_SECONDS: f64 = 0.001_657;

/// (UTC unix timestamp at 00:00, TAI-UTC seconds) for historical leap seconds.
const LEAPS: &[(i64, i32)] = &[
    (63072000, 10),
    (78796800, 11),
    (94694400, 12),
    (126230400, 13),
    (157766400, 14),
    (189302400, 15),
    (220924800, 16),
    (252460800, 17),
    (283996800, 18),
    (315532800, 19),
    (362793600, 20),
    (394329600, 21),
    (425865600, 22),
    (489024000, 23),
    (567993600, 24),
    (631152000, 25),
    (662688000, 26),
    (709948800, 27),
    (741484800, 28),
    (773020800, 29),
    (820454400, 30),
    (867715200, 31),
    (915148800, 32),
    (1136073600, 33),
    (1230768000, 34),
    (1341100800, 35),
    (1435708800, 36),
    (1483228800, 37),
];

/// Published post-1972 transitions used by the current UTC policy.
pub fn leap_transitions() -> &'static [(i64, i32)] {
    LEAPS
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
    if unix < 63_072_000 {
        return Err(TimeError::BeforeUtcTable);
    }
    if unix >= FROZEN_AFTER_UNIX {
        return Ok(FROZEN_OFFSET);
    }
    let mut offset = 10;
    for (at, value) in LEAPS {
        if unix >= *at {
            offset = *value;
        }
    }
    Ok(offset)
}

fn finite(t: TaiSeconds) -> Result<f64, TimeError> {
    if t.0.is_finite() { Ok(t.0) } else { Err(TimeError::OutOfRange) }
}

pub fn tai_from_utc(dt: DateTime<Utc>) -> Result<TaiSeconds, TimeError> {
    let unix = dt.timestamp();
    let offset = tai_minus_utc(unix)?;
    let nanos = dt.timestamp_subsec_nanos();
    if nanos >= 1_000_000_000 && !LEAPS.iter().any(|(at, next_offset)| unix.checked_add(1) == Some(*at) && *next_offset == offset + 1) {
        return Err(TimeError::InvalidLeapSecond);
    }
    let seconds = unix.checked_sub(TAI_EPOCH_UNIX).ok_or(TimeError::OutOfRange)?;
    Ok(TaiSeconds(seconds as f64 + f64::from(offset - TAI_EPOCH_OFFSET) + f64::from(nanos) * 1e-9))
}

pub fn utc_from_tai(t: TaiSeconds) -> Result<DateTime<Utc>, TimeError> {
    if !t.0.is_finite() || t.0.abs() > 10_000_000_000_000.0 {
        return Err(TimeError::OutOfRange);
    }
    let mut previous_offset = 10;
    for (at, offset) in LEAPS.iter().skip(1) {
        let leap_start = (at - TAI_EPOCH_UNIX) as f64 + f64::from(previous_offset - TAI_EPOCH_OFFSET);
        if t.0 >= leap_start && t.0 < leap_start + 1.0 {
            let fraction = ((t.0 - leap_start) * 1e9).round() as u32;
            if fraction >= 1_000_000_000 {
                return Utc.timestamp_opt(*at, 0).single().ok_or(TimeError::OutOfRange);
            }
            return Utc.timestamp_opt(at - 1, 1_000_000_000 + fraction).single().ok_or(TimeError::OutOfRange);
        }
        previous_offset = *offset;
    }
    let first = (63_072_000_i64 - TAI_EPOCH_UNIX) as f64 + f64::from(10 - TAI_EPOCH_OFFSET);
    if t.0 < first {
        return Err(TimeError::BeforeUtcTable);
    }
    let mut offset = 10;
    for (at, value) in LEAPS {
        let transition = (at - TAI_EPOCH_UNIX) as f64 + f64::from(*value - TAI_EPOCH_OFFSET);
        if t.0 >= transition {
            offset = *value;
        }
    }
    let whole = t.0.floor() as i64;
    let nanos = ((t.0 - whole as f64) * 1e9).round() as i64;
    let unix =
        TAI_EPOCH_UNIX.checked_add(whole).and_then(|value| value.checked_sub(i64::from(offset - TAI_EPOCH_OFFSET))).ok_or(TimeError::OutOfRange)?;
    let base = Utc.timestamp_opt(unix, 0).single().ok_or(TimeError::OutOfRange)?;
    base.checked_add_signed(Duration::nanoseconds(nanos)).ok_or(TimeError::OutOfRange)
}

pub fn utc_date(year: i32, month: u32, day: u32) -> Result<DateTime<Utc>, TimeError> {
    let date = NaiveDate::from_ymd_opt(year, month, day).ok_or(TimeError::OutOfRange)?;
    Ok(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?))
}

/// Convert a UTC year and one-based fractional ordinal day (as used in TLEs)
/// into the shared TAI timeline, applying the leap offset at the actual date.
pub fn epoch_from_utc_ordinal(year: i32, day: f64) -> Result<Epoch, TimeError> {
    if !day.is_finite() || !(1.0..367.0).contains(&day) {
        return Err(TimeError::OutOfRange);
    }
    // The bounded finite ordinal makes this conversion safe; chrono validates
    // whether day 366 exists in this year rather than rolling into the next one.
    let date = NaiveDate::from_yo_opt(year, day.floor() as u32).ok_or(TimeError::OutOfRange)?;
    let midnight = date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?;
    let nanos = (day.fract() * 86_400.0 * 1e9).round() as i64;
    let instant = midnight.checked_add_signed(Duration::nanoseconds(nanos)).ok_or(TimeError::OutOfRange)?;
    let utc = Utc.from_utc_datetime(&instant);
    Epoch::from_utc(utc)
}

// ---------- TT, GPS, TDB (all derived from TAI; never stored) ----------

pub fn tt_from_tai(t: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(t)? + TT_MINUS_TAI_SECONDS))
}

pub fn tai_from_tt(tt: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(tt)? - TT_MINUS_TAI_SECONDS))
}

pub fn tt_from_utc(dt: DateTime<Utc>) -> Result<TaiSeconds, TimeError> {
    tt_from_tai(tai_from_utc(dt)?)
}

pub fn utc_from_tt(tt: TaiSeconds) -> Result<DateTime<Utc>, TimeError> {
    utc_from_tai(tai_from_tt(tt)?)
}

/// GPS time as a TAI-like reading: GPS = TAI - 19 s at the same instant.
pub fn gps_from_tai(t: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(t)? - TAI_MINUS_GPS_SECONDS))
}

pub fn tai_from_gps(gps: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(gps)? + TAI_MINUS_GPS_SECONDS))
}

/// GPS epoch expressed on the TAI scale (TAI-UTC = 19 s at 1980-01-06).
pub fn gps_epoch_tai() -> TaiSeconds {
    TaiSeconds(GPS_EPOCH_TAI_SECONDS)
}

fn tdb_mean_anomaly_rad(tt: TaiSeconds) -> f64 {
    // Simplified Earth mean anomaly: g = 357.53 deg + 0.9856003 deg * days since J2000 TT.
    let days = (tt.0 + f64::from(TAI_EPOCH_OFFSET)) / 86_400.0 - 0.5;
    (357.53 + 0.985_600_3 * days).to_radians()
}

pub fn tdb_from_tt(tt: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    let value = finite(tt)?;
    Ok(TaiSeconds(value + TDB_MINUS_TT_AMPLITUDE_SECONDS * tdb_mean_anomaly_rad(tt).sin()))
}

pub fn tt_from_tdb(tdb: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    let target = finite(tdb)?;
    let mut tt = TaiSeconds(target);
    for _ in 0..3 {
        tt = TaiSeconds(target - TDB_MINUS_TT_AMPLITUDE_SECONDS * tdb_mean_anomaly_rad(tt).sin());
    }
    Ok(tt)
}

pub fn tai_from_tdb(tdb: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    tai_from_tt(tt_from_tdb(tdb)?)
}

pub fn tdb_from_tai(t: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    tdb_from_tt(tt_from_tai(t)?)
}

/// Derivative dTDB/dTAI of this crate's single-sine approximation.
/// Its physical accuracy and valid date range have not been independently verified.
pub fn tdb_rate_from_tai(tai: TaiSeconds) -> Result<f64, TimeError> {
    let tt = tt_from_tai(tai)?;
    let angle = tdb_mean_anomaly_rad(tt);
    if !angle.is_finite() {
        return Err(TimeError::OutOfRange);
    }
    let angular_rate = 0.985_600_3_f64.to_radians() / 86_400.0;
    let rate = 1.0 + TDB_MINUS_TT_AMPLITUDE_SECONDS * angle.cos() * angular_rate;
    finite(TaiSeconds(rate))
}

/// Signed TDB seconds between two TAI instants, using the same single-sine model.
/// Its physical accuracy and valid date range have not been independently verified.
pub fn tdb_elapsed_seconds(start: TaiSeconds, end: TaiSeconds) -> Result<f64, TimeError> {
    let start_value = finite(start)?;
    let end_value = finite(end)?;
    let elapsed = finite(TaiSeconds(end_value - start_value))?;
    let angle = tdb_mean_anomaly_rad(tt_from_tai(start)?);
    let half_delta = elapsed * (0.985_600_3_f64.to_radians() / 86_400.0) * 0.5;
    let midpoint = angle + half_delta;
    if !angle.is_finite() || !half_delta.is_finite() || !midpoint.is_finite() {
        return Err(TimeError::OutOfRange);
    }
    // The identity avoids subtracting two large absolute TDB readings.
    let result = elapsed + 2.0 * TDB_MINUS_TT_AMPLITUDE_SECONDS * midpoint.cos() * half_delta.sin();
    finite(TaiSeconds(result))
}

/// TAI nanoseconds from the epoch origin (2000-01-01T00:00:00 UTC, when TT read 00:01:04.184)
/// to J2000.0 TT (2000-01-01T12:00:00 TT).
pub const J2000_TT_TAI_NANOSECONDS: i128 = 43_200_000_000_000 - 64_184_000_000;

fn tt_seconds_untraced(epoch: Epoch) -> f64 {
    TimeSpan::from_nanoseconds(epoch.tai_nanoseconds().saturating_sub(J2000_TT_TAI_NANOSECONDS)).seconds_f64()
}

fn tdb_mean_anomaly_from_tt_seconds(tt_seconds: f64) -> f64 {
    // Same simplified Earth mean anomaly as the legacy f64 helpers: g = 357.53 deg + 0.9856003 deg per TT day.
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

/// Format TAI time in the requested time or date format. UTC is used for ISO 8601, UTCG, JD and MJD.
pub fn format_time(t: TaiSeconds, format: TimeFormat) -> Result<String, TimeError> {
    if !t.0.is_finite() {
        return Err(TimeError::OutOfRange);
    }
    format_utc_datetime(utc_from_tai(t)?, format, false)
}

/// Format an exact epoch without first converting it to floating-point seconds.
pub fn format_epoch(epoch: Epoch, format: TimeFormat) -> Result<String, TimeError> {
    format_utc_datetime(epoch.to_utc()?, format, true)
}

fn format_utc_datetime(dt: DateTime<Utc>, format: TimeFormat, exact: bool) -> Result<String, TimeError> {
    // NAIF JDUTC has no representation for an instant inside a leap second.
    // Reject it rather than aliasing it to the following day.
    // https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html
    if matches!(format, TimeFormat::JulianDate | TimeFormat::Mjd) && dt.timestamp_subsec_nanos() >= 1_000_000_000 {
        return Err(TimeError::AmbiguousUtcJulianDate);
    }
    match format {
        TimeFormat::Iso8601 if exact => Ok(dt.format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string()),
        TimeFormat::Iso8601 => Ok(dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()),
        TimeFormat::UtcG if exact => Ok(dt.format("%Y-%m-%d %H:%M:%S%.9f").to_string()),
        TimeFormat::UtcG => Ok(dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string()),
        TimeFormat::JulianDate => Ok(format!("{:.9}", utc_julian_date(&dt))),
        TimeFormat::Mjd => Ok(format!("{:.9}", utc_julian_date(&dt) - 2_400_000.5)),
    }
}

fn utc_julian_date(dt: &DateTime<Utc>) -> f64 {
    let seconds = dt.timestamp() as f64 + f64::from(dt.timestamp_subsec_nanos()) / 1e9;
    seconds / 86_400.0 + 2_440_587.5
}

/// Existing ISO 8601 helper, kept for compatibility.
pub fn format_utc(t: TaiSeconds) -> Result<String, TimeError> {
    format_time(t, TimeFormat::Iso8601)
}

pub fn format_iso8601(t: TaiSeconds) -> Result<String, TimeError> {
    format_time(t, TimeFormat::Iso8601)
}

pub fn format_utcg(t: TaiSeconds) -> Result<String, TimeError> {
    format_time(t, TimeFormat::UtcG)
}

pub fn format_julian_date(t: TaiSeconds) -> Result<String, TimeError> {
    format_time(t, TimeFormat::JulianDate)
}

pub fn format_mjd(t: TaiSeconds) -> Result<String, TimeError> {
    format_time(t, TimeFormat::Mjd)
}

pub fn minutes_to_seconds(minutes: f64) -> f64 {
    minutes * 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_fractional_seconds_survive_both_conversion_directions() {
        for text in ["2000-01-01T00:00:00.125Z", "2000-01-01T00:00:00.750Z", "1999-12-31T23:59:59.750Z", "2026-11-09T12:34:56.875Z"] {
            let utc = DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc);
            let restored = utc_from_tai(tai_from_utc(utc).unwrap()).unwrap();
            let error_ns = (restored - utc).num_nanoseconds().unwrap().abs();
            assert!(error_ns <= 1_000, "{text}: restored {restored}, error {error_ns} ns");
        }
        assert!((utc_from_tai(TaiSeconds(0.75)).unwrap().timestamp_subsec_nanos() as i64 - 750_000_000).abs() <= 1_000);
    }

    #[test]
    fn leap_seconds_are_validated_and_round_trip_without_aliasing() {
        let parse = |text| DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc);
        let before = tai_from_utc(parse("2016-12-31T23:59:59Z")).unwrap();
        let leap = tai_from_utc(parse("2016-12-31T23:59:60.5Z")).unwrap();
        let after = tai_from_utc(parse("2017-01-01T00:00:00Z")).unwrap();
        assert!((leap.0 - before.0 - 1.5).abs() < 1e-6);
        assert!((after.0 - leap.0 - 0.5).abs() < 1e-6);
        assert_eq!(utc_from_tai(leap).unwrap(), parse("2016-12-31T23:59:60.5Z"));
        assert!(tai_from_utc(parse("2027-12-31T23:59:60Z")).is_err());
        assert!(tai_from_utc(parse("1971-12-31T00:00:00Z")).is_err());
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
        let tai = tai_from_utc(dt).unwrap();
        let back = utc_from_tai(tai).unwrap();
        assert_eq!(back, dt);
    }

    #[test]
    fn freeze_is_after_2027_05_20() {
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX - 1).unwrap(), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX + 86_400 * 365).unwrap(), 37);
    }

    #[test]
    fn freeze_boundaries_do_not_add_leaps() {
        for (year, month, day) in [(2027, 5, 19), (2027, 5, 20), (2027, 5, 21)] {
            let unix = unix_at(year, month, day, 0, 0, 0);
            assert_eq!(tai_minus_utc(unix).unwrap(), FROZEN_OFFSET);
            let tai = tai_from_utc(utc_date(year, month, day).unwrap()).unwrap();
            let back = utc_from_tai(tai).unwrap();
            assert_eq!(back, utc_date(year, month, day).unwrap());
        }
    }

    #[test]
    fn historical_leap_round_trip() {
        for (hour, minute, second) in [(23, 59, 59), (0, 0, 0)] {
            let date = if hour == 23 { NaiveDate::from_ymd_opt(2016, 12, 31).unwrap() } else { NaiveDate::from_ymd_opt(2017, 1, 1).unwrap() };
            let dt = date.and_hms_opt(hour, minute, second).unwrap();
            let utc = Utc.from_utc_datetime(&dt);
            let back = utc_from_tai(tai_from_utc(utc).unwrap()).unwrap();
            assert_eq!(back, utc);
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
        assert!((tt_from_tai(TaiSeconds(0.0)).unwrap().0 - 32.184).abs() < 1e-12);
        assert!((tai_from_tt(TaiSeconds(32.184)).unwrap().0).abs() < 1e-12);
        assert!((gps_from_tai(TaiSeconds(0.0)).unwrap().0 + 19.0).abs() < 1e-12);
        assert!((tai_from_gps(TaiSeconds(-19.0)).unwrap().0).abs() < 1e-12);
        let tt = TaiSeconds(1_000_000.0);
        let back = tai_from_tt(tt_from_tai(tt).unwrap()).unwrap();
        assert!((back.0 - tt.0).abs() < 1e-9);
        let gps = gps_from_tai(tt).unwrap();
        let back = tai_from_gps(gps).unwrap();
        assert!((back.0 - tt.0).abs() < 1e-9);
    }

    #[test]
    fn gps_epoch_is_january_6_1980() {
        assert_eq!(utc_date(1980, 1, 6).unwrap().timestamp(), GPS_EPOCH_UNIX);
        assert_eq!(tai_minus_utc(GPS_EPOCH_UNIX).unwrap(), 19);
        assert!((tai_from_utc(utc_date(1980, 1, 6).unwrap()).unwrap().0 - GPS_EPOCH_TAI_SECONDS).abs() < 1e-9);
        assert_eq!(gps_epoch_tai().0, GPS_EPOCH_TAI_SECONDS);
    }

    #[test]
    fn tdb_round_trips_within_a_microsecond() {
        for tai in [0.0, 1_000_000.0, 800_000_000.0, -500_000_000.0] {
            let tt = tt_from_tai(TaiSeconds(tai)).unwrap();
            let tdb = tdb_from_tt(tt).unwrap();
            let back = tt_from_tdb(tdb).unwrap();
            assert!((back.0 - tt.0).abs() < 1e-6, "tt={tt:?} back={back:?}");
            let delta = tdb.0 - tt.0;
            assert!(delta.abs() <= TDB_MINUS_TT_AMPLITUDE_SECONDS + 1e-12);
        }
    }

    #[test]
    fn tdb_rate_and_elapsed_use_the_same_single_sine_model() {
        // Model-only vectors; independent of the implementation, not a physical accuracy claim.
        for (tai, expected) in [(0.0, 1.000_000_000_329_463), (15_552_000.0, 0.999_999_999_671_645)] {
            assert!((tdb_rate_from_tai(TaiSeconds(tai)).unwrap() - expected).abs() < 1e-14);
        }
        let start = TaiSeconds(0.0);
        let end = TaiSeconds(15_552_000.0);
        assert!((tdb_elapsed_seconds(start, end).unwrap() - 15_552_000.000_245_996).abs() < 2e-9);
        assert!((tdb_elapsed_seconds(end, start).unwrap() + 15_552_000.000_245_996).abs() < 2e-9);
        assert!((tdb_elapsed_seconds(start, TaiSeconds(1.0)).unwrap() - 1.000_000_000_329_463).abs() < 1e-14);
        // NAIF's distinct, more detailed approximation gives 15552000.000245022 s:
        // https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html
        // This checks a reference example, not a global bound on either model's error.
        assert!((tdb_elapsed_seconds(start, end).unwrap() - 15_552_000.000_245_022).abs() < 5e-6);
        for bad in [f64::NAN, f64::INFINITY, -f64::INFINITY] {
            assert!(tdb_rate_from_tai(TaiSeconds(bad)).is_err());
            assert!(tdb_elapsed_seconds(start, TaiSeconds(bad)).is_err());
        }
        assert!(tdb_elapsed_seconds(TaiSeconds(-f64::MAX), TaiSeconds(f64::MAX)).is_err());
    }

    #[test]
    fn formats_at_j2000_epoch() {
        let t = TaiSeconds(0.0); // 2000-01-01T00:00:00Z
        assert_eq!(format_time(t, TimeFormat::Iso8601).unwrap(), "2000-01-01T00:00:00.000Z");
        assert_eq!(format_time(t, TimeFormat::UtcG).unwrap(), "2000-01-01 00:00:00.000");
        assert_eq!(format_time(t, TimeFormat::JulianDate).unwrap(), "2451544.500000000");
        assert_eq!(format_time(t, TimeFormat::Mjd).unwrap(), "51544.000000000");
    }

    #[test]
    fn formats_at_freeze_boundary() {
        let dt = NaiveDate::from_ymd_opt(2027, 5, 19).unwrap().and_hms_opt(23, 59, 59).unwrap();
        let tai = tai_from_utc(Utc.from_utc_datetime(&dt)).unwrap();
        assert_eq!(format_time(tai, TimeFormat::UtcG).unwrap(), "2027-05-19 23:59:59.000");
        let dt = NaiveDate::from_ymd_opt(2027, 5, 20).unwrap().and_hms_opt(0, 0, 0).unwrap();
        let tai = tai_from_utc(Utc.from_utc_datetime(&dt)).unwrap();
        assert_eq!(format_time(tai, TimeFormat::UtcG).unwrap(), "2027-05-20 00:00:00.000");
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
        assert!(utc_from_tai(TaiSeconds(f64::NAN)).is_err());
        assert!(format_time(TaiSeconds(f64::INFINITY), TimeFormat::Iso8601).is_err());
        assert!(tt_from_tai(TaiSeconds(f64::NAN)).is_err());
        assert!(gps_from_tai(TaiSeconds(f64::NAN)).is_err());
        assert!(tdb_from_tt(TaiSeconds(f64::NAN)).is_err());
        assert!(tt_from_tdb(TaiSeconds(f64::NAN)).is_err());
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
    fn epoch_tdb_matches_the_legacy_single_sine_helpers() {
        for seconds in [0_i64, 43_168, 800_000_000, -630_720_013, 1_500_000_000] {
            let legacy_et = tdb_from_tai(TaiSeconds(seconds as f64)).unwrap().0 - (43_200.0 - 32.0);
            let et = tdb_seconds_since_j2000(tai(seconds));
            assert!((et - legacy_et).abs() < 1e-6, "{seconds}: {et} vs {legacy_et}");
            let legacy_rate = tdb_rate_from_tai(TaiSeconds(seconds as f64)).unwrap();
            assert!((tdb_rate(tai(seconds)) - legacy_rate).abs() < 1e-15);
        }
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
}
