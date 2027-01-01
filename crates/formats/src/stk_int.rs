//! Time-only exchange for STK interval lists. Specification, keywords and clock rules
//! https://help.agi.com/stk/13.1.0/Content/stk/importfiles-04.htm
//! Optional display/pointing data are counted but never interpreted or retained.
use crate::FormatError;
use chrono::{Datelike, NaiveDateTime};
use std::fmt::Write;
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::{function_result, json};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ROWS: usize = 20_000;
const MAX_LINE: usize = 4096;
pub const REBASE_LEMMA: &str = "Stkcraft.interval_file_epoch";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Scenario,
    File(Epoch),
    Utcg,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalList {
    pub version: (u8, u8),
    pub origin: Origin,
    pub intervals: Vec<[Epoch; 2]>,
    pub rows_with_data: usize,
}

// Prevent chrono from accepting/truncating excess precision. Only the mission
// clock decides whether a written second 60 exists on this particular date.
fn gregorian(text: &str) -> Option<Epoch> {
    let result = (|| {
        let text = text.trim();
        let mut fields = text.split_ascii_whitespace();
        let (day, month, year, time) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
        if fields.next().is_some()
            || !(1..=2).contains(&day.len())
            || !digits(day)
            || month.len() != 3
            || year.len() != 4
            || !digits(year)
            || hms.len() != 8
            || !hms.split(':').all(|n| n.len() == 2 && digits(n))
            || time.ends_with('.')
            || frac.len() > 9
            || !digits(frac)
        {
            return None;
        }
        let utc = NaiveDateTime::parse_from_str(text, "%d %b %Y %H:%M:%S%.f").ok()?;
        Epoch::from_utc(utc.and_utc()).ok()
    })();
    function_result(
        "formats::stk_int::gregorian",
        || json!({"input":{"bytes":text.len(),"scale":"UTCG"},"output":{"tai":result.and_then(|t|t.parts().ok())},"error":result.is_none()}),
    );
    result
}

fn boundary(line: &str, origin: Origin, scenario: Epoch) -> Option<(Epoch, &str)> {
    let result = (|| {
        let line = line.trim_start();
        let (value, rest) = if let Some(body) = line.strip_prefix('"') {
            let (value, rest) = body.split_once('"')?;
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return None;
            }
            (value, rest)
        } else if origin == Origin::Utcg {
            return None;
        } else {
            line.split_once(char::is_whitespace).unwrap_or((line, ""))
        };
        let instant = match origin {
            Origin::Utcg => gregorian(value)?,
            Origin::Scenario | Origin::File(_) => {
                let base = if let Origin::File(t) = origin { t } else { scenario };
                let span = Epoch::from_tai_seconds_decimal(value).ok()?.duration_since(Epoch::default()).ok()?;
                base.checked_add(span).ok()?
            }
        };
        instant.parts().ok()?;
        Some((instant, rest))
    })();
    function_result(
        "formats::stk_int::boundary",
        || json!({"input":{"bytes":line.len(),"utcg":origin==Origin::Utcg,"unit":"s"},"output":{"tai":result.and_then(|(t,_)|t.parts().ok())},"error":result.is_none()}),
    );
    result
}

/// Parse a complete ASCII document atomically. No path resolution or ambient clock.
/// Rows remain in source order, including overlaps, for the receiving constraint.
pub fn parse(text: &str, scenario: Epoch) -> Result<IntervalList, FormatError> {
    let result = (|| {
        if text.len() > MAX_BYTES {
            return Err(FormatError::TooLarge);
        }
        let mut lines = text.lines().enumerate();
        let invalid = |line, message: &str| FormatError::Parse { line, message: message.into() };
        let version = lines
            .next()
            .and_then(|(_, s)| {
                if s.len() > MAX_LINE {
                    return None;
                }
                let clean = s.trim_end_matches([' ', '\t']);
                let mut parts = clean.split('.');
                if !parts.next()?.eq_ignore_ascii_case("stk") || !parts.next()?.eq_ignore_ascii_case("v") {
                    return None;
                }
                let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u8>().ok()).flatten();
                let v = (number(parts.next()?)?, number(parts.next()?)?);
                (parts.next().is_none() && ((4, 0)..=(13, 1)).contains(&v)).then_some(v)
            })
            .ok_or_else(|| invalid(1, "expected an STK version stamp from 4.0 through 13.1"))?;
        enum Section {
            List,
            Clock,
            Rows,
            End,
            Done,
        }
        let mut state = Section::List;
        let mut list = IntervalList { version, origin: Origin::Scenario, intervals: Vec::new(), rows_with_data: 0 };
        for (index, line) in lines {
            let n = index + 1;
            if n > 100_000 || line.len() > MAX_LINE {
                return Err(FormatError::Limit("interval file lines or line length"));
            }
            if !line.bytes().all(|b| b == b'\t' || (32..=126).contains(&b)) {
                return Err(invalid(n, "expected printable ASCII"));
            }
            let s = line.trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            let (key, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
            let rest = rest.trim();
            let is = |a: &str, b: &str| key.eq_ignore_ascii_case(a) && rest.eq_ignore_ascii_case(b);
            state = match state {
                Section::List if is("begin", "intervallist") => Section::Clock,
                Section::Clock if is("begin", "intervals") => Section::Rows,
                Section::Clock if list.origin == Origin::Scenario && key.eq_ignore_ascii_case("scenarioepoch") => {
                    list.origin = Origin::File(gregorian(rest).ok_or_else(|| invalid(n, "invalid UTC Gregorian file epoch"))?);
                    Section::Clock
                }
                Section::Clock if list.origin == Origin::Scenario && is("dateunitabrv", "utcg") => {
                    list.origin = Origin::Utcg;
                    Section::Clock
                }
                Section::Rows if is("end", "intervals") => Section::End,
                Section::Rows => {
                    if list.intervals.len() >= MAX_ROWS {
                        return Err(FormatError::Limit("interval count"));
                    }
                    let (a, tail) = boundary(s, list.origin, scenario).ok_or_else(|| invalid(n, "invalid start time"))?;
                    let (b, data) = boundary(tail, list.origin, scenario).ok_or_else(|| invalid(n, "invalid stop time"))?;
                    if a >= b {
                        return Err(invalid(n, "start must precede stop"));
                    }
                    list.rows_with_data += usize::from(!data.trim().is_empty());
                    list.intervals.push([a, b]);
                    Section::Rows
                }
                Section::End if is("end", "intervallist") => Section::Done,
                _ => return Err(invalid(n, "unexpected section, duplicate clock or unsupported date unit")),
            };
        }
        if !matches!(state, Section::Done) {
            return Err(FormatError::Missing("complete IntervalList"));
        }
        Ok(list)
    })();
    function_result(
        "formats::stk_int::parse",
        || json!({"input":{"bytes":text.len(),"scenario_tai":scenario.parts().ok()},"output":result.as_ref().ok().map(|v|json!({"rows":v.intervals.len(),"data_rows":v.rows_with_data})),"error":result.as_ref().err().map(FormatError::class)}),
    );
    result
}

