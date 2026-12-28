//! Time scales, leap seconds and calendar conversion.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;
use chrono::{Datelike, NaiveDate};

/// TT minus TAI is a fixed 32.184 s (IAU 1991 Resolution A4).
pub const TT_MINUS_TAI_SECONDS: f64 = 32.184;

/// Convert UTC seconds to TAI seconds using an explicit cumulative offset.
pub fn tai_from_utc(utc_seconds: f64, tai_minus_utc_seconds: f64) -> Option<f64> {
    let value = utc_seconds + tai_minus_utc_seconds;
    let result = value.is_finite().then_some(value);
    stkcraft_trace::function_result("mathlib::time::tai_from_utc", || {
        stkcraft_trace::json!({
            "input":{"utc_s":utc_seconds,"tai_minus_utc_s":tai_minus_utc_seconds},
            "output":{"tai_s":result},"error":result.is_none()
        })
    });
    result
}

/// Convert TAI seconds to UTC seconds using an explicit cumulative offset.
pub fn utc_from_tai(tai_seconds: f64, tai_minus_utc_seconds: f64) -> Option<f64> {
    let value = tai_seconds - tai_minus_utc_seconds;
    let result = value.is_finite().then_some(value);
    stkcraft_trace::function_result("mathlib::time::utc_from_tai", || {
        stkcraft_trace::json!({
            "input":{"tai_s":tai_seconds,"tai_minus_utc_s":tai_minus_utc_seconds},
            "output":{"utc_s":result},"error":result.is_none()
        })
    });
    result
}

/// Return the cumulative TAI-UTC offset for a UTC instant from a sorted leap-second table.
///
/// Each entry is (effective UTC seconds, cumulative offset seconds), ascending. The table is data,
/// not an algorithm; an instant before the first entry has no defined offset.
pub fn tai_minus_utc(utc_seconds: f64, table: &[(f64, f64)]) -> Option<f64> {
    if !utc_seconds.is_finite() || table.is_empty() {
        return None;
    }
    let mut previous = f64::NEG_INFINITY;
    let mut result = None;
    for (effective, offset) in table {
        if !effective.is_finite() || !offset.is_finite() || *effective <= previous {
            return None;
        }
        previous = *effective;
        if utc_seconds >= *effective {
            result = Some(*offset);
        }
    }
    result
}

/// TT = TAI + 32.184 s.
pub fn tt_from_tai(tai_seconds: f64) -> Option<f64> {
    let value = tai_seconds + TT_MINUS_TAI_SECONDS;
    let result = value.is_finite().then_some(value);
    stkcraft_trace::function_result("mathlib::time::tt_from_tai", || {
        stkcraft_trace::json!({
            "input":{"tai_s":tai_seconds,"tt_minus_tai_s":TT_MINUS_TAI_SECONDS},
            "output":{"tt_s":result},"error":result.is_none()
        })
    });
    result
}

/// TAI = TT - 32.184 s.
pub fn tai_from_tt(tt_seconds: f64) -> Option<f64> {
    let value = tt_seconds - TT_MINUS_TAI_SECONDS;
    let result = value.is_finite().then_some(value);
    stkcraft_trace::function_result("mathlib::time::tai_from_tt", || {
        stkcraft_trace::json!({
            "input":{"tt_s":tt_seconds,"tt_minus_tai_s":TT_MINUS_TAI_SECONDS},
            "output":{"tai_s":result},"error":result.is_none()
        })
    });
    result
}

// Gregorian CE day 1 is JD 1721425.5 at midnight. This is an
// equal-day calendar coordinate, not a conversion of UTC leap labels.
const JD_BEFORE_CE: f64 = 1_721_424.5;

/// Proleptic Gregorian date (astronomical year numbering) to Julian date.
/// Day 1.5 is noon on the first. Reject invalid dates and loss of the civil
/// day at a rounding boundary. No leap label or time scale is implied.
pub fn julian_date(year: i32, month: u32, day: f64) -> Option<f64> {
    let result = (|| {
        if !(-4_000..=10_000).contains(&year) || !(1.0..32.).contains(&day) {
            return None;
        }
        let d = NaiveDate::from_ymd_opt(year, month, day.floor() as u32)?;
        let midnight = f64::from(d.num_days_from_ce()) + JD_BEFORE_CE;
        let jd = midnight + day.fract();
        (jd < midnight + 1.).then_some(jd)
    })();
    stkcraft_trace::function_result("mathlib::time::julian_date", || {
        stkcraft_trace::json!({
            "input":{"calendar":"proleptic_gregorian","year":year,"month":month,"day":day,"scale":"caller_equal_days"},
            "output":{"jd_days":result},"error":result.is_none()
        })
    });
    result
}

/// Modified Julian Date in the same time scale.
pub fn mjd_from_julian_date(jd: f64) -> Option<f64> {
    let result = jd.is_finite().then_some(jd - 2_400_000.5);
    stkcraft_trace::function_result("mathlib::time::mjd_from_julian_date", || {
        stkcraft_trace::json!({
            "input":{"jd_days":jd,"scale":"caller_preserved"},"output":{"mjd_days":result},"error":result.is_none()
        })
    });
    result
}

