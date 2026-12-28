use super::*;
use sha2::{Digest, Sha256};
use stkcraft_modules::propagation::egm96::*;

#[test]
fn egm96_data_matches_pinned_icgem_subset() {
    let mut hash = Sha256::new();
    hash.update(GM_KM3_S2.to_le_bytes());
    hash.update(RADIUS_KM.to_le_bytes());
    let mut rows = COEFFICIENTS.into_iter();
    for n in 2..=8 {
        for m in 0..=n {
            let (degree, order, c, s) = rows.next().unwrap();
            assert_eq!((degree, order), (n, m));
            hash.update([n, m]);
            hash.update(c.to_le_bytes());
            hash.update(s.to_le_bytes());
        }
    }
    assert!(rows.next().is_none());
    assert_eq!(format!("{:x}", hash.finalize()), SUBSET_SHA256);
}

// The full file stays outside the repository. Verify its bytes before parsing.
#[test]
#[ignore = "requires pinned STKCRAFT_EGM96_GFC"]
fn egm96_matches_icgem_source() {
    use std::io::Read;
    let file = std::fs::File::open(std::env::var_os("STKCRAFT_EGM96_GFC").unwrap()).unwrap();
    let mut bytes = Vec::new();
    file.take(5_620_001).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 5_620_000);
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), SOURCE_SHA256);
    let text = std::str::from_utf8(&bytes).unwrap();
    let header = |key: &str| text.lines().find(|l| l.starts_with(key)).unwrap().split_whitespace().nth(1).unwrap();
    assert_eq!(header("modelname"), "EGM96");
    assert_eq!(header("tide_system"), "tide_free");
    assert!(!text.lines().any(|l| l.starts_with("norm ")));
    assert_eq!(header("earth_gravity_constant").parse::<f64>().unwrap() / 1e9, GM_KM3_S2);
    assert_eq!(header("radius").parse::<f64>().unwrap() / 1e3, RADIUS_KM);
    let mut rows = text.lines().filter(|l| l.starts_with("gfc ")).map(|l| {
        let mut row = l.split_whitespace().skip(1);
        (
            row.next().unwrap().parse::<u8>().unwrap(),
            row.next().unwrap().parse::<u8>().unwrap(),
            row.next().unwrap().parse::<f64>().unwrap(),
            row.next().unwrap().parse::<f64>().unwrap(),
        )
    });
    assert_eq!(rows.next().unwrap(), (0, 0, 1., 0.));
    for row in COEFFICIENTS {
        assert_eq!(rows.next().unwrap(), row);
    }
    assert_eq!(rows.next().unwrap().0, 9);
}

// Independent scalar potential from Rodrigues' formula. Explicit factorials,
// longitude and geocentric latitude instead of the force kernel's recurrence.
fn potential(p: Vec3, degree: u8) -> f64 {
    let factorial = |k: i32| (1..=k).map(f64::from).product::<f64>();
    let radius = p.norm();
    let sin_lat = p.z / radius;
    let cos_lat = p.x.hypot(p.y) / radius;
    let lon = p.y.atan2(p.x);
    let mut sum = 1.;
    for (n, m, c, s) in COEFFICIENTS {
        if n > degree {
            break;
        }
        let (n, m) = (i32::from(n), i32::from(m));
        let norm = (f64::from((2 * n + 1) * if m == 0 { 1 } else { 2 }) * factorial(n - m) / factorial(n + m)).sqrt();
        let mut poly = 0.;
        for k in 0..=(n - m) / 2 {
            poly += (-1_f64).powi(k) * factorial(2 * n - 2 * k) * sin_lat.powi(n - 2 * k - m)
                / (factorial(k) * factorial(n - k) * factorial(n - 2 * k - m));
        }
        let angle = f64::from(m) * lon;
        sum += (RADIUS_KM / radius).powi(n) * norm * poly * cos_lat.powi(m) / 2_f64.powi(n) * (c * angle.cos() + s * angle.sin());
    }
    GM_KM3_S2 / radius * sum
}

#[test]
fn egm96_teme_force_matches_independent_fixed_potential_gradient() {
    let t0 = Epoch::from_utc(utc_date(2024, 1, 1).unwrap()).unwrap();
    let mut max = 0_f64;
    for degree in [4, 8] {
        let cfg = HpopConfig { gravity_degree: degree, ..Default::default() };
        for t in [t0, offset_epoch(t0, 21600.).unwrap()] {
            for r in [
                Vec3::new(7000., 0., 0.),
                Vec3::new(0., 0., 6900.),
                Vec3::new(0., 0., -6900.),
                Vec3::new(1e-8, -1e-8, 6800.),
                Vec3::new(-5500., 3000., 4000.),
                Vec3::new(1000., -23000., -11000.),
            ] {
                let gradient = |axis: Vec3| {
                    let h = 1e-4 * r.norm();
                    let pair = |d: f64| potential(r + axis.scale(d), degree) - potential(r - axis.scale(d), degree);
                    (8. * pair(h) - pair(2. * h)) / (12. * h)
                };
                let expected = Vec3::new(gradient(Vec3::new(1., 0., 0.)), gradient(Vec3::new(0., 1., 0.)), gradient(Vec3::new(0., 0., 1.)));
                let teme = transform(Frame::Itrf, Frame::Teme, r, t, &Eop::default()).unwrap();
                let a = hpop_accel(teme, Vec3::ZERO, t, &cfg, &mut HpopForces::zero_eop()).unwrap();
                let fixed = transform(Frame::Teme, Frame::Itrf, a, t, &Eop::default()).unwrap();
                let delta = (fixed - expected).norm();
                assert!(delta.is_finite());
                max = max.max(delta);
            }
        }
    }
    eprintln!("EGM96 24 force comparisons, max {max:e} km/s²");
    assert!(max < 5e-13);
}

#[test]
fn egm96_force_traces_and_rejects_invalid_domains() {
    let t = Epoch::from_utc(utc_date(2024, 1, 1).unwrap()).unwrap();
    let rows = crate::test_trace::capture(|| {
        let force = |radius, degree| crate::gravity::egm96_teme(Vec3::new(radius, 0., 0.), t, degree, &HpopForces::zero_eop());
        assert!(force(7000., 8).is_ok());
        assert!(force(7000., 7).is_err());
        assert!(force(6000., 4).is_err());
        assert!(force(f64::NAN, 4).is_err());
    });
    for name in ["astro::gravity::egm96_teme", "astro::gravity::fixed_acceleration"] {
        for failed in [false, true] {
            assert!(rows.iter().any(|r| r["function"] == name && r["error"] == failed), "{name} {failed}");
        }
    }
}
