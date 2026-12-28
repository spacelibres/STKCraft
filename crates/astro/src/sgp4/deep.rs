//! Solar and lunar perturbations and Earth resonance for the deep-space
//! branch of SGP4. Mean elements and the WGS-72 state conversion stay in
//! the parent module, including the single recovered-period decision.

use super::{AstroError, MeanElements, Sgp4, Tle, X2O3, xke};
use std::f64::consts::{PI, TAU};
use stkcraft_trace::{function_result, json};

const ROTATION_RAD_MIN: f64 = 4.375_269_088_011_3e-3;
use stkcraft_modules::{SGP4_MAX_RESONANCE_STEPS as MAX_STEPS, SGP4_RESONANCE_STEP_MIN as RESONANCE_STEP_MIN};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Deep {
    pub(super) irez: i32,
    gsto: f64,
    d2201: f64,
    d2211: f64,
    d3210: f64,
    d3222: f64,
    d4410: f64,
    d4422: f64,
    d5220: f64,
    d5232: f64,
    d5421: f64,
    d5433: f64,
    dedt: f64,
    didt: f64,
    dmdt: f64,
    dnodt: f64,
    domdt: f64,
    del1: f64,
    del2: f64,
    del3: f64,
    xfact: f64,
    xlamo: f64,
    e3: f64,
    ee2: f64,
    peo: f64,
    pgho: f64,
    pho: f64,
    pinco: f64,
    plo: f64,
    se2: f64,
    se3: f64,
    sgh2: f64,
    sgh3: f64,
    sgh4: f64,
    sh2: f64,
    sh3: f64,
    si2: f64,
    si3: f64,
    sl2: f64,
    sl3: f64,
    sl4: f64,
    xgh2: f64,
    xgh3: f64,
    xgh4: f64,
    xh2: f64,
    xh3: f64,
    xi2: f64,
    xi3: f64,
    xl2: f64,
    xl3: f64,
    xl4: f64,
    zmol: f64,
    zmos: f64,
}

#[allow(dead_code)]
struct Dscom {
    snodm: f64,
    cnodm: f64,
    sinim: f64,
    cosim: f64,
    sinomm: f64,
    cosomm: f64,
    day: f64,
    e3: f64,
    ee2: f64,
    em: f64,
    emsq: f64,
    gam: f64,
    rtemsq: f64,
    se2: f64,
    se3: f64,
    sgh2: f64,
    sgh3: f64,
    sgh4: f64,
    sh2: f64,
    sh3: f64,
    si2: f64,
    si3: f64,
    sl2: f64,
    sl3: f64,
    sl4: f64,
    s1: f64,
    s2: f64,
    s3: f64,
    s4: f64,
    s5: f64,
    s6: f64,
    s7: f64,
    ss1: f64,
    ss2: f64,
    ss3: f64,
    ss4: f64,
    ss5: f64,
    ss6: f64,
    ss7: f64,
    sz1: f64,
    sz2: f64,
    sz3: f64,
    sz11: f64,
    sz12: f64,
    sz13: f64,
    sz21: f64,
    sz22: f64,
    sz23: f64,
    sz31: f64,
    sz32: f64,
    sz33: f64,
    xgh2: f64,
    xgh3: f64,
    xgh4: f64,
    xh2: f64,
    xh3: f64,
    xi2: f64,
    xi3: f64,
    xl2: f64,
    xl3: f64,
    xl4: f64,
    zmol: f64,
    zmos: f64,
    z1: f64,
    z2: f64,
    z3: f64,
    z11: f64,
    z12: f64,
    z13: f64,
    z21: f64,
    z22: f64,
    z23: f64,
    z31: f64,
    z32: f64,
    z33: f64,
}

fn gstime(jdut1: f64) -> f64 {
    let tut1 = (jdut1 - stkcraft_time::julian::J2000_JD) / 36_525.0;
    let mut temp = -6.2e-6 * tut1 * tut1 * tut1 + 0.093_104 * tut1 * tut1 + (876_600.0 * 3600.0 + 8_640_184.812_866) * tut1 + 67_310.548_41;
    temp = (temp * PI / 180.0 / 240.0) % TAU;
    if temp < 0.0 {
        temp += TAU;
    }
    function_result("astro::sgp4::gstime", || {
        json!({
            "input":{"jd_ut1_approx_utc":jdut1,"source":"TLE","model":"SGP4"},
            "output":{"gst_rad":temp},"error":!temp.is_finite()
        })
    });
    temp
}

fn tle_jd(tle: &Tle) -> Result<f64, AstroError> {
    let result = stkcraft_time::julian::ordinal(tle.epoch_year, tle.epoch_day)
        .map(|date| stkcraft_time::julian::midnight(date).jd + tle.epoch_day.fract())
        .ok_or(AstroError::InvalidTle("TLE epoch year or day"));
    function_result("astro::sgp4::tle_jd", || {
        json!({
            "input":{"year_utc":tle.epoch_year,"day_utc":tle.epoch_day,"source":"TLE"},
            "output":{"jd_utc":result.as_ref().ok()},"error":!result.as_ref().is_ok_and(|jd|jd.is_finite())
        })
    });
    result
}