impl IntervalList {
    /// A binary64 minute is acceptable only if the access engine recovers the exact tick.
    /// A distant file epoch must not silently move or collapse a short outage.
    pub fn windows_minutes(&self, scenario: Epoch) -> Result<Vec<[f64; 2]>, FormatError> {
        let result = (|| {
            if self.intervals.len() > MAX_ROWS {
                return Err(FormatError::Limit("interval count"));
            }
            let convert = |t: Epoch| {
                let span = t.duration_since(scenario).ok()?;
                let minutes = span.seconds_f64() / 60.;
                // Division and multiplication can round in opposite directions.
                // Try both adjacent encodings, in either sign, on Rust 1.85.
                let bits = minutes.to_bits();
                [bits, bits.saturating_sub(1), bits.saturating_add(1)]
                    .into_iter()
                    .map(f64::from_bits)
                    .find(|m| TimeSpan::from_seconds_f64(m * 60.).ok() == Some(span))
            };
            self.intervals
                .iter()
                .map(|&[a, b]| {
                    let error = || FormatError::Limit("interval cannot round-trip on the scenario minute clock");
                    if a >= b {
                        return Err(error());
                    }
                    Ok([convert(a).ok_or_else(error)?, convert(b).ok_or_else(error)?])
                })
                .collect::<Result<Vec<_>, _>>()
        })();
        function_result(
            "formats::stk_int::windows_minutes",
            || json!({"input":{"rows":self.intervals.len(),"scenario_tai":scenario.parts().ok()},"output":{"pairs_tai_min":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
        );
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utcg,
    EpochSeconds,
}

/// Export only the times, never the input document or its optional data strings.
/// Always include an explicit clock so opening in another scenario is unambiguous.
pub fn write(intervals: &[[Epoch; 2]], encoding: Encoding, epoch: Epoch) -> Result<String, FormatError> {
    let result = (|| {
        if intervals.len() > MAX_ROWS {
            return Err(FormatError::Limit("interval count"));
        }
        let invalid = || FormatError::Limit("invalid or unsupported interval for export");
        let utc = |t: Epoch| {
            let dt = t.to_utc().map_err(|_| invalid())?;
            if !(1972..=9999).contains(&dt.year()) {
                return Err(invalid());
            }
            Ok(dt.format("%d %b %Y %H:%M:%S%.9f").to_string())
        };
        let mut text = String::from("stk.v.13.1\r\nBEGIN IntervalList\r\n");
        match encoding {
            Encoding::Utcg => text.push_str("DateUnitAbrv UTCG\r\n"),
            Encoding::EpochSeconds => write!(text, "ScenarioEpoch {}\r\n", utc(epoch)?).map_err(|_| invalid())?,
        }
        text.push_str("BEGIN Intervals\r\n");
        for &[a, b] in intervals {
            if a >= b {
                return Err(invalid());
            }
            let format = |t: Epoch| match encoding {
                Encoding::Utcg => Ok(format!("\"{}\"", utc(t)?)),
                Encoding::EpochSeconds => {
                    t.parts().map_err(|_| invalid())?;
                    let span = t.duration_since(epoch).map_err(|_| invalid())?;
                    let relative = Epoch::default().checked_add(span).map_err(|_| invalid())?;
                    relative.parts().map_err(|_| invalid())?;
                    Ok(relative.to_string())
                }
            };
            write!(text, "{} {}\r\n", format(a)?, format(b)?).map_err(|_| invalid())?;
        }
        text.push_str("END Intervals\r\nEND IntervalList\r\n");
        Ok(text)
    })();
    function_result(
        "formats::stk_int::write",
        || json!({"input":{"rows":intervals.len(),"utcg":encoding==Encoding::Utcg,"epoch_tai":epoch.parts().ok()},"output":{"bytes":result.as_ref().ok().map(String::len)},"error":result.is_err()}),
    );
    result
}

#[cfg(test)]
mod tests;
