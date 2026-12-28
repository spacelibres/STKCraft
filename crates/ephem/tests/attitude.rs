//! Public Rust API checks. No internal frame or ephemeris helpers.

use stkcraft_ephem::{BodyFrame, BodyId, Origin, body_state, spice::Spk, spk_body_state};
use stkcraft_frames::{Eop, Frame, ecef_to_ned, rotation_quaternion, transform};
use stkcraft_math::{Mat3, Vec3};
use stkcraft_time::Epoch;

// The shared test fixture fails loudly on an absent file or missing pinned digest.
#[allow(clippy::expect_used)]
#[path = "../../../tests/support/naif.rs"]
mod naif;

fn compare(a: Vec3, b: Vec3) {
    let d = a - b;
    assert!([d.x, d.y, d.z].into_iter().all(|v| v.abs() < 1e-14), "{a:?} vs {b:?}");
}

#[test]
fn signed_rotations_match_rodrigues_including_half_turns() {
    let v = Vec3::new(0.125, -0.5, 0.75);
    for axis in [Vec3::new(1., 1., 1.), Vec3::new(-2., 1., 3.), Vec3::new(1., -4., 1.), Vec3::new(5., 2., -1.)] {
        let u = axis.normalized().unwrap();
        let angles = (-360..=360).map(|i| f64::from(i).to_radians());
        for angle in angles.chain([std::f64::consts::PI - 1e-12, std::f64::consts::PI + 1e-12]) {
            let (s, c) = angle.sin_cos();
            let rotate = |p: Vec3| p.scale(c) + u.cross(p).scale(s) + u.scale((1. - c) * u.dot(p));
            let [x, y, z] = [Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.), Vec3::new(0., 0., 1.)].map(rotate);
            let matrix = Mat3 { m: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]] };
            let q = rotation_quaternion(matrix).unwrap();
            assert!(q.w >= 0. && (q.norm() - 1.).abs() <= 64. * f64::EPSILON);
            compare(q.rotate(v), rotate(v));
        }
    }
}

#[test]
fn earth_and_local_frames_match_the_vector_path() {
    let v = Vec3::new(-0.25, 0.375, 0.75);
    for hour in 0..48 {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000 + hour * 3_600_000_000_000);
        let fixed = transform(Frame::Icrf, Frame::Itrf, v, t, &Eop::default()).unwrap();
        let state = body_state(BodyId::Earth, Origin::Geocentric, t).unwrap();
        compare(state.attitude_icrf_to_body.rotate(v), fixed);
        for (lat, lon) in [(-90., 0.), (-24.5, 143.), (0., -180.), (90., 90.)] {
            let local = BodyFrame::enu(BodyId::Earth, lat, lon).quaternion_from_icrf(t).unwrap().rotate(v);
            let ned = ecef_to_ned(fixed, lat.to_radians(), lon.to_radians());
            compare(local, Vec3::new(ned.y, ned.x, -ned.z));
        }
    }
}

#[test]
#[ignore = "requires local kernels/naif/de440s.bsp"]
fn de440s_and_analytic_translation_use_identical_attitude() {
    let (path, hash) = naif::required("de440s.bsp");
    let spk = Spk::from_verified_path(&path, hash).unwrap();
    for day in [-100, -1, 0, 1, 100] {
        let t = Epoch::from_tai_nanoseconds(800_000_000_000_000_000 + day * 86_400_000_000_000);
        for body in [BodyId::Earth, BodyId::Moon, BodyId::Sun] {
            let kernel = spk_body_state(&spk, body, Origin::Ssb, t).unwrap();
            let analytic = body_state(body, Origin::Geocentric, t).unwrap();
            assert_eq!(kernel.attitude_icrf_to_body, analytic.attitude_icrf_to_body);
            assert_eq!(kernel.angular_velocity_body_rad_s, analytic.angular_velocity_body_rad_s);
        }
    }
}
