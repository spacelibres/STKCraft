//! Numerical methods: integration, root finding and interpolation.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};
use stkcraft_trace::json;

use super::public_spec;

/// Largest number of interpolation nodes accepted (counting each Hermite node twice). This is a
/// hostile-input bound of this crate, not a limit from any published format.
pub const MAX_INTERPOLATION_POINTS: usize = 64;

fn strictly_increasing_finite(times: &[f64]) -> bool {
    times.iter().all(|time| time.is_finite()) && times.windows(2).all(|pair| matches!(pair, [a, b] if a < b))
}

/// Start index of the `count` consecutive nodes used to interpolate at `t`, chosen as for NAIF SPK
/// types 8, 9, 12 and 13 (SPK Required Reading): an even count puts `t` between the two middle
/// nodes, an odd count centres the window on the node nearest `t` (the earlier one on a tie), and
/// near either end the window keeps its size and includes the first or last node. `times` must be
/// finite and strictly increasing and contain `t`. Traced as `mathlib::num::centred_window`.
pub fn centred_window(times: &[f64], count: usize, t: f64) -> Option<usize> {
    let result = centred_window_untraced(times, count, t);
    stkcraft_trace::function_result("mathlib::num::centred_window", || {
        json!({
            "input": {"formula":"num.interp.window","nodes": times.len(), "count": count, "t": t,"scale":"caller_preserved", "first": times.first(), "last": times.last()},
            "output": {"start": result.as_ref().ok()},
            "error_class": result.as_ref().err(),
        })
    });
    result.ok()
}

// The wrapper records the inputs, result and failure class under centred_window.
fn centred_window_untraced(times: &[f64], count: usize, t: f64) -> Result<usize, &'static str> {
    let n = times.len();
    if count == 0 || count > n {
        return Err("bad_count");
    }
    if !strictly_increasing_finite(times) {
        return Err("bad_times");
    }
    let (Some(first), Some(last)) = (times.first(), times.last()) else {
        return Err("bad_count");
    };
    if !t.is_finite() || t < *first || t > *last {
        return Err("outside_nodes");
    }
    // Last node at or before t, kept below the final node so that a bracketing pair exists.
    let lower = times.partition_point(|time| *time <= t).saturating_sub(1).min(n.saturating_sub(2));
    let anchor = if count % 2 == 0 {
        lower + 1
    } else if let (Some(&below), Some(&above)) = (times.get(lower), times.get(lower + 1)) {
        let left = t - below;
        let right = above - t;
        // A rounded tie may hide a strict inequality. FastTwoSum with the
        // larger magnitude first recovers the discarded part of each finite
        // difference (Rump, Ogita & Oishi, Accurate Floating-Point Summation
        // Part I, algorithm 2.5). Keep the earlier node on an exact tie.
        let residual = |a: f64, b: f64, sum: f64| {
            let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
            small - (sum - large)
        };
        let later = right < left || (right == left && left.is_finite() && residual(above, -t, right) < residual(t, -below, left));
        lower + usize::from(later)
    } else {
        lower
    };
    Ok(anchor.saturating_sub(count / 2).min(n - count))
}

/// Lagrange interpolation at `t` through the nodes (`times`, `values`): the unique polynomial of
/// degree `times.len() - 1` through them. Times must be finite and strictly increasing; at most
/// `MAX_INTERPOLATION_POINTS` nodes. Traced as `mathlib::num::lagrange`.
pub fn lagrange(times: &[f64], values: &[f64], t: f64) -> Option<f64> {
    let result = lagrange_untraced(times, values, t);
    stkcraft_trace::function_result("mathlib::num::lagrange", || {
        json!({
            "input": {"nodes": times.len(), "t": t, "first": times.first(), "last": times.last()},
            "output": {"value": result.as_ref().ok()},
            "error_class": result.as_ref().err(),
        })
    });
    result.ok()
}

fn lagrange_untraced(times: &[f64], values: &[f64], t: f64) -> Result<f64, &'static str> {
    if times.is_empty() || times.len() != values.len() {
        return Err("bad_count");
    }
    if times.len() > MAX_INTERPOLATION_POINTS {
        return Err("too_many_nodes");
    }
    if !strictly_increasing_finite(times) {
        return Err("bad_times");
    }
    if !t.is_finite() || values.iter().any(|value| !value.is_finite()) {
        return Err("non_finite");
    }
    let mut sum = 0.0;
    for (i, (ti, value)) in times.iter().zip(values).enumerate() {
        let weight = times.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, tj)| (t - tj) / (ti - tj)).product::<f64>();
        sum += value * weight;
    }
    if sum.is_finite() { Ok(sum) } else { Err("non_finite_result") }
}

