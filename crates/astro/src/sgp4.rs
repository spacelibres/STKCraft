//! Near-Earth and deep-space SGP4, implemented from the public algorithm in Vallado et al.,
//! "Revisiting Spacetrack Report #3" (AIAA 2006-6753) and the public Spacetrack
//! Report #3 equations. No GPL/AGPL implementation was consulted or copied.
//!
//! The returned position is in TEME (the frame SGP4 is defined in), in km.

mod deep;

use deep::Deep;
use stkcraft_math::Vec3;
use stkcraft_trace::{function_result, json};

use crate::{AstroError, State, Tle};
use stkcraft_modules::{SGP4_DEEP_SPACE_PERIOD_MIN, SGP4_INITL_FORMULA};

const RE_KM: f64 = 6378.135; // WGS-72 equatorial radius used by SGP4
const MU_KM3_S2: f64 = 398_600.8; // WGS-72 GM
const J2: f64 = 1.082_616e-3;
const J3: f64 = -2.538_81e-6;
const J4: f64 = -1.655_97e-6;
const X2O3: f64 = 2.0 / 3.0;
const TEMP4: f64 = 1.5e-12;
const TAU: f64 = std::f64::consts::TAU;

fn xke() -> f64 {
    60.0 / (RE_KM * RE_KM * RE_KM / MU_KM3_S2).sqrt()
}

// Angular elements in radians, mean motion in radians per minute.
#[derive(Clone, Copy, Debug)]
struct MeanElements {
    em: f64,
    inclm: f64,
    nodem: f64,
    argpm: f64,
    mm: f64,
    nm: f64,
}

/// WGS-72 mean-motion recovery and the selected propagation branch.
/// Resonance denotes the nominal geopotential term, not an exact period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sgp4Info {
    pub recovered_mean_motion_rad_min: f64,
    pub recovered_period_minutes: f64,
    pub deep_space: bool,
    pub resonance_hours: Option<u8>,
}

/// Immutable WGS-72 coefficients for repeated TEME queries. Rebuild after
/// changing the input TLE. No mutable integration history is shared.
#[derive(Clone, Debug)]
pub struct Sgp4 {
    deep: Option<Deep>,
    isimp: bool,
    no_unkozai: f64,
    ecco: f64,
    inclo: f64,
    mo: f64,
    argpo: f64,
    nodeo: f64,
    bstar: f64,
    cc1: f64,
    cc4: f64,
    cc5: f64,
    d2: f64,
    d3: f64,
    d4: f64,
    t2cof: f64,
    t3cof: f64,
    t4cof: f64,
    t5cof: f64,
    omgcof: f64,
    xmcof: f64,
    nodecf: f64,
    eta: f64,
    delmo: f64,
    sinmao: f64,
    mdot: f64,
    argpdot: f64,
    nodedot: f64,
}

