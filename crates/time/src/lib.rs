//! Time scales. Internal time is TAI seconds; UTC is derived through a versioned leap-second table.
//! TT and GPS are fixed offsets from TAI, TDB adds a small periodic term. See docs/leap-seconds.md
//! and docs/adr/0006-leap-second-policy.md.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use thiserror::Error;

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

#[derive(Debug, Error)]
pub enum TimeError {
    #[error("timestamp out of range")]
    OutOfRange,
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
pub fn tai_minus_utc(unix: i64) -> i32 {
    if unix >= FROZEN_AFTER_UNIX {
        return FROZEN_OFFSET;
    }
    // Before 1972 UTC used fractional offsets; M0 clamps to the 1972 baseline (10 s).
    let mut offset = 10;
    for (at, value) in LEAPS {
        if unix >= *at {
            offset = *value;
        }
    }
    offset
}

fn finite(t: TaiSeconds) -> Result<f64, TimeError> {
    if t.0.is_finite() { Ok(t.0) } else { Err(TimeError::OutOfRange) }
}

pub fn tai_from_utc(dt: DateTime<Utc>) -> TaiSeconds {
    let unix = dt.timestamp();
    TaiSeconds((unix - TAI_EPOCH_UNIX) as f64 + f64::from(tai_minus_utc(unix) - TAI_EPOCH_OFFSET))
}

pub fn utc_from_tai(t: TaiSeconds) -> Result<DateTime<Utc>, TimeError> {
    if !t.0.is_finite() {
        return Err(TimeError::OutOfRange);
    }
    let approx = TAI_EPOCH_UNIX as f64 + t.0;
    let mut unix = approx.round() as i64;
    for _ in 0..4 {
        let candidate = TAI_EPOCH_UNIX as f64 + t.0 - f64::from(tai_minus_utc(unix) - TAI_EPOCH_OFFSET);
        unix = candidate.round() as i64;
    }
    let nanos = ((TAI_EPOCH_UNIX as f64 + t.0 - f64::from(tai_minus_utc(unix) - TAI_EPOCH_OFFSET) - unix as f64) * 1e9).round() as i64;
    let base = Utc.timestamp_opt(unix, 0).single().ok_or(TimeError::OutOfRange)?;
    Ok(base + Duration::nanoseconds(nanos.clamp(0, 999_999_999)))
}

pub fn utc_date(year: i32, month: u32, day: u32) -> Result<DateTime<Utc>, TimeError> {
    let date = NaiveDate::from_ymd_opt(year, month, day).ok_or(TimeError::OutOfRange)?;
    Ok(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).ok_or(TimeError::OutOfRange)?))
}

/// Convert a UTC year and one-based fractional ordinal day (as used in TLEs)
/// into the shared TAI timeline, applying the leap offset at the actual date.
pub fn tai_from_utc_ordinal(year: i32, day: f64) -> Result<TaiSeconds, TimeError> {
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
    Ok(TaiSeconds(tai_from_utc(utc).0 + f64::from(utc.timestamp_subsec_nanos()) * 1e-9))
}

// ---------- TT, GPS, TDB (all derived from TAI; never stored) ----------

pub fn tt_from_tai(t: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(t)? + TT_MINUS_TAI_SECONDS))
}

pub fn tai_from_tt(tt: TaiSeconds) -> Result<TaiSeconds, TimeError> {
    Ok(TaiSeconds(finite(tt)? - TT_MINUS_TAI_SECONDS))
}

pub fn tt_from_utc(dt: DateTime<Utc>) -> Result<TaiSeconds, TimeError> {
    tt_from_tai(tai_from_utc(dt))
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
    let days = tt.0 / 86_400.0 - 0.5;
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
    let dt = utc_from_tai(t)?;
    match format {
        TimeFormat::Iso8601 => Ok(dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()),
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

    fn unix_at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
        let date = NaiveDate::from_ymd_opt(year, month, day).unwrap();
        let dt = date.and_hms_opt(hour, minute, second).unwrap();
        Utc.from_utc_datetime(&dt).timestamp()
    }

    #[test]
    fn leap_offsets_are_versioned() {
        assert_eq!(tai_minus_utc(0), 10);
        assert_eq!(tai_minus_utc(1_483_228_800), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX), 37);
    }

    #[test]
    fn frozen_constant_is_2027_05_20() {
        assert_eq!(FROZEN_AFTER_UNIX, 1_810_771_200);
        assert_eq!(utc_date(2027, 5, 20).unwrap().timestamp(), FROZEN_AFTER_UNIX);
    }

    #[test]
    fn round_trip_utc() {
        let dt = utc_date(2026, 11, 8).unwrap();
        let tai = tai_from_utc(dt);
        let back = utc_from_tai(tai).unwrap();
        assert_eq!(back, dt);
    }

    #[test]
    fn freeze_is_after_2027_05_20() {
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX - 1), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX + 86_400 * 365), 37);
    }

    #[test]
    fn freeze_boundaries_do_not_add_leaps() {
        for (year, month, day) in [(2027, 5, 19), (2027, 5, 20), (2027, 5, 21)] {
            let unix = unix_at(year, month, day, 0, 0, 0);
            assert_eq!(tai_minus_utc(unix), FROZEN_OFFSET);
            let tai = tai_from_utc(utc_date(year, month, day).unwrap());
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
            let back = utc_from_tai(tai_from_utc(utc)).unwrap();
            assert_eq!(back, utc);
        }
    }

    #[test]
    fn historical_leap_2016_last_second() {
        assert_eq!(tai_minus_utc(unix_at(2016, 12, 31, 23, 59, 59)), 36);
        assert_eq!(tai_minus_utc(unix_at(2017, 1, 1, 0, 0, 0)), 37);
        assert_eq!(tai_minus_utc(unix_at(2017, 1, 2, 0, 0, 0)), 37);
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
        assert_eq!(tai_minus_utc(GPS_EPOCH_UNIX), 19);
        assert!((tai_from_utc(utc_date(1980, 1, 6).unwrap()).0 - GPS_EPOCH_TAI_SECONDS).abs() < 1e-9);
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
        let tai = tai_from_utc(Utc.from_utc_datetime(&dt));
        assert_eq!(format_time(tai, TimeFormat::UtcG).unwrap(), "2027-05-19 23:59:59.000");
        let dt = NaiveDate::from_ymd_opt(2027, 5, 20).unwrap().and_hms_opt(0, 0, 0).unwrap();
        let tai = tai_from_utc(Utc.from_utc_datetime(&dt));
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