/// Hermite interpolation at `t` through nodes with values and first derivatives: the unique
/// polynomial of degree `2 * times.len() - 1` matching both, built from divided differences on
/// doubled nodes. Returns the value and its derivative at `t`. Times must be finite and strictly
/// increasing; at most `MAX_INTERPOLATION_POINTS / 2` nodes. Traced as
/// `mathlib::num::hermite_with_derivative`.
pub fn hermite_with_derivative(times: &[f64], values: &[f64], derivatives: &[f64], t: f64) -> Option<(f64, f64)> {
    let result = hermite_untraced(times, values, derivatives, t);
    stkcraft_trace::function_result("mathlib::num::hermite_with_derivative", || {
        json!({
            "input": {"nodes": times.len(), "t": t, "first": times.first(), "last": times.last()},
            "output": result.as_ref().ok().map(|(value, derivative)| json!({"value": value, "derivative": derivative})),
            "error_class": result.as_ref().err(),
        })
    });
    result.ok()
}

fn hermite_untraced(times: &[f64], values: &[f64], derivatives: &[f64], t: f64) -> Result<(f64, f64), &'static str> {
    let k = times.len();
    if k == 0 || values.len() != k || derivatives.len() != k {
        return Err("bad_count");
    }
    if k > MAX_INTERPOLATION_POINTS / 2 {
        return Err("too_many_nodes");
    }
    if !strictly_increasing_finite(times) {
        return Err("bad_times");
    }
    if !t.is_finite() || values.iter().chain(derivatives).any(|value| !value.is_finite()) {
        return Err("non_finite");
    }
    let nodes: Vec<f64> = times.iter().flat_map(|time| [*time, *time]).collect();
    let mut coefficients: Vec<f64> = values.iter().flat_map(|value| [*value, *value]).collect();
    let m = nodes.len();
    for level in 1..m {
        for j in (level..m).rev() {
            let (Some(&current), Some(&previous), Some(&upper), Some(&lower)) =
                (coefficients.get(j), coefficients.get(j - 1), nodes.get(j), nodes.get(j - level))
            else {
                return Err("bad_count");
            };
            // A doubled node's first divided difference is the supplied derivative.
            let next = if level == 1 && j % 2 == 1 { *derivatives.get(j / 2).ok_or("bad_count")? } else { (current - previous) / (upper - lower) };
            if let Some(slot) = coefficients.get_mut(j) {
                *slot = next;
            }
        }
    }
    let mut value = *coefficients.last().ok_or("bad_count")?;
    let mut derivative = 0.0;
    for index in (0..m - 1).rev() {
        let (Some(&node), Some(&coefficient)) = (nodes.get(index), coefficients.get(index)) else {
            return Err("bad_count");
        };
        derivative = derivative * (t - node) + value;
        value = value * (t - node) + coefficient;
    }
    if value.is_finite() && derivative.is_finite() { Ok((value, derivative)) } else { Err("non_finite_result") }
}

/// One classical fourth-order Runge-Kutta step for a first-order ODE y' = f(t, y).
///
/// Returns None when the step size, state or derivative contains a non-finite value, or when the
/// derivative closure changes the state dimension.
pub fn rk4_step<F>(t: f64, y: &[f64], h: f64, mut f: F) -> Option<Vec<f64>>
where
    F: FnMut(f64, &[f64]) -> Vec<f64>,
{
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
    let result =
        y.iter().enumerate().map(|(index, value)| value + h / 6.0 * (k1[index] + 2.0 * k2[index] + 2.0 * k3[index] + k4[index])).collect::<Vec<_>>();
    if result.iter().all(|value| value.is_finite()) { Some(result) } else { None }
}

/// Brent's root finder with a bisection fallback. The bracket [a, b] must contain a sign change.
pub fn brent_root<F>(mut f: F, mut a: f64, mut b: f64, tol: f64, max_iterations: usize) -> Option<f64>
where
    F: FnMut(f64) -> f64,
{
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
}

