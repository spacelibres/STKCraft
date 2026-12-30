//! Reference frames and Earth orientation. Internal state is ICRF. M2 adds the IAU 2006
//! precession and a low-accuracy four-term nutation series (Meeus ch. 22, about 0.5"; not IAU
//! 2000A), both from `stkcraft-mathlib`, EOP-driven ITRF, TEME,
//! and local NED/ENU helpers. Algorithms are written from public equations; no GPL code copied.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod cio;
pub use cio::{CIO_MODEL, CIO_TABLES, CioOrientation, EQUINOX_MODEL, EarthAttitude, EarthRotation, IersCio, MAX_CIO_TABLE_BYTES};
mod finals;
pub mod orbital;
mod sensor;
pub use finals::{EopSample, EopSpan, Finals2000A, MAX_FINALS_BYTES};
pub use sensor::{NADIR_AXES_MODEL, SENSOR_AXES_MODEL, SensorAxes};
pub use stkcraft_mathlib::formulas::frames::{enu_matrix, rotation_quaternion};

use std::fmt;
use stkcraft_math::{Mat3, Vec3};

/// At 2^52 turns the spacing of binary64 turn counts reaches a full
/// revolution. This rejection limit is not an accuracy guarantee below it.
pub const TURN_LIMIT_EXCLUSIVE: f64 = 4_503_599_627_370_496.;

/// Checked active Rz(first) Rx(second) Rz(third), applied right-to-left
/// to a column vector. Callers set the axes and the direction. Only the
/// PCK record adapter reduces whole turns of the third angle.
pub fn active_zxz(angles_rad: [f64; 3]) -> Option<Mat3> {
    let [first, second, third] = angles_rad;
    let result = stkcraft_mathlib::formulas::frames::perifocal_to_inertial(first, second, third).map(|m| Mat3 { m });
    stkcraft_trace::function_result("frames::active_zxz", || {
        json!({
            "input":{"formula":"frames.rotation.perifocal","angles_rad":angles_rad,"frame":"caller_supplied","order":"313"},
            "output":{"matrix":result.map(|r|r.m)},"error":result.is_none()
        })
    });
    result
}

/// Rotate an ecliptic vector in km about the common equinox into equatorial
/// axes for the same date. The caller supplies the model's obliquity, in radians.
pub fn ecliptic_to_equatorial(position_km: Vec3, obliquity_rad: f64) -> Option<Vec3> {
    let v = Mat3::rot_x(obliquity_rad).mul_vec(position_km);
    let result = [v.x, v.y, v.z].into_iter().all(f64::is_finite).then_some(v);
    stkcraft_trace::function_result("frames::ecliptic_to_equatorial", || {
        json!({
            "input":{"frame":"ecliptic","position_km":[position_km.x,position_km.y,position_km.z],"obliquity_rad":obliquity_rad},
            "output":{"frame":"equatorial","position_km":result.map(|p|[p.x,p.y,p.z])},"error":result.is_none()
        })
    });
    result
}

/// Body-fixed to descriptor base, using the three type-2 PCK angles in
/// record order. NAIF PCKMAT gives the opposite mapping. Its transpose
/// has the same active Z-X-Z factorization as frames.rotation.perifocal.
/// No orbital elements or assumed base (e.g. J2000) are involved.
pub fn pck_axes_to_base(angles_rad: [f64; 3]) -> Option<stkcraft_math::Quat> {
    let [phi, delta, psi] = angles_rad;
    // Match the GeoCalc PCKMAT convention for the third angle only. Retain
    // original angles and derivatives in the result. A floating remainder
    // or leaving reduction to sin_cos differs for many-turn records.
    let turns = (psi / std::f64::consts::TAU).trunc();
    let spin = psi - std::f64::consts::TAU * turns;
    // A binary64 quotient this large has lost all fractional turns.
    let rotation = (turns.abs() < TURN_LIMIT_EXCLUSIVE).then(|| active_zxz([phi, delta, spin])).flatten();
    let result = rotation.and_then(rotation_quaternion);
    stkcraft_trace::function_result("frames::pck_axes_to_base", || {
        json!({
            "input":{"source":"PCK 3-1-3","angles_rad":angles_rad,"from":"class","to":"base"},
            "output":{"wxyz":result.map(|q|[q.w,q.x,q.y,q.z])},"error":result.is_none()
        })
    });
    result
}

/// Rotation from an orbit's perifocal axes into its ICRF-aligned reference axes.
/// Angles are right ascension of ascending node, inclination and argument of periapsis, in radians.
pub fn perifocal_to_icrf(node: f64, inclination: f64, periapsis: f64) -> Mat3 {
    let rotation = active_zxz([node, inclination, periapsis]).map(|r| r.m);
    stkcraft_trace::function_result("frames::perifocal_to_icrf", || {
        json!({
            "input":{"formula":"frames.rotation.perifocal","frame":"PQW","node_rad":node,"inclination_rad":inclination,"periapsis_rad":periapsis},
            "output":{"frame":"ICRF","matrix":rotation},"error":rotation.is_none()
        })
    });
    // Keep the legacy infallible matrix signature and its non-finite failure signal.
    // The checked state path calls the fallible rotation directly.
    Mat3 { m: rotation.unwrap_or([[f64::NAN; 3]; 3]) }
}
use stkcraft_time::{Epoch, TimeSpan, tai_minus_utc, utc_date};
use stkcraft_trace::{Value, json};

pub const EARTH_ROTATION_RAD_S: f64 = 7.292_115_0e-5;
pub use stkcraft_time::julian::J2000_JD;
const NANOS_PER_SECOND: i128 = 1_000_000_000;
/// The epoch origin (2000-01-01T00:00:00 UTC) is 12 h before J2000.0 noon on the UTC/UT1 scale.
const ORIGIN_TO_J2000_NOON_NS: i128 = 43_200 * NANOS_PER_SECOND;
/// TT read 00:01:04.184 at the epoch origin, so J2000.0 TT noon is 43 135.816 s later on TAI.
const ORIGIN_TO_J2000_TT_NS: i128 = 43_200 * NANOS_PER_SECOND - 64_184_000_000;
const TAU: f64 = std::f64::consts::TAU;
const ARCSEC_TO_RAD: f64 = std::f64::consts::PI / (180.0 * 3600.0);
/// Seconds in one Julian century of TT, to pass TT seconds since J2000.0 to `stkcraft-mathlib`.
const SECONDS_PER_JULIAN_CENTURY: f64 = 3_155_760_000.0;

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
    }

    pub fn as_str(self) -> &'static str {
        match self {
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
        }
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::Ned | Self::Enu)
    }

    /// Whether a global rotation crosses between the terrestrial and celestial
    /// axes of our model. Local ENU/NED are resolved separately via ECEF.
    pub fn requires_eop(self, to: Self) -> bool {
        let required = !self.is_local() && !to.is_local() && self.is_earth_fixed() != to.is_earth_fixed();
        stkcraft_trace::function_result("frames::Frame::requires_eop", || {
            json!({
                "input":{"from":self.as_str(),"to":to.as_str()},"output":{"required":required}
            })
        });
        required
    }

    pub fn is_earth_fixed(self) -> bool {
        matches!(self, Self::Ecef | Self::Itrf | Self::Fixed)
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
        match self {
            Self::UnknownFrame(name) => write!(f, "unknown frame {name}"),
            Self::NonFinite => f.write_str("non-finite input"),
            Self::TimeOutOfRange => f.write_str("time is out of range"),
            Self::InvalidEop(what) => write!(f, "invalid EOP value: {what}"),
            Self::MissingObserver => f.write_str("local NED/ENU transform needs an observer site"),
        }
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
        Self { ut1_minus_utc_s: 0.0, xp_arcsec: 0.0, yp_arcsec: 0.0, source: "none".to_string(), version: "0".to_string() }
    }
}

