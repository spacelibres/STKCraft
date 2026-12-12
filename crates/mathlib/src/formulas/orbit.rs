//! Orbit propagation: two-body, J2 long-period terms, force models and SGP4.

use crate::registry::{Domain, FormulaSpec, LeanRef, Source, SourceKind};

use super::public_spec;

/// Solve Kepler's equation M = E - e sin E for the eccentric anomaly (0 <= e < 1).
pub fn kepler_equation(eccentricity: f64, mean_anomaly_rad: f64) -> Option<f64> {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::kepler_equation",
        || stkcraft_trace::json!({"eccentricity": stkcraft_trace::number(eccentricity), "mean_anomaly_rad": stkcraft_trace::number(mean_anomaly_rad)}),
        || {
            if !eccentricity.is_finite() || !mean_anomaly_rad.is_finite() || !(0.0..1.0).contains(&eccentricity) {
                return None;
            }
            let mean = mean_anomaly_rad.rem_euclid(std::f64::consts::TAU);
            let mut eccentric = if eccentricity < 0.8 { mean } else { std::f64::consts::PI };
            for _ in 0..50 {
                let residual = eccentric - eccentricity * eccentric.sin() - mean;
                let derivative = 1.0 - eccentricity * eccentric.cos();
                if !derivative.is_finite() || derivative.abs() < 1.0e-15 {
                    return None;
                }
                let delta = residual / derivative;
                eccentric -= delta;
                if delta.abs() < 1.0e-14 {
                    return if eccentric.is_finite() { Some(eccentric) } else { None };
                }
            }
            if eccentric.is_finite() { Some(eccentric) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value.map(stkcraft_trace::number)}),
    )
}

