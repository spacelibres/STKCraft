//! Exact instants and durations; floating-point values are confined to numerical boundaries.
use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use crate::{LEAPS, TAI_EPOCH_OFFSET, TAI_EPOCH_UNIX, TimeError, tai_minus_utc};

const NANOS_PER_SECOND: i128 = 1_000_000_000;
// Preserve integer JSON values even in consumers whose number type is IEEE-754 double.
const MAX_PORTABLE_SECONDS: i64 = 9_007_199_254_740_991;

/// A signed interval in SI nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeSpan(i128);

impl TimeSpan {
    pub const fn from_nanoseconds(nanoseconds: i128) -> Self {
        Self(nanoseconds)
    }
    pub const fn as_nanoseconds(self) -> i128 {
        self.0
    }

    pub fn seconds_f64(self) -> f64 {
        stkcraft_trace::function(
            "TimeSpan::seconds_f64",
            || serde_json::json!({"duration_nanoseconds":self.0.to_string()}),
            || {
                let whole = self.0 / NANOS_PER_SECOND;
                let fraction = self.0 % NANOS_PER_SECOND;
                whole as f64 + fraction as f64 / 1e9
            },
            |value| serde_json::json!({"seconds":value}),
        )
    }

    /// Convert a floating-point duration at a numerical interface, rounded to nanoseconds.
    pub fn from_seconds_f64(seconds: f64) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "TimeSpan::from_seconds_f64",
            || serde_json::json!({"seconds":seconds}),
            || {
                // Keep conversion inside the calendar-supported range and avoid saturating float casts.
                if !seconds.is_finite() || seconds.abs() > 10_000_000_000_000.0 {
                    return Err(TimeError::OutOfRange);
                }
                let whole = seconds.trunc() as i64;
                let fraction = ((seconds - whole as f64) * 1e9).round() as i64;
                Ok(Self(i128::from(whole) * NANOS_PER_SECOND + i128::from(fraction)))
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","duration_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }
}

/// An instant on the TAI timeline, relative to 2000-01-01T00:00:00 UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Epoch(i128);

impl std::fmt::Display for Epoch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let trace = stkcraft_trace::begin("TimeSpan::fmt", || serde_json::json!({"duration_nanoseconds":self.0.to_string()}));
        #[allow(clippy::redundant_closure_call)]
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let result = (|| {
            let magnitude = self.0.unsigned_abs();
            let whole = magnitude / NANOS_PER_SECOND as u128;
            let fraction = magnitude % NANOS_PER_SECOND as u128;
            let sign = if self.0 < 0 { "-" } else { "" };
            if fraction == 0 { write!(formatter, "{sign}{whole}") } else { write!(formatter, "{sign}{whole}.{fraction:09}") }
        })();
        stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"}}));
        result
    }
}

/// Exact portable storage of TAI seconds relative to the epoch, with a nonnegative fractional part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EpochParts {
    pub seconds: i64,
    pub nanoseconds: u32,
}

