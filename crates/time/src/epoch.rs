//! Exact instants and durations; floating-point values are confined to numerical boundaries.
use chrono::{DateTime, Datelike, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
use stkcraft_trace::{function_result, json};

use crate::{TAI_EPOCH_OFFSET, TimeError, mission_lsk, provider};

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
        let whole = self.0 / NANOS_PER_SECOND;
        let fraction = self.0 % NANOS_PER_SECOND;
        whole as f64 + fraction as f64 / 1e9
    }

    /// Convert a floating-point duration at a numerical interface, rounded to nanoseconds.
    pub fn from_seconds_f64(seconds: f64) -> Result<Self, TimeError> {
        // Keep conversion inside the calendar-supported range and avoid saturating float casts.
        if !seconds.is_finite() || seconds.abs() > 10_000_000_000_000.0 {
            return Err(TimeError::OutOfRange);
        }
        let whole = seconds.trunc() as i64;
        let fraction = ((seconds - whole as f64) * 1e9).round() as i64;
        Ok(Self(i128::from(whole) * NANOS_PER_SECOND + i128::from(fraction)))
    }
}

/// An instant on the TAI timeline, relative to 2000-01-01T00:00:00 UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Epoch(i128);

impl std::fmt::Display for Epoch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let magnitude = self.0.unsigned_abs();
        let whole = magnitude / NANOS_PER_SECOND as u128;
        let fraction = magnitude % NANOS_PER_SECOND as u128;
        let sign = if self.0 < 0 { "-" } else { "" };
        if fraction == 0 { write!(formatter, "{sign}{whole}") } else { write!(formatter, "{sign}{whole}.{fraction:09}") }
    }
}

/// Exact portable storage of TAI seconds relative to the epoch, with a nonnegative fractional part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
        self.parts().map_err(serde::ser::Error::custom)?.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Epoch {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::from_parts(EpochParts::deserialize(deserializer)?).map_err(serde::de::Error::custom)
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
        match self {
            Self::Tai => i128::from(TAI_EPOCH_OFFSET) * NANOS_PER_SECOND,
            Self::Tt => 64_184_000_000,
            Self::Gps => 13_000_000_000,
        }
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
        self.nanoseconds.checked_sub(self.scale.epoch_offset_nanoseconds()).map(Epoch).ok_or(TimeError::OutOfRange)
    }
}

/// Derived model inputs. The one-based UTC day and seconds are distinct
/// from the zero-based fraction of the year used by geomagnetic models.
/// Very close to year end binary64 may round up. In that case leave the
/// year fraction absent instead of selecting the following coefficient epoch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelUtc {
    pub day_of_year: u32,
    pub seconds_of_day: f64,
    pub decimal_year: Option<f64>,
}

impl Epoch {
    pub const fn from_tai_nanoseconds(nanoseconds: i128) -> Self {
        Self(nanoseconds)
    }
    pub const fn tai_nanoseconds(self) -> i128 {
        self.0
    }

    pub fn from_parts(parts: EpochParts) -> Result<Self, TimeError> {
        if parts.nanoseconds >= 1_000_000_000 || !(-MAX_PORTABLE_SECONDS..=MAX_PORTABLE_SECONDS).contains(&parts.seconds) {
            return Err(TimeError::OutOfRange);
        }
        Ok(Self(i128::from(parts.seconds) * NANOS_PER_SECOND + i128::from(parts.nanoseconds)))
    }

    pub fn parts(self) -> Result<EpochParts, TimeError> {
        let seconds = i64::try_from(self.0.div_euclid(NANOS_PER_SECOND)).map_err(|_| TimeError::OutOfRange)?;
        if !(-MAX_PORTABLE_SECONDS..=MAX_PORTABLE_SECONDS).contains(&seconds) {
            return Err(TimeError::OutOfRange);
        }
        let nanoseconds = u32::try_from(self.0.rem_euclid(NANOS_PER_SECOND)).map_err(|_| TimeError::OutOfRange)?;
        Ok(EpochParts { seconds, nanoseconds })
    }

    /// Construct from a numerical TAI-seconds boundary; existing float precision cannot be recovered.
    pub fn from_tai_seconds_f64(seconds: f64) -> Result<Self, TimeError> {
        Ok(Self(TimeSpan::from_seconds_f64(seconds)?.0))
    }

