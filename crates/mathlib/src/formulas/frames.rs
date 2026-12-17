//! Reference frames, precession/nutation and ellipsoid geometry.

use crate::registry::{Domain, FormulaSpec, LeanRef, Source, SourceKind};
use stkcraft_trace::json;

use super::public_spec;

/// Row-major 3x3 matrix.
pub type Matrix3 = [[f64; 3]; 3];
/// Scalar-last quaternion [x, y, z, w].
pub type Quaternion = [f64; 4];

/// WGS84 semi-major axis in km.
pub const WGS84_A_KM: f64 = 6_378.137;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// Seconds in one Julian century (36 525 days of 86 400 s).
const SECONDS_PER_JULIAN_CENTURY: f64 = 3_155_760_000.0;
/// Largest |TT seconds from J2000.0| accepted by the precession polynomials (hostile-input bound).
const MAX_TT_SECONDS: f64 = 1.0e14;
const ARCSEC_TO_RAD: f64 = std::f64::consts::PI / 648_000.0;
/// IAU 2006/2000 frame-bias components (IERS Conventions 2010, sec. 5.4.4).
const FRAME_BIAS_DPSI_ARCSEC: f64 = -0.041_775;
const FRAME_BIAS_DEPS_ARCSEC: f64 = -0.006_819_2;
const FRAME_BIAS_DRA_ARCSEC: f64 = -0.014_6;
const J2000_OBLIQUITY_ARCSEC: f64 = 84_381.448;
/// Nutation angles above this (about 2000", a hundred times the largest real term) are rejected
/// as hostile input rather than rotated.
const MAX_NUTATION_RAD: f64 = 1.0e-2;

/// IERS/ERFA R1, R2, R3 rotate the coordinate frame (passive) by `angle`: R_i(a) is the transpose
/// of the active (vector) rotation by `a`. Every published formula in this module is written with
/// these, as `stkcraft-frames` writes them through `frame_rot_x/y/z` since 0.1.73.
fn frame_rotation1(angle: f64) -> Matrix3 {
    let (sin, cos) = angle.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos]]
}

fn frame_rotation2(angle: f64) -> Matrix3 {
    let (sin, cos) = angle.sin_cos();
    [[cos, 0.0, -sin], [0.0, 1.0, 0.0], [sin, 0.0, cos]]
}

fn frame_rotation3(angle: f64) -> Matrix3 {
    let (sin, cos) = angle.sin_cos();
    [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]]
}

fn transpose(matrix: &Matrix3) -> Matrix3 {
    let mut out = [[0.0_f64; 3]; 3];
    for (row, line) in matrix.iter().enumerate() {
        for (column, value) in line.iter().enumerate() {
            if let Some(slot) = out.get_mut(column).and_then(|target| target.get_mut(row)) {
                *slot = *value;
            }
        }
    }
    out
}

fn multiply(left: &Matrix3, right: &Matrix3) -> Matrix3 {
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
            if let Some(line) = result.get_mut(row) {
                if let Some(value) = line.get_mut(column) {
                    *value = sum;
                }
            }
        }
    }
    result
}

fn transform(matrix: &Matrix3, vector: [f64; 3]) -> Option<[f64; 3]> {
    let mut out = [0.0_f64; 3];
    for row in 0..3 {
        let mut sum = 0.0;
        for column in 0..3 {
            sum += matrix.get(row)?.get(column)? * vector.get(column)?;
        }
        *out.get_mut(row)? = sum;
    }
    if out.iter().all(|value| value.is_finite()) { Some(out) } else { None }
}

/// Error class for a TT time argument, or `None` when it is usable.
fn tt_error_class(tt_seconds_since_j2000: f64) -> Option<&'static str> {
    if !tt_seconds_since_j2000.is_finite() {
        Some("non_finite")
    } else if tt_seconds_since_j2000.abs() > MAX_TT_SECONDS {
        Some("time_out_of_range")
    } else {
        None
    }
}

