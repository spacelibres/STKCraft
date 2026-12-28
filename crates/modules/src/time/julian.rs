//! Civil dates enter as validated Chrono values. The independent time
//! provider owns proleptic Gregorian day numbering in both directions.
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use stkcraft_trace::function_result;

/// USNO Earth Orientation values, https://maia.usno.navy.mil/information/eo-values
/// MJD starts at midnight, half a day before the integer noon JDN.
pub const MJD_ZERO_JDN: i64 = 2_400_001;
pub const MJD_OFFSET_DAYS: f64 = MJD_ZERO_JDN as f64 - 0.5;
pub const J2000_JD: f64 = upstream_time::calendar::J2000_JDN as f64;
pub const TICKS_PER_DAY: i64 = 1_000_000_000;
pub const NS_PER_TICK: i64 = 86_400 * 1_000_000_000_i64 / TICKS_PER_DAY;
pub const THEOREM: &str = "Stkcraft.module_julian";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Midnight {
    pub jd: f64,
    pub mjd: i64,
}

/// Either label is exact over Chrono's full date range. The caller supplies
/// the scale and decides how a fractional day or a leap label is handled.
pub fn midnight(date: NaiveDate) -> Midnight {
    // Datelike guarantees month 1..=12 and day 1..=31.
    let jdn = super::gregorian_to_jdn(date.year(), date.month() as u8, date.day() as u8);
    let result = Midnight { jd: jdn as f64 - 0.5, mjd: jdn - MJD_ZERO_JDN };
    function_result("modules::time::julian::midnight", || {
        json!({
            "input":{"gregorian":[date.year(), date.month(), date.day()],"source":crate::releases::TIME_REVISION},
            "output":{"jd_days":result.jd,"mjd_days":result.mjd},"error":false
        })
    });
    result
}

/// Check the provider's integer domain before calendar arithmetic and
/// the narrower Chrono domain before returning a usable date.
pub fn calendar(jdn: i64) -> Option<NaiveDate> {
    let result =
        super::checked_jdn_to_calendar(jdn, super::Calendar::Gregorian).ok().and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m.into(), d.into()));
    function_result("modules::time::julian::calendar", || {
        json!({
            "input":{"noon_jdn":jdn,"source":crate::releases::TIME_REVISION},
            "output":{"gregorian":result.map(|d| (d.year(), d.month(), d.day()))},"error":result.is_none()
        })
    });
    result
}

/// Validate a one-based Gregorian ordinal before narrowing it or adding a fraction.
/// This also supports historical TLEs outside the mission UTC policy.
pub fn ordinal(year: i32, day: f64) -> Option<NaiveDate> {
    let date = if (1.0..367.0).contains(&day) { NaiveDate::from_yo_opt(year, day.floor() as u32) } else { None };
    function_result("modules::time::julian::ordinal", || {
        json!({
            "input":{"year":year,"ordinal_days":day,"source":"chrono::NaiveDate::from_yo_opt"},
            "output":{"gregorian":date.map(|d| (d.year(), d.month(), d.day()))},"error":date.is_none()
        })
    });
    date
}

pub fn contract() -> Value {
    let value = json!({
        "calendar":"proleptic Gregorian","mjdOffsetDays":MJD_OFFSET_DAYS,
        "display":{"scale":"UTC","formats":["jd","mjd"],"ticksPerDay":TICKS_PER_DAY,"nsPerTick":NS_PER_TICK,
            "rounding":"nearestTiesToEven","leapSecond":"reject","forReplay":false},
        "formulas":["time.julian.date","time.julian.calendar","time.julian.mjd"],
        "theorem":THEOREM,"scope":"integer display rounding and offset only","wholeAlgorithmProof":false
    });
    function_result("modules::time::julian::contract", || {
        json!({
            "input":{"source":crate::releases::TIME_REVISION},"output":value,"error":false
        })
    });
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_and_chrono_agree_across_a_gregorian_cycle_and_extremes() {
        for offset in 0..146_097 {
            let date = NaiveDate::from_num_days_from_ce_opt(1 + offset).unwrap();
            let jdn = 1_721_426 + i64::from(offset);
            let day = midnight(date);
            assert_eq!(day.jd, jdn as f64 - 0.5);
            assert_eq!(day.mjd, jdn - 2_400_001);
            assert_eq!(calendar(jdn), Some(date));
        }
        for date in [NaiveDate::MIN, NaiveDate::MAX, NaiveDate::from_ymd_opt(0, 2, 29).unwrap()] {
            let jdn = i64::from(date.num_days_from_ce()) + 1_721_425;
            assert_eq!(calendar(jdn), Some(date));
            assert_eq!(midnight(date).mjd, jdn - 2_400_001);
        }
        for jdn in [i64::MIN, i64::MAX, i64::from(NaiveDate::MAX.num_days_from_ce()) + 1_721_426] {
            assert_eq!(calendar(jdn), None);
        }
    }
}