    /// Parse decimal TAI seconds exactly; at most nine fractional digits are accepted.
    pub fn from_tai_seconds_decimal(text: &str) -> Result<Self, TimeError> {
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
    }

    /// Approximate seconds for numerical APIs that require f64; may lose nanosecond precision.
    pub fn tai_seconds_f64(self) -> f64 {
        let whole = self.0 / NANOS_PER_SECOND;
        let fraction = self.0 % NANOS_PER_SECOND;
        whole as f64 + fraction as f64 / 1e9
    }

    /// Parse an ISO UTC timestamp with a literal T, trailing Z and at most
    /// nine fractional digits. Reject extra precision before chrono can truncate it.
    pub fn from_iso_utc(text: &str) -> Result<Self, TimeError> {
        let result = (|| {
            if !text.ends_with('Z')
                || text.as_bytes().get(10) != Some(&b'T')
                || !(text.len() == 20 || ((22..=30).contains(&text.len()) && text.as_bytes().get(19) == Some(&b'.')))
            {
                return Err(TimeError::OutOfRange);
            }
            let utc = DateTime::parse_from_rfc3339(text).map_err(|_| TimeError::OutOfRange)?;
            Self::from_utc(utc.with_timezone(&Utc))
        })();
        stkcraft_trace::function_result("time::Epoch::from_iso_utc", || {
            stkcraft_trace::json!({
                "input":{"bytes":text.len(),"time_scale":"UTC"},"output":{"epoch_tai":result.as_ref().ok().and_then(|t|t.parts().ok())},
                "error":result.as_ref().err().map(|err|match err{TimeError::InvalidLeapSecond=>"leap",TimeError::BeforeUtcTable=>"before_table",_=>"invalid_or_out_of_range"})
            })
        });
        result
    }

    /// Bridge the stored UTC-midnight origin to the module's TAI-midnight origin.
    /// Only the portable EpochParts range crosses this interface.
    pub fn to_module(self) -> Result<provider::Epoch, TimeError> {
        let parts = self.parts();
        let result = parts
            .as_ref()
            .ok()
            .and_then(|p| {
                let sec = p.seconds.checked_add(i64::from(TAI_EPOCH_OFFSET))?;
                provider::Epoch::checked_from_parts(sec, i64::from(p.nanoseconds))
            })
            .ok_or(TimeError::OutOfRange);
        function_result("time::Epoch::to_module", || {
            json!({
                "input":{"mission_tai":parts.ok()},"output":{"tai_midnight_2000_s_ns":result.as_ref().ok().map(|v|(v.sec(),v.nanos()))},"error":result.is_err()
            })
        });
        result
    }

    /// Translate an independent library epoch back to the persisted mission convention.
    pub fn from_module(value: provider::Epoch) -> Result<Self, TimeError> {
        let result = value
            .sec()
            .checked_sub(i64::from(TAI_EPOCH_OFFSET))
            .ok_or(TimeError::OutOfRange)
            .and_then(|seconds| Self::from_parts(EpochParts { seconds, nanoseconds: value.nanos() }));
        function_result("time::Epoch::from_module", || {
            json!({
                "input":{"tai_midnight_2000_s_ns":[value.sec(),value.nanos()]},"output":{"mission_tai":result.as_ref().ok().and_then(|t|t.parts().ok())},"error":result.is_err()
            })
        });
        result
    }

    pub fn from_utc(utc: DateTime<Utc>) -> Result<Self, TimeError> {
        let result = (|| {
            // Chrono encodes a leap second as second 59 with an extra billion nanoseconds.
            // Send only integral labels across the provider's f64 civil boundary.
            let nanos = utc.nanosecond();
            let civil = provider::UtcDateTime::new(
                utc.year(),
                utc.month() as u8,
                utc.day() as u8,
                utc.hour() as u8,
                utc.minute() as u8,
                f64::from(utc.second() + nanos / 1_000_000_000),
            );
            let whole = provider::utc_to_tai(&civil, provider::Calendar::Gregorian, mission_lsk()?).map_err(|e| match e {
                provider::TimeError::InvalidLeapSecond => TimeError::InvalidLeapSecond,
                provider::TimeError::UtcOutOfRange => TimeError::BeforeUtcTable,
                _ => TimeError::OutOfRange,
            })?;
            Self::from_module(whole)?.checked_add(TimeSpan::from_nanoseconds(i128::from(nanos % 1_000_000_000)))
        })();
        function_result("time::Epoch::from_utc", || {
            json!({
                "input":{"utc_unix_s":utc.timestamp(),"chrono_ns":utc.nanosecond(),"policy":crate::POLICY_ID},
                "output":{"mission_tai":result.as_ref().ok().and_then(|t|t.parts().ok())},"error":result.is_err()
            })
        });
        result
    }