impl Sgp4 {
    /// Select the branch once using the corrected period. The epoch uses
    /// the TLE year and nominal UTC day, without a terrestrial time offset.
    /// Type 4 requires SGP4-XP and cannot be used with this model.
    pub fn from_tle(tle: &Tle) -> Result<Self, AstroError> {
        // Column 63 selects the ephemeris type. Never silently apply the
        // ordinary SGP4 equations to an SGP4-XP fit.
        let requires_xp = tle.line1.as_bytes().get(62) == Some(&b'4');
        let result: Result<Self, AstroError> = (|| {
            if requires_xp {
                return Err(AstroError::Propagation("TLE ephemeris type 4 requires SGP4-XP"));
            }
            if !tle.mean_motion_rev_day.is_finite() || tle.mean_motion_rev_day <= 0.0 {
                return Err(AstroError::InvalidTle("mean motion must be positive and finite"));
            }
            let ecco = tle.eccentricity;
            if !(0.0..1.0).contains(&ecco) {
                return Err(AstroError::InvalidTle("eccentricity out of range"));
            }
            let inclo = tle.inclination_deg.to_radians();
            let raan = tle.raan_deg.to_radians();
            let argpo = tle.arg_perigee_deg.to_radians();
            let mo = tle.mean_anomaly_deg.to_radians();
            if ![inclo, raan, argpo, mo].iter().all(|v| v.is_finite()) {
                return Err(AstroError::InvalidTle("non-finite orbital angle"));
            }

            let xke = xke();
            let j3oj2 = J3 / J2;
            let no_kozai = tle.mean_motion_rev_day * TAU / 1440.0;

            // ---------- initl ----------
            let eccsq = ecco * ecco;
            let omeosq = 1.0 - eccsq;
            let rteosq = omeosq.sqrt();
            let cosio = inclo.cos();
            let cosio2 = cosio * cosio;

            // INITL's ao is an intermediate axis. Use its second correction
            // for mean motion, then recover the axis from that motion.
            let init = stkcraft_mathlib::formulas::orbit::sgp4_initl(xke, no_kozai, J2 / 2., inclo, ecco)
                .ok_or(AstroError::Propagation("invalid SGP4 initialization"))?;
            let no_unkozai = no_kozai / (1.0 + init.delo);
            let period_min = TAU / no_unkozai;
            if !period_min.is_finite() || period_min <= 0. {
                return Err(AstroError::Propagation("invalid mean motion"));
            }
            let is_deep = period_min >= SGP4_DEEP_SPACE_PERIOD_MIN;
            // Public elements may have changed since parsing. Deep::new validates
            // the same ordinal in tle_jd, which the near-Earth branch never calls.
            if !is_deep && stkcraft_time::julian::ordinal(tle.epoch_year, tle.epoch_day).is_none() {
                return Err(AstroError::InvalidTle("epoch day out of range"));
            }
            let ao = (xke / no_unkozai).powf(X2O3);
            let sinio = inclo.sin();
            let po = ao * omeosq;
            let con42 = 1.0 - 5.0 * cosio2;
            let con41 = -con42 - cosio2 - cosio2;
            let posq = po * po;
            let rp = ao * (1.0 - ecco);
            if !posq.is_finite() || posq <= 0.0 || !rp.is_finite() || rp <= 0.0 {
                return Err(AstroError::Propagation("invalid orbit geometry"));
            }

            // ---------- near-Earth atmospheric parameters ----------
            let ss = 78.0 / RE_KM + 1.0;
            let qzms2t = ((120.0 - 78.0) / RE_KM).powi(4);
            let isimp = is_deep || rp < 220.0 / RE_KM + 1.0;
            let perige = (rp - 1.0) * RE_KM;
            let mut sfour = ss;
            let mut qzms24 = qzms2t;
            if perige < 156.0 {
                sfour = perige - 78.0;
                if perige < 98.0 {
                    sfour = 20.0;
                }
                qzms24 = ((120.0 - sfour) / RE_KM).powi(4);
                sfour = sfour / RE_KM + 1.0;
            }

            let pinvsq = 1.0 / posq;
            let tsi = 1.0 / (ao - sfour);
            let eta = ao * ecco * tsi;
            let etasq = eta * eta;
            let eeta = ecco * eta;
            let psisq = (1.0 - etasq).abs();
            let coef = qzms24 * tsi.powi(4);
            let coef1 = coef / psisq.powf(3.5);
            let x1mth2 = 1.0 - cosio2;

            // Spacetrack Report No. 3, SGP4 C2 (p. 11). In Earth-radius units
            // k2 = J2/2. Dropping the oblateness term biases C1, hence the
            // quadratic drift in mean longitude, even with a correct epoch state.
            let spherical = ao * (1.0 + 1.5 * etasq + eeta * (4.0 + etasq));
            let oblateness = (3.0 / 8.0) * J2 * con41 * tsi / psisq * (8.0 + etasq * (24.0 + 3.0 * etasq));
            let cc2 = coef1 * no_unkozai * (spherical + oblateness);
            let cc1 = tle.bstar * cc2;
            if !cc1.is_finite() {
                return Err(AstroError::Propagation("invalid SGP4 drag coefficient"));
            }
            let mut cc3 = 0.0;
            if ecco > 1.0e-4 {
                cc3 = -2.0 * coef * tsi * j3oj2 * no_unkozai * sinio / ecco;
            }
            let cc4 = 2.0
                * no_unkozai
                * coef1
                * ao
                * omeosq
                * (eta * (2.0 + 0.5 * etasq) + ecco * (0.5 + 2.0 * etasq)
                    - J2 * tsi / (ao * psisq)
                        * (-3.0 * con41 * (1.0 - 2.0 * eeta + etasq * (1.5 - 0.5 * eeta))
                            + 0.75 * x1mth2 * (2.0 * etasq - eeta * (1.0 + etasq)) * (2.0 * argpo).cos()));
            let cc5 = 2.0 * coef1 * ao * omeosq * (1.0 + 2.75 * (etasq + eeta) + eeta * etasq);

            let cosio4 = cosio2 * cosio2;
            let temp1 = 1.5 * J2 * pinvsq * no_unkozai;
            let temp2 = 0.5 * temp1 * J2 * pinvsq;
            let temp3 = -0.46875 * J4 * pinvsq * pinvsq * no_unkozai;
            let mdot = no_unkozai + 0.5 * temp1 * rteosq * con41 + 0.0625 * temp2 * rteosq * (13.0 - 78.0 * cosio2 + 137.0 * cosio4);
            let argpdot =
                -0.5 * temp1 * con42 + 0.0625 * temp2 * (7.0 - 114.0 * cosio2 + 395.0 * cosio4) + temp3 * (3.0 - 36.0 * cosio2 + 49.0 * cosio4);
            let xhdot1 = -temp1 * cosio;
            let nodedot = xhdot1 + (0.5 * temp2 * (4.0 - 19.0 * cosio2) + 2.0 * temp3 * (3.0 - 7.0 * cosio2)) * cosio;
            let omgcof = tle.bstar * cc3 * argpo.cos();
            let mut xmcof = 0.0;
            if ecco > 1.0e-4 {
                xmcof = -X2O3 * coef * tle.bstar / eeta;
            }
            let nodecf = 3.5 * omeosq * xhdot1 * cc1;
            let t2cof = 1.5 * cc1;
            let delmo = (1.0 + eta * mo.cos()).powi(3);
            let sinmao = mo.sin();

            let mut d2 = 0.0;
            let mut d3 = 0.0;
            let mut d4 = 0.0;
            let mut t3cof = 0.0;
            let mut t4cof = 0.0;
            let mut t5cof = 0.0;
            if !isimp {
                d2 = 4.0 * ao * tsi * cc1 * cc1;
                let temp = d2 * tsi * cc1 / 3.0;
                d3 = (17.0 * ao + sfour) * temp;
                d4 = 0.5 * temp * ao * tsi * (221.0 * ao + 31.0 * sfour) * cc1;
                t3cof = d2 + 2.0 * cc1 * cc1;
                t4cof = 0.25 * (3.0 * d3 + cc1 * (12.0 * d2 + 10.0 * cc1 * cc1));
                t5cof = 0.2 * (3.0 * d4 + 12.0 * cc1 * d3 + 6.0 * d2 * d2 + 15.0 * cc1 * cc1 * (2.0 * d2 + cc1 * cc1));
            }

            let mut model = Self {
                deep: None,
                isimp,
                no_unkozai,
                ecco,
                inclo,
                mo,
                argpo,
                nodeo: raan,
                bstar: tle.bstar,
                cc1,
                cc4,
                cc5,
                d2,
                d3,
                d4,
                t2cof,
                t3cof,
                t4cof,
                t5cof,
                omgcof,
                xmcof,
                nodecf,
                eta,
                delmo,
                sinmao,
                mdot,
                argpdot,
                nodedot,
            };
            if is_deep {
                model.deep = Some(Deep::new(tle, &model)?);
            }
            Ok(model)
        })();
        stkcraft_trace::function_result("astro::Sgp4::from_tle", || {
            stkcraft_trace::json!({
                "input":{"model":"sgp4","formula":SGP4_INITL_FORMULA,"gravity":"WGS72","frame":"teme","epoch_year_utc":tle.epoch_year,
                    "epoch_day_utc":tle.epoch_day,"requires_xp":requires_xp,"mean_motion_rev_day":tle.mean_motion_rev_day,
                    "inclination_deg":tle.inclination_deg,"eccentricity":tle.eccentricity,"bstar_per_earth_radius":tle.bstar},
                "output":result.as_ref().ok().map(|s|stkcraft_trace::json!({"c1_per_minute":s.cc1,"deep_space":s.deep.is_some(),"resonance":s.deep.as_ref().map(|d|d.irez),"simplified":s.isimp,"mean_motion_rad_min":s.no_unkozai})),
                "error":result.is_err(),"error_class":result.as_ref().err().map(|e|match e {AstroError::InvalidTle(_)=>"invalid_tle",AstroError::Checksum=>"checksum",AstroError::Propagation(_)=>"propagation"})
            })
        });
        result
    }

