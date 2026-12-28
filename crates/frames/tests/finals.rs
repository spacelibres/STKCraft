use sha2::{Digest, Sha256};
use stkcraft_frames::Eop;

fn reference() -> Result<String, Box<dyn std::error::Error>> {
    let data = std::fs::read_to_string(std::env::var("STKCRAFT_IERS_A")?)?;
    assert_eq!(format!("{:x}", Sha256::digest(data.as_bytes())), "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961");
    Ok(data)
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn finals_bulletin_a_matches_independent_astropy_columns() {
    // Astropy 8.0.2 IERS_A.open, packed little-endian f64, original order.
    let data = reference().unwrap();
    let rows = Eop::parse_iers(&data).unwrap();
    let mut hash = Sha256::new();
    for r in &rows {
        for n in [r.mjd, r.xp_arcsec, r.yp_arcsec, r.ut1_minus_utc_s] {
            hash.update(n.to_le_bytes());
        }
    }
    assert_eq!(rows.len(), 20031);
    assert_eq!(format!("{:x}", hash.finalize()), "27105b38ba8b20aabdb308cda69522e72ae5c6591424b07711b9936aa0fa023d");
}

#[test]
fn compact_parser_cannot_swallow_extra_columns_or_bad_dates() {
    // Invalid inputs only. No test data used as scientific evidence.
    for bad in ["20 1 1 58849 I 0 0 0 extra", "20 1 1 58850 I 0 0 0", "20 2 31 58900 P 0 0 0", "20 1 1 0 0 0\nbad"] {
        assert!(Eop::parse_iers(bad).is_err());
    }
}

#[test]
fn finals_rejects_malformed_and_oversized_buffers() {
    use stkcraft_frames::{Finals2000A, MAX_FINALS_BYTES};
    for bad in [&[][..], &[255], &[b' '; 257], &[b' '; 68], &[b'\t'; 80], &vec![b' '; MAX_FINALS_BYTES + 1]] {
        assert!(Finals2000A::parse(bad).is_err());
    }
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn interpolation_goes_through_the_time_provider_but_last_knot_stays_readable() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use stkcraft_frames::Finals2000A;
    use stkcraft_time::{Epoch, TimeSpan};
    struct Calls(AtomicUsize);
    impl stkcraft_trace::Sink for Calls {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            if fields["function"] == "time::DailyUt1::interpolate" && fields["error"] == false {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    let data = reference().unwrap();
    let series = Finals2000A::parse(data.as_bytes()).unwrap();
    let (_, end, _) = series.coverage().unwrap();
    let leap = Epoch::from_iso_utc("2016-12-31T23:59:60.999999999Z").unwrap();
    let calls = Arc::new(Calls(AtomicUsize::new(0)));
    let _guard = stkcraft_trace::install(calls.clone());
    assert!(series.sample(end, true).is_ok());
    assert!(series.sample(end.checked_add(TimeSpan::from_nanoseconds(1)).unwrap(), true).is_err());
    assert!(series.sample(end.checked_sub(TimeSpan::from_nanoseconds(1)).unwrap(), false).is_err());
    assert_eq!(calls.0.load(Ordering::Relaxed), 0);
    assert!(series.sample(leap, false).is_ok());
    assert_eq!(calls.0.load(Ordering::Relaxed), 1);
}

#[test]
#[ignore = "requires pinned STKCRAFT_IERS_A"]
fn finals_leap_seconds_prediction_policy_and_no_extrapolation() {
    use stkcraft_frames::Finals2000A;
    use stkcraft_time::{Epoch, TimeSpan, utc_date};
    let midnight = |y, m, d| Epoch::from_utc(utc_date(y, m, d).unwrap()).unwrap();
    let data = reference().unwrap();
    let daily = Finals2000A::parse(data.as_bytes()).unwrap();
    assert_eq!(daily.sha256(), format!("{:x}", Sha256::digest(data.as_bytes())));
    let (start, stop, count) = daily.coverage().unwrap();
    assert_eq!((start, stop, count), (midnight(1973, 1, 2), midnight(2027, 11, 5), 20031));
    let ns = TimeSpan::from_nanoseconds(1);
    assert!(daily.sample(start.checked_sub(ns).unwrap(), true).is_err());
    assert!(daily.sample(stop.checked_add(ns).unwrap(), true).is_err());
    let before = midnight(2016, 12, 31);
    let after = midnight(2017, 1, 1);
    let leap = after.checked_sub(TimeSpan::from_nanoseconds(500_000_000)).unwrap();
    let a = daily.sample(before, false).unwrap().value;
    let b = daily.sample(after, false).unwrap().value;
    let c = daily.sample(leap, false).unwrap().value;
    // ILRS GODL approximate site from P2b. Compare speed at the 2016 leap
    // to the leading Earth rotation term, not to an observed station state.
    use stkcraft_frames::{EARTH_ROTATION_RAD_S, Frame, geodetic_to_ecef};
    use stkcraft_math::Vec3;
    let fixed = geodetic_to_ecef(39.0206_f64.to_radians(), (-76.82770_f64).to_radians(), 0.019184);
    let speed_at = |when| {
        stkcraft_frames::transform_state_at(Frame::Itrf, Frame::Icrf, fixed, Vec3::new(0., 0., 0.), when, |t| daily.sample(t, false).map(|s| s.value))
    };
    let speed = speed_at(leap).unwrap().1.norm();
    assert!(speed_at(start).is_err());
    let expected_speed = fixed.x.hypot(fixed.y) * EARTH_ROTATION_RAD_S;
    assert!((speed - expected_speed).abs() < 1e-6, "{speed} vs {expected_speed} km/s");
    // Independent weighted endpoint sum on UT1-TAI. The two offsets
    // straddling the 2016 leap are 36 and 37 s (IERS Bulletin C 52).
    let expected = ((a.ut1_minus_utc_s - 36.) * 0.5 + (b.ut1_minus_utc_s - 37.) * 86400.5) / 86401.;
    assert!((c.ut1_minus_utc_s - 36. - expected).abs() < 2e-14);
    assert!((c.yp_arcsec - (a.yp_arcsec * 0.5 + b.yp_arcsec * 86400.5) / 86401.).abs() < 1e-15);
    let last = midnight(2026, 10, 29);
    assert_eq!(daily.prediction_flags(start, last).unwrap(), (false, false));
    assert!(daily.prediction_flags(last, start).is_err());
    assert_eq!(daily.prediction_flags(last, stop).unwrap(), (true, true));
    assert!(daily.sample(last, false).is_ok());
    assert!(daily.sample(last.checked_add(ns).unwrap(), false).is_err());
    assert_eq!(daily.spans().len(), 2);
    assert_eq!(daily.spans()[1].start, last);
    assert_eq!(daily.spans()[1].stop, stop);
    // Mutations exercise rejection paths only. They never supply numerical reference values.
    let rows: Vec<_> = data.lines().take(3).collect();
    for corrupt in [
        format!("{}\n{}", rows[0], rows[2]),
        format!("{}\n{}", rows[0], rows[0]),
        format!("{}\n{}\n{}", rows[0], &rows[1][..15], rows[2]),
        rows[0][..67].to_owned(),
    ] {
        assert!(Finals2000A::parse(corrupt.as_bytes()).is_err());
    }
    for at in [0, 8, 16, 24, 42, 57, 62] {
        let mut bad = rows[0].as_bytes().to_vec();
        bad[at] = b'?';
        assert!(Finals2000A::parse(&bad).is_err());
    }
    for (at, flags) in [(16, (true, false)), (57, (false, true))] {
        let mut mixed = rows[0].as_bytes().to_vec();
        mixed[at] = b'P';
        let one = Finals2000A::parse(&mixed).unwrap();
        assert_eq!(one.prediction_flags(start, start).unwrap(), flags);
        assert!(one.sample(start, false).is_err());
    }
}