    pub fn to_utc(self) -> Result<DateTime<Utc>, TimeError> {
        let result = (|| {
            let epoch = self.to_module()?;
            let whole = provider::Epoch::checked_from_parts(epoch.sec(), 0).ok_or(TimeError::OutOfRange)?;
            let civil = provider::tai_to_utc(whole, provider::Calendar::Gregorian, mission_lsk()?).map_err(|e| match e {
                provider::TimeError::UtcOutOfRange => TimeError::BeforeUtcTable,
                _ => TimeError::OutOfRange,
            })?;
            if !(0.0..=60.0).contains(&civil.second) || civil.second.fract() != 0.0 {
                return Err(TimeError::OutOfRange);
            }
            let second = civil.second as u32;
            let nanos = epoch.nanos() + if second == 60 { 1_000_000_000 } else { 0 };
            NaiveDate::from_ymd_opt(civil.year, civil.month.into(), civil.day.into())
                .and_then(|d| d.and_hms_nano_opt(civil.hour.into(), civil.minute.into(), second.min(59), nanos))
                .map(|dt| dt.and_utc())
                .ok_or(TimeError::OutOfRange)
        })();
        function_result("time::Epoch::to_utc", || {
            json!({
                "input":{"mission_tai":self.parts().ok(),"policy":crate::POLICY_ID},
                "output":{"utc_unix_s_chrono_ns":result.as_ref().ok().map(|v|(v.timestamp(),v.nanosecond()))},"error":result.is_err()
            })
        });
        result
    }

    /// UTC labels for the atmosphere and geomagnetic protocols. Use the
    /// MIL-PRF-89500B §3.2 zero-based day convention and nominal UTC day
    /// fraction. An inserted second has no label in either model.
    pub fn model_utc(self) -> Result<ModelUtc, TimeError> {
        let result = (|| {
            let utc = self.to_utc()?;
            if utc.nanosecond() >= 1_000_000_000 {
                return Err(TimeError::OutOfRange);
            }
            let seconds_of_day = f64::from(utc.num_seconds_from_midnight()) + f64::from(utc.nanosecond()) / 1e9;
            let last = NaiveDate::from_ymd_opt(utc.year(), 12, 31).ok_or(TimeError::OutOfRange)?;
            let year = f64::from(utc.year());
            let decimal = year + (f64::from(utc.ordinal0()) + seconds_of_day / 86400.) / f64::from(last.ordinal());
            Ok(ModelUtc { day_of_year: utc.ordinal(), seconds_of_day, decimal_year: (decimal < year + 1.).then_some(decimal) })
        })();
        function_result("time::Epoch::model_utc", || {
            json!({
                "input":{"mission_tai":self.parts().ok(),"policy":crate::POLICY_ID},
                "output":result.as_ref().ok().map(|m|json!({"utc_day_of_year":m.day_of_year,
                    "utc_seconds":m.seconds_of_day,"utc_decimal_year":m.decimal_year})),
                "error":result.is_err()
            })
        });
        result
    }

    pub fn reading(self, scale: ClockScale) -> Result<ClockReading, TimeError> {
        let nanoseconds = self.0.checked_add(scale.epoch_offset_nanoseconds()).ok_or(TimeError::OutOfRange)?;
        Ok(ClockReading { scale, nanoseconds })
    }

    pub fn checked_add(self, span: TimeSpan) -> Result<Self, TimeError> {
        self.0.checked_add(span.0).map(Self).ok_or(TimeError::OutOfRange)
    }

    pub fn checked_sub(self, span: TimeSpan) -> Result<Self, TimeError> {
        self.0.checked_sub(span.0).map(Self).ok_or(TimeError::OutOfRange)
    }

    pub fn duration_since(self, earlier: Self) -> Result<TimeSpan, TimeError> {
        self.0.checked_sub(earlier.0).map(TimeSpan).ok_or(TimeError::OutOfRange)
    }
}
