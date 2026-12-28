//! Orbit propagation: two-body, J2 long-period terms, force models and SGP4.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;

use std::f64::consts::{PI, TAU};
use stkcraft_trace::{function_result, json};

const ITERATION_LIMIT: usize = 128;

// Preserve tiny negative phases. Subtracting them from a full turn first can erase them.
fn principal(angle: f64) -> f64 {
    let phase = angle % TAU;
    let result = if phase.abs() > PI { phase - TAU.copysign(phase) } else { phase };
    function_result("mathlib::orbit::principal", || json!({"input":{"angle_rad":angle},"output":{"signed_rad":result}}));
    result
}

// For |E| <= 1/2 evaluate E-sin(E) as an odd series through E^17. The first
// omitted term bounds the real truncation by |E|^19/19!, independently of rounding.
fn elliptic_mean(e: f64, angle: f64) -> f64 {
    let value = if angle.abs() <= 0.5 {
        let square = angle * angle;
        let mut term = angle * square / 6.;
        let mut sum = term;
        for n in [5., 7., 9., 11., 13., 15., 17.] {
            term *= -square / (n * (n - 1.));
            sum += term;
        }
        e.mul_add(sum, (1. - e) * angle)
    } else if angle.abs() == PI {
        angle
    } else {
        (-e).mul_add(angle.sin(), angle)
    };
    function_result("mathlib::orbit::elliptic_mean", || json!({"input":{"e":e,"eccentric_rad":angle},"output":{"mean_rad":value}}));
    value
}

/// Principal signed mean anomaly at the epoch of an elliptic true anomaly, in radians.
pub fn true_to_mean(e: f64, true_rad: f64) -> Option<f64> {
    let result = (|| {
        if !(0.0..1.0).contains(&e) || !true_rad.is_finite() {
            return None;
        }
        let nu = principal(true_rad);
        if e == 0. || nu == 0. || nu.abs() == PI {
            return Some(nu);
        }
        let (s, c) = (0.5 * nu).sin_cos();
        let eccentric = 2. * ((1. - e).sqrt() * s).atan2((1. + e).sqrt() * c);
        let mean = elliptic_mean(e, eccentric);
        // A non-zero anomaly lost to underflow cannot select an epoch reliably.
        (mean.is_finite() && mean != 0.).then_some(mean)
    })();
    function_result(
        "mathlib::orbit::true_to_mean",
        || json!({"input":{"e":e,"true_rad":true_rad},"output":{"mean_rad":result},"error":result.is_none()}),
    );
    result
}

/// Bounded Newton iteration with a bisection fallback. Solve on [0,π] by odd
/// symmetry. Each proposal must be strictly internal. Exhaustion is an error.
fn solve_signed(e: f64, mean_rad: f64, limit: usize) -> Option<f64> {
    let mut iterations = 0;
    let mut bisections = 0;
    let mut last_residual = None;
    let result = (|| {
        if !(0.0..1.0).contains(&e) || !mean_rad.is_finite() {
            return None;
        }
        let phase = principal(mean_rad);
        let m = phase.abs();
        if m == 0. || e == 0. || m == PI {
            return Some(phase);
        }
        let (mut lo, mut hi) = (m, (m + e).min(PI));
        let mut x = if e < 0.8 { m } else { (m / (1. - e)).min((6. * m / e).cbrt()).min(hi) };
        for _ in 0..limit.min(ITERATION_LIMIT) {
            iterations += 1;
            let f = elliptic_mean(e, x) - m;
            let d = (1. - e) + 2. * e * (0.5 * x).sin().powi(2);
            last_residual = Some(f);
            if !f.is_finite() || d <= 0. || !d.is_finite() {
                return None;
            }
            let step = f / d;
            // The residual and correction are local stopping criteria, not a
            // certified global f64 error bound. Never accept a stalled wide step.
            if f == 0. || (f.abs() <= 16. * f64::EPSILON * m && step.abs() <= 16. * f64::EPSILON * x) {
                return Some(x.copysign(phase));
            }
            if f > 0. {
                hi = x;
            } else {
                lo = x;
            }
            if hi - lo <= 8. * f64::EPSILON * hi {
                return Some((lo + (hi - lo) * 0.5).copysign(phase));
            }
            let proposal = x - step;
            x = if proposal > lo && proposal < hi && proposal != x {
                proposal
            } else {
                bisections += 1;
                lo + (hi - lo) * 0.5
            };
        }
        None
    })();
    function_result("mathlib::orbit::solve_signed", || {
        json!({
            "input":{"formula":"orbit.twobody.kepler","e":e,"mean_rad":mean_rad,"limit":limit.min(ITERATION_LIMIT)},
            "output":{"eccentric_rad":result,"iterations":iterations,"bisections":bisections,"last_positive_branch_residual_rad":last_residual},
            "error":result.is_none()
        })
    });
    result
}