fn dscom(epoch: f64, ep: f64, argpp: f64, tc: f64, inclp: f64, nodep: f64, np: f64) -> Dscom {
    let zes = 0.01675;
    let zel = 0.054_90;
    let c1ss = 2.986_479_7e-6;
    let c1l = 4.796_806_5e-7;
    let zsinis = 0.397_854_16;
    let zcosis = 0.917_448_67;
    let zcosgs = 0.194_590_5;
    let zsings = -0.980_884_58;

    let nm = np;
    let em = ep;
    let snodm = nodep.sin();
    let cnodm = nodep.cos();
    let sinomm = argpp.sin();
    let cosomm = argpp.cos();
    let sinim = inclp.sin();
    let cosim = inclp.cos();
    let emsq = em * em;
    let betasq = 1.0 - emsq;
    let rtemsq = betasq.sqrt();
    let day = epoch + 18_261.5 + tc / 1_440.0;
    let xnodce = (4.523_602_0 - 9.242_202_9e-4 * day) % TAU;
    let stem = xnodce.sin();
    let ctem = xnodce.cos();
    let zcosil = 0.913_751_64 - 0.035_680_96 * ctem;
    let zsinil = (1.0 - zcosil * zcosil).max(0.0).sqrt();
    let zsinhl = 0.089_683_511 * stem / zsinil.max(1e-15);
    let zcoshl = (1.0 - zsinhl * zsinhl).max(0.0).sqrt();
    let gam = 5.835_151_4 + 0.001_944_368_0 * day;
    let mut zx = 0.397_854_16 * stem / zsinil.max(1e-15);
    let zy = zcoshl * ctem + 0.917_448_67 * zsinhl * stem;
    zx = zx.atan2(zy);
    zx = gam + zx - xnodce;
    let zcosgl = zx.cos();
    let zsingl = zx.sin();

    let mut zcosg = zcosgs;
    let mut zsing = zsings;
    let mut zcosi = zcosis;
    let mut zsini = zsinis;
    let mut zcosh = cnodm;
    let mut zsinh = snodm;
    let mut cc = c1ss;
    let xnoi = 1.0 / nm;

    let mut ss1 = 0.0;
    let mut ss2 = 0.0;
    let mut ss3 = 0.0;
    let mut ss4 = 0.0;
    let mut ss5 = 0.0;
    let mut ss6 = 0.0;
    let mut ss7 = 0.0;
    let mut sz1 = 0.0;
    let mut sz2 = 0.0;
    let mut sz3 = 0.0;
    let mut sz11 = 0.0;
    let mut sz12 = 0.0;
    let mut sz13 = 0.0;
    let mut sz21 = 0.0;
    let mut sz22 = 0.0;
    let mut sz23 = 0.0;
    let mut sz31 = 0.0;
    let mut sz32 = 0.0;
    let mut sz33 = 0.0;
    let mut s1 = 0.0;
    let mut s2 = 0.0;
    let mut s3 = 0.0;
    let mut s4 = 0.0;
    let mut s5 = 0.0;
    let mut s6 = 0.0;
    let mut s7 = 0.0;
    let mut z1 = 0.0;
    let mut z2 = 0.0;
    let mut z3 = 0.0;
    let mut z11 = 0.0;
    let mut z12 = 0.0;
    let mut z13 = 0.0;
    let mut z21 = 0.0;
    let mut z22 = 0.0;
    let mut z23 = 0.0;
    let mut z31 = 0.0;
    let mut z32 = 0.0;
    let mut z33 = 0.0;

    for lsflg in 0..2 {
        let a1 = zcosg * zcosh + zsing * zcosi * zsinh;
        let a3 = -zsing * zcosh + zcosg * zcosi * zsinh;
        let a7 = -zcosg * zsinh + zsing * zcosi * zcosh;
        let a8 = zsing * zsini;
        let a9 = zsing * zsinh + zcosg * zcosi * zcosh;
        let a10 = zcosg * zsini;
        let a2 = cosim * a7 + sinim * a8;
        let a4 = cosim * a9 + sinim * a10;
        let a5 = -sinim * a7 + cosim * a8;
        let a6 = -sinim * a9 + cosim * a10;

        let x1 = a1 * cosomm + a2 * sinomm;
        let x2 = a3 * cosomm + a4 * sinomm;
        let x3 = -a1 * sinomm + a2 * cosomm;
        let x4 = -a3 * sinomm + a4 * cosomm;
        let x5 = a5 * sinomm;
        let x6 = a6 * sinomm;
        let x7 = a5 * cosomm;
        let x8 = a6 * cosomm;

        z31 = 12.0 * x1 * x1 - 3.0 * x3 * x3;
        z32 = 24.0 * x1 * x2 - 6.0 * x3 * x4;
        z33 = 12.0 * x2 * x2 - 3.0 * x4 * x4;
        z1 = 3.0 * (a1 * a1 + a2 * a2) + z31 * emsq;
        z2 = 6.0 * (a1 * a3 + a2 * a4) + z32 * emsq;
        z3 = 3.0 * (a3 * a3 + a4 * a4) + z33 * emsq;
        z11 = -6.0 * a1 * a5 + emsq * (-24.0 * x1 * x7 - 6.0 * x3 * x5);
        z12 = -6.0 * (a1 * a6 + a3 * a5) + emsq * (-24.0 * (x2 * x7 + x1 * x8) - 6.0 * (x3 * x6 + x4 * x5));
        z13 = -6.0 * a3 * a6 + emsq * (-24.0 * x2 * x8 - 6.0 * x4 * x6);
        z21 = 6.0 * a2 * a5 + emsq * (24.0 * x1 * x5 - 6.0 * x3 * x7);
        z22 = 6.0 * (a4 * a5 + a2 * a6) + emsq * (24.0 * (x2 * x5 + x1 * x6) - 6.0 * (x4 * x7 + x3 * x8));
        z23 = 6.0 * a4 * a6 + emsq * (24.0 * x2 * x6 - 6.0 * x4 * x8);
        z1 = z1 + z1 + betasq * z31;
        z2 = z2 + z2 + betasq * z32;
        z3 = z3 + z3 + betasq * z33;
        s3 = cc * xnoi;
        s2 = -0.5 * s3 / rtemsq;
        s4 = s3 * rtemsq;
        s1 = -15.0 * em * s4;
        s5 = x1 * x3 + x2 * x4;
        s6 = x2 * x3 + x1 * x4;
        s7 = x2 * x4 - x1 * x3;

        if lsflg == 0 {
            ss1 = s1;
            ss2 = s2;
            ss3 = s3;
            ss4 = s4;
            ss5 = s5;
            ss6 = s6;
            ss7 = s7;
            sz1 = z1;
            sz2 = z2;
            sz3 = z3;
            sz11 = z11;
            sz12 = z12;
            sz13 = z13;
            sz21 = z21;
            sz22 = z22;
            sz23 = z23;
            sz31 = z31;
            sz32 = z32;
            sz33 = z33;
            zcosg = zcosgl;
            zsing = zsingl;
            zcosi = zcosil;
            zsini = zsinil;
            zcosh = zcoshl * cnodm + zsinhl * snodm;
            zsinh = snodm * zcoshl - cnodm * zsinhl;
            cc = c1l;
        }
    }

    let zmol = (4.719_967_2 + 0.229_971_50 * day - gam) % TAU;
    let zmos = (6.256_583_7 + 0.017_201_977 * day) % TAU;

    let se2 = 2.0 * ss1 * ss6;
    let se3 = 2.0 * ss1 * ss7;
    let si2 = 2.0 * ss2 * sz12;
    let si3 = 2.0 * ss2 * (sz13 - sz11);
    let sl2 = -2.0 * ss3 * sz2;
    let sl3 = -2.0 * ss3 * (sz3 - sz1);
    let sl4 = -2.0 * ss3 * (-21.0 - 9.0 * emsq) * zes;
    let sgh2 = 2.0 * ss4 * sz32;
    let sgh3 = 2.0 * ss4 * (sz33 - sz31);
    let sgh4 = -18.0 * ss4 * zes;
    let sh2 = -2.0 * ss2 * sz22;
    let sh3 = -2.0 * ss2 * (sz23 - sz21);

    let ee2 = 2.0 * s1 * s6;
    let e3 = 2.0 * s1 * s7;
    let xi2 = 2.0 * s2 * z12;
    let xi3 = 2.0 * s2 * (z13 - z11);
    let xl2 = -2.0 * s3 * z2;
    let xl3 = -2.0 * s3 * (z3 - z1);
    let xl4 = -2.0 * s3 * (-21.0 - 9.0 * emsq) * zel;
    let xgh2 = 2.0 * s4 * z32;
    let xgh3 = 2.0 * s4 * (z33 - z31);
    let xgh4 = -18.0 * s4 * zel;
    let xh2 = -2.0 * s2 * z22;
    let xh3 = -2.0 * s2 * (z23 - z21);

    function_result("astro::sgp4::dscom", || {
        json!({
            "input":{"epoch_days_since_jd2433281_5_utc":epoch,"offset_min":tc,"frame":"TEME","e":ep,
                "inclination_rad":inclp,"node_rad":nodep,"perigee_rad":argpp,"recovered_rad_min":np},
            "output":{"solar_phase_rad":zmos,"lunar_phase_rad":zmol,"solar_e2":se2,"lunar_e2":ee2},
            "error":![zmos,zmol,se2,ee2].iter().all(|v|v.is_finite())
        })
    });
    Dscom {
        snodm,
        cnodm,
        sinim,
        cosim,
        sinomm,
        cosomm,
        day,
        e3,
        ee2,
        em,
        emsq,
        gam,
        rtemsq,
        se2,
        se3,
        sgh2,
        sgh3,
        sgh4,
        sh2,
        sh3,
        si2,
        si3,
        sl2,
        sl3,
        sl4,
        s1,
        s2,
        s3,
        s4,
        s5,
        s6,
        s7,
        ss1,
        ss2,
        ss3,
        ss4,
        ss5,
        ss6,
        ss7,
        sz1,
        sz2,
        sz3,
        sz11,
        sz12,
        sz13,
        sz21,
        sz22,
        sz23,
        sz31,
        sz32,
        sz33,
        xgh2,
        xgh3,
        xgh4,
        xh2,
        xh3,
        xi2,
        xi3,
        xl2,
        xl3,
        xl4,
        zmol,
        zmos,
        z1,
        z2,
        z3,
        z11,
        z12,
        z13,
        z21,
        z22,
        z23,
        z31,
        z32,
        z33,
    }
}

