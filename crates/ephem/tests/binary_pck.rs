//! Reconstruct body-to-base columns and derivatives from archived native PCKMAT
//! outputs (base-to-body rows). No path or data are baked into the host.
#![cfg(test)]

#[path = "../../../tests/support/naif.rs"]
mod naif;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use stkcraft_ephem::spice::BinaryPck;
use stkcraft_math::{Quat, Vec3};

fn checked(path: &Path, expected: &str) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
    bytes
}

#[test]
#[ignore = "requires pinned lunar BPC and STKCRAFT_GEOCALC_GOLDEN"]
fn type2_physical_axes_and_derivatives_match_archived_rotations() {
    let dir = PathBuf::from(std::env::var_os("STKCRAFT_GEOCALC_GOLDEN").unwrap());
    let (lunar, hash) = naif::required("moon_pa_de440_200625.bpc");
    let moon = BinaryPck::parse(checked(&lunar, hash)).unwrap();
    let generated =
        BinaryPck::parse(checked(&dir.join("binary_pck_type2.bpc"), "5a274d45f6c60b33745a2a89594f0ef9d61451c8b9e4b9634fa3136f7972a59c")).unwrap();
    let csv =
        String::from_utf8(checked(&dir.join("binary_pck_native.csv"), "4c48bed3c45a4f8c3a916918cd0e28b38372dd6bcf69c7f7bbf2e204a63acf36")).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("classid,et,reference,r0,r1,r2,r3,r4,r5,r6,r7,r8,dr0,dr1,dr2,dr3,dr4,dr5,dr6,dr7,dr8"));
    let mut counts = [0, 0];
    let mut axis_error = 0.0_f64;
    let mut derivative_error = 0.0_f64;
    let mut rejected = 0;
    let z_axis = Vec3::new(0., 0., 1.);
    for line in lines {
        let mut fields = line.split(',');
        let id: i32 = fields.next().unwrap().parse().unwrap();
        let et: f64 = fields.next().unwrap().parse().unwrap();
        let base: i32 = fields.next().unwrap().parse().unwrap();
        let reference: Vec<f64> = fields.map(|s| s.parse().unwrap()).collect();
        assert_eq!(reference.len(), 18);
        let (pck, index) = match id {
            31008 => (&moon, 0),
            999001 => (&generated, 1),
            _ => panic!("unknown PCK class"),
        };
        counts[index] += 1;
        let Ok(state) = pck.orientation_at(id, base, et) else {
            rejected += 1;
            continue;
        };
        let [w, x, y, z] = state.quaternion;
        let q = Quat { w, x, y, z };
        assert!(q.norm().is_finite() && (q.norm() - 1.).abs() < 1e-14);
        let [a, b, c] = state.euler_rates_rad_s;
        // For the active product Z(phi) X(delta) Z(psi), add the three
        // instantaneous spins expressed in base axes. d(column)/dt = spin x column.
        let (s, cos) = state.euler_angles_rad[0].sin_cos();
        let spin = z_axis * a + Vec3::new(cos, s, 0.) * b + q.rotate(z_axis) * c;
        for (j, basis) in [Vec3::new(1., 0., 0.), Vec3::new(0., 1., 0.), z_axis].into_iter().enumerate() {
            let v = q.rotate(basis);
            let dv = spin.cross(v);
            for (k, (r, d)) in [(v.x, dv.x), (v.y, dv.y), (v.z, dv.z)].into_iter().enumerate() {
                let offset = j * 3 + k;
                let er = (r - reference[offset]).abs();
                let ed = (d - reference[offset + 9]).abs();
                assert!(er.is_finite() && ed.is_finite());
                axis_error = axis_error.max(er);
                derivative_error = derivative_error.max(ed);
            }
        }
    }
    println!("PCK2 rows={counts:?} rejected={rejected} max_abs_rotation={axis_error:e} max_abs_derivative_per_et_s={derivative_error:e}");
    assert_eq!(counts, [107, 7]);
    assert_eq!(rejected, 0);
    // Regression bounds for these two files, not an accuracy claim.
    assert!(axis_error < 1e-11 && derivative_error < 1e-14);
}
