//! Full SDP4 deep-space propagation (Vallado et al. 2006 public algorithm): dscom, dsinit,
//! dspace (12 h / 24 h resonance) and dpper (solar/lunar periodics). This module is used only
//! for deep-space TLEs; the near-Earth SGP4 path lives in sgp4.rs and is unchanged.

use stkcraft_math::Vec3;
use stkcraft_time::utc_date;

use crate::{AstroError, Tle};

const TAU: f64 = std::f64::consts::TAU;
const PI: f64 = std::f64::consts::PI;
const RE_KM: f64 = 6378.135;
const MU_KM3_S2: f64 = 398_600.8;
const J2: f64 = 1.082_616e-3;
const J3: f64 = -2.538_81e-6;
const J4: f64 = -1.655_97e-6;
const X2O3: f64 = 2.0 / 3.0;
const TEMP4: f64 = 1.5e-12;

fn xke() -> f64 {
    stkcraft_trace::function(
        "sdp4::xke",
        || serde_json::json!({}),
        || 60.0 / (RE_KM * RE_KM * RE_KM / MU_KM3_S2).sqrt(),
        |value| serde_json::json!({"value":value}),
    )
}
fn j3oj2() -> f64 {
    stkcraft_trace::function("sdp4::j3oj2", || serde_json::json!({}), || J3 / J2, |value| serde_json::json!({"value":value}))
}

#[derive(Clone, Copy, Debug, Default)]
struct Deep {
    irez: i32,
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
    xli: f64,
    xni: f64,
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sdp4 {
    isimp: bool,
    deep_method: bool,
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
    gsto: f64,
    deep: Deep,
}

#[allow(dead_code)]
#[derive(Debug)]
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
    stkcraft_trace::function(
        "sdp4::gstime",
        || serde_json::json!({"jd_ut1":jdut1}),
        || {
            let tut1 = (jdut1 - 2_451_545.0) / 36_525.0;
            let mut temp = -6.2e-6 * tut1 * tut1 * tut1 + 0.093_104 * tut1 * tut1 + (876_600.0 * 3600.0 + 8_640_184.812_866) * tut1 + 67_310.548_41;
            temp = (temp * PI / 180.0 / 240.0) % TAU;
            if temp < 0.0 {
                temp += TAU;
            }
            temp
        },
        |value| serde_json::json!({"angle_rad":value}),
    )
}

fn tle_jd(tle: &Tle) -> Result<f64, AstroError> {
    stkcraft_trace::function(
        "sdp4::tle_jd",
        || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar}}),
        || {
            let jan1 = utc_date(tle.epoch_year, 1, 1).map_err(|_| AstroError::InvalidTle("TLE epoch year"))?;
            Ok(jan1.timestamp() as f64 / 86_400.0 + 2_440_587.5 + (tle.epoch_day - 1.0))
        },
        |value: &Result<_, AstroError>| match value {
            Ok(v) => serde_json::json!({"result":"ok","jd_utc":v}),
            Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
        },
    )
}

fn dscom(epoch: f64, ep: f64, argpp: f64, tc: f64, inclp: f64, nodep: f64, np: f64) -> Dscom {
    stkcraft_trace::function(
        "sdp4::dscom",
        || serde_json::json!({"epoch":epoch,"eccentricity":ep,"argpp":argpp,"tc":tc,"inclination":inclp,"node":nodep,"mean_motion":np}),
        || {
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
        },
        |value| serde_json::json!({"values":format!("{value:?}")}),
    )
}

#[allow(clippy::too_many_arguments)]
fn dpper(deep: &Deep, t: f64, init: bool, mut ep: f64, mut inclp: f64, mut nodep: f64, mut argpp: f64, mut mp: f64) -> (f64, f64, f64, f64, f64) {
    let (trace_ep, trace_inclp, trace_nodep, trace_argpp, trace_mp) = (ep, inclp, nodep, argpp, mp);
    stkcraft_trace::function(
        "sdp4::dpper",
        || serde_json::json!({"deep":format!("{deep:?}"),"time":t,"init":init,"eccentricity":trace_ep,"inclination":trace_inclp,"node":trace_nodep,"argument":trace_argpp,"mean":trace_mp}),
        || {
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
            (ep, inclp, nodep, argpp, mp)
        },
        |value| serde_json::json!({"eccentricity":value.0,"inclination":value.1,"node":value.2,"argument":value.3,"mean":value.4}),
    )
}