    /// Read the recovered period and resonance used by this model.
    pub fn info(&self) -> Sgp4Info {
        let info = Sgp4Info {
            recovered_mean_motion_rad_min: self.no_unkozai,
            recovered_period_minutes: TAU / self.no_unkozai,
            deep_space: self.deep.is_some(),
            resonance_hours: match self.deep.as_ref().map(|d| d.irez) {
                Some(1) => Some(24),
                Some(2) => Some(12),
                _ => None,
            },
        };
        function_result("astro::Sgp4::info", || {
            json!({
                "input":{"gravity":"WGS72","motion_rad_min":self.no_unkozai},
                "output":{"period_min":info.recovered_period_minutes,"deep_space":info.deep_space,"resonance_hours":info.resonance_hours},
                "error":false
            })
        });
        info
    }

    /// TEME position (km) and velocity (km/s) at signed elapsed minutes
    /// from the TLE epoch. Each sample is independent of query order.
    pub fn state_km(&self, minutes: f64) -> Result<State, AstroError> {
        let result = (|| {
            if !minutes.is_finite() {
                return Err(AstroError::Propagation("propagation time must be finite"));
            }
            let t = minutes;
            let xmdf = self.mo + self.mdot * t;
            let argpdf = self.argpo + self.argpdot * t;
            let nodedf = self.nodeo + self.nodedot * t;
            let mut argpm = argpdf;
            let mut mm = xmdf;
            let t2 = t * t;
            let mut tempa = 1.0 - self.cc1 * t;
            let mut tempe = self.bstar * self.cc4 * t;
            let mut templ = self.t2cof * t2;
            let nodem = nodedf + self.nodecf * t2;

            if !self.isimp {
                let delomg = self.omgcof * t;
                let delmtemp = 1.0 + self.eta * xmdf.cos();
                let delm = self.xmcof * (delmtemp * delmtemp * delmtemp - self.delmo);
                let temp = delomg + delm;
                mm = xmdf + temp;
                argpm = argpdf - temp;
                let t3 = t2 * t;
                let t4 = t3 * t;
                tempa = tempa - self.d2 * t2 - self.d3 * t3 - self.d4 * t4;
                tempe += self.bstar * self.cc5 * (mm.sin() - self.sinmao);
                templ = templ + self.t3cof * t3 + t4 * (self.t4cof + t * self.t5cof);
            }

            let xke = xke();
            let initial = MeanElements { em: self.ecco, inclm: self.inclo, nodem, argpm, mm, nm: self.no_unkozai };
            let mut mean = if let Some(deep) = &self.deep { deep.secular(t, self, initial)? } else { initial };
            if mean.nm <= 0.0 {
                return Err(AstroError::Propagation("mean motion became non-positive"));
            }
            let am = (xke / mean.nm).powf(X2O3) * tempa * tempa;
            if !am.is_finite() || am <= 0.0 {
                return Err(AstroError::Propagation("semi-major axis became invalid"));
            }
            mean.nm = xke / am.powf(1.5);
            mean.em -= tempe;
            if !(-0.001..1.0).contains(&mean.em) {
                return Err(AstroError::Propagation("eccentricity left the supported range"));
            }
            mean.em = mean.em.max(1.0e-6);
            mean.mm += self.no_unkozai * templ;
            let xlm = (mean.mm + mean.argpm + mean.nodem).rem_euclid(TAU);
            mean.nodem = mean.nodem.rem_euclid(TAU);
            mean.argpm = mean.argpm.rem_euclid(TAU);
            mean.mm = (xlm - mean.argpm - mean.nodem).rem_euclid(TAU);

            if let Some(deep) = &self.deep {
                deep.periodic(t, &mut mean)?;
            }
            let MeanElements { em: ep, inclm: xincp, nodem: nodep, argpm: argpp, mm: mp, nm } = mean;

            // Deep-space periodic terms can move the inclination. Evaluate
            // both long- and short-period coefficients at the updated angle.
            let sinip = xincp.sin();
            let cosip = xincp.cos();
            let cosip2 = cosip * cosip;
            let con41 = -(1. - 5. * cosip2) - cosip2 - cosip2;
            let x1mth2 = 1. - cosip2;
            let x7thm1 = 7. * cosip2 - 1.;
            let aycof = -0.5 * (J3 / J2) * sinip;
            let xlcof = -0.25 * (J3 / J2) * sinip * (3. + 5. * cosip) / (1. + cosip).max(TEMP4);

            // long-period periodics
            let axnl = ep * argpp.cos();
            let temp = 1.0 / (am * (1.0 - ep * ep));
            let aynl = ep * argpp.sin() + temp * aycof;
            let xl = mp + argpp + nodep + temp * xlcof * axnl;

            // Kepler's equation
            let u = (xl - nodep).rem_euclid(TAU);
            let mut eo1 = u;
            let mut tem5: f64 = 1.0;
            let mut ktr = 1;
            while tem5.abs() >= 1.0e-12 && ktr <= 10 {
                let (sineo1, coseo1) = eo1.sin_cos();
                let denom = 1.0 - coseo1 * axnl - sineo1 * aynl;
                if denom.abs() < 1.0e-14 {
                    return Err(AstroError::Propagation("Kepler iteration is singular"));
                }
                tem5 = (u - aynl * coseo1 + axnl * sineo1 - eo1) / denom;
                if tem5.abs() >= 0.95 {
                    tem5 = if tem5 > 0.0 { 0.95 } else { -0.95 };
                }
                eo1 += tem5;
                ktr += 1;
            }
            let (sineo1, coseo1) = eo1.sin_cos();

            // short-period preliminaries
            let ecose = axnl * coseo1 + aynl * sineo1;
            let esine = axnl * sineo1 - aynl * coseo1;
            let el2 = axnl * axnl + aynl * aynl;
            let pl = am * (1.0 - el2);
            if !pl.is_finite() || pl < 0.0 {
                return Err(AstroError::Propagation("semi-latus rectum became negative"));
            }
            let rl = am * (1.0 - ecose);
            let rdotl = (am.sqrt() * esine) / rl;
            let rvdotl = pl.sqrt() / rl;
            let betal = (1.0 - el2).sqrt();
            if !betal.is_finite() || betal <= 0.0 {
                return Err(AstroError::Propagation("invalid beta angle"));
            }
            let temp = esine / (1.0 + betal);
            let sinu = am / rl * (sineo1 - aynl - axnl * temp);
            let cosu = am / rl * (coseo1 - axnl + aynl * temp);
            let mut su = sinu.atan2(cosu);
            let sin2u = (cosu + cosu) * sinu;
            let cos2u = 1.0 - 2.0 * sinu * sinu;
            let temp = 1.0 / pl;
            let temp1 = 0.5 * J2 * temp;
            let temp2 = temp1 * temp;

            let mrt = rl * (1.0 - 1.5 * temp2 * betal * con41) + 0.5 * temp1 * x1mth2 * cos2u;
            su -= 0.25 * temp2 * x7thm1 * sin2u;
            let xnode = nodep + 1.5 * temp2 * cosip * sin2u;
            let xinc = xincp + 1.5 * temp2 * cosip * sinip * cos2u;

            // orientation vectors
            let (sinsu, cossu) = su.sin_cos();
            let (snod, cnod) = xnode.sin_cos();
            let (sini, cosi) = xinc.sin_cos();
            let xmx = -snod * cosi;
            let xmy = cnod * cosi;
            let ux = xmx * sinsu + cnod * cossu;
            let uy = xmy * sinsu + snod * cossu;
            let uz = sini * sinsu;
            let vx = xmx * cossu - cnod * sinsu;
            let vy = xmy * cossu - snod * sinsu;
            let vz = sini * cossu;
            let mvt = rdotl - nm * temp1 * x1mth2 * sin2u / xke;
            let rvdot = rvdotl + nm * temp1 * (x1mth2 * cos2u + 1.5 * con41) / xke;
            let vkmpersec = RE_KM * xke / 60.0;
            let r = Vec3::new(ux, uy, uz).scale(mrt * RE_KM);
            let v = Vec3::new(mvt * ux + rvdot * vx, mvt * uy + rvdot * vy, mvt * uz + rvdot * vz).scale(vkmpersec);
            if !r.x.is_finite() || !r.y.is_finite() || !r.z.is_finite() || !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
                return Err(AstroError::Propagation("non-finite SGP4 state"));
            }
            Ok(State { position_km: r, velocity_km_s: v })
        })();
        function_result("astro::Sgp4::state_km", || {
            json!({
                "input":{"minutes_after_tle_epoch":minutes,"model":"sgp4","gravity":"WGS72","motion_rad_min":self.no_unkozai,
                    "deep_space":self.deep.is_some(),"resonance":self.deep.as_ref().map(|d|d.irez),"frame":"TEME"},
                "output":result.as_ref().ok().map(|State{position_km:r,velocity_km_s:v}|json!({"km":[r.x,r.y,r.z],"km_s":[v.x,v.y,v.z]})),
                "error":result.is_err()
            })
        });
        result
    }

    pub(crate) fn position_km(&self, minutes: f64) -> Result<Vec3, AstroError> {
        // Keep the original near-only convenience API explicit. Mission
        // propagation calls state_km directly for both branches.
        let result = if self.deep.is_some() {
            Err(AstroError::Propagation("near-Earth position requires a near-Earth TLE"))
        } else {
            self.state_km(minutes).map(|s| s.position_km)
        };
        function_result("astro::Sgp4::position_km", || {
            json!({
                "input":{"minutes_after_tle_epoch":minutes,"model":"sgp4","gravity":"WGS72","frame":"TEME","deep_space":self.deep.is_some()},
                "output":result.as_ref().ok().map(|r|json!({"km":[r.x,r.y,r.z]})),"error":result.is_err()
            })
        });
        result
    }
}
