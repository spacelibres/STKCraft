//! Orbit propagation. TLE parsing with range checks, a two-body diagnostic propagator,
//! and a unified SGP4 implementation (see `sgp4.rs`). Bad TLEs return errors, never panic.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod drag;
mod gravity;
mod lunisolar;
pub use lunisolar::{Illumination, earth_lighting};
mod propagator;
mod sgp4;

use stkcraft_math::{Vec3, WGS84_MU_KM3_S2};

pub use drag::{DensityAt, HpopAtmosphere};
pub use propagator::{
    Propagator, State, node_precession_rate_rad_s, propagate, propagate_hpop_from_sources, propagate_hpop_with_atmosphere,
    propagate_hpop_with_orientation, subpoint, tle_epoch_tai,
};
pub use sgp4::{Sgp4, Sgp4Info};
pub use stkcraft_ephem::solar::LunisolarSource;
pub use stkcraft_modules::propagation::{HpopConfig, Integrator, PropagatorKind};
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

/// Derived quantities for the TLE mean-motion diagnostic. These use the
/// host's WGS84 GM and do not represent an SGP4 un-Kozai correction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TleMeanOrbit {
    pub mean_motion_rad_s: f64,
    pub semi_major_axis_km: f64,
    pub period_minutes: f64,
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
    line.get(start..end).ok_or(AstroError::InvalidTle("field out of range"))
}

fn number(line: &str, start: usize, end: usize, what: &'static str) -> Result<f64, AstroError> {
    let value = field(line, start, end)?.trim().parse::<f64>().map_err(|_| AstroError::InvalidTle(what))?;
    if !value.is_finite() {
        return Err(AstroError::InvalidTle(what));
    }
    Ok(value)
}

/// Parse a TLE "implied decimal point" field, e.g. `" 28098-4"` -> 2.8098e-5.
fn implied_decimal(raw: &str) -> Result<f64, AstroError> {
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
}

/// TLE checksum: digits sum plus one per minus sign, modulo 10, over columns 1..68.
pub fn tle_checksum(line: &str) -> Option<u8> {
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
}

fn last_digit(line: &str) -> Option<u8> {
    line.trim_end().as_bytes().last().and_then(|byte| (*byte as char).to_digit(10)).and_then(|digit| u8::try_from(digit).ok())
}

impl Tle {
    /// Lenient parse: validates structure and all orbital ranges, but does not require the
    /// checksum column (synthetic test TLEs are accepted). Use `parse_strict` when the
    /// checksum must be enforced.
    pub fn parse(name: &str, line1: &str, line2: &str) -> Result<Self, AstroError> {
        let result: Result<Self, AstroError> = (|| {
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
            let (epoch_year, epoch_day) =
                stkcraft_time::tle::decode(field(line1, 18, 32)?).ok_or(AstroError::InvalidTle("epoch columns 19-32 or ordinal day"))?;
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
        })();
        stkcraft_trace::function_result("astro::Tle::parse", || {
            stkcraft_trace::json!({
                "input":{"source":"TLE","line_bytes":[line1.len(),line2.len()]},
                "output":{"epoch_year_utc":result.as_ref().ok().map(|t| t.epoch_year),
                    "epoch_day_utc":result.as_ref().ok().map(|t| t.epoch_day)},
                "error":result.is_err()
            })
        });
        result
    }

    /// Strict parse: `parse` plus TLE checksum verification on both lines.
    pub fn parse_strict(name: &str, line1: &str, line2: &str) -> Result<Self, AstroError> {
        let tle = Self::parse(name, line1, line2)?;
        for line in [&tle.line1, &tle.line2] {
            let expected = tle_checksum(line).ok_or(AstroError::InvalidTle("checksum field"))?;
            let actual = last_digit(line).ok_or(AstroError::InvalidTle("checksum column"))?;
            if expected != actual {
                return Err(AstroError::Checksum);
            }
        }
        Ok(tle)
    }