/// Cubic Hermite interpolation between two states with position and velocity (or value/slope).
///
/// The fraction s is in [0, 1] and h is the interval length. This is the two-node case of
/// [`hermite_with_derivative`], which it calls.
pub fn hermite(p0: f64, m0: f64, p1: f64, m1: f64, h: f64, s: f64) -> Option<f64> {
    let result = if [p0, m0, p1, m1, h, s].iter().all(|v| v.is_finite()) && h > 0. && (0.0..=1.0).contains(&s) {
        hermite_with_derivative(&[0.0, h], &[p0, p1], &[m0, m1], s * h).map(|(value, _)| value)
    } else {
        None
    };
    stkcraft_trace::function_result("mathlib::num::hermite", || {
        json!({
            "input":{"formula":"num.interp.cubic","values":[p0,p1],"slopes_per_unit":[m0,m1],"interval_units":h,"fraction":s},
            "output":{"value":result},"error":result.is_none()
        })
    });
    result
}

/// Differentiate one sampled scalar in its original units per TAI second.
/// Each neighbor is (positive elapsed seconds from the center, value).
/// A single neighbor gives the one-sided secant. Never extend the grid.
pub fn sampled_rate(previous: Option<(f64, f64)>, value: f64, next: Option<(f64, f64)>) -> Option<f64> {
    let result = (|| {
        if !value.is_finite() || previous.into_iter().chain(next).any(|(h, v)| !h.is_finite() || h <= 0. || !v.is_finite()) {
            return None;
        }
        let slope = match (previous, next) {
            (Some((l, a)), Some((r, b))) => {
                let span = l + r;
                if !span.is_finite() {
                    return None;
                }
                // The opposite step weights each adjacent slope. An equal
                // average biases even a quadratic on an uneven grid.
                ((value - a) / l) * (r / span) + ((b - value) / r) * (l / span)
            }
            (Some((l, a)), None) => (value - a) / l,
            (None, Some((r, b))) => (b - value) / r,
            (None, None) => return None,
        };
        slope.is_finite().then_some(slope)
    })();
    stkcraft_trace::function_result("mathlib::num::sampled_rate", || {
        json!({
            "input":{"time_scale":"TAI","previous_s_value":previous,"value":value,"next_s_value":next,"source":"num.difference.sampled"},
            "output":{"units_per_s":result},"error":result.is_none().then_some("invalid_sample_stencil")
        })
    });
    result
}

