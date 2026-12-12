//! Reference frames and Earth orientation. Internal state is ICRF. M2 adds the IAU 2006
//! precession and a truncated IAU 2000A nutation (arcsecond target), EOP-driven ITRF, TEME,
//! and local NED/ENU helpers. Algorithms are written from public equations; no GPL code copied.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fmt;
use stkcraft_math::{Mat3, Vec3};

/// Rotation from an orbit's perifocal axes into its ICRF-aligned reference axes.
/// Angles are right ascension of ascending node, inclination and argument of periapsis, in radians.
pub fn perifocal_to_icrf(node: f64, inclination: f64, periapsis: f64) -> Mat3 {
    stkcraft_trace::function(
        "frames::perifocal_to_icrf",
        || serde_json::json!({"node_rad":node,"inclination_rad":inclination,"periapsis_rad":periapsis}),
        || Mat3::rot_z(node).mul_mat(Mat3::rot_x(inclination)).mul_mat(Mat3::rot_z(periapsis)),
        |value| serde_json::json!({"matrix":value.m}),
    )
}
use stkcraft_time::{TaiSeconds, tai_minus_utc, utc_date, utc_from_tai};

pub const EARTH_ROTATION_RAD_S: f64 = 7.292_115_0e-5;
pub const J2000_JD: f64 = 2_451_545.0;
/// Julian Date of TaiSeconds(0) (2000-01-01T00:00:00 UTC).
// TaiSeconds zero is 2000-01-01 00:00 UTC, when TAI read 00:00:32.
const JD_AT_TAI_ZERO: f64 = 2_451_544.5 + 32.0 / 86_400.0;
const TAU: f64 = std::f64::consts::TAU;
const ARCSEC_TO_RAD: f64 = std::f64::consts::PI / (180.0 * 3600.0);
/// IAU 2006/2000 frame-bias components, ERFA bi00 / IERS Conventions (2010).
const FRAME_BIAS_DPSI_ARCSEC: f64 = -0.041_775;
const FRAME_BIAS_DEPS_ARCSEC: f64 = -0.006_819_2;
const FRAME_BIAS_DRA_ARCSEC: f64 = -0.014_6;
const J2000_OBLIQUITY_ARCSEC: f64 = 84_381.448;
const TT_MINUS_TAI: f64 = stkcraft_time::TT_MINUS_TAI_SECONDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Icrf,
    J2000,
    Gcrf,
    Ecef,
    Itrf,
    Fixed,
    Tod,
    Mod,
    Teme,
    Ned,
    Enu,
}

impl Frame {
    pub fn parse(text: &str) -> Result<Self, FrameError> {
        let __trace = stkcraft_trace::begin("frames::parse", || serde_json::json!({"text_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let normalized = text.trim().to_ascii_lowercase();
            match normalized.as_str() {
                "icrf" => Ok(Self::Icrf),
                "j2000" => Ok(Self::J2000),
                "gcrf" => Ok(Self::Gcrf),
                "ecef" | "ecf" => Ok(Self::Ecef),
                "itrf" => Ok(Self::Itrf),
                "fixed" => Ok(Self::Fixed),
                "tod" | "trueofdate" => Ok(Self::Tod),
                "mod" | "meanofdate" => Ok(Self::Mod),
                "teme" => Ok(Self::Teme),
                "ned" => Ok(Self::Ned),
                "enu" => Ok(Self::Enu),
                _ => Err(FrameError::UnknownFrame(text.to_string())),
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => serde_json::json!({"status":"ok","frame":v.as_str()}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    pub fn as_str(self) -> &'static str {
        let __trace = stkcraft_trace::begin("frames::as_str", || serde_json::json!({"frame":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::Icrf => "icrf",
            Self::J2000 => "j2000",
            Self::Gcrf => "gcrf",
            Self::Ecef => "ecef",
            Self::Itrf => "itrf",
            Self::Fixed => "fixed",
            Self::Tod => "tod",
            Self::Mod => "mod",
            Self::Teme => "teme",
            Self::Ned => "ned",
            Self::Enu => "enu",
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"frame":value})
        });
        __result
    }

    pub fn is_local(self) -> bool {
        let __trace = stkcraft_trace::begin("frames::is_local", || serde_json::json!({"frame":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| matches!(self, Self::Ned | Self::Enu))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"local":value})
        });
        __result
    }

    pub fn is_earth_fixed(self) -> bool {
        let __trace = stkcraft_trace::begin("frames::is_earth_fixed", || serde_json::json!({"frame":format!("{:?}",self)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| matches!(self, Self::Ecef | Self::Itrf | Self::Fixed))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"earth_fixed":value})
        });
        __result
    }
}

#[derive(Debug)]
pub enum FrameError {
    UnknownFrame(String),
    NonFinite,
    TimeOutOfRange,
    InvalidEop(&'static str),
    MissingObserver,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let __trace = stkcraft_trace::begin(
            "frames::fmt",
            || serde_json::json!({"error_kind":format!("{:?}",std::mem::discriminant(self)),"details_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Self::UnknownFrame(name) => write!(f, "unknown frame {name}"),
            Self::NonFinite => f.write_str("non-finite input"),
            Self::TimeOutOfRange => f.write_str("time is out of range"),
            Self::InvalidEop(what) => write!(f, "invalid EOP value: {what}"),
            Self::MissingObserver => f.write_str("local NED/ENU transform needs an observer site"),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}})
        });
        __result
    }
}

