//! Orbit propagation: two-body, J2 long-period terms, force models and SGP4.

use crate::registry::{Domain, FormulaSpec, LeanRef, Source, SourceKind};

use super::planned_spec;

/// Orbit entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        planned_spec(
            "orbit.twobody.kepler",
            "Kepler equation solution and two-body state conversion",
            Domain::Orbit,
            "M = E - e \\sin E, \\qquad r = a(1 - e \\cos E)",
            Source::new(SourceKind::Book, "Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2"),
            &["M", "E", "e", "a", "mu"],
            &[("elements", "km,rad"), ("mu", "km^3/s^2")],
            &[("state", "km,km/s")],
            "formulas::orbit",
            "kepler",
            &["crate:stkcraft-astro", "command:propagate.compute", "skill:satellite"],
            "orbit.twobody.kepler.published",
        )
        .with_lean(LeanRef::new("stkcraft-formal", "Stkcraft.Kepler", "root_unique", "pending-pin")),
        planned_spec(
            "orbit.j2.secular",
            "J2 secular drift of RAAN, argument of perigee and mean anomaly",
            Domain::Orbit,
            "\\dot{\\Omega} = -\\frac{3}{2} J_2 \\left(\\frac{R}{p}\\right)^2 n \\cos i",
            Source::new(SourceKind::Book, "Vallado 2013, ch. 9; Montenbruck & Gill 2000, ch. 3"),
            &["J2", "R", "p", "n", "i"],
            &[("elements", "km,rad"), ("dt", "s")],
            &[("elements", "km,rad")],
            "formulas::orbit",
            "j2_secular",
            &["crate:stkcraft-astro", "command:propagate.compute"],
            "orbit.j2.secular.published",
        ),
        planned_spec(
            "orbit.forces.j2j4",
            "J2-J4 non-spherical gravity acceleration",
            Domain::Orbit,
            "a = -\\mu \\nabla \\left[ \\frac{1}{r} \\sum_{n=2}^{4} J_n \\left(\\frac{R}{r}\\right)^n P_n(\\cos\\theta) \\right]",
            Source::new(SourceKind::Book, "Montenbruck & Gill 2000, Satellite Orbits, ch. 3").with_doi("10.1007/978-3-642-58351-3"),
            &["mu", "J2", "J3", "J4", "R", "r", "theta"],
            &[("position", "km"), ("velocity", "km/s")],
            &[("acceleration", "km/s^2")],
            "formulas::orbit",
            "j2j4_acceleration",
            &["crate:stkcraft-astro", "command:propagate.compute"],
            "orbit.forces.j2j4.property",
        ),
        planned_spec(
            "orbit.sgp4.initl",
            "SGP4 initialization (INITL)",
            Domain::Orbit,
            "a_1 = \\left(\\frac{k_e}{n_0}\\right)^{2/3}, \\qquad \\delta_1 = \\frac{3}{2}\\frac{k_2}{a_1^2}\\frac{3\\cos^2 i_0 - 1}{(1-e_0^2)^{3/2}}",
            Source::new(SourceKind::Paper, "Hoots & Roehrich 1980, Spacetrack Report No. 3, §2; Vallado et al. 2006, AIAA 2006-6753, §3")
                .with_doi("10.2514/6.2006-6753"),
            &["k_e", "n_0", "k_2", "i_0", "e_0"],
            &[("tle", "two-line elements"), ("whichconst", "WGS72/WGS84")],
            &[("initl", "constants")],
            "formulas::orbit",
            "sgp4_initl",
            &["crate:stkcraft-astro", "command:propagate.compute", "skill:satellite"],
            "orbit.sgp4.initl.published",
        ),
    ]
}
