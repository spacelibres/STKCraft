//! Compare the low-precision analytic planetary frame against independently
//! supplied SPK data. No commercial oracle or observation is involved.
#![cfg(test)]

#[path = "../../../tests/support/naif.rs"]
mod naif;

use stkcraft_ephem::{
    Body, body_position_icrf,
    spice::{Spk, et_from_tai},
};
use stkcraft_time::{Epoch, J2000_TT_TAI_NANOSECONDS};

#[test]
#[ignore = "requires verified local kernels/naif/de440s.bsp"]
fn planetary_preview_and_de440s_use_consistent_axes() {
    let (path, hash) = naif::required("de440s.bsp");
    let spk = Spk::from_verified_path(&path, hash).unwrap();
    // JPL's fit uses the Earth-Moon barycenter. Compare barycenters in the
    // same axes and report the distance to the actual Earth center separately.
    let mut samples = 0;
    let mut max_offset_km = 0.0_f64;
    for quarter_century in -2_i128..=2 {
        let t = Epoch::from_tai_nanoseconds(J2000_TT_TAI_NANOSECONDS + quarter_century * 788_940_000_000_000_000);
        let et = et_from_tai(t).unwrap();
        let offset = spk.state_between(399, 3, et).unwrap().position_km;
        let offset_km = offset.x.hypot(offset.y).hypot(offset.z);
        assert!(offset_km.is_finite() && offset_km > 0.);
        max_offset_km = max_offset_km.max(offset_km);
        for (body, barycenter) in
            [(Body::Mercury, 1), (Body::Venus, 2), (Body::Mars, 4), (Body::Jupiter, 5), (Body::Saturn, 6), (Body::Uranus, 7), (Body::Neptune, 8)]
        {
            let fit = body_position_icrf(body, t).unwrap();
            let reference = spk.state_between(barycenter, 3, et).unwrap().position_km;
            let delta = fit - reference;
            let km = delta.x.hypot(delta.y).hypot(delta.z);
            let angle = fit.cross(reference).norm().atan2(fit.dot(reference));
            assert!(km.is_finite() && angle.is_finite());
            // Catch a wrong sign or rotation axis. This is a coarse one-degree
            // frame regression, never a precision specification for the model.
            assert!(angle.to_degrees() < 1., "{body:?} {quarter_century} {angle}");
            eprintln!("planet-fit body={body:?} tt_quarter_centuries={quarter_century} difference_km={km} angle_rad={angle}");
            samples += 1;
        }
    }
    eprintln!("planet-fit samples={samples} max_earth_emb_km={max_offset_km}");
    assert_eq!(samples, 35);
}
