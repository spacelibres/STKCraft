//! Reference frames and Earth orientation. Internal state is ICRF. M2 adds the IAU 2006
//! precession and a low-accuracy four-term nutation series (Meeus ch. 22, about 0.5"; not IAU
//! 2000A), both from `stkcraft-mathlib`, EOP-driven ITRF, TEME,
//! and local NED/ENU helpers. Algorithms are written from public equations; no GPL code copied.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fmt;
use stkcraft_math::{Mat3, Vec3};

/// Rotation from an orbit's perifocal axes into its ICRF-aligned reference axes.
/// Angles are right ascension of ascending node, inclination and argument of periapsis, in radians.
pub fn perifocal_to_icrf(node: f64, inclination: f64, periapsis: f64) -> Mat3 {
    Mat3::rot_z(node).mul_mat(Mat3::rot_x(inclination)).mul_mat(Mat3::rot_z(periapsis))
}
use stkcraft_time::{Epoch, TimeSpan, tai_minus_utc, utc_date};
use stkcraft_trace::{Value, json};

pub const EARTH_ROTATION_RAD_S: f64 = 7.292_115_0e-5;
pub const J2000_JD: f64 = 2_451_545.0;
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
    }

    /// Parse a tolerant subset of IERS finals/C04 text. Two line forms are accepted:
    /// YYYY MM DD xp_arcsec yp_arcsec ut1_minus_utc_s, and the finals-like
    /// YY MM DD MJD I|P xp yp ut1. Header/comment lines are skipped; bad values are errors.
    pub fn parse_iers(text: &str) -> Result<Vec<EopEntry>, FrameError> {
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
    if !(1960..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(FrameError::InvalidEop("date out of range"));
    }
    let month = u32::try_from(month).map_err(|_| FrameError::InvalidEop("month"))?;
    let day = u32::try_from(day).map_err(|_| FrameError::InvalidEop("day"))?;
    let dt = utc_date(year, month, day).map_err(|_| FrameError::InvalidEop("date"))?;
    Ok(dt.timestamp() as f64 / 86_400.0 + 40_587.0)
}