impl Eop {
    pub fn validate(&self) -> Result<(), FrameError> {
        let reason = if !self.ut1_minus_utc_s.is_finite() || !self.xp_arcsec.is_finite() || !self.yp_arcsec.is_finite() {
            Some("non-finite value")
        } else if self.ut1_minus_utc_s.abs() > stkcraft_time::MAX_DUT1_SECONDS {
            Some("UT1-UTC out of range")
        } else if self.xp_arcsec.abs() > 2.0 || self.yp_arcsec.abs() > 2.0 {
            Some("polar motion out of range")
        } else {
            None
        };
        stkcraft_trace::function_result("frames::Eop::validate", || {
            // Both public labels can contain private file names. Only emit known
            // source classes. Finals2000A::sample records the computed file digest.
            let source = match self.source.as_str() {
                "finals2000A-A" => "finals2000A-A",
                "scenario" => "scenario",
                "none" => "none",
                "" => "unlabelled",
                _ => "external",
            };
            json!({"input":{"source":source,"ut1_minus_utc_s":self.ut1_minus_utc_s,
                "xp_arcsec":self.xp_arcsec,"yp_arcsec":self.yp_arcsec},
                "output":{"valid":reason.is_none(),"reason":reason},"error":reason.is_some()})
        });
        reason.map_or(Ok(()), |what| Err(FrameError::InvalidEop(what)))
    }
    /// Read finals2000A Bulletin A values or the compact six/eight-field legacy format.
    /// For inspection only. This legacy projection strips prediction flags.
    /// Use Finals2000A::sample to enforce forecast policy before a transformation.
    pub fn parse_iers(text: &str) -> Result<Vec<EopEntry>, FrameError> {
        let result = (|| {
            if text.len() > MAX_FINALS_BYTES || !text.is_ascii() {
                return Err(FrameError::InvalidEop("unsupported text or size"));
            }
            let mut entries = Vec::new();
            for raw in text.lines() {
                let line = raw.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with("---") || line.starts_with("Year") {
                    continue;
                }
                if entries.is_empty() && raw.len() >= 68 && raw.get(15..18).is_some_and(|s| matches!(s, " I " | " P ")) {
                    return Ok(Finals2000A::parse(text.as_bytes())?.days.into_iter().map(|d| d.entry).collect());
                }
                if raw.len() > 256 || entries.len() >= finals::MAX_DAYS {
                    return Err(FrameError::InvalidEop("compact input limit"));
                }
                let fields: Vec<_> = line.split_whitespace().take(9).collect();
                let (year, month, day, check, x, y, u) = match *fields.as_slice() {
                    [year, month, day, x, y, u] => (year, month, day, None, x, y, u),
                    [year, month, day, mjd, "I" | "P", x, y, u] => (year, month, day, Some(parse_f64(mjd, "MJD")?), x, y, u),
                    _ => return Err(FrameError::InvalidEop("compact columns")),
                };
                let (year, month, day) = (parse_year(year)?, parse_int(month, "month")?, parse_int(day, "day")?);
                let mjd = date_to_mjd(year, month, day)?;
                if check.is_some_and(|given| given != mjd) {
                    return Err(FrameError::InvalidEop("MJD disagrees with date"));
                }
                let (xp, yp, ut1) = (parse_f64(x, "xp")?, parse_f64(y, "yp")?, parse_f64(u, "UT1-UTC")?);
                let entry = EopEntry { mjd, xp_arcsec: xp, yp_arcsec: yp, ut1_minus_utc_s: ut1 };
                validate_entry(&entry)?;
                entries.push(entry);
            }
            if entries.is_empty() {
                return Err(FrameError::InvalidEop("no EOP entries"));
            }
            Ok(entries)
        })();
        stkcraft_trace::function_result("frames::Eop::parse_iers", || {
            json!({
                "input":{"bytes":text.len()},"output":{"rows":result.as_ref().ok().map(Vec::len),"units":["MJD UTC","arcsec","s"]},"error":result.is_err()
            })
        });
        result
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
        Eop {
            ut1_minus_utc_s: self.ut1_minus_utc_s,
            xp_arcsec: self.xp_arcsec,
            yp_arcsec: self.yp_arcsec,
            source: source.to_string(),
            version: version.to_string(),
        }
    }
}

fn parse_f64(token: &str, what: &'static str) -> Result<f64, FrameError> {
    let value = token.parse::<f64>().map_err(|_| FrameError::InvalidEop(what))?;
    if value.is_finite() { Ok(value) } else { Err(FrameError::InvalidEop(what)) }
}

fn parse_int(token: &str, what: &'static str) -> Result<i32, FrameError> {
    token.parse::<i32>().map_err(|_| FrameError::InvalidEop(what))
}

fn parse_year(token: &str) -> Result<i32, FrameError> {
    let year = parse_int(token, "year")?;
    Ok(if year < 100 { if year >= 57 { 1900 + year } else { 2000 + year } } else { year })
}

