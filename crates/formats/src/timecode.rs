//! CCSDS ASCII time codes (CCSDS 301.0-B-4, ASCII calendar segmented time codes A and B) read in a
//! declared time system and converted to the internal exact TAI `Epoch`.
//!
//! Code A is `YYYY-MM-DDThh:mm:ss[.d..d][Z]` and code B is `YYYY-DDDThh:mm:ss[.d..d][Z]`. The rules
//! below are written from the standard's semantics; no standard text or example is copied.
//! - The full date and time of day are required; truncated codes are rejected.
//! - At most nine fractional-second digits (nanoseconds). Finer precision is refused, not rounded.
//! - Second 60 is accepted only in UTC and only where the versioned leap-second table has a
//!   positive leap second. From the 2027-05-20 freeze on (CGPM-2026) it is always refused.
//! - Calendar arithmetic goes through chrono. TAI, TT and GPS are fixed offsets from TAI; TDB uses
//!   the `stkcraft-time` single-sine model, whose accuracy is unverified.
//! - Input is hostile: at most 64 bytes, ASCII only, no panics. Raw text is never traced.

use std::fmt;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use stkcraft_time::{ClockReading, ClockScale, Epoch, TimeError};
use stkcraft_trace::json;

/// Longest accepted time code. A full code with nine fractional digits is 30 bytes.
pub const MAX_TIME_CODE_BYTES: usize = 64;
const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Time systems this program converts to TAI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeSystem {
    Utc,
    Tai,
    Tt,
    Gps,
    Tdb,
}

/// Time-system names used by ODM 502.0-B-3 that are legal but not convertible here.
const RECOGNISED_UNSUPPORTED: [&str; 7] = ["GMST", "MET", "MRT", "SCLK", "TCB", "TCG", "UT1"];

impl TimeSystem {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utc => "UTC",
            Self::Tai => "TAI",
            Self::Tt => "TT",
            Self::Gps => "GPS",
            Self::Tdb => "TDB",
        }
    }

    /// Parse a `TIME_SYSTEM` value, ignoring ASCII case and surrounding whitespace. A recognised
    /// but unconvertible system is `UnsupportedTimeSystem`; anything else is `UnknownTimeSystem`.
    /// Traced as `formats::timecode::TimeSystem::parse` (length and result only, never the text).
    pub fn parse(text: &str) -> Result<Self, TimeCodeError> {
        let result = Self::parse_untraced(text);
        stkcraft_trace::function_result("formats::timecode::TimeSystem::parse", || {
            json!({
                "input": {"bytes": text.len()},
                "output": {"time_system": result.as_ref().ok().map(|system| system.as_str())},
                "error_class": result.as_ref().err().map(TimeCodeError::class),
            })
        });
        result
    }

    fn parse_untraced(text: &str) -> Result<Self, TimeCodeError> {
        let name = text.trim();
        if name.len() > MAX_TIME_CODE_BYTES || !name.is_ascii() {
            return Err(TimeCodeError::UnknownTimeSystem);
        }
        let upper = name.to_ascii_uppercase();
        match upper.as_str() {
            "UTC" => Ok(Self::Utc),
            "TAI" => Ok(Self::Tai),
            "TT" => Ok(Self::Tt),
            "GPS" => Ok(Self::Gps),
            "TDB" => Ok(Self::Tdb),
            other => match RECOGNISED_UNSUPPORTED.iter().find(|known| **known == other) {
                Some(known) => Err(TimeCodeError::UnsupportedTimeSystem(known)),
                None => Err(TimeCodeError::UnknownTimeSystem),
            },
        }
    }
}

/// Why a time code or time system was refused. `class` is a stable, text-free identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimeCodeError {
    Malformed(&'static str),
    InvalidDate,
    InvalidTimeOfDay,
    TooPrecise,
    LeapSecondOutsideUtc,
    LeapSecondNotInTable,
    LeapSecondAfterFreeze,
    BeforeUtcTable,
    OutOfRange,
    UnsupportedTimeSystem(&'static str),
    UnknownTimeSystem,
}

impl TimeCodeError {
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed",
            Self::InvalidDate => "invalid_date",
            Self::InvalidTimeOfDay => "invalid_time_of_day",
            Self::TooPrecise => "too_precise",
            Self::LeapSecondOutsideUtc => "leap_second_outside_utc",
            Self::LeapSecondNotInTable => "leap_second_not_in_table",
            Self::LeapSecondAfterFreeze => "leap_second_after_freeze",
            Self::BeforeUtcTable => "before_utc_table",
            Self::OutOfRange => "out_of_range",
            Self::UnsupportedTimeSystem(_) => "unsupported_time_system",
            Self::UnknownTimeSystem => "unknown_time_system",
        }
    }
}

