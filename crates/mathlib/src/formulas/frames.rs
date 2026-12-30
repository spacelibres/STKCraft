//! Reference frames, precession/nutation and ellipsoid geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};
use stkcraft_math::{Mat3, Quat, Vec3};
use stkcraft_trace::json;

use super::public_spec;

/// Row-major 3x3 matrix.
pub type Matrix3 = [[f64; 3]; 3];
/// Scalar-last quaternion [x, y, z, w].
pub type Quaternion = [f64; 4];

/// Use the same WGS84 axes as the ephemeris and frame adapters.
pub use stkcraft_math::{WGS84_A_KM, WGS84_F};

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

/// Body-fixed vector to local ENU. The two angles specify a normal direction,
/// in radians. The caller validates the site and subtracts any position origin.
/// At a pole the supplied longitude still selects the horizontal axes.
pub fn enu_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    let (slat, clat) = lat_rad.sin_cos();
    let (slon, clon) = lon_rad.sin_cos();
    let result = Mat3 { m: [[-slon, clon, 0.0], [-slat * clon, -slat * slon, clat], [clat * clon, clat * slon, slat]] };
    stkcraft_trace::function_result("mathlib::frames::enu_matrix", || {
        json!({
            "input":{"from":"body_fixed","latitude_rad":lat_rad,"longitude_rad":lon_rad,"formula":stkcraft_modules::LOCAL_AXES_FORMULA},
            "output":{"to":"ENU","matrix":result.m},"error":!lat_rad.is_finite() || !lon_rad.is_finite()
        })
    });
    result
}

/// Convert a row-major rotation mapping input column vectors to output vectors.
/// The dimensionless budget checks binary64 interoperability, not model accuracy.
/// Reject a normalized quaternion if it fails to reproduce any matrix column:
/// normalization alone would silently accept reflections, scale and shear.
pub fn rotation_quaternion(rotation: Mat3) -> Option<Quat> {
    const TOL: f64 = 64.0 * f64::EPSILON;
    let result = (|| {
        if !rotation.m.iter().flatten().all(|v| v.abs() <= 1.0 + TOL) {
            return None;
        }
        let [w, x, y, z] = stkcraft_modules::geometry::matrix_to_quaternion(&rotation.m);
        let q = Quat { w, x, y, z };
        if w < 0.0 || ![w, x, y, z].into_iter().all(f64::is_finite) || (q.norm() - 1.0).abs() > TOL {
            return None;
        }
        for axis in [Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.), Vec3::new(0., 0., 1.)] {
            let delta = q.rotate(axis) - rotation.mul_vec(axis);
            if ![delta.x, delta.y, delta.z].into_iter().all(|v| v.abs() <= TOL) {
                return None;
            }
        }
        Some(q)
    })();
    stkcraft_trace::function_result("mathlib::frames::rotation_quaternion", || {
        json!({
            "input":{"formula":stkcraft_modules::ATTITUDE_FORMULA,"source":"stkcraft-geocalc::matrix_to_quaternion",
                     "matrix":rotation.m,"units":"dimensionless","tolerance":TOL},
            "output":{"wxyz":result.map(|q|[q.w,q.x,q.y,q.z])},"error":result.is_none()
        })
    });
    result
}

// Mat3 rotates vectors actively. Each passive IERS R_i(a) below uses Mat3::rot_i(-a).
/// Active PQW-to-inertial transform.
pub fn perifocal_to_inertial(node: f64, inclination: f64, periapsis: f64) -> Option<Matrix3> {
    let result = [node, inclination, periapsis]
        .into_iter()
        .all(f64::is_finite)
        .then(|| Mat3::rot_z(node).mul_mat(Mat3::rot_x(inclination)).mul_mat(Mat3::rot_z(periapsis)).m);
    stkcraft_trace::function_result("mathlib::frames::perifocal_to_inertial", || {
        json!({
            "input":{"frame":"PQW","node_rad":node,"inclination_rad":inclination,"periapsis_rad":periapsis},
            "output":{"frame":"caller_inertial","matrix":result},"error":result.is_none()
        })
    });
    result
}

pub(crate) fn transform(matrix: &Matrix3, vector: [f64; 3]) -> Option<[f64; 3]> {
    let [x, y, z] = vector;
    let v = Mat3 { m: *matrix }.mul_vec(Vec3::new(x, y, z));
    let out = [v.x, v.y, v.z];
    let result = out.iter().all(|value| value.is_finite()).then_some(out);
    stkcraft_trace::function_result("mathlib::frames::transform", || {
        json!({
            "input":{"rotation":matrix,"vector":vector,"units":"caller-preserved"},"output":{"vector":result},"error":result.is_none()
        })
    });
    result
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
    let result = (|| {
        let [zeta, z, theta] = precession_angles_iau2006(tt_seconds_since_j2000)?;
        let matrix = Mat3::rot_z(z).mul_mat(Mat3::rot_y(-theta)).mul_mat(Mat3::rot_z(zeta)).m;
        if matrix.iter().flatten().all(|value| value.is_finite()) { Some(matrix) } else { None }
    })();
    stkcraft_trace::function_result("mathlib::frames::precession_iau2006", || {
        json!({
            "input": {"tt_seconds_since_j2000": tt_seconds_since_j2000, "time_scale": "TT"},
            "output": result.map(|matrix| json!({"from": "mean_j2000", "to": "mean_of_date", "matrix_row_major": matrix})),
            "error_class": result.is_none().then(|| tt_error_class(tt_seconds_since_j2000).unwrap_or("non_finite_result")),
        })
    });
    result
}

/// IAU 2006 mean obliquity of the ecliptic in radians for Julian centuries of TT since J2000.0
/// (Capitaine, Wallace & Chapront 2003, eq. 39). This is the single implementation; `stkcraft-frames`
/// calls it. The argument is centuries, unlike precession angles which take TT seconds.
pub fn mean_obliquity_iau2006(julian_centuries_tt: f64) -> f64 {
    let t = julian_centuries_tt;
    let arcsec =
        84_381.406 - 46.836_769 * t - 0.000_183_1 * t * t + 0.002_003_40 * t.powi(3) - 0.000_000_576 * t.powi(4) - 0.000_000_043_4 * t.powi(5);
    let value = arcsec * ARCSEC_TO_RAD;
    stkcraft_trace::function_result(
        "mathlib::frames::mean_obliquity_iau2006",
        || json!({"input":{"tt_centuries_from_j2000":t,"model":"P03"},"output":{"mean_obliquity_rad":value},"error":!value.is_finite()}),
    );
    value
}

