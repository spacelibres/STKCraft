//! Validate GeoCalc's OSCLTX-style output before exposing physical quantities.
//! See NAIF oscltx_c, Detailed Output and Restrictions. The component never
//! chooses the reference body, epoch, axes or gravitational parameter.
use super::CartesianState;
use serde::Serialize;
use stkcraft_trace::{function_result, json};

/// GeoCalc 0.2.23 uses this eccentricity threshold in true-anomaly
/// recovery. It is a reporting policy, not an uncertainty estimate.
pub const CIRCULAR_LIMIT: f64 = 1e-10;
pub use super::MAX_INERTIAL_SAMPLES as MAX_SAMPLES;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassicalElements {
    pub conic: &'static str,
    pub semi_major_axis_km: Option<f64>,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub raan_rad: Option<f64>,
    pub argument_of_periapsis_rad: Option<f64>,
    pub true_anomaly_rad: Option<f64>,
    pub mean_anomaly_rad: Option<f64>,
    pub hyperbolic_mean_anomaly: Option<f64>,
    pub barker_parameter: Option<f64>,
    pub periapsis_radius_km: f64,
    pub period_seconds: Option<f64>,
    pub radius_km: f64,
    pub speed_km_s: f64,
    pub equatorial: bool,
    pub near_circular: bool,
}