fn validate_entry(mjd: f64, year: i32, month: i32, day: i32, xp: f64, yp: f64, ut1: f64) -> Result<(), FrameError> {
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
    let result = ut1_days_since_j2000_untraced(t, eop);
    stkcraft_trace::function_result("frames::ut1_days_since_j2000", || {
        json!({
            "input": {"epoch_tai": epoch_json(t), "eop": eop_json(eop)},
            "output": {"ut1_days_since_j2000": result.as_ref().ok()},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

fn ut1_days_since_j2000_untraced(t: Epoch, eop: &Eop) -> Result<f64, FrameError> {
    eop.validate()?;
    let utc = t.to_utc().map_err(|_| FrameError::TimeOutOfRange)?;
    let tai_utc = tai_minus_utc(utc.timestamp()).map_err(|_| FrameError::TimeOutOfRange)?;
    let shift = i128::from(tai_utc - stkcraft_time::TAI_EPOCH_OFFSET) * NANOS_PER_SECOND;
    let utc_ns = t.tai_nanoseconds().checked_sub(shift).ok_or(FrameError::TimeOutOfRange)?;
    Ok(days_between(ORIGIN_TO_J2000_NOON_NS, utc_ns) + eop.ut1_minus_utc_s / 86_400.0)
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

fn to_icrf(frame: Frame, p: Vec3, t: Epoch, eop: &Eop) -> Result<Vec3, FrameError> {
    match frame {
        Frame::Icrf | Frame::Gcrf => Ok(p),
        Frame::J2000 => Ok(frame_bias_j2000_to_icrf().mul_vec(p)),
        Frame::Ecef | Frame::Itrf | Frame::Fixed => Ok(icrf_to_itrf_matrix(t, eop)?.transpose().mul_vec(p)),
        Frame::Mod => Ok(frame_bias_j2000_to_icrf().mul_mat(precession_matrix(t)?.transpose()).mul_vec(p)),
        Frame::Tod => Ok(frame_bias_j2000_to_icrf().mul_mat(icrf_to_tod_matrix_no_bias(t)?.transpose()).mul_vec(p)),
        Frame::Teme => Ok(icrf_to_tod_matrix(t)?.transpose().mul_mat(teme_to_tod_matrix(t)?).mul_vec(p)),
        Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
    }
}

fn from_icrf(frame: Frame, p: Vec3, t: Epoch, eop: &Eop) -> Result<Vec3, FrameError> {
    match frame {
        Frame::Icrf | Frame::Gcrf => Ok(p),
        Frame::J2000 => Ok(frame_bias_icrf_to_j2000().mul_vec(p)),
        Frame::Ecef | Frame::Itrf | Frame::Fixed => Ok(icrf_to_itrf_matrix(t, eop)?.mul_vec(p)),
        Frame::Mod => Ok(precession_matrix(t)?.mul_mat(frame_bias_icrf_to_j2000()).mul_vec(p)),
        Frame::Tod => Ok(icrf_to_tod_matrix(t)?.mul_vec(p)),
        Frame::Teme => Ok(icrf_to_tod_matrix(t)?.transpose().mul_mat(teme_to_tod_matrix(t)?).transpose().mul_vec(p)),
        Frame::Ned | Frame::Enu => Err(FrameError::MissingObserver),
    }
}

/// Transform a position between global frames at a TAI epoch and EOP. NED/ENU require
/// transform_with_site (an observer latitude/longitude).
pub fn transform(from: Frame, to: Frame, p: Vec3, t: Epoch, eop: &Eop) -> Result<Vec3, FrameError> {
    let result = transform_untraced(from, to, p, t, eop);
    stkcraft_trace::function_result("frames::transform", || {
        json!({
            "input": {"from": from.as_str(), "to": to.as_str(), "position_km": vector_json(p), "epoch_tai": epoch_json(t), "eop": eop_json(eop)},
            "output": {"position_km": result.as_ref().ok().map(|v| vector_json(*v))},
            "error_class": result.as_ref().err().map(error_class),
        })
    });
    result
}

fn transform_untraced(from: Frame, to: Frame, p: Vec3, t: Epoch, eop: &Eop) -> Result<Vec3, FrameError> {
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
}

// ---------- local NED / ENU ----------

fn ned_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    let (slat, clat) = lat_rad.sin_cos();
    let (slon, clon) = lon_rad.sin_cos();
    Mat3 { m: [[-slat * clon, -slat * slon, clat], [-slon, clon, 0.0], [-clat * clon, -clat * slon, -slat]] }
}

fn enu_matrix(lat_rad: f64, lon_rad: f64) -> Mat3 {
    let (slat, clat) = lat_rad.sin_cos();
    let (slon, clon) = lon_rad.sin_cos();
    Mat3 { m: [[-slon, clon, 0.0], [-slat * clon, -slat * slon, clat], [clat * clon, clat * slon, slat]] }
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
    use stkcraft_math::Mat3;

    fn site() -> (f64, f64) {
        (0.6, 1.2)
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
        for row in 0..3 {
            for column in 0..3 {
                assert!((bias[row][column] - published[row][column]).abs() < 1e-14, "rb[{row}][{column}] = {}", bias[row][column]);
                assert!((through_transform[row][column] - published[row][column]).abs() < 1e-14, "transform [{row}][{column}]");
            }
        }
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
    fn transform_rejects_bad_input() {
        let eop = Eop::default();
        assert!(matches!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(f64::NAN, 0.0, 0.0), Epoch::default(), &eop), Err(FrameError::NonFinite)));
        let mut bad = eop.clone();
        bad.xp_arcsec = f64::INFINITY;
        assert!(transform(Frame::Icrf, Frame::Itrf, Vec3::new(1.0, 0.0, 0.0), Epoch::default(), &bad).is_err());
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