#[allow(clippy::too_many_arguments)]
fn dpper(deep: &Deep, t: f64, init: bool, mut ep: f64, mut inclp: f64, mut nodep: f64, mut argpp: f64, mut mp: f64) -> (f64, f64, f64, f64, f64) {
    let initial = (ep, inclp, nodep, argpp, mp);
    let zns = 1.194_59e-5;
    let zes = 0.016_75;
    let znl = 1.583_521_8e-4;
    let zel = 0.054_90;

    let mut zm = deep.zmos + zns * t;
    if init {
        zm = deep.zmos;
    }
    let mut zf = zm + 2.0 * zes * zm.sin();
    let mut sinzf = zf.sin();
    let mut f2 = 0.5 * sinzf * sinzf - 0.25;
    let mut f3 = -0.5 * sinzf * zf.cos();
    let ses = deep.se2 * f2 + deep.se3 * f3;
    let sis = deep.si2 * f2 + deep.si3 * f3;
    let sls = deep.sl2 * f2 + deep.sl3 * f3 + deep.sl4 * sinzf;
    let sghs = deep.sgh2 * f2 + deep.sgh3 * f3 + deep.sgh4 * sinzf;
    let shs = deep.sh2 * f2 + deep.sh3 * f3;

    zm = deep.zmol + znl * t;
    if init {
        zm = deep.zmol;
    }
    zf = zm + 2.0 * zel * zm.sin();
    sinzf = zf.sin();
    f2 = 0.5 * sinzf * sinzf - 0.25;
    f3 = -0.5 * sinzf * zf.cos();
    let sel = deep.ee2 * f2 + deep.e3 * f3;
    let sil = deep.xi2 * f2 + deep.xi3 * f3;
    let sll = deep.xl2 * f2 + deep.xl3 * f3 + deep.xl4 * sinzf;
    let sghl = deep.xgh2 * f2 + deep.xgh3 * f3 + deep.xgh4 * sinzf;
    let shll = deep.xh2 * f2 + deep.xh3 * f3;

    let mut pe = ses + sel;
    let mut pinc = sis + sil;
    let mut pl = sls + sll;
    let mut pgh = sghs + sghl;
    let mut ph = shs + shll;

    if !init {
        pe -= deep.peo;
        pinc -= deep.pinco;
        pl -= deep.plo;
        pgh -= deep.pgho;
        ph -= deep.pho;
        inclp += pinc;
        ep += pe;
        let sinip = inclp.sin();
        let cosip = inclp.cos();
        if inclp >= 0.2 {
            ph /= sinip;
            pgh -= cosip * ph;
            argpp += pgh;
            nodep += ph;
            mp += pl;
        } else {
            let sinop = nodep.sin();
            let cosop = nodep.cos();
            let mut alfdp = sinip * sinop;
            let mut betdp = sinip * cosop;
            let dalf = ph * cosop + pinc * cosip * sinop;
            let dbet = -ph * sinop + pinc * cosip * cosop;
            alfdp += dalf;
            betdp += dbet;
            nodep %= TAU;
            if nodep < 0.0 {
                nodep += TAU;
            }
            let xls = mp + argpp + pl + pgh + (cosip - pinc * sinip) * nodep;
            let xnoh = nodep;
            nodep = alfdp.atan2(betdp);
            if nodep < 0.0 {
                nodep += TAU;
            }
            if (xnoh - nodep).abs() > PI {
                if nodep < xnoh {
                    nodep += TAU;
                } else {
                    nodep -= TAU;
                }
            }
            mp += pl;
            argpp = xls - mp - cosip * nodep;
        }
    }
    function_result("astro::sgp4::dpper", || {
        json!({
            "input":{"minutes_after_tle_epoch":t,"frame":"TEME","init":init,"resonance":deep.irez,
                "e":initial.0,"inclination_rad":initial.1,"node_rad":initial.2,"perigee_rad":initial.3,"anomaly_rad":initial.4},
            "output":{"e":ep,"inclination_rad":inclp,"node_rad":nodep,"perigee_rad":argpp,"anomaly_rad":mp},
            "error":!(0.0..1.0).contains(&ep) || ![inclp,nodep,argpp,mp].iter().all(|v|v.is_finite())
        })
    });
    (ep, inclp, nodep, argpp, mp)
}

