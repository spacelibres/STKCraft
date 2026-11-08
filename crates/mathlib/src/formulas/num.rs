//! Numerical methods: integration and root finding.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::planned_spec;

/// Numerical-method entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        planned_spec(
            "num.integrate.rk4",
            "Classical fourth-order Runge-Kutta step",
            Domain::Num,
            "y_{n+1} = y_n + \\frac{h}{6}\\left(k_1 + 2k_2 + 2k_3 + k_4\\right)",
            Source::new(SourceKind::Book, "Hairer, Norsett & Wanner 1993, Solving Ordinary Differential Equations I (2nd ed.), §II.1"),
            &["y", "h", "k1", "k2", "k3", "k4"],
            &[("y_n", "state"), ("h", "s")],
            &[("y_{n+1}", "state")],
            "formulas::num",
            "rk4_step",
            &["crate:stkcraft-astro", "command:propagate.compute"],
            "num.integrate.rk4.property",
        ),
        planned_spec(
            "num.root.brent",
            "Brent root finder with bisection fallback",
            Domain::Num,
            "find x in [a, b] with f(x) = 0 using inverse quadratic interpolation and bisection",
            Source::new(SourceKind::Book, "Brent 1973, Algorithms for Minimization without Derivatives, ch. 4"),
            &["f", "a", "b", "tol"],
            &[("f", "fn"), ("a", "domain"), ("b", "domain"), ("tol", "domain")],
            &[("x", "domain")],
            "formulas::num",
            "brent_root",
            &["crate:stkcraft-access", "command:access.compute"],
            "num.root.brent.unit",
        ),
        planned_spec(
            "num.interp.hermite",
            "Cubic Hermite interpolation with continuous position and velocity",
            Domain::Num,
            "p(t) = h_{00}(s)p_0 + h_{10}(s)h\\,m_0 + h_{01}(s)p_1 + h_{11}(s)h\\,m_1",
            Source::new(SourceKind::Paper, "Fritsch & Carlson 1980, SIAM J. Numer. Anal. 17(2):238-246").with_doi("10.1137/0717021"),
            &["p0", "m0", "p1", "m1", "h", "s"],
            &[("p0", "state"), ("m0", "state/s"), ("p1", "state"), ("m1", "state/s"), ("h", "s")],
            &[("p", "state")],
            "formulas::num",
            "hermite",
            &["crate:stkcraft-ephem", "crate:stkcraft-report"],
            "num.interp.hermite.property",
        ),
    ]
}