/// Solve M = E - e sin E for 0 <= e < 1. The public angle retains the positive
/// full-turn convention. State conversion uses the signed root before wrapping.
pub fn kepler_equation(eccentricity: f64, mean_anomaly_rad: f64) -> Option<f64> {
    let result = solve_signed(eccentricity, mean_anomaly_rad, ITERATION_LIMIT).map(|angle| angle.rem_euclid(TAU));
    function_result("mathlib::orbit::kepler_equation", || {
        json!({
            "input":{"e":eccentricity,"mean_rad":mean_anomaly_rad},"output":{"eccentric_rad":result},"error":result.is_none()
        })
    });
    result
}

/// Classical elliptic elements to Cartesian state in the supplied inertial basis.
pub fn elements_to_state(
    a_km: f64,
    eccentricity: f64,
    inclination_rad: f64,
    raan_rad: f64,
    arg_perigee_rad: f64,
    mean_anomaly_rad: f64,
    mu_km3_s2: f64,
) -> Option<[f64; 6]> {
    let result = (|| {
        if !a_km.is_finite() || a_km <= 0. || !mu_km3_s2.is_finite() || mu_km3_s2 <= 0. {
            return None;
        }
        let e = eccentricity;
        let angle = solve_signed(e, mean_anomaly_rad, ITERATION_LIMIT)?;
        let (s, c) = if angle.abs() == PI { (0., -1.) } else { angle.sin_cos() };
        let one_minus_cos = 2. * (angle * 0.5).sin().powi(2);
        let beta = ((1. - e) * (1. + e)).sqrt();
        let scaled_radius = (1. - e) + e * one_minus_cos;
        let r = a_km * scaled_radius;
        if !r.is_finite() || r <= 0. {
            return None;
        }
        let cos_minus_e = if angle.abs() <= 0.5 { (1. - e) - one_minus_cos } else { c - e };
        let speed = mu_km3_s2.sqrt() / a_km.sqrt() / scaled_radius;
        if !speed.is_finite() || speed <= 0. {
            return None;
        }
        let rot = super::frames::perifocal_to_inertial(raan_rad, inclination_rad, arg_perigee_rad)?;
        let [x, y, z] = super::frames::transform(&rot, [a_km * cos_minus_e, a_km * beta * s, 0.])?;
        let [vx, vy, vz] = super::frames::transform(&rot, [-speed * s, speed * beta * c, 0.])?;
        Some([x, y, z, vx, vy, vz])
    })();
    function_result("mathlib::orbit::elements_to_state", || {
        json!({
            "input":{"formula":"orbit.twobody.elements","frame":"caller_inertial","a_km":a_km,"e":eccentricity,"inclination_rad":inclination_rad,"node_rad":raan_rad,"periapsis_rad":arg_perigee_rad,"mean_rad":mean_anomaly_rad,"mu_km3_s2":mu_km3_s2},
            "output":{"state_km_km_s":result},"error":result.is_none()
        })
    });
    result
}

/// J2 secular rates (RAAN, argument of perigee, mean anomaly) in radians per second.
pub fn j2_secular_rates(j2: f64, re_km: f64, p_km: f64, n_rad_s: f64, inclination_rad: f64, eccentricity: f64) -> Option<[f64; 3]> {
    if ![j2, re_km, p_km, n_rad_s, inclination_rad, eccentricity].iter().all(|value| value.is_finite())
        || p_km <= 0.0
        || re_km <= 0.0
        || !(0.0..1.0).contains(&eccentricity)
    {
        return None;
    }
    let ratio = (re_km / p_km) * (re_km / p_km);
    let cos_i = inclination_rad.cos();
    let common = 1.5 * j2 * ratio * n_rad_s;
    let raan_dot = -common * cos_i;
    let argp_dot = 0.5 * common * (5.0 * cos_i * cos_i - 1.0);
    let mean_dot = 0.5 * common * (1.0 - eccentricity * eccentricity).sqrt() * (3.0 * cos_i * cos_i - 1.0);
    Some([raan_dot, argp_dot, mean_dot])
}

