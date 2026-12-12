//! Time scales, leap seconds and calendar conversion.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;

/// TT minus TAI is a fixed 32.184 s (IAU 1991 Resolution A4).
pub const TT_MINUS_TAI_SECONDS: f64 = 32.184;

/// Convert UTC seconds to TAI seconds using an explicit cumulative offset.
pub fn tai_from_utc(utc_seconds: f64, tai_minus_utc_seconds: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::tai_from_utc",
        || stkcraft_trace::json!({"utc_seconds": stkcraft_trace::number(utc_seconds), "tai_minus_utc_seconds": stkcraft_trace::number(tai_minus_utc_seconds)}),
        || {
            if !utc_seconds.is_finite() || !tai_minus_utc_seconds.is_finite() {
                return None;
            }
            Some(utc_seconds + tai_minus_utc_seconds)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Convert TAI seconds to UTC seconds using an explicit cumulative offset.
pub fn utc_from_tai(tai_seconds: f64, tai_minus_utc_seconds: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::utc_from_tai",
        || stkcraft_trace::json!({"tai_seconds": stkcraft_trace::number(tai_seconds), "tai_minus_utc_seconds": stkcraft_trace::number(tai_minus_utc_seconds)}),
        || {
            if !tai_seconds.is_finite() || !tai_minus_utc_seconds.is_finite() {
                return None;
            }
            Some(tai_seconds - tai_minus_utc_seconds)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Return the cumulative TAI-UTC offset for a UTC instant from a sorted leap-second table.
///
/// Each entry is (effective UTC seconds, cumulative offset seconds), ascending. The table is data,
/// not an algorithm; an instant before the first entry has no defined offset.
pub fn tai_minus_utc(utc_seconds: f64, table: &[(f64, f64)]) -> Option<f64> {
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::time::tai_minus_utc",
        || stkcraft_trace::json!({"utc_seconds":stkcraft_trace::number(utc_seconds),"table_length":table.len(),"table_prefix":table.iter().take(64).collect::<Vec<_>>(),"truncated":table.len()>64}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"offset_seconds":value.map(stkcraft_trace::number)})
    });
    __result
}

/// TT = TAI + 32.184 s.
pub fn tt_from_tai(tai_seconds: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::tt_from_tai",
        || stkcraft_trace::json!({"tai_seconds": stkcraft_trace::number(tai_seconds)}),
        || {
            if !tai_seconds.is_finite() {
                return None;
            }
            Some(tai_seconds + TT_MINUS_TAI_SECONDS)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// TAI = TT - 32.184 s.
pub fn tai_from_tt(tt_seconds: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::tai_from_tt",
        || stkcraft_trace::json!({"tt_seconds": stkcraft_trace::number(tt_seconds)}),
        || {
            if !tt_seconds.is_finite() {
                return None;
            }
            Some(tt_seconds - TT_MINUS_TAI_SECONDS)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Gregorian calendar date to Julian Date. The day may carry a fractional part.
pub fn julian_date(year: i32, month: u32, day: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::julian_date",
        || stkcraft_trace::json!({"year": year, "month": month, "day": stkcraft_trace::number(day)}),
        || {
            if !(1..=12).contains(&month) || !day.is_finite() || !(1.0..31.999_999).contains(&day) || !(-4_000..=10_000).contains(&year) {
                return None;
            }
            let mut y = year;
            let mut m = month as i32;
            if m <= 2 {
                y -= 1;
                m += 12;
            }
            let a = (y as f64 / 100.0).floor();
            let b = 2.0 - a + (a / 4.0).floor();
            let jd = (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + day + b - 1524.5;
            if jd.is_finite() { Some(jd) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Modified Julian Date = Julian Date - 2400000.5.
pub fn mjd_from_julian_date(jd: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::time::mjd_from_julian_date",
        || stkcraft_trace::json!({"jd": stkcraft_trace::number(jd)}),
        || {
            if !jd.is_finite() {
                return None;
            }
            Some(jd - 2_400_000.5)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Julian Date to Gregorian calendar date, returning (year, month, fractional day).
pub fn calendar_from_julian_date(jd: f64) -> Option<(i32, u32, f64)> {
    stkcraft_trace::function(
        "mathlib::formulas::time::calendar_from_julian_date",
        || stkcraft_trace::json!({"jd": stkcraft_trace::number(jd)}),
        || {
            if !jd.is_finite() || jd < -4_000_000.0 || jd > 10_000_000.0 {
                return None;
            }
            let shifted = jd + 0.5;
            let z = shifted.floor();
            let fraction = shifted - z;
            let a = if z < 2_299_161.0 {
                z
            } else {
                let alpha = ((z - 1_867_216.25) / 36_524.25).floor();
                z + 1.0 + alpha - (alpha / 4.0).floor()
            };
            let b = a + 1524.0;
            let c = ((b - 122.1) / 365.25).floor();
            let d = (365.25 * c).floor();
            let e = ((b - d) / 30.6001).floor();
            let day = b - d - (30.6001 * e).floor() + fraction;
            let month = if e < 14.0 { e - 1.0 } else { e - 13.0 };
            let year = if month > 2.0 { c - 4716.0 } else { c - 4715.0 };
            if !day.is_finite() || !month.is_finite() || !year.is_finite() || !(1.0..13.0).contains(&month) {
                return None;
            }
            Some((year as i32, month as u32, day))
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Time entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::time::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            public_spec(
                "time.scale.tai",
                "TAI time scale and the SI second",
                Domain::Time,
                "TAI = UTC + \\Delta AT(t), with \\Delta AT a versioned leap-second table",
                Source::new(SourceKind::Standard, "IERS Conventions (2010), ch. 2 (time scales)"),
                &["UTC", "TAI", "DeltaAT"],
                &[("utc", "s")],
                &[("tai", "s")],
                "formulas::time",
                "tai_from_utc",
                &["crate:stkcraft-time", "crate:stkcraft-formats"],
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
                &["crate:stkcraft-time", "crate:stkcraft-formats", "command:scenario.new"],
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
                &["crate:stkcraft-time", "crate:stkcraft-frames"],
                "time.scale.tt.unit",
            ),
            public_spec(
                "time.julian.date",
                "Julian date and modified Julian date calendar conversion",
                Domain::Time,
                "JD = 1721424.5 + \\text{day number}, MJD = JD - 2400000.5",
                Source::new(SourceKind::Book, "Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2"),
                &["JD", "MJD", "day"],
                &[("utc", "s"), ("calendar", "date")],
                &[("jd", "day"), ("mjd", "day")],
                "formulas::time",
                "julian_date",
                &["crate:stkcraft-time", "command:ui.screenshot"],
                "time.julian.date.property",
            ),
        ]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value.len()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tt_is_fixed_offset_and_reversible() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::time::tt_is_fixed_offset_and_reversible", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(tt_from_tai(100.0), Some(132.184));
            assert_eq!(tai_from_tt(132.184), Some(100.0));
            assert!(tt_from_tai(f64::NAN).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn leap_table_is_data_driven() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::time::leap_table_is_data_driven", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let table = [(0.0, 10.0), (1_000.0, 11.0), (2_000.0, 12.0)];
            assert_eq!(tai_minus_utc(-1.0, &table), None);
            assert_eq!(tai_minus_utc(0.0, &table), Some(10.0));
            assert_eq!(tai_minus_utc(1_500.0, &table), Some(11.0));
            assert_eq!(tai_from_utc(100.0, 37.0), Some(137.0));
            assert_eq!(utc_from_tai(137.0, 37.0), Some(100.0));
            assert!(tai_minus_utc(10.0, &[(2.0, 1.0), (1.0, 2.0)]).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn julian_date_known_epochs_and_round_trip() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::time::julian_date_known_epochs_and_round_trip", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let j2000 = julian_date(2000, 1, 1.5).expect("J2000");
            assert!((j2000 - 2_451_545.0).abs() < 1e-9, "{j2000}");
            assert!((mjd_from_julian_date(j2000).expect("mjd") - 51_544.5).abs() < 1e-9);
            let (year, month, day) = calendar_from_julian_date(j2000).expect("calendar");
            assert_eq!((year, month), (2000, 1));
            assert!((day - 1.5).abs() < 1e-9);
            assert_eq!(julian_date(2026, 1, 1.0), Some(2_461_041.5));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