/// IAU 2006 (P03) precession angles in radians for TT seconds since J2000.0 (TT).
///
/// Returns (zeta_A, z_A, theta_A) from the published P03 polynomials in Julian centuries of TT
/// (Capitaine, Wallace & Chapront 2003, eq. 40). Traced as `mathlib::frames::precession_angles_iau2006`.
pub fn precession_angles_iau2006(tt_seconds_since_j2000: f64) -> Option<[f64; 3]> {
    let result = precession_angles_untraced(tt_seconds_since_j2000);
    stkcraft_trace::function_result("mathlib::frames::precession_angles_iau2006", || {
        json!({
            "input": {"tt_seconds_since_j2000": tt_seconds_since_j2000, "time_scale": "TT"},
            "output": result.map(|[zeta, z, theta]| json!({"zeta_a_rad": zeta, "z_a_rad": z, "theta_a_rad": theta})),
            "error_class": tt_error_class(tt_seconds_since_j2000),
        })
    });
    result
}

fn precession_angles_untraced(tt_seconds_since_j2000: f64) -> Option<[f64; 3]> {
    if tt_error_class(tt_seconds_since_j2000).is_some() {
        return None;
    }
    let t = tt_seconds_since_j2000 / SECONDS_PER_JULIAN_CENTURY;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;
    let t5 = t4 * t;
    let zeta = 2.650_545 + 2_306.083_227 * t + 0.298_849_9 * t2 + 0.018_018_28 * t3 - 0.000_005_971 * t4 - 0.000_000_317_3 * t5;
    let z = -2.650_545 + 2_306.077_181 * t + 1.092_734_8 * t2 + 0.018_268_37 * t3 - 0.000_028_596 * t4 - 0.000_000_290_4 * t5;
    let theta = 2_004.191_903 * t - 0.429_493_4 * t2 - 0.041_822_64 * t3 - 0.000_007_089 * t4 - 0.000_000_127_4 * t5;
    Some([zeta * ARCSEC_TO_RAD, z * ARCSEC_TO_RAD, theta * ARCSEC_TO_RAD])
}

/// IAU 2006 (P03) precession matrix from the mean equator and equinox of J2000.0 to the mean
/// equator and equinox of date: P = R3(-z_A) R2(theta_A) R3(-zeta_A) with frame (passive)
/// rotations. The frame bias (ICRF to mean J2000.0) is not included. Traced as
/// `mathlib::frames::precession_iau2006`.
pub fn precession_iau2006(tt_seconds_since_j2000: f64) -> Option<Matrix3> {
    let result = precession_iau2006_untraced(tt_seconds_since_j2000);
    stkcraft_trace::function_result("mathlib::frames::precession_iau2006", || {
        json!({
            "input": {"tt_seconds_since_j2000": tt_seconds_since_j2000, "time_scale": "TT"},
            "output": result.map(|matrix| json!({"from": "mean_j2000", "to": "mean_of_date", "matrix_row_major": matrix})),
            "error_class": result.is_none().then(|| tt_error_class(tt_seconds_since_j2000).unwrap_or("non_finite_result")),
        })
    });
    result
}

fn precession_iau2006_untraced(tt_seconds_since_j2000: f64) -> Option<Matrix3> {
    let [zeta, z, theta] = precession_angles_iau2006(tt_seconds_since_j2000)?;
    let matrix = multiply(&multiply(&frame_rotation3(-z), &frame_rotation2(theta)), &frame_rotation3(-zeta));
    if matrix.iter().flatten().all(|value| value.is_finite()) { Some(matrix) } else { None }
}

/// IAU 2006 mean obliquity of the ecliptic in radians for Julian centuries of TT since J2000.0
/// (Capitaine, Wallace & Chapront 2003, eq. 39). This is the single implementation; `stkcraft-frames`
/// calls it. Pure; traced at the `mathlib::frames::teme_to_icrf` and `frames::transform` boundaries.
pub fn mean_obliquity_iau2006(julian_centuries_tt: f64) -> f64 {
    let t = julian_centuries_tt;
    let arcsec =
        84_381.406 - 46.836_769 * t - 0.000_183_1 * t * t + 0.002_003_40 * t.powi(3) - 0.000_000_576 * t.powi(4) - 0.000_000_043_4 * t.powi(5);
    arcsec * ARCSEC_TO_RAD
}