fn legendre(n: usize, u: f64) -> (f64, f64) {
    match n {
        2 => ((3.0 * u * u - 1.0) / 2.0, 3.0 * u),
        3 => ((5.0 * u * u * u - 3.0 * u) / 2.0, (15.0 * u * u - 3.0) / 2.0),
        _ => {
            let u2 = u * u;
            ((35.0 * u2 * u2 - 30.0 * u2 + 3.0) / 8.0, (35.0 * u2 * u - 15.0 * u) / 2.0)
        }
    }
}

/// J2-J4 zonal gravity acceleration at a position, using the standard Legendre expansion.
pub fn j2j4_acceleration(position: [f64; 3], velocity: [f64; 3], mu: f64, j2: f64, j3: f64, j4: f64, re_km: f64) -> Option<[f64; 3]> {
    let result = (|| {
        if !position.iter().chain(velocity.iter()).all(|value| value.is_finite())
            || ![mu, j2, j3, j4, re_km].iter().all(|value| value.is_finite())
            || mu <= 0.0
            || re_km <= 0.0
        {
            return None;
        }
        let r = (position[0] * position[0] + position[1] * position[1] + position[2] * position[2]).sqrt();
        if !r.is_finite() || r < 1.0e-9 {
            return None;
        }
        let u = (position[2] / r).clamp(-1.0, 1.0);
        let p = re_km / r;
        let mut sum_x = 0.0;
        let mut sum_z = 0.0;
        for (n, coefficient) in [(2_usize, j2), (3, j3), (4, j4)] {
            if coefficient == 0.0 {
                continue;
            }
            let (pn, dpn) = legendre(n, u);
            let pn_power = p.powi(n as i32);
            sum_x += coefficient * pn_power * ((n as f64 + 1.0) * pn + u * dpn);
            // Differentiate the zonal potential before evaluating at u=0. P3'(0) is nonzero.
            sum_z += coefficient * pn_power * ((n as f64 + 1.0) * u * pn - (1.0 - u * u) * dpn);
        }
        let factor = -mu / (r * r * r);
        let acceleration = [factor * position[0] * (1.0 - sum_x), factor * position[1] * (1.0 - sum_x), factor * (position[2] - r * sum_z)];
        if acceleration.iter().all(|value| value.is_finite()) { Some(acceleration) } else { None }
    })();
    stkcraft_trace::function_result("mathlib::orbit::j2j4_acceleration", || {
        stkcraft_trace::json!({
            "input":{"position_km":position,"velocity_km_s":velocity,"mu_km3_s2":mu,"unnormalized":[j2,j3,j4],"equatorial_radius_km":re_km,"frame":"body equatorial"},
            "output":{"acceleration_km_s2":result},"error":result.is_none()
        })
    });
    result
}

/// SGP4 initialization constants produced by INITL from TLE mean elements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sgp4Initl {
    pub a1: f64,
    pub del1: f64,
    pub ao: f64,
    pub delo: f64,
}

/// SGP4 INITL constants (WGS72/WGS84 k_e and k_2 supplied by the caller).
pub fn sgp4_initl(k_e: f64, n_0: f64, k_2: f64, i_0: f64, e_0: f64) -> Option<Sgp4Initl> {
    if ![k_e, n_0, k_2, i_0, e_0].iter().all(|value| value.is_finite()) || k_e <= 0.0 || n_0 <= 0.0 || !(0.0..1.0).contains(&e_0) {
        return None;
    }
    let a1 = (k_e / n_0).powf(2.0 / 3.0);
    if !a1.is_finite() || a1 <= 0.0 {
        return None;
    }
    let cos_i = i_0.cos();
    let theta2 = cos_i * cos_i;
    let x3fact = 3.0 * theta2 - 1.0;
    let beta = (1.0 - e_0 * e_0).sqrt();
    let beta3 = beta * beta * beta;
    if beta3 <= 0.0 {
        return None;
    }
    let del1 = 1.5 * k_2 * x3fact / (a1 * a1 * beta3);
    let ao = a1 * (1.0 - del1 * (1.0 / 3.0 + del1 * (1.0 + 134.0 / 81.0 * del1)));
    let delo = 1.5 * k_2 * x3fact / (ao * ao * beta3);
    let result = Sgp4Initl { a1, del1, ao, delo };
    if [result.a1, result.del1, result.ao, result.delo].iter().all(|value| value.is_finite()) { Some(result) } else { None }
}