impl fmt::Display for TimeCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(what) => write!(f, "malformed CCSDS ASCII time code: {what}"),
            Self::InvalidDate => f.write_str("time code names a date that does not exist"),
            Self::InvalidTimeOfDay => f.write_str("time code hour, minute or second is out of range"),
            Self::TooPrecise => f.write_str("time code has more than nine fractional-second digits"),
            Self::LeapSecondOutsideUtc => f.write_str("second 60 is only valid in UTC"),
            Self::LeapSecondNotInTable => f.write_str("UTC leap second is not in the published table"),
            Self::LeapSecondAfterFreeze => f.write_str("no UTC leap seconds exist from 2027-05-20 on (CGPM-2026)"),
            Self::BeforeUtcTable => f.write_str("UTC before 1972 is not supported"),
            Self::OutOfRange => f.write_str("time code is outside the supported epoch range"),
            Self::UnsupportedTimeSystem(name) => write!(f, "time system {name} is valid but not supported"),
            Self::UnknownTimeSystem => f.write_str("unknown time system"),
        }
    }
}

impl std::error::Error for TimeCodeError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fields {
    date: NaiveDate,
    hour: u32,
    minute: u32,
    second: u32,
    nanos: u32,
    day_of_year: bool,
}

fn digits(text: &str, expected: usize, what: &'static str) -> Result<u32, TimeCodeError> {
    if text.len() != expected || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TimeCodeError::Malformed(what));
    }
    text.parse::<u32>().map_err(|_| TimeCodeError::Malformed(what))
}

fn fraction_nanos(text: &str) -> Result<u32, TimeCodeError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TimeCodeError::Malformed("fractional seconds"));
    }
    if text.len() > 9 {
        return Err(TimeCodeError::TooPrecise);
    }
    let value = text.parse::<u32>().map_err(|_| TimeCodeError::Malformed("fractional seconds"))?;
    let missing_digits = u32::try_from(text.len()).ok().and_then(|digits| 9_u32.checked_sub(digits)).ok_or(TimeCodeError::TooPrecise)?;
    let scale = 10_u32.checked_pow(missing_digits).ok_or(TimeCodeError::Malformed("fractional seconds"))?;
    value.checked_mul(scale).ok_or(TimeCodeError::Malformed("fractional seconds"))
}

fn split_fields(text: &str) -> Result<Fields, TimeCodeError> {
    if text.len() > MAX_TIME_CODE_BYTES || !text.is_ascii() {
        return Err(TimeCodeError::Malformed("length or characters"));
    }
    let body = text.trim();
    let body = body.strip_suffix('Z').unwrap_or(body);
    let (date_text, time_text) = body.split_once('T').ok_or(TimeCodeError::Malformed("missing T separator"))?;
    let (year_text, rest) = date_text.split_once('-').ok_or(TimeCodeError::Malformed("date"))?;
    let year = i32::try_from(digits(year_text, 4, "year")?).map_err(|_| TimeCodeError::Malformed("year"))?;
    let (day_of_year, date) = match rest.split_once('-') {
        Some((month, day)) => (false, NaiveDate::from_ymd_opt(year, digits(month, 2, "month")?, digits(day, 2, "day")?)),
        None => (true, NaiveDate::from_yo_opt(year, digits(rest, 3, "day of year")?)),
    };
    let date = date.ok_or(TimeCodeError::InvalidDate)?;
    let mut parts = time_text.split(':');
    let hour = digits(parts.next().unwrap_or_default(), 2, "hour")?;
    let minute = digits(parts.next().unwrap_or_default(), 2, "minute")?;
    let seconds_text = parts.next().ok_or(TimeCodeError::Malformed("seconds"))?;
    if parts.next().is_some() {
        return Err(TimeCodeError::Malformed("time of day"));
    }
    let (whole, nanos) = match seconds_text.split_once('.') {
        Some((whole, fraction)) => (whole, fraction_nanos(fraction)?),
        None => (seconds_text, 0),
    };
    let second = digits(whole, 2, "seconds")?;
    if hour > 23 || minute > 59 || second > 60 {
        return Err(TimeCodeError::InvalidTimeOfDay);
    }
    Ok(Fields { date, hour, minute, second, nanos, day_of_year })
}