#[allow(dead_code)]
#[derive(Debug)]
struct DsinitOut {
    em: f64,
    argpm: f64,
    inclm: f64,
    mm: f64,
    nm: f64,
    nodem: f64,
    deep: Deep,
}

#[allow(clippy::too_many_arguments)]
fn dsinit(
    ds: &Dscom,
    ecco: f64,
    eccsq: f64,
    argpo: f64,
    mo: f64,
    mdot: f64,
    no: f64,
    nodeo: f64,
    nodedot: f64,
    xpidot: f64,
    em0: f64,
    argpm0: f64,
    inclm0: f64,
    mm0: f64,
    nm0: f64,
    nodem0: f64,
    gsto: f64,
) -> DsinitOut {
    stkcraft_trace::function(
        "sdp4::dsinit",
        || serde_json::json!({"ds":format!("{ds:?}"),"ecco":ecco,"eccsq":eccsq,"argpo":argpo,"mo":mo,"mdot":mdot,"no":no,"nodeo":nodeo,"nodedot":nodedot,"xpidot":xpidot,"em0":em0,"argpm0":argpm0,"inclm0":inclm0,"mm0":mm0,"nm0":nm0,"nodem0":nodem0,"gsto":gsto}),
        || {
            let q22 = 1.789_167_9e-6;
            let q31 = 2.146_074_8e-6;
            let q33 = 2.212_301_5e-7;
            let root22 = 1.789_167_9e-6;
            let root44 = 7.363_695_3e-9;
            let root54 = 2.176_580_3e-9;
            let rptim = 4.375_269_088_011_3e-3;
            let root32 = 3.739_379_2e-7;
            let root52 = 1.142_863_9e-7;
            let znl = 1.583_521_8e-4;
            let zns = 1.194_59e-5;

            let mut em = em0;
            let mut argpm = argpm0;
            let mut inclm = inclm0;
            let mut mm = mm0;
            let mut nm = nm0;
            let mut nodem = nodem0;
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

            let theta = (gsto + 0.0 * rptim) % TAU;
            em += dedt * 0.0;
            inclm += didt * 0.0;
            argpm += domdt * 0.0;
            nodem += dnodt * 0.0;
            mm += dmdt * 0.0;

            let mut deep = Deep {
                irez,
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
                deep.xli = deep.xlamo;
                deep.xni = no;
                nm = no;
            }
            let _ = &mut em;
            DsinitOut { em, argpm, inclm, mm, nm, nodem, deep }
        },
        |value| serde_json::json!({"values":format!("{value:?}")}),
    )
}

#[derive(Debug)]
struct DspaceOut {
    em: f64,
    argpm: f64,
    inclm: f64,
    mm: f64,
    nm: f64,
    nodem: f64,
}

#[allow(clippy::too_many_arguments)]
fn dspace(deep: &Deep, t: f64, gsto: f64, no: f64, argpo: f64, argpdot: f64, em0: f64, argpm0: f64, inclm0: f64, mm0: f64, nodem0: f64) -> DspaceOut {
    stkcraft_trace::function(
        "sdp4::dspace",
        || serde_json::json!({"deep":format!("{deep:?}"),"time":t,"gsto":gsto,"no":no,"argpo":argpo,"argpdot":argpdot,"em0":em0,"argpm0":argpm0,"inclm0":inclm0,"mm0":mm0,"nodem0":nodem0}),
        || {
            let fasx2 = 0.131_309_08;
            let fasx4 = 2.884_319_8;
            let fasx6 = 0.374_480_87;
            let g22 = 5.768_639_6;
            let g32 = 0.952_408_98;
            let g44 = 1.801_499_8;
            let g52 = 1.050_833_0;
            let g54 = 4.410_889_8;
            let rptim = 4.375_269_088_011_3e-3;
            let stepp = 720.0;
            let stepn = -720.0;
            let step2 = 259_200.0;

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
                let delt = if t > 0.0 { stepp } else { stepn };
                let mut xndt = 0.0;
                let mut xldot = 0.0;
                let mut xnddt = 0.0;
                let mut ft = 0.0;
                let mut guard = 0;
                while (t - atime).abs() >= stepp {
                    guard += 1;
                    if guard > 10_000 {
                        break;
                    }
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
                    xli += xldot * delt + xndt * step2;
                    xni += xndt * delt + xnddt * step2;
                    atime += delt;
                    ft = t - atime;
                }
                if (t - atime).abs() < stepp {
                    ft = t - atime;
                }
                nm = xni + xndt * ft + xnddt * ft * ft * 0.5;
                let xl = xli + xldot * ft + xndt * ft * ft * 0.5;
                if deep.irez != 1 {
                    mm = xl - 2.0 * nodem + 2.0 * theta;
                } else {
                    mm = xl - nodem - argpm + theta;
                }
            }
            DspaceOut { em, argpm, inclm, mm, nm, nodem }
        },
        |value| serde_json::json!({"values":format!("{value:?}")}),
    )
}

