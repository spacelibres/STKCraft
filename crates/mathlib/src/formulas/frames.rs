//! Reference frames, precession/nutation and ellipsoid geometry.

use crate::registry::{Domain, FormulaSpec, LeanRef, Source, SourceKind};

use super::public_spec;

/// Row-major 3x3 matrix.
pub type Matrix3 = [[f64; 3]; 3];
/// Scalar-last quaternion [x, y, z, w].
pub type Quaternion = [f64; 4];

/// WGS84 semi-major axis in km.
pub const WGS84_A_KM: f64 = 6_378.137;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

fn rotation3(angle: f64) -> Matrix3 {
    stkcraft_trace::function(
        "mathlib::formulas::frames::rotation3",
        || stkcraft_trace::json!({"angle": stkcraft_trace::number(angle)}),
        || {
            let (sin, cos) = angle.sin_cos();
            [[cos, -sin, 0.0], [sin, cos, 0.0], [0.0, 0.0, 1.0]]
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

fn rotation2(angle: f64) -> Matrix3 {
    stkcraft_trace::function(
        "mathlib::formulas::frames::rotation2",
        || stkcraft_trace::json!({"angle": stkcraft_trace::number(angle)}),
        || {
            let (sin, cos) = angle.sin_cos();
            [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]]
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

fn multiply(left: &Matrix3, right: &Matrix3) -> Matrix3 {
    stkcraft_trace::function(
        "mathlib::formulas::frames::multiply",
        || stkcraft_trace::json!({"left": left, "right": right}),
        || {
            let mut result = [[0.0_f64; 3]; 3];
            for row in 0..3 {
                for column in 0..3 {
                    let mut sum = 0.0;
                    for index in 0..3 {
                        if let (Some(left_value), Some(right_value)) =
                            (left.get(row).and_then(|line| line.get(index)), right.get(index).and_then(|line| line.get(column)))
                        {
                            sum += left_value * right_value;
                        }
                    }
                    if let Some(line) = result.get_mut(row)
                        && let Some(value) = line.get_mut(column)
                    {
                        *value = sum;
                    }
                }
            }
            result
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

fn transform(matrix: &Matrix3, vector: [f64; 3]) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::transform",
        || stkcraft_trace::json!({"matrix": matrix, "vector": vector}),
        || {
            let mut out = [0.0_f64; 3];
            for row in 0..3 {
                let mut sum = 0.0;
                for column in 0..3 {
                    sum += matrix.get(row)?.get(column)? * vector.get(column)?;
                }
                *out.get_mut(row)? = sum;
            }
            if out.iter().all(|value| value.is_finite()) { Some(out) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// IAU 2006 (P03) precession angles in radians for TT seconds since J2000.
///
/// Returns (zeta_A, z_A, theta_A), computed from the published P03 polynomials.
pub fn precession_angles_iau2006(tt_seconds_since_j2000: f64) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::precession_angles_iau2006",
        || stkcraft_trace::json!({"tt_seconds_since_j2000": stkcraft_trace::number(tt_seconds_since_j2000)}),
        || {
            if !tt_seconds_since_j2000.is_finite() || tt_seconds_since_j2000.abs() > 1.0e14 {
                return None;
            }
            let t = tt_seconds_since_j2000 / 3_155_760_000_000.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let t4 = t3 * t;
            let t5 = t4 * t;
            let arcsec_to_rad = std::f64::consts::PI / (180.0 * 3_600.0);
            let zeta = -2.650_545 + 2_306.083_227 * t + 0.298_849_9 * t2 + 0.018_018_28 * t3 - 0.000_005_971 * t4 - 0.000_000_317_3 * t5;
            let z = 2.650_545 + 2_306.077_181 * t + 1.092_734_8 * t2 + 0.018_268_37 * t3 - 0.000_028_596 * t4 - 0.000_000_290_4 * t5;
            let theta = 2_004.191_903 * t - 0.429_493_4 * t2 - 0.041_822_64 * t3 - 0.000_007_089 * t4 - 0.000_000_127_4 * t5;
            Some([zeta * arcsec_to_rad, z * arcsec_to_rad, theta * arcsec_to_rad])
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// IAU 2006 (P03) precession matrix from the GCRF/J2000 mean equator.
pub fn precession_iau2006(tt_seconds_since_j2000: f64) -> Option<Matrix3> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::precession_iau2006",
        || stkcraft_trace::json!({"tt_seconds_since_j2000": stkcraft_trace::number(tt_seconds_since_j2000)}),
        || {
            let [zeta, z, theta] = precession_angles_iau2006(tt_seconds_since_j2000)?;
            let matrix = multiply(&multiply(&rotation3(-z), &rotation2(theta)), &rotation3(-zeta));
            if matrix.iter().flatten().all(|value| value.is_finite()) { Some(matrix) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// WGS84 geodetic latitude/longitude/height to Earth-centered Earth-fixed coordinates.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::geodetic_to_ecef",
        || stkcraft_trace::json!({"lat_rad": stkcraft_trace::number(lat_rad), "lon_rad": stkcraft_trace::number(lon_rad), "height_km": stkcraft_trace::number(height_km)}),
        || {
            if !lat_rad.is_finite()
                || !lon_rad.is_finite()
                || !height_km.is_finite()
                || !(-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(&lat_rad)
            {
                return None;
            }
            let e2 = WGS84_F * (2.0 - WGS84_F);
            let (sin_lat, cos_lat) = lat_rad.sin_cos();
            let (sin_lon, cos_lon) = lon_rad.sin_cos();
            let n = WGS84_A_KM / (1.0 - e2 * sin_lat * sin_lat).sqrt();
            let x = (n + height_km) * cos_lat * cos_lon;
            let y = (n + height_km) * cos_lat * sin_lon;
            let z = (n * (1.0 - e2) + height_km) * sin_lat;
            Some([x, y, z])
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// WGS84 ECEF coordinates to geodetic latitude/longitude/height.
pub fn ecef_to_geodetic(x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::ecef_to_geodetic",
        || stkcraft_trace::json!({"x": stkcraft_trace::number(x), "y": stkcraft_trace::number(y), "z": stkcraft_trace::number(z)}),
        || {
            if ![x, y, z].iter().all(|value| value.is_finite()) {
                return None;
            }
            let p = x.hypot(y);
            let e2 = WGS84_F * (2.0 - WGS84_F);
            if p < 1.0e-12 {
                if z.abs() < 1.0e-12 {
                    return None;
                }
                let b = WGS84_A_KM * (1.0 - WGS84_F);
                let lat = if z > 0.0 { std::f64::consts::FRAC_PI_2 } else { -std::f64::consts::FRAC_PI_2 };
                return Some([lat, 0.0, z.abs() - b]);
            }
            let lon = y.atan2(x);
            let mut lat = z.atan2(p * (1.0 - e2));
            let mut height = 0.0;
            for _ in 0..10 {
                let sin_lat = lat.sin();
                let n = WGS84_A_KM / (1.0 - e2 * sin_lat * sin_lat).sqrt();
                height = p / lat.cos() - n;
                lat = z.atan2(p * (1.0 - e2 * n / (n + height)));
            }
            if lat.is_finite() && lon.is_finite() && height.is_finite() { Some([lat, lon, height]) } else { None }
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Approximate TEME-to-ICRF rotation: IAU 2006 precession combined with GMST.
///
/// This is the mean-equinox geometric rotation. Nutation and polar motion are applied by the
/// frames crate; the formula metadata records that limitation.
pub fn teme_to_icrf(state: [f64; 6], epoch_seconds_since_j2000: f64) -> Option<[f64; 6]> {
    stkcraft_trace::function(
        "mathlib::formulas::frames::teme_to_icrf",
        || stkcraft_trace::json!({"state": state, "epoch_seconds_since_j2000": stkcraft_trace::number(epoch_seconds_since_j2000)}),
        || {
            if !epoch_seconds_since_j2000.is_finite() || state.iter().any(|value| !value.is_finite()) {
                return None;
            }
            let jd = 2_451_545.0 + epoch_seconds_since_j2000 / 86_400.0;
            let t = (jd - 2_451_545.0) / 36_525.0;
            let gmst_seconds = 67_310.548_41 + (876_600.0 * 3_600.0 + 8_640_184.812_866) * t + 0.093_104 * t * t - 6.2e-6 * t * t * t;
            let gmst = gmst_seconds * std::f64::consts::PI / 43_200.0;
            let precession = precession_iau2006(epoch_seconds_since_j2000)?;
            let matrix = multiply(&precession, &rotation3(-gmst));
            let position = transform(&matrix, [state[0], state[1], state[2]])?;
            let velocity = transform(&matrix, [state[3], state[4], state[5]])?;
            Some([position[0], position[1], position[2], velocity[0], velocity[1], velocity[2]])
        },
        |value| stkcraft_trace::json!({"value": value}),
    )
}

/// Compose two scalar-last unit quaternions (q1 after q2) and normalize the result.
pub fn compose(q1: Quaternion, q2: Quaternion) -> Option<Quaternion> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::frames::compose", || stkcraft_trace::json!({"q1":q1,"q2":q2}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if q1.iter().chain(q2.iter()).any(|value| !value.is_finite()) {
            return None;
        }
        let (x1, y1, z1, w1) = (q1[0], q1[1], q1[2], q1[3]);
        let (x2, y2, z2, w2) = (q2[0], q2[1], q2[2], q2[3]);
        let result = [
            w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2,
            w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2,
            w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2,
            w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2,
        ];
        let norm = result.iter().map(|value| value * value).sum::<f64>().sqrt();
        if !norm.is_finite() || norm < 1.0e-15 {
            return None;
        }
        Some([result[0] / norm, result[1] / norm, result[2] / norm, result[3] / norm])
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"quaternion":value})
    });
    __result
}

/// Frame entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::frames::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![
            public_spec(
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
            public_spec(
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
            public_spec(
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
            public_spec(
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

    fn close(left: f64, right: f64, tolerance: f64) -> bool {
        let __trace = stkcraft_trace::begin(
            "crates::mathlib::src::formulas::frames::close",
            || stkcraft_trace::json!({"left":stkcraft_trace::number(left), "right":stkcraft_trace::number(right), "tolerance":stkcraft_trace::number(tolerance)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || (left - right).abs() <= tolerance)();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"value":__result}));
        __result
    }

    #[test]
    fn precession_is_identity_at_j2000_and_orthonormal() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::frames::precession_is_identity_at_j2000_and_orthonormal", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let identity = precession_iau2006(0.0).expect("matrix");
            for (row, line) in identity.iter().enumerate() {
                for (column, value) in line.iter().enumerate() {
                    let expected = if row == column { 1.0 } else { 0.0 };
                    assert!(close(*value, expected, 1e-15));
                }
            }
            let matrix = precession_iau2006(3_155_760_000_000.0).expect("one century");
            let norm = matrix.iter().flatten().map(|value| value * value).sum::<f64>();
            assert!(close(norm, 3.0, 1e-12));
            assert!(precession_iau2006(f64::NAN).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn geodetic_round_trip_and_known_points() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::frames::geodetic_round_trip_and_known_points", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let equator = geodetic_to_ecef(0.0, 0.0, 0.0).expect("equator");
            assert!(close(equator[0], WGS84_A_KM, 1e-9) && close(equator[1], 0.0, 1e-9) && close(equator[2], 0.0, 1e-9));
            let back = ecef_to_geodetic(equator[0], equator[1], equator[2]).expect("inverse");
            assert!(close(back[0], 0.0, 1e-12) && close(back[1], 0.0, 1e-12) && close(back[2], 0.0, 1e-6));
            let [lat, lon, height] = [0.7, -1.2, 0.35];
            let ecef = geodetic_to_ecef(lat, lon, height).expect("point");
            let round = ecef_to_geodetic(ecef[0], ecef[1], ecef[2]).expect("round");
            assert!(close(round[0], lat, 1e-12) && close(round[1], lon, 1e-12) && close(round[2], height, 1e-6));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn teme_rotation_preserves_position_norm() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::frames::teme_rotation_preserves_position_norm", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let state = [7_000.0, -500.0, 300.0, 0.2, 7.4, 0.1];
            let rotated = teme_to_icrf(state, 0.0).expect("rotation");
            let before = (state[0] * state[0] + state[1] * state[1] + state[2] * state[2]).sqrt();
            let after = (rotated[0] * rotated[0] + rotated[1] * rotated[1] + rotated[2] * rotated[2]).sqrt();
            assert!(close(before, after, 1e-9));
            assert!(rotated.iter().all(|value| value.is_finite()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn quaternion_composition_is_associative() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::frames::quaternion_composition_is_associative", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let q1 = [0.1, 0.2, 0.3, 0.927_361_7];
            let q2 = [-0.2, 0.1, 0.4, 0.887_741_7];
            let q3 = [0.3, -0.1, 0.2, 0.927_361_7];
            let left = compose(compose(q1, q2).expect("left pair"), q3).expect("left");
            let right = compose(q1, compose(q2, q3).expect("right pair")).expect("right");
            for index in 0..4 {
                assert!(close(left[index], right[index], 1e-12), "{left:?} vs {right:?}");
            }
            assert!(compose([0.0; 4], [0.0; 4]).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