impl std::error::Error for FrameError {}

/// Earth orientation parameters at one instant (all values finite, validated before use).
#[derive(Clone, Debug, PartialEq)]
pub struct Eop {
    pub ut1_minus_utc_s: f64,
    pub xp_arcsec: f64,
    pub yp_arcsec: f64,
    pub source: String,
    pub version: String,
}

impl Default for Eop {
    fn default() -> Self {
        let __trace = stkcraft_trace::begin("frames::default", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { ut1_minus_utc_s: 0.0, xp_arcsec: 0.0, yp_arcsec: 0.0, source: "none".to_string(), version: "0".to_string() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"ut1_minus_utc_s":value.ut1_minus_utc_s,"xp_arcsec":value.xp_arcsec,"yp_arcsec":value.yp_arcsec})
        });
        __result
    }
}

impl Eop {
    pub fn validate(&self) -> Result<(), FrameError> {
        let __trace = stkcraft_trace::begin(
            "frames::validate",
            || serde_json::json!({"ut1_minus_utc_s":stkcraft_trace::number(self.ut1_minus_utc_s),"xp_arcsec":stkcraft_trace::number(self.xp_arcsec),"yp_arcsec":stkcraft_trace::number(self.yp_arcsec),"source_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !self.ut1_minus_utc_s.is_finite() || !self.xp_arcsec.is_finite() || !self.yp_arcsec.is_finite() {
                return Err(FrameError::InvalidEop("non-finite value"));
            }
            if self.ut1_minus_utc_s.abs() > 10.0 {
                return Err(FrameError::InvalidEop("UT1-UTC out of range"));
            }
            if self.xp_arcsec.abs() > 2.0 || self.yp_arcsec.abs() > 2.0 {
                return Err(FrameError::InvalidEop("polar motion out of range"));
            }
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => serde_json::json!({"status":"ok"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Parse a tolerant subset of IERS finals/C04 text. Two line forms are accepted:
    /// YYYY MM DD xp_arcsec yp_arcsec ut1_minus_utc_s, and the finals-like
    /// YY MM DD MJD I|P xp yp ut1. Header/comment lines are skipped; bad values are errors.
    pub fn parse_iers(text: &str) -> Result<Vec<EopEntry>, FrameError> {
        let __trace = stkcraft_trace::begin("frames::parse_iers", || serde_json::json!({"text_bytes":text.len(),"source_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut entries = Vec::new();
            for raw in text.lines() {
                let line = raw.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with("---") || line.starts_with("Year") {
                    continue;
                }
                let tokens: Vec<&str> = line.split_whitespace().collect();
                let entry = if tokens.len() >= 8 && (tokens[4] == "I" || tokens[4] == "P") {
                    let year = parse_year(tokens[0])?;
                    let month = parse_int(tokens[1], "month")?;
                    let day = parse_int(tokens[2], "day")?;
                    let mjd = parse_f64(tokens[3], "MJD")?;
                    let xp = parse_f64(tokens[5], "xp")?;
                    let yp = parse_f64(tokens[6], "yp")?;
                    let ut1 = parse_f64(tokens[7], "UT1-UTC")?;
                    validate_entry(mjd, year, month, day, xp, yp, ut1)?;
                    EopEntry { mjd, xp_arcsec: xp, yp_arcsec: yp, ut1_minus_utc_s: ut1 }
                } else if tokens.len() >= 6 {
                    let year = parse_year(tokens[0])?;
                    let month = parse_int(tokens[1], "month")?;
                    let day = parse_int(tokens[2], "day")?;
                    let xp = parse_f64(tokens[3], "xp")?;
                    let yp = parse_f64(tokens[4], "yp")?;
                    let ut1 = parse_f64(tokens[5], "UT1-UTC")?;
                    let mjd = date_to_mjd(year, month, day)?;
                    validate_entry(mjd, year, month, day, xp, yp, ut1)?;
                    EopEntry { mjd, xp_arcsec: xp, yp_arcsec: yp, ut1_minus_utc_s: ut1 }
                } else {
                    continue;
                };
                entries.push(entry);
            }
            if entries.is_empty() {
                return Err(FrameError::InvalidEop("no EOP entries"));
            }
            Ok(entries)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","entries":v.len(),"prefix":v.iter().take(16).map(|entry|serde_json::json!({"mjd":entry.mjd,"ut1_minus_utc_s":entry.ut1_minus_utc_s,"xp_arcsec":entry.xp_arcsec,"yp_arcsec":entry.yp_arcsec})).collect::<Vec<_>>(),"truncated":v.len()>16})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EopEntry {
    pub mjd: f64,
    pub ut1_minus_utc_s: f64,
    pub xp_arcsec: f64,
    pub yp_arcsec: f64,
}

impl EopEntry {
    pub fn to_eop(self, source: &str, version: &str) -> Eop {
        let __trace = stkcraft_trace::begin(
            "frames::to_eop",
            || serde_json::json!({"mjd":self.mjd,"ut1_minus_utc_s":self.ut1_minus_utc_s,"xp_arcsec":self.xp_arcsec,"yp_arcsec":self.yp_arcsec,"source_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Eop {
            ut1_minus_utc_s: self.ut1_minus_utc_s,
            xp_arcsec: self.xp_arcsec,
            yp_arcsec: self.yp_arcsec,
            source: source.to_string(),
            version: version.to_string(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"ut1_minus_utc_s":value.ut1_minus_utc_s,"xp_arcsec":value.xp_arcsec,"yp_arcsec":value.yp_arcsec})
        });
        __result
    }
}

fn parse_f64(token: &str, what: &'static str) -> Result<f64, FrameError> {
    let __trace = stkcraft_trace::begin("frames::parse_f64", || serde_json::json!({"token_redacted":true,"field":what}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let value = token.parse::<f64>().map_err(|_| FrameError::InvalidEop(what))?;
        if value.is_finite() { Ok(value) } else { Err(FrameError::InvalidEop(what)) }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn parse_int(token: &str, what: &'static str) -> Result<i32, FrameError> {
    let __trace = stkcraft_trace::begin("frames::parse_int", || serde_json::json!({"token_redacted":true,"field":what}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| token.parse::<i32>().map_err(|_| FrameError::InvalidEop(what)))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn parse_year(token: &str) -> Result<i32, FrameError> {
    let __trace = stkcraft_trace::begin("frames::parse_year", || serde_json::json!({"token_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let year = parse_int(token, "year")?;
        Ok(if year < 100 { if year >= 57 { 1900 + year } else { 2000 + year } } else { year })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn date_to_mjd(year: i32, month: i32, day: i32) -> Result<f64, FrameError> {
    let __trace = stkcraft_trace::begin("frames::date_to_mjd", || serde_json::json!({"year":year,"month":month,"day":day}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !(1960..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(FrameError::InvalidEop("date out of range"));
        }
        let month = u32::try_from(month).map_err(|_| FrameError::InvalidEop("month"))?;
        let day = u32::try_from(day).map_err(|_| FrameError::InvalidEop("day"))?;
        let dt = utc_date(year, month, day).map_err(|_| FrameError::InvalidEop("date"))?;
        Ok(dt.timestamp() as f64 / 86_400.0 + 40_587.0)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","value":stkcraft_trace::number(*v)}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

fn validate_entry(mjd: f64, year: i32, month: i32, day: i32, xp: f64, yp: f64, ut1: f64) -> Result<(), FrameError> {
    let __trace = stkcraft_trace::begin(
        "frames::validate_entry",
        || serde_json::json!({"mjd":stkcraft_trace::number(mjd),"year":year,"month":month,"day":day,"xp_arcsec":stkcraft_trace::number(xp),"yp_arcsec":stkcraft_trace::number(yp),"ut1_minus_utc_s":stkcraft_trace::number(ut1)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !(1960..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(FrameError::InvalidEop("date out of range"));
        }
        if !(20_000.0..=100_000.0).contains(&mjd) {
            return Err(FrameError::InvalidEop("MJD out of range"));
        }
        if xp.abs() > 2.0 || yp.abs() > 2.0 {
            return Err(FrameError::InvalidEop("polar motion out of range"));
        }
        if ut1.abs() > 10.0 {
            return Err(FrameError::InvalidEop("UT1-UTC out of range"));
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// UT1 expressed on the TAI seconds scale: UT1 = TAI + (UT1-UTC) - (TAI-UTC).
pub fn tai_ut1(t: TaiSeconds, eop: &Eop) -> Result<TaiSeconds, FrameError> {
    stkcraft_trace::function(
        "frames::tai_ut1",
        || serde_json::json!({"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || {
            eop.validate()?;
            if !t.0.is_finite() {
                return Err(FrameError::NonFinite);
            }
            let dt = utc_from_tai(t).map_err(|_| FrameError::TimeOutOfRange)?;
            let tai_utc = f64::from(tai_minus_utc(dt.timestamp()).map_err(|_| FrameError::TimeOutOfRange)?);
            Ok(TaiSeconds(t.0 - tai_utc + eop.ut1_minus_utc_s))
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","ut1_seconds":v.0}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

// ---------- GMST / GAST ----------

fn gmst_from_jd_ut1(jd_ut1: f64) -> f64 {
    stkcraft_trace::function(
        "frames::gmst_from_jd_ut1",
        || serde_json::json!({"jd_ut1":jd_ut1}),
        || {
            let t = (jd_ut1 - J2000_JD) / 36_525.0;
            let degrees = 280.460_618_37 + 360.985_647_366_29 * (jd_ut1 - J2000_JD) + 0.000_387_933 * t * t - t * t * t / 38_710_000.0;
            degrees.to_radians().rem_euclid(TAU)
        },
        |value| serde_json::json!({"gmst_rad":value}),
    )
}

/// Greenwich mean sidereal time (rad). Kept as a convenience: it treats the TAI value as UT1;
/// prefer gast(t, eop) when EOP is available.
pub fn gmst(t: TaiSeconds) -> f64 {
    stkcraft_trace::function(
        "frames::gmst",
        || serde_json::json!({"tai_seconds":t.0}),
        || gmst_from_jd_ut1(JD_AT_TAI_ZERO + t.0 / 86_400.0),
        |value| serde_json::json!({"gmst_rad":value}),
    )
}

pub fn gast(t: TaiSeconds, eop: &Eop) -> Result<f64, FrameError> {
    stkcraft_trace::function(
        "frames::gast",
        || serde_json::json!({"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || {
            let ut1 = tai_ut1(t, eop)?;
            Ok((gmst_from_jd_ut1(JD_AT_TAI_ZERO + ut1.0 / 86_400.0) + equation_of_equinoxes(t)).rem_euclid(TAU))
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","gast_rad":v}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn centuries_tt(t: TaiSeconds) -> f64 {
    stkcraft_trace::function(
        "frames::centuries_tt",
        || serde_json::json!({"tai_seconds":t.0}),
        || (t.0 + f64::from(stkcraft_time::TAI_EPOCH_OFFSET) + TT_MINUS_TAI - 43_200.0) / (86_400.0 * 36_525.0),
        |value| serde_json::json!({"tt_centuries":value}),
    )
}

fn mean_obliquity_rad(t: TaiSeconds) -> f64 {
    stkcraft_trace::function(
        "frames::mean_obliquity_rad",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let tc = centuries_tt(t);
            let arcsec = 84_381.406 - 46.836_769 * tc - 0.000_183_1 * tc * tc + 0.002_003_40 * tc.powi(3) - 0.000_000_576 * tc.powi(4);
            arcsec * ARCSEC_TO_RAD
        },
        |value| serde_json::json!({"obliquity_rad":value}),
    )
}

/// Truncated IAU 2000A nutation: returns (delta psi, delta epsilon) in radians.
fn nutation_angles(t: TaiSeconds) -> (f64, f64) {
    stkcraft_trace::function(
        "frames::nutation_angles",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let tc = centuries_tt(t);
            let omega = (125.044_52 - 1_934.136_261 * tc + 0.002_070_8 * tc * tc + tc.powi(3) / 450_000.0).to_radians();
            let l_sun = (280.4665 + 36_000.769_8 * tc).to_radians();
            let l_moon = (218.3165 + 481_267.881_3 * tc).to_radians();
            let dpsi_arcsec = -17.20 * omega.sin() - 1.32 * (2.0 * l_sun).sin() - 0.23 * (2.0 * l_moon).sin() + 0.21 * (2.0 * omega).sin();
            let deps_arcsec = 9.20 * omega.cos() + 0.57 * (2.0 * l_sun).cos() + 0.10 * (2.0 * l_moon).cos() - 0.09 * (2.0 * omega).cos();
            (dpsi_arcsec * ARCSEC_TO_RAD, deps_arcsec * ARCSEC_TO_RAD)
        },
        |value| serde_json::json!({"dpsi_rad":value.0,"deps_rad":value.1}),
    )
}

fn equation_of_equinoxes(t: TaiSeconds) -> f64 {
    stkcraft_trace::function(
        "frames::equation_of_equinoxes",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let (dpsi, _) = nutation_angles(t);
            dpsi * mean_obliquity_rad(t).cos()
        },
        |value| serde_json::json!({"angle_rad":value}),
    )
}

/// Frame bias matrix from GCRS/ICRF to mean equator and equinox of J2000.0.
/// ERFA eraBp00 builds this as Rx(-depsbi) Ry(dpsibi sin eps0) Rz(dra0).
pub fn frame_bias_icrf_to_j2000() -> Mat3 {
    stkcraft_trace::function(
        "frames::frame_bias_icrf_to_j2000",
        || serde_json::json!({}),
        || {
            let dpsibi = FRAME_BIAS_DPSI_ARCSEC * ARCSEC_TO_RAD;
            let depsbi = FRAME_BIAS_DEPS_ARCSEC * ARCSEC_TO_RAD;
            let dra0 = FRAME_BIAS_DRA_ARCSEC * ARCSEC_TO_RAD;
            let eps0 = J2000_OBLIQUITY_ARCSEC * ARCSEC_TO_RAD;
            Mat3::rot_x(-depsbi).mul_mat(Mat3::rot_y(dpsibi * eps0.sin())).mul_mat(Mat3::rot_z(dra0))
        },
        |value| serde_json::json!({"matrix":value.m}),
    )
}

/// Frame bias matrix from mean J2000.0 to GCRS/ICRF (the transpose of the SOFA rb matrix).
pub fn frame_bias_j2000_to_icrf() -> Mat3 {
    stkcraft_trace::function(
        "frames::frame_bias_j2000_to_icrf",
        || serde_json::json!({}),
        || frame_bias_icrf_to_j2000().transpose(),
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn precession_matrix(t: TaiSeconds) -> Mat3 {
    stkcraft_trace::function(
        "frames::precession_matrix",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let tc = centuries_tt(t);
            let zeta =
                (2.650_545 + 2_306.083_227 * tc + 0.298_849_9 * tc * tc + 0.018_018_28 * tc.powi(3) - 0.000_005_971 * tc.powi(4)) * ARCSEC_TO_RAD;
            let z =
                (-2.650_545 + 2_306.077_181 * tc + 1.092_734_8 * tc * tc + 0.018_268_37 * tc.powi(3) - 0.000_028_596 * tc.powi(4)) * ARCSEC_TO_RAD;
            let theta = (2_004.191_903 * tc - 0.429_493_4 * tc * tc - 0.041_822_64 * tc.powi(3) - 0.000_007_089 * tc.powi(4)) * ARCSEC_TO_RAD;
            Mat3::rot_z(-z).mul_mat(Mat3::rot_y(theta)).mul_mat(Mat3::rot_z(-zeta))
        },
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn nutation_matrix(t: TaiSeconds) -> Mat3 {
    stkcraft_trace::function(
        "frames::nutation_matrix",
        || serde_json::json!({"tai_seconds":t.0}),
        || {
            let (dpsi, deps) = nutation_angles(t);
            let eps0 = mean_obliquity_rad(t);
            Mat3::rot_x(-(eps0 + deps)).mul_mat(Mat3::rot_z(-dpsi)).mul_mat(Mat3::rot_x(eps0))
        },
        |value| serde_json::json!({"matrix":value.m}),
    )
}

/// J2000 (equatorial) to true equator/equinox of date.
fn icrf_to_tod_matrix_no_bias(t: TaiSeconds) -> Mat3 {
    stkcraft_trace::function(
        "frames::icrf_to_tod_matrix_no_bias",
        || serde_json::json!({"tai_seconds":t.0}),
        || nutation_matrix(t).mul_mat(precession_matrix(t)),
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn icrf_to_tod_matrix(t: TaiSeconds) -> Mat3 {
    stkcraft_trace::function(
        "frames::icrf_to_tod_matrix",
        || serde_json::json!({"tai_seconds":t.0}),
        || icrf_to_tod_matrix_no_bias(t).mul_mat(frame_bias_icrf_to_j2000()),
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn teme_to_tod_matrix(t: TaiSeconds) -> Mat3 {
    stkcraft_trace::function(
        "frames::teme_to_tod_matrix",
        || serde_json::json!({"tai_seconds":t.0}),
        || Mat3::rot_z(equation_of_equinoxes(t)),
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn icrf_to_itrf_matrix(t: TaiSeconds, eop: &Eop) -> Result<Mat3, FrameError> {
    stkcraft_trace::function(
        "frames::icrf_to_itrf_matrix",
        || serde_json::json!({"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || {
            let theta = gast(t, eop)?;
            let xp = eop.xp_arcsec * ARCSEC_TO_RAD;
            let yp = eop.yp_arcsec * ARCSEC_TO_RAD;
            let polar = Mat3::rot_x(-yp).mul_mat(Mat3::rot_y(-xp));
            Ok(polar.mul_mat(Mat3::rot_z(-theta)).mul_mat(icrf_to_tod_matrix(t)))
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","matrix":v.m}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn to_icrf(frame: Frame, p: Vec3, t: TaiSeconds, eop: &Eop) -> Result<Vec3, FrameError> {
    stkcraft_trace::function(
        "frames::to_icrf",
        || serde_json::json!({"frame":frame.as_str(),"vector":[p.x,p.y,p.z],"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || match frame {
            Frame::Icrf | Frame::Gcrf => Ok(p),
            Frame::J2000 => Ok(frame_bias_j2000_to_icrf().mul_vec(p)),
            Frame::Ecef | Frame::Itrf | Frame::Fixed => Ok(icrf_to_itrf_matrix(t, eop)?.transpose().mul_vec(p)),
            Frame::Mod => Ok(frame_bias_j2000_to_icrf().mul_mat(precession_matrix(t).transpose()).mul_vec(p)),
            Frame::Tod => Ok(frame_bias_j2000_to_icrf().mul_mat(icrf_to_tod_matrix_no_bias(t).transpose()).mul_vec(p)),
            Frame::Teme => Ok(icrf_to_tod_matrix(t).transpose().mul_mat(teme_to_tod_matrix(t)).mul_vec(p)),
            Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn from_icrf(frame: Frame, p: Vec3, t: TaiSeconds, eop: &Eop) -> Result<Vec3, FrameError> {
    stkcraft_trace::function(
        "frames::from_icrf",
        || serde_json::json!({"frame":frame.as_str(),"vector":[p.x,p.y,p.z],"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || match frame {
            Frame::Icrf | Frame::Gcrf => Ok(p),
            Frame::J2000 => Ok(frame_bias_icrf_to_j2000().mul_vec(p)),
            Frame::Ecef | Frame::Itrf | Frame::Fixed => Ok(icrf_to_itrf_matrix(t, eop)?.mul_vec(p)),
            Frame::Mod => Ok(precession_matrix(t).mul_mat(frame_bias_icrf_to_j2000()).mul_vec(p)),
            Frame::Tod => Ok(icrf_to_tod_matrix(t).mul_vec(p)),
            Frame::Teme => Ok(icrf_to_tod_matrix(t).transpose().mul_mat(teme_to_tod_matrix(t)).transpose().mul_vec(p)),
            Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Transform a position between global frames at a TAI instant and EOP. NED/ENU require
/// transform_with_site (an observer latitude/longitude).
pub fn transform(from: Frame, to: Frame, p: Vec3, t: TaiSeconds, eop: &Eop) -> Result<Vec3, FrameError> {
    stkcraft_trace::function(
        "frames::transform",
        || serde_json::json!({"from":from.as_str(),"to":to.as_str(),"vector":[p.x,p.y,p.z],"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec}),
        || {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                return Err(FrameError::NonFinite);
            }
            eop.validate()?;
            if from == to {
                return Ok(p);
            }
            if from.is_local() || to.is_local() {
                return Err(FrameError::MissingObserver);
            }
            let icrf = to_icrf(from, p, t, eop)?;
            from_icrf(to, icrf, t, eop)
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

// ---------- local NED / ENU ----------

fn ned_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    stkcraft_trace::function(
        "frames::ned_matrix",
        || serde_json::json!({"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || {
            let (slat, clat) = lat_rad.sin_cos();
            let (slon, clon) = lon_rad.sin_cos();
            Mat3 { m: [[-slat * clon, -slat * slon, clat], [-slon, clon, 0.0], [-clat * clon, -clat * slon, -slat]] }
        },
        |value| serde_json::json!({"matrix":value.m}),
    )
}

fn enu_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    stkcraft_trace::function(
        "frames::enu_matrix",
        || serde_json::json!({"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || {
            let (slat, clat) = lat_rad.sin_cos();
            let (slon, clon) = lon_rad.sin_cos();
            Mat3 { m: [[-slon, clon, 0.0], [-slat * clon, -slat * slon, clat], [clat * clon, clat * slon, slat]] }
        },
        |value| serde_json::json!({"matrix":value.m}),
    )
}

/// ECEF km to local NED (north, east, down) at a geodetic latitude/longitude.
pub fn ecef_to_ned(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    stkcraft_trace::function(
        "frames::ecef_to_ned",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || ned_matrix(lat_rad, lon_rad).mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

pub fn ned_to_ecef(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    stkcraft_trace::function(
        "frames::ned_to_ecef",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || ned_matrix(lat_rad, lon_rad).transpose().mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

pub fn ecef_to_enu(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    stkcraft_trace::function(
        "frames::ecef_to_enu",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || enu_matrix(lat_rad, lon_rad).mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

pub fn enu_to_ecef(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    stkcraft_trace::function(
        "frames::enu_to_ecef",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || enu_matrix(lat_rad, lon_rad).transpose().mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

/// Transform including local NED/ENU frames; the observer site (geodetic lat/lon, rad) is required.
pub fn transform_with_site(from: Frame, to: Frame, p: Vec3, t: TaiSeconds, eop: &Eop, lat_rad: f64, lon_rad: f64) -> Result<Vec3, FrameError> {
    stkcraft_trace::function(
        "frames::transform_with_site",
        || serde_json::json!({"from":from.as_str(),"to":to.as_str(),"vector":[p.x,p.y,p.z],"tai_seconds":t.0,"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec,"lat_rad":lat_rad,"lon_rad":lon_rad}),
        || {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() || !lat_rad.is_finite() || !lon_rad.is_finite() {
                return Err(FrameError::NonFinite);
            }
            eop.validate()?;
            if from == to {
                return Ok(p);
            }
            let ecef = match from {
                Frame::Ned => ned_to_ecef(p, lat_rad, lon_rad),
                Frame::Enu => enu_to_ecef(p, lat_rad, lon_rad),
                _ => transform(from, Frame::Ecef, p, t, eop)?,
            };
            match to {
                Frame::Ned => Ok(ecef_to_ned(ecef, lat_rad, lon_rad)),
                Frame::Enu => Ok(ecef_to_enu(ecef, lat_rad, lon_rad)),
                _ => transform(Frame::Ecef, to, ecef, t, eop),
            }
        },
        |value: &Result<_, FrameError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","vector":[v.x,v.y,v.z]}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

/// Geodetic latitude/longitude/height (WGS84) to ECEF km.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Vec3 {
    stkcraft_trace::function(
        "frames::geodetic_to_ecef",
        || serde_json::json!({"lat_rad":lat_rad,"lon_rad":lon_rad,"height_km":height_km}),
        || {
            let a = stkcraft_math::WGS84_A_KM;
            let e2 = stkcraft_math::WGS84_F * (2.0 - stkcraft_math::WGS84_F);
            let (slat, clat) = lat_rad.sin_cos();
            let (slon, clon) = lon_rad.sin_cos();
            let n = a / (1.0 - e2 * slat * slat).max(1e-12).sqrt();
            Vec3::new((n + height_km) * clat * clon, (n + height_km) * clat * slon, (n * (1.0 - e2) + height_km) * slat)
        },
        |value| serde_json::json!({"vector_km":[value.x,value.y,value.z]}),
    )
}

/// ECEF km to geodetic (lat, lon, height) with bounded iteration (never panics).
pub fn ecef_to_geodetic(p: Vec3) -> (f64, f64, f64) {
    stkcraft_trace::function(
        "frames::ecef_to_geodetic",
        || serde_json::json!({"position_km":[p.x,p.y,p.z]}),
        || {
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
        },
        |value| serde_json::json!({"latitude_rad":value.0,"longitude_rad":value.1,"height_km":value.2}),
    )
}

// Legacy M0 helpers, preserved as ICRF->ECEF with the GMST approximation.
pub fn icrf_to_ecef(p: Vec3, t: TaiSeconds) -> Vec3 {
    stkcraft_trace::function(
        "frames::icrf_to_ecef",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"tai_seconds":t.0}),
        || Mat3::rot_z(-gmst(t)).mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

pub fn ecef_to_icrf(p: Vec3, t: TaiSeconds) -> Vec3 {
    stkcraft_trace::function(
        "frames::ecef_to_icrf",
        || serde_json::json!({"vector":[p.x,p.y,p.z],"tai_seconds":t.0}),
        || Mat3::rot_z(gmst(t)).mul_vec(p),
        |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_math::Mat3;

    fn site() -> (f64, f64) {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::site", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || (0.6, 1.2))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn gmst_at_j2000_noon() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::gmst_at_j2000_noon", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            // 2000-01-01T12:00 UT1: GMST = 280.46061837 deg.
            let g = gmst(TaiSeconds(43_200.0 - 32.0));
            let expected = 280.460_618_37_f64.to_radians();
            assert!((g - expected).abs() < 1e-9, "gmst={g} expected={expected}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn earth_rotation_uses_utc_epoch_with_its_actual_tai_offset() {
        let __trace =
            stkcraft_trace::begin("crates::frames::src::lib::earth_rotation_uses_utc_epoch_with_its_actual_tai_offset", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            // At the internal epoch UTC is 2000-01-01 00:00:00 and TAI-UTC is 32 s.
            // With UT1-UTC=0, the UT1 Julian date is 2451544.5.
            let time = TaiSeconds(0.0);
            let actual_gmst = (gast(time, &Eop::default()).unwrap() - equation_of_equinoxes(time)).rem_euclid(TAU);
            let expected_gmst = gmst_from_jd_ut1(2_451_544.5);
            assert!((actual_gmst - expected_gmst).abs() < 5e-9, "{actual_gmst} vs {expected_gmst}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn frames_parse_and_print() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::frames_parse_and_print", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for (text, frame) in [
                ("icrf", Frame::Icrf),
                ("J2000", Frame::J2000),
                ("gcrf", Frame::Gcrf),
                ("ecef", Frame::Ecef),
                ("itrf", Frame::Itrf),
                ("fixed", Frame::Fixed),
                ("tod", Frame::Tod),
                ("mod", Frame::Mod),
                ("teme", Frame::Teme),
                ("ned", Frame::Ned),
                ("enu", Frame::Enu),
            ] {
                assert_eq!(Frame::parse(text).unwrap(), frame);
                assert_eq!(Frame::parse(frame.as_str()).unwrap(), frame);
            }
            assert!(matches!(Frame::parse("bogus"), Err(FrameError::UnknownFrame(_))));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn j2000_and_icrf_are_close() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::j2000_and_icrf_are_close", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = TaiSeconds(800_000_000.0);
            let v = Vec3::new(1_000.0, 2_000.0, 3_000.0);
            let out = transform(Frame::Icrf, Frame::J2000, v, t, &Eop::default()).unwrap();
            assert!((out - v).norm() < 1e-3);
            let back = transform(Frame::J2000, Frame::Icrf, out, t, &Eop::default()).unwrap();
            assert!((back - v).norm() < 1e-9);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn frame_bias_is_orthogonal_non_identity_and_round_trips() {
        let __trace =
            stkcraft_trace::begin("crates::frames::src::lib::frame_bias_is_orthogonal_non_identity_and_round_trips", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let bias = frame_bias_icrf_to_j2000();
            let inverse = frame_bias_j2000_to_icrf();
            let identity = bias.mul_mat(inverse);
            let identity_error = (0..3)
                .flat_map(|row| (0..3).map(move |column| (row, column)))
                .map(|(row, column)| (identity.m[row][column] - if row == column { 1.0 } else { 0.0 }).abs())
                .fold(0.0_f64, f64::max);
            assert!(identity_error < 1e-15, "bias orthogonality error {identity_error}");
            let determinant = bias.m[0][0] * (bias.m[1][1] * bias.m[2][2] - bias.m[1][2] * bias.m[2][1])
                - bias.m[0][1] * (bias.m[1][0] * bias.m[2][2] - bias.m[1][2] * bias.m[2][0])
                + bias.m[0][2] * (bias.m[1][0] * bias.m[2][1] - bias.m[1][1] * bias.m[2][0]);
            assert!((determinant - 1.0).abs() < 1e-15);
            let off_diagonal = bias.m[0][1].abs() + bias.m[0][2].abs() + bias.m[1][0].abs() + bias.m[1][2].abs();
            assert!(off_diagonal > 1e-8 && off_diagonal < 1e-6, "frame bias must be non-identity but tiny: {off_diagonal}");

            let t = TaiSeconds(800_000_000.0);
            let eop = Eop::default();
            let p = Vec3::new(1_000.0, -2_000.0, 3_000.0);
            let j2000 = transform(Frame::Icrf, Frame::J2000, p, t, &eop).unwrap();
            let back = transform(Frame::J2000, Frame::Icrf, j2000, t, &eop).unwrap();
            assert!((back - p).norm() < 1e-12);
            assert!((j2000 - p).norm() > 1e-6, "ICRF and J2000 must differ by frame bias");
            assert!((j2000 - p).norm() < 1e-3);
            let expected = bias.mul_vec(p);
            assert!((j2000 - expected).norm() < 1e-12);

            let z = Vec3::new(0.0, 0.0, 1.0);
            let mapped_z = inverse.mul_vec(z);
            assert!((mapped_z.norm() - 1.0).abs() < 1e-15);
            assert!((mapped_z - z).norm() > 1e-8);
            let x = Vec3::new(1.0, 0.0, 0.0);
            let mapped_x = inverse.mul_vec(x);
            assert!((mapped_x.norm() - 1.0).abs() < 1e-15);
            assert!((mapped_x - x).norm() > 1e-8);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn icrf_itrf_round_trip_with_zero_eop() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::icrf_itrf_round_trip_with_zero_eop", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = TaiSeconds(800_000_000.0);
            let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
            let eop = Eop::default();
            let ecef = transform(Frame::Icrf, Frame::Itrf, v, t, &eop).unwrap();
            let back = transform(Frame::Itrf, Frame::Icrf, ecef, t, &eop).unwrap();
            assert!((back - v).norm() < 1e-9, "back={back:?} v={v:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn teme_icrf_round_trip() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::teme_icrf_round_trip", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = TaiSeconds(800_000_000.0);
            let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
            let eop = Eop::default();
            let icrf = transform(Frame::Teme, Frame::Icrf, v, t, &eop).unwrap();
            let back = transform(Frame::Icrf, Frame::Teme, icrf, t, &eop).unwrap();
            assert!((back - v).norm() < 1e-9, "back={back:?} v={v:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn teme_to_itrf_matches_gmst_with_zero_eop() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::teme_to_itrf_matches_gmst_with_zero_eop", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = TaiSeconds(800_000_000.0);
            let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
            let eop = Eop::default();
            let itrf = transform(Frame::Teme, Frame::Itrf, v, t, &eop).unwrap();
            let ut1 = tai_ut1(t, &eop).unwrap();
            let expected = Mat3::rot_z(-gmst(ut1)).mul_vec(v);
            assert!((itrf - expected).norm() < 1e-9, "itrf={itrf:?} expected={expected:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn tod_mod_round_trip() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::tod_mod_round_trip", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = TaiSeconds(800_000_000.0);
            let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
            let eop = Eop::default();
            let tod = transform(Frame::Icrf, Frame::Tod, v, t, &eop).unwrap();
            let back = transform(Frame::Tod, Frame::Icrf, tod, t, &eop).unwrap();
            assert!((back - v).norm() < 1e-9);
            let modv = transform(Frame::Icrf, Frame::Mod, v, t, &eop).unwrap();
            let back = transform(Frame::Mod, Frame::Icrf, modv, t, &eop).unwrap();
            assert!((back - v).norm() < 1e-9);
            assert!((tod - modv).norm() > 0.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn ned_basis_vectors() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::ned_basis_vectors", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (lat, lon) = site();
            let east_ecef = Vec3::new(-lon.sin(), lon.cos(), 0.0);
            let ned = ecef_to_ned(east_ecef, lat, lon);
            assert!((ned.x).abs() < 1e-12);
            assert!((ned.y - 1.0).abs() < 1e-12);
            assert!((ned.z).abs() < 1e-12);
            let north_ecef = Vec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos());
            let ned = ecef_to_ned(north_ecef, lat, lon);
            assert!((ned.x - 1.0).abs() < 1e-12);
            assert!((ned.y).abs() < 1e-12);
            assert!((ned.z).abs() < 1e-12);
            let down_ecef = Vec3::new(-lat.cos() * lon.cos(), -lat.cos() * lon.sin(), -lat.sin());
            let ned = ecef_to_ned(down_ecef, lat, lon);
            assert!((ned.z - 1.0).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn local_transform_and_missing_observer() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::local_transform_and_missing_observer", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let (lat, lon) = site();
            let t = TaiSeconds(800_000_000.0);
            let eop = Eop::default();
            let ned = Vec3::new(1.0, 2.0, 3.0);
            let ecef = transform_with_site(Frame::Ned, Frame::Ecef, ned, t, &eop, lat, lon).unwrap();
            let back = transform_with_site(Frame::Ecef, Frame::Ned, ecef, t, &eop, lat, lon).unwrap();
            assert!((back - ned).norm() < 1e-12);
            assert!(matches!(transform(Frame::Ned, Frame::Icrf, ned, t, &eop), Err(FrameError::MissingObserver)));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn eop_default_and_tai_ut1() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::eop_default_and_tai_ut1", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let eop = Eop::default();
            eop.validate().unwrap();
            let ut1 = tai_ut1(TaiSeconds(0.0), &eop).unwrap();
            assert!((ut1.0 + 32.0).abs() < 1e-12, "ut1={ut1:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn eop_parses_iers_lines() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::eop_parses_iers_lines", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let text = "# header\n20 1 1 58849 I  0.1 0.2 0.3\n2026 1 1 0.1 0.2 -0.3\n";
            let entries = Eop::parse_iers(text).unwrap();
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].mjd, 58_849.0);
            assert!((entries[0].xp_arcsec - 0.1).abs() < 1e-12);
            assert!((entries[0].ut1_minus_utc_s - 0.3).abs() < 1e-12);
            assert!(entries[1].mjd > 50_000.0);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn eop_rejects_out_of_range_and_non_finite() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::eop_rejects_out_of_range_and_non_finite", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert!(Eop::parse_iers("2026 1 1 5.0 0.2 0.3").is_err());
            assert!(Eop::parse_iers("2026 1 1 NaN 0.2 0.3").is_err());
            assert!(Eop::parse_iers("2026 1 1 0.1 0.2 20.0").is_err());
            assert!(Eop::parse_iers("no data").is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn transform_rejects_bad_input() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::transform_rejects_bad_input", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let eop = Eop::default();
            assert!(matches!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(f64::NAN, 0.0, 0.0), TaiSeconds(0.0), &eop), Err(FrameError::NonFinite)));
            let mut bad = eop.clone();
            bad.xp_arcsec = f64::INFINITY;
            assert!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(1.0, 0.0, 0.0), TaiSeconds(0.0), &bad).is_err());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn geodetic_round_trip() {
        let __trace = stkcraft_trace::begin("crates::frames::src::lib::geodetic_round_trip", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let p = geodetic_to_ecef(0.6, 1.2, 0.4);
            let (lat, lon, h) = ecef_to_geodetic(p);
            assert!((lat - 0.6).abs() < 1e-7);
            assert!((lon - 1.2).abs() < 1e-7);
            assert!((h - 0.4).abs() < 1e-3);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