/// Frame bias from the ICRF to the mean equator and equinox of J2000.0 (IERS Conventions 2010,
/// sec. 5.4.4): R1(-deps_b) R2(dpsi_b sin eps_0) R3(dalpha_0) with frame rotations. This is the single
/// implementation; `stkcraft-frames` calls it. Pure (no input); traced at the
/// `mathlib::frames::teme_to_icrf` and `frames::transform` boundaries.
pub fn frame_bias_icrf_to_j2000() -> Matrix3 {
    let dpsi = FRAME_BIAS_DPSI_ARCSEC * ARCSEC_TO_RAD;
    let deps = FRAME_BIAS_DEPS_ARCSEC * ARCSEC_TO_RAD;
    let dra = FRAME_BIAS_DRA_ARCSEC * ARCSEC_TO_RAD;
    let eps0 = J2000_OBLIQUITY_ARCSEC * ARCSEC_TO_RAD;
    multiply(&multiply(&frame_rotation1(-deps), &frame_rotation2(dpsi * eps0.sin())), &frame_rotation3(dra))
}

/// Largest |Julian centuries of TT| accepted by the nutation series: the same bound as the
/// precession polynomials (1e14 s, about 3 million years).
const MAX_TT_CENTURIES: f64 = MAX_TT_SECONDS / SECONDS_PER_JULIAN_CENTURY;

/// Error class for a Julian-centuries time argument, or `None` when it is usable.
fn centuries_error_class(julian_centuries_tt: f64) -> Option<&'static str> {
    if !julian_centuries_tt.is_finite() {
        Some("non_finite")
    } else if julian_centuries_tt.abs() > MAX_TT_CENTURIES {
        Some("time_out_of_range")
    } else {
        None
    }
}

/// Low-accuracy nutation in longitude and obliquity `[dpsi, deps]` in radians for Julian centuries
/// of TT since J2000.0: the four leading terms in the longitude of the Moon's ascending node and
/// twice the mean longitudes of the Sun and the Moon (Meeus 1998, Astronomical Algorithms, 2nd ed.,
/// ch. 22; stated accuracy about 0.5" in dpsi and 0.1" in deps). This is not IAU 2000A. It is the
/// single implementation; `stkcraft-frames` calls it. Traced as `mathlib::frames::nutation_truncated`.
pub fn nutation_truncated(julian_centuries_tt: f64) -> Option<[f64; 2]> {
    let result = nutation_truncated_untraced(julian_centuries_tt);
    stkcraft_trace::function_result("mathlib::frames::nutation_truncated", || {
        json!({
            "input": {"tt_julian_centuries_since_j2000": julian_centuries_tt, "time_scale": "TT"},
            "output": result.map(|[dpsi, deps]| json!({"delta_psi_rad": dpsi, "delta_epsilon_rad": deps})),
            "error_class": result.is_none().then(|| centuries_error_class(julian_centuries_tt).unwrap_or("non_finite_result")),
        })
    });
    result
}

fn nutation_truncated_untraced(julian_centuries_tt: f64) -> Option<[f64; 2]> {
    if centuries_error_class(julian_centuries_tt).is_some() {
        return None;
    }
    let tc = julian_centuries_tt;
    let omega = (125.044_52 - 1_934.136_261 * tc + 0.002_070_8 * tc * tc + tc.powi(3) / 450_000.0).to_radians();
    let l_sun = (280.4665 + 36_000.769_8 * tc).to_radians();
    let l_moon = (218.3165 + 481_267.881_3 * tc).to_radians();
    let dpsi_arcsec = -17.20 * omega.sin() - 1.32 * (2.0 * l_sun).sin() - 0.23 * (2.0 * l_moon).sin() + 0.21 * (2.0 * omega).sin();
    let deps_arcsec = 9.20 * omega.cos() + 0.57 * (2.0 * l_sun).cos() + 0.10 * (2.0 * l_moon).cos() - 0.09 * (2.0 * omega).cos();
    let out = [dpsi_arcsec * ARCSEC_TO_RAD, deps_arcsec * ARCSEC_TO_RAD];
    if out.iter().all(|value| value.is_finite()) { Some(out) } else { None }
}

/// Equation of the equinoxes E_e = dpsi cos eps_A in radians (the angle from the mean to the true
/// equinox along the true equator), with the IAU 2006 mean obliquity at Julian centuries of TT. The
/// single implementation used by `teme_to_icrf` and by `stkcraft-frames` (TEME and GAST). Pure;
/// traced at the `mathlib::frames::teme_to_icrf`, `frames::gast` and `frames::transform` boundaries.
pub fn equation_of_equinoxes(delta_psi_rad: f64, julian_centuries_tt: f64) -> f64 {
    delta_psi_rad * mean_obliquity_iau2006(julian_centuries_tt).cos()
}

