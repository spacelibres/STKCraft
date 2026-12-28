use stkcraft_mathlib::binary64::{POWER_BIAS, decode};

#[test]
fn signed_coefficient_and_power_cover_every_exponent_and_boundary() {
    assert_eq!(POWER_BIAS, 1075);
    // IEEE 754 binary64, Table 2-4 in Oracle's Numerical Computation Guide.
    // Build fields by arithmetic, independently of the bit masks used by decode.
    let unit = 1u64 << 52;
    for raw in 0..=2047u64 {
        for fraction in [0, 1, unit / 2, unit - 1] {
            for sign in [0, 1] {
                let bits = (sign * 2048 + raw) * unit + fraction;
                let actual = decode(f64::from_bits(bits));
                if raw == 2047 {
                    assert_eq!(actual, None);
                    continue;
                }
                let (c, e) = if raw == 0 { (fraction, -1074) } else { (unit + fraction, raw as i32 - 1023 - 52) };
                let expected = if sign == 0 { c as i64 } else { -(c as i64) };
                let got = actual.unwrap();
                assert_eq!((got.coefficient, got.power as i32 - POWER_BIAS as i32), (expected, e));
            }
        }
    }
}

#[test]
fn zeros_do_not_force_a_smaller_common_power() {
    use stkcraft_mathlib::formulas::stats::covariance_psd;
    let mut a = [-0.0; 21];
    assert_eq!(covariance_psd(&a), Some(true));
    a[0] = f64::MAX;
    a[1] = -f64::MAX;
    a[2] = f64::MAX;
    assert_eq!(covariance_psd(&a), Some(true));
    a[2] = f64::MAX.next_down();
    assert_eq!(covariance_psd(&a), Some(false));
    a[20] = f64::NEG_INFINITY;
    assert_eq!(covariance_psd(&a), None);
}