impl Deep {
    pub(super) fn new(tle: &Tle, model: &Sgp4) -> Result<Self, AstroError> {
        let result = (|| {
            let jd = tle_jd(tle)?;
            if !jd.is_finite() {
                return Err(AstroError::InvalidTle("non-finite deep-space epoch"));
            }
            let gsto = gstime(jd);
            let Sgp4 { ecco, inclo: inclm, argpo, mo, mdot, no_unkozai: no, nodeo, nodedot, argpdot, .. } = *model;
            let ds = dscom(jd - 2_433_281.5, ecco, argpo, 0., inclm, nodeo, no);
            let xpidot = argpdot + nodedot;
            let eccsq = ecco * ecco;
            let rptim = ROTATION_RAD_MIN;
            let q22 = 1.789_167_9e-6;
            let q31 = 2.146_074_8e-6;
            let q33 = 2.212_301_5e-7;
            let root22 = 1.789_167_9e-6;
            let root44 = 7.363_695_3e-9;
            let root54 = 2.176_580_3e-9;
            let root32 = 3.739_379_2e-7;
            let root52 = 1.142_863_9e-7;
            let znl = 1.583_521_8e-4;
            let zns = 1.194_59e-5;

            // The resonance test uses the TLE eccentricity, not a zero epoch
            // secular increment (Vallado et al. 2006, Appendix on deep space).
            let em = ecco;
            let nm = no;
            let mut irez = 0i32;
            if 0.003_490_658_5 < nm && nm < 0.005_235_987_7 {
                irez = 1;
            }
            if (8.26e-3..=9.24e-3).contains(&nm) && em >= 0.5 {
                irez = 2;
            }

            let ses = ds.ss1 * zns * ds.ss5;
            let sis = ds.ss2 * zns * (ds.sz11 + ds.sz13);
            let sls = -zns * ds.ss3 * (ds.sz1 + ds.sz3 - 14.0 - 6.0 * ds.emsq);
            let sghs = ds.ss4 * zns * (ds.sz31 + ds.sz33 - 6.0);
            let mut shs = -zns * ds.ss2 * (ds.sz21 + ds.sz23);
            if inclm < 5.235_987_7e-2 || inclm > PI - 5.235_987_7e-2 {
                shs = 0.0;
            }
            if ds.sinim != 0.0 {
                shs /= ds.sinim;
            }
            let sgs = sghs - ds.cosim * shs;

            let dedt = ses + ds.s1 * znl * ds.s5;
            let didt = sis + ds.s2 * znl * (ds.z11 + ds.z13);
            let dmdt = sls - znl * ds.s3 * (ds.z1 + ds.z3 - 14.0 - 6.0 * ds.emsq);
            let sghl = ds.s4 * znl * (ds.z31 + ds.z33 - 6.0);
            let mut shll = -znl * ds.s2 * (ds.z21 + ds.z23);
            if inclm < 5.235_987_7e-2 || inclm > PI - 5.235_987_7e-2 {
                shll = 0.0;
            }
            let mut domdt = sgs + sghl;
            let mut dnodt = shs;
            if ds.sinim != 0.0 {
                domdt -= ds.cosim / ds.sinim * shll;
                dnodt += shll / ds.sinim;
            }

            let theta = gsto;
            let mut deep = Deep {
                irez,
                gsto,
                dedt,
                didt,
                dmdt,
                dnodt,
                domdt,
                e3: ds.e3,
                ee2: ds.ee2,
                peo: 0.0,
                pgho: 0.0,
                pho: 0.0,
                pinco: 0.0,
                plo: 0.0,
                se2: ds.se2,
                se3: ds.se3,
                sgh2: ds.sgh2,
                sgh3: ds.sgh3,
                sgh4: ds.sgh4,
                sh2: ds.sh2,
                sh3: ds.sh3,
                si2: ds.si2,
                si3: ds.si3,
                sl2: ds.sl2,
                sl3: ds.sl3,
                sl4: ds.sl4,
                xgh2: ds.xgh2,
                xgh3: ds.xgh3,
                xgh4: ds.xgh4,
                xh2: ds.xh2,
                xh3: ds.xh3,
                xi2: ds.xi2,
                xi3: ds.xi3,
                xl2: ds.xl2,
                xl3: ds.xl3,
                xl4: ds.xl4,
                zmol: ds.zmol,
                zmos: ds.zmos,
                ..Deep::default()
            };

            if irez != 0 {
                let aonv = (nm / xke()).powf(X2O3);
                if irez == 2 {
                    let cosisq = ds.cosim * ds.cosim;
                    let eccsq_local = eccsq;
                    let e = ecco;
                    let emsq = eccsq_local;
                    let eoc = e * emsq;
                    let g201 = -0.306 - (e - 0.64) * 0.440;
                    let (g211, g310, g322, g410, g422, g520);
                    if e <= 0.65 {
                        g211 = 3.616 - 13.2470 * e + 16.2900 * emsq;
                        g310 = -19.302 + 117.3900 * e - 228.4190 * emsq + 156.5910 * eoc;
                        g322 = -18.9068 + 109.7927 * e - 214.6334 * emsq + 146.5816 * eoc;
                        g410 = -41.122 + 242.6940 * e - 471.0940 * emsq + 313.9530 * eoc;
                        g422 = -146.407 + 841.8800 * e - 1629.014 * emsq + 1083.4350 * eoc;
                        g520 = -532.114 + 3017.977 * e - 5740.032 * emsq + 3708.2760 * eoc;
                    } else {
                        g211 = -72.099 + 331.819 * e - 508.738 * emsq + 266.724 * eoc;
                        g310 = -346.844 + 1582.851 * e - 2415.925 * emsq + 1246.113 * eoc;
                        g322 = -342.585 + 1554.908 * e - 2366.899 * emsq + 1215.972 * eoc;
                        g410 = -1052.797 + 4758.686 * e - 7193.992 * emsq + 3651.957 * eoc;
                        g422 = -3581.690 + 16178.110 * e - 24462.770 * emsq + 12422.520 * eoc;
                        if e > 0.715 {
                            g520 = -5149.66 + 29936.92 * e - 54087.36 * emsq + 31324.56 * eoc;
                        } else {
                            g520 = 1464.74 - 4664.75 * e + 3763.64 * emsq;
                        }
                    }
                    let (g533, g521, g532);
                    if e < 0.7 {
                        g533 = -919.22770 + 4988.6100 * e - 9064.7700 * emsq + 5542.21 * eoc;
                        g521 = -822.71072 + 4568.6173 * e - 8491.4146 * emsq + 5337.524 * eoc;
                        g532 = -853.66600 + 4690.2500 * e - 8624.7700 * emsq + 5341.4 * eoc;
                    } else {
                        g533 = -37995.780 + 161616.52 * e - 229838.20 * emsq + 109377.94 * eoc;
                        g521 = -51752.104 + 218913.95 * e - 309468.16 * emsq + 146349.42 * eoc;
                        g532 = -40023.880 + 170470.89 * e - 242699.48 * emsq + 115605.82 * eoc;
                    }
                    let sini2 = ds.sinim * ds.sinim;
                    let f220 = 0.75 * (1.0 + 2.0 * ds.cosim + cosisq);
                    let f221 = 1.5 * sini2;
                    let f321 = 1.875 * ds.sinim * (1.0 - 2.0 * ds.cosim - 3.0 * cosisq);
                    let f322 = -1.875 * ds.sinim * (1.0 + 2.0 * ds.cosim - 3.0 * cosisq);
                    let f441 = 35.0 * sini2 * f220;
                    let f442 = 39.3750 * sini2 * sini2;
                    let f522 =
                        9.84375 * ds.sinim * (sini2 * (1.0 - 2.0 * ds.cosim - 5.0 * cosisq) + 0.333_333_33 * (-2.0 + 4.0 * ds.cosim + 6.0 * cosisq));
                    let f523 = ds.sinim
                        * (4.921_875_12 * sini2 * (-2.0 - 4.0 * ds.cosim + 10.0 * cosisq) + 6.562_500_12 * (1.0 + 2.0 * ds.cosim - 3.0 * cosisq));
                    let f542 = 29.53125 * ds.sinim * (2.0 - 8.0 * ds.cosim + cosisq * (-12.0 + 8.0 * ds.cosim + 10.0 * cosisq));
                    let f543 = 29.53125 * ds.sinim * (-2.0 - 8.0 * ds.cosim + cosisq * (12.0 + 8.0 * ds.cosim - 10.0 * cosisq));
                    let xno2 = nm * nm;
                    let ainv2 = aonv * aonv;
                    let mut temp1 = 3.0 * xno2 * ainv2;
                    let mut temp = temp1 * root22;
                    let d2201 = temp * f220 * g201;
                    let d2211 = temp * f221 * g211;
                    temp1 *= aonv;
                    temp = temp1 * root32;
                    let d3210 = temp * f321 * g310;
                    let d3222 = temp * f322 * g322;
                    temp1 *= aonv;
                    temp = 2.0 * temp1 * root44;
                    let d4410 = temp * f441 * g410;
                    let d4422 = temp * f442 * g422;
                    temp1 *= aonv;
                    temp = temp1 * root52;
                    let d5220 = temp * f522 * g520;
                    let d5232 = temp * f523 * g532;
                    temp = 2.0 * temp1 * root54;
                    let d5421 = temp * f542 * g521;
                    let d5433 = temp * f543 * g533;
                    let xlamo = (mo + nodeo + nodeo - theta - theta) % TAU;
                    let xfact = mdot + dmdt + 2.0 * (nodedot + dnodt - rptim) - no;
                    deep.d2201 = d2201;
                    deep.d2211 = d2211;
                    deep.d3210 = d3210;
                    deep.d3222 = d3222;
                    deep.d4410 = d4410;
                    deep.d4422 = d4422;
                    deep.d5220 = d5220;
                    deep.d5232 = d5232;
                    deep.d5421 = d5421;
                    deep.d5433 = d5433;
                    deep.xlamo = xlamo;
                    deep.xfact = xfact;
                }
                if irez == 1 {
                    let g200 = 1.0 + em * em * (-2.5 + 0.8125 * em * em);
                    let g310 = 1.0 + 2.0 * em * em;
                    let g300 = 1.0 + em * em * (-6.0 + 6.60937 * em * em);
                    let f220 = 0.75 * (1.0 + ds.cosim) * (1.0 + ds.cosim);
                    let f311 = 0.9375 * ds.sinim * ds.sinim * (1.0 + 3.0 * ds.cosim) - 0.75 * (1.0 + ds.cosim);
                    let mut f330 = 1.0 + ds.cosim;
                    f330 = 1.875 * f330 * f330 * f330;
                    let del1 = 3.0 * nm * nm * aonv * aonv;
                    let del2 = 2.0 * del1 * f220 * g200 * q22;
                    let del3 = 3.0 * del1 * f330 * g300 * q33 * aonv;
                    let del1 = del1 * f311 * g310 * q31 * aonv;
                    let xlamo = (mo + nodeo + argpo - theta) % TAU;
                    let xfact = mdot + xpidot - rptim + dmdt + domdt + dnodt - no;
                    deep.del1 = del1;
                    deep.del2 = del2;
                    deep.del3 = del3;
                    deep.xlamo = xlamo;
                    deep.xfact = xfact;
                }
            }
            Ok(deep)
        })();
        function_result("astro::sgp4::Deep::new", || {
            json!({
                "input":{"model":"WGS72","year_utc":tle.epoch_year,"day_utc":tle.epoch_day,"eccentricity":model.ecco,
                "inclination_rad":model.inclo,"recovered_rad_min":model.no_unkozai,"node_rad":model.nodeo,
                "perigee_rad":model.argpo,"anomaly_rad":model.mo},
                "output":result.as_ref().ok().map(|d|json!({"resonance":d.irez,"gst_rad":d.gsto})),"error":result.is_err()
            })
        });
        result
    }

