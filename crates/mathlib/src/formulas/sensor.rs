//! Sensor field-of-view geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;
pub use stkcraft_modules::{CONE_FORMULA, cone_contract};

/// Simple conic field-of-view test. Both vectors are normalized before the angle comparison.
pub fn conic_fov(boresight: [f64; 3], target: [f64; 3], half_angle_rad: f64) -> Option<bool> {
    let mut angle = None;
    let result = (|| {
        if !(0.0..=std::f64::consts::PI).contains(&half_angle_rad) {
            return None;
        }
        // This is an inclusive aperture decision. At ten degrees the
        // measured half-chord angle can round one ULP above the edge.
        // Keep the axial/transverse predicate with no widened tolerance.
        let [x, y, z] = stkcraft_modules::geometry::unit_direction(boresight)?;
        let [u, v, w] = stkcraft_modules::geometry::unit_direction(target)?;
        let transverse = (y * w - z * v).hypot(z * u - x * w).hypot(x * v - y * u);
        let theta = transverse.atan2(x * u + y * v + z * w);
        angle = Some(theta);
        Some(theta <= half_angle_rad)
    })();
    stkcraft_trace::function_result("mathlib::sensor::conic_fov", || {
        stkcraft_trace::json!({"input":{"frame":"common_cartesian","source":stkcraft_modules::releases::GEOMETRY_REVISION,"axis":boresight,"direction":target,"half_angle_rad":half_angle_rad},
            "output":{"angle_rad":angle,"inside":result},"error":result.is_none().then_some("invalid_cone")})
    });
    result
}

/// Rectangular aperture in local sensor coordinates (width, height, forward).
/// Inputs are simultaneous projections of one nonzero relative position in km.
/// Forward half-angles below 90° are equivalent to the four side-plane tests.
/// Wider legacy limits retain their independent projected-angle meaning.
pub fn rectangular_fov([w, h, f]: [f64; 3], half_width_rad: f64, half_height_rad: f64) -> Option<bool> {
    let valid = [w, h, f].into_iter().all(f64::is_finite)
        && (w != 0. || h != 0. || f != 0.)
        && [half_width_rad, half_height_rad].into_iter().all(|v| (0.0..=std::f64::consts::PI).contains(&v));
    let result = valid.then(|| {
        // On an axis in the transverse plane, the other zero projection
        // satisfies both of its side planes independently of signed zero.
        let forward = if f == 0. { 0. } else { f };
        w.abs().atan2(forward) <= half_width_rad && h.abs().atan2(forward) <= half_height_rad
    });
    stkcraft_trace::function_result("mathlib::sensor::rectangular_fov", || {
        stkcraft_trace::json!({
            "input":{"frame":"sensor","width_height_forward_km":[w,h,f],"half_angles_rad":[half_width_rad,half_height_rad]},
            "output":{"inside":result},"error":result.is_none().then_some("invalid_sensor_geometry")
        })
    });
    result
}

/// Geocentric nadir with a velocity constraint. Position and coordinate
/// velocity must refer to one geocentric frame and instant. Returns X,Y,Z.
pub fn nadir_axes(position_km: [f64; 3], velocity_km_s: [f64; 3]) -> Option<[[f64; 3]; 3]> {
    let result = (|| {
        let unit = |[a, b, c]: [f64; 3], floor: f64| {
            let n = a.hypot(b).hypot(c);
            if n.is_normal() && n > floor { Some([a / n, b / n, c / n]) } else { None }
        };
        let cross = |[a, b, c]: [f64; 3], [d, e, f]: [f64; 3]| [b * f - c * e, c * d - a * f, a * e - b * d];
        let z = unit(position_km.map(|q| -q), 0.)?;
        let v = unit(velocity_km_s, 0.)?;
        // Near radial motion the cross product is roundoff, not an azimuth.
        let y = unit(cross(z, v), 64. * f64::EPSILON)?;
        let x = unit(cross(y, z), 0.)?;
        // Restore orthogonality after cancellation in the first cross product.
        let y = unit(cross(z, x), 0.)?;
        Some([x, y, z])
    })();
    stkcraft_trace::function_result("mathlib::sensor::nadir_axes", || {
        stkcraft_trace::json!({
            "input":{"frame":"common_geocentric","position_km":position_km,"velocity_km_s":velocity_km_s},
            "output":{"xyz_unit":result},"error":result.is_none().then_some("undefined_nadir_or_heading")
        })
    });
    result
}

