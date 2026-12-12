//! Near-Earth SGP4, implemented from the public algorithm in Vallado et al.,
//! "Revisiting Spacetrack Report #3" (AIAA 2006-6753) and the public Spacetrack
//! Report #3 equations. No GPL/AGPL implementation was consulted or copied.
//!
//! The returned position is in TEME (the frame SGP4 is defined in), in km.

use stkcraft_math::Vec3;

use crate::{AstroError, Tle};

const RE_KM: f64 = 6378.135; // WGS-72 equatorial radius used by SGP4
const MU_KM3_S2: f64 = 398_600.8; // WGS-72 GM
const J2: f64 = 1.082_616e-3;
const J3: f64 = -2.538_81e-6;
const J4: f64 = -1.655_97e-6;
const X2O3: f64 = 2.0 / 3.0;
const TEMP4: f64 = 1.5e-12;
const TAU: f64 = std::f64::consts::TAU;
const DEEP_SPACE_PERIOD_MIN: f64 = 225.0;

fn xke() -> f64 {
    stkcraft_trace::function(
        "sgp4::xke",
        || serde_json::json!({}),
        || 60.0 / (RE_KM * RE_KM * RE_KM / MU_KM3_S2).sqrt(),
        |value| serde_json::json!({"value":value}),
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sgp4 {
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
    aycof: f64,
    xlcof: f64,
    con41: f64,
    x1mth2: f64,
    x7thm1: f64,
}

impl Sgp4 {
    pub(crate) fn from_tle(tle: &Tle) -> Result<Self, AstroError> {
        stkcraft_trace::function(
            "Sgp4::from_tle",
            || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar}}),
            || {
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

                let ak = (xke / no_kozai).powf(X2O3);
                let d1 = 0.75 * J2 * (3.0 * cosio2 - 1.0) / (rteosq * omeosq);
                let mut del = d1 / (ak * ak);
                let adel = ak * (1.0 - del * del - del * (1.0 / 3.0 + 134.0 * del * del / 81.0));
                del = d1 / (adel * adel);
                let no_unkozai = no_kozai / (1.0 + del);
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
                let isimp = rp < 220.0 / RE_KM + 1.0;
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

                let cc2 = coef1 * no_unkozai * (ao * (1.0 + 1.5 * etasq + eeta * (4.0 + etasq)));
                let cc1 = tle.bstar * cc2;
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
                let xlcof = if (cosio + 1.0).abs() > TEMP4 {
                    -0.25 * j3oj2 * sinio * (3.0 + 5.0 * cosio) / (1.0 + cosio)
                } else {
                    -0.25 * j3oj2 * sinio * (3.0 + 5.0 * cosio) / TEMP4
                };
                let aycof = -0.5 * j3oj2 * sinio;
                let delmo = (1.0 + eta * mo.cos()).powi(3);
                let sinmao = mo.sin();
                let x7thm1 = 7.0 * cosio2 - 1.0;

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

                let period_min = TAU / no_unkozai;
                if !period_min.is_finite() {
                    return Err(AstroError::Propagation("invalid mean motion"));
                }
                if period_min >= DEEP_SPACE_PERIOD_MIN {
                    return Err(AstroError::Propagation("deep-space (SDP4) is not implemented; a near-Earth TLE is required"));
                }

                Ok(Self {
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
                    aycof,
                    xlcof,
                    con41,
                    x1mth2,
                    x7thm1,
                })
            },
            |value| match value {
                Ok(v) => serde_json::json!({"result":"ok","coefficients":format!("{v:?}")}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub(crate) fn state_km(&self, minutes: f64) -> Result<(Vec3, Vec3), AstroError> {
        stkcraft_trace::function(
            "Sgp4::state_km",
            || serde_json::json!({"coefficients":format!("{self:?}"),"minutes":minutes}),
            || {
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
                let mut nodem = nodedf + self.nodecf * t2;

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
                let mut nm = self.no_unkozai;
                let mut em = self.ecco;
                let inclm = self.inclo;

                if nm <= 0.0 {
                    return Err(AstroError::Propagation("mean motion became non-positive"));
                }
                let am = (xke / nm).powf(X2O3) * tempa * tempa;
                if !am.is_finite() || am <= 0.0 {
                    return Err(AstroError::Propagation("semi-major axis became invalid"));
                }
                nm = xke / am.powf(1.5);
                em -= tempe;
                if em >= 1.0 || em < -0.001 || !em.is_finite() {
                    return Err(AstroError::Propagation("eccentricity left the supported range"));
                }
                if em < 1.0e-6 {
                    em = 1.0e-6;
                }

                mm += self.no_unkozai * templ;
                let xlm = mm + argpm + nodem;
                nodem = nodem.rem_euclid(TAU);
                argpm = argpm.rem_euclid(TAU);
                let xlm = xlm.rem_euclid(TAU);
                mm = (xlm - argpm - nodem).rem_euclid(TAU);

                let mut xincp = inclm;
                let mut argpp = argpm;
                let mut nodep = nodem;
                let mp = mm;
                let ep = em;
                let sinip = xincp.sin();
                let cosip = xincp.cos();
                if xincp < 0.0 {
                    xincp = -xincp;
                    nodep += std::f64::consts::PI;
                    argpp -= std::f64::consts::PI;
                }
                if !(0.0..=1.0).contains(&ep) {
                    return Err(AstroError::Propagation("eccentricity out of range after drag"));
                }

                // long-period periodics
                let axnl = ep * argpp.cos();
                let temp = 1.0 / (am * (1.0 - ep * ep));
                let aynl = ep * argpp.sin() + temp * self.aycof;
                let xl = mp + argpp + nodep + temp * self.xlcof * axnl;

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

                let mrt = rl * (1.0 - 1.5 * temp2 * betal * self.con41) + 0.5 * temp1 * self.x1mth2 * cos2u;
                su -= 0.25 * temp2 * self.x7thm1 * sin2u;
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
                let mvt = rdotl - nm * temp1 * self.x1mth2 * sin2u / xke;
                let rvdot = rvdotl + nm * temp1 * (self.x1mth2 * cos2u + 1.5 * self.con41) / xke;
                let vkmpersec = RE_KM * xke / 60.0;
                let r = Vec3::new(ux, uy, uz).scale(mrt * RE_KM);
                let v = Vec3::new(mvt * ux + rvdot * vx, mvt * uy + rvdot * vy, mvt * uz + rvdot * vz).scale(vkmpersec);
                if !r.x.is_finite() || !r.y.is_finite() || !r.z.is_finite() || !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
                    return Err(AstroError::Propagation("non-finite SGP4 state"));
                }
                Ok((r, v))
            },
            |value| match value {
                Ok((r, v)) => serde_json::json!({"result":"ok","position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"frame":"TEME"}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub(crate) fn position_km(&self, minutes: f64) -> Result<Vec3, AstroError> {
        stkcraft_trace::function(
            "Sgp4::position_km",
            || serde_json::json!({"coefficients":format!("{self:?}"),"minutes":minutes}),
            || self.state_km(minutes).map(|(position, _)| position),
            |value| match value {
                Ok(v) => serde_json::json!({"result":"ok","position_km":[v.x,v.y,v.z],"frame":"TEME"}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }
}
