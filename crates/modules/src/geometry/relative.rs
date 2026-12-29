//! Simultaneous target-minus-observer state. NAIF XFMSTA, DLATDR.
//! The date labels the input row. No light time or resampling is applied.
use super::CartesianState;
use serde::Serialize;
use stkcraft_geocalc::{Aberration, StateRepresentation, state_columns};
use stkcraft_trace::{function_result, json};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelativeState {
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
    pub range_km: f64,
    pub relative_speed_km_s: f64,
    pub right_ascension_rad: Option<f64>,
    pub declination_rad: f64,
    pub right_ascension_rate_rad_s: Option<f64>,
    pub declination_rate_rad_s: Option<f64>,
    pub polar: bool,
}

/// Both states share one inertial basis, origin, epoch and velocity time scale.
/// Range rate is computed by the host's registered access.range.rate projection.
pub fn resolve(from: CartesianState, to: CartesianState, date_tdb_s: f64) -> Result<RelativeState, &'static str> {
    let result = (|| {
        let difference = |[a, b, c]: [f64; 3], [x, y, z]: [f64; 3]| [x - a, y - b, z - c];
        let position = difference(from.position, to.position);
        let velocity = difference(from.velocity, to.velocity);
        if !date_tdb_s.is_finite() || !position.into_iter().chain(velocity).all(f64::is_finite) || position == [0.; 3] {
            return Err("distinct finite positions and finite relative velocity required");
        }
        let [x, y, z] = position;
        let polar = x == 0. && y == 0.;
        // The polar RA chart has no unique azimuth or angular derivatives.
        // Request Cartesian norms there, including for transverse motion.
        let rep = if polar { StateRepresentation::Rectangular } else { StateRepresentation::RightAscensionDeclination };
        let cols = state_columns(date_tdb_s, CartesianState { position, velocity }, rep, 0., Aberration::None, None, 399)
            .map_err(|_| "unresolved relative geometry")?;
        let [ra, dec, _] = cols.coordinates;
        let [dra, ddec, _] = cols.rates;
        if !(cols.distance.is_finite() && cols.distance > 0. && cols.speed.is_finite())
            || (!polar && (!ra.is_finite() || !dec.is_finite() || !dra.is_finite() || !ddec.is_finite() || dec.abs() >= std::f64::consts::FRAC_PI_2))
        {
            return Err("unresolved relative norms or angular rates");
        }
        Ok(RelativeState {
            position_km: position,
            velocity_km_s: velocity,
            range_km: cols.distance,
            relative_speed_km_s: cols.speed,
            right_ascension_rad: (!polar).then_some(if ra == std::f64::consts::TAU { 0. } else { ra }),
            declination_rad: if polar { std::f64::consts::FRAC_PI_2.copysign(z) } else { dec },
            right_ascension_rate_rad_s: (!polar).then_some(dra),
            declination_rate_rad_s: (!polar).then_some(ddec),
            polar,
        })
    })();
    function_result("modules::geometry::relative::resolve", || {
        json!({
            "input":{"source":"GeoCalc","axes":"common_inertial","date_tdb_s":date_tdb_s,
                     "from_km":from.position,"from_km_s":from.velocity,"to_km":to.position,"to_km_s":to.velocity},
            "output":result.as_ref().ok(),"error":result.as_ref().err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const ZERO: CartesianState = CartesianState { position: [0.; 3], velocity: [0.; 3] };

    #[test]
    fn analytic_angular_rates_and_poles() {
        let to = CartesianState { position: [3., 4., 12.], velocity: [-4., 3., 1.] };
        let s = resolve(ZERO, to, 0.).unwrap();
        assert!((s.range_km - 13.).abs() < 4e-15);
        assert!((s.right_ascension_rate_rad_s.unwrap() - 1.).abs() < 2e-15);
        assert!((s.declination_rate_rad_s.unwrap() - 5. / 169.).abs() < 2e-15);
        assert!((s.right_ascension_rad.unwrap() - 4_f64.atan2(3.)).abs() < 2e-15);
        assert!((s.declination_rad - 12_f64.atan2(5.)).abs() < 2e-15);
        for z in [-8_f64, 8.] {
            for vx in [0., 1.] {
                let p = resolve(ZERO, CartesianState { position: [0., 0., z], velocity: [vx, 0., 2.] }, 0.).unwrap();
                assert_eq!(p.range_km, 8.);
                assert_eq!(p.declination_rad, std::f64::consts::FRAC_PI_2.copysign(z));
                assert!(p.polar && p.right_ascension_rad.is_none() && p.right_ascension_rate_rad_s.is_none() && p.declination_rate_rad_s.is_none());
            }
        }
    }

    #[test]
    fn reject_collocation_overflow_and_unresolved_angles() {
        assert!(resolve(ZERO, ZERO, 0.).is_err());
        for x in [f64::INFINITY, f64::NAN, f64::MAX, f64::from_bits(1)] {
            let from = CartesianState { position: [-x, 0., 0.], ..ZERO };
            let to = CartesianState { position: [x, 0., 1.], ..ZERO };
            assert!(resolve(from, to, 0.).is_err());
        }
        let to = CartesianState { position: [1., 0., 0.], ..ZERO };
        assert!(resolve(ZERO, to, f64::NAN).is_err());
        assert!(resolve(ZERO, CartesianState { velocity: [f64::INFINITY, 0., 0.], ..to }, 0.).is_err());
    }
}