/// Orbit entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let specs=vec![
        public_spec(
            "orbit.twobody.kepler",
            "Elliptic Kepler equation solution",
            Domain::Orbit,
            "M = E - e \\sin E",
            Source::new(SourceKind::Book, "Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2"),
            &["M", "E", "e"],
            &[("e", "1"), ("M", "rad")],
            &[("E", "rad")],
            "formulas::orbit",
            "kepler_equation",
            &["formulas::orbit::elements_to_state", "crate:stkcraft-astro", "crate:stkcraft-scenario"],
            "orbit.twobody.kepler.boundary",
        ).with_assumptions([
            "Elliptic only, 0 <= e < 1. Input is reduced modulo binary64 tau. The real error estimate is for one unwrapped branch.",
            "Positive-angle public result. State evaluation uses the signed root. Local termination tests do not certify a global floating-point error bound.",
            "Independent of the generalized equations inside SGP4 and SDP4.",
        ]),
        public_spec(
            "orbit.twobody.mean","True to mean anomaly at epoch",Domain::Orbit,
            r"E=2\operatorname{atan2}(\sqrt{1-e}\sin(\nu/2),\sqrt{1+e}\cos(\nu/2)),\quad M=E-e\sin E",
            Source::new(SourceKind::Book,"Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, anomaly conversion"),
            &["e","nu","E","M"],&[("e","1"),("trueAnomaly","rad")],&[("meanAnomaly","rad")],
            "formulas::orbit","true_to_mean",&["crate:stkcraft-scenario","command:object.state"],"orbit.twobody.mean.boundary",
        ).with_assumptions(["Elliptic orbit, 0 <= e < 1. True anomaly measured from periapsis. Signed principal angles at a common epoch."]),
        public_spec(
            "orbit.twobody.elements","Cartesian state from classical elliptic elements",Domain::Orbit,
            r"r=a(1-e\cos E),\quad v^2=\mu(2/r-1/a)",
            Source::new(SourceKind::Book,"Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, classical elements to state"),
            &["a","e","i","node","periapsis","M","mu"],
            &[("semimajorAxis","km"),("e","1"),("inclination","rad"),("node","rad"),("periapsis","rad"),("meanAnomaly","rad"),("mu","km^3/s^2")],
            &[("position","km"),("velocity","km/s")],"formulas::orbit","elements_to_state",
            &["crate:stkcraft-astro","crate:stkcraft-scenario","command:object.state","command:propagate.track"],"orbit.twobody.elements.property",
        ).with_assumptions(["Positive GM and semimajor axis, 0 <= e < 1. Common inertial basis and epoch. Instantaneous Kepler velocity excludes derivatives of secular angles.","TLE mean elements used as a two-body approximation do not become an osculating SGP4 state."]),
        public_spec(
            "orbit.j2.secular",
            "J2 secular drift of RAAN, argument of perigee and mean anomaly",
            Domain::Orbit,
            "\\dot{\\Omega} = -\\frac{3}{2} J_2 \\left(\\frac{R}{p}\\right)^2 n \\cos i",
            Source::new(SourceKind::Book, "Vallado 2013, ch. 9; Montenbruck & Gill 2000, ch. 3"),
            &["J2", "R", "p", "n", "i"],
            &[("J2","1"),("R","km"),("p","km"),("n","rad/s"),("i","rad"),("e","1")],
            &[("node","rad/s"),("perigee","rad/s"),("mean","rad/s")],
            "formulas::orbit",
            "j2_secular_rates",
            &["test:j2_rates_have_published_signs"],
            "orbit.j2.secular.property",
        ),
        public_spec(
            "orbit.forces.j2j4",
            "Central and unnormalized J2-J4 zonal gravity acceleration",
            Domain::Orbit,
            "a = \\nabla \\left[ \\frac{\\mu}{r} (1 - \\sum_{n=2}^{4} J_n (R/r)^n P_n(z/r)) \\right]",
            Source::new(SourceKind::Book, "Montenbruck & Gill 2000, Satellite Orbits, ch. 3").with_doi("10.1007/978-3-642-58351-3"),
            &["mu", "J2", "J3", "J4", "R", "r", "theta"],
            &[("position", "km"), ("velocity", "km/s"),("mu","km^3/s^2"),("J2","1"),("J3","1"),("J4","1"),("R","km")],
            &[("acceleration", "km/s^2")],
            "formulas::orbit",
            "j2j4_acceleration",
            &["test:zonal_equator_retains_the_odd_gradient","test:j2_acceleration_matches_equatorial_formula"],
            "orbit.forces.j2j4.property",
        ).with_assumptions(["Body-equatorial Cartesian state, positive GM and radius, nonzero distance. Unnormalized zonal coefficients with u=z/r. Exterior potential only. Velocity is checked for finiteness but does not enter the potential."]),
        public_spec(
            "orbit.sgp4.initl",
            "SGP4 initialization (INITL)",
            Domain::Orbit,
            "a_1 = \\left(\\frac{k_e}{n_0}\\right)^{2/3}, \\qquad \\delta_1 = \\frac{3}{2}\\frac{k_2}{a_1^2}\\frac{3\\cos^2 i_0 - 1}{(1-e_0^2)^{3/2}}",
            Source::new(SourceKind::Paper, "Hoots & Roehrich 1980, Spacetrack Report No. 3, §2; Vallado et al. 2006, AIAA 2006-6753, §3")
                .with_doi("10.2514/6.2006-6753"),
            &["k_e", "n_0", "k_2", "i_0", "e_0"],
            &[("k_e","1/min"),("n_0","rad/min"),("k_2","1"),("i_0","rad"),("e_0","1")],
            &[("a1","Earth radii"),("del1","1"),("ao","Earth radii"),("delo","1")],
            "formulas::orbit",
            "sgp4_initl",
            &["test:sgp4_initl_matches_first_order_constants"],
            "orbit.sgp4.initl.property",
        ),
    ];
    stkcraft_trace::function_result("mathlib::orbit::specs", || stkcraft_trace::json!({"input":{"domain":"orbit"},"output":{"count":specs.len()}}));
    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU: f64 = 398_600.441_8;

    #[test]
    fn elliptic_kepler_near_parabolic_limits() {
        // Analytic limits of the elliptic equation, not orbital observations.
        let e = 1.0 - f64::EPSILON / 2.0;
        assert_eq!(kepler_equation(e, 0.0), Some(0.0));
        assert_eq!(kepler_equation(e, std::f64::consts::TAU), Some(0.0));
        // At E=2^-27, dropping -e E^5/120 and higher terms perturbs the exact
        // inverse by at most E^5/(120*(1-e)), below one ulp for this E.
        let angle = 2.0_f64.powi(-27);
        let m = (1.0 - e) * angle + e * angle.powi(3) / 6.0;
        let recovered = kepler_equation(e, m).unwrap();
        assert!((recovered - angle).abs() <= 16. * f64::EPSILON * angle, "{recovered:e}");
        for mean in [m, -m] {
            let state = elements_to_state(1., e, 0., 0., 0., mean, 1.).unwrap();
            let y = ((1. - e) * (1. + e)).sqrt() * angle.sin().copysign(mean);
            assert!((state[1] - y).abs() <= 32. * f64::EPSILON * y.abs(), "{state:?}");
        }
    }

    #[test]
    fn signed_true_anomaly_and_quadrature() {
        let e = 0.5;
        let expected = std::f64::consts::FRAC_PI_3 - 3.0_f64.sqrt() / 4.;
        for sign in [-1., 1.] {
            let m = true_to_mean(e, sign * PI / 2.).unwrap();
            assert!((m - sign * expected).abs() < 1e-14);
            assert_eq!(true_to_mean(e, sign * PI), Some(sign * PI));
        }
        assert!(true_to_mean(1., 0.).is_none());
        assert!(true_to_mean(e, f64::NAN).is_none());
        assert!(true_to_mean(e, f64::from_bits(1)).is_none());
    }

    #[test]
    fn solver_rejects_exhaustion_and_checks_the_whole_principal_branch() {
        assert!(solve_signed(0.9, 0.1, 0).is_none());
        assert!(solve_signed(0.9, 0.1, 1).is_none());
        assert!(solve_signed(f64::NAN, 0.1, ITERATION_LIMIT).is_none());
        for e in [0., 0.5, 0.8, 0.99, 0.999_999_9, 1. - f64::EPSILON / 2.] {
            for n in 0..=1024 {
                let m = PI * f64::from(n) / 1024.;
                let x = solve_signed(e, m, ITERATION_LIMIT).unwrap();
                assert!((x - e * x.sin() - m).abs() < 2e-14, "{x}, {m}, {e}");
                assert_eq!(solve_signed(e, -m, ITERATION_LIMIT), Some(-x));
                assert!(x >= m && x <= PI);
            }
        }
    }

    #[test]
    fn periapsis_and_apoapsis_agree_with_vis_viva() {
        for e in [0., 0.5, 0.99, 1. - f64::EPSILON / 2.] {
            for sign in [1., -1.] {
                let m = if sign > 0. { 0. } else { PI };
                let r = 1. - sign * e;
                let speed = ((1. + sign * e) / r).sqrt();
                let [x, y, z, vx, vy, vz] = elements_to_state(1., e, 0., 0., 0., m, 1.).unwrap();
                assert!((x - sign * r).abs() <= 8. * f64::EPSILON * r);
                assert!((vy - sign * speed).abs() <= 8. * f64::EPSILON * speed);
                assert_eq!([y, z, vx, vz], [0.; 4]);
            }
        }
        assert!(elements_to_state(0., 0., 0., 0., 0., 0., 1.).is_none());
        assert!(elements_to_state(1., 0., f64::NAN, 0., 0., 0., 1.).is_none());
    }

    #[test]
    fn kepler_equation_is_zero_at_zero_anomaly() {
        assert_eq!(kepler_equation(0.0, 0.0), Some(0.0));
        assert_eq!(kepler_equation(0.5, 0.0), Some(0.0));
        assert!(kepler_equation(1.0, 0.0).is_none());
        assert!(kepler_equation(0.1, f64::NAN).is_none());
    }

    #[test]
    fn circular_orbit_state_matches_analytic_vector() {
        let state = elements_to_state(7_000.0, 0.0, 0.0, 0.0, 0.0, 0.0, MU).expect("circular");
        assert!((state[0] - 7_000.0).abs() < 1e-9);
        assert!(state[1].abs() < 1e-9 && state[2].abs() < 1e-9);
        assert!((state[4] - (MU / 7_000.0).sqrt()).abs() < 1e-9);
    }

    #[test]
    fn j2_rates_have_published_signs() {
        let rates = j2_secular_rates(1.082_626_68e-3, 6_378.137, 7_000.0, 0.001, 0.9, 0.001).expect("rates");
        assert!(rates[0] < 0.0, "RAAN regresses for prograde orbit");
        assert!(rates[1] > 0.0, "argument of perigee advances");
        assert!(rates.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn zonal_equator_retains_the_odd_gradient() {
        // Analytic boundary, not an observed orbit. WGS-72 constants as in Vallado et al., AIAA 2006-6753.
        let (mu, re, j3) = (398_600.8_f64, 6378.135_f64, -2.538_81e-6);
        let gravity = |z| j2j4_acceleration([re, 0., z], [0.; 3], mu, 1.082_616e-3, j3, -1.655_97e-6, re);
        // d/dz of -GM J3 R³ P3(z/r)/r⁴ at z=0, P3'(0)=-3/2. Even terms have zero vertical gradient.
        let expected = 1.5 * mu * j3 / re.powi(2);
        let center = gravity(0.).expect("equator")[2];
        assert!((center - expected).abs() <= expected.abs() * 1e-14, "{center} vs {expected}");
        for h in [re * 1e-13, re * 1e-11] {
            let average = (gravity(h).unwrap()[2] + gravity(-h).unwrap()[2]) / 2.;
            assert!((average - expected).abs() < expected.abs() * 1e-13);
        }
        assert!(gravity(f64::NAN).is_none());
        assert!(j2j4_acceleration([0.; 3], [0.; 3], mu, 0., j3, 0., re).is_none());
    }

    #[test]
    fn j2_acceleration_matches_equatorial_formula() {
        let position = [7_000.0, 0.0, 0.0];
        let acceleration = j2j4_acceleration(position, [0.0; 3], MU, 1.082_626_68e-3, 0.0, 0.0, 6_378.137).expect("acceleration");
        let expected = -MU / 7_000.0_f64.powi(3) * 7_000.0 * (1.0 + 1.5 * 1.082_626_68e-3 * (6_378.137 / 7_000.0_f64).powi(2));
        assert!((acceleration[0] - expected).abs() < 1e-12, "{acceleration:?} vs {expected}");
        assert!(acceleration[1].abs() < 1e-12);
        assert!(acceleration[2].abs() < 1e-12);
    }

    #[test]
    fn sgp4_initl_matches_first_order_constants() {
        let init = sgp4_initl(0.074_366_916_1, 0.05, 5.413_080e-4, 1.0, 0.01).expect("initl");
        let a1 = (0.074_366_916_1 / 0.05_f64).powf(2.0 / 3.0);
        assert!((init.a1 - a1).abs() < 1e-12);
        assert!(init.ao > 0.0 && init.ao.is_finite());
        assert!(sgp4_initl(0.0, 0.05, 5.413_080e-4, 1.0, 0.01).is_none());
    }
}