/// WGS84 geodetic latitude/longitude/height to Earth-centered Earth-fixed coordinates.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Option<[f64; 3]> {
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
}

/// WGS84 ECEF coordinates to geodetic latitude/longitude/height.
pub fn ecef_to_geodetic(x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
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
}

/// TEME to ICRF rotation of a state (km, km/s) at TT seconds since J2000.0.
///
/// TEME is the quasi-inertial true equator, mean equinox of date frame used by SGP4, so no Earth
/// rotation (GMST) appears. The chain is r_ICRF = B^T P^T N^T R3(-E_e) r_TEME: frame bias B,
/// IAU 2006 precession P, nutation N = R1(-(eps_A + deps)) R3(-dpsi) R1(eps_A) and the equation
/// of the equinoxes E_e = dpsi cos eps_A, all frame rotations, the same chain as `stkcraft-frames`.
/// The nutation angles `[dpsi, deps]` (radians) are inputs, for example from `nutation_truncated`,
/// so a caller can supply a better series. Velocity is rotated by the same matrix; the rotation rate of the
/// frame (about 1e-11 rad/s) is neglected. Traced as `mathlib::frames::teme_to_icrf`.
pub fn teme_to_icrf(state: [f64; 6], tt_seconds_since_j2000: f64, nutation_rad: [f64; 2]) -> Option<[f64; 6]> {
    let result = teme_to_icrf_untraced(state, tt_seconds_since_j2000, nutation_rad);
    stkcraft_trace::function_result("mathlib::frames::teme_to_icrf", || {
        json!({
            "input": {
                "from": "teme",
                "to": "icrf",
                "tt_seconds_since_j2000": tt_seconds_since_j2000,
                "time_scale": "TT",
                "delta_psi_rad": nutation_rad[0],
                "delta_epsilon_rad": nutation_rad[1],
                "position_km": [state[0], state[1], state[2]],
                "velocity_km_s": [state[3], state[4], state[5]],
            },
            "output": result.as_ref().ok().map(|out| json!({
                "position_km": [out[0], out[1], out[2]],
                "velocity_km_s": [out[3], out[4], out[5]],
            })),
            "error_class": result.as_ref().err(),
        })
    });
    result.ok()
}

fn teme_to_icrf_untraced(state: [f64; 6], tt_seconds_since_j2000: f64, nutation_rad: [f64; 2]) -> Result<[f64; 6], &'static str> {
    if state.iter().chain(nutation_rad.iter()).any(|value| !value.is_finite()) {
        return Err("non_finite");
    }
    if let Some(class) = tt_error_class(tt_seconds_since_j2000) {
        return Err(class);
    }
    let [dpsi, deps] = nutation_rad;
    if dpsi.abs() > MAX_NUTATION_RAD || deps.abs() > MAX_NUTATION_RAD {
        return Err("nutation_out_of_range");
    }
    let precession = precession_iau2006(tt_seconds_since_j2000).ok_or("non_finite_result")?;
    let eps_a = mean_obliquity_iau2006(tt_seconds_since_j2000 / SECONDS_PER_JULIAN_CENTURY);
    let nutation = multiply(&multiply(&frame_rotation1(-(eps_a + deps)), &frame_rotation3(-dpsi)), &frame_rotation1(eps_a));
    let ee = equation_of_equinoxes(dpsi, tt_seconds_since_j2000 / SECONDS_PER_JULIAN_CENTURY);
    let icrf_to_tod = multiply(&multiply(&nutation, &precession), &frame_bias_icrf_to_j2000());
    let matrix = multiply(&transpose(&icrf_to_tod), &frame_rotation3(-ee));
    let position = transform(&matrix, [state[0], state[1], state[2]]).ok_or("non_finite_result")?;
    let velocity = transform(&matrix, [state[3], state[4], state[5]]).ok_or("non_finite_result")?;
    Ok([position[0], position[1], position[2], velocity[0], velocity[1], velocity[2]])
}

/// Compose two scalar-last unit quaternions (q1 after q2) and normalize the result.
pub fn compose(q1: Quaternion, q2: Quaternion) -> Option<Quaternion> {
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
}

