use stkcraft_mathlib::formulas::stats::covariance_psd;

fn power(n: i32) -> f64 {
    assert!((-1074..=1020).contains(&n));
    let bits = if n >= -1022 { ((n + 1023) as u64) << 52 } else { 1u64 << (n + 1074) };
    f64::from_bits(bits)
}

#[test]
fn pivot_sign_is_exact_at_the_singular_boundary() {
    let mut checks = 0;
    for mut exps in [
        [-537, -536, -511, 0, 509, 510],
        [-537, -537, -537, 510, 510, 510],
        [-537, -536, -535, -534, -533, -532],
        [0, 1, -1, 2, -2, 0],
        [510, 509, 508, 507, 506, 505],
    ] {
        for _ in 0..6 {
            let mut lower = [0.0; 21];
            for i in 0..6 {
                for j in 0..=i {
                    lower[i * (i + 1) / 2 + j] = if i == j { 5.0 } else { -1.0 } * power(exps[i] + exps[j]);
                }
            }
            // D (6I - 11^T) D is singular PSD with null vector inv(D) 1.
            // A negative change in any one diagonal makes that quadratic form negative.
            assert_eq!(covariance_psd(&lower), Some(true));
            checks += 1;
            for k in [0, 2, 5, 9, 14, 20] {
                let mut changed = lower;
                changed[k] = lower[k].next_down();
                assert_eq!(covariance_psd(&changed), Some(false));
                changed[k] = lower[k].next_up();
                assert_eq!(covariance_psd(&changed), Some(true));
                checks += 2;
            }
            exps.rotate_left(1);
        }
    }
    assert_eq!(checks, 390);
}
