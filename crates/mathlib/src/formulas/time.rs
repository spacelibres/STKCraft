//! Time scales, leap seconds and calendar conversion.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::planned_spec;

/// Time entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        planned_spec(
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
        planned_spec(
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
        planned_spec(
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
        planned_spec(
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
}