fn rotate_z(vector: [f64; 3], angle: f64) -> [f64; 3] {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::rotate_z",
        || stkcraft_trace::json!({"vector": vector, "angle": stkcraft_trace::number(angle)}),
        || {
            let (sin, cos) = angle.sin_cos();
            [cos * vector[0] - sin * vector[1], sin * vector[0] + cos * vector[1], vector[2]]
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

fn rotate_x(vector: [f64; 3], angle: f64) -> [f64; 3] {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::rotate_x",
        || stkcraft_trace::json!({"vector": vector, "angle": stkcraft_trace::number(angle)}),
        || {
            let (sin, cos) = angle.sin_cos();
            [vector[0], cos * vector[1] - sin * vector[2], sin * vector[1] + cos * vector[2]]
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Convert classical elements (a, e, i, RAAN, argument of perigee, mean anomaly) to an inertial state.
pub fn elements_to_state(
    a_km: f64,
    eccentricity: f64,
    inclination_rad: f64,
    raan_rad: f64,
    arg_perigee_rad: f64,
    mean_anomaly_rad: f64,
    mu_km3_s2: f64,
) -> Option<[f64; 6]> {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::elements_to_state",
        || stkcraft_trace::json!({"a_km": stkcraft_trace::number(a_km), "eccentricity": stkcraft_trace::number(eccentricity), "inclination_rad": stkcraft_trace::number(inclination_rad), "raan_rad": stkcraft_trace::number(raan_rad), "arg_perigee_rad": stkcraft_trace::number(arg_perigee_rad), "mean_anomaly_rad": stkcraft_trace::number(mean_anomaly_rad), "mu_km3_s2": stkcraft_trace::number(mu_km3_s2)}),
        || {
            if !a_km.is_finite()
                || !eccentricity.is_finite()
                || !inclination_rad.is_finite()
                || !raan_rad.is_finite()
                || !arg_perigee_rad.is_finite()
                || !mean_anomaly_rad.is_finite()
                || !mu_km3_s2.is_finite()
                || a_km <= 0.0
                || mu_km3_s2 <= 0.0
                || !(0.0..1.0).contains(&eccentricity)
            {
                return None;
            }
            let eccentric = kepler_equation(eccentricity, mean_anomaly_rad)?;
            let cos_e = eccentric.cos();
            let sin_e = eccentric.sin();
            let radius = a_km * (1.0 - eccentricity * cos_e);
            let factor = (mu_km3_s2 * a_km).sqrt() / radius;
            let perifocal_r = [a_km * (cos_e - eccentricity), a_km * (1.0 - eccentricity * eccentricity).sqrt() * sin_e, 0.0];
            let perifocal_v = [-factor * sin_e, factor * (1.0 - eccentricity * eccentricity).sqrt() * cos_e, 0.0];
            let position = rotate_z(rotate_x(rotate_z(perifocal_r, arg_perigee_rad), inclination_rad), raan_rad);
            let velocity = rotate_z(rotate_x(rotate_z(perifocal_v, arg_perigee_rad), inclination_rad), raan_rad);
            let state = [position[0], position[1], position[2], velocity[0], velocity[1], velocity[2]];
            if state.iter().all(|value| value.is_finite()) { Some(state) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// J2 secular rates (RAAN, argument of perigee, mean anomaly) in radians per second.
pub fn j2_secular_rates(j2: f64, re_km: f64, p_km: f64, n_rad_s: f64, inclination_rad: f64, eccentricity: f64) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::j2_secular_rates",
        || stkcraft_trace::json!({"j2": stkcraft_trace::number(j2), "re_km": stkcraft_trace::number(re_km), "p_km": stkcraft_trace::number(p_km), "n_rad_s": stkcraft_trace::number(n_rad_s), "inclination_rad": stkcraft_trace::number(inclination_rad), "eccentricity": stkcraft_trace::number(eccentricity)}),
        || {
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
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

fn legendre(n: usize, u: f64) -> (f64, f64) {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::legendre",
        || stkcraft_trace::json!({"n": n, "u": stkcraft_trace::number(u)}),
        || match n {
            2 => ((3.0 * u * u - 1.0) / 2.0, 3.0 * u),
            3 => ((5.0 * u * u * u - 3.0 * u) / 2.0, (15.0 * u * u - 3.0) / 2.0),
            _ => {
                let u2 = u * u;
                ((35.0 * u2 * u2 - 30.0 * u2 + 3.0) / 8.0, (35.0 * u2 * u - 15.0 * u) / 2.0)
            }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// J2-J4 zonal gravity acceleration at a position, using the standard Legendre expansion.
pub fn j2j4_acceleration(position: [f64; 3], velocity: [f64; 3], mu: f64, j2: f64, j3: f64, j4: f64, re_km: f64) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::orbit::j2j4_acceleration",
        || stkcraft_trace::json!({"position": position, "velocity": velocity, "mu": stkcraft_trace::number(mu), "j2": stkcraft_trace::number(j2), "j3": stkcraft_trace::number(j3), "j4": stkcraft_trace::number(j4), "re_km": stkcraft_trace::number(re_km)}),
        || {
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
                let cross = if u.abs() > 1.0e-12 {
                    (1.0 - u * u) / u * dpn
                } else {
                    match n {
                        2 => 3.0,
                        3 => -1.5,
                        _ => 0.0,
                    }
                };
                sum_z += coefficient * pn_power * ((n as f64 + 1.0) * pn - cross);
            }
            let factor = -mu / (r * r * r);
            let acceleration = [factor * position[0] * (1.0 - sum_x), factor * position[1] * (1.0 - sum_x), factor * position[2] * (1.0 - sum_z)];
            if acceleration.iter().all(|value| value.is_finite()) { Some(acceleration) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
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
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::orbit::sgp4_initl",
        || stkcraft_trace::json!({"k_e":stkcraft_trace::number(k_e),"n_0":stkcraft_trace::number(n_0),"k_2":stkcraft_trace::number(k_2),"i_0":stkcraft_trace::number(i_0),"e_0":stkcraft_trace::number(e_0)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Some(v) => stkcraft_trace::json!({"status":"ok","a1":v.a1,"del1":v.del1,"ao":v.ao,"delo":v.delo}),
            None => stkcraft_trace::json!({"status":"unavailable"}),
        }
    });
    __result
}

/// Orbit entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::orbit::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            public_spec(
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
            public_spec(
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
            public_spec(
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
            public_spec(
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

    const MU: f64 = 398_600.441_8;

    #[test]
    fn kepler_equation_is_zero_at_zero_anomaly() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::orbit::kepler_equation_is_zero_at_zero_anomaly", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(kepler_equation(0.0, 0.0), Some(0.0));
            assert_eq!(kepler_equation(0.5, 0.0), Some(0.0));
            assert!(kepler_equation(1.0, 0.0).is_none());
            assert!(kepler_equation(0.1, f64::NAN).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn circular_orbit_state_matches_analytic_vector() {
        let __trace =
            stkcraft_trace::begin(
                "crates::mathlib::src::formulas::orbit::circular_orbit_state_matches_analytic_vector",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let state = elements_to_state(7_000.0, 0.0, 0.0, 0.0, 0.0, 0.0, MU).expect("circular");
            assert!((state[0] - 7_000.0).abs() < 1e-9);
            assert!(state[1].abs() < 1e-9 && state[2].abs() < 1e-9);
            assert!((state[4] - (MU / 7_000.0).sqrt()).abs() < 1e-9);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j2_rates_have_published_signs() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::orbit::j2_rates_have_published_signs", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let rates = j2_secular_rates(1.082_626_68e-3, 6_378.137, 7_000.0, 0.001, 0.9, 0.001).expect("rates");
            assert!(rates[0] < 0.0, "RAAN regresses for prograde orbit");
            assert!(rates[1] > 0.0, "argument of perigee advances");
            assert!(rates.iter().all(|value| value.is_finite()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j2_acceleration_matches_equatorial_formula() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::orbit::j2_acceleration_matches_equatorial_formula", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let position = [7_000.0, 0.0, 0.0];
            let acceleration = j2j4_acceleration(position, [0.0; 3], MU, 1.082_626_68e-3, 0.0, 0.0, 6_378.137).expect("acceleration");
            let expected = -MU / 7_000.0_f64.powi(3) * 7_000.0 * (1.0 + 1.5 * 1.082_626_68e-3 * (6_378.137 / 7_000.0_f64).powi(2));
            assert!((acceleration[0] - expected).abs() < 1e-12, "{acceleration:?} vs {expected}");
            assert!(acceleration[1].abs() < 1e-12);
            assert!(acceleration[2].abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_initl_matches_first_order_constants() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::orbit::sgp4_initl_matches_first_order_constants", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let init = sgp4_initl(0.074_366_916_1, 0.05, 5.413_080e-4, 1.0, 0.01).expect("initl");
            let a1 = (0.074_366_916_1 / 0.05_f64).powf(2.0 / 3.0);
            assert!((init.a1 - a1).abs() < 1e-12);
            assert!(init.ao > 0.0 && init.ao.is_finite());
            assert!(sgp4_initl(0.0, 0.05, 5.413_080e-4, 1.0, 0.01).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