fn from_time_error(error: TimeError) -> TimeCodeError {
    match error {
        TimeError::BeforeUtcTable => TimeCodeError::BeforeUtcTable,
        TimeError::InvalidLeapSecond => TimeCodeError::LeapSecondNotInTable,
        _ => TimeCodeError::OutOfRange,
    }
}

/// Whole-second label at midnight-relative offset; chrono rejects impossible values.
fn whole_second_label(fields: &Fields, second: u32) -> Result<NaiveDateTime, TimeCodeError> {
    fields.date.and_hms_opt(fields.hour, fields.minute, second).ok_or(TimeCodeError::InvalidTimeOfDay)
}

/// Nanoseconds from `origin` to the label, with whole seconds differenced by chrono.
fn nanos_since(fields: &Fields, origin: NaiveDateTime) -> Result<i128, TimeCodeError> {
    let label = whole_second_label(fields, fields.second)?;
    let seconds = i128::from(label.signed_duration_since(origin).num_seconds());
    seconds.checked_mul(NANOS_PER_SECOND).and_then(|value| value.checked_add(i128::from(fields.nanos))).ok_or(TimeCodeError::OutOfRange)
}

fn midnight_2000(hour: u32) -> Result<NaiveDateTime, TimeCodeError> {
    NaiveDate::from_ymd_opt(2000, 1, 1).and_then(|date| date.and_hms_opt(hour, 0, 0)).ok_or(TimeCodeError::OutOfRange)
}

fn on_or_after_freeze(date: NaiveDate) -> Result<bool, TimeCodeError> {
    let midnight = date.and_hms_opt(0, 0, 0).ok_or(TimeCodeError::OutOfRange)?;
    Ok(Utc.from_utc_datetime(&midnight).timestamp() >= stkcraft_time::FROZEN_AFTER_UNIX)
}

fn to_epoch(fields: &Fields, system: TimeSystem) -> Result<Epoch, TimeCodeError> {
    if fields.second == 60 {
        if system != TimeSystem::Utc {
            return Err(TimeCodeError::LeapSecondOutsideUtc);
        }
        if on_or_after_freeze(fields.date)? {
            return Err(TimeCodeError::LeapSecondAfterFreeze);
        }
        // chrono represents a leap second as second 59 with a nanosecond field of 1e9 or more.
        let time =
            NaiveTime::from_hms_nano_opt(fields.hour, fields.minute, 59, 1_000_000_000 + fields.nanos).ok_or(TimeCodeError::InvalidTimeOfDay)?;
        return Epoch::from_utc(Utc.from_utc_datetime(&fields.date.and_time(time))).map_err(from_time_error);
    }
    match system {
        TimeSystem::Utc => {
            let time =
                NaiveTime::from_hms_nano_opt(fields.hour, fields.minute, fields.second, fields.nanos).ok_or(TimeCodeError::InvalidTimeOfDay)?;
            Epoch::from_utc(Utc.from_utc_datetime(&fields.date.and_time(time))).map_err(from_time_error)
        }
        TimeSystem::Tai | TimeSystem::Tt | TimeSystem::Gps => {
            let scale = match system {
                TimeSystem::Tt => ClockScale::Tt,
                TimeSystem::Gps => ClockScale::Gps,
                _ => ClockScale::Tai,
            };
            let nanoseconds = nanos_since(fields, midnight_2000(0)?)?;
            ClockReading::from_nanoseconds(scale, nanoseconds).to_epoch().map_err(from_time_error)
        }
        TimeSystem::Tdb => {
            // TDB seconds since J2000.0 TDB (2000-01-01T12:00:00 TDB); the model is unverified.
            let nanoseconds = nanos_since(fields, midnight_2000(12)?)?;
            let seconds = nanoseconds as f64 / 1.0e9;
            stkcraft_time::epoch_from_tdb_seconds_since_j2000(seconds).map_err(from_time_error)
        }
    }
}