    pub(super) fn periodic(&self, t: f64, mean: &mut MeanElements) -> Result<(), AstroError> {
        let (ep, mut inc, mut node, mut arg, anomaly) = dpper(self, t, false, mean.em, mean.inclm, mean.nodem, mean.argpm, mean.mm);
        if inc < 0. {
            inc = -inc;
            node += PI;
            arg -= PI;
        }
        let valid = (0.0..1.0).contains(&ep) && [inc, node, arg, anomaly].iter().all(|x| x.is_finite());
        function_result("astro::sgp4::Deep::periodic", || {
            json!({
                "input":{"minutes_after_tle_epoch":t,"resonance":self.irez,"e":mean.em,"inclination_rad":mean.inclm,
                    "node_rad":mean.nodem,"perigee_rad":mean.argpm,"anomaly_rad":mean.mm},
                "output":{"e":ep,"inclination_rad":inc,"node_rad":node,"perigee_rad":arg,"anomaly_rad":anomaly},"error":!valid
            })
        });
        if !valid {
            return Err(AstroError::Propagation("invalid deep-space periodic elements"));
        }
        *mean = MeanElements { em: ep, inclm: inc, nodem: node, argpm: arg, mm: anomaly, nm: mean.nm };
        Ok(())
    }

    pub(super) fn secular(&self, t: f64, model: &Sgp4, initial: MeanElements) -> Result<MeanElements, AstroError> {
        let result = (|| {
            let deep = self;
            let MeanElements { em: em0, inclm: inclm0, nodem: nodem0, argpm: argpm0, mm: mm0, nm: no } = initial;
            let argpo = model.argpo;
            let argpdot = model.argpdot;
            let fasx2 = 0.131_309_08;
            let fasx4 = 2.884_319_8;
            let fasx6 = 0.374_480_87;
            let g22 = 5.768_639_6;
            let g32 = 0.952_408_98;
            let g44 = 1.801_499_8;
            let g52 = 1.050_833_0;
            let g54 = 4.410_889_8;

            let rptim = ROTATION_RAD_MIN;
            let gsto = self.gsto;
            let em = em0 + deep.dedt * t;
            let inclm = inclm0 + deep.didt * t;
            let argpm = argpm0 + deep.domdt * t;
            let nodem = nodem0 + deep.dnodt * t;
            let mut mm = mm0 + deep.dmdt * t;
            let mut nm = no;
            let theta = (gsto + t * rptim) % TAU;

            if deep.irez != 0 {
                let mut atime = 0.0;
                let mut xni = no;
                let mut xli = deep.xlamo;

                let delt = RESONANCE_STEP_MIN.copysign(t);
                let step2 = 0.5 * delt * delt;
                // Evaluate at each step's origin, including the final partial step.
                // Extrapolating after the work limit would return an unintegrated state.
                if t.abs() >= RESONANCE_STEP_MIN * (MAX_STEPS + 1) as f64 {
                    return Err(AstroError::Propagation("deep-space resonance step limit exceeded"));
                }
                for _ in 0..=MAX_STEPS {
                    let (xndt, xldot);
                    let mut xnddt;
                    if deep.irez != 2 {
                        xndt = deep.del1 * (xli - fasx2).sin() + deep.del2 * (2.0 * (xli - fasx4)).sin() + deep.del3 * (3.0 * (xli - fasx6)).sin();
                        xldot = xni + deep.xfact;
                        xnddt = deep.del1 * (xli - fasx2).cos()
                            + 2.0 * deep.del2 * (2.0 * (xli - fasx4)).cos()
                            + 3.0 * deep.del3 * (3.0 * (xli - fasx6)).cos();
                        xnddt *= xldot;
                    } else {
                        let xomi = argpo + argpdot * atime;
                        let x2omi = xomi + xomi;
                        let x2li = xli + xli;
                        xndt = deep.d2201 * (x2omi + xli - g22).sin()
                            + deep.d2211 * (xli - g22).sin()
                            + deep.d3210 * (xomi + xli - g32).sin()
                            + deep.d3222 * (-xomi + xli - g32).sin()
                            + deep.d4410 * (x2omi + x2li - g44).sin()
                            + deep.d4422 * (x2li - g44).sin()
                            + deep.d5220 * (xomi + xli - g52).sin()
                            + deep.d5232 * (-xomi + xli - g52).sin()
                            + deep.d5421 * (xomi + x2li - g54).sin()
                            + deep.d5433 * (-xomi + x2li - g54).sin();
                        xldot = xni + deep.xfact;
                        xnddt = deep.d2201 * (x2omi + xli - g22).cos()
                            + deep.d2211 * (xli - g22).cos()
                            + deep.d3210 * (xomi + xli - g32).cos()
                            + deep.d3222 * (-xomi + xli - g32).cos()
                            + deep.d5220 * (xomi + xli - g52).cos()
                            + deep.d5232 * (-xomi + xli - g52).cos()
                            + 2.0
                                * (deep.d4410 * (x2omi + x2li - g44).cos()
                                    + deep.d4422 * (x2li - g44).cos()
                                    + deep.d5421 * (xomi + x2li - g54).cos()
                                    + deep.d5433 * (-xomi + x2li - g54).cos());
                        xnddt *= xldot;
                    }

                    let remaining = t - atime;
                    if remaining.abs() < RESONANCE_STEP_MIN {
                        let half_square = 0.5 * remaining * remaining;
                        nm = xni + xndt * remaining + xnddt * half_square;
                        let xl = xli + xldot * remaining + xndt * half_square;
                        mm = if deep.irez == 1 { xl - nodem - argpm + theta } else { xl - 2.0 * nodem + 2.0 * theta };
                        break;
                    }
                    xli += xldot * delt + xndt * step2;
                    xni += xndt * delt + xnddt * step2;
                    atime += delt;
                }
            }
            if ![em, argpm, inclm, mm, nm, nodem].iter().all(|v| v.is_finite()) {
                return Err(AstroError::Propagation("invalid deep-space secular elements"));
            }
            Ok(MeanElements { em, argpm, inclm, mm, nm, nodem })
        })();
        function_result("astro::sgp4::Deep::secular", || {
            json!({
                "input":{"minutes_after_tle_epoch":t,"resonance":self.irez,"e":initial.em,"inclination_rad":initial.inclm,
                    "node_rad":initial.nodem,"perigee_rad":initial.argpm,"anomaly_rad":initial.mm,"motion_rad_min":initial.nm},
                "output":result.as_ref().ok().map(|o|json!({"e":o.em,"inclination_rad":o.inclm,"node_rad":o.nodem,
                    "perigee_rad":o.argpm,"anomaly_rad":o.mm,"motion_rad_min":o.nm})), "error":result.is_err()
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_math::Vec3;

    fn tle(l1: &str, l2: &str) -> Tle {
        Tle::parse("deep", l1, l2).unwrap()
    }

    #[test]
    fn intermediate_trace_flags_invalid_inputs_without_tle_text() {
        let mut t = tle(
            "1 04632U 70093B   04031.91070959 -.00000084  00000-0  10000-3 0  9955",
            "2 04632  11.4628 273.1101 1450506 207.6000 143.9350  1.20231981 44145",
        );
        let rows = crate::test_trace::capture(|| {
            t.epoch_year = i32::MAX;
            assert!(tle_jd(&t).is_err());
            assert!(gstime(f64::NAN).is_nan());
            let _ = dscom(f64::NAN, 0.1, 0., 0., 0., 0., 0.01);
        });
        for id in ["astro::sgp4::tle_jd", "astro::sgp4::gstime", "astro::sgp4::dscom"] {
            assert!(rows.iter().any(|v| v["function"] == id && v["error"] == true), "{id}");
        }
        assert!(!json!(rows).to_string().contains("04632U"));
    }

    #[test]
    fn sdp4_matches_04632_epoch_and_negative_time() {
        let t = tle(
            "1 04632U 70093B   04031.91070959 -.00000084  00000-0  10000-3 0  9955",
            "2 04632  11.4628 273.1101 1450506 207.6000 143.9350  1.20231981 44145",
        );
        let r = Sgp4::from_tle(&t).unwrap().state_km(0.0).unwrap().position_km;
        let expected = Vec3::new(2_334.114_500_85, -41_920.440_353_49, -0.038_674_37);
        assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
        let r = Sgp4::from_tle(&t).unwrap().state_km(-5_184.0).unwrap().position_km;
        let expected = Vec3::new(-29_020.025_871_28, 13_819.844_190_63, -5_713.336_791_83);
        assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
    }

    #[test]
    fn recovered_near_earth_matches_06251_epoch() {
        let t = tle(
            "1 06251U 62025E   06176.82412014  .00008885  00000-0  12808-3 0  3985",
            "2 06251  58.0579  54.0425 0030035 139.1568 221.1854 15.56387291  6774",
        );
        let r = Sgp4::from_tle(&t).unwrap().state_km(0.0).unwrap().position_km;
        let expected = Vec3::new(3_988.310_226_99, 5_498.966_572_35, 0.900_558_79);
        assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
    }
}