/// Sensor entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let entries = vec![
        public_spec(
            "sensor.pointing.nadir",
            "Geocentric nadir with transverse velocity constraint",
            Domain::Sensor,
            "z=-\\hat r,\\quad y=\\widehat{z\\times\\hat v},\\quad x=y\\times z",
            Source::new(
                SourceKind::Derived,
                "STK Help, Vehicle Attitude Profiles, Nadir alignment with ECI or ECF velocity. Independent orthonormal basis construction.",
            )
            .with_url("https://help.agi.com/stk/Content/stk/referenceframesvehicle.htm"),
            &["r", "v"],
            &[("position", "km"), ("velocity", "km/s")],
            &[("height", "unit vector"), ("width", "unit vector"), ("boresight", "unit vector")],
            "formulas::sensor",
            "nadir_axes",
            &["crate:stkcraft-frames", "command:sensor.pointing", "command:access.compute"],
            "sensor.pointing.nadir.axes",
        )
        .with_assumptions([
            "Geocentric position and its time derivative in one frame at the same instant. Finite normal magnitudes.",
            "Sine of the angle between radius and velocity exceeds 64 binary64 machine epsilons.",
        ]),
        public_spec(
            "sensor.fov.rectangular",
            "Rectangular field of view in the local pointing basis",
            Domain::Sensor,
            "\\operatorname{atan2}(|w|,f)\\le\\alpha\\;\\land\\;\\operatorname{atan2}(|h|,f)\\le\\beta",
            Source::new(SourceKind::Derived, "STK Help, Sensor Definition, Rectangular. Independent projection onto the two aperture planes.")
                .with_url("https://help.agi.com/stk/Content/stk/sn-01.htm"),
            &["w", "h", "f", "alpha", "beta"],
            &[("width", "km"), ("height", "km"), ("forward", "km"), ("half_width", "rad"), ("half_height", "rad")],
            &[("inside", "bool")],
            "formulas::sensor",
            "rectangular_fov",
            &["crate:stkcraft-access", "command:access.compute"],
            "sensor.fov.rectangular.boundary",
        )
        .with_assumptions([
            "Finite nonzero ray in orthonormal width, height and boresight axes. Both edges included.",
            "Half-angles in [0,pi]. Values at or above pi/2 use projected-angle limits, outside the finite rectangular projection.",
        ]),
        public_spec(
            CONE_FORMULA,
            "Simple conic field-of-view test",
            Domain::Sensor,
            "\\operatorname{atan2}(\\|\\hat b\\times\\hat u\\|,\\hat b\\cdot\\hat u)\\le\\theta_{1/2}",
            Source::new(
                SourceKind::Derived,
                "Cone half-angle definition with unit directions. JPL NAIF, VSEP, Particulars, https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/vsep_c.html",
            ),
            &["b", "u", "theta"],
            &[("boresight", "unit vector"), ("target", "unit vector"), ("half_angle", "rad")],
            &[("inside", "bool")],
            "formulas::sensor",
            "conic_fov",
            &["crate:stkcraft-access", "command:access.compute", "command:timeline.compute", "command:report.preview"],
            "sensor.fov.conic.unit",
        ).with_assumptions([
            "Nonzero finite vectors in a common orthonormal frame. Independent positive scales. Zero directions are rejected.",
            "GeoCalc unit directions, atan2 of transverse and axial components, inclusive half-angle in [0,pi]. No tolerance or half-chord rounding at the threshold.",
        ]),
    ];
    stkcraft_trace::function_result(
        "mathlib::sensor::specs",
        || stkcraft_trace::json!({"input":{"domain":"sensor"},"output":{"count":entries.len()}}),
    );
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nadir_right_handed_projection_and_degeneracy() {
        let radius = [1., 0., 0.];
        // Algebraic basis identities, independent of any vehicle or epoch.
        assert_eq!(nadir_axes(radius, [1., 1., 0.]), Some([[0., 1., 0.], [0., 0., -1.], [-1., 0., 0.]]));
        let [x, y, z] = nadir_axes([1., 2., 3.], [1., 2. + 1e-10, 3.]).unwrap();
        for (a, b) in [(x, y), (x, z), (y, z)] {
            assert!(a.into_iter().zip(b).map(|(q, r)| q * r).sum::<f64>().abs() < 1e-14);
        }
        for invalid in [[0.; 3], radius, [1., f64::EPSILON, 0.], [f64::NAN; 3], [f64::INFINITY; 3]] {
            assert!(nadir_axes(radius, invalid).is_none());
            assert!(nadir_axes(invalid, radius).is_none());
        }
    }

    #[test]
    fn rectangle_inclusive_corners_and_invalid_projections() {
        use std::f64::consts::{FRAC_PI_2 as B, FRAC_PI_4 as A, PI};
        for w in [-1., 1.] {
            for h in [-1., 1.] {
                assert_eq!(rectangular_fov([w, h, 1.], A, A), Some(true));
                assert_eq!(rectangular_fov([w, h, 1.], A, A - 1e-10), Some(false));
                assert_eq!(rectangular_fov([w, h, 1.], A - 1e-10, A), Some(false));
            }
        }
        assert_eq!(rectangular_fov([1., 0., -0.], B, 0.), Some(true));
        assert_eq!(rectangular_fov([0., 0., -1.], A, B), Some(false));
        assert_eq!(rectangular_fov([0., 0., -1.], PI, PI), Some(true));
        assert_eq!(rectangular_fov([0.; 3], A, A), None);
        assert_eq!(rectangular_fov([1.; 3], -A, A), None);
        assert_eq!(rectangular_fov([f64::NAN, 0., 1.], A, A), None);
    }

    #[test]
    fn extreme_conic_rays_retain_the_inclusive_edge() {
        let x = [1., 0., 0.];
        // Adjacent binary64 slopes straddle the existing ten degree
        // access control. Do not replace the test by a widened cone.
        let ten = 10.0_f64.to_radians();
        let tangent = ten.tan();
        for (slope, inside) in [(tangent.next_down(), true), (tangent, true), (tangent.next_up(), false)] {
            assert_eq!(conic_fov(x, [1., slope, 0.], ten), Some(inside));
        }
        let edge = std::f64::consts::FRAC_PI_4;
        let min = f64::from_bits(1);
        for s in [min, 1., f64::MAX] {
            assert_eq!(conic_fov(x, [s, s, 0.], edge), Some(true));
            assert_eq!(conic_fov(x, [s, s, 0.], edge.next_down()), Some(false));
        }
        assert_eq!(conic_fov(x, [1., min, 0.], 0.), Some(false));
        assert_eq!(conic_fov(x, [1., min, 0.], min), Some(true));
        assert_eq!(conic_fov(x, [0., 0., 0.], edge), None);
        assert_eq!(conic_fov([f64::NAN, 0., 0.], x, edge), None);
        assert_eq!(conic_fov(x, x, f64::INFINITY), None);
    }

    #[test]
    fn cone_boundary_and_invalid_vectors() {
        // cos(theta) rounds to one even though the transverse component is nonzero.
        for theta in [1e-13_f64, 1e-9] {
            let line = [theta.sin(), 0., theta.cos()];
            assert_eq!(conic_fov([0., 0., 1.], line, 0.), Some(false));
            assert_eq!(conic_fov([0., 0., 1.], line, theta * 0.5), Some(false));
            assert_eq!(conic_fov([0., 0., 1.], line, theta * 2.), Some(true));
        }
        assert_eq!(conic_fov([1., 0., 0.], [-1., 0., 0.], std::f64::consts::PI), Some(true));
        assert_eq!(conic_fov([0.0, 0.0, 1.0], [0.0, 0.0, 2.0], 0.1), Some(true));
        assert_eq!(conic_fov([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 1.0), Some(false));
        let angle = std::f64::consts::FRAC_PI_4;
        assert_eq!(conic_fov([0.0, 0.0, 1.0], [angle.sin(), 0.0, angle.cos()], angle), Some(true));
        assert!(conic_fov([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.1).is_none());
    }
}
