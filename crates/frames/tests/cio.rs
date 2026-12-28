//! Earth attitude reference. Inputs and matrix from the IAU SOFA
//! Earth Attitude cookbook, sections 5.1 and 5.6 (2007-04-05).
use stkcraft_frames::{EarthAttitude, EarthRotation, Eop, Frame, IersCio, transform};
use stkcraft_math::Vec3;
use stkcraft_time::Epoch;

fn example() -> Result<(Epoch, Eop), stkcraft_time::TimeError> {
    let epoch = Epoch::from_iso_utc("2007-04-05T12:00:00Z")?;
    let eop = Eop { ut1_minus_utc_s: -0.072073685, xp_arcsec: 0.0349282, yp_arcsec: 0.4833163, ..Eop::default() };
    Ok((epoch, eop))
}

#[test]
fn attitude_axes_match_mission_and_node_geometry() {
    let (t, mut eop) = example().unwrap();
    let a = EarthAttitude::mission(t, &eop).unwrap();
    let pole = Vec3::new(0., 0., 1.);
    let z = transform(Frame::Fixed, Frame::Icrf, pole, t, &eop).unwrap();
    let x = transform(Frame::Fixed, Frame::Icrf, Vec3::new(1., 0., 0.), t, &eop).unwrap();
    assert_eq!(a.icrf_to_fixed.transpose().mul_vec(pole), z);
    let ra = a.pole_ra_rad.unwrap();
    let dec = a.pole_dec_rad;
    assert!((z - Vec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())).norm() < 1e-14);
    let node = pole.cross(z).normalized().unwrap();
    let w = a.rotation_rad.unwrap();
    assert!((x - (node * w.cos() + z.cross(node) * w.sin())).norm() < 1e-14);
    assert_eq!(a.separation_rad(&a), 0.);
    let missing = EarthRotation::Iers2010(None);
    let at = |_| Ok::<_, stkcraft_frames::FrameError>(eop.clone());
    assert!(missing.transform_at(Frame::Icrf, Frame::Fixed, pole, t, at).is_err());
    assert!(missing.transform_state_at(Frame::Fixed, Frame::Icrf, pole, Vec3::ZERO, t, at).is_err());
    assert_eq!(missing.transform_at(Frame::Fixed, Frame::Ecef, pole, t, at).unwrap(), pole);
    assert_eq!(missing.transform_at(Frame::Icrf, Frame::Gcrf, pole, t, at).unwrap(), pole);
    eop.yp_arcsec = f64::INFINITY;
    assert!(EarthAttitude::mission(t, &eop).is_err());
    assert!(IersCio::parse([b""; 3]).is_err());
}

#[test]
#[ignore = "requires STKCRAFT_CIO_DIR containing exact IERS tables 5.2a/b/d"]
fn published_cio_orientation_and_corrupt_input() {
    let dir = std::path::PathBuf::from(std::env::var_os("STKCRAFT_CIO_DIR").unwrap());
    let mut tables = ["tab5.2a.txt", "tab5.2b.txt", "tab5.2d.txt"].map(|f| std::fs::read(dir.join(f)).unwrap());
    let series = IersCio::parse(tables.each_ref().map(Vec::as_slice)).unwrap();
    let (t, eop) = example().unwrap();
    let actual = series.orientation(t, &eop, Some([0.1750, -0.2259])).unwrap();
    let reference = [
        [0.973104317697536, 0.230363826239128, -0.000703163481769],
        [-0.230363800456036, 0.973104570632801, 0.000118545368117],
        [0.000711560162594, 0.000046626402444, 0.999999745754024],
    ];
    let peak =
        actual.attitude.icrf_to_fixed.m.into_iter().flatten().zip(reference.into_iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0., f64::max);
    println!("SOFA 5.6 maximum matrix component difference {peak:e}");
    assert!(peak < 1e-10);
    // The same TT instant can be queried with different EOP or CIP corrections.
    let nominal = series.orientation(t, &eop, None).unwrap();
    // Differential identity of IERS 2010 chapter 5. Holding UT1-UTC at
    // the published value, +100 ns advances ERA by the UT1 rate times dt.
    let after = t.checked_add(stkcraft_time::TimeSpan::from_nanoseconds(100)).unwrap();
    let advance = series.orientation(after, &eop, None).unwrap().era_rad - nominal.era_rad;
    let expected = std::f64::consts::TAU * (1. + 0.00273781191135448) * 1e-7 / 86400.;
    println!("100 ns ERA increment residual {:.12e} rad", advance - expected);
    assert!((advance - expected).abs() < 2e-14);
    assert_ne!(nominal.cip_y, actual.cip_y);
    let mut other = eop.clone();
    other.ut1_minus_utc_s = f64::NAN;
    assert!(series.orientation(t, &other, None).is_err());
    assert_eq!(actual.attitude.icrf_to_fixed.m, series.orientation(t, &eop, Some([0.1750, -0.2259])).unwrap().attitude.icrf_to_fixed.m);
    assert!(series.orientation(t, &eop, Some([f64::NAN, 0.])).is_err());
    assert!(series.orientation(Epoch::from_iso_utc("2200-01-01T00:00:00Z").unwrap(), &eop, None).is_err());
    for table in 0..3 {
        tables[table][0] ^= 1;
        assert!(IersCio::parse(tables.each_ref().map(Vec::as_slice)).is_err());
        tables[table][0] ^= 1;
    }
    let model = EarthRotation::Iers2010(Some(std::sync::Arc::new(series)));
    let at = |_| Ok::<_, stkcraft_frames::FrameError>(eop.clone());
    let z = Vec3::new(0., 0., 1.);
    let (p, v) = model.transform_state_at(Frame::Fixed, Frame::Icrf, z, Vec3::ZERO, t, at).unwrap();
    assert_eq!(p, nominal.attitude.icrf_to_fixed.transpose().mul_vec(z));
    assert_eq!(model.transform_at(Frame::Ecef, Frame::Icrf, z, t, at).unwrap(), p);
    assert!(v.norm().is_finite());
}
