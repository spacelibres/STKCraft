//! Public API regression. The reference shares the TLE initialization,
//! DE440s reader, clock, frames and step size. It subtracts barycentric
//! states, uses direct pulls, a sector/chord eclipse formula and a
//! position-only RK4 recurrence. This checks consistency, not accuracy.
//! Test areas, masses and reflectivity are synthetic sensitivity inputs.
#![allow(clippy::unwrap_used)]
#[allow(clippy::expect_used)]
#[path = "../../../tests/support/naif.rs"]
mod naif;
use sha2::{Digest, Sha256};
use stkcraft_astro::{HpopConfig, LunisolarSource, Propagator, Tle, propagate, propagate_hpop_from_sources, tle_epoch_tai};
use stkcraft_ephem::spice::{Lsk, Spk};
use stkcraft_frames::{EarthRotation, Eop, Frame, transform};
use stkcraft_math::{Vec3, WGS84_A_KM, WGS84_MU_KM3_S2};
use stkcraft_time::TimeSpan;

#[test]
#[ignore = "requires pinned de440s.bsp and naif0012.tls, run in release mode"]
fn lunisolar_direct_arc() {
    let (file, pin) = naif::required("de440s.bsp");
    let ep = Spk::from_verified_path(&file, pin).unwrap();
    let (lsk_file, lsk_pin) = naif::required("naif0012.tls");
    let text = std::fs::read_to_string(lsk_file).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(text.as_bytes())), lsk_pin);
    let lsk = Lsk::parse(&text).unwrap();
    assert!(lsk.matches_utc_policy());
    let time = lsk.time_model().unwrap();
    let source = LunisolarSource::De440s { spk: &ep, time };
    let tle = Tle::parse_strict(
        "Vanguard",
        "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
        "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667",
    )
    .unwrap();
    let t0 = tle_epoch_tai(&tle).unwrap();
    let unverified = Spk::from_path(&file).unwrap();
    assert!(LunisolarSource::De440s { spk: &unverified, time }.positions(t0, true).is_err());
    let initial = propagate(&tle, &Propagator::TwoBody, 0.).unwrap();
    // IAU 2000 B1.9 and 2006 B3. Independent inputs from the sources in P2di.
    let k = (1. - 6.969290134e-10) / (1. - 1.550519768e-8);
    let mut counts = [0_usize; 3];
    for sign in [-1., 1.] {
        let mut r = initial.position_km;
        let mut v = initial.velocity_km_s;
        let mut sec = 0.;
        let mut acc = |p: Vec3, t: f64| {
            let tai = t0.checked_add(TimeSpan::from_seconds_f64(t).unwrap()).unwrap();
            let et = time.et_from_epoch(tai).unwrap();
            let earth = ep.state_between(399, 0, et).unwrap().position_km;
            let q = |id| (ep.state_between(id, 0, et).unwrap().position_km - earth).scale(k);
            let (sun, moon) = (q(10), q(301));
            let h = transform(Frame::Teme, Frame::Icrf, p, tai, &Eop::default()).unwrap();
            let pull = |body: Vec3, mu: f64| {
                let m = body - h;
                m.scale(mu * k / m.norm().powi(3)) - body.scale(mu * k / body.norm().powi(3))
            };
            let d = sun - h;
            let a = (695700. / d.norm()).asin();
            let b = (WGS84_A_KM / h.norm()).asin();
            let c = (-h.dot(d) / h.norm() / d.norm()).clamp(-1., 1.).acos();
            let lit = if a + b <= c {
                counts[0] += 1;
                1.
            } else if b >= a + c {
                counts[1] += 1;
                0.
            } else {
                counts[2] += 1;
                let x = (c * c + a * a - b * b) / (2. * c);
                let area = a * a * (x / a).clamp(-1., 1.).acos() + b * b * ((c - x) / b).clamp(-1., 1.).acos() - c * (a * a - x * x).max(0.).sqrt();
                1. - area / (std::f64::consts::PI * a * a)
            };
            let radiation = d.scale(-lit * (1361. / 299792458.) * (149597870.7 / d.norm()).powi(2) * 1.2 * 12.5 / 750. / (1000. * d.norm()));
            let f = pull(sun, 1.3271244004127942e11) + pull(moon, 4902.80011845755) + radiation;
            p.scale(-WGS84_MU_KM3_S2 / p.norm().powi(3)) + transform(Frame::Icrf, Frame::Teme, f, tai, &Eop::default()).unwrap()
        };
        for _ in 0..3600 {
            let mid = r + v.scale(sign * 0.5);
            let a = acc(r, sec);
            let b = acc(mid, sec + sign * 0.5);
            let c = acc(mid + a.scale(0.25), sec + sign * 0.5);
            let d = acc(r + v.scale(sign) + b.scale(0.5), sec + sign);
            r = r + v.scale(sign) + (a + b + c).scale(1. / 6.);
            v = v + (a + (b + c).scale(2.) + d).scale(sign / 6.);
            sec += sign;
        }
        let config = HpopConfig {
            gravity_degree: 0,
            step_s: 1.,
            srp: true,
            third_body: true,
            srp_cr: 1.2,
            area_m2: 12.5,
            mass_kg: 750.,
            ..Default::default()
        };
        let state = propagate_hpop_from_sources(&tle, &config, sec / 60., &EarthRotation::Equinox, &|_| Ok(Eop::default()), None, source).unwrap();
        let dr = (state.position_km - r).norm();
        let dv = (state.velocity_km_s - v).norm();
        println!("span={sec}: end point difference position {dr:e} km, velocity {dv:e} km/s");
        // Regression tolerances in km and km/s, not a physical error budget.
        assert!(dr < 1e-7 && dv < 1e-10);
    }
    println!("force stages full, dark, partial: {counts:?}");
    assert!(counts.iter().all(|&count| count > 0));
}