/// Frame bias from the ICRF to the mean equator and equinox of J2000.0 (IERS Conventions 2010,
/// sec. 5.4.4): R1(-deps_b) R2(dpsi_b sin eps_0) R3(dalpha_0) with frame rotations. This is the single
/// implementation used by `stkcraft-frames`. No time argument is applied.
pub fn frame_bias_icrf_to_j2000() -> Matrix3 {
    let dpsi = FRAME_BIAS_DPSI_ARCSEC * ARCSEC_TO_RAD;
    let deps = FRAME_BIAS_DEPS_ARCSEC * ARCSEC_TO_RAD;
    let dra = FRAME_BIAS_DRA_ARCSEC * ARCSEC_TO_RAD;
    let eps0 = J2000_OBLIQUITY_ARCSEC * ARCSEC_TO_RAD;
    let matrix = Mat3::rot_x(deps).mul_mat(Mat3::rot_y(-dpsi * eps0.sin())).mul_mat(Mat3::rot_z(-dra)).m;
    stkcraft_trace::function_result("mathlib::frames::frame_bias_icrf_to_j2000", || {
        json!({"input":{"model":"IERS frame bias","from":"ICRF","to":"mean_j2000","dpsi_deps_dra_eps0_rad":[dpsi,deps,dra,eps0]},
            "output":{"matrix_row_major":matrix}})
    });
    matrix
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
/// single implementation used by `teme_to_icrf` and by `stkcraft-frames` (TEME and GAST).
/// Only the classical principal term is included. No complementary terms.
pub fn equation_of_equinoxes(delta_psi_rad: f64, julian_centuries_tt: f64) -> f64 {
    let value = delta_psi_rad * mean_obliquity_iau2006(julian_centuries_tt).cos();
    stkcraft_trace::function_result("mathlib::frames::equation_of_equinoxes", || {
        json!({"input":{"tt_centuries_from_j2000":julian_centuries_tt,"delta_psi_rad":delta_psi_rad,"model":"principal_p03"},
            "output":{"principal_rad":value},"error":!value.is_finite()})
    });
    value
}

/// The source axes are supplied once, in km, to both GeoCalc operations.
const WGS84_AXES: [f64; 3] = [WGS84_A_KM, WGS84_A_KM, WGS84_A_KM * (1. - WGS84_F)];

/// Geodetic latitude and east-positive longitude (rad), signed normal height (km).
/// Caller supplies equatorial and polar radii (km) in the owner's fixed axes.
pub fn spheroid_to_fixed(lat_rad: f64, lon_rad: f64, height_km: f64, equatorial_km: f64, polar_km: f64) -> Option<[f64; 3]> {
    let result = (|| {
        let (a, b) = (equatorial_km, polar_km);
        if ![lon_rad, height_km, a, b].into_iter().all(f64::is_finite)
            || !(-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(&lat_rad)
            || b <= 0.
            || b > a
            || 1. - b / a >= 1.
        {
            // The provider reconstructs the polar radius from flattening. A rounded
            // flattening of one would erase the pole instead of describing a spheroid.
            return None;
        }
        stkcraft_modules::geometry::planetodetic_to_rectangular(lat_rad, lon_rad, height_km, [a, a, b])
            .ok()
            .filter(|xyz| xyz.iter().all(|v| v.is_finite()))
    })();
    stkcraft_trace::function_result("mathlib::frames::spheroid_to_fixed", || {
        json!({"input":{"radii_km":[equatorial_km,polar_km],"lat_rad":lat_rad,"east_lon_rad":lon_rad,"height_km":height_km,
            "frame":"bodyfixed","source":"stkcraft-geocalc"},"output":{"xyz_km":result},"error":result.is_none()})
    });
    result
}

/// WGS84 geodetic latitude/longitude/height to Earth-centered Earth-fixed coordinates.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Option<[f64; 3]> {
    let [a, _, b] = WGS84_AXES;
    let result = spheroid_to_fixed(lat_rad, lon_rad, height_km, a, b);
    stkcraft_trace::function_result("mathlib::frames::geodetic_to_ecef", || {
        json!({
            "input":{"lat_rad":lat_rad,"lon_rad":lon_rad,"height_km":height_km,"datum":"WGS84","source":"stkcraft-geocalc"},
            "output":{"ecef_km":result},"error":result.is_none()
        })
    });
    result
}

/// WGS84 ECEF km to geodetic latitude/longitude (rad) and height (km).
/// Only regular normals with h > -N(1-e²) are accepted. On the polar axis
/// longitude is a zero convention. GeoCalc supplies the nearest surface point.
pub fn ecef_to_geodetic(x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
    use stkcraft_modules::geometry::{CoordinateSystem, to_coordinates};
    let result = (|| {
        let p = x.hypot(y);
        let e2 = WGS84_F * (2.0 - WGS84_F);
        // A nearest-point solver may choose either foot on the equatorial
        // fold. Reject the entire ambiguous branch before that choice.
        if !p.is_finite() || !z.is_finite() || (z == 0. && p <= WGS84_A_KM * e2) {
            return None;
        }
        // Provider output is longitude first. No longitude exists at a pole.
        let [lon, lat, h] = to_coordinates([x, y, z], CoordinateSystem::Geodetic, Some(WGS84_AXES), 399).ok()?;
        let scale = (1. - e2 * lat.sin().powi(2)).sqrt();
        let regular = h > -WGS84_A_KM * (1. - e2) / scale;
        (lat.is_finite() && lon.is_finite() && h.is_finite() && regular).then_some([lat, if p == 0. { 0. } else { lon }, h])
    })();
    stkcraft_trace::function_result(
        "mathlib::frames::ecef_to_geodetic",
        || json!({"input":{"ecef_km":[x,y,z],"datum":"WGS84","source":"stkcraft-geocalc"},"output":{"lat_lon_rad_height_km":result},"error":result.is_none()}),
    );
    result
}

/// Angular rates in rad/s, speeds in km/s and angles in radians. The
/// heading uses the horizontal velocity at altitude, clockwise from north.
#[derive(Debug, Clone, Copy)]
pub struct GeodeticMotion {
    pub latitude_rate: Option<f64>,
    pub longitude_rate: Option<f64>,
    pub height_rate: f64,
    pub azimuth: Option<f64>,
    pub elevation: Option<f64>,
    pub horizontal_speed: f64,
    pub speed: f64,
    pub subpoint_speed: f64,
    /// Geocentric latitude (radians) and distance from the origin (km)
    /// of the foot of the surface normal, evaluated at zero height.
    pub centric_latitude: f64,
    pub subpoint_radius: f64,
}

/// Differentiate EPSG method 9602 in the local geodetic ENU basis.
/// At a pole the basis is arbitrary. Only basis-independent values survive.
pub fn geodetic_motion(lat_rad: f64, height_km: f64, enu_km_s: [f64; 3]) -> Option<GeodeticMotion> {
    let result = (|| {
        let [east, north, up] = enu_km_s;
        let e2 = WGS84_F * (2. - WGS84_F);
        // Stay outside the folded inner normal coordinates of the ellipsoid.
        if !(-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(&lat_rad)
            || !height_km.is_finite()
            || height_km <= -WGS84_A_KM * (1. - e2)
            || enu_km_s.iter().any(|v| !v.is_finite())
        {
            return None;
        }
        let (s, c) = lat_rad.sin_cos();
        let q = 1. - e2 * s * s;
        let n = WGS84_A_KM / q.sqrt();
        let m = n * (1. - e2) / q;
        use stkcraft_modules::horizontal::{Vector, resolve};
        let direction = resolve(Vector::FixedVelocityKmPerSecond(enu_km_s))?;
        let lat_rate = north / (m + height_km);
        let east_rate = east / (n + height_km);
        // M*dphi and N*cos(phi)*dlambda are the horizontal components
        // at zero height. Cancel cos(phi) before computing their norm.
        let subpoint_speed = (m * lat_rate).hypot(n * east_rate);
        let oriented = c.abs() > 64. * f64::EPSILON;
        let lon_rate = if oriented { Some(east_rate / c) } else { None };
        if !subpoint_speed.is_finite() || lon_rate.is_some_and(|v| !v.is_finite()) {
            return None;
        }
        Some(GeodeticMotion {
            latitude_rate: oriented.then_some(lat_rate),
            longitude_rate: lon_rate,
            height_rate: up,
            azimuth: direction.azimuth_rad.filter(|_| oriented),
            elevation: direction.elevation_rad,
            horizontal_speed: direction.horizontal,
            speed: direction.magnitude,
            subpoint_speed,
            centric_latitude: ((1. - e2) * s).atan2(c),
            subpoint_radius: n * c.hypot((1. - e2) * s),
        })
    })();
    stkcraft_trace::function_result("mathlib::frames::geodetic_motion", || {
        json!({
            "input":{"lat_rad":lat_rad,"height_km":height_km,"enu_km_s":enu_km_s,"datum":"WGS84","time_scale":"TAI"},
            "output":result.map(|v|json!({"angular_rad_s":[v.latitude_rate,v.longitude_rate],"height_km_s":v.height_rate,
            "heading_rad":[v.azimuth,v.elevation],"horizontal_km_s":v.horizontal_speed,"speed_km_s":v.speed,"subpoint_km_s":v.subpoint_speed,"centric_lat_rad":v.centric_latitude,"subpoint_radius_km":v.subpoint_radius})),
            "error":result.is_none()
        })
    });
    result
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
    let result = (|| {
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
        let nutation = Mat3::rot_x(eps_a + deps).mul_mat(Mat3::rot_z(dpsi)).mul_mat(Mat3::rot_x(-eps_a));
        let ee = equation_of_equinoxes(dpsi, tt_seconds_since_j2000 / SECONDS_PER_JULIAN_CENTURY);
        let icrf_to_tod = nutation.mul_mat(Mat3 { m: precession }).mul_mat(Mat3 { m: frame_bias_icrf_to_j2000() });
        let matrix = icrf_to_tod.transpose().mul_mat(Mat3::rot_z(ee)).m;
        let position = transform(&matrix, [state[0], state[1], state[2]]).ok_or("non_finite_result")?;
        let velocity = transform(&matrix, [state[3], state[4], state[5]]).ok_or("non_finite_result")?;
        Ok([position[0], position[1], position[2], velocity[0], velocity[1], velocity[2]])
    })();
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

/// Compose two scalar-last unit quaternions (q1 after q2) and normalize the result.
pub fn compose(q1: Quaternion, q2: Quaternion) -> Option<Quaternion> {
    let result = (|| {
        if q1.iter().chain(q2.iter()).any(|value| !value.is_finite()) {
            return None;
        }
        // Preserve the scalar-last API and its normalization order at this boundary.
        let [x, y, z, w] = q1;
        let left = Quat { x, y, z, w };
        let [x, y, z, w] = q2;
        let product = left.mul_quat(Quat { x, y, z, w });
        let raw = [product.x, product.y, product.z, product.w];
        let norm = raw.iter().map(|value| value * value).sum::<f64>().sqrt();
        if !norm.is_finite() || norm < 1.0e-15 {
            return None;
        }
        Some(raw.map(|v| v / norm))
    })();
    stkcraft_trace::function_result("mathlib::frames::compose", || {
        json!({
            "input":{"left_xyzw":q1,"right_xyzw":q2,"source":"stkcraft_math::Quat::mul_quat","units":"dimensionless"},
            "output":{"xyzw":result},"error":result.is_none()
        })
    });
    result
}

/// UT1 days from J2000 noon. Keep the sub-day part separate for velocity
/// calculations. An f64 caller retains only the precision of its argument.
#[derive(Debug, Clone, Copy)]
pub struct Ut1Days {
    pub whole: f64,
    pub fraction: f64,
}

impl From<f64> for Ut1Days {
    fn from(days: f64) -> Self {
        let split = Self { whole: days.trunc(), fraction: days.fract() };
        stkcraft_trace::function_result("mathlib::frames::Ut1Days::from", || {
            json!({
                "input":{"ut1_days_j2000":days},"output":{"whole":split.whole,"fraction":split.fraction}
            })
        });
        split
    }
}

/// CIO-based celestial to terrestrial rotation (IERS Conventions 2010 ch. 5).
/// Return the GCRS to ITRS matrix, ERA and TIO locator s' in radians.
/// Supply X,Y as direction cosines and s in rad at the given TT instant.
/// Polar motion is in arcseconds. No external corrections are inferred.
pub fn cio_rotation(tt_centuries: f64, ut1_days: impl Into<Ut1Days>, xys: [f64; 3], polar_arcsec: [f64; 2]) -> Option<(Matrix3, f64, f64)> {
    let Ut1Days { whole, fraction } = ut1_days.into();
    let result = (|| {
        let [x, y, s] = xys;
        let [xp, yp] = polar_arcsec;
        let r2 = x * x + y * y;
        if !(0.0..1.0).contains(&r2)
            || !s.is_finite()
            || s.abs() > std::f64::consts::PI
            || !(-1.0..=1.0).contains(&tt_centuries)
            || whole.fract() != 0.
            || !(-1.0..=1.0).contains(&fraction)
            || !(-36526.0..=36526.0).contains(&(whole + fraction))
            || polar_arcsec.iter().any(|p| !p.is_finite() || p.abs() > 2.)
        {
            return None;
        }
        let z = (1. - r2).sqrt();
        let a = 1. / (1. + z);
        let base = [[1. - a * x * x, -a * x * y, -x], [-a * x * y, 1. - a * y * y, -y], [x, y, z]];
        // Reduce the slow whole-day term before adding the fast sub-day
        // term. Adding fractional days to a large date loses sub-microseconds.
        let excess = 0.00273781191135448;
        let era = std::f64::consts::TAU * (0.7790572732640 + (excess * whole).fract() + (1. + excess) * fraction).rem_euclid(1.);
        let sp = -47e-6 * tt_centuries * ARCSEC_TO_RAD;
        let polar = Mat3::rot_x(yp * ARCSEC_TO_RAD).mul_mat(Mat3::rot_y(xp * ARCSEC_TO_RAD));
        Some((polar.mul_mat(Mat3::rot_z(-(sp + era - s))).mul_mat(Mat3 { m: base }).m, era, sp))
    })();
    stkcraft_trace::function_result("mathlib::frames::cio_rotation", || {
        json!({
        "input":{"tt_centuries_j2000":tt_centuries,"ut1_whole_days_j2000":whole,"ut1_fraction_days":fraction,"cip_xy":[xys[0],xys[1]],"cio_locator_rad":xys[2],"xp_yp_arcsec":polar_arcsec},
        "output":result.map(|(m,e,s)|json!({"gcrs_to_itrs":m,"era_rad":e,"tio_rad":s})),"error":result.is_none()})
    });
    result
}

#[test]
fn cio_rotation_matches_earth_attitude_cookbook() {
    // IAU SOFA Earth Attitude §5.6, UTC 2007-04-05 noon.
    let tt = (2651. + 65.184 / 86400.) / 36525.;
    let ut1 = 2651. - 0.072073685 / 86400.;
    let xys = [0.000712264729525, 0.000044385248875, -0.002200475 * ARCSEC_TO_RAD];
    let pm = [0.0349282, 0.4833163];
    let (m, era, _) = cio_rotation(tt, ut1, xys, pm).unwrap();
    let (precise, angle, _) = cio_rotation(tt, Ut1Days { whole: 2651., fraction: -0.072073685 / 86400. }, xys, pm).unwrap();
    assert!((angle - 13.318492966097_f64.to_radians()).abs() < 1e-12);
    assert!((precise[0][0] - 0.973104317697536).abs() < 1e-12);
    assert!(cio_rotation(tt, Ut1Days { whole: 2651.5, fraction: 0. }, xys, pm).is_none());
    assert!(cio_rotation(tt, Ut1Days { whole: 2651., fraction: f64::NAN }, xys, pm).is_none());
    assert!((era - 13.318492966097_f64.to_radians()).abs() < 1e-10);
    let expected = [
        [0.973104317697536, 0.230363826239128, -0.000703163481769],
        [-0.230363800456036, 0.973104570632801, 0.000118545368117],
        [0.000711560162594, 0.000046626402444, 0.999999745754024],
    ];
    for (a, b) in m.into_iter().flatten().zip(expected.into_iter().flatten()) {
        assert!((a - b).abs() < 1e-10);
    }
    assert!(cio_rotation(tt, ut1, [1., 0., 0.], pm).is_none());
    assert!(cio_rotation(tt, ut1, xys, [0., f64::NAN]).is_none());
    assert!(cio_rotation(tt, f64::INFINITY, xys, pm).is_none());
    assert!(cio_rotation(2., ut1, xys, pm).is_none());
}

/// Rows map vectors in the primary's geocentric inertial frame to RIC and NTC.
/// These are instantaneous projections. They do not include a transport rate.
pub fn orbital_axes(position_km: [f64; 3], velocity_km_s: [f64; 3]) -> Option<(Matrix3, Matrix3, f64)> {
    let result = (|| {
        // The common nadir basis is (in-track, -cross-track, -radial).
        let [i, minus_c, minus_r] = super::sensor::nadir_axes(position_km, velocity_km_s)?;
        let r = minus_r.map(|x| -x);
        let c = minus_c.map(|x| -x);
        let [vx, vy, vz] = velocity_km_s;
        let speed = vx.hypot(vy).hypot(vz);
        let v = Vec3::new(vx / speed, vy / speed, vz / speed);
        let vec = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        let (vr, vi) = (vec(r).dot(v), vec(i).dot(v));
        let length = vr.hypot(vi);
        if !length.is_normal() || vi <= 0. {
            return None;
        }
        let (u, w) = (vr / length, vi / length);
        let array = |p: Vec3| [p.x, p.y, p.z];
        let n = array(vec(r) * w - vec(i) * u);
        let t = array(vec(r) * u + vec(i) * w);
        Some(([r, i, c], [n, t, c], speed))
    })();
    stkcraft_trace::function_result("mathlib::frames::orbital_axes", || {
        json!({
            "input":{"position_km":position_km,"velocity_km_s":velocity_km_s,"frame":"geocentric_inertial","source":"sensor.pointing.nadir","time_scale":"TAI"},
            "output":result.map(|(r,t,s)|json!({"ric":r,"ntc":t,"speed_km_s":s})),"error":result.is_none().then_some("undefined_orbital_frame")
        })
    });
    result
}

/// Frame entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let entries = vec![
        public_spec(
            "frames.rotation.orbital", "RIC and NTC orbital axes",Domain::Frames,
            r"C=\widehat{r\times v},\,I=C\times R,\,T=\hat v,\,N=T\times C",
            Source::new(SourceKind::Derived,"STK Help, Relative Motion, primary ephemeris and orbital frame definitions. In-plane orthogonal change of basis.")
                .with_url("https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm"),
            &["R","I","C","N","T","r","v"],&[("primaryPosition","km"),("primaryVelocity","km/s")],
            &[("inertialToRic","matrix"),("inertialToNtc","matrix"),("primarySpeed","km/s")],
            "formulas::frames","orbital_axes",&["crate:stkcraft-frames","command:object.relative"],"frames.rotation.orbital.property",
        ).with_assumptions(["One Earth-centered inertial frame at one TAI epoch. Normal magnitudes and the sensor.pointing.nadir angular domain.",
            "Positive transverse speed. Projected inertial velocity differences omit rotation of these axes."]),
        public_spec(
            "frames.rotation.perifocal","Perifocal to reference axes",Domain::Frames,
            r"Q=R_z(\Omega)R_x(i)R_z(\omega)",
            Source::new(SourceKind::Book,"Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, perifocal rotation"),
            &["node","i","periapsis"],&[("node","rad"),("inclination","rad"),("periapsis","rad")],&[("perifocalToInertial","matrix")],
            "formulas::frames","perifocal_to_inertial",&["formulas::orbit::elements_to_state","crate:stkcraft-frames"],"frames.rotation.perifocal.property",
        ).with_assumptions(["Active right-handed Z-X-Z rotations. Column vectors in the orbit plane. Target basis defined by the supplied elements."]),
        public_spec(
            "frames.cio.iers2010",
            "Celestial to terrestrial orientation via the CIO",
            Domain::Frames,
            r"C=R_1(-y_p)R_2(-x_p)R_3(s'+\theta-s)B(X,Y)",
            Source::new(SourceKind::Standard, "IERS Conventions (2010), Technical Note 36, chapter 5, sections 5.2–5.5")
                .with_url("https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf"),
            &["X", "Y", "s", "theta", "xp", "yp", "s_prime", "C"],
            &[("ttSinceJ2000", "Julian centuries"), ("ut1SinceJ2000", "days"), ("X", "1"), ("Y", "1"), ("s", "rad"), ("polarMotion", "arcsec")],
            &[("gcrsToItrs", "matrix"), ("era", "rad"), ("tioLocator", "rad")],
            "formulas::frames",
            "cio_rotation",
            &["crate:stkcraft-frames", "command:eop.at"],
            "frames.cio.iers2010.published",
        )
        .with_assumptions([
            "Same epoch in TT and UT1, within one TT century of J2000.0. Absolute polar motion components at most 2 arcsec.",
            "Unit-sphere northern CIP, X²+Y² < 1. The caller provides the CIO locator and applies any observed pole offsets.",
        ]),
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
            "Low-accuracy nutation (four leading terms)",
            Domain::Frames,
            "\\Delta\\psi = \\sum_{i=1}^{4} a_i \\sin\\phi_i(T),\\quad \\Delta\\varepsilon = \\sum_{i=1}^{4} b_i \\cos\\phi_i(T)",
            Source::new(SourceKind::Book, "Meeus 1998, Astronomical Algorithms (2nd ed.), ch. 22 (low-accuracy nutation)"),
            &["delta_psi", "delta_epsilon", "Omega", "L", "L_prime"],
            &[("tt", "julian centuries")],
            &[("delta_psi", "rad"), ("delta_epsilon", "rad")],
            "formulas::frames",
            "nutation_truncated",
            &["crate:stkcraft-frames", "command:propagate.compute"],
            "frames.nutation.truncated.published",
        ),
        public_spec(
            "frames.geodetic.inverse","WGS84 ECEF to geodetic coordinates",Domain::Frames,
            r"\phi=\operatorname{atan2}(z+e^2N\sin\phi,p),\quad h=p\cos\phi+z\sin\phi-a\sqrt{1-e^2\sin^2\phi}",
            Source::new(SourceKind::Derived,"Resolve the meridian and normal components of EPSG 9602 for WGS84, using the GeoCalc nearest ellipsoid point.").with_url("https://epsg.io/9602-method"),
            &["a","e","N","p","z","phi","h"],&[("ecef","km")],&[("latitude","rad"),("longitude","rad"),("height","km")],
            "formulas::frames","ecef_to_geodetic",&["crate:stkcraft-frames","command:object.subpoint","command:report.preview"],"frames.geodetic.inverse.boundary",
        ).with_assumptions(["p is the equatorial radius of the position vector. Regular branch h > -N(1-e²). Reject the centre, folded equatorial branch, nonfinite input and invalid nearest-point results.",
            "On the polar axis zero longitude is a convention in this helper. Checked subpoint reports omit undefined longitude."]),
        public_spec(
            "frames.precession.angles","P03 equatorial precession angles",Domain::Frames,
            r"(\zeta_A,z_A,\theta_A)=(\pi/648000) \sum_{k=0}^5 c_k T^k",
            Source::new(SourceKind::Paper,"Capitaine, Wallace & Chapront 2003, A&A 412, p. 582, eq. 40").with_doi("10.1051/0004-6361:20031527"),
            &["zeta_A","z_A","theta_A","T"],&[("ttSinceJ2000","s")],&[("zetaA","rad"),("zA","rad"),("thetaA","rad")],
            "formulas::frames","precession_angles_iau2006",&["formulas::frames::precession_iau2006","crate:stkcraft-frames"],"frames.precession.angles.property",
        ).with_assumptions(["TT seconds since J2000. T is the corresponding number of Julian centuries. The input guard of 1e14 s is not an accuracy interval."]),
        public_spec(
            "frames.obliquity.iau2006","P03 mean obliquity",Domain::Frames,
            r"\epsilon_A=(\pi/648000)\sum_{k=0}^5 c_k T^k",
            Source::new(SourceKind::Paper,"Capitaine, Wallace & Chapront 2003, A&A 412, p. 581, eq. 39").with_doi("10.1051/0004-6361:20031527"),
            &["epsilon_A","T"],&[("ttSinceJ2000","Julian centuries")],&[("meanObliquity","rad")],
            "formulas::frames","mean_obliquity_iau2006",&["formulas::frames::equation_of_equinoxes","crate:stkcraft-frames"],"frames.obliquity.iau2006.property",
        ).with_assumptions(["Finite TT Julian centuries from J2000. Callers check time domain and result. Mean ecliptic of date, excluding nutation."]),
        public_spec(
            "frames.equinoxes.principal","Classical equation of the equinoxes, principal term",Domain::Frames,
            r"E_e=\Delta\psi\cos\epsilon_A",
            Source::new(SourceKind::Derived,"Classical term only, IERS Conventions 2010, Technical Note 36, chapter 5. Mean obliquity from P03.").with_url("https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf"),
            &["E_e","delta_psi","epsilon_A"],&[("deltaPsi","rad"),("ttSinceJ2000","Julian centuries")],&[("principalTerm","rad")],
            "formulas::frames","equation_of_equinoxes",&["formulas::frames::teme_to_icrf","crate:stkcraft-frames"],"frames.equinoxes.principal.property",
        ).with_assumptions(["Finite longitude nutation and TT for the same instant. Complementary terms are omitted. This does not describe the CIO path."]),
        public_spec(
            "frames.bias.j2000","Frame bias from ICRF to mean J2000 axes",Domain::Frames,
            r"B=R_1(-\Delta\epsilon_b)R_2(\Delta\psi_b\sin\epsilon_0)R_3(\Delta\alpha_0)",
            Source::new(SourceKind::Standard,"IERS Conventions 2010, Technical Note 36, sec. 5.4.4, frame bias").with_url("https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf"),
            &["B","delta_epsilon_b","delta_psi_b","epsilon_0","delta_alpha_0"],&[],&[("icrfToMeanJ2000","matrix")],
            "formulas::frames","frame_bias_icrf_to_j2000",&["formulas::frames::teme_to_icrf","crate:stkcraft-frames"],"frames.bias.j2000.published",
        ).with_assumptions(["Fixed frame angles. Passive rotations of axes applied to column vectors. No time argument or precession."]),
        public_spec(
            "frames.geodetic.spheroid", "Geodetic site to owner-fixed Cartesian position", Domain::Frames,
            r"q=(b/a)^2,\quad N=a/\sqrt{\cos^2\phi+q\sin^2\phi},\quad r=((N+h)\cos\phi\cos\lambda,(N+h)\cos\phi\sin\lambda,(qN+h)\sin\phi)",
            Source::new(SourceKind::Derived, "EPSG method 9602 forward equations with the chosen body's axes. NAIF GEOREC, Detailed Input and Particulars, positive X toward positive Y.")
                .with_url("https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/georec_c.html"),
            &["a","b","q","N","phi","lambda","h"],
            &[("lat","rad"),("east_lon","rad"),("height","km"),("equatorial_radius","km"),("polar_radius","km")],
            &[("x","km"),("y","km"),("z","km")],
            "formulas::frames","spheroid_to_fixed",
            &["formulas::frames::geodetic_to_ecef","crate:stkcraft-scenario","command:object.state"],
            "frames.geodetic.spheroid.property",
        ).with_assumptions(["Finite inputs, absolute latitude at most pi/2. Sphere or oblate spheroid with 0 < b <= a and representable flattening below one.",
            "Height follows the outward surface normal. Axes are supplied by the host. No terrain or rotation is evaluated."]),
        public_spec(
            "frames.geodetic.wgs84",
            "WGS84 geodetic to ECEF",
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
            "frames.geodetic.motion",
            "WGS84 rates, Earth-fixed velocity heading and subpoint speed",
            Domain::Frames,
            "\\dot\\phi=v_N/(M+h),\\quad\\dot\\lambda=v_E/((N+h)\\cos\\phi),\\quad\\dot h=v_U,\\quad A=\\operatorname{atan2}(v_E,v_N),\\quad E=\\operatorname{atan2}(v_U,\\sqrt{v_E^2+v_N^2}),\\quad v_s=\\sqrt{(M\\dot\\phi)^2+(N\\cos\\phi\\dot\\lambda)^2},\\quad \\phi_c=\\operatorname{atan2}((1-e^2)\\sin\\phi,\\cos\\phi),\\quad r_s=N\\sqrt{\\cos^2\\phi+(1-e^2)^2\\sin^2\\phi}",
            Source::new(SourceKind::Derived,"Differentiate EPSG method 9602 in the WGS84 geodetic east, north and up basis. Project the normal foot to h=0.").with_url("https://epsg.io/9602-method"),
            &["phi","lambda","h","M","N","v_E","v_N","v_U","A","E","v_s"],
            &[("latitude","rad"),("height","km"),("velocity_enu","km/s")],
            &[("latitude_rate","rad/s"),("longitude_rate","rad/s"),("height_rate","km/s"),("azimuth","rad"),("elevation","rad"),("horizontal_speed","km/s"),("speed","km/s"),("subpoint_speed","km/s"),("centric_latitude","rad"),("subpoint_radius","km")],
            "formulas::frames","geodetic_motion",
            &["crate:stkcraft-frames","command:object.subpoint","command:report.preview","command:report.generate"],
            "frames.geodetic.motion.boundary",
        ).with_assumptions(["WGS84, ITRF velocity per TAI second, geodetic latitude within +/- pi/2 and height above -a(1-e^2).",
            "Angular rates and azimuth are undefined on the axis. Vertical motion has no azimuth and zero velocity has no elevation."]),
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
            stkcraft_modules::LOCAL_AXES_FORMULA,
            "Local east, north and up basis",
            Domain::Frames,
            "E=(-\\sin\\lambda,\\cos\\lambda,0),\\ U=(\\cos\\phi\\cos\\lambda,\\cos\\phi\\sin\\lambda,\\sin\\phi),\\ N=U\\times E",
            Source::new(SourceKind::Standard, "IOGP Guidance Note 7-2, EPSG method 9836, geocentric to topocentric conversion")
                .with_url("https://epsg.io/9836-method"),
            &["E","N","U","phi","lambda"], &[("latitude","rad"),("longitude","rad")], &[("body_fixed_to_enu","1")],
            "formulas::frames","enu_matrix",&["crate:stkcraft-frames","crate:stkcraft-ephem"],"frames.rotation.enu.axes",
        ).with_assumptions(["Finite angles specifying the outward normal. East-positive longitude sets the meridian even at a pole.",
            "Rotate displacement vectors only. The caller selects the site and subtracts the origin."]),
        public_spec(
            stkcraft_modules::ATTITUDE_FORMULA,
            "Rotation matrix to a scalar-first unit quaternion",
            Domain::Frames,
            "4w^2=1+\\operatorname{tr}R,\\quad 4q_i^2=1-\\operatorname{tr}R+2R_{ii},\\quad w\\ge0",
            Source::new(SourceKind::Standard, "NAIF SPICE M2Q, Particulars, matrix and quaternion relationship")
                .with_url("https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/m2q_c.html"),
            &["R","w","q"], &[("rotation","1")], &[("wxyz","1")],
            "formulas::frames","rotation_quaternion",&["crate:stkcraft-frames","crate:stkcraft-ephem"],"frames.rotation.quaternion.axes",
        ).with_assumptions(["Proper rotation acting on column vectors. At half turns either axis sign is equivalent.",
            "Unit norm and each reconstructed matrix entry must agree within 64 binary64 epsilons. No continuity guarantee."]),
        public_spec(
            "frames.rotation.compose",
            "Quaternion composition is associative",
            Domain::Frames,
            "(q_1 \\otimes q_2) \\otimes q_3 = q_1 \\otimes (q_2 \\otimes q_3)",
            Source::new(SourceKind::Paper, "Shoemake 1985, Computer Graphics 19(3):245-254, §2").with_doi("10.1145/325165.325242"),
            &["q1", "q2", "q3"],
            &[("q1", "quaternion"), ("q2", "quaternion")],
            &[("q12", "quaternion")],
            "formulas::frames",
            "compose",
            &["crate:stkcraft-frames", "crate:stkcraft-render"],
            "frames.rotation.compose.property",
        ),
    ];
    stkcraft_trace::function_result(
        "mathlib::frames::specs",
        || json!({"input":{},"output":{"ids":entries.iter().map(|entry|&entry.id).collect::<Vec<_>>()}}),
    );
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbital_axes_resolve_signed_inclinations_and_flight_path() {
        for sign in [-1., 1.] {
            let (ric, ntc, speed) = orbital_axes([8., 0., 0.], [3., 4. * sign, 0.]).unwrap();
            assert_eq!(ric, [[1., 0., 0.], [0., sign, 0.], [0., 0., sign]]);
            assert_eq!(speed, 5.);
            assert_eq!(ntc, [[0.8, -0.6 * sign, 0.], [0.6, 0.8 * sign, 0.], [0., 0., sign]]);
        }
        for v in [[0.; 3], [1., 0., 0.], [1., f64::EPSILON, 0.], [0., f64::INFINITY, 0.]] {
            assert!(orbital_axes([1., 0., 0.], v).is_none());
        }
        for (p, v) in [([1., 2., -3.], [-3., 4., 1.]), ([1., 1., 1.], [1., 1., 1. + 1e-9])] {
            let (ric, ntc, _) = orbital_axes(p, v).unwrap();
            assert_eq!(ric[2], ntc[2]);
            for m in [ric, ntc] {
                let [a, b, c] = m.map(|[x, y, z]| Vec3::new(x, y, z));
                assert!((a.cross(b) - c).norm() < 64. * f64::EPSILON);
                assert!((a.dot(b)).abs() < 64. * f64::EPSILON);
                assert!((a.norm() - 1.).abs() < 64. * f64::EPSILON);
                assert!((b.norm() - 1.).abs() < 64. * f64::EPSILON);
            }
        }
    }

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
    fn spheroid_forward_normal_and_limits() {
        // The 4:3 spheroid at this meridian angle has a foot (4,3)/sqrt(2)
        // in the radial/vertical plane. The east direction is another 3:4:5 triangle.
        let angle = 4_f64.atan2(3.);
        for h in [-0.5, 0., 0.5] {
            let xy = 4. * std::f64::consts::FRAC_1_SQRT_2 + 0.6 * h;
            let expected = [0.6 * xy, 0.8 * xy, 3. * std::f64::consts::FRAC_1_SQRT_2 + 0.8 * h];
            let actual = spheroid_to_fixed(angle, angle, h, 4., 3.).unwrap();
            for (a, b) in actual.into_iter().zip(expected) {
                assert!((a - b).abs() < 1e-12);
            }
        }
        let north = spheroid_to_fixed(std::f64::consts::FRAC_PI_2, 0., 1., 10., 10.).unwrap();
        assert!((north[2] - 11.).abs() < 1e-12);
        for (a, b) in [(0., 0.), (1., -1.), (2., 3.), (f64::INFINITY, 1.), (1., f64::NAN), (1., 1e-50)] {
            assert!(spheroid_to_fixed(0., 0., 0., a, b).is_none());
        }
        assert!(spheroid_to_fixed(0., 0., f64::NAN, 4., 3.).is_none());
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
    fn geodetic_provider_preserves_axes_and_rejects_fold() {
        use stkcraft_modules::geometry;
        // EPSG method 9602, North Sea WGS84 control. The published ECEF
        // components are rounded to centimetres. Convert to km before comparison.
        let lat = (53.0_f64 + 48. / 60. + 33.82 / 3600.).to_radians();
        let lon = (2.0_f64 + 7. / 60. + 46.38 / 3600.).to_radians();
        let point = geodetic_to_ecef(lat, lon, 0.073).unwrap();
        for (actual, expected) in point.into_iter().zip([3771.79397, 140.25334, 5124.30435]) {
            assert!((actual - expected).abs() <= 0.000005, "{actual} vs {expected}");
        }
        let a = WGS84_A_KM;
        let axes = [a, a, a * (1. - WGS84_F)];
        let expected = geometry::planetodetic_to_rectangular(lat, lon, 0.073, axes).unwrap();
        assert_eq!(point.map(f64::to_bits), expected.map(f64::to_bits));
        let [l, p, h] = geometry::to_coordinates(point, geometry::CoordinateSystem::Geodetic, Some(axes), 399).unwrap();
        assert_eq!(ecef_to_geodetic(point[0], point[1], point[2]).unwrap().map(f64::to_bits), [p, l, h].map(f64::to_bits));
        let fold = a * WGS84_F * (2. - WGS84_F);
        for x in [0., 1., 40., fold] {
            assert!(ecef_to_geodetic(x, 0., 0.).is_none());
        }
        assert!(ecef_to_geodetic(43., 0., 0.).is_some());
        assert!(geodetic_to_ecef(2., 0., 0.).is_none());
        assert!(geodetic_to_ecef(0., f64::NAN, 0.).is_none());
    }

    #[test]
    fn geodetic_inverse_branch() {
        let a = WGS84_A_KM;
        let b = a * (1. - WGS84_F);
        // The two closest feet are mirror images inside the equatorial fold.
        // The equatorial stationary point has a strictly greater distance.
        let fold = a - b * b / a;
        let p = 0.5 * fold;
        let x = a * p / fold;
        let z = b * (1. - (x / a).powi(2)).sqrt();
        assert!((p - x).hypot(z) < a - p && (p - x).hypot(z) == (p - x).hypot(-z));
        assert!(ecef_to_geodetic(p, 0., 0.).is_none());
        assert!(ecef_to_geodetic(0., 0., 0.).is_none());
        for sign in [-1., 1.] {
            let [lat, lon, height] = ecef_to_geodetic(0., 0., sign * b).unwrap();
            assert_eq!((lat, lon), (sign * std::f64::consts::FRAC_PI_2, 0.));
            assert!(height.abs() < 1e-9);
            let [lat, _, height] = ecef_to_geodetic(0., sign * (a - 1.), 0.).unwrap();
            assert_eq!(lat, 0.);
            assert!((height + 1.).abs() < 1e-9);
        }
        assert!(ecef_to_geodetic(f64::MAX, f64::MAX, 1.).is_none());
    }

    #[test]
    fn p03_checks_exact_decimal_coefficients_at_integral_centuries() {
        // P03 eqs. 39 and 40. Use integer coefficients in 10^-10 arcsec
        // and evaluate independently of the floating-point power expansion.
        let polynomials: [[i64; 6]; 4] = [
            [26_505_450_000, 23_060_832_270_000, 2_988_499_000, 180_182_800, -59_710, -3173],
            [-26_505_450_000, 23_060_771_810_000, 10_927_348_000, 182_683_700, -285_960, -2904],
            [0, 20_041_919_030_000, -4_294_934_000, -418_226_400, -70_890, -1274],
            [843_814_060_000_000, -468_367_690_000, -1_831_000, 20_034_000, -5760, -434],
        ];
        for t in -2..=2 {
            let expected = polynomials.map(|coefficients| {
                let sum = coefficients.iter().rev().fold(0_i64, |v, c| v * i64::from(t) + c);
                (sum as f64 / 3.6e13).to_radians()
            });
            let centuries = f64::from(t);
            let [a, b, c] = precession_angles_iau2006(centuries * 36525. * 86400.).unwrap();
            let eps = mean_obliquity_iau2006(centuries);
            for (value, reference) in [a, b, c, eps].into_iter().zip(expected) {
                assert!((value - reference).abs() <= 2e-16);
            }
            // The principal term projects the small longitude displacement.
            for dpsi in [-ARCSEC, 0., ARCSEC] {
                let projected = equation_of_equinoxes(dpsi, centuries);
                let expected_projection = dpsi * (std::f64::consts::FRAC_PI_2 - expected[3]).sin();
                assert!((projected - expected_projection).abs() <= 2e-21);
            }
        }
        assert!(mean_obliquity_iau2006(f64::NAN).is_nan());
        assert!(equation_of_equinoxes(f64::NAN, 0.).is_nan());
        assert!(precession_angles_iau2006(f64::INFINITY).is_none());
    }

    #[test]
    fn geodetic_motion_boundary() {
        // Exact equator identities of the WGS84 ellipsoid.
        let a = WGS84_A_KM;
        let m = a * (1. - WGS84_F).powi(2);
        let east = geodetic_motion(0., a, [1., 0., 0.]).expect("east");
        assert_eq!(east.centric_latitude, 0.);
        assert_eq!(east.subpoint_radius, a);
        assert_eq!(east.longitude_rate, Some(0.5 / a));
        assert_eq!(east.azimuth, Some(std::f64::consts::FRAC_PI_2));
        assert!(close(east.subpoint_speed, 0.5, 1e-12));
        let north = geodetic_motion(0., 0., [0., 1., 0.]).expect("north");
        assert!(close(north.latitude_rate.expect("rate"), 1. / m, 1e-12));
        assert_eq!(north.azimuth, Some(0.));
        let up = geodetic_motion(0., 0., [0., 0., 1.]).expect("up");
        assert_eq!(up.elevation, Some(std::f64::consts::FRAC_PI_2));
        assert!(up.azimuth.is_none());
        let pole = geodetic_motion(std::f64::consts::FRAC_PI_2, 0., [1., 0., 0.]).expect("pole");
        assert!(close(pole.subpoint_radius, a * (1. - WGS84_F), 1e-9));
        assert!(pole.latitude_rate.is_none() && pole.longitude_rate.is_none() && pole.azimuth.is_none());
        assert!(geodetic_motion(0., 0., [0.; 3]).expect("fixed").elevation.is_none());
        assert!(geodetic_motion(0., -a, [0.; 3]).is_none());
        assert!(geodetic_motion(0., 0., [f64::NAN; 3]).is_none());
        assert!(geodetic_motion(0., 0., [f64::MAX; 3]).is_none());
        assert!(ecef_to_geodetic(0., 0., 0.).is_none());
        assert!(ecef_to_geodetic(f64::NAN, 0., 0.).is_none());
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
        let rbp = Mat3 { m: precession_iau2006(tt).expect("precession") }.mul_mat(Mat3 { m: PUBLISHED_RB }).m;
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
        fn trace_rotation_inputs_and_rejections() {
            let rows = traces("mathlib::frames::compose", || {
                let x = [1., 0., 0., 0.];
                let y = [0., 1., 0., 0.];
                assert_eq!(compose(x, y), Some([0., 0., 1., 0.]));
                assert_eq!(compose(y, x), Some([0., 0., -1., 0.]));
                assert!(compose([f64::NAN; 4], y).is_none());
            });
            assert_eq!(rows[0]["output"]["xyzw"], json!([0., 0., 1., 0.]));
            assert_eq!(rows[2]["error"], true);
            let rows = traces("mathlib::frames::rotation_quaternion", || {
                assert_eq!(rotation_quaternion(Mat3::IDENTITY), Some(Quat::IDENTITY));
                assert!(rotation_quaternion(Mat3 { m: [[0.; 3]; 3] }).is_none());
            });
            assert_eq!(rows[0]["input"]["formula"], stkcraft_modules::ATTITUDE_FORMULA);
            assert_eq!(rows[0]["output"]["wxyz"], json!([1., 0., 0., 0.]));
            assert_eq!(rows[1]["error"], true);
            let rows = traces("mathlib::frames::enu_matrix", || {
                enu_matrix(0., 0.);
                enu_matrix(0., f64::NAN);
            });
            assert_eq!(rows[0]["output"]["to"], "ENU");
            assert_eq!(rows[1]["error"], true);
        }

        #[test]
        fn frame_helpers_record_angle_units_and_undefined_results() {
            let generic = traces("mathlib::frames::spheroid_to_fixed", || {
                spheroid_to_fixed(0., 0., 1., 4., 3.).unwrap();
                assert!(spheroid_to_fixed(0., 0., 1., 3., 4.).is_none());
            });
            assert_eq!(generic[0]["input"]["frame"], "bodyfixed");
            assert_eq!(generic[0]["output"]["xyz_km"][0], 5.);
            assert_eq!(generic[1]["error"], true);
            let forward = traces("mathlib::frames::geodetic_to_ecef", || {
                geodetic_to_ecef(0., 0., 1.).unwrap();
                assert!(geodetic_to_ecef(2., 0., 1.).is_none());
            });
            assert_eq!(forward.len(), 2);
            assert_eq!(forward[0]["input"]["height_km"], 1.);
            assert_eq!(forward[0]["input"]["source"], "stkcraft-geocalc");
            assert_eq!(forward[0]["output"]["ecef_km"][0], WGS84_A_KM + 1.);
            assert_eq!(forward[1]["error"], true);
            assert!(forward[1]["output"]["ecef_km"].is_null());
            let rows = traces("mathlib::frames::ecef_to_geodetic", || {
                ecef_to_geodetic(WGS84_A_KM, 0., 0.).unwrap();
                assert!(ecef_to_geodetic(1., 0., 0.).is_none());
            });
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0]["input"]["datum"], "WGS84");
            assert_eq!(rows[0]["output"]["lat_lon_rad_height_km"][2], 0.);
            assert_eq!(rows[1]["error"], true);
            let rows = traces("mathlib::frames::frame_bias_icrf_to_j2000", || {
                frame_bias_icrf_to_j2000();
            });
            assert_eq!(rows[0]["input"]["from"], "ICRF");
            assert!(rows[0]["output"]["matrix_row_major"][0][0].is_number());
            for (name, key) in [("mean_obliquity_iau2006", "mean_obliquity_rad"), ("equation_of_equinoxes", "principal_rad")] {
                let rows = traces(&format!("mathlib::frames::{name}"), || {
                    equation_of_equinoxes(ARCSEC, 1.);
                    equation_of_equinoxes(ARCSEC, f64::NAN);
                });
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0]["input"]["tt_centuries_from_j2000"], 1.);
                assert!(rows[0]["output"][key].is_number());
                assert_eq!(rows[1]["error"], true);
            }
        }

        #[test]
        fn cio_registration_and_rotation_trace_units_and_outcomes() {
            let registered = traces("mathlib::frames::specs", || {
                let _ = specs();
            });
            assert_eq!(registered.len(), 1);
            assert!(registered[0]["output"]["ids"].as_array().unwrap().iter().any(|s| s == "frames.cio.iers2010"));
            let records = traces("mathlib::frames::cio_rotation", || {
                // SOFA Earth Attitude, UTC 2007-04-05 noon.
                let tt = (2651. + 65.184 / 86400.) / 36525.;
                let ut1 = 2651. - 0.072073685 / 86400.;
                let xys = [0.000712264729525, 0.000044385248875, -0.002200475 * ARCSEC_TO_RAD];
                let polar = [0.0349282, 0.4833163];
                assert!(cio_rotation(tt, ut1, xys, polar).is_some());
                assert!(cio_rotation(tt, f64::NAN, xys, polar).is_none());
            });
            assert_eq!(records.len(), 2);
            assert_eq!(records[0]["input"]["xp_yp_arcsec"][1], 0.4833163);
            assert!(records[0]["output"]["era_rad"].is_number());
            assert_eq!(records[0]["error"], false);
            assert_eq!(records[1]["error"], true);
            assert!(records[1]["output"].is_null());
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
    fn perifocal_axes_follow_node_inclination_and_periapsis() {
        use std::f64::consts::FRAC_PI_2 as q;
        for (angles, input, expected) in [
            ([q, 0., 0.], [1., 0., 0.], [0., 1., 0.]),
            ([0., q, 0.], [0., 1., 0.], [0., 0., 1.]),
            ([q, q, q], [1., 0., 0.], [0., 0., 1.]),
            ([q, q, q], [0., 1., 0.], [0., -1., 0.]),
        ] {
            let [n, i, w] = angles;
            let matrix = perifocal_to_inertial(n, i, w).unwrap();
            let actual = transform(&matrix, input).unwrap();
            assert!(actual.into_iter().zip(expected).all(|(x, y)| (x - y).abs() < 1e-14));
            assert!(transform(&matrix, [f64::NAN; 3]).is_none());
        }
        assert!(perifocal_to_inertial(0., f64::INFINITY, 0.).is_none());
    }

    #[test]
    fn enu_basis_known_directions() {
        use std::f64::consts::FRAC_PI_2;
        for (lat, lon, expected) in [
            (0., 0., [[0., 1., 0.], [0., 0., 1.], [1., 0., 0.]]),
            (FRAC_PI_2, FRAC_PI_2, [[-1., 0., 0.], [0., -1., 0.], [0., 0., 1.]]),
            (-FRAC_PI_2, 0., [[0., 1., 0.], [1., 0., 0.], [0., 0., -1.]]),
        ] {
            for (v, reference) in enu_matrix(lat, lon).m.into_iter().flatten().zip(expected.into_iter().flatten()) {
                assert!((v - reference).abs() <= 1e-15);
            }
        }
    }

    #[test]
    fn rotation_quaternion_axes_and_rejection() {
        for ([a, b, c], expected) in [
            ([1., 1., 1.], [1., 0., 0., 0.]),
            ([1., -1., -1.], [0., 1., 0., 0.]),
            ([-1., 1., -1.], [0., 0., 1., 0.]),
            ([-1., -1., 1.], [0., 0., 0., 1.]),
        ] {
            let q = rotation_quaternion(Mat3 { m: [[a, 0., 0.], [0., b, 0.], [0., 0., c]] }).unwrap();
            assert_eq!([q.w, q.x.abs(), q.y.abs(), q.z.abs()], expected);
        }
        for (a, b) in [(f64::NAN, 0.), (1., f64::INFINITY), (-1., 0.), (0., 0.), (1., 1e-7), (1. - 128. * f64::EPSILON, 0.)] {
            assert!(rotation_quaternion(Mat3 { m: [[a, b, 0.], [0., 1., 0.], [0., 0., 1.]] }).is_none());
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