    /// Checked conversion shared by orbit summaries and TLE propagation.
    /// One TLE day here is 86,400 seconds, independent of UTC leap seconds.
    pub fn mean_orbit(&self) -> Result<TleMeanOrbit, AstroError> {
        let result = (|| {
            let n = self.mean_motion_rev_day * std::f64::consts::TAU / 86_400.;
            if !n.is_finite() || n <= 0. {
                return Err(AstroError::InvalidTle("mean motion must be positive and finite"));
            }
            let a = (WGS84_MU_KM3_S2 / (n * n)).cbrt();
            let period = 1_440. / self.mean_motion_rev_day;
            if !a.is_finite() || a <= 0. || !period.is_finite() || period <= 0. {
                return Err(AstroError::Propagation("unrepresentable TLE mean orbit"));
            }
            Ok(TleMeanOrbit { mean_motion_rad_s: n, semi_major_axis_km: a, period_minutes: period })
        })();
        stkcraft_trace::function_result("astro::Tle::mean_orbit", || {
            stkcraft_trace::json!({
                "input":{"source":"TLE","rev_day":self.mean_motion_rev_day,"mu_km3_s2":WGS84_MU_KM3_S2},
                "output":result.as_ref().ok().map(|v|stkcraft_trace::json!({"rad_s":v.mean_motion_rad_s,"a_km":v.semi_major_axis_km,"period_minutes":v.period_minutes})),
                "error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }

    /// Two-body diagnostic in km. Invalid inputs return NaN. Use mean_orbit for errors.
    pub fn semi_major_axis_km(&self) -> f64 {
        let a = self.mean_orbit().map(|v| v.semi_major_axis_km).ok();
        stkcraft_trace::function_result(
            "astro::Tle::semi_major_axis_km",
            || stkcraft_trace::json!({"input":{"source":"TLE","rev_day":self.mean_motion_rev_day},"output":{"km":a},"error":a.is_none()}),
        );
        a.unwrap_or(f64::NAN)
    }

    /// Period corresponding to the supplied mean motion, or NaN on invalid input.
    pub fn period_minutes(&self) -> f64 {
        let period = self.mean_orbit().map(|v| v.period_minutes).ok();
        stkcraft_trace::function_result(
            "astro::Tle::period_minutes",
            || stkcraft_trace::json!({"input":{"source":"TLE","rev_day":self.mean_motion_rev_day},"output":{"minutes":period},"error":period.is_none()}),
        );
        period.unwrap_or(f64::NAN)
    }

    /// Two-body diagnostic in the same TEME axes as propagate(TwoBody).
    /// The historical name does not imply an ICRF transformation.
    pub fn position_eci(&self, minutes: f64) -> Result<Vec3, AstroError> {
        let result = propagate(self, &Propagator::TwoBody, minutes).map(|s| s.position_km);
        stkcraft_trace::function_result("astro::Tle::position_eci", || {
            stkcraft_trace::json!({
                "input":{"source":"TLE","formula":"orbit.twobody.elements","minutes_after_tle_epoch":minutes,
                    "epoch_year":self.epoch_year,"utc_day":self.epoch_day,"rev_day":self.mean_motion_rev_day,
                    "e":self.eccentricity,"mean_deg":self.mean_anomaly_deg,"inclination_deg":self.inclination_deg,
                    "node_deg":self.raan_deg,"periapsis_deg":self.arg_perigee_deg},
                "output":{"frame":"TEME","position_km":result.as_ref().ok().map(|p|[p.x,p.y,p.z])},
                "error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }

    /// Near-Earth SGP4 position (TEME, km) `minutes` after the TLE epoch.
    ///
    /// This compatibility method rejects recovered periods of 225 min or more.
    /// Use [`propagate`] with [`Propagator::Sgp4`] for automatic branch selection.
    ///
    /// Regression cases 00005 and 06251 include multi-day TEME reference
    /// vectors. Agreement with a reference implementation is not orbit accuracy.
    pub fn sgp4_position_eci(&self, minutes: f64) -> Result<Vec3, AstroError> {
        sgp4::Sgp4::from_tle(self)?.position_km(minutes)
    }
}

#[cfg(test)]
#[path = "../../../tests/support/trace.rs"]
mod test_trace;

#[cfg(test)]
mod tests {
    use super::*;

    const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";

    // Vallado et al. (2006) SGP4 verification case 00005 (near-Earth).
    const V1: &str = "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753";
    const V2: &str = "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667";

    // Vallado verification inputs SGP4-VER.TLE and TEME states in tforverf.out.
    fn synchronous() -> Tle {
        Tle::parse_strict(
            "24208",
            "1 24208U 96044A   06177.04061740 -.00000094  00000-0  10000-3 0  1600",
            "2 24208   3.8536  80.0121 0026640 311.0977  48.3000  1.00778054 36119",
        )
        .unwrap()
    }

    #[test]
    fn sgp4_vallado_synchronous_inside_and_after_full_steps() {
        check_sgp4_endpoint(synchronous(), 120., [-14289.19940414, 39469.05530051, 1428.62838591, -2.893205245, -1.045447840, 0.179634249]);
        check_sgp4_endpoint(synchronous(), 1440., [5501.08137100, 41590.27784405, 138.32522930, -3.050691874, 0.409203052, 0.207958133]);
    }

    #[test]
    fn sgp4_vallado_negative_resonance_remainder() {
        let tle = Tle::parse_strict(
            "09998",
            "1 09998U 74033F   05148.79417928 -.00000112  00000-0  00000+0 0  4480",
            "2 09998   9.4958 313.1750 0270971 327.5225  30.8097  1.16186785 45878",
        )
        .unwrap();
        check_sgp4_endpoint(tle, -1380., [309.25349929, -36960.43090143, -4198.48007670, 3.292429375, -0.002166046, 0.402111628]);
    }

    #[test]
    fn sgp4_vallado_half_day_resonance() {
        let tle = Tle::parse_strict(
            "09880",
            "1 09880U 77021A   06176.56157475  .00000421  00000-0  10000-3 0  9814",
            "2 09880  64.5968 349.3786 7069051 270.0229  16.3320  2.00813614112380",
        )
        .unwrap();
        assert_eq!(Sgp4::from_tle(&tle).unwrap().info().resonance_hours, Some(12));
        check_sgp4_endpoint(tle, 2880., [15500.53445068, -1332.90981042, 3419.72315308, 2.960917974, 1.758331634, 4.813698638]);
    }

    #[test]
    fn sgp4_uses_recovered_motion_at_the_deep_space_boundary() {
        // A synthetic mean motion just above 6.4 rev/day has an uncorrected
        // period below 225 min. At low inclination recovery moves it above.
        let mut t = Tle::parse_strict("boundary", V1, V2).unwrap();
        t.mean_motion_rev_day = 6.4001;
        t.inclination_deg = 2.;
        assert!(t.period_minutes() < 225.);
        assert!(t.sgp4_position_eci(0.).is_err());
        let info = Sgp4::from_tle(&t).unwrap().info();
        assert!(info.recovered_period_minutes >= 225. && info.deep_space && info.resonance_hours.is_none());
        assert!(propagate(&t, &Propagator::Sgp4, 0.).is_ok());
        t.mean_motion_rev_day = 6.3999;
        t.inclination_deg = 90.;
        assert!(t.period_minutes() > 225.);
        let info = Sgp4::from_tle(&t).unwrap().info();
        assert!(info.recovered_period_minutes < 225. && !info.deep_space && info.resonance_hours.is_none());
        assert_eq!(t.sgp4_position_eci(120.).unwrap(), propagate(&t, &Propagator::Sgp4, 120.).unwrap().position_km);
    }

    #[test]
    fn sgp4_prepared_state_is_order_independent_and_observable() {
        let t = synchronous();
        let rows = test_trace::capture(|| {
            let model = Sgp4::from_tle(&t).unwrap();
            assert_eq!(model.info().resonance_hours, Some(24));
            assert!(model.info().deep_space);
            let at = model.state_km(120.).unwrap();
            let earlier = model.state_km(-1380.).unwrap();
            assert_ne!(at, earlier);
            assert_eq!(earlier, propagate(&t, &Propagator::Sgp4, -1380.).unwrap());
            assert_eq!(at, model.state_km(120.).unwrap());
            assert!(model.state_km(f64::NAN).is_err());
            assert!(model.state_km(720. * 10_001.).is_err());
            assert!(t.sgp4_position_eci(0.).is_err());
            assert!(Tle::parse_strict("private", V1, V2).unwrap().sgp4_position_eci(0.).is_ok());
            assert!(Tle::parse("private", &L1.replace("24001", "23366"), L2).is_err());
            let mut invalid = t.clone();
            invalid.epoch_day = f64::NAN;
            assert!(Sgp4::from_tle(&invalid).is_err());
            // 33334 is an error case. Its published output row repeats the
            // preceding orbit, which cannot stand in for a physical state.
            let error_case = Tle::parse(
                "33334",
                "1 33334U 78066F   06174.85818871  .00000620  00000-0  10000-3 0  6809",
                "2 33334  68.4714 236.1303 5602877 123.7484 302.5767  0.00001000 67521",
            )
            .unwrap();
            assert!(matches!(propagate(&error_case, &Propagator::Sgp4, 0.), Err(AstroError::Propagation("invalid deep-space periodic elements"))));
        });
        for name in [
            "astro::Tle::parse",
            "modules::time::julian::ordinal",
            "astro::Sgp4::from_tle",
            "astro::Sgp4::state_km",
            "astro::Sgp4::position_km",
            "astro::sgp4::Deep::new",
            "astro::sgp4::Deep::secular",
            "astro::sgp4::Deep::periodic",
        ] {
            for error in [true, false] {
                assert!(rows.iter().any(|v| v["function"] == name && v["error"] == error), "{name} error={error}");
            }
        }
        for (name, field) in [
            ("astro::sgp4::tle_jd", "jd_utc"),
            ("astro::sgp4::gstime", "gst_rad"),
            ("astro::sgp4::dscom", "solar_phase_rad"),
            ("astro::sgp4::dpper", "node_rad"),
        ] {
            assert!(rows.iter().any(|r| r["function"] == name && r["error"] == false && r["output"][field].is_number()), "{name}");
        }
        assert!(rows.iter().any(|r| r["function"] == "astro::sgp4::dpper" && r["error"] == true));
        assert!(rows.iter().any(|r| r["function"] == "astro::Sgp4::info" && r["output"]["resonance_hours"] == 24));
        assert!(rows.iter().any(|r| r["function"] == "astro::Sgp4::state_km" && r["input"]["frame"] == "TEME" && r["output"]["km_s"].is_array()));
        let log = stkcraft_trace::json!(rows).to_string();
        assert!(!log.contains(&t.line1) && !log.contains(&t.line2) && !log.contains("private"));
    }

    #[test]
    fn sgp4_does_not_treat_an_xp_fit_as_ordinary_elements() {
        // Change only the ephemeris type and checksum of the near-Earth control.
        let mut one = V1.to_owned();
        one.replace_range(62..63, "4");
        let checksum = tle_checksum(&one).unwrap();
        one.replace_range(68..69, &checksum.to_string());
        let xp = Tle::parse_strict("type4", &one, V2).unwrap();
        let rows = test_trace::capture(|| {
            assert!(matches!(Sgp4::from_tle(&xp), Err(AstroError::Propagation("TLE ephemeris type 4 requires SGP4-XP"))));
            assert!(propagate(&xp, &Propagator::Sgp4, 0.).is_err());
            assert!(xp.sgp4_position_eci(0.).is_err());
        });
        assert!(rows.iter().any(|v| v["function"] == "astro::Sgp4::from_tle" && v["input"]["requires_xp"] == true && v["error"] == true));
    }

    #[test]
    fn sgp4_rejects_unintegrated_resonance_tails() {
        for sign in [1., -1.] {
            assert!(propagate(&synchronous(), &Propagator::Sgp4, sign * 720. * 10_001.).is_err());
        }
    }

    #[test]
    fn tle_epoch_checks_the_columns_even_when_the_checksum_matches() {
        let checked = |epoch: &str| {
            assert_eq!(epoch.len(), 14);
            let mut one = V1.to_owned();
            one.replace_range(18..32, epoch);
            let checksum = tle_checksum(&one).unwrap();
            one.replace_range(68..69, &checksum.to_string());
            one
        };
        for field in ["-1179.78495062", "+1179.78495062", "00+79.78495062", "001.79000000e2", "00179.7849506 ", "00179.78 95062", "00  1.0000000+"] {
            let one = checked(field);
            assert!(matches!(Tle::parse_strict("test", &one, V2), Err(AstroError::InvalidTle(_))), "{field}");
            assert!(Tle::parse("test", &one, V2).is_err());
        }
        for (field, year, day) in [
            ("56  1.50000000", 2056, 1.5),
            ("57001.50000000", 1957, 1.5),
            (" 1 01.50000000", 2001, 1.5),
            ("17000.99999999", 2016, 366.99999999),
            ("00000.00000000", 1999, 365.),
        ] {
            let t = Tle::parse_strict("test", &checked(field), V2).unwrap();
            assert_eq!((t.epoch_year, t.epoch_day), (year, day));
            assert_eq!(t.line1.get(18..32), Some(field));
        }
    }

    #[test]
    fn tle_time_trace_reports_each_boundary_without_the_raw_field() {
        let rows = test_trace::capture(|| {
            let mut t = Tle::parse_strict("private", V1, V2).unwrap();
            assert!(tle_epoch_tai(&t).is_ok());
            t.epoch_year = 1960;
            assert!(tle_epoch_tai(&t).is_err());
            assert!(Tle::parse("private", &V1.replace("00179.78495062", "private-epoch!"), V2).is_err());
            let _ = stkcraft_time::tle::contract();
        });
        for name in ["modules::time::tle::decode", "astro::Tle::parse", "time::epoch_from_tle", "astro::propagator::tle_epoch_tai"] {
            for error in [true, false] {
                assert!(rows.iter().any(|v| v["function"] == name && v["error"] == error), "{name} error={error}");
            }
        }
        assert!(
            rows.iter()
                .any(|v| v["function"] == "time::epoch_from_tle" && v["input"]["fraction_ticks"] == 78_495_062 && v["output"]["tai_ns"].is_string())
        );
        assert!(rows.iter().any(|v| v["function"] == "modules::time::tle::contract" && v["output"]["wholeAlgorithmProof"] == false));
        let log = stkcraft_trace::json!(rows).to_string();
        assert!(!log.contains("private") && !log.contains("00179.78495062") && !log.contains(V2));
    }

    #[test]
    fn ordinal_day_is_checked_on_import_and_again_for_edited_elements() {
        let input = |year_day| Tle::parse("test", &L1.replace("24001", year_day), L2);
        assert!(input("23366").is_err());
        assert!(input("57365").is_ok());
        let mut near = input("24366").unwrap();
        assert!(Sgp4::from_tle(&near).is_ok());
        near.epoch_year = 2023;
        assert!(Sgp4::from_tle(&near).is_err());
        let mut deep = synchronous();
        deep.epoch_year = 2023;
        for day in [366., f64::NAN, f64::INFINITY, 0.] {
            deep.epoch_day = day;
            assert!(Sgp4::from_tle(&deep).is_err());
        }
    }

    #[test]
    fn parses_tle() {
        let tle = Tle::parse("ISS", L1, L2).unwrap();
        assert!((tle.inclination_deg - 51.64).abs() < 1e-9);
        assert!((tle.eccentricity - 0.0005).abs() < 1e-12);
    }

    #[test]
    fn parses_bstar_implied_decimal() {
        let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
        assert!((tle.bstar - 2.8098e-5).abs() < 1e-12);
    }

    #[test]
    fn strict_parse_accepts_valid_checksums() {
        assert!(Tle::parse_strict("Vallado 00005", V1, V2).is_ok());
    }

    #[test]
    fn strict_parse_rejects_bad_checksums() {
        assert!(matches!(Tle::parse_strict("ISS", L1, L2), Err(AstroError::Checksum)));
    }

    #[test]
    fn lenient_parse_accepts_synthetic_lines() {
        assert!(Tle::parse("ISS", L1, L2).is_ok());
    }

    #[test]
    fn diagnostic_routes_are_traced_without_raw_tle_lines() {
        let mut tle = Tle::parse("private", V1, V2).unwrap();
        let rows = crate::test_trace::capture(|| {
            for (rev_day, valid) in [(10., true), (0., false)] {
                tle.mean_motion_rev_day = rev_day;
                assert_eq!(tle.semi_major_axis_km().is_finite(), valid);
                assert_eq!(tle.period_minutes().is_finite(), valid);
                assert_eq!(tle.position_eci(0.).is_ok(), valid);
            }
        });
        for name in [
            "astro::Tle::mean_orbit",
            "astro::Tle::semi_major_axis_km",
            "astro::Tle::period_minutes",
            "astro::Tle::position_eci",
            "astro::propagator::base_elements",
        ] {
            let records: Vec<_> = rows.iter().filter(|v| v["function"] == name).collect();
            assert!(records.iter().any(|v| v["input"]["rev_day"] == 10. && v["output"].is_object()), "{name}");
            assert!(records.iter().any(|v| v["input"]["rev_day"] == 0. && (v["error"] == true || v["error"].is_string())), "{name}");
        }
        assert_eq!(rows.iter().filter(|v| v["function"] == "mathlib::orbit::elements_to_state").count(), 1);
        let encoded = stkcraft_trace::json!(rows).to_string();
        assert!(!encoded.contains("private") && !encoded.contains(V1) && !encoded.contains(V2));
    }

    #[test]
    fn diagnostic_position_matches_independent_elliptic_roots() {
        // Synthetic planar elements stress the iteration near periapsis.
        // Bisect the monotone Kepler equation instead of reusing the production solver.
        let mut tle = Tle::parse("planar", V1, V2).unwrap();
        tle.raan_deg = 0.;
        tle.inclination_deg = 0.;
        tle.arg_perigee_deg = 0.;
        let n = tle.mean_motion_rev_day * std::f64::consts::TAU / 86_400.;
        let a = (stkcraft_math::WGS84_MU_KM3_S2 / n.powi(2)).cbrt();
        let mut worst = (0., 0., 0.);
        for e in [0.0, 0.8, 0.95, 0.99, 0.999, 0.9999] {
            tle.eccentricity = e;
            for m_deg in [0.01_f64, 0.1, 1., 2., 3., 5., 8., 10., 15., 20., 60., 120.] {
                tle.mean_anomaly_deg = m_deg;
                let (mut lo, mut hi) = (0.0_f64, std::f64::consts::PI);
                for _ in 0..64 {
                    let mid = (lo + hi) * 0.5;
                    if mid - e * mid.sin() < m_deg.to_radians() {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let expected = Vec3::new(a * (hi.cos() - e), a * (1. - e * e).sqrt() * hi.sin(), 0.);
                let delta = tle.position_eci(0.).unwrap() - expected;
                let error = delta.x.hypot(delta.y).hypot(delta.z) / a;
                assert!(error.is_finite());
                if error > worst.0 {
                    worst = (error, e, m_deg);
                }
            }
        }
        eprintln!("planar grid (relative to a, eccentricity, mean deg) {worst:?}");
        assert!(worst.0 < 2e-12, "{worst:?}");
    }

    #[test]
    fn diagnostic_uses_the_propagated_state_and_rejects_invalid_inputs() {
        let mut tle = Tle::parse("case 00005", V1, V2).unwrap();
        for minutes in [-360., 0., 1_440.] {
            let state = propagate(&tle, &Propagator::TwoBody, minutes).unwrap();
            assert_eq!(tle.position_eci(minutes).unwrap(), state.position_km);
        }
        assert!(tle.position_eci(f64::MAX).is_err());
        assert!(tle.position_eci(f64::NAN).is_err());
        tle.mean_motion_rev_day = 0.;
        assert!(tle.position_eci(0.).is_err());
        tle.mean_motion_rev_day = 10.;
        tle.raan_deg = f64::NAN;
        assert!(tle.position_eci(0.).is_err());
    }

    #[test]
    fn invalid_mean_motion_has_no_fabricated_orbit() {
        let mut tle = Tle::parse("case 00005", V1, V2).unwrap();
        for bad in [0., -1., f64::NAN, f64::INFINITY, f64::MIN_POSITIVE, f64::MAX] {
            tle.mean_motion_rev_day = bad;
            assert!(!tle.semi_major_axis_km().is_finite());
            assert!(!tle.period_minutes().is_finite());
            assert!(propagate(&tle, &Propagator::TwoBody, 0.).is_err());
            assert!(propagate(&tle, &Propagator::Sgp4, 0.).is_err());
        }
        tle.mean_motion_rev_day = 1e-12;
        assert_eq!(tle.period_minutes(), 1_440. / tle.mean_motion_rev_day);
        let n = std::f64::consts::TAU / (60. * tle.period_minutes());
        assert!((tle.semi_major_axis_km().powi(3) * n.powi(2) / stkcraft_math::WGS84_MU_KM3_S2 - 1.).abs() < 1e-14);
    }

    #[test]
    fn position_has_reasonable_radius() {
        let tle = Tle::parse("ISS", L1, L2).unwrap();
        let p = tle.position_eci(0.0).unwrap();
        assert!(p.norm() > 6_000.0);
        assert!(p.norm() < 8_000.0);
    }

    #[test]
    fn sgp4_matches_vallado_00005_at_epoch() {
        let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
        let r = tle.sgp4_position_eci(0.0).unwrap();
        let expected = Vec3::new(7_022.465_292_66, -1_400.082_967_55, 0.039_951_55);
        assert!((r - expected).norm() < 1.0e-6, "r = {r:?}, expected = {expected:?}");
    }

    #[test]
    fn sgp4_matches_vallado_00005_after_six_hours() {
        let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
        let r = tle.sgp4_position_eci(360.0).unwrap();
        let expected = Vec3::new(-7_154.031_202_02, -3_783.176_825_04, -3_536.194_122_94);
        assert!((r - expected).norm() < 1.0e-4, "r = {r:?}, expected = {expected:?}");
    }

    // Vallado et al., AIAA 2006-6753 Rev. 3, Appendices D and E.
    // At epoch the secular drag terms vanish. Exercise both terminal epochs.
    fn check_sgp4_endpoint(tle: Tle, minutes: f64, reference: [f64; 6]) {
        let state = propagate(&tle, &Propagator::Sgp4, minutes).unwrap();
        let (r, v) = (state.position_km, state.velocity_km_s);
        for (i, (actual, expected)) in [r.x, r.y, r.z, v.x, v.y, v.z].into_iter().zip(reference).enumerate() {
            let limit = if i < 3 { 1e-4 } else { 1e-7 };
            assert!((actual - expected).abs() <= limit, "component {i} at {minutes} min: {actual} vs {expected}");
        }
    }

    #[test]
    fn sgp4_vallado_00005_three_days() {
        check_sgp4_endpoint(
            Tle::parse_strict("00005", V1, V2).unwrap(),
            4320.0,
            [-9060.47373569, 4658.70952502, 813.68673153, -2.232832783, -4.11045349, -3.157345433],
        );
    }

    #[test]
    fn sgp4_vallado_06251_two_days() {
        let tle = Tle::parse_strict(
            "06251",
            "1 06251U 62025E   06176.82412014  .00008885  00000-0  12808-3 0  3985",
            "2 06251  58.0579  54.0425 0030035 139.1568 221.1854 15.56387291  6774",
        )
        .unwrap();
        check_sgp4_endpoint(tle, 2880.0, [1159.27802897, 5056.60175495, 4353.49418579, -5.968060341, -2.314790406, 4.230722669]);
    }

    #[test]
    fn sgp4_rejects_non_finite_drag_at_initialization() {
        let mut tle = Tle::parse_strict("00005", V1, V2).unwrap();
        tle.bstar = f64::NAN;
        assert!(matches!(sgp4::Sgp4::from_tle(&tle), Err(AstroError::Propagation("invalid SGP4 drag coefficient"))));
    }

    #[test]
    fn sgp4_rejects_deep_space_tle() {
        let gps = Tle::parse(
            "GPS",
            "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
            "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
        )
        .unwrap();
        assert!(gps.sgp4_position_eci(0.0).is_err());
    }

    #[test]
    fn rejects_short_lines() {
        assert!(Tle::parse("x", "1", "2").is_err());
    }

    #[test]
    fn rejects_non_finite_and_negative_fields() {
        let mut line2 = V2.as_bytes().to_vec();
        line2[8..16].copy_from_slice(format!("{:>8}", "NaN").as_bytes());
        let nan_l2 = String::from_utf8(line2).unwrap();
        assert!(Tle::parse("bad", V1, &nan_l2).is_err());

        let mut line2 = V2.as_bytes().to_vec();
        line2[52..63].copy_from_slice(format!("{:>11}", "-1.0").as_bytes());
        let negative_l2 = String::from_utf8(line2).unwrap();
        assert!(Tle::parse("bad", V1, &negative_l2).is_err());
    }

    #[test]
    fn sgp4_rejects_non_finite_time() {
        let tle = Tle::parse("Vallado 00005", V1, V2).unwrap();
        assert!(tle.sgp4_position_eci(f64::NAN).is_err());
    }
}