/// Numerical-method entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    vec![
        public_spec(
            "num.difference.sampled","Sampled rate on an unequal grid",Domain::Num,
            r"D_0=\frac{r}{l+r}\frac{f_0-f_-}{l}+\frac{l}{l+r}\frac{f_+-f_0}{r}",
            Source::new(SourceKind::Derived,"Quadratic Lagrange interpolation differentiated at zero with nodes -l,0,r. Forward and backward boundary secants as in STK Relative Motion, Range Rate Numerical.")
                .with_url("https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm"),
            &["l","r","f"],&[("neighborOffsets","s"),("samples","scalar")],&[("slope","scalar/s")],
            "formulas::num","sampled_rate",&["crate:stkcraft-frames","command:object.relative"],"num.difference.sampled.property",
        ).with_assumptions(["One or two finite neighbors at positive TAI step lengths. One-sided secants at endpoints.",
            "Finite differences are sampling dependent. No acceleration model or error bound is assumed."]),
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
            "num.interp.window","Centred interpolation window",Domain::Num,
            "s=min(max(i-floor(k/2),0),n-k)",
            Source::new(SourceKind::Standard,"NAIF SPK Required Reading, types 8, 9, 12 and 13, window selection")
                .with_url("https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html"),
            &["i","k","n","s"],&[("nodes","s"),("count","nodes"),("query","s")],&[("start","index")],
            "formulas::num","centred_window",&["crate:stkcraft-ephem","command:kernel.state"],"num.interp.window.boundary",
        ).with_assumptions(["Finite strictly increasing nodes on one scale, in-range query. SPK 9/13 uses TDB seconds from J2000. Odd windows select the earlier node on an exact tie. OEM uses a separate integer TAI path."]),
        public_spec(
            "num.interp.cubic","Two-node cubic Hermite interpolation",Domain::Num,
            "H(s)=h00(s)p0+h10(s)hm0+h01(s)p1+h11(s)hm1",
            Source::new(SourceKind::Book,"Burden and Faires 2011, Numerical Analysis (9th ed.), section 3.4"),
            &["p0","m0","p1","m1","h","s"],
            &[("p0","value"),("m0","value/unit"),("p1","value"),("m1","value/unit"),("h","unit"),("s","1")],&[("interpolated","value")],
            "formulas::num","hermite",&["Rust API: num::hermite"],"num.interp.cubic.property",
        ).with_assumptions(["Finite inputs. Positive interval h. Fraction s in [0,1]. This helper delegates to the divided difference implementation."]),
        public_spec(
            "num.interp.hermite",
            "Hermite interpolation through values and first derivatives (divided differences on doubled nodes)",
            Domain::Num,
            "H_{2k-1}(t) = \\sum_{j=0}^{2k-1} f[z_0,\\dots,z_j] \\prod_{i<j} (t - z_i),\\quad z_{2i} = z_{2i+1} = t_i,\\ f[z_{2i}, z_{2i+1}] = f'(t_i)",
            Source::new(SourceKind::Book, "Burden & Faires 2011, Numerical Analysis (9th ed.), §3.4"),
            &["t_i", "f_i", "f_prime_i", "z", "H"],
            &[("t_i", "s"), ("f_i", "state"), ("f_prime_i", "state/s"), ("t", "s")],
            &[("H", "state"), ("dH/dt", "state/s")],
            "formulas::num",
            "hermite_with_derivative",
            &["crate:stkcraft-ephem", "crate:stkcraft-formats", "command:kernel.state"],
            "num.interp.hermite.property",
        ),
        public_spec(
            "num.interp.lagrange",
            "Lagrange interpolation through a centred window of nodes",
            Domain::Num,
            "L(t) = \\sum_{i} f_i \\prod_{j \\ne i} \\frac{t - t_j}{t_i - t_j}",
            Source::new(SourceKind::Book, "Burden & Faires 2011, Numerical Analysis (9th ed.), §3.1"),
            &["t_i", "f_i", "L"],
            &[("t_i", "s"), ("f_i", "state"), ("t", "s")],
            &[("L", "state")],
            "formulas::num",
            "lagrange",
            &["crate:stkcraft-ephem", "crate:stkcraft-formats", "command:kernel.state"],
            "num.interp.lagrange.property",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampled_rates_recover_unequal_step_quadratics() {
        // 3 t² − 5 t + 7 at -1, 0, 3 seconds.
        let prev = Some((1., 15.));
        let next = Some((3., 19.));
        assert_eq!(sampled_rate(prev, 7., next), Some(-5.));
        assert_eq!(sampled_rate(prev, 7., None), Some(-8.));
        assert_eq!(sampled_rate(None, 7., next), Some(4.));
        assert_eq!(sampled_rate(None, 7., None), None);
        for h in [0., -1., f64::INFINITY, f64::NAN] {
            assert!(sampled_rate(Some((h, 0.)), 7., next).is_none());
            assert!(sampled_rate(prev, 7., Some((h, 0.))).is_none());
        }
        assert!(sampled_rate(prev, f64::NAN, None).is_none());
        assert!(sampled_rate(prev, 7., Some((1., f64::INFINITY))).is_none());
        assert!(sampled_rate(None, -f64::MAX, Some((1., f64::MAX))).is_none());
        assert!(sampled_rate(Some((f64::MAX, 0.)), 0., Some((f64::MAX, 1.))).is_none());
    }

    #[test]
    fn rk4_matches_exponential_growth() {
        let step = rk4_step(0.0, &[1.0], 0.1, |_t, y| vec![y[0]]).expect("valid step");
        assert!((step[0] - 0.1_f64.exp()).abs() < 1e-7, "{step:?}");
        assert!(rk4_step(0.0, &[1.0], 0.0, |_t, y| vec![y[0]]).is_none());
    }

    #[test]
    fn brent_finds_square_root_two() {
        let root = brent_root(|x| x * x - 2.0, 1.0, 2.0, 1e-12, 100).expect("bracketed root");
        assert!((root - 2.0_f64.sqrt()).abs() < 1e-11, "{root}");
        assert!(brent_root(|x| x * x + 1.0, 0.0, 2.0, 1e-9, 100).is_none());
    }

    #[test]
    fn hermite_interpolates_endpoints_and_midpoint() {
        assert_eq!(hermite(0.0, 1.0, 1.0, 1.0, 1.0, 0.0), Some(0.0));
        assert_eq!(hermite(0.0, 1.0, 1.0, 1.0, 1.0, 1.0), Some(1.0));
        assert!((hermite(0.0, 1.0, 1.0, 1.0, 1.0, 0.5).expect("midpoint") - 0.5).abs() < 1e-12);
        // The cubic Hermite basis on [2, 5] for x^4: closed form h00..h11.
        let (t0, t1, t) = (2.0_f64, 5.0_f64, 3.2_f64);
        let (h, s) = (t1 - t0, (t - t0) / (t1 - t0));
        let expected = (2.0 * s.powi(3) - 3.0 * s * s + 1.0) * t0.powi(4)
            + (s.powi(3) - 2.0 * s * s + s) * h * 4.0 * t0.powi(3)
            + (-2.0 * s.powi(3) + 3.0 * s * s) * t1.powi(4)
            + (s.powi(3) - s * s) * h * 4.0 * t1.powi(3);
        let actual = hermite(t0.powi(4), 4.0 * t0.powi(3), t1.powi(4), 4.0 * t1.powi(3), h, s).expect("cubic");
        assert!((actual - expected).abs() < 1e-11 * expected.abs(), "{actual} vs {expected}");
    }

    const UNEVEN: [f64; 6] = [0.0, 11.0, 24.0, 39.0, 56.0, 75.0];

    #[test]
    fn lagrange_reproduces_polynomials_up_to_its_degree_on_uneven_nodes() {
        let cubic = |t: f64| 3.0 - 2.0 * t + 0.5 * t * t - 1.0e-3 * t.powi(3);
        let times = &UNEVEN[1..5];
        let values: Vec<f64> = times.iter().map(|t| cubic(*t)).collect();
        for t in [11.0, 17.5, 30.0, 56.0] {
            let value = lagrange(times, &values, t).expect("value");
            assert!((value - cubic(t)).abs() < 1e-10 * cubic(t).abs().max(1.0), "{t}: {value}");
        }
        // A quartic is not reproduced by four nodes; the error at 30 is the nodal product times 1e-4.
        let quartic_values: Vec<f64> = times.iter().map(|t| 1.0e-4 * t.powi(4)).collect();
        let nodal: f64 = times.iter().map(|ti| 30.0 - ti).product();
        let error = 1.0e-4 * 30.0_f64.powi(4) - lagrange(times, &quartic_values, 30.0).expect("value");
        assert!((error - 1.0e-4 * nodal).abs() < 1e-9, "{error} vs {}", 1.0e-4 * nodal);
    }

    #[test]
    fn hermite_with_derivative_reproduces_a_quintic_and_its_derivative() {
        let p = |t: f64| 1.0 + 0.5 * t - 2.0e-3 * t.powi(2) + 3.0e-5 * t.powi(3) - 1.0e-7 * t.powi(4) + 2.0e-10 * t.powi(5);
        let dp = |t: f64| 0.5 - 4.0e-3 * t + 9.0e-5 * t.powi(2) - 4.0e-7 * t.powi(3) + 1.0e-9 * t.powi(4);
        let times = &UNEVEN[2..5];
        let values: Vec<f64> = times.iter().map(|t| p(*t)).collect();
        let rates: Vec<f64> = times.iter().map(|t| dp(*t)).collect();
        for t in [24.0, 30.0, 47.5, 56.0] {
            let (value, derivative) = hermite_with_derivative(times, &values, &rates, t).expect("value");
            assert!((value - p(t)).abs() < 1e-11 * p(t).abs().max(1.0), "{t}: {value}");
            assert!((derivative - dp(t)).abs() < 1e-11, "{t}: {derivative}");
        }
    }

    #[test]
    fn centred_window_resolves_rounded_ties() {
        // Exact distances are 1±2^-54 but both round to 1 in binary64.
        let q = f64::EPSILON / 4.;
        for (t, index) in [(q, 1), (0., 0), (-q, 0)] {
            assert_eq!(centred_window(&[-1., 1.], 1, t), Some(index));
            assert_eq!(centred_window(&[-2., -1., 1., 2.], 3, t), Some(index));
        }
        assert_eq!(centred_window(&[-f64::MAX, f64::MAX], 1, f64::MAX / 2.), Some(1));
        assert_eq!(centred_window(&[-f64::MAX, f64::MAX], 1, 0.), Some(0));
        assert_eq!(centred_window(&[0., 0.], 1, 0.), None);
    }

    #[test]
    fn cubic_reproduces_monomials() {
        for n in 0..=3_i32 {
            for s in [0., 0.25, 0.5, 0.75, 1.] {
                let v = hermite(1., f64::from(n), 3_f64.powi(n), f64::from(n) * 3_f64.powi(n - 1), 2., s);
                assert_eq!(v, Some((1. + 2. * s).powi(n)));
            }
        }
        assert!(hermite(1., 0., 3., 1., 0., 0.5).is_none());
        assert!(hermite(1., 0., 3., 1., 2., 1.01).is_none());
    }

    #[test]
    fn centred_window_follows_the_even_odd_and_end_rules() {
        // Even counts bracket t with the middle pair.
        assert_eq!(centred_window(&UNEVEN, 2, 30.0), Some(2));
        assert_eq!(centred_window(&UNEVEN, 4, 30.0), Some(1));
        // Odd counts centre on the nearest node (39 is nearer to 35 than 24 is; ties take the earlier).
        assert_eq!(centred_window(&UNEVEN, 3, 35.0), Some(2));
        assert_eq!(centred_window(&UNEVEN, 3, 25.0), Some(1));
        assert_eq!(centred_window(&UNEVEN, 3, 31.5), Some(1));
        assert_eq!(centred_window(&UNEVEN, 1, 70.0), Some(5));
        // At the ends the window shifts inward and keeps its size.
        assert_eq!(centred_window(&UNEVEN, 3, 0.0), Some(0));
        assert_eq!(centred_window(&UNEVEN, 4, 2.0), Some(0));
        assert_eq!(centred_window(&UNEVEN, 4, 75.0), Some(2));
        assert_eq!(centred_window(&UNEVEN, 6, 40.0), Some(0));
        assert_eq!(centred_window(&[5.0], 1, 5.0), Some(0));
    }

    #[test]
    fn interpolation_rejects_hostile_input() {
        assert!(centred_window(&UNEVEN, 0, 30.0).is_none());
        assert!(centred_window(&UNEVEN, 7, 30.0).is_none());
        assert!(centred_window(&UNEVEN, 2, -1.0).is_none());
        assert!(centred_window(&UNEVEN, 2, f64::NAN).is_none());
        assert!(centred_window(&[0.0, 2.0, 1.0], 2, 0.5).is_none());
        assert!(centred_window(&[0.0, 0.0], 2, 0.0).is_none());
        assert!(centred_window(&[], 1, 0.0).is_none());
        assert!(lagrange(&[0.0, 1.0], &[1.0], 0.5).is_none());
        assert!(lagrange(&[1.0, 0.0], &[1.0, 2.0], 0.5).is_none());
        assert!(lagrange(&[0.0, 1.0], &[1.0, f64::INFINITY], 0.5).is_none());
        let many: Vec<f64> = (0..=MAX_INTERPOLATION_POINTS).map(|i| i as f64).collect();
        assert!(lagrange(&many, &many, 1.5).is_none());
        assert!(hermite_with_derivative(&many[..33], &many[..33], &many[..33], 1.5).is_none());
        assert!(hermite_with_derivative(&[0.0, 1.0], &[0.0, 1.0], &[1.0], 0.5).is_none());
        assert!(hermite_with_derivative(&[0.0, 0.0], &[0.0, 1.0], &[1.0, 1.0], 0.5).is_none());
        assert!(hermite_with_derivative(&[], &[], &[], 0.5).is_none());
    }

    mod traces {
        use super::*;
        use std::sync::{Arc, Mutex};
        use stkcraft_trace::{Sink, Value};

        #[derive(Default)]
        struct Capture(Mutex<Vec<Value>>);

        impl Sink for Capture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _event: &'static str, fields: Value) {
                self.0.lock().unwrap().push(fields);
            }
        }

        fn traces(function: &str, run: impl FnOnce()) -> Vec<Value> {
            let sink = Arc::new(Capture::default());
            let guard = stkcraft_trace::install(sink.clone());
            run();
            drop(guard);
            sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
        }

        #[test]
        fn interpolation_traces_counts_span_and_result_or_class() {
            let window = traces("mathlib::num::centred_window", || {
                centred_window(&UNEVEN, 3, 35.0).unwrap();
                assert!(centred_window(&UNEVEN, 3, 99.0).is_none());
            });
            assert_eq!(window[0]["input"]["nodes"], 6);
            assert_eq!(window[0]["output"]["start"], 2);
            assert_eq!(window[1]["error_class"], "outside_nodes");
            let lag = traces("mathlib::num::lagrange", || {
                lagrange(&[0.0, 1.0], &[0.0, 2.0], 0.5).unwrap();
            });
            assert_eq!(lag[0]["output"]["value"], 1.0);
            assert_eq!(lag[0]["input"]["last"], 1.0);
            let her = traces("mathlib::num::hermite_with_derivative", || {
                assert!(hermite_with_derivative(&[1.0, 0.0], &[0.0, 0.0], &[0.0, 0.0], 0.5).is_none());
            });
            assert_eq!(her[0]["error_class"], "bad_times");
            assert!(her[0]["output"].is_null());
        }
    }
}
