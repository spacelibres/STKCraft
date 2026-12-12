//! Numerical methods: integration and root finding.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;

/// One classical fourth-order Runge-Kutta step for a first-order ODE y' = f(t, y).
///
/// Returns None when the step size, state or derivative contains a non-finite value, or when the
/// derivative closure changes the state dimension.
pub fn rk4_step<F>(t: f64, y: &[f64], h: f64, mut f: F) -> Option<Vec<f64>>
where
    F: FnMut(f64, &[f64]) -> Vec<f64>,
{
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::num::rk4_step",
        || stkcraft_trace::json!({"time":stkcraft_trace::number(t),"state_length":y.len(),"state":y.iter().take(64).map(|v|stkcraft_trace::number(*v)).collect::<Vec<_>>(),"truncated":y.len()>64,"step":stkcraft_trace::number(h),"callback":"provided"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !t.is_finite() || !h.is_finite() || h == 0.0 || y.is_empty() || y.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let n = y.len();
        let check = |values: &[f64]| values.len() == n && values.iter().all(|value| value.is_finite());
        let k1 = f(t, y);
        if !check(&k1) {
            return None;
        }
        let y2 = y.iter().zip(&k1).map(|(y, k)| y + 0.5 * h * k).collect::<Vec<_>>();
        let k2 = f(t + 0.5 * h, &y2);
        if !check(&k2) {
            return None;
        }
        let y3 = y.iter().zip(&k2).map(|(y, k)| y + 0.5 * h * k).collect::<Vec<_>>();
        let k3 = f(t + 0.5 * h, &y3);
        if !check(&k3) {
            return None;
        }
        let y4 = y.iter().zip(&k3).map(|(y, k)| y + h * k).collect::<Vec<_>>();
        let k4 = f(t + h, &y4);
        if !check(&k4) {
            return None;
        }
        let result = y
            .iter()
            .enumerate()
            .map(|(index, value)| value + h / 6.0 * (k1[index] + 2.0 * k2[index] + 2.0 * k3[index] + k4[index]))
            .collect::<Vec<_>>();
        if result.iter().all(|value| value.is_finite()) { Some(result) } else { None }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"result":value.as_ref().map(|v|v.iter().take(64).map(|x|stkcraft_trace::number(*x)).collect::<Vec<_>>()),"length":value.as_ref().map(Vec::len),"truncated":value.as_ref().is_some_and(|v|v.len()>64)})
    });
    __result
}

/// Brent's root finder with a bisection fallback. The bracket [a, b] must contain a sign change.
pub fn brent_root<F>(mut f: F, mut a: f64, mut b: f64, tol: f64, max_iterations: usize) -> Option<f64>
where
    F: FnMut(f64) -> f64,
{
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::num::brent_root",
        || stkcraft_trace::json!({"a":stkcraft_trace::number(a),"b":stkcraft_trace::number(b),"tolerance":stkcraft_trace::number(tol),"max_iterations":max_iterations,"callback":"provided"}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !a.is_finite() || !b.is_finite() || !tol.is_finite() || tol <= 0.0 || a >= b || max_iterations == 0 {
            return None;
        }
        let mut fa = f(a);
        let mut fb = f(b);
        if !fa.is_finite() || !fb.is_finite() || fa * fb > 0.0 {
            return None;
        }
        if fa.abs() <= tol {
            return Some(a);
        }
        if fb.abs() <= tol {
            return Some(b);
        }
        let mut c = b;
        let mut fc = fb;
        let mut d = b - a;
        let mut e = d;
        let limit = max_iterations.min(1_000);
        for _ in 0..limit {
            if (fb > 0.0 && fc > 0.0) || (fb < 0.0 && fc < 0.0) {
                c = a;
                fc = fa;
                d = b - a;
                e = d;
            }
            if fa.abs() < fb.abs() {
                a = b;
                b = c;
                c = a;
                fa = fb;
                fb = fc;
                fc = fa;
            }
            let tolerance = 2.0 * f64::EPSILON * b.abs() + 0.5 * tol;
            let midpoint = 0.5 * (c - b);
            if midpoint.abs() <= tolerance || fb == 0.0 {
                return Some(b);
            }
            if e.abs() >= tolerance && fa.abs() > fb.abs() {
                let s = fb / fa;
                let (mut p, mut q);
                if a == c {
                    p = 2.0 * midpoint * s;
                    q = 1.0 - s;
                } else {
                    let q1 = fa / fc;
                    let r = fb / fc;
                    p = s * (2.0 * midpoint * q1 * (q1 - r) - (b - a) * (r - 1.0));
                    q = (q1 - 1.0) * (r - 1.0) * (s - 1.0);
                }
                if p > 0.0 {
                    q = -q;
                } else {
                    p = -p;
                }
                if 2.0 * p < (3.0 * midpoint * q - (tolerance * q).abs()).min((e * q).abs()) {
                    e = d;
                    d = p / q;
                } else {
                    d = midpoint;
                    e = d;
                }
            } else {
                d = midpoint;
                e = d;
            }
            a = b;
            fa = fb;
            b += if d.abs() > tolerance {
                d
            } else if midpoint > 0.0 {
                tolerance
            } else {
                -tolerance
            };
            fb = f(b);
            if !fb.is_finite() {
                return None;
            }
        }
        Some(b)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"root":value.map(stkcraft_trace::number)})
    });
    __result
}