/// Julian date to a proleptic Gregorian date, including the day fraction.
pub fn calendar_from_julian_date(jd: f64) -> Option<(i32, u32, f64)> {
    let result = (|| {
        if !(-4_000_000.0..=10_000_000.0).contains(&jd) {
            return None;
        }
        // Split at noon before subtracting the large CE offset. A subtraction
        // from a small JD first can erase which side of midnight was requested.
        let noon = jd.floor();
        let midnight = if jd < noon + 0.5 { noon - 0.5 } else { noon + 0.5 };
        let ordinal = (midnight - JD_BEFORE_CE) as i32;
        let date = NaiveDate::from_num_days_from_ce_opt(ordinal)?;
        let day = f64::from(date.day());
        let fractional = day + (jd - midnight);
        (fractional >= day && fractional < day + 1.).then_some((date.year(), date.month(), fractional))
    })();
    stkcraft_trace::function_result("mathlib::time::calendar_from_julian_date", || {
        stkcraft_trace::json!({
            "input":{"jd_days":jd,"scale":"caller_equal_days"},"output":{"calendar":"proleptic_gregorian","year_month_day":result},"error":result.is_none()
        })
    });
    result
}

/// Time entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        public_spec(
            "time.scale.tai",
            "TAI time scale and the SI second",
            Domain::Time,
            "TAI = UTC + \\Delta AT(t), with \\Delta AT a versioned leap-second table",
            Source::new(SourceKind::Standard, "IERS Conventions (2010), ch. 2 (time scales)"),
            &["UTC", "TAI", "DeltaAT"],
            &[("utc", "s"), ("taiMinusUtc", "s")],
            &[("tai", "s")],
            "formulas::time",
            "tai_from_utc",
            &["Rust API: time::tai_from_utc"],
            "time.scale.tai.property",
        ),
        public_spec(
            "time.leap.taiMinusUtc",
            "Cumulative leap-second offset and UTC/TAI conversion",
            Domain::Time,
            "\\Delta AT(t) = 10\\,s + \\sum_{i} \\delta_i \\cdot H(t - t_i)",
            Source::new(SourceKind::Standard, "IERS Bulletin C (latest issue), p. 1; IERS Conventions (2010), ch. 2")
                .with_url("https://datacenter.iers.org/data/latestVersion/bulletinC.txt"),
            &["DeltaAT", "t_i", "delta_i", "H"],
            &[("utc", "s"), ("table", "leap-seconds")],
            &[("tai_minus_utc", "s")],
            "formulas::time",
            "tai_minus_utc",
            &["Rust API: time::tai_minus_utc"],
            "time.leap.taiMinusUtc.boundary",
        ),
        public_spec(
            "time.scale.tt",
            "Terrestrial Time TT = TAI + 32.184 s",
            Domain::Time,
            "TT = TAI + 32.184\\,s",
            Source::new(SourceKind::Standard, "IAU 1991 Resolution A4; IERS Conventions (2010), ch. 2 (cross-check)"),
            &["TT", "TAI"],
            &[("tai", "s")],
            &[("tt", "s")],
            "formulas::time",
            "tt_from_tai",
            &["Rust API: time::tt_from_tai"],
            "time.scale.tt.unit",
        ),
        public_spec(
            "time.scale.utc",
            "UTC scalar for a supplied TAI minus UTC offset",
            Domain::Time,
            "UTC=TAI-ΔAT",
            Source::new(SourceKind::Standard, "IERS Conventions (2010), ch. 2, time scales"),
            &["utc", "tai", "offset"],
            &[("tai", "s"), ("taiMinusUtc", "s")],
            &[("utc", "s")],
            "formulas::time",
            "utc_from_tai",
            &["Rust API: time::utc_from_tai"],
            "time.scale.utc.boundary",
        )
        .with_assumptions(["Caller supplies the correct offset for this segment. A scalar does not distinguish leap labels."]),
        public_spec(
            "time.scale.taiFromTt",
            "TAI from terrestrial time",
            Domain::Time,
            "TAI=TT-32.184",
            Source::new(SourceKind::Standard, "IAU 1991 Resolution A4, Recommendation IV. IERS Conventions (2010), ch. 2"),
            &["tt", "tai"],
            &[("tt", "s")],
            &[("tai", "s")],
            "formulas::time",
            "tai_from_tt",
            &["Rust API: time::tai_from_tt"],
            "time.scale.taiFromTt.unit",
        )
        .with_assumptions(["Both coordinates have the same reference origin."]),
        public_spec(
            "time.julian.date",
            "Proleptic Gregorian calendar to Julian date",
            Domain::Time,
            "JD = 1721424.5 + N_{CE} + f",
            Source::new(SourceKind::Book, "Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2"),
            &["JD", "N_CE", "f"],
            &[("year", "year"), ("month", "month"), ("day", "day")],
            &[("jd", "day")],
            "formulas::time",
            "julian_date",
            &["Rust API: time::julian_date"],
            "time.julian.date.property",
        )
        .with_assumptions(["Valid proleptic Gregorian date, astronomical years -4000 to 10000. Equal length days without leap labels."]),
        public_spec(
            "time.julian.calendar",
            "Julian date to proleptic Gregorian calendar",
            Domain::Time,
            "N_{CE}=floor(JD-1721424.5)",
            Source::new(SourceKind::Book, "Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2"),
            &["JD", "N_CE"],
            &[("jd", "day")],
            &[("year", "year"), ("month", "month"), ("day", "day")],
            "formulas::time",
            "calendar_from_julian_date",
            &["Rust API: time::calendar_from_julian_date"],
            "time.julian.calendar.boundary",
        )
        .with_assumptions(["JD from -4000000 to 10000000. Equal days, astronomical years, no Julian calendar cutover."]),
        public_spec(
            "time.julian.mjd",
            "Modified Julian date",
            Domain::Time,
            "MJD=JD-2400000.5",
            Source::new(SourceKind::Book, "Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2"),
            &["JD", "MJD"],
            &[("jd", "day")],
            &[("mjd", "day")],
            "formulas::time",
            "mjd_from_julian_date",
            &["Rust API: time::mjd_from_julian_date"],
            "time.julian.mjd.unit",
        )
        .with_assumptions(["The input and output use the same time scale."]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tt_is_fixed_offset_and_reversible() {
        assert_eq!(tt_from_tai(100.0), Some(132.184));
        assert_eq!(tai_from_tt(132.184), Some(100.0));
        assert!(tt_from_tai(f64::NAN).is_none());
    }

    #[test]
    fn leap_table_is_data_driven() {
        let table = [(0.0, 10.0), (1_000.0, 11.0), (2_000.0, 12.0)];
        assert_eq!(tai_minus_utc(-1.0, &table), None);
        assert_eq!(tai_minus_utc(0.0, &table), Some(10.0));
        assert_eq!(tai_minus_utc(1_500.0, &table), Some(11.0));
        assert_eq!(tai_from_utc(100.0, 37.0), Some(137.0));
        assert_eq!(utc_from_tai(137.0, 37.0), Some(100.0));
        assert!(tai_minus_utc(10.0, &[(2.0, 1.0), (1.0, 2.0)]).is_none());
    }

    #[test]
    fn scalar_offsets_reject_nonfinite_results() {
        assert_eq!(utc_from_tai(37., 37.), Some(0.));
        assert_eq!(tai_from_tt(32.184), Some(0.));
        assert_eq!(tai_from_tt(f64::INFINITY), None);
        assert_eq!(tai_from_utc(f64::MAX, f64::MAX), None);
        assert_eq!(utc_from_tai(f64::MAX, -f64::MAX), None);
        assert_eq!(mjd_from_julian_date(f64::NAN), None);
        assert_eq!(mjd_from_julian_date(2_400_000.5), Some(0.));
    }

    #[test]
    fn proleptic_calendar_rejects_impossible_dates_and_round_trips() {
        for (year, month, day) in [(1900, 2, 29.), (1500, 2, 29.), (2024, 4, 31.), (2025, 13, 1.), (2000, 1, f64::NAN)] {
            assert!(julian_date(year, month, day).is_none());
        }
        assert!(calendar_from_julian_date(f64::NAN).is_none());
        assert!(calendar_from_julian_date(10_000_001.).is_none());
        // Midnight JD = Gregorian JDN minus 1/2. Independently derive JDN
        // with the Fliegel-Van Flandern (1968) integer expression.
        for (year, month, day) in
            [(-4000, 1, 1), (0, 2, 29), (1500, 3, 1), (1582, 10, 4), (1582, 10, 15), (1858, 11, 17), (2000, 2, 29), (10000, 12, 31)]
        {
            let m = month as i32;
            let a = (m - 14) / 12;
            let jdn = day - 32075 + 1461 * (year + 4800 + a) / 4 + 367 * (m - 2 - 12 * a) / 12 - 3 * ((year + 4900 + a) / 100) / 4;
            for f in [0., 0.25, 0.5, 0.75] {
                let calendar = (year, month, f64::from(day) + f);
                let jd = f64::from(jdn) - 0.5 + f;
                assert_eq!(julian_date(year, month, calendar.2), Some(jd));
                assert_eq!(calendar_from_julian_date(jd), Some(calendar));
            }
        }
        assert_eq!(julian_date(1858, 11, 17.), Some(2_400_000.5));
        assert_eq!(calendar_from_julian_date(2_451_544.5), Some((2000, 1, 1.)));
    }

    #[test]
    fn julian_date_known_epochs_and_round_trip() {
        let j2000 = julian_date(2000, 1, 1.5).expect("J2000");
        assert!((j2000 - 2_451_545.0).abs() < 1e-9, "{j2000}");
        assert!((mjd_from_julian_date(j2000).expect("mjd") - 51_544.5).abs() < 1e-9);
        let (year, month, day) = calendar_from_julian_date(j2000).expect("calendar");
        assert_eq!((year, month), (2000, 1));
        assert!((day - 1.5).abs() < 1e-9);
        assert_eq!(julian_date(2026, 1, 1.0), Some(2_461_041.5));
    }
}
