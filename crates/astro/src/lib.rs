//! Orbit propagation. TLE parsing with range checks, a two-body diagnostic propagator,
//! and a near-Earth SGP4 implementation (see `sgp4.rs`). Bad TLEs return errors, never panic.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod propagator;
mod sdp4;
mod sgp4;

use stkcraft_math::{DEG, Vec3, WGS84_MU_KM3_S2};

pub use propagator::{HpopConfig, Integrator, Propagator, State, node_precession_rate_rad_s, propagate, subpoint, tle_epoch_tai};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AstroError {
    #[error("TLE is too short or malformed: {0}")]
    InvalidTle(&'static str),
    #[error("TLE checksum mismatch")]
    Checksum,
    #[error("propagation failed: {0}")]
    Propagation(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tle {
    pub name: String,
    pub line1: String,
    pub line2: String,
    pub epoch_year: i32,
    pub epoch_day: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub eccentricity: f64,
    pub arg_perigee_deg: f64,
    pub mean_anomaly_deg: f64,
    pub mean_motion_rev_day: f64,
    pub bstar: f64,
}

fn field(line: &str, start: usize, end: usize) -> Result<&str, AstroError> {
    stkcraft_trace::function(
        "astro::field",
        || serde_json::json!( {"line_length":line.len(),"start":start,"end":end}),
        || line.get(start..end).ok_or(AstroError::InvalidTle("field out of range")),
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","field_length":v.len()}),
            Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
        },
    )
}

fn number(line: &str, start: usize, end: usize, what: &'static str) -> Result<f64, AstroError> {
    stkcraft_trace::function(
        "astro::number",
        || serde_json::json!({"line_length":line.len(),"start":start,"end":end,"field":what}),
        || {
            let value = field(line, start, end)?.trim().parse::<f64>().map_err(|_| AstroError::InvalidTle(what))?;
            if !value.is_finite() {
                return Err(AstroError::InvalidTle(what));
            }
            Ok(value)
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
        },
    )
}

/// Parse a TLE "implied decimal point" field, e.g. `" 28098-4"` -> 2.8098e-5.
fn implied_decimal(raw: &str) -> Result<f64, AstroError> {
    stkcraft_trace::function(
        "astro::implied_decimal",
        || serde_json::json!({"input_length":raw.len()}),
        || {
            let text = raw.trim();
            if text.is_empty() {
                return Err(AstroError::InvalidTle("bstar is empty"));
            }
            if text.contains('.') {
                let value = text.parse::<f64>().map_err(|_| AstroError::InvalidTle("bstar"))?;
                if !value.is_finite() {
                    return Err(AstroError::InvalidTle("bstar"));
                }
                return Ok(value);
            }
            let (sign, rest) = if let Some(rest) = text.strip_prefix('-') {
                (-1.0, rest)
            } else if let Some(rest) = text.strip_prefix('+') {
                (1.0, rest)
            } else {
                (1.0, text)
            };
            let exp_pos = rest.char_indices().skip(1).find(|(_, ch)| *ch == '+' || *ch == '-').map(|(idx, _)| idx);
            let (mantissa_text, exponent_text) = match exp_pos {
                Some(idx) => (rest.get(..idx).ok_or(AstroError::InvalidTle("bstar"))?, rest.get(idx..).ok_or(AstroError::InvalidTle("bstar"))?),
                None => (rest, "+0"),
            };
            let mantissa = mantissa_text.trim().parse::<f64>().map_err(|_| AstroError::InvalidTle("bstar mantissa"))?;
            let exponent = exponent_text.trim().parse::<i32>().map_err(|_| AstroError::InvalidTle("bstar exponent"))?;
            let digits = mantissa_text.chars().filter(char::is_ascii_digit).count();
            let value = sign * mantissa * 10f64.powi(exponent - i32::try_from(digits).map_err(|_| AstroError::InvalidTle("bstar digits"))?);
            if !value.is_finite() {
                return Err(AstroError::InvalidTle("bstar is non-finite"));
            }
            Ok(value)
        },
        |value| match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
        },
    )
}

/// TLE checksum: digits sum plus one per minus sign, modulo 10, over columns 1..68.
pub fn tle_checksum(line: &str) -> Option<u8> {
    stkcraft_trace::function(
        "astro::tle_checksum",
        || serde_json::json!({"line_length":line.len()}),
        || {
            let trimmed = line.trim_end();
            if trimmed.len() < 2 {
                return None;
            }
            let mut sum = 0u32;
            for ch in trimmed.get(..trimmed.len() - 1)?.chars() {
                match ch {
                    '0'..='9' => sum += u32::from(ch) - u32::from('0'),
                    '-' => sum += 1,
                    _ => {}
                }
            }
            u8::try_from(sum % 10).ok()
        },
        |value| serde_json::json!({"checksum":value}),
    )
}

fn last_digit(line: &str) -> Option<u8> {
    stkcraft_trace::function(
        "astro::last_digit",
        || serde_json::json!({"line_length":line.len()}),
        || line.trim_end().as_bytes().last().and_then(|byte| (*byte as char).to_digit(10)).and_then(|digit| u8::try_from(digit).ok()),
        |value| serde_json::json!({"digit":value}),
    )
}

impl Tle {
    /// Lenient parse: validates structure and all orbital ranges, but does not require the
    /// checksum column (synthetic test TLEs are accepted). Use `parse_strict` when the
    /// checksum must be enforced.
    pub fn parse(name: &str, line1: &str, line2: &str) -> Result<Self, AstroError> {
        stkcraft_trace::function(
            "astro::parse",
            || serde_json::json!({"name_length":name.len(),"line1_length":line1.len(),"line2_length":line2.len()}),
            || {
                if line1.len() < 60 || line2.len() < 60 {
                    return Err(AstroError::InvalidTle("line shorter than 60 chars"));
                }
                if !line1.starts_with('1') || !line2.starts_with('2') {
                    return Err(AstroError::InvalidTle("wrong line number"));
                }
                let sat1 = field(line1, 2, 7)?.trim();
                let sat2 = field(line2, 2, 7)?.trim();
                if sat1 != sat2 || sat1.is_empty() {
                    return Err(AstroError::InvalidTle("satellite numbers differ"));
                }
                let year2 = field(line1, 18, 20)?.trim().parse::<i32>().map_err(|_| AstroError::InvalidTle("epoch year"))?;
                let epoch_year = if year2 >= 57 { 1900 + year2 } else { 2000 + year2 };
                let epoch_day = number(line1, 20, 32, "epoch day")?;
                if !(1.0..367.0).contains(&epoch_day) {
                    return Err(AstroError::InvalidTle("epoch day out of range"));
                }
                let inclination_deg = number(line2, 8, 16, "inclination")?;
                if !(0.0..=180.0).contains(&inclination_deg) {
                    return Err(AstroError::InvalidTle("inclination out of range"));
                }
                let raan_deg = number(line2, 17, 25, "raan")?;
                let eccentricity = {
                    let text = format!("0.{}", field(line2, 26, 33)?.trim());
                    let value = text.parse::<f64>().map_err(|_| AstroError::InvalidTle("eccentricity"))?;
                    if !value.is_finite() {
                        return Err(AstroError::InvalidTle("eccentricity"));
                    }
                    value
                };
                let arg_perigee_deg = number(line2, 34, 42, "arg perigee")?;
                let mean_anomaly_deg = number(line2, 43, 51, "mean anomaly")?;
                let mean_motion_rev_day = number(line2, 52, 63, "mean motion")?;
                if !(0.0..1.0).contains(&eccentricity) {
                    return Err(AstroError::InvalidTle("eccentricity out of range"));
                }
                if mean_motion_rev_day <= 0.0 {
                    return Err(AstroError::InvalidTle("mean motion must be positive"));
                }
                if !(0.0..=360.0).contains(&raan_deg) {
                    return Err(AstroError::InvalidTle("raan out of range"));
                }
                if !(0.0..=360.0).contains(&arg_perigee_deg) {
                    return Err(AstroError::InvalidTle("arg perigee out of range"));
                }
                if !(0.0..=360.0).contains(&mean_anomaly_deg) {
                    return Err(AstroError::InvalidTle("mean anomaly out of range"));
                }
                let bstar = implied_decimal(field(line1, 53, 61)?)?;
                Ok(Self {
                    name: name.trim().to_string(),
                    line1: line1.trim_end().to_string(),
                    line2: line2.trim_end().to_string(),
                    epoch_year,
                    epoch_day,
                    inclination_deg,
                    raan_deg,
                    eccentricity,
                    arg_perigee_deg,
                    mean_anomaly_deg,
                    mean_motion_rev_day,
                    bstar,
                })
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","epoch_year":v.epoch_year,"epoch_day":v.epoch_day,"inclination_deg":v.inclination_deg,"raan_deg":v.raan_deg,"eccentricity":v.eccentricity,"arg_perigee_deg":v.arg_perigee_deg,"mean_anomaly_deg":v.mean_anomaly_deg,"mean_motion_rev_day":v.mean_motion_rev_day,"bstar":v.bstar})
                }
                Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
            },
        )
    }

    /// Strict parse: `parse` plus TLE checksum verification on both lines.
    pub fn parse_strict(name: &str, line1: &str, line2: &str) -> Result<Self, AstroError> {
        stkcraft_trace::function(
            "astro::parse_strict",
            || serde_json::json!({"name_length":name.len(),"line1_length":line1.len(),"line2_length":line2.len()}),
            || {
                let tle = Self::parse(name, line1, line2)?;
                for line in [&tle.line1, &tle.line2] {
                    let expected = tle_checksum(line).ok_or(AstroError::InvalidTle("checksum field"))?;
                    let actual = last_digit(line).ok_or(AstroError::InvalidTle("checksum column"))?;
                    if expected != actual {
                        return Err(AstroError::Checksum);
                    }
                }
                Ok(tle)
            },
            |value| match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","epoch_year":v.epoch_year,"epoch_day":v.epoch_day,"inclination_deg":v.inclination_deg,"raan_deg":v.raan_deg,"eccentricity":v.eccentricity,"arg_perigee_deg":v.arg_perigee_deg,"mean_anomaly_deg":v.mean_anomaly_deg,"mean_motion_rev_day":v.mean_motion_rev_day,"bstar":v.bstar})
                }
                Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
            },
        )
    }

    /// Semi-major axis (km) from mean motion (two-body diagnostic only; SGP4 un-Kozai's it).
    pub fn semi_major_axis_km(&self) -> f64 {
        stkcraft_trace::function(
            "astro::semi_major_axis_km",
            || serde_json::json!({"mean_motion_rev_day":self.mean_motion_rev_day}),
            || {
                let n_rad_s = self.mean_motion_rev_day * std::f64::consts::TAU / 86_400.0;
                (WGS84_MU_KM3_S2 / (n_rad_s * n_rad_s).max(1e-30)).cbrt()
            },
            |value| serde_json::json!({"semi_major_axis_km":stkcraft_trace::number(*value)}),
        )
    }

    pub fn period_minutes(&self) -> f64 {
        stkcraft_trace::function(
            "astro::period_minutes",
            || serde_json::json!({"mean_motion_rev_day":self.mean_motion_rev_day}),
            || 1_440.0 / self.mean_motion_rev_day.max(1e-9),
            |value| serde_json::json!({"period_minutes":stkcraft_trace::number(*value)}),
        )
    }

    /// Two-body position (km) `minutes` after the TLE epoch, in the TLE inertial axes.
    /// This is a diagnostic approximation; use `sgp4_position_eci` for SGP4 dynamics.
    pub fn position_eci(&self, minutes: f64) -> Result<Vec3, AstroError> {
        stkcraft_trace::function(
            "astro::position_eci",
            || serde_json::json!({"minutes":stkcraft_trace::number(minutes),"inclination_deg":self.inclination_deg,"raan_deg":self.raan_deg,"eccentricity":self.eccentricity,"arg_perigee_deg":self.arg_perigee_deg,"mean_anomaly_deg":self.mean_anomaly_deg,"mean_motion_rev_day":self.mean_motion_rev_day,"model":"two_body_diagnostic"}),
            || {
                if !minutes.is_finite() {
                    return Err(AstroError::Propagation("propagation time must be finite"));
                }
                let e = self.eccentricity;
                if !(0.0..1.0).contains(&e) {
                    return Err(AstroError::Propagation("eccentricity out of range"));
                }
                let a = self.semi_major_axis_km();
                if !a.is_finite() || a <= 0.0 {
                    return Err(AstroError::Propagation("invalid semi-major axis"));
                }
                let n = self.mean_motion_rev_day * std::f64::consts::TAU / 86_400.0;
                let mean_anomaly = (self.mean_anomaly_deg * DEG + n * minutes * 60.0).rem_euclid(std::f64::consts::TAU);
                let mut ecc_anom = mean_anomaly;
                for _ in 0..50 {
                    let f = ecc_anom - e * ecc_anom.sin() - mean_anomaly;
                    let fp = 1.0 - e * ecc_anom.cos();
                    if fp.abs() < 1e-12 {
                        break;
                    }
                    ecc_anom -= f / fp;
                }
                let (s, c) = ecc_anom.sin_cos();
                let x = a * (c - e);
                let y = a * (1.0 - e * e).max(0.0).sqrt() * s;
                let r = Vec3::new(x, y, 0.0);
                let rot = stkcraft_math::Mat3::rot_z(self.raan_deg * DEG)
                    .mul_mat(stkcraft_math::Mat3::rot_x(self.inclination_deg * DEG))
                    .mul_mat(stkcraft_math::Mat3::rot_z(self.arg_perigee_deg * DEG));
                Ok(rot.mul_vec(r))
            },
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","position_km":[v.x,v.y,v.z]}),
                Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
            },
        )
    }

    /// Near-Earth SGP4 position (TEME, km) `minutes` after the TLE epoch.
    ///
    /// The implementation follows the public SGP4 equations (Vallado et al. 2006); deep-space
    /// (SDP4) TLEs return an error because M0 only covers near-Earth orbits.
    ///
    /// Measured on Vallado verification case 00005 (2026-11-08, debug build): position error
    /// < 1e-6 km at the epoch and ~1.3e-5 km after 6 h; the tests assert 1e-6 km and 1e-4 km.
    /// The requirement scale for this milestone is 1e-3 km.
    pub fn sgp4_position_eci(&self, minutes: f64) -> Result<Vec3, AstroError> {
        stkcraft_trace::function(
            "astro::sgp4_position_eci",
            || serde_json::json!({"minutes":stkcraft_trace::number(minutes),"inclination_deg":self.inclination_deg,"raan_deg":self.raan_deg,"eccentricity":self.eccentricity,"arg_perigee_deg":self.arg_perigee_deg,"mean_anomaly_deg":self.mean_anomaly_deg,"mean_motion_rev_day":self.mean_motion_rev_day,"bstar":self.bstar}),
            || sgp4::Sgp4::from_tle(self)?.position_km(minutes),
            |value| match value {
                Ok(v) => serde_json::json!({"status":"ok","position_km":[v.x,v.y,v.z],"frame":"TEME"}),
                Err(e) => serde_json::json!({"status":"error","error":e.to_string()}),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";

    // Vallado et al. (2006) SGP4 verification case 00005 (near-Earth).
    const V1: &str = "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753";
    const V2: &str = "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667";

    #[test]
    fn parses_tle() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::parses_tle", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("ISS", L1, L2).unwrap();
            assert!((tle.inclination_deg - 51.64).abs() < 1e-9);
            assert!((tle.eccentricity - 0.0005).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn parses_bstar_implied_decimal() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::parses_bstar_implied_decimal", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
            assert!((tle.bstar - 2.8098e-5).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn strict_parse_accepts_valid_checksums() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::strict_parse_accepts_valid_checksums", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(Tle::parse_strict("Vallado 00005", V1, V2).is_ok());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn strict_parse_rejects_bad_checksums() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::strict_parse_rejects_bad_checksums", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(matches!(Tle::parse_strict("ISS", L1, L2), Err(AstroError::Checksum)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn lenient_parse_accepts_synthetic_lines() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::lenient_parse_accepts_synthetic_lines", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(Tle::parse("ISS", L1, L2).is_ok());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn position_has_reasonable_radius() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::position_has_reasonable_radius", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("ISS", L1, L2).unwrap();
            let p = tle.position_eci(0.0).unwrap();
            assert!(p.norm() > 6_000.0);
            assert!(p.norm() < 8_000.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_matches_vallado_00005_at_epoch() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::sgp4_matches_vallado_00005_at_epoch", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
            let r = tle.sgp4_position_eci(0.0).unwrap();
            let expected = Vec3::new(7_022.465_292_66, -1_400.082_967_55, 0.039_951_55);
            assert!((r - expected).norm() < 1.0e-6, "r = {r:?}, expected = {expected:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_matches_vallado_00005_after_six_hours() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::sgp4_matches_vallado_00005_after_six_hours", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
            let r = tle.sgp4_position_eci(360.0).unwrap();
            let expected = Vec3::new(-7_154.031_202_02, -3_783.176_825_04, -3_536.194_122_94);
            assert!((r - expected).norm() < 1.0e-4, "r = {r:?}, expected = {expected:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_rejects_deep_space_tle() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::sgp4_rejects_deep_space_tle", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let gps = Tle::parse(
                "GPS",
                "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
            )
            .unwrap();
            assert!(gps.sgp4_position_eci(0.0).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_short_lines() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::rejects_short_lines", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(Tle::parse("x", "1", "2").is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_non_finite_and_negative_fields() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::rejects_non_finite_and_negative_fields", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut line2 = V2.as_bytes().to_vec();
            line2[8..16].copy_from_slice(format!("{:>8}", "NaN").as_bytes());
            let nan_l2 = String::from_utf8(line2).unwrap();
            assert!(Tle::parse("bad", V1, &nan_l2).is_err());

            let mut line2 = V2.as_bytes().to_vec();
            line2[52..63].copy_from_slice(format!("{:>11}", "-1.0").as_bytes());
            let negative_l2 = String::from_utf8(line2).unwrap();
            assert!(Tle::parse("bad", V1, &negative_l2).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sgp4_rejects_non_finite_time() {
        let __trace = stkcraft_trace::begin("crates::astro::src::lib::sgp4_rejects_non_finite_time", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
            assert!(tle.sgp4_position_eci(f64::NAN).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