/// Convert one central-body-relative Cartesian state in fixed inertial axes.
/// km, km/s and km³/s² must use the same coordinate and time conventions.
/// Undefined classical angles and non-applicable conic quantities stay absent.
pub fn resolve(state: &CartesianState, gm: f64) -> Result<ClassicalElements, &'static str> {
    let result = (|| {
        let e = stkcraft_geocalc::elements_from_state(state, gm).map_err(|_| "invalid GM or degenerate inertial state")?;
        // Finite inputs can overflow intermediate products. Never serialize
        // an invalid number as an apparently intentional missing field.
        if ![
            e.range,
            e.speed,
            e.perifocal_distance,
            e.eccentricity,
            e.inclination,
            e.ascending_node,
            e.argument_of_periapsis,
            e.true_anomaly,
            e.mean_anomaly,
            e.semi_major_axis,
            e.period,
        ]
        .into_iter()
        .all(f64::is_finite)
            || e.range <= 0.
            || e.speed <= 0.
            || e.perifocal_distance <= 0.
            || e.eccentricity < 0.
            || !(0.0..=std::f64::consts::PI).contains(&e.inclination)
        {
            return Err("invalid conic result");
        }
        let elliptic = e.eccentricity < 1.;
        let hyperbolic = e.eccentricity > 1.;
        let parabolic = e.eccentricity == 1.;
        if (elliptic && (e.semi_major_axis <= 0. || e.period <= 0.)) || (hyperbolic && e.semi_major_axis >= 0.) {
            return Err("unresolved conic size or period");
        }
        let near_circular = e.eccentricity <= CIRCULAR_LIMIT;
        // The dependency canonicalizes both equatorial directions to exactly
        // 0 or π. Its +X fallback does not identify a physical ascending node.
        let equatorial = e.inclination == 0. || e.inclination == std::f64::consts::PI;
        Ok(ClassicalElements {
            conic: if elliptic {
                "elliptic"
            } else if hyperbolic {
                "hyperbolic"
            } else {
                "parabolic"
            },
            semi_major_axis_km: (!parabolic).then_some(e.semi_major_axis),
            eccentricity: e.eccentricity,
            inclination_rad: e.inclination,
            raan_rad: (!equatorial).then_some(e.ascending_node),
            argument_of_periapsis_rad: (!near_circular && !equatorial).then_some(e.argument_of_periapsis),
            true_anomaly_rad: (!near_circular).then_some(e.true_anomaly),
            mean_anomaly_rad: (elliptic && !near_circular).then_some(e.mean_anomaly),
            hyperbolic_mean_anomaly: hyperbolic.then_some(e.mean_anomaly),
            barker_parameter: parabolic.then_some(e.mean_anomaly),
            periapsis_radius_km: e.perifocal_distance,
            period_seconds: elliptic.then_some(e.period),
            radius_km: e.range,
            speed_km_s: e.speed,
            near_circular,
            equatorial,
        })
    })();
    function_result("modules::geometry::osculating::resolve", || {
        json!({
            "input":{"position_km":state.position,"velocity_km_s":state.velocity,"gm_km3_s2":gm,
                     "axes":"inertial","origin":"centralBody","provider":"GeoCalc"},
            "output":result.as_ref().ok(),"error":result.as_ref().err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_apses_and_open_conics_keep_singular_quantities_absent() {
        // Synthetic inertial states in km and km/s. At r = 1 and μ = 1
        // a tangential speed of 1 is circular. Speed 2 gives e = 3.
        let state = |y: f64, z: f64| CartesianState { position: [1., 0., 0.], velocity: [0., y, z] };
        for v in [-1., 1.] {
            let c = resolve(&state(v, 0.), 1.).unwrap();
            assert!(c.near_circular && c.equatorial);
            assert!(c.raan_rad.is_none() && c.argument_of_periapsis_rad.is_none());
            assert!(c.true_anomaly_rad.is_none() && c.mean_anomaly_rad.is_none());
            assert_eq!(c.semi_major_axis_km, Some(1.));
            assert!((c.period_seconds.unwrap() - std::f64::consts::TAU).abs() < 1e-13);
            assert_eq!(c.inclination_rad, if v > 0. { 0. } else { std::f64::consts::PI });
        }
        let p = resolve(&state(1., 1.), 1.).unwrap();
        assert_eq!(p.conic, "parabolic");
        assert!(p.semi_major_axis_km.is_none() && p.period_seconds.is_none());
        assert_eq!(p.barker_parameter, Some(0.));
        let h = resolve(&state(0., 2.), 1.).unwrap();
        assert_eq!(h.conic, "hyperbolic");
        assert_eq!(h.semi_major_axis_km, Some(-0.5));
        assert_eq!((h.eccentricity, h.periapsis_radius_km), (3., 1.));
        assert!(h.period_seconds.is_none() && h.mean_anomaly_rad.is_none());
        assert_eq!(h.hyperbolic_mean_anomaly, Some(0.));
    }

    #[test]
    fn hostile_and_radial_states_fail_closed() {
        let mut s = CartesianState { position: [1., 0., 0.], velocity: [1., 0., 0.] };
        assert!(resolve(&s, 1.).is_err());
        s.velocity = [0., 1., 0.];
        // The least positive subnormal has a reciprocal outside binary64.
        for gm in [0., -1., f64::NAN, f64::INFINITY, f64::from_bits(1)] {
            assert!(resolve(&s, gm).is_err());
        }
        for v in [0., f64::NAN, f64::INFINITY, f64::MAX] {
            s.velocity = [0., v, 0.];
            assert!(resolve(&s, 1.).is_err());
        }
    }

    #[test]
    fn inclined_quadrature_recovers_an_independent_ellipse() {
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_3};
        // Constructed in the YZ plane, ascending node and periapsis on +Y.
        // For a=8, e=1/2, p=6 and μ=24, ν=π/2 gives E=π/3.
        let s = CartesianState { position: [0., 0., 6.], velocity: [0., -2., 1.] };
        let e = resolve(&s, 24.).unwrap();
        for (value, reference) in [
            (e.inclination_rad, FRAC_PI_2),
            (e.raan_rad.unwrap(), FRAC_PI_2),
            (e.argument_of_periapsis_rad.unwrap(), 0.),
            (e.true_anomaly_rad.unwrap(), FRAC_PI_2),
            (e.mean_anomaly_rad.unwrap(), FRAC_PI_3 - 3.0_f64.sqrt() / 4.),
            (e.semi_major_axis_km.unwrap(), 8.),
            (e.periapsis_radius_km, 4.),
            (e.eccentricity, 0.5),
        ] {
            let delta = (value - reference).abs();
            if reference == 0. {
                assert!(delta.min((delta - std::f64::consts::TAU).abs()) < 1e-13);
            } else {
                assert!(delta < 1e-13, "{value} vs {reference}");
            }
        }
    }
}
