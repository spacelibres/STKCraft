//! CelesTrak, Two-Line Element Set Format, fields 1.7 and 1.8.
//! The host owns this fixed-width interchange rule. Calendar validation
//! and the mission's UTC to TAI policy stay in their existing owners.
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use stkcraft_trace::function_result;

const SOURCE: &str = "https://celestrak.org/columns/v04n03/";
pub const THEOREM: &str = "Stkcraft.module_tle_epoch";
pub const TICKS_PER_DAY: u32 = 100_000_000;
pub const NS_PER_TICK: i128 = 86_400_000_000_000 / TICKS_PER_DAY as i128;

/// Decode line 1 columns 19–32 to a Gregorian year and one-based UTC
/// ordinal. Allow leading ASCII spaces in integer fields only. Keep the
/// original lines at the caller for checksum and provenance.
pub fn decode(field: &str) -> Option<(i32, f64)> {
    let result = (|| {
        if field.len() != 14 || field.as_bytes().get(5) != Some(&b'.') {
            return None;
        }
        let yy = field.get(..2)?.trim_start_matches(' ');
        let ordinal = field.get(2..5)?.trim_start_matches(' ');
        let fraction = field.get(6..)?;
        if ![yy, ordinal, fraction].iter().all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let yy = yy.parse::<i32>().ok()?;
        let year = if yy >= 57 { 1900 + yy } else { 2000 + yy };
        let day = ordinal.parse::<u32>().ok()?;
        let date = if day == 0 { NaiveDate::from_yo_opt(year, 1)?.pred_opt()? } else { super::julian::ordinal(year, f64::from(day))? };
        let ticks = fraction.parse::<u32>().ok()?;
        // All integer numerators are below 2^36. Round once, just as for
        // a decimal-to-binary64 conversion of the normalized day field.
        let scale = f64::from(TICKS_PER_DAY);
        let value = (f64::from(date.ordinal()) * scale + f64::from(ticks)) / scale;
        Some((date.year(), value))
    })();
    function_result("modules::time::tle::decode", || {
        json!({
            "input":{"source":SOURCE,"bytes":field.len()},
            "output":{"year_utc":result.map(|v|v.0),"ordinal_day_utc":result.map(|v|v.1)},"error":result.is_none()
        })
    });
    result
}

pub fn contract() -> Value {
    let value = json!({
        "source":SOURCE,"line":1,"columns":[19,32],"format":"YYDDD.dddddddd","leadingSpaces":"integer fields only",
        "yearWindow":[1957,2056],"dayZero":"previous December 31","scale":"UTC","taiFromYear":1972,
        "ticksPerDay":TICKS_PER_DAY,"nsPerTick":NS_PER_TICK,"leapSecondLabel":false,
        "entry":"stkcraft_time::tle::decode","conversion":"stkcraft_time::epoch_from_tle",
        "theorem":THEOREM,"scope":"two-digit year window and exact integer tick arithmetic","wholeAlgorithmProof":false
    });
    function_result("modules::time::tle::contract", || json!({"input":{"source":SOURCE},"output":value,"error":false}));
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn century_window_and_calendar_boundaries() {
        for year in 1957..=2056 {
            let yy = year % 100;
            assert_eq!(decode(&format!("{yy:02}001.00000000")), Some((year, 1.)));
            let end = NaiveDate::from_ymd_opt(year - 1, 12, 31).unwrap();
            assert_eq!(decode(&format!("{yy:02}000.00000000")), Some((year - 1, f64::from(end.ordinal()))));
            assert_eq!(decode(&format!("{yy:02}366.00000000")).is_some(), NaiveDate::from_ymd_opt(year, 2, 29).is_some());
        }
        for field in [
            "",
            "    1.00000000",
            "00   .00000000",
            "00001.000000000",
            "00001.0000000",
            "00001.0000000\t",
            "0é01.00000000",
            "00367.00000000",
            "00 01.000000 0",
            "0 001.00000000",
            "00  1,00000000",
        ] {
            assert_eq!(decode(field), None, "{field}");
        }
    }
}
