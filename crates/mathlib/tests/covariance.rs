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

// Cross-check the public decision against elementary principal minors and Gram
// factorizations. Keep the order stable for replay with Stkcraft.packedVerdict.
#[test]
fn packed_words_distinguish_invalid_negative_and_semidefinite() {
    const DIAG: [usize; 6] = [0, 2, 5, 9, 14, 20];
    const SIGN: u64 = 1 << 63;
    const ONE: u64 = 1.0_f64.to_bits();
    const MAX: u64 = f64::MAX.to_bits();
    let mut counts = [0_usize; 3];
    let mut verify = |v: [u64; 21], oracle: Option<bool>| {
        let got = covariance_psd(&v.map(f64::from_bits));
        assert_eq!(got, oracle, "case {}: {v:x?}", counts.iter().sum::<usize>());
        counts[match got {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        }] += 1;
    };
    // A lone nonzero off-diagonal has a negative order-two minor.
    for k in 0..21 {
        for bits in [0, 1, (1 << 52) - 1, 1 << 52, ONE, MAX] {
            for sign in [0, SIGN] {
                let mut v = [0; 21];
                v[k] = bits | sign;
                verify(v, Some(bits == 0 || (sign == 0 && DIAG.contains(&k))));
            }
        }
        for invalid in [0x7ff0_0000_0000_0000, 0x7ff0_0000_0000_0001, 0x7ff8_0000_0000_0000] {
            for sign in [0, SIGN] {
                let mut v = [0; 21];
                v[0] = SIGN | ONE;
                v[k] = invalid | sign;
                verify(v, None);
            }
        }
    }
    // Every possible exponent and both signs, spanning the six diagonal slots.
    for e in 0..2048_u64 {
        for sign in [0, SIGN] {
            let mut v = [0; 21];
            v[DIAG[e as usize % 6]] = sign | (e << 52) | 1;
            verify(v, (e != 2047).then_some(sign == 0));
        }
    }
    // Diagonals are 2^-1074 and 2^1022, so the exact determinant changes
    // sign across the three adjacent doubles around |offdiag| = 2^-26.
    let bound = (1023_u64 - 26) << 52;
    for (i, di) in DIAG.into_iter().enumerate() {
        for (j, dj) in DIAG.into_iter().enumerate().take(i) {
            for (a, b) in [(1, 2045 << 52), (2045 << 52, 1)] {
                for sign in [0, SIGN] {
                    for t in [bound - 1, bound, bound + 1] {
                        let mut v = [0; 21];
                        v[di] = a;
                        v[dj] = b;
                        v[di - i + j] = t | sign;
                        verify(v, Some(t <= bound));
                    }
                }
            }
        }
    }
    // At least one of the first five components is nonzero, and the last is one.
    // Decreasing the final diagonal gives a negative 2-by-2 principal minor.
    for n in 0..16 {
        let z = [n - 8, 2 - n, 5, n % 3, -3, 1];
        for t in [ONE - 1, ONE, ONE + 1] {
            // Use a singular leading Gram case, A = z z^T plus a final perturbation.
            let mut v = [0; 21];
            let mut p = 0;
            for i in 0..6 {
                for j in 0..=i {
                    v[p] = f64::from(z[i] * z[j]).to_bits();
                    p += 1;
                }
            }
            v[20] = t;
            verify(v, Some(t >= ONE));
        }
    }
    // Unit triangular Gram factors guarantee 5 positive pivots. The sixth
    // is exactly zero, one or negative one according to the chosen offset.
    for n in 0..20 {
        let mut rows = [[0_i32; 5]; 6];
        for (i, r) in rows.iter_mut().enumerate() {
            for (j, t) in r.iter_mut().enumerate() {
                if j == i {
                    *t = 1
                } else if j < i {
                    *t = ((i * 3 + j * 5 + n) % 9) as i32 - 4
                }
            }
        }
        for d in [-1, 0, 1] {
            let mut v = [0; 21];
            let mut p = 0;
            for (i, r) in rows.iter().enumerate() {
                for s in &rows[..=i] {
                    let mut dot = r.iter().zip(s).map(|(a, b)| a * b).sum::<i32>();
                    if p == 20 {
                        dot += d
                    }
                    v[p] = f64::from(dot).to_bits();
                    p += 1;
                }
            }
            verify(v, Some(d >= 0));
        }
    }
    assert_eq!(counts, [128, 2323, 2311]);
}