fn date_to_mjd(year: i32, month: i32, day: i32) -> Result<f64, FrameError> {
    let result = (|| {
        if !(1960..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(FrameError::InvalidEop("date out of range"));
        }
        let dt = utc_date(year, month as u32, day as u32).map_err(|_| FrameError::InvalidEop("date"))?;
        Ok(stkcraft_time::julian::midnight(dt.date_naive()).mjd as f64)
    })();
    stkcraft_trace::function_result("frames::date_to_mjd", || {
        json!({
            "input":{"utc_date":[year,month,day],"source":"EOP"},"output":{"mjd_days":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

fn validate_entry(entry: &EopEntry) -> Result<(), FrameError> {
    let result =
        if (20_000.0..=100_000.0).contains(&entry.mjd) { entry.to_eop("", "").validate() } else { Err(FrameError::InvalidEop("MJD out of range")) };
    stkcraft_trace::function_result("frames::validate_entry", || {
        json!({"input":{"source":"EOP","mjd_utc":entry.mjd,"xp_arcsec":entry.xp_arcsec,"yp_arcsec":entry.yp_arcsec,
            "ut1_minus_utc_s":entry.ut1_minus_utc_s},"output":{"valid":result.is_ok()},"error":result.is_err()})
    });
    result
}
/// Days from `origin_ns` to `nanoseconds`, subtracted in integer nanoseconds before one f64 conversion.
fn days_between(origin_ns: i128, nanoseconds: i128) -> f64 {
    TimeSpan::from_nanoseconds(nanoseconds.saturating_sub(origin_ns)).seconds_f64() / 86_400.0
}

fn epoch_json(t: Epoch) -> Value {
    json!(t.parts().ok())
}

fn eop_json(eop: &Eop) -> Value {
    // Only numeric values: the source and version strings may name user files.
    json!({"ut1_minus_utc_s": eop.ut1_minus_utc_s, "xp_arcsec": eop.xp_arcsec, "yp_arcsec": eop.yp_arcsec})
}

fn vector_json(v: Vec3) -> Value {
    json!([v.x, v.y, v.z])
}

fn error_class(error: &FrameError) -> &'static str {
    match error {
        FrameError::UnknownFrame(_) => "unknown_frame",
        FrameError::NonFinite => "non_finite",
        FrameError::TimeOutOfRange => "time_out_of_range",
        FrameError::InvalidEop(_) => "invalid_eop",
        FrameError::MissingObserver => "missing_observer",
    }
}

/// UT1 days since J2000.0 (2000-01-01T12:00 UT1): UTC = TAI - (TAI-UTC) from the leap-second
/// table, then UT1 = UTC + (UT1-UTC) from the EOP.
fn ut1_days_since_j2000(t: Epoch, eop: &Eop) -> Result<f64, FrameError> {
    let result = utc_nanoseconds_for_rotation(t, eop).map(|utc_ns| days_between(ORIGIN_TO_J2000_NOON_NS, utc_ns) + eop.ut1_minus_utc_s / 86_400.0);
    stkcraft_trace::function_result("frames::ut1_days_since_j2000", || {
        json!({
            "input": {"epoch_tai": epoch_json(t), "eop": eop_json(eop)},
            "output": {"ut1_days_since_j2000": result.as_ref().ok()},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

fn utc_nanoseconds_for_rotation(t: Epoch, eop: &Eop) -> Result<i128, FrameError> {
    let result = (|| {
        eop.validate()?;
        let utc = t.to_utc().map_err(|_| FrameError::TimeOutOfRange)?;
        let tai_utc = tai_minus_utc(utc.timestamp()).map_err(|_| FrameError::TimeOutOfRange)?;
        let shift = i128::from(tai_utc - stkcraft_time::TAI_EPOCH_OFFSET) * NANOS_PER_SECOND;
        t.tai_nanoseconds().checked_sub(shift).ok_or(FrameError::TimeOutOfRange)
    })();
    stkcraft_trace::function_result("frames::utc_nanoseconds_for_rotation", || {
        json!({
            "input":{"epoch_tai":epoch_json(t),"eop":eop_json(eop)},
            "output":{"utc_ns_from_2000_01_01":result.as_ref().ok().map(|v|v.to_string())},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

// ---------- GMST / GAST ----------

/// Greenwich mean sidereal time (rad) from UT1 days since J2000.0.
fn gmst_from_ut1_days(du: f64) -> f64 {
    let t = du / 36_525.0;
    let degrees = 280.460_618_37 + 360.985_647_366_29 * du + 0.000_387_933 * t * t - t * t * t / 38_710_000.0;
    degrees.to_radians().rem_euclid(TAU)
}

/// Greenwich apparent sidereal time (rad) at a TAI epoch with EOP.
pub fn gast(t: Epoch, eop: &Eop) -> Result<f64, FrameError> {
    let result = ut1_days_since_j2000(t, eop).and_then(|du| equation_of_equinoxes(t).map(|ee| (gmst_from_ut1_days(du) + ee).rem_euclid(TAU)));
    stkcraft_trace::function_result("frames::gast", || {
        json!({
            "input": {"epoch_tai": epoch_json(t), "eop": eop_json(eop)},
            "output": {"gast_rad": result.as_ref().ok()},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

/// Julian centuries of TT since J2000.0, subtracted exactly on the integer TAI timeline.
fn centuries_tt(t: Epoch) -> f64 {
    let centuries = days_between(ORIGIN_TO_J2000_TT_NS, t.tai_nanoseconds()) / 36_525.0;
    stkcraft_trace::function_result(
        "frames::centuries_tt",
        || json!({"input": {"epoch_tai": epoch_json(t)}, "output": {"tt_julian_centuries_since_j2000": centuries}}),
    );
    centuries
}

/// IAU 2006 mean obliquity of date, from the single implementation in `stkcraft-mathlib`.
/// Traced through `frames::centuries_tt`; the mathlib function is pure.
fn mean_obliquity_rad(t: Epoch) -> f64 {
    stkcraft_mathlib::formulas::frames::mean_obliquity_iau2006(centuries_tt(t))
}

/// Low-accuracy nutation (delta psi, delta epsilon) in radians from the single implementation in
/// `stkcraft-mathlib` (traced there as `mathlib::frames::nutation_truncated`). Outside the
/// series' bound (|TT| above 1e14 s) this is `TimeOutOfRange`.
fn nutation_angles(t: Epoch) -> Result<(f64, f64), FrameError> {
    stkcraft_mathlib::formulas::frames::nutation_truncated(centuries_tt(t)).map(|[dpsi, deps]| (dpsi, deps)).ok_or(FrameError::TimeOutOfRange)
}

/// Equation of the equinoxes from `stkcraft-mathlib`. Pure; traced at the `frames::gast` and
/// `frames::transform` boundaries.
fn equation_of_equinoxes(t: Epoch) -> Result<f64, FrameError> {
    let (dpsi, _) = nutation_angles(t)?;
    Ok(stkcraft_mathlib::formulas::frames::equation_of_equinoxes(dpsi, centuries_tt(t)))
}

/// IERS/ERFA rotation matrices R1, R2, R3 rotate the coordinate frame (passive), while
/// `Mat3::rot_*` rotate the vector (active): R_i(a) == rot_i(-a). Every published formula
/// below is therefore transcribed with negated angles.
fn frame_rot_x(angle: f64) -> Mat3 {
    Mat3::rot_x(-angle)
}

fn frame_rot_y(angle: f64) -> Mat3 {
    Mat3::rot_y(-angle)
}

fn frame_rot_z(angle: f64) -> Mat3 {
    Mat3::rot_z(-angle)
}

/// Frame bias matrix from GCRS/ICRF to mean equator and equinox of J2000.0 (IERS
/// Conventions 2010 sec. 5.4.4), from the single implementation in `stkcraft-mathlib`.
/// Pure; traced at the `frames::transform` boundary.
pub fn frame_bias_icrf_to_j2000() -> Mat3 {
    Mat3 { m: stkcraft_mathlib::formulas::frames::frame_bias_icrf_to_j2000() }
}

/// Frame bias matrix from mean J2000.0 to GCRS/ICRF (the transpose of the SOFA rb matrix).
pub fn frame_bias_j2000_to_icrf() -> Mat3 {
    frame_bias_icrf_to_j2000().transpose()
}

/// Mean J2000.0 to mean of date: the IAU 2006 (P03) precession matrix from the single
/// implementation in `stkcraft-mathlib` (traced there as `mathlib::frames::precession_iau2006`).
/// Outside the polynomials' bound (|TT| above 1e14 s) this is `TimeOutOfRange`, never a
/// matrix extrapolated from meaningless angles.
fn precession_matrix(t: Epoch) -> Result<Mat3, FrameError> {
    stkcraft_mathlib::formulas::frames::precession_iau2006(centuries_tt(t) * SECONDS_PER_JULIAN_CENTURY)
        .map(|m| Mat3 { m })
        .ok_or(FrameError::TimeOutOfRange)
}

/// Mean of date to true of date: R1(-(eps_A + deps)) R3(-dpsi) R1(eps_A) with frame
/// rotations. Pure; traced at the `frames::transform` boundary.
fn nutation_matrix(t: Epoch) -> Result<Mat3, FrameError> {
    let (dpsi, deps) = nutation_angles(t)?;
    let eps0 = mean_obliquity_rad(t);
    Ok(frame_rot_x(-(eps0 + deps)).mul_mat(frame_rot_z(-dpsi)).mul_mat(frame_rot_x(eps0)))
}

/// J2000 (equatorial) to true equator/equinox of date.
fn icrf_to_tod_matrix_no_bias(t: Epoch) -> Result<Mat3, FrameError> {
    Ok(nutation_matrix(t)?.mul_mat(precession_matrix(t)?))
}

fn icrf_to_tod_matrix(t: Epoch) -> Result<Mat3, FrameError> {
    Ok(icrf_to_tod_matrix_no_bias(t)?.mul_mat(frame_bias_icrf_to_j2000()))
}

fn teme_to_tod_matrix(t: Epoch) -> Result<Mat3, FrameError> {
    Ok(Mat3::rot_z(equation_of_equinoxes(t)?))
}

fn icrf_to_itrf_matrix(t: Epoch, eop: &Eop) -> Result<Mat3, FrameError> {
    let theta = gast(t, eop)?;
    let xp = eop.xp_arcsec * ARCSEC_TO_RAD;
    let yp = eop.yp_arcsec * ARCSEC_TO_RAD;
    // TIRS to ITRS is the transpose of W = R2(xp) R1(yp) (s' neglected): R1(-yp) R2(-xp).
    let polar = frame_rot_x(-yp).mul_mat(frame_rot_y(-xp));
    Ok(polar.mul_mat(frame_rot_z(theta)).mul_mat(icrf_to_tod_matrix(t)?))
}

/// Transform a position with lazily resolved Earth orientation. In this
/// model celestial rotations use TT alone and terrestrial aliases share axes.
pub fn transform_at<E: From<FrameError>>(from: Frame, to: Frame, p: Vec3, t: Epoch, at: impl FnOnce(Epoch) -> Result<Eop, E>) -> Result<Vec3, E> {
    let result = EarthRotation::Equinox.transform_at(from, to, p, t, at);
    stkcraft_trace::function_result("frames::transform_at", || {
        json!({
            "input":{"from":from.as_str(),"to":to.as_str(),"position_km":vector_json(p),"epoch_tai":epoch_json(t),"requires_eop":from.requires_eop(to)},
            "output":{"position_km":result.as_ref().ok().map(|v|vector_json(*v))},"error":result.is_err()
        })
    });
    result
}

/// Transform a position between global frames at a TAI epoch and EOP. NED/ENU require
/// transform_with_site (an observer latitude/longitude).
pub fn transform(from: Frame, to: Frame, p: Vec3, t: Epoch, eop: &Eop) -> Result<Vec3, FrameError> {
    let result = transform_axes(&EarthRotation::Equinox, from, to, p, t, Some(eop));
    stkcraft_trace::function_result("frames::transform", || {
        json!({
            "input": {"from": from.as_str(), "to": to.as_str(), "position_km": vector_json(p), "epoch_tai": epoch_json(t), "eop": eop_json(eop)},
            "output": {"position_km": result.as_ref().ok().map(|v| vector_json(*v))},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

fn transform_axes(rotation: &EarthRotation, from: Frame, to: Frame, p: Vec3, t: Epoch, eop: Option<&Eop>) -> Result<Vec3, FrameError> {
    let result = (|| {
        if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
            return Err(FrameError::NonFinite);
        }
        if let Some(eop) = eop {
            eop.validate()?;
        }
        // ECEF, ITRF and Earth Fixed have no realization offsets in this
        // model. Going through ICRF here would invent a velocity by roundoff.
        if from == to || (from.is_earth_fixed() && to.is_earth_fixed()) {
            return Ok(p);
        }
        if from.is_local() || to.is_local() {
            return Err(FrameError::MissingObserver);
        }
        let p = match from {
            Frame::Icrf | Frame::Gcrf => Ok(p),
            Frame::J2000 => Ok(frame_bias_j2000_to_icrf().mul_vec(p)),
            Frame::Ecef | Frame::Itrf | Frame::Fixed => {
                Ok(rotation.matrix(t, eop.ok_or(FrameError::InvalidEop("Earth rotation requires EOP"))?)?.transpose().mul_vec(p))
            }
            Frame::Mod => Ok(frame_bias_j2000_to_icrf().mul_mat(precession_matrix(t)?.transpose()).mul_vec(p)),
            Frame::Tod => Ok(frame_bias_j2000_to_icrf().mul_mat(icrf_to_tod_matrix_no_bias(t)?.transpose()).mul_vec(p)),
            Frame::Teme => Ok(icrf_to_tod_matrix(t)?.transpose().mul_mat(teme_to_tod_matrix(t)?).mul_vec(p)),
            Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
        }?;
        match to {
            Frame::Icrf | Frame::Gcrf => Ok(p),
            Frame::J2000 => Ok(frame_bias_icrf_to_j2000().mul_vec(p)),
            Frame::Ecef | Frame::Itrf | Frame::Fixed => {
                Ok(rotation.matrix(t, eop.ok_or(FrameError::InvalidEop("Earth rotation requires EOP"))?)?.mul_vec(p))
            }
            Frame::Mod => Ok(precession_matrix(t)?.mul_mat(frame_bias_icrf_to_j2000()).mul_vec(p)),
            Frame::Tod => Ok(icrf_to_tod_matrix(t)?.mul_vec(p)),
            Frame::Teme => Ok(icrf_to_tod_matrix(t)?.transpose().mul_mat(teme_to_tod_matrix(t)?).transpose().mul_vec(p)),
            Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
        }
    })();
    stkcraft_trace::function_result("frames::transform_axes", || {
        json!({
            "input":{"from":from.as_str(),"to":to.as_str(),"position_km":vector_json(p),"epoch_tai":epoch_json(t),"eop":eop.map(eop_json),"model":rotation.model()},
            "output":{"position_km":result.as_ref().ok().map(|v|vector_json(*v))},"error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Half of the one-second TAI baseline for the rotation derivative. Report
/// provenance must include both epochs even at an exact UTC midnight.
pub const ROTATION_HALF_STEP: TimeSpan = TimeSpan::from_nanoseconds(500_000_000);

/// Transform a position and a supplied velocity at one TAI epoch. Differentiate
/// only the frame rotation over +/-0.5 s, keeping the source vector fixed.
/// The product rule is the existing OEM convention and needs no off-epoch orbit samples.
pub fn transform_state(from: Frame, to: Frame, position: Vec3, velocity: Vec3, tai: Epoch, eop: &Eop) -> Result<(Vec3, Vec3), FrameError> {
    let result: Result<_, FrameError> = eop.validate().and_then(|()| transform_state_at(from, to, position, velocity, tai, |_| Ok(eop.clone())));
    stkcraft_trace::function_result("frames::transform_state", || {
        stkcraft_trace::json!({
            "input":{"from":from.as_str(),"to":to.as_str(),"epoch_tai":tai.parts().ok(),
              "position_km":vector_json(position),"velocity_km_per_tai_s":vector_json(velocity)},
            "output":result.as_ref().ok().map(|(p,v)|stkcraft_trace::json!({"position_km":vector_json(*p),"velocity_km_per_tai_s":vector_json(*v)})),
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Sample orientation independently at each differentiation epoch. An offset
/// step at UTC midnight must not cancel one second of Earth rotation.
pub fn transform_state_at<E: From<FrameError>>(
    from: Frame,
    to: Frame,
    position: Vec3,
    velocity: Vec3,
    tai: Epoch,
    at: impl Fn(Epoch) -> Result<Eop, E>,
) -> Result<(Vec3, Vec3), E> {
    let result = EarthRotation::Equinox.transform_state_at(from, to, position, velocity, tai, at);
    stkcraft_trace::function_result("frames::transform_state_at", || {
        json!({
            "input":{"from":from.as_str(),"to":to.as_str(),"epoch_tai":tai.parts().ok(),"requires_eop":from.requires_eop(to),
              "position_km":vector_json(position),"velocity_km_per_tai_s":vector_json(velocity)},
            "output":result.as_ref().ok().map(|(p,v)|json!({"position_km":vector_json(*p),"velocity_km_per_tai_s":vector_json(*v)})),
            "error":result.is_err()
        })
    });
    result
}

impl EarthRotation {
    /// Transform in the selected model. Resolve EOP only when crossing the fixed axes.
    pub fn transform_at<E: From<FrameError>>(
        &self,
        from: Frame,
        to: Frame,
        p: Vec3,
        t: Epoch,
        at: impl FnOnce(Epoch) -> Result<Eop, E>,
    ) -> Result<Vec3, E> {
        let required = from.requires_eop(to);
        let result = (|| {
            let eop = required.then(|| at(t)).transpose()?;
            transform_axes(self, from, to, p, t, eop.as_ref()).map_err(E::from)
        })();
        stkcraft_trace::function_result("frames::EarthRotation::transform_at", || {
            json!({"input":{"from":from.as_str(),"to":to.as_str(),"position_km":vector_json(p),"epoch_tai":epoch_json(t),"requires_eop":required,"model":self.model()},
                "output":result.as_ref().ok().map(|v|vector_json(*v)),"error":result.is_err()})
        });
        result
    }

    /// Use the same rotation model at all three epochs of the TAI velocity stencil.
    pub fn transform_state_at<E: From<FrameError>>(
        &self,
        from: Frame,
        to: Frame,
        position: Vec3,
        velocity: Vec3,
        tai: Epoch,
        at: impl Fn(Epoch) -> Result<Eop, E>,
    ) -> Result<(Vec3, Vec3), E> {
        let result = (|| {
            let eop = from.requires_eop(to).then(|| at(tai)).transpose()?;
            let p = transform_axes(self, from, to, position, tai, eop.as_ref())?;
            let mut v = transform_axes(self, from, to, velocity, tai, eop.as_ref())?;
            if from != to && !(from.is_earth_fixed() && to.is_earth_fixed()) {
                let lo = tai.checked_sub(ROTATION_HALF_STEP).map_err(|_| FrameError::TimeOutOfRange)?;
                let hi = tai.checked_add(ROTATION_HALF_STEP).map_err(|_| FrameError::TimeOutOfRange)?;
                let before = self.transform_at(from, to, position, lo, &at)?;
                let after = self.transform_at(from, to, position, hi, &at)?;
                v = v + (after - before);
            }
            if [p, v].iter().any(|a| !a.x.is_finite() || !a.y.is_finite() || !a.z.is_finite()) {
                return Err(E::from(FrameError::NonFinite));
            }
            Ok((p, v))
        })();
        stkcraft_trace::function_result("frames::EarthRotation::transform_state_at", || {
            stkcraft_trace::json!({
                "input":{"from":from.as_str(),"to":to.as_str(),"epoch_tai":tai.parts().ok(),"requires_eop":from.requires_eop(to),"model":self.model(),
                  "position_km":vector_json(position),"velocity_km_per_tai_s":vector_json(velocity)},
                "output":result.as_ref().ok().map(|(p,v)|stkcraft_trace::json!({"position_km":vector_json(*p),"velocity_km_per_tai_s":vector_json(*v)})),
                "error":result.is_err()
            })
        });
        result
    }
}

// ---------- local NED / ENU ----------

fn ned_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    let [east, north, up] = enu_matrix(lat_rad, lon_rad).m;
    let result = Mat3 { m: [north, east, up.map(|v| -v)] };
    stkcraft_trace::function_result("frames::ned_matrix", || {
        stkcraft_trace::json!({
            "input":{"latitude_rad":lat_rad,"longitude_rad":lon_rad,"source":"ENU","from":"ECEF"},
            "output":{"to":"NED","matrix":result.m},"error":!lat_rad.is_finite() || !lon_rad.is_finite()
        })
    });
    result
}

/// ECEF km to local NED (north, east, down) at a geodetic latitude/longitude.
pub fn ecef_to_ned(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    ned_matrix(lat_rad, lon_rad).mul_vec(p)
}

pub fn ned_to_ecef(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    ned_matrix(lat_rad, lon_rad).transpose().mul_vec(p)
}

pub fn ecef_to_enu(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    enu_matrix(lat_rad, lon_rad).mul_vec(p)
}

pub fn enu_to_ecef(p: Vec3, lat_rad: f64, lon_rad: f64) -> Vec3 {
    enu_matrix(lat_rad, lon_rad).transpose().mul_vec(p)
}

/// Transform including local NED/ENU frames; the observer site (geodetic lat/lon, rad) is required.
pub fn transform_with_site(from: Frame, to: Frame, p: Vec3, t: Epoch, eop: &Eop, lat_rad: f64, lon_rad: f64) -> Result<Vec3, FrameError> {
    let result = transform_with_site_untraced(from, to, p, t, eop, lat_rad, lon_rad);
    stkcraft_trace::function_result("frames::transform_with_site", || {
        json!({
            "input": {"from": from.as_str(), "to": to.as_str(), "position_km": vector_json(p), "epoch_tai": epoch_json(t), "eop": eop_json(eop),
                "site_lat_rad": lat_rad, "site_lon_rad": lon_rad},
            "output": {"position_km": result.as_ref().ok().map(|v| vector_json(*v))},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

fn transform_with_site_untraced(from: Frame, to: Frame, p: Vec3, t: Epoch, eop: &Eop, lat_rad: f64, lon_rad: f64) -> Result<Vec3, FrameError> {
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
}

/// Geodetic latitude/longitude (rad) and height (km) on WGS84 to ECEF km.
/// Invalid inputs produce a nonfinite vector in this legacy signature.
/// Use the mathlib formula directly for a checked Option.
pub fn geodetic_to_ecef(lat_rad: f64, lon_rad: f64, height_km: f64) -> Vec3 {
    let result = stkcraft_mathlib::formulas::frames::geodetic_to_ecef(lat_rad, lon_rad, height_km);
    stkcraft_trace::function_result("frames::geodetic_to_ecef", || {
        json!({"input":{"formula":"frames.geodetic.wgs84","lat_rad":lat_rad,"lon_rad":lon_rad,"height_km":height_km},
            "output":{"ecef_km":result},"error":result.is_none()})
    });
    // A latitude past a pole must not silently identify another valid site.
    let [x, y, z] = result.unwrap_or([f64::NAN; 3]);
    Vec3::new(x, y, z)
}

/// ECEF km to WGS84 (lat rad, lon rad, height km). The legacy tuple
/// uses the zero meridian at a pole. The geocentre has no unique normal.
/// Use `itrf_geodetic` for checked reports with undefined angular fields.
pub fn ecef_to_geodetic(p: Vec3) -> (f64, f64, f64) {
    let result = stkcraft_mathlib::formulas::frames::ecef_to_geodetic(p.x, p.y, p.z);
    stkcraft_trace::function_result(
        "frames::ecef_to_geodetic",
        || json!({"input":{"ecef_km":[p.x,p.y,p.z]},"output":{"lat_lon_rad_height_km":result},"error":result.is_none()}),
    );
    // Preserve the equatorial convention for the centre in this infallible
    // API. Do not return plausible coordinates for other invalid inputs.
    let [lat, lon, h] = match result {
        Some(values) => values,
        None if p == Vec3::ZERO => [0., 0., -stkcraft_math::WGS84_A_KM],
        None => [f64::NAN; 3],
    };
    (lat, lon, h)
}

/// WGS84 normal coordinates and velocity relative to the rotating Earth.
#[derive(Clone, Copy, Debug)]
pub struct GeodeticState {
    pub latitude_rad: f64,
    pub longitude_rad: Option<f64>,
    pub height_km: f64,
    pub motion: stkcraft_mathlib::formulas::frames::GeodeticMotion,
}

/// The velocity must already include the rotation derivative. An inverse
/// without a unique geodetic normal cannot identify a course.
pub fn itrf_geodetic(position_km: Vec3, velocity_km_s: Vec3) -> Option<GeodeticState> {
    use stkcraft_mathlib::formulas::frames::{ecef_to_geodetic, geodetic_motion};
    let p = position_km;
    let v = velocity_km_s;
    let result = (|| {
        let [lat, lon, height_km] = ecef_to_geodetic(p.x, p.y, p.z)?;
        let enu = ecef_to_enu(v, lat, lon);
        let motion = geodetic_motion(lat, height_km, [enu.x, enu.y, enu.z])?;
        Some(GeodeticState { latitude_rad: lat, longitude_rad: motion.longitude_rate.map(|_| lon), height_km, motion })
    })();
    stkcraft_trace::function_result("frames::itrf_geodetic", || {
        json!({"input":{"frame":"ITRF","time_scale":"TAI","km":[p.x,p.y,p.z],"km_s":[v.x,v.y,v.z]},
        "output":result.map(|s|json!({"lat_rad":s.latitude_rad,"lon_rad":s.longitude_rad,"height_km":s.height_km,"azimuth_rad":s.motion.azimuth,"speed_km_s":s.motion.speed})),"error":result.is_none()})
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_math::Mat3;

    fn site() -> (f64, f64) {
        (0.6, 1.2)
    }

    #[test]
    fn checked_perifocal_preserves_the_active_rotation_convention() {
        // Independently compose the three active rotations on the basis.
        let (node, i, w) = (std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_3);
        let expected = Mat3::rot_z(node).mul_mat(Mat3::rot_x(i)).mul_mat(Mat3::rot_z(w));
        assert_eq!(perifocal_to_icrf(node, i, w), expected);
        assert!(perifocal_to_icrf(f64::INFINITY, i, w).m.iter().flatten().all(|v| !v.is_finite()));
    }

    #[test]
    fn gmst_at_j2000_noon() {
        // 2000-01-01T12:00 UT1: GMST = 280.46061837 deg.
        let g = gmst_from_ut1_days(0.0);
        let expected = 280.460_618_37_f64.to_radians();
        assert!((g - expected).abs() < 1e-9, "gmst={g} expected={expected}");
    }

    #[test]
    fn earth_rotation_uses_utc_epoch_with_its_actual_tai_offset() {
        // At the internal epoch UTC is 2000-01-01 00:00:00 and TAI-UTC is 32 s.
        // With UT1-UTC=0, the UT1 Julian date is 2451544.5.
        let time = Epoch::default();
        let actual_gmst = (gast(time, &Eop::default()).unwrap() - equation_of_equinoxes(time).unwrap()).rem_euclid(TAU);
        let expected_gmst = gmst_from_ut1_days(-0.5);
        assert!((actual_gmst - expected_gmst).abs() < 5e-9, "{actual_gmst} vs {expected_gmst}");
    }

    #[test]
    fn frames_parse_and_print() {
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
    }

    #[test]
    fn j2000_and_icrf_are_close() {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let v = Vec3::new(1_000.0, 2_000.0, 3_000.0);
        let out = transform(Frame::Icrf, Frame::J2000, v, t, &Eop::default()).unwrap();
        assert!((out - v).norm() < 1e-3);
        let back = transform(Frame::J2000, Frame::Icrf, out, t, &Eop::default()).unwrap();
        assert!((back - v).norm() < 1e-9);
    }

    /// Columns of the matrix that maps ICRF vectors into `to`.
    fn icrf_matrix(to: Frame, t: Epoch, eop: &Eop) -> [[f64; 3]; 3] {
        let mut out = [[0.0; 3]; 3];
        for (column, axis) in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)].into_iter().enumerate() {
            let v = transform(Frame::Icrf, to, axis, t, eop).unwrap();
            out[0][column] = v.x;
            out[1][column] = v.y;
            out[2][column] = v.z;
        }
        out
    }

    #[test]
    fn frame_bias_matches_the_published_rb_matrix() {
        // ICRF -> mean J2000 bias matrix rb tabulated for IERS 2003/2010 (ERFA bp00 test values).
        let published = [
            [0.999_999_999_999_994, -7.078_279_744_199_20e-8, 8.056_217_146_976_13e-8],
            [7.078_279_477_857_34e-8, 0.999_999_999_999_997, 3.306_041_454_222_14e-8],
            [-8.056_217_380_986_97e-8, -3.306_040_883_980_55e-8, 0.999_999_999_999_996],
        ];
        let bias = frame_bias_icrf_to_j2000().m;
        let through_transform = icrf_matrix(Frame::J2000, Epoch::default(), &Eop::default());
        let lazy = transform_at(Frame::Icrf, Frame::J2000, Vec3::new(1., 0., 0.), Epoch::default(), |_| Err(FrameError::InvalidEop("missing table")))
            .unwrap();
        assert!((lazy - Vec3::new(published[0][0], published[1][0], published[2][0])).norm() < 1e-14);
        for row in 0..3 {
            for column in 0..3 {
                assert!((bias[row][column] - published[row][column]).abs() < 1e-14, "rb[{row}][{column}] = {}", bias[row][column]);
                assert!((through_transform[row][column] - published[row][column]).abs() < 1e-14, "transform [{row}][{column}]");
            }
        }
    }

    #[test]
    fn earth_orientation_is_only_resolved_across_the_terrestrial_boundary() {
        let t = Epoch::from_utc(utc_date(2026, 10, 29).unwrap()).unwrap();
        let site = geodetic_to_ecef(39.0206_f64.to_radians(), (-76.8277_f64).to_radians(), 0.019184);
        let unavailable = |_| Err(FrameError::InvalidEop("missing table"));
        let fixed = [Frame::Ecef, Frame::Itrf, Frame::Fixed];
        let celestial = [Frame::Teme, Frame::Mod, Frame::Tod, Frame::Icrf, Frame::J2000, Frame::Gcrf];
        for a in fixed {
            for b in fixed {
                assert!(!a.requires_eop(b));
                assert_eq!(transform_state_at(a, b, site, Vec3::ZERO, t, unavailable).unwrap(), (site, Vec3::ZERO));
            }
            for b in celestial {
                assert!(a.requires_eop(b) && b.requires_eop(a));
                assert!(transform_at(a, b, site, t, unavailable).is_err());
                assert!(transform_state_at(b, a, site, Vec3::ZERO, t, unavailable).is_err());
            }
        }
        for a in celestial {
            for b in celestial {
                assert!(!a.requires_eop(b));
                let p = transform_at(a, b, site, t, unavailable).unwrap();
                let roundtrip = transform_at(b, a, p, t, unavailable).unwrap();
                assert!((site - roundtrip).norm() < 1e-9);
                let state = transform_state_at(a, b, site, Vec3::ZERO, t, unavailable).unwrap();
                assert_eq!(state.0, p);
            }
        }
        assert!(matches!(transform_at(Frame::Enu, Frame::Itrf, site, t, unavailable), Err(FrameError::MissingObserver)));
        assert!(matches!(transform_axes(&EarthRotation::Equinox, Frame::Ecef, Frame::Icrf, site, t, None), Err(FrameError::InvalidEop(_))));
        let bad = Eop { xp_arcsec: f64::NAN, ..Eop::default() };
        assert!(transform_state(Frame::Ecef, Frame::Itrf, site, Vec3::ZERO, t, &bad).is_err());
    }

    #[test]
    fn bias_and_precession_match_the_published_iau2006_matrix() {
        // ERFA pmat06 test case: TT = JD 2400000.5 + 50123.9999, bias-precession matrix rbp.
        // TT seconds from J2000.0 TT noon, plus 43 135.816 s from the epoch origin to that noon.
        let tt_since_j2000: f64 = (2_400_000.5 + 50_123.999_9 - 2_451_545.0) * 86_400.0;
        let t = Epoch::from_tai_nanoseconds(((tt_since_j2000 + 43_135.816) * 1.0e9).round() as i128);
        let published = [
            [0.999_999_550_517_601, 8.695_404_617_348_21e-4, 3.779_735_201_865_59e-4],
            [-8.695_404_723_772_03e-4, 0.999_999_621_949_603, -1.361_752_497_080_27e-7],
            [-3.779_734_957_034_09e-4, -1.924_880_847_894_46e-7, 0.999_999_928_567_997],
        ];
        let rbp = icrf_matrix(Frame::Mod, t, &Eop::default());
        // Model differences (series truncation, bias realisation) are below 1 mas (5e-9 rad);
        // an inverted precession is wrong by twice the 4-year angle, about 1.7e-3.
        for row in 0..3 {
            for column in 0..3 {
                assert!((rbp[row][column] - published[row][column]).abs() < 5e-8, "rbp[{row}][{column}] = {}", rbp[row][column]);
            }
        }
    }

    #[test]
    fn precession_moves_the_j2000_equinox_by_the_published_annual_rates() {
        // 26 Julian years of TT after J2000.0: a star at RA 0 gains about m = 46.12"/yr in RA
        // and n = 20.04"/yr in declination.
        let years: f64 = 26.0;
        let t = Epoch::from_tai_nanoseconds(((years * 365.25 * 86_400.0 + 43_135.816) * 1.0e9).round() as i128);
        let v = transform(Frame::J2000, Frame::Mod, Vec3::new(1.0, 0.0, 0.0), t, &Eop::default()).unwrap();
        let arcsec = 1.0 / ARCSEC_TO_RAD;
        let ra = v.y.atan2(v.x) * arcsec;
        let dec = v.z.asin() * arcsec;
        assert!((ra - 46.12 * years).abs() < 2.0, "RA {ra}\"");
        assert!((dec - 20.04 * years).abs() < 2.0, "declination {dec}\"");
    }

    #[test]
    fn nutation_moves_the_mean_equinox_by_delta_psi_along_the_ecliptic() {
        let t = Epoch::from_tai_nanoseconds(820_497_600_000_000_000);
        let (dpsi, deps) = nutation_angles(t).unwrap();
        let eps = mean_obliquity_rad(t) + deps;
        assert!(dpsi.abs() > 1.0 * ARCSEC_TO_RAD, "the check needs a non-trivial nutation");
        // N = R1(-eps) R3(-dpsi) R1(eps_A) sends the mean equinox to (cos dpsi, sin dpsi cos eps, sin dpsi sin eps).
        let v = transform(Frame::Mod, Frame::Tod, Vec3::new(1.0, 0.0, 0.0), t, &Eop::default()).unwrap();
        assert!((v.x - dpsi.cos()).abs() < 1e-14);
        assert!((v.y - dpsi.sin() * eps.cos()).abs() < 1e-14, "{v:?}");
        assert!((v.z - dpsi.sin() * eps.sin()).abs() < 1e-14, "{v:?}");
    }

    #[test]
    fn precession_obliquity_and_bias_come_from_mathlib() {
        use stkcraft_mathlib::formulas::frames as mathlib;
        // At five centuries the t^5 terms that an older frames copy omitted are about 5e-9 rad in
        // the precession angles and 7e-10 rad in the obliquity.
        for centuries in [-5.0_f64, 0.26, 5.0] {
            let tt_seconds = centuries * 3_155_760_000.0;
            let t = Epoch::from_tai_nanoseconds(((tt_seconds + 43_135.816) * 1.0e9).round() as i128);
            let tc = centuries_tt(t);
            assert_eq!(mean_obliquity_rad(t), mathlib::mean_obliquity_iau2006(tc), "obliquity at {centuries} centuries");
            let precession = mathlib::precession_iau2006(tc * 3_155_760_000.0).unwrap();
            let bias = mathlib::frame_bias_icrf_to_j2000();
            let expected = Mat3 { m: precession }.mul_mat(Mat3 { m: bias }).m;
            let rbp = icrf_matrix(Frame::Mod, t, &Eop::default());
            for row in 0..3 {
                for column in 0..3 {
                    assert!(
                        (rbp[row][column] - expected[row][column]).abs() < 1e-15,
                        "P B [{row}][{column}] at {centuries} centuries: {} vs {}",
                        rbp[row][column],
                        expected[row][column]
                    );
                    assert_eq!(frame_bias_icrf_to_j2000().m[row][column], bias[row][column], "bias [{row}][{column}]");
                }
            }
        }
    }

    #[test]
    fn precession_outside_the_polynomial_range_is_an_error() {
        // 2e14 s of TT (about 6 million years) is beyond the 1e14 s bound of the P03 polynomials.
        let t = Epoch::from_tai_nanoseconds(200_000_000_000_000 * NANOS_PER_SECOND);
        let p = Vec3::new(7_000.0, 0.0, 0.0);
        for frame in [Frame::Mod, Frame::Tod, Frame::Teme] {
            assert!(matches!(transform(Frame::Icrf, frame, p, t, &Eop::default()), Err(FrameError::TimeOutOfRange)), "to {frame:?}");
            assert!(matches!(transform(frame, Frame::Icrf, p, t, &Eop::default()), Err(FrameError::TimeOutOfRange)), "from {frame:?}");
        }
        assert!(transform(Frame::Icrf, Frame::J2000, p, t, &Eop::default()).is_ok(), "the frame bias has no time argument");
    }

    #[test]
    fn teme_to_icrf_matches_the_mathlib_formula() {
        // frames builds TEME -> ICRF from its nutation matrix and equation of the equinoxes; mathlib
        // writes the same published chain independently from the nutation angles.
        use stkcraft_mathlib::formulas::frames as mathlib;
        let mut largest_dpsi = 0.0_f64;
        for tai_seconds in [800_000_000_i128, -300_000_000, 1_500_000_000, 300_000_000] {
            let t = Epoch::from_tai_nanoseconds(tai_seconds * NANOS_PER_SECOND);
            let (dpsi, deps) = nutation_angles(t).unwrap();
            largest_dpsi = largest_dpsi.max(dpsi.abs());
            let r = Vec3::new(7_000.0, -1_200.0, 3_400.0);
            let expected = mathlib::teme_to_icrf([r.x, r.y, r.z, 0.0, 0.0, 0.0], centuries_tt(t) * 3_155_760_000.0, [dpsi, deps]).unwrap();
            let actual = transform(Frame::Teme, Frame::Icrf, r, t, &Eop::default()).unwrap();
            // 1e-7 km is 0.1 mm; a missing equation of the equinoxes is about 0.4 km.
            let error = (actual - Vec3::new(expected[0], expected[1], expected[2])).norm();
            assert!(error < 1e-7, "TEME -> ICRF differs by {error} km at {tai_seconds} s");
        }
        assert!(largest_dpsi > 5.0 * ARCSEC_TO_RAD, "the check needs a non-trivial nutation: {largest_dpsi}");
    }

    #[test]
    fn nutation_and_equation_of_the_equinoxes_come_from_mathlib() {
        use stkcraft_mathlib::formulas::frames as mathlib;
        for tai_seconds in [800_000_000_i128, -300_000_000, 1_500_000_000, 300_000_000] {
            let t = Epoch::from_tai_nanoseconds(tai_seconds * NANOS_PER_SECOND);
            let tc = centuries_tt(t);
            let [dpsi, deps] = mathlib::nutation_truncated(tc).unwrap();
            assert_eq!(nutation_angles(t).unwrap(), (dpsi, deps), "nutation at {tai_seconds} s");
            let ee = mathlib::equation_of_equinoxes(dpsi, tc);
            assert_eq!(equation_of_equinoxes(t).unwrap(), ee, "equation of the equinoxes at {tai_seconds} s");
            // GAST = GMST + E_e: the Earth-rotation chain uses the same mathlib angle.
            let gmst = gmst_from_ut1_days(ut1_days_since_j2000(t, &Eop::default()).unwrap());
            let gast_value = gast(t, &Eop::default()).unwrap();
            assert!((gast_value - gmst - ee).sin().abs() < 1e-12, "GAST - GMST - E_e at {tai_seconds} s");
        }
    }

    #[test]
    fn polar_motion_places_the_celestial_pole_at_xp_minus_yp_in_itrs() {
        let t = Epoch::from_tai_nanoseconds(820_497_600_000_000_000);
        let eop = Eop { xp_arcsec: 0.2, yp_arcsec: 0.3, ..Eop::default() };
        // The CIP is the TOD z axis; IERS defines its ITRS coordinates as (xp, -yp, 1).
        let pole = transform(Frame::Tod, Frame::Itrf, Vec3::new(0.0, 0.0, 1.0), t, &eop).unwrap();
        assert!((pole.x - 0.2 * ARCSEC_TO_RAD).abs() < 1e-12, "{pole:?}");
        assert!((pole.y + 0.3 * ARCSEC_TO_RAD).abs() < 1e-12, "{pole:?}");
        // A unit vector: z = 1 - (xp^2 + yp^2) / 2 to second order.
        assert!((pole.z - (1.0 - 0.5 * (pole.x * pole.x + pole.y * pole.y))).abs() < 1e-15, "{pole:?}");
    }

    #[test]
    fn frame_bias_is_orthogonal_non_identity_and_round_trips() {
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

        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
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
    }

    #[test]
    fn icrf_itrf_round_trip_with_zero_eop() {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
        let eop = Eop::default();
        let ecef = transform(Frame::Icrf, Frame::Itrf, v, t, &eop).unwrap();
        let back = transform(Frame::Itrf, Frame::Icrf, ecef, t, &eop).unwrap();
        assert!((back - v).norm() < 1e-9, "back={back:?} v={v:?}");
    }

    #[test]
    fn teme_icrf_round_trip() {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
        let eop = Eop::default();
        let icrf = transform(Frame::Teme, Frame::Icrf, v, t, &eop).unwrap();
        let back = transform(Frame::Icrf, Frame::Teme, icrf, t, &eop).unwrap();
        assert!((back - v).norm() < 1e-9, "back={back:?} v={v:?}");
    }

    #[test]
    fn teme_to_itrf_matches_gmst_with_zero_eop() {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
        let eop = Eop::default();
        let itrf = transform(Frame::Teme, Frame::Itrf, v, t, &eop).unwrap();
        let expected = Mat3::rot_z(-gmst_from_ut1_days(ut1_days_since_j2000(t, &eop).unwrap())).mul_vec(v);
        assert!((itrf - expected).norm() < 1e-9, "itrf={itrf:?} expected={expected:?}");
    }

    #[test]
    fn tod_mod_round_trip() {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let v = Vec3::new(7_000.0, -1_200.0, 3_400.0);
        let eop = Eop::default();
        let tod = transform(Frame::Icrf, Frame::Tod, v, t, &eop).unwrap();
        let back = transform(Frame::Tod, Frame::Icrf, tod, t, &eop).unwrap();
        assert!((back - v).norm() < 1e-9);
        let modv = transform(Frame::Icrf, Frame::Mod, v, t, &eop).unwrap();
        let back = transform(Frame::Mod, Frame::Icrf, modv, t, &eop).unwrap();
        assert!((back - v).norm() < 1e-9);
        assert!((tod - modv).norm() > 0.0);
    }

    #[test]
    fn ned_basis_vectors() {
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
    }

    #[test]
    fn local_transform_and_missing_observer() {
        let (lat, lon) = site();
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000);
        let eop = Eop::default();
        let ned = Vec3::new(1.0, 2.0, 3.0);
        let ecef = transform_with_site(Frame::Ned, Frame::Ecef, ned, t, &eop, lat, lon).unwrap();
        let back = transform_with_site(Frame::Ecef, Frame::Ned, ecef, t, &eop, lat, lon).unwrap();
        assert!((back - ned).norm() < 1e-12);
        assert!(matches!(transform(Frame::Ned, Frame::Icrf, ned, t, &eop), Err(FrameError::MissingObserver)));
    }

    #[test]
    fn eop_default_and_ut1_days() {
        let eop = Eop::default();
        eop.validate().unwrap();
        let du = ut1_days_since_j2000(Epoch::default(), &eop).unwrap();
        assert_eq!(du, -0.5, "the epoch origin is 2000-01-01T00:00 UTC, half a day before J2000.0");
    }

    #[test]
    fn ut1_days_apply_the_leap_second_table_and_eop() {
        // 2016-12-31 and 2017-01-01 00:00 UTC are 6208.5 and 6209.5 days after J2000.0 noon. A leap
        // second separates them on TAI (86 401 s), but UT1 days differ by exactly one day.
        let eop = Eop::default();
        let before = Epoch::from_utc(utc_date(2016, 12, 31).unwrap()).unwrap();
        let after = Epoch::from_utc(utc_date(2017, 1, 1).unwrap()).unwrap();
        assert_eq!(after.duration_since(before).unwrap().as_nanoseconds(), 86_401 * NANOS_PER_SECOND);
        assert_eq!(ut1_days_since_j2000(before, &eop).unwrap(), 6_208.5);
        assert_eq!(ut1_days_since_j2000(after, &eop).unwrap(), 6_209.5);
        let shifted = Eop { ut1_minus_utc_s: 0.5, ..Eop::default() };
        assert_eq!(ut1_days_since_j2000(after, &shifted).unwrap(), 6_209.5 + 0.5 / 86_400.0);
    }

    #[test]
    fn tt_centuries_are_zero_exactly_at_j2000_tt_noon() {
        assert_eq!(centuries_tt(Epoch::from_tai_nanoseconds(ORIGIN_TO_J2000_TT_NS)), 0.0);
        let one_day_later = Epoch::from_tai_nanoseconds(ORIGIN_TO_J2000_TT_NS + 86_400 * NANOS_PER_SECOND);
        assert_eq!(centuries_tt(one_day_later), 1.0 / 36_525.0);
    }

    #[test]
    fn eop_parses_iers_lines() {
        let text = "# header\n20 1 1 58849 I  0.1 0.2 0.3\n2026 1 1 0.1 0.2 -0.3\n";
        let entries = Eop::parse_iers(text).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].mjd, 58_849.0);
        assert!((entries[0].xp_arcsec - 0.1).abs() < 1e-12);
        assert!((entries[0].ut1_minus_utc_s - 0.3).abs() < 1e-12);
        assert!(entries[1].mjd > 50_000.0);
    }

    #[test]
    fn eop_rejects_out_of_range_and_non_finite() {
        assert!(Eop::parse_iers("2026 1 1 5.0 0.2 0.3").is_err());
        assert!(Eop::parse_iers("2026 1 1 NaN 0.2 0.3").is_err());
        assert!(Eop::parse_iers("2026 1 1 0.1 0.2 20.0").is_err());
        assert!(Eop::parse_iers("no data").is_err());
    }

    #[test]
    fn mission_identity_teme_velocity_includes_the_earth_rotation_rate() {
        // Vallado AIAA 2006-6753 Rev 3 Appendix E, case 00005 at its epoch.
        // With zero polar motion the TEME to ITRF rotation is about z.
        let tai = stkcraft_time::epoch_from_utc_ordinal(2000, 179.78495062).unwrap();
        let p = Vec3::new(7022.46529266, -1400.08296755, 0.03995155);
        let v = Vec3::new(1.893841015, 6.405893759, 4.534807250);
        let eop = Eop::default();
        let (r, w) = transform_state(Frame::Teme, Frame::Itrf, p, v, tai, &eop).unwrap();
        let expected = transform(Frame::Teme, Frame::Itrf, v, tai, &eop).unwrap() - Vec3::new(0.0, 0.0, EARTH_ROTATION_RAD_S).cross(r);
        assert!((w - expected).norm() < 1e-6, "{w:?} vs {expected:?}");
        assert_eq!(transform_state(Frame::Teme, Frame::Teme, p, v, tai, &eop).unwrap(), (p, v));
        assert!(transform_state(Frame::Teme, Frame::Itrf, p, Vec3::new(f64::INFINITY, 0.0, 0.0), tai, &eop).is_err());
    }

    #[test]
    fn transform_rejects_bad_input() {
        let eop = Eop::default();
        assert!(matches!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(f64::NAN, 0.0, 0.0), Epoch::default(), &eop), Err(FrameError::NonFinite)));
        let mut bad = eop.clone();
        bad.xp_arcsec = f64::INFINITY;
        assert!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(1.0, 0.0, 0.0), Epoch::default(), &bad).is_err());
    }

    #[test]
    fn polar_height_comes_from_the_semi_minor_axis() {
        let b = stkcraft_math::WGS84_A_KM * (1. - stkcraft_math::WGS84_F);
        for sign in [-1., 1.] {
            let (lat, _, h) = ecef_to_geodetic(Vec3::new(0., 0., sign * b));
            assert!(h.abs() < 1e-9, "height at WGS84 pole: {h} km");
            assert_eq!(lat, sign * std::f64::consts::FRAC_PI_2);
            // At 1 mm from the rotation axis the offset from b is below
            // double precision. A division by cos(latitude) loses the height.
            let (_, _, near) = ecef_to_geodetic(Vec3::new(1e-6, 0., sign * b));
            assert!(near.abs() < 1e-9);
        }
    }

    #[test]
    fn fixed_heading_uses_the_detic_horizontal_and_marks_singularities() {
        assert!(itrf_geodetic(Vec3::ZERO, Vec3::ZERO).is_none());
        let b = stkcraft_math::WGS84_A_KM * (1. - stkcraft_math::WGS84_F);
        let pole = itrf_geodetic(Vec3::new(0., 0., b), Vec3::ZERO).expect("pole");
        assert_eq!(pole.longitude_rad, None);
        assert_eq!(pole.motion.azimuth, None);
        assert_eq!(pole.motion.elevation, None);
        let west = itrf_geodetic(Vec3::new(stkcraft_math::WGS84_A_KM, 0., 0.), Vec3::new(0., -1., 0.)).expect("equator");
        assert_eq!(west.motion.azimuth, Some(3. * std::f64::consts::FRAC_PI_2));
        assert_eq!(west.motion.height_rate, 0.);
    }

    #[test]
    fn geodetic_round_trip() {
        let p = geodetic_to_ecef(0.6, 1.2, 0.4);
        let (lat, lon, h) = ecef_to_geodetic(p);
        assert!((lat - 0.6).abs() < 1e-7);
        assert!((lon - 1.2).abs() < 1e-7);
        assert!((h - 0.4).abs() < 1e-3);
    }

    mod traces {
        use super::*;
        use std::sync::{Arc, Mutex};
        use stkcraft_trace::Sink;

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
        fn checked_rotations_share_one_active_convention() {
            let rows = traces("frames::active_zxz", || {
                let half = std::f64::consts::FRAC_PI_2;
                let rotation = active_zxz([0., half, 0.]).unwrap();
                let v = rotation.mul_vec(Vec3::new(0., 1., 0.));
                assert!((v.z - 1.).abs() < 1e-14 && v.x == 0. && v.y.abs() < 1e-14);
                assert!(active_zxz([0., 0., f64::INFINITY]).is_none());
            });
            assert_eq!(rows[0]["error"], false);
            assert_eq!(rows[1]["error"], true);
            let tilt = traces("frames::ecliptic_to_equatorial", || {
                let y = Vec3::new(0., 1., 0.);
                let p = ecliptic_to_equatorial(y, std::f64::consts::FRAC_PI_2).unwrap();
                assert!((p.z - 1.).abs() < 1e-14 && p.x == 0. && p.y.abs() < 1e-14);
                assert!(ecliptic_to_equatorial(y, f64::NAN).is_none());
                assert!(ecliptic_to_equatorial(y.scale(f64::INFINITY), 0.).is_none());
            });
            assert_eq!(tilt[0]["error"], false);
            assert_eq!(tilt[1]["error"], true);
        }

        #[test]
        fn pck_direction_and_diagnostics_are_explicit() {
            let rows = traces("frames::pck_axes_to_base", || {
                let half = std::f64::consts::FRAC_PI_2;
                let q = pck_axes_to_base([half, half, 0.]).unwrap();
                for (axis, expected) in [
                    (Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.)),
                    (Vec3::new(0., 1., 0.), Vec3::new(0., 0., 1.)),
                    (Vec3::new(0., 0., 1.), Vec3::new(1., 0., 0.)),
                ] {
                    assert!((q.rotate(axis) - expected).norm() < 1e-14);
                }
                assert!(pck_axes_to_base([0., f64::NAN, 0.]).is_none());
                assert!(pck_axes_to_base([0., 0., f64::MAX]).is_none());
            });
            assert_eq!(rows[0]["input"]["to"], "base");
            assert_eq!(rows[0]["error"], false);
            assert_eq!(rows[1]["error"], true);
        }

        #[test]
        fn direct_eop_validation_traces_each_outcome_without_user_labels() {
            let rows = traces("frames::Eop::validate", || {
                let mut eop = Eop {
                    ut1_minus_utc_s: 0.125,
                    xp_arcsec: -0.25,
                    yp_arcsec: 0.375,
                    source: "finals2000A-A".into(),
                    version: "private-file".into(),
                };
                assert!(eop.validate().is_ok());
                eop.source = "private-path".into();
                eop.ut1_minus_utc_s = f64::NAN;
                assert!(eop.validate().is_err());
                eop.ut1_minus_utc_s = 11.;
                assert!(eop.validate().is_err());
                eop.ut1_minus_utc_s = 0.;
                eop.yp_arcsec = -3.;
                assert!(eop.validate().is_err());
            });
            assert_eq!(rows.len(), 4);
            assert_eq!(rows[0]["input"]["source"], "finals2000A-A");
            assert_eq!(rows[0]["input"]["ut1_minus_utc_s"], 0.125);
            assert_eq!(rows[0]["input"]["xp_arcsec"], -0.25);
            assert_eq!(rows[0]["input"]["yp_arcsec"], 0.375);
            assert_eq!(rows[0]["error"], false);
            assert_eq!(rows[0]["output"]["valid"], true);
            for (row, reason) in rows.iter().skip(1).zip(["non-finite value", "UT1-UTC out of range", "polar motion out of range"]) {
                assert_eq!(row["input"]["source"], "external");
                assert_eq!(row["error"], true);
                assert_eq!(row["output"]["valid"], false);
                assert_eq!(row["output"]["reason"], reason);
            }
            assert!(!json!(rows).to_string().contains("private-"));
        }

        #[test]
        fn ned_matrix_records_derived_basis_and_invalid_angles() {
            let rows = traces("frames::ned_matrix", || {
                assert_eq!(ned_matrix(0., 0.).m, [[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]]);
                assert!(!ned_matrix(f64::NAN, 0.).m[0][0].is_finite());
            });
            assert_eq!(rows[0]["input"]["source"], "ENU");
            assert_eq!(rows[0]["output"]["to"], "NED");
            assert_eq!(rows[1]["error"], true);
        }

        #[test]
        fn precession_is_traced_by_mathlib_and_range_errors_by_transform() {
            let t = Epoch::from_tai_nanoseconds(800_000_000 * NANOS_PER_SECOND);
            let p = Vec3::new(7_000.0, 0.0, 0.0);
            let precession = traces("mathlib::frames::precession_iau2006", || {
                transform(Frame::Icrf, Frame::Mod, p, t, &Eop::default()).unwrap();
            });
            assert_eq!(precession.len(), 1);
            assert_eq!(precession[0]["input"]["time_scale"], "TT");
            assert_eq!(precession[0]["input"]["tt_seconds_since_j2000"].as_f64(), Some(centuries_tt(t) * SECONDS_PER_JULIAN_CENTURY));
            let far = Epoch::from_tai_nanoseconds(200_000_000_000_000 * NANOS_PER_SECOND);
            let failed = traces("frames::transform", || {
                assert!(transform(Frame::Icrf, Frame::Mod, p, far, &Eop::default()).is_err());
            });
            assert_eq!(failed[0]["error_class"], "time_out_of_range");
            assert!(failed[0]["output"]["position_km"].is_null());
        }

        #[test]
        fn site_conversion_rejects_folded_latitudes_and_traces_the_public_formula() {
            let rows = traces("frames::geodetic_to_ecef", || {
                let (lat, lon, h) = (39.0206_f64.to_radians(), (-76.82770_f64).to_radians(), 0.019184);
                let pos = geodetic_to_ecef(lat, lon, h);
                let direct = stkcraft_mathlib::formulas::frames::geodetic_to_ecef(lat, lon, h).unwrap();
                assert_eq!([pos.x, pos.y, pos.z], direct);
                let invalid = geodetic_to_ecef(std::f64::consts::PI, 0., 0.);
                assert!([invalid.x, invalid.y, invalid.z].iter().all(|x| x.is_nan()));
            });
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0]["input"]["formula"], "frames.geodetic.wgs84");
            assert_eq!(rows[0]["input"]["height_km"], 0.019184);
            assert!(rows[0]["output"]["ecef_km"][0].is_number());
            assert_eq!(rows[1]["error"], true);
            assert!(rows[1]["output"]["ecef_km"].is_null());
        }

        #[test]
        fn nutation_is_traced_by_mathlib_with_its_time_argument() {
            let t = Epoch::from_tai_nanoseconds(800_000_000 * NANOS_PER_SECOND);
            let records = traces("mathlib::frames::nutation_truncated", || {
                transform(Frame::Icrf, Frame::Tod, Vec3::new(7_000.0, 0.0, 0.0), t, &Eop::default()).unwrap();
            });
            assert!(!records.is_empty());
            assert_eq!(records[0]["input"]["tt_julian_centuries_since_j2000"].as_f64(), Some(centuries_tt(t)));
            assert!(records[0]["output"]["delta_psi_rad"].as_f64().is_some());
        }

        #[test]
        fn transform_traces_frames_epoch_eop_and_result() {
            let t = Epoch::from_tai_nanoseconds(800_000_000_123_456_789);
            let mut output = Vec3::new(0.0, 0.0, 0.0);
            let records = traces("frames::transform", || {
                output = transform(Frame::Icrf, Frame::Itrf, Vec3::new(7_000.0, 0.0, 0.0), t, &Eop::default()).unwrap();
            });
            assert_eq!(records.len(), 1);
            let record = &records[0];
            assert_eq!(record["input"]["from"], "icrf");
            assert_eq!(record["input"]["to"], "itrf");
            assert_eq!(record["input"]["epoch_tai"]["nanoseconds"], 123_456_789);
            assert_eq!(record["input"]["eop"]["ut1_minus_utc_s"], 0.0);
            assert!(record["input"]["eop"].get("source").is_none());
            assert_eq!(record["output"]["position_km"][0].as_f64(), Some(output.x));
            assert!(record["error_class"].is_null());
        }

        #[test]
        fn failures_trace_error_classes_without_output() {
            let bad_eop = Eop { xp_arcsec: f64::INFINITY, ..Eop::default() };
            let transform_records = traces("frames::transform", || {
                assert!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(f64::NAN, 0.0, 0.0), Epoch::default(), &Eop::default()).is_err());
            });
            assert_eq!(transform_records[0]["error_class"], "non_finite");
            assert!(transform_records[0]["output"]["position_km"].is_null());
            let gast_records = traces("frames::gast", || assert!(gast(Epoch::default(), &bad_eop).is_err()));
            assert_eq!(gast_records[0]["error_class"], "invalid_eop");
            let site_records = traces("frames::transform_with_site", || {
                assert!(
                    transform_with_site(Frame::Ecef, Frame::Ned, Vec3::new(1.0, 0.0, 0.0), Epoch::default(), &Eop::default(), f64::NAN, 0.0).is_err()
                );
            });
            assert_eq!(site_records[0]["error_class"], "non_finite");
            let early = traces("frames::ut1_days_since_j2000", || {
                let before_utc_table = Epoch::from_tai_nanoseconds(-1_000_000_000 * NANOS_PER_SECOND);
                assert!(matches!(ut1_days_since_j2000(before_utc_table, &Eop::default()), Err(FrameError::TimeOutOfRange)));
            });
            assert_eq!(early[0]["error_class"], "time_out_of_range");
        }

        #[test]
        fn time_helpers_trace_their_numeric_results() {
            let t = Epoch::from_tai_nanoseconds(ORIGIN_TO_J2000_TT_NS);
            let centuries = traces("frames::centuries_tt", || {
                centuries_tt(t);
            });
            assert_eq!(centuries[0]["output"]["tt_julian_centuries_since_j2000"], 0.0);
            let ut1 = traces("frames::ut1_days_since_j2000", || {
                ut1_days_since_j2000(Epoch::default(), &Eop::default()).unwrap();
            });
            assert_eq!(ut1[0]["output"]["ut1_days_since_j2000"], -0.5);
        }
    }
}