impl Serialize for Epoch {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let trace = stkcraft_trace::begin("Epoch::serialize", || serde_json::json!({"tai_nanoseconds":self.0.to_string()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let result = (|| self.parts().map_err(serde::ser::Error::custom)?.serialize(serializer))();
        stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"}}));
        result
    }
}

impl<'de> Deserialize<'de> for Epoch {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let trace = stkcraft_trace::begin("Epoch::deserialize", || serde_json::json!({"input":"serializer"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let result = (|| Self::from_parts(EpochParts::deserialize(deserializer)?).map_err(serde::de::Error::custom))();
        stkcraft_trace::finish(trace, || match &result {
            Ok(epoch) => serde_json::json!({"status":"ok","tai_nanoseconds":epoch.0.to_string()}),
            Err(_) => serde_json::json!({"status":"error"}),
        });
        result
    }
}

/// Continuous clock readings whose calendar origin is 2000-01-01 00:00:00 in that scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockScale {
    Tai,
    Tt,
    Gps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockReading {
    scale: ClockScale,
    nanoseconds: i128,
}

impl ClockScale {
    fn epoch_offset_nanoseconds(self) -> i128 {
        stkcraft_trace::function(
            "ClockScale::epoch_offset_nanoseconds",
            || serde_json::json!({"scale":format!("{self:?}")}),
            || match self {
                Self::Tai => 32_000_000_000,
                Self::Tt => 64_184_000_000,
                Self::Gps => 13_000_000_000,
            },
            |value| serde_json::json!({"offset_nanoseconds":value.to_string()}),
        )
    }
}

impl ClockReading {
    pub const fn from_nanoseconds(scale: ClockScale, nanoseconds: i128) -> Self {
        Self { scale, nanoseconds }
    }
    pub const fn nanoseconds_since_2000_midnight(self) -> i128 {
        self.nanoseconds
    }
    pub const fn scale(self) -> ClockScale {
        self.scale
    }
    pub fn to_epoch(self) -> Result<Epoch, TimeError> {
        stkcraft_trace::function(
            "ClockReading::to_epoch",
            || serde_json::json!({"scale":format!("{:?}",self.scale),"reading_nanoseconds":self.nanoseconds.to_string()}),
            || self.nanoseconds.checked_sub(self.scale.epoch_offset_nanoseconds()).map(Epoch).ok_or(TimeError::OutOfRange),
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.tai_nanoseconds().to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }
}

impl Epoch {
    pub const fn from_tai_nanoseconds(nanoseconds: i128) -> Self {
        Self(nanoseconds)
    }
    pub const fn tai_nanoseconds(self) -> i128 {
        self.0
    }

    pub fn from_parts(parts: EpochParts) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::from_parts",
            || serde_json::json!({"seconds":parts.seconds,"nanoseconds":parts.nanoseconds}),
            || {
                if parts.nanoseconds >= 1_000_000_000 || !(-MAX_PORTABLE_SECONDS..=MAX_PORTABLE_SECONDS).contains(&parts.seconds) {
                    return Err(TimeError::OutOfRange);
                }
                Ok(Self(i128::from(parts.seconds) * NANOS_PER_SECOND + i128::from(parts.nanoseconds)))
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn parts(self) -> Result<EpochParts, TimeError> {
        stkcraft_trace::function(
            "Epoch::parts",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string()}),
            || {
                let seconds = i64::try_from(self.0.div_euclid(NANOS_PER_SECOND)).map_err(|_| TimeError::OutOfRange)?;
                if !(-MAX_PORTABLE_SECONDS..=MAX_PORTABLE_SECONDS).contains(&seconds) {
                    return Err(TimeError::OutOfRange);
                }
                let nanoseconds = u32::try_from(self.0.rem_euclid(NANOS_PER_SECOND)).map_err(|_| TimeError::OutOfRange)?;
                Ok(EpochParts { seconds, nanoseconds })
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","seconds":v.seconds,"nanoseconds":v.nanoseconds}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    /// Construct from a numerical TAI-seconds boundary; existing float precision cannot be recovered.
    pub fn from_tai_seconds_f64(seconds: f64) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::from_tai_seconds_f64",
            || serde_json::json!({"tai_seconds":seconds}),
            || Ok(Self(TimeSpan::from_seconds_f64(seconds)?.0)),
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    /// Parse decimal TAI seconds exactly; at most nine fractional digits are accepted.
    pub fn from_tai_seconds_decimal(text: &str) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::from_tai_seconds_decimal",
            || serde_json::json!({"input_length":text.len(),"numeric_input":if text.len() <= 32 && text.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'+') {Some(text)} else {None}}),
            || {
                let text = text.trim();
                let (negative, magnitude) = match text.as_bytes().first() {
                    Some(b'-') => (true, &text[1..]),
                    Some(b'+') => (false, &text[1..]),
                    _ => (false, text),
                };
                let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
                if whole.is_empty()
                    || whole.len() > 19
                    || !whole.bytes().all(|byte| byte.is_ascii_digit())
                    || fraction.len() > 9
                    || !fraction.bytes().all(|byte| byte.is_ascii_digit())
                    || (magnitude.ends_with('.') && fraction.is_empty())
                {
                    return Err(TimeError::OutOfRange);
                }
                let seconds = whole.parse::<i128>().map_err(|_| TimeError::OutOfRange)?;
                let fractional = if fraction.is_empty() {
                    0
                } else {
                    fraction.parse::<i128>().map_err(|_| TimeError::OutOfRange)? * 10_i128.pow((9 - fraction.len()) as u32)
                };
                let nanos = seconds * NANOS_PER_SECOND + fractional;
                let epoch = Self(if negative { -nanos } else { nanos });
                epoch.parts()?;
                Ok(epoch)
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    /// Approximate seconds for numerical APIs that require f64; may lose nanosecond precision.
    pub fn tai_seconds_f64(self) -> f64 {
        stkcraft_trace::function(
            "Epoch::tai_seconds_f64",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string()}),
            || {
                let whole = self.0 / NANOS_PER_SECOND;
                let fraction = self.0 % NANOS_PER_SECOND;
                whole as f64 + fraction as f64 / 1e9
            },
            |value| serde_json::json!({"tai_seconds":value}),
        )
    }

    pub fn from_utc(utc: DateTime<Utc>) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::from_utc",
            || serde_json::json!({"utc":utc.to_rfc3339()}),
            || {
                let unix = utc.timestamp();
                let offset = tai_minus_utc(unix)?;
                let nanos = utc.timestamp_subsec_nanos();
                if nanos >= 1_000_000_000 && !LEAPS.iter().any(|(at, next)| unix.checked_add(1) == Some(*at) && *next == offset + 1) {
                    return Err(TimeError::InvalidLeapSecond);
                }
                let seconds = i128::from(unix) - i128::from(TAI_EPOCH_UNIX) + i128::from(offset - TAI_EPOCH_OFFSET);
                Ok(Self(seconds * NANOS_PER_SECOND + i128::from(nanos)))
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn to_utc(self) -> Result<DateTime<Utc>, TimeError> {
        stkcraft_trace::function(
            "Epoch::to_utc",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string()}),
            || {
                let mut previous = 10;
                for (at, offset) in LEAPS.iter().skip(1) {
                    let seconds = i128::from(*at) - i128::from(TAI_EPOCH_UNIX) + i128::from(previous - TAI_EPOCH_OFFSET);
                    let start = seconds * NANOS_PER_SECOND;
                    if self.0 >= start && self.0 < start + NANOS_PER_SECOND {
                        let fraction = u32::try_from(self.0 - start).map_err(|_| TimeError::OutOfRange)?;
                        return Utc.timestamp_opt(at - 1, 1_000_000_000 + fraction).single().ok_or(TimeError::OutOfRange);
                    }
                    previous = *offset;
                }
                let first = (i128::from(63_072_000_i64 - TAI_EPOCH_UNIX) + i128::from(10 - TAI_EPOCH_OFFSET)) * NANOS_PER_SECOND;
                if self.0 < first {
                    return Err(TimeError::BeforeUtcTable);
                }
                let mut offset = 10;
                for (at, value) in LEAPS {
                    let transition = (i128::from(*at) - i128::from(TAI_EPOCH_UNIX) + i128::from(*value - TAI_EPOCH_OFFSET)) * NANOS_PER_SECOND;
                    if self.0 >= transition {
                        offset = *value;
                    }
                }
                let whole = self.0.div_euclid(NANOS_PER_SECOND);
                let fraction = u32::try_from(self.0.rem_euclid(NANOS_PER_SECOND)).map_err(|_| TimeError::OutOfRange)?;
                let unix = whole
                    .checked_add(i128::from(TAI_EPOCH_UNIX))
                    .and_then(|value| value.checked_sub(i128::from(offset - TAI_EPOCH_OFFSET)))
                    .and_then(|value| i64::try_from(value).ok())
                    .ok_or(TimeError::OutOfRange)?;
                Utc.timestamp_opt(unix, fraction).single().ok_or(TimeError::OutOfRange)
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","utc":v.to_rfc3339()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn reading(self, scale: ClockScale) -> Result<ClockReading, TimeError> {
        stkcraft_trace::function(
            "Epoch::reading",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string(),"scale":format!("{scale:?}")}),
            || {
                let nanoseconds = self.0.checked_add(scale.epoch_offset_nanoseconds()).ok_or(TimeError::OutOfRange)?;
                Ok(ClockReading { scale, nanoseconds })
            },
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","nanoseconds":v.nanoseconds.to_string(),"scale":format!("{:?}",v.scale)}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn checked_add(self, span: TimeSpan) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::checked_add",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string(),"duration_nanoseconds":span.0.to_string()}),
            || self.0.checked_add(span.0).map(Self).ok_or(TimeError::OutOfRange),
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn checked_sub(self, span: TimeSpan) -> Result<Self, TimeError> {
        stkcraft_trace::function(
            "Epoch::checked_sub",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string(),"duration_nanoseconds":span.0.to_string()}),
            || self.0.checked_sub(span.0).map(Self).ok_or(TimeError::OutOfRange),
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","tai_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub fn duration_since(self, earlier: Self) -> Result<TimeSpan, TimeError> {
        stkcraft_trace::function(
            "Epoch::duration_since",
            || serde_json::json!({"tai_nanoseconds":self.0.to_string(),"earlier_tai_nanoseconds":earlier.0.to_string()}),
            || self.0.checked_sub(earlier.0).map(TimeSpan).ok_or(TimeError::OutOfRange),
            |value: &Result<_, TimeError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","duration_nanoseconds":v.0.to_string()}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }
}