/// Frame entries (public).
pub fn specs() -> Vec<FormulaSpec> {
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
            "frames.nutation.truncated",
            "Low-accuracy nutation (four leading terms) and equation of the equinoxes",
            Domain::Frames,
            "\\Delta\\psi = \\sum_{i=1}^{4} a_i \\sin\\phi_i(T),\\quad \\Delta\\varepsilon = \\sum_{i=1}^{4} b_i \\cos\\phi_i(T),\\quad E_e = \\Delta\\psi\\cos\\varepsilon_A",
            Source::new(SourceKind::Book, "Meeus 1998, Astronomical Algorithms (2nd ed.), ch. 22 (low-accuracy nutation)"),
            &["delta_psi", "delta_epsilon", "Omega", "L", "L_prime", "E_e", "epsilon_A"],
            &[("tt", "julian centuries")],
            &[("delta_psi", "rad"), ("delta_epsilon", "rad")],
            "formulas::frames",
            "nutation_truncated",
            &["crate:stkcraft-frames", "command:propagate.compute"],
            "frames.nutation.truncated.published",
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
            "r_{ICRF} = B^{T} P^{T}(t)\\,N^{T}(t)\\,R_3(-E_e)\\,r_{TEME},\\quad E_e = \\Delta\\psi\\cos\\varepsilon_A",
            Source::new(SourceKind::Paper, "Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753").with_doi("10.2514/6.2006-6753"),
            &["B", "P", "N", "E_e", "delta_psi", "delta_epsilon", "epsilon_A", "r_TEME"],
            &[("teme", "km,km/s"), ("tt", "s"), ("delta_psi", "rad"), ("delta_epsilon", "rad")],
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(left: f64, right: f64, tolerance: f64) -> bool {
        (left - right).abs() <= tolerance
    }

    #[test]
    fn precession_is_identity_at_j2000_and_orthonormal() {
        let identity = precession_iau2006(0.0).expect("matrix");
        for (row, line) in identity.iter().enumerate() {
            for (column, value) in line.iter().enumerate() {
                let expected = if row == column { 1.0 } else { 0.0 };
                assert!(close(*value, expected, 1e-15));
            }
        }
        let matrix = precession_iau2006(SECONDS_PER_JULIAN_CENTURY).expect("one century");
        let norm = matrix.iter().flatten().map(|value| value * value).sum::<f64>();
        assert!(close(norm, 3.0, 1e-12));
        assert!(precession_iau2006(f64::NAN).is_none());
    }

    #[test]
    fn geodetic_round_trip_and_known_points() {
        let equator = geodetic_to_ecef(0.0, 0.0, 0.0).expect("equator");
        assert!(close(equator[0], WGS84_A_KM, 1e-9) && close(equator[1], 0.0, 1e-9) && close(equator[2], 0.0, 1e-9));
        let back = ecef_to_geodetic(equator[0], equator[1], equator[2]).expect("inverse");
        assert!(close(back[0], 0.0, 1e-12) && close(back[1], 0.0, 1e-12) && close(back[2], 0.0, 1e-6));
        let [lat, lon, height] = [0.7, -1.2, 0.35];
        let ecef = geodetic_to_ecef(lat, lon, height).expect("point");
        let round = ecef_to_geodetic(ecef[0], ecef[1], ecef[2]).expect("round");
        assert!(close(round[0], lat, 1e-12) && close(round[1], lon, 1e-12) && close(round[2], height, 1e-6));
    }

    #[test]
    fn teme_rotation_preserves_position_norm() {
        let state = [7_000.0, -500.0, 300.0, 0.2, 7.4, 0.1];
        let rotated = teme_to_icrf(state, 0.0, [-6.0e-5, 4.0e-5]).expect("rotation");
        let before = (state[0] * state[0] + state[1] * state[1] + state[2] * state[2]).sqrt();
        let after = (rotated[0] * rotated[0] + rotated[1] * rotated[1] + rotated[2] * rotated[2]).sqrt();
        assert!(close(before, after, 1e-9));
        assert!(rotated.iter().all(|value| value.is_finite()));
    }

    const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;

    /// ICRF to mean J2000.0 frame-bias matrix rb (ERFA bp00 test values, IERS 2003/2010).
    const PUBLISHED_RB: Matrix3 = [
        [0.999_999_999_999_994, -7.078_279_744_199_20e-8, 8.056_217_146_976_13e-8],
        [7.078_279_477_857_34e-8, 0.999_999_999_999_997, 3.306_041_454_222_14e-8],
        [-8.056_217_380_986_97e-8, -3.306_040_883_980_55e-8, 0.999_999_999_999_996],
    ];

    /// ERFA pmat06 test matrix rbp = P B at TT = MJD 50123.9999.
    const PUBLISHED_PMAT06: Matrix3 = [
        [0.999_999_550_517_601, 8.695_404_617_348_21e-4, 3.779_735_201_865_59e-4],
        [-8.695_404_723_772_03e-4, 0.999_999_621_949_603, -1.361_752_497_080_27e-7],
        [-3.779_734_957_034_09e-4, -1.924_880_847_894_46e-7, 0.999_999_928_567_997],
    ];

    #[test]
    fn precession_angles_use_the_published_p03_constant_terms() {
        // Capitaine, Wallace & Chapront 2003: zeta_A = +2.650545" + ..., z_A = -2.650545" + ...
        let [zeta, z, theta] = precession_angles_iau2006(0.0).expect("J2000");
        assert!(close(zeta / ARCSEC, 2.650_545, 1e-12), "zeta_A(0) = {}\"", zeta / ARCSEC);
        assert!(close(z / ARCSEC, -2.650_545, 1e-12), "z_A(0) = {}\"", z / ARCSEC);
        assert!(close(theta, 0.0, 1e-18));
        // One Julian century of TT: the linear rates dominate (2306.08", 2306.08", 2004.19").
        let [zeta, z, theta] = precession_angles_iau2006(3_155_760_000.0).expect("one century");
        assert!(close(zeta / ARCSEC, 2.650_545 + 2_306.083_227 + 0.298_849_9 + 0.018_018_28 - 0.000_005_971 - 0.000_000_317_3, 1e-9));
        assert!(close(z / ARCSEC, -2.650_545 + 2_306.077_181 + 1.092_734_8 + 0.018_268_37 - 0.000_028_596 - 0.000_000_290_4, 1e-9));
        assert!(close(theta / ARCSEC, 2_004.191_903 - 0.429_493_4 - 0.041_822_64 - 0.000_007_089 - 0.000_000_127_4, 1e-9));
    }

    #[test]
    fn precession_with_published_bias_matches_erfa_pmat06() {
        let tt = (2_400_000.5 + 50_123.999_9 - 2_451_545.0) * 86_400.0;
        let rbp = multiply(&precession_iau2006(tt).expect("precession"), &PUBLISHED_RB);
        // Model differences are below 1 mas (5e-9 rad); an inverted precession is wrong by about 1.7e-3.
        for row in 0..3 {
            for column in 0..3 {
                assert!((rbp[row][column] - PUBLISHED_PMAT06[row][column]).abs() < 5e-8, "rbp[{row}][{column}] = {}", rbp[row][column]);
            }
        }
    }

    #[test]
    fn precession_moves_the_j2000_equinox_north_and_east() {
        // 26 Julian years of TT: a star at RA 0 gains about m = 46.12"/yr in RA and n = 20.04"/yr in declination.
        let years: f64 = 26.0;
        let matrix = precession_iau2006(years * 365.25 * 86_400.0).expect("precession");
        let v = transform(&matrix, [1.0, 0.0, 0.0]).expect("vector");
        let ra = v[1].atan2(v[0]) / ARCSEC;
        let dec = v[2].asin() / ARCSEC;
        assert!((ra - 46.12 * years).abs() < 2.0, "RA {ra}\"");
        assert!((dec - 20.04 * years).abs() < 2.0, "declination {dec}\"");
    }

    #[test]
    fn frame_bias_matches_the_published_rb_matrix_and_obliquity_its_published_value() {
        // IERS rb matrix within 1e-14 per element; eps_A(J2000.0) = 84381.406" (IAU 2006).
        let bias = frame_bias_icrf_to_j2000();
        for row in 0..3 {
            for column in 0..3 {
                assert!((bias[row][column] - PUBLISHED_RB[row][column]).abs() < 1e-14, "rb[{row}][{column}] = {}", bias[row][column]);
            }
        }
        assert!(close(mean_obliquity_iau2006(0.0) / ARCSEC, 84_381.406, 1e-9));
        let one_century = 84_381.406 - 46.836_769 - 0.000_183_1 + 0.002_003_40 - 0.000_000_576 - 0.000_000_043_4;
        assert!(close(mean_obliquity_iau2006(1.0) / ARCSEC, one_century, 1e-9));
    }

    #[test]
    fn teme_to_icrf_is_quasi_inertial_and_rejects_hostile_input() {
        // No Earth rotation: half a sidereal day later only precession has moved the axes (about
        // 2.3 m at 7000 km); an Earth-rotation (GMST) term would move the point by about 14 000 km.
        let state = [7_000.0, 0.0, 0.0, 0.0, 7.5, 0.0];
        let nutation = [-6.0e-5, 4.0e-5];
        let now = teme_to_icrf(state, 0.0, nutation).expect("now");
        let later = teme_to_icrf(state, 43_082.0, nutation).expect("later");
        let moved = ((now[0] - later[0]).powi(2) + (now[1] - later[1]).powi(2) + (now[2] - later[2]).powi(2)).sqrt();
        assert!(moved < 1e-2, "TEME must not rotate with the Earth: moved {moved} km");
        assert!(teme_to_icrf([f64::NAN, 0.0, 0.0, 0.0, 0.0, 0.0], 0.0, nutation).is_none());
        assert!(teme_to_icrf(state, f64::INFINITY, nutation).is_none());
        assert!(teme_to_icrf(state, 2.0e14, nutation).is_none());
        assert!(teme_to_icrf(state, 0.0, [f64::NAN, 0.0]).is_none());
        assert!(teme_to_icrf(state, 0.0, [0.0, 0.5]).is_none());
        assert!(precession_angles_iau2006(-2.0e14).is_none());
    }

    #[test]
    fn nutation_matches_the_published_low_accuracy_example_and_its_amplitudes() {
        // Meeus 1998, example 22.a: 1987-04-10 0h TD (JDE 2446895.5) has dpsi = -3.788" and
        // deps = +9.443" from the full series; the four-term series is stated to be within 0.5"
        // and 0.1". A sign error in any leading term moves dpsi by at least 0.4" or deps by 0.2".
        let tc = (2_446_895.5 - 2_451_545.0) / 36_525.0;
        let [dpsi, deps] = nutation_truncated(tc).expect("nutation");
        assert!((dpsi / ARCSEC + 3.788).abs() < 0.5, "dpsi = {}\"", dpsi / ARCSEC);
        assert!((deps / ARCSEC - 9.443).abs() < 0.1, "deps = {}\"", deps / ARCSEC);
        assert_eq!(equation_of_equinoxes(dpsi, tc), dpsi * mean_obliquity_iau2006(tc).cos());
        // Over two centuries the series stays inside the sum of its amplitudes (18.96", 9.96")
        // and reaches its dominant 18.6-year term.
        let (mut largest_dpsi, mut largest_deps) = (0.0_f64, 0.0_f64);
        for step in -2_000..=2_000 {
            let [dpsi, deps] = nutation_truncated(f64::from(step) / 2_000.0).expect("sample");
            largest_dpsi = largest_dpsi.max(dpsi.abs() / ARCSEC);
            largest_deps = largest_deps.max(deps.abs() / ARCSEC);
        }
        assert!(largest_dpsi > 17.0 && largest_dpsi <= 18.96 + 1e-9, "max |dpsi| = {largest_dpsi}\"");
        assert!(largest_deps > 9.0 && largest_deps <= 9.96 + 1e-9, "max |deps| = {largest_deps}\"");
        assert!(nutation_truncated(f64::NAN).is_none());
        assert!(nutation_truncated(f64::INFINITY).is_none());
        assert!(nutation_truncated(2.0e14 / SECONDS_PER_JULIAN_CENTURY).is_none());
        assert!(nutation_truncated(-0.9e14 / SECONDS_PER_JULIAN_CENTURY).is_some());
    }

    #[test]
    fn nutation_is_registered_with_its_source_and_frames_use() {
        let spec = specs().into_iter().find(|spec| spec.id == "frames.nutation.truncated").expect("nutation registry entry");
        assert!(spec.source.citation.contains("Meeus"), "{}", spec.source.citation);
        assert!(spec.used_by.iter().any(|user| user == "crate:stkcraft-frames"), "{:?}", spec.used_by);
        assert_eq!(spec.implementation.module, "formulas::frames");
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
        fn precession_traces_time_scale_angles_and_matrix() {
            let records = traces("mathlib::frames::precession_angles_iau2006", || {
                precession_angles_iau2006(SECONDS_PER_JULIAN_CENTURY).unwrap();
            });
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["tt_seconds_since_j2000"], SECONDS_PER_JULIAN_CENTURY);
            assert_eq!(records[0]["input"]["time_scale"], "TT");
            assert!(records[0]["output"]["zeta_a_rad"].as_f64().is_some_and(|zeta| zeta > 0.011));
            assert!(records[0]["error_class"].is_null());
            let failed = traces("mathlib::frames::precession_angles_iau2006", || assert!(precession_angles_iau2006(f64::NAN).is_none()));
            assert_eq!(failed[0]["error_class"], "non_finite");
            assert!(failed[0]["output"].is_null());

            let matrix = traces("mathlib::frames::precession_iau2006", || {
                precession_iau2006(0.0).unwrap();
            });
            assert_eq!(matrix[0]["output"]["from"], "mean_j2000");
            assert_eq!(matrix[0]["output"]["matrix_row_major"][0][0], 1.0);
            let out_of_range = traces("mathlib::frames::precession_iau2006", || assert!(precession_iau2006(2.0e14).is_none()));
            assert_eq!(out_of_range[0]["error_class"], "time_out_of_range");
        }

        #[test]
        fn nutation_traces_time_scale_angles_and_error_class() {
            let records = traces("mathlib::frames::nutation_truncated", || {
                nutation_truncated(0.25).unwrap();
            });
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["input"]["tt_julian_centuries_since_j2000"], 0.25);
            assert_eq!(records[0]["input"]["time_scale"], "TT");
            assert!(records[0]["output"]["delta_psi_rad"].as_f64().is_some());
            assert!(records[0]["error_class"].is_null());
            let failed = traces("mathlib::frames::nutation_truncated", || assert!(nutation_truncated(1.0e9).is_none()));
            assert_eq!(failed[0]["error_class"], "time_out_of_range");
            assert!(failed[0]["output"].is_null());
        }

        #[test]
        fn teme_to_icrf_traces_frames_time_nutation_and_state() {
            let state = [7_000.0, -1_200.0, 3_400.0, 1.0, 7.0, -0.5];
            let mut output = [0.0; 6];
            let records = traces("mathlib::frames::teme_to_icrf", || output = teme_to_icrf(state, 1_000.0, [-6.0e-5, 4.0e-5]).unwrap());
            assert_eq!(records.len(), 1);
            let record = &records[0];
            assert_eq!(record["input"]["from"], "teme");
            assert_eq!(record["input"]["to"], "icrf");
            assert_eq!(record["input"]["time_scale"], "TT");
            assert_eq!(record["input"]["delta_psi_rad"], -6.0e-5);
            assert_eq!(record["input"]["position_km"][0], 7_000.0);
            assert_eq!(record["output"]["velocity_km_s"][2].as_f64(), Some(output[5]));
            assert!(record["error_class"].is_null());
            let failed = traces("mathlib::frames::teme_to_icrf", || assert!(teme_to_icrf(state, 0.0, [0.0, 0.5]).is_none()));
            assert_eq!(failed[0]["error_class"], "nutation_out_of_range");
            assert!(failed[0]["output"].is_null());
        }
    }

    #[test]
    fn quaternion_composition_is_associative() {
        let q1 = [0.1, 0.2, 0.3, 0.927_361_7];
        let q2 = [-0.2, 0.1, 0.4, 0.887_741_7];
        let q3 = [0.3, -0.1, 0.2, 0.927_361_7];
        let left = compose(compose(q1, q2).expect("left pair"), q3).expect("left");
        let right = compose(q1, compose(q2, q3).expect("right pair")).expect("right");
        for index in 0..4 {
            assert!(close(left[index], right[index], 1e-12), "{left:?} vs {right:?}");
        }
        assert!(compose([0.0; 4], [0.0; 4]).is_none());
    }
}
