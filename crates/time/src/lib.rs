//! Time scales. Internal time is TAI seconds; UTC is derived through a versioned leap-second table.
//! See docs/leap-seconds.md and docs/adr/0006-leap-second-policy.md.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use thiserror::Error;

/// Seconds on the TAI timescale since 2000-01-01T00:00:00 UTC (TAI-UTC = 32 s there).
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct TaiSeconds(pub f64);

pub const TAI_EPOCH_UNIX: i64 = 946_684_800; // 2000-01-01T00:00:00Z
pub const TAI_EPOCH_OFFSET: i32 = 32;
pub const FROZEN_AFTER_UNIX: i64 = 1_779_235_200; // 2027-05-20T00:00:00Z
pub const FROZEN_OFFSET: i32 = 37;
pub const POLICY_ID: &str = "CGPM-2026";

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

pub fn leap_second_policy() -> (String, i64, i32) {
    (POLICY_ID.to_string(), FROZEN_AFTER_UNIX, FROZEN_OFFSET)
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

pub fn format_utc(t: TaiSeconds) -> Result<String, TimeError> {
    Ok(utc_from_tai(t)?.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
}

pub fn minutes_to_seconds(minutes: f64) -> f64 {
    minutes * 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_offsets_are_versioned() {
        assert_eq!(tai_minus_utc(0), 10);
        assert_eq!(tai_minus_utc(1_483_228_800), 37);
        assert_eq!(tai_minus_utc(FROZEN_AFTER_UNIX), 37);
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
}
