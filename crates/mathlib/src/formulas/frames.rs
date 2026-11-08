//! Reference frames, precession/nutation and ellipsoid geometry.

use crate::registry::{Domain, FormulaSpec, LeanRef, Source, SourceKind};

use super::planned_spec;

/// Frame entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        planned_spec(
            "frames.precession.iau2006",
            "IAU 2006 (P03) precession matrix",
            Domain::Frames,
            "P(t) = R_3(-z_A)\\,R_2(\\theta_A)\\,R_3(-\\zeta_A)",
            Source::new(SourceKind::Paper, "Capitaine, Wallace & Chapront 2003, A&A 412:567-586, §3").with_doi("10.1051/0004-6361:20031527"),
            &["z_A", "theta_A", "zeta_A", "P"],
            &[("tt", "s")],
            &[("P", "matrix")],
            "formulas::frames",
            "precession_iau2006",
            &["crate:stkcraft-frames", "command:propagate.compute"],
            "frames.precession.iau2006.published",
        ),
        planned_spec(
            "frames.geodetic.wgs84",
            "WGS84 geodetic to ECEF and inverse",
            Domain::Frames,
            "N(\\phi) = \\frac{a}{\\sqrt{1 - e^2 \\sin^2 \\phi}}",
            Source::new(SourceKind::Standard, "NIMA TR8350.2 (3rd ed., 2000), §4; WGS84 ellipsoid definition"),
            &["a", "e", "phi", "lambda", "h"],
            &[("lat", "rad"), ("lon", "rad"), ("height", "km")],
            &[("x", "km"), ("y", "km"), ("z", "km")],
            "formulas::frames",
            "geodetic_to_ecef",
            &["crate:stkcraft-frames", "crate:stkcraft-scenario", "command:object.create"],
            "frames.geodetic.wgs84.property",
        ),
        planned_spec(
            "frames.teme.icrf",
            "TEME to ICRF rotation",
            Domain::Frames,
            "r_{ICRF} = R_{TEME\\to ICRF}(t)\\,r_{TEME}",
            Source::new(SourceKind::Paper, "Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753").with_doi("10.2514/6.2006-6753"),
            &["R", "r_TEME"],
            &[("teme", "km,km/s"), ("epoch", "s")],
            &[("icrf", "km,km/s")],
            "formulas::frames",
            "teme_to_icrf",
            &["crate:stkcraft-astro", "command:propagate.compute"],
            "frames.teme.icrf.published",
        ),
        planned_spec(
            "frames.rotation.compose",
            "Quaternion composition is associative",
            Domain::Frames,
            "(q_1 \\otimes q_2) \\otimes q_3 = q_1 \\otimes (q_2 \\otimes q_3)",
            Source::new(SourceKind::Paper, "Shoemake 1985, Computer Graphics 19(3):245-254, §2").with_doi("10.1145/325165.325242"),
            &["q1", "q2", "q3"],
            &[("q1", "quaternion"), ("q2", "quaternion"), ("q3", "quaternion")],
            &[("q123", "quaternion")],
            "formulas::frames",
            "compose",
            &["crate:stkcraft-frames", "crate:stkcraft-render"],
            "frames.rotation.compose.property",
        )
        .with_lean(LeanRef::new("stkcraft-formal", "Stkcraft.Frames", "compose_assoc", "pending-pin")),
    ]
}
