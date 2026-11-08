//! Reference frames. Internal state is ICRF; Earth-fixed rotation is a GMST approximation at M0.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use stkcraft_math::{Mat3, Vec3};
use stkcraft_time::TaiSeconds;

pub const EARTH_ROTATION_RAD_S: f64 = 7.292_115_0e-5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Icrf,
    Ecef,
}

/// Greenwich mean sidereal time (radians) since J2000, linear approximation for M0.
pub fn gmst(t: TaiSeconds) -> f64 {
    let days = t.0 / 86_400.0;
    let turns = 0.779_057_273_7 + 1.002_737_811_911_354_5 * days;
    turns.rem_euclid(1.0) * std::f64::consts::TAU
}

pub fn icrf_to_ecef(p: Vec3, t: TaiSeconds) -> Vec3 {
    Mat3::rot_z(-gmst(t)).mul_vec(p)
}
pub fn ecef_to_icrf(p: Vec3, t: TaiSeconds) -> Vec3 {
    Mat3::rot_z(gmst(t)).mul_vec(p)
}

/// Geodetic latitude/longitude/height (WGS84) to ECEF km.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Vec3 {
    let a = stkcraft_math::WGS84_A_KM;
    let e2 = stkcraft_math::WGS84_F * (2.0 - stkcraft_math::WGS84_F);
    let (slat, clat) = lat_rad.sin_cos();
    let (slon, clon) = lon_rad.sin_cos();
    let n = a / (1.0 - e2 * slat * slat).max(1e-12).sqrt();
    Vec3::new((n + height_km) * clat * clon, (n + height_km) * clat * slon, (n * (1.0 - e2) + height_km) * slat)
}

/// ECEF km to geodetic (lat, lon, height) with bounded iteration (never panics).
pub fn ecef_to_geodetic(p: Vec3) -> (f64, f64, f64) {
    let a = stkcraft_math::WGS84_A_KM;
    let f = stkcraft_math::WGS84_F;
    let e2 = f * (2.0 - f);
    let lon = p.y.atan2(p.x);
    let r = (p.x * p.x + p.y * p.y).max(1e-12).sqrt();
    let mut lat = p.z.atan2(r * (1.0 - e2));
    for _ in 0..8 {
        let slat = lat.sin();
        let n = a / (1.0 - e2 * slat * slat).max(1e-12).sqrt();
        let h = if lat.cos().abs() > 1e-9 { r / lat.cos() - n } else { p.z.abs() - n * (1.0 - e2) };
        let next = (p.z / (1.0 - e2 * n / (n + h).max(1e-12))).atan2(r);
        if (next - lat).abs() < 1e-12 {
            lat = next;
            break;
        }
        lat = next;
    }
    let slat = lat.sin();
    let n = a / (1.0 - e2 * slat * slat).max(1e-12).sqrt();
    let h = r / lat.cos().max(1e-9) - n;
    (lat, lon, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gmst_is_bounded() {
        let g = gmst(TaiSeconds(0.0));
        assert!((0.0..std::f64::consts::TAU).contains(&g));
    }

    #[test]
    fn geodetic_round_trip() {
        let p = geodetic_to_ecef(0.6, 1.2, 0.4);
        let (lat, lon, h) = ecef_to_geodetic(p);
        assert!((lat - 0.6).abs() < 1e-7);
        assert!((lon - 1.2).abs() < 1e-7);
        assert!((h - 0.4).abs() < 1e-3);
    }
}