impl Sdp4 {
    pub(crate) fn from_tle(tle: &Tle) -> Result<Self, AstroError> {
        stkcraft_trace::function(
            "Sdp4::from_tle",
            || serde_json::json!({"tle":{"epoch_year":tle.epoch_year,"epoch_day":tle.epoch_day,"inclination_deg":tle.inclination_deg,"raan_deg":tle.raan_deg,"eccentricity":tle.eccentricity,"arg_perigee_deg":tle.arg_perigee_deg,"mean_anomaly_deg":tle.mean_anomaly_deg,"mean_motion_rev_day":tle.mean_motion_rev_day,"bstar":tle.bstar}}),
            || {
                let xke = xke();
                let j3oj2 = j3oj2();
                let no_kozai = tle.mean_motion_rev_day * TAU / 1_440.0;
                if !no_kozai.is_finite() || no_kozai <= 0.0 {
                    return Err(AstroError::InvalidTle("mean motion must be positive"));
                }
                let ecco = tle.eccentricity;
                if !(0.0..1.0).contains(&ecco) {
                    return Err(AstroError::InvalidTle("eccentricity out of range"));
                }
                let inclo = tle.inclination_deg.to_radians();
                let nodeo = tle.raan_deg.to_radians();
                let argpo = tle.arg_perigee_deg.to_radians();
                let mo = tle.mean_anomaly_deg.to_radians();
                if ![inclo, nodeo, argpo, mo].iter().all(|v| v.is_finite()) {
                    return Err(AstroError::InvalidTle("non-finite orbital angle"));
                }
                let jd = tle_jd(tle)?;
                let epoch = jd - 2_433_281.5;
                let gsto = gstime(jd);

                // initl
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
                let no = no_kozai / (1.0 + del);
                let ao = (xke / no).powf(X2O3);
                let sinio = inclo.sin();
                let po = ao * omeosq;
                let con42 = 1.0 - 5.0 * cosio2;
                let con41 = -con42 - cosio2 - cosio2;
                let posq = po * po;
                let rp = ao * (1.0 - ecco);
                if !posq.is_finite() || posq <= 0.0 || !rp.is_finite() || rp <= 0.0 {
                    return Err(AstroError::Propagation("invalid orbit geometry"));
                }

                let ss = 78.0 / RE_KM + 1.0;
                let qzms2t = ((120.0 - 78.0) / RE_KM).powi(4);
                let isimp_base = rp < 220.0 / RE_KM + 1.0;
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
                let cc2 = coef1
                    * no
                    * (ao * (1.0 + 1.5 * etasq + eeta * (4.0 + etasq)) + 0.375 * J2 * tsi / psisq * con41 * (8.0 + 3.0 * etasq * (8.0 + etasq)));
                let cc1 = tle.bstar * cc2;
                let mut cc3 = 0.0;
                if ecco > 1.0e-4 {
                    cc3 = -2.0 * coef * tsi * j3oj2 * no * sinio / ecco;
                }
                let x1mth2 = 1.0 - cosio2;
                let cc4 = 2.0
                    * no
                    * coef1
                    * ao
                    * omeosq
                    * (eta * (2.0 + 0.5 * etasq) + ecco * (0.5 + 2.0 * etasq)
                        - J2 * tsi / (ao * psisq)
                            * (-3.0 * con41 * (1.0 - 2.0 * eeta + etasq * (1.5 - 0.5 * eeta))
                                + 0.75 * x1mth2 * (2.0 * etasq - eeta * (1.0 + etasq)) * (2.0 * argpo).cos()));
                let cc5 = 2.0 * coef1 * ao * omeosq * (1.0 + 2.75 * (etasq + eeta) + eeta * etasq);
                let cosio4 = cosio2 * cosio2;
                let temp1 = 1.5 * J2 * pinvsq * no;
                let temp2 = 0.5 * temp1 * J2 * pinvsq;
                let temp3 = -0.46875 * J4 * pinvsq * pinvsq * no;
                let mdot = no + 0.5 * temp1 * rteosq * con41 + 0.0625 * temp2 * rteosq * (13.0 - 78.0 * cosio2 + 137.0 * cosio4);
                let argpdot =
                    -0.5 * temp1 * con42 + 0.0625 * temp2 * (7.0 - 114.0 * cosio2 + 395.0 * cosio4) + temp3 * (3.0 - 36.0 * cosio2 + 49.0 * cosio4);
                let xhdot1 = -temp1 * cosio;
                let nodedot = xhdot1 + (0.5 * temp2 * (4.0 - 19.0 * cosio2) + 2.0 * temp3 * (3.0 - 7.0 * cosio2)) * cosio;
                let xpidot = argpdot + nodedot;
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

                let deep_method = TAU / no >= 225.0;
                let isimp = isimp_base || deep_method;
                let mut deep = Deep::default();
                if deep_method {
                    let ds = dscom(epoch, ecco, argpo, 0.0, inclo, nodeo, no);
                    let dinit = dsinit(&ds, ecco, eccsq, argpo, mo, mdot, no, nodeo, nodedot, xpidot, 0.0, 0.0, inclo, 0.0, no, 0.0, gsto);
                    deep = dinit.deep;
                }

                let mut d2 = 0.0;
                let mut d3 = 0.0;
                let mut d4 = 0.0;
                let mut t3cof = 0.0;
                let mut t4cof = 0.0;
                let mut t5cof = 0.0;
                if !isimp {
                    let cc1sq = cc1 * cc1;
                    d2 = 4.0 * ao * tsi * cc1sq;
                    let temp = d2 * tsi * cc1 / 3.0;
                    d3 = (17.0 * ao + sfour) * temp;
                    d4 = 0.5 * temp * ao * tsi * (221.0 * ao + 31.0 * sfour) * cc1;
                    t3cof = d2 + 2.0 * cc1sq;
                    t4cof = 0.25 * (3.0 * d3 + cc1 * (12.0 * d2 + 10.0 * cc1sq));
                    t5cof = 0.2 * (3.0 * d4 + 12.0 * cc1 * d3 + 6.0 * d2 * d2 + 15.0 * cc1sq * (2.0 * d2 + cc1sq));
                }

                Ok(Self {
                    isimp,
                    deep_method,
                    no_unkozai: no,
                    ecco,
                    inclo,
                    mo,
                    argpo,
                    nodeo,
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
                    gsto,
                    deep,
                })
            },
            |value: &Result<_, AstroError>| match value {
                Ok(v) => serde_json::json!({"result":"ok","coefficients":format!("{v:?}")}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }

    pub(crate) fn state_km(&self, minutes: f64) -> Result<(Vec3, Vec3), AstroError> {
        stkcraft_trace::function(
            "Sdp4::state_km",
            || serde_json::json!({"coefficients":format!("{self:?}"),"minutes":minutes}),
            || {
                if !minutes.is_finite() {
                    return Err(AstroError::Propagation("propagation time must be finite"));
                }
                let xke = xke();
                let t = minutes;
                let xmdf = self.mo + self.mdot * t;
                let argpdf = self.argpo + self.argpdot * t;
                let nodedf = self.nodeo + self.nodedot * t;
                let mut argpm = argpdf;
                let mut mm = xmdf;
                let t2 = t * t;
                let mut nodem = nodedf + self.nodecf * t2;
                let mut tempa = 1.0 - self.cc1 * t;
                let mut tempe = self.bstar * self.cc4 * t;
                let mut templ = self.t2cof * t2;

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

                let mut nm = self.no_unkozai;
                let mut em = self.ecco;
                let mut inclm = self.inclo;
                if self.deep_method {
                    let out = dspace(&self.deep, t, self.gsto, self.no_unkozai, self.argpo, self.argpdot, em, argpm, inclm, mm, nodem);
                    em = out.em;
                    argpm = out.argpm;
                    inclm = out.inclm;
                    mm = out.mm;
                    nm = out.nm;
                    nodem = out.nodem;
                }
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
                let emsq = em * em;
                let _temp = 1.0 - emsq;
                nodem = nodem.rem_euclid(TAU);
                argpm = argpm.rem_euclid(TAU);
                let xlm = xlm.rem_euclid(TAU);
                mm = (xlm - argpm - nodem).rem_euclid(TAU);

                let sinim = inclm.sin();
                let cosim = inclm.cos();
                let mut ep = em;
                let mut xincp = inclm;
                let mut argpp = argpm;
                let mut nodep = nodem;
                let mut mp = mm;
                let mut sinip = sinim;
                let mut cosip = cosim;
                let mut aycof = self.aycof;
                let mut xlcof = self.xlcof;
                if self.deep_method {
                    let (e2, i2, n2, a2, m2) = dpper(&self.deep, t, false, ep, xincp, nodep, argpp, mp);
                    ep = e2;
                    xincp = i2;
                    nodep = n2;
                    argpp = a2;
                    mp = m2;
                    if xincp < 0.0 {
                        xincp = -xincp;
                        nodep += PI;
                        argpp -= PI;
                    }
                    if !(0.0..=1.0).contains(&ep) {
                        return Err(AstroError::Propagation("perturbed eccentricity out of range"));
                    }
                    sinip = xincp.sin();
                    cosip = xincp.cos();
                    aycof = -0.5 * j3oj2() * sinip;
                    xlcof = if (cosip + 1.0).abs() > TEMP4 {
                        -0.25 * j3oj2() * sinip * (3.0 + 5.0 * cosip) / (1.0 + cosip)
                    } else {
                        -0.25 * j3oj2() * sinip * (3.0 + 5.0 * cosip) / TEMP4
                    };
                }

                let axnl = ep * argpp.cos();
                let temp = 1.0 / (am * (1.0 - ep * ep));
                let aynl = ep * argpp.sin() + temp * aycof;
                let xl = mp + argpp + nodep + temp * xlcof * axnl;

                let u = (xl - nodep).rem_euclid(TAU);
                let mut eo1 = u;
                let mut tem5: f64 = 9999.9;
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
                    return Err(AstroError::Propagation("non-finite SDP4 state"));
                }
                Ok((r, v))
            },
            |value: &Result<_, AstroError>| match value {
                Ok((r, v)) => serde_json::json!({"result":"ok","position_km":[r.x,r.y,r.z],"velocity_km_s":[v.x,v.y,v.z],"frame":"TEME"}),
                Err(e) => serde_json::json!({"result":"error","error":e.to_string()}),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tle(l1: &str, l2: &str) -> Tle {
        let __trace = stkcraft_trace::begin("crates::astro::src::sdp4::tle", || stkcraft_trace::json!({"l1":"redacted", "l2":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || Tle::parse("deep", l1, l2).unwrap())();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sdp4_matches_04632_epoch_and_negative_time() {
        let __trace = stkcraft_trace::begin("crates::astro::src::sdp4::sdp4_matches_04632_epoch_and_negative_time", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(
                "1 04632U 70093B   04031.91070959 -.00000084  00000-0  10000-3 0  9955",
                "2 04632  11.4628 273.1101 1450506 207.6000 143.9350  1.20231981 44145",
            );
            let r = Sdp4::from_tle(&t).unwrap().state_km(0.0).unwrap().0;
            let expected = Vec3::new(2_334.114_500_85, -41_920.440_353_49, -0.038_674_37);
            assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
            let r = Sdp4::from_tle(&t).unwrap().state_km(-5_184.0).unwrap().0;
            let expected = Vec3::new(-29_020.025_871_28, 13_819.844_190_63, -5_713.336_791_83);
            assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn sdp4_matches_06251_epoch() {
        let __trace = stkcraft_trace::begin("crates::astro::src::sdp4::sdp4_matches_06251_epoch", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let t = tle(
                "1 06251U 62025E   06176.82412014  .00008885  00000-0  12808-3 0  3985",
                "2 06251  58.0579  54.0425 0030035 139.1568 221.1854 15.56387291  6774",
            );
            let r = Sdp4::from_tle(&t).unwrap().state_km(0.0).unwrap().0;
            let expected = Vec3::new(3_988.310_226_99, 5_498.966_572_35, 0.900_558_79);
            assert!((r - expected).norm() < 1.0e-3, "r={r:?} expected={expected:?}");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