/// Parse a CCSDS ASCII time code (code A or B) in `system` to the exact TAI epoch it names.
/// Traced as `formats::timecode::parse_ascii_time`: time system, byte length, code variant and
/// leap-second flag in; the TAI epoch or an error class out; the raw text is never recorded.
pub fn parse_ascii_time(text: &str, system: TimeSystem) -> Result<Epoch, TimeCodeError> {
    let fields = split_fields(text);
    let result = fields.clone().and_then(|fields| to_epoch(&fields, system));
    stkcraft_trace::function_result("formats::timecode::parse_ascii_time", || {
        json!({
            "input": {
                "time_system": system.as_str(),
                "bytes": text.len(),
                "variant": fields.as_ref().ok().map(|fields| if fields.day_of_year { "day_of_year" } else { "calendar" }),
                "leap_second": fields.as_ref().ok().map(|fields| fields.second == 60),
            },
            "output": {"epoch_tai": result.as_ref().ok().and_then(|epoch| epoch.parts().ok())},
            "error_class": result.as_ref().err().map(TimeCodeError::class),
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(text: &str) -> Epoch {
        parse_ascii_time(text, TimeSystem::Utc).unwrap()
    }

    fn nanos_between(later: Epoch, earlier: Epoch) -> i128 {
        later.tai_nanoseconds() - earlier.tai_nanoseconds()
    }

    fn class(text: &str, system: TimeSystem) -> &'static str {
        parse_ascii_time(text, system).unwrap_err().class()
    }

    #[test]
    fn every_time_system_names_the_epoch_origin_at_its_published_offset() {
        // The internal origin is 2000-01-01T00:00:00 UTC = 00:00:32 TAI = 00:01:04.184 TT = 00:00:13 GPS.
        let origin = Epoch::from_tai_nanoseconds(0);
        assert_eq!(utc("2000-01-01T00:00:00Z"), origin);
        assert_eq!(parse_ascii_time("2000-01-01T00:00:32", TimeSystem::Tai).unwrap(), origin);
        assert_eq!(parse_ascii_time("2000-01-01T00:01:04.184", TimeSystem::Tt).unwrap(), origin);
        assert_eq!(parse_ascii_time("2000-01-01T00:00:13", TimeSystem::Gps).unwrap(), origin);
        // After the 2017 leap second, TAI - UTC = 37 s.
        assert_eq!(utc("2026-01-01T00:00:00Z"), parse_ascii_time("2026-01-01T00:00:37", TimeSystem::Tai).unwrap());
        // J2000.0 TDB reads zero TDB seconds in the time crate's model.
        let j2000_tdb = parse_ascii_time("2000-01-01T12:00:00", TimeSystem::Tdb).unwrap();
        assert!(stkcraft_time::tdb_seconds_since_j2000(j2000_tdb).abs() < 1e-6);
    }

    #[test]
    fn calendar_and_day_of_year_codes_name_the_same_instant() {
        assert_eq!(utc("2024-060T06:30:15.25Z"), utc("2024-02-29T06:30:15.25Z"));
        assert_eq!(utc("2016-366T23:59:60.5"), utc("2016-12-31T23:59:60.5Z"));
        assert_eq!(nanos_between(utc("2026-01-01T00:00:00.000000001"), utc("2026-01-01T00:00:00Z")), 1);
    }

    #[test]
    fn historical_leap_seconds_parse_and_the_freeze_adds_none() {
        let before = utc("2016-12-31T23:59:59Z");
        let leap = utc("2016-12-31T23:59:60.5Z");
        let after = utc("2017-01-01T00:00:00Z");
        assert_eq!(nanos_between(leap, before), 1_500_000_000);
        assert_eq!(nanos_between(after, leap), 500_000_000);
        assert!(parse_ascii_time("2015-06-30T23:59:60Z", TimeSystem::Utc).is_ok());
        assert_eq!(class("2016-06-30T23:59:60Z", TimeSystem::Utc), "leap_second_not_in_table");
        // 2027-05-19/20 boundary: consecutive nanoseconds, no inserted second.
        assert_eq!(nanos_between(utc("2027-05-20T00:00:00Z"), utc("2027-05-19T23:59:59.999999999Z")), 1);
        assert_eq!(class("2027-06-30T23:59:60Z", TimeSystem::Utc), "leap_second_after_freeze");
        assert_eq!(class("2030-12-31T23:59:60Z", TimeSystem::Utc), "leap_second_after_freeze");
        assert_eq!(class("2016-12-31T23:59:60", TimeSystem::Tai), "leap_second_outside_utc");
        assert_eq!(class("1971-06-30T00:00:00Z", TimeSystem::Utc), "before_utc_table");
    }

    #[test]
    fn malformed_and_hostile_codes_are_refused_without_panicking() {
        for (text, expected) in [
            ("2026-02-30T00:00:00", "invalid_date"),
            ("2025-366T00:00:00", "invalid_date"),
            ("2026-01-01T24:00:00", "invalid_time_of_day"),
            ("2026-01-01T00:60:00", "invalid_time_of_day"),
            ("2026-01-01T00:00:61", "invalid_time_of_day"),
            ("2026-01-01T00:00:00.1234567891", "too_precise"),
            ("2026-01-01T00:00:00.", "malformed"),
            ("2026-01-01 00:00:00", "malformed"),
            ("2026-01-01T00:00", "malformed"),
            ("2026-01-01T00:00:00:00", "malformed"),
            ("2026-01-01T00:00:00+01:00", "malformed"),
            ("2026-1-01T00:00:00", "malformed"),
            ("+2026-01-01T00:00:00", "malformed"),
            ("2026-01-01T00:00:00ZZ", "malformed"),
            ("2026-01-01T00:00:0\u{663}", "malformed"),
            ("", "malformed"),
        ] {
            assert_eq!(class(text, TimeSystem::Utc), expected, "{text:?}");
        }
        let long = format!("2026-01-01T00:00:00.{}", "0".repeat(MAX_TIME_CODE_BYTES));
        assert_eq!(class(&long, TimeSystem::Utc), "malformed");
    }

    #[test]
    fn time_systems_are_parsed_or_refused_by_class() {
        assert_eq!(TimeSystem::parse("UTC").unwrap(), TimeSystem::Utc);
        assert_eq!(TimeSystem::parse(" tdb ").unwrap(), TimeSystem::Tdb);
        assert_eq!(TimeSystem::parse("gps").unwrap(), TimeSystem::Gps);
        assert_eq!(TimeSystem::parse("TT").unwrap(), TimeSystem::Tt);
        assert_eq!(TimeSystem::parse("TAI").unwrap(), TimeSystem::Tai);
        assert_eq!(TimeSystem::parse("UT1").unwrap_err(), TimeCodeError::UnsupportedTimeSystem("UT1"));
        assert_eq!(TimeSystem::parse("tcb").unwrap_err(), TimeCodeError::UnsupportedTimeSystem("TCB"));
        assert_eq!(TimeSystem::parse("LOCAL").unwrap_err(), TimeCodeError::UnknownTimeSystem);
        assert_eq!(TimeSystem::parse(&"U".repeat(1_000)).unwrap_err(), TimeCodeError::UnknownTimeSystem);
    }

    mod traces {
        use super::*;
        use std::sync::{Arc, Mutex};
        use stkcraft_trace::{Sink, Value};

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

        fn traces(function: &str, run: impl FnOnce()) -> Vec<Value> {
            let sink = Arc::new(Capture::default());
            let guard = stkcraft_trace::install(sink.clone());
            run();
            drop(guard);
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
        }

        #[test]
        fn parsing_traces_system_variant_and_epoch_but_never_the_text() {
            let records = traces("formats::timecode::parse_ascii_time", || {
                utc("2016-366T23:59:60.5");
            });
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["time_system"], "UTC");
            assert_eq!(records[0]["input"]["variant"], "day_of_year");
            assert_eq!(records[0]["input"]["leap_second"], true);
            assert!(records[0]["output"]["epoch_tai"].is_object());
            assert!(records[0]["error_class"].is_null());
            assert!(!records[0].to_string().contains("2016-366"), "raw text must not be traced");
            let failed = traces("formats::timecode::parse_ascii_time", || {
                assert!(parse_ascii_time("2030-12-31T23:59:60Z", TimeSystem::Utc).is_err());
            });
            assert_eq!(failed[0]["error_class"], "leap_second_after_freeze");
            assert!(failed[0]["output"]["epoch_tai"].is_null());
            let systems = traces("formats::timecode::TimeSystem::parse", || {
                assert!(TimeSystem::parse("SECRET-NAME").is_err());
            });
            assert_eq!(systems[0]["error_class"], "unknown_time_system");
            assert!(!systems[0].to_string().contains("SECRET"));
        }
    }
}