/// Cubic Hermite interpolation between two states with position and velocity (or value/slope).
///
/// The fraction s is in [0, 1] and h is the interval length.
pub fn hermite(p0: f64, m0: f64, p1: f64, m1: f64, h: f64, s: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::num::hermite",
        || stkcraft_trace::json!({"p0": stkcraft_trace::number(p0), "m0": stkcraft_trace::number(m0), "p1": stkcraft_trace::number(p1), "m1": stkcraft_trace::number(m1), "h": stkcraft_trace::number(h), "s": stkcraft_trace::number(s)}),
        || {
            if ![p0, m0, p1, m1, h, s].iter().all(|value| value.is_finite()) || h <= 0.0 || !(0.0..=1.0).contains(&s) {
                return None;
            }
            let s2 = s * s;
            let s3 = s2 * s;
            let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
            let h10 = s3 - 2.0 * s2 + s;
            let h01 = -2.0 * s3 + 3.0 * s2;
            let h11 = s3 - s2;
            Some(h00 * p0 + h10 * h * m0 + h01 * p1 + h11 * h * m1)
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

/// Numerical-method entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::num::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            public_spec(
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
            public_spec(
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
            public_spec(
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
    fn rk4_matches_exponential_growth() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::num::rk4_matches_exponential_growth", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let step = rk4_step(0.0, &[1.0], 0.1, |_t, y| vec![y[0]]).expect("valid step");
            assert!((step[0] - 0.1_f64.exp()).abs() < 1e-7, "{step:?}");
            assert!(rk4_step(0.0, &[1.0], 0.0, |_t, y| vec![y[0]]).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn brent_finds_square_root_two() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::num::brent_finds_square_root_two", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = brent_root(|x| x * x - 2.0, 1.0, 2.0, 1e-12, 100).expect("bracketed root");
            assert!((root - 2.0_f64.sqrt()).abs() < 1e-11, "{root}");
            assert!(brent_root(|x| x * x + 1.0, 0.0, 2.0, 1e-9, 100).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn hermite_interpolates_endpoints_and_midpoint() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::num::hermite_interpolates_endpoints_and_midpoint", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(hermite(0.0, 1.0, 1.0, 1.0, 1.0, 0.0), Some(0.0));
            assert_eq!(hermite(0.0, 1.0, 1.0, 1.0, 1.0, 1.0), Some(1.0));
            assert!((hermite(0.0, 1.0, 1.0, 1.0, 1.0, 0.5).expect("midpoint") - 0.5).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
