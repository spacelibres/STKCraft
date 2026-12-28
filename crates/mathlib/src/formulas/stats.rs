//! Statistics and covariance validation for reports and state exchange.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};
use num_bigint::{BigInt, Sign};
use stkcraft_modules::SAFETY_COVARIANCE_FORMULA;

use super::public_spec;

/// Arithmetic mean of a finite, non-empty sample.
pub fn sample_mean(samples: &[f64]) -> Option<f64> {
    if samples.is_empty() || samples.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mut sum = 0.0;
    for value in samples {
        sum += value;
        if !sum.is_finite() {
            return None;
        }
    }
    Some(sum / samples.len() as f64)
}

/// Positive semidefiniteness of a symmetric 6x6 matrix given its lower
/// triangle in row order. Returns None on nonfinite input. Tests the exact
/// binary64 values, without estimating uncertainty or repairing the matrix.
///
/// Each entry is an integer significand times a power of two. Multiply the
/// entire matrix by one positive power of two (possibly a negative exponent)
/// to make it integral. At a positive pivot use p*C - b*bᵀ, not a division.
/// A zero pivot requires a zero residual column. See Stkcraft.covariance_packed64
/// for the raw-word model and its remaining Rust execution obligations.
/// At most 2098 initial bits, then B' ≤ 2B+1 for five steps (67167 bits).
pub fn covariance_psd(lower: &[f64; 21]) -> Option<bool> {
    let result = (|| {
        let decoded = lower.map(crate::binary64::decode);
        // A common scale must include all nonzero entries, even the smallest subnormal.
        // Zeros have no lower bound on the scale and need no shift.
        let base = decoded.iter().flatten().filter(|d| d.coefficient != 0).map(|d| d.power).min().unwrap_or(1);
        let mut matrix: [[BigInt; 6]; 6] = Default::default();
        let mut values = decoded.into_iter();
        for (i, row) in matrix.iter_mut().enumerate() {
            for slot in row.iter_mut().take(i + 1) {
                // Reject a nonfinite field before any pivot can produce an early verdict.
                let d = values.next()??;
                if d.coefficient != 0 {
                    *slot = BigInt::from(d.coefficient) << d.power.checked_sub(base)?;
                }
            }
        }
        for k in 0..6 {
            let pivot = matrix.get(k)?.get(k)?.clone();
            if pivot.sign() == Sign::Minus {
                return Some(false);
            }
            for i in k + 1..6 {
                let left = matrix.get(i)?.get(k)?.clone();
                if pivot.sign() == Sign::NoSign {
                    if left.sign() != Sign::NoSign {
                        return Some(false);
                    }
                    continue;
                }
                // The k-th column stays intact throughout this update.
                for j in k + 1..=i {
                    let product = &left * matrix.get(j)?.get(k)?;
                    let slot = matrix.get_mut(i)?.get_mut(j)?;
                    *slot = &pivot * &*slot - product;
                }
            }
        }
        Some(true)
    })();
    stkcraft_trace::function_result("mathlib::formulas::stats::covariance_psd", || {
        stkcraft_trace::json!({"input":{"formula":SAFETY_COVARIANCE_FORMULA,"order":6,"encoding":"lower-row-binary64",
            "units":"products of axis units"},"output":{"positive_semidefinite":result},"error":result.is_none()})
    });
    result
}

/// Statistics entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let specs = vec![
        public_spec(
            SAFETY_COVARIANCE_FORMULA,
            "Exact positive semidefiniteness of a state covariance",
            Domain::Stats,
            r"p>0:\ C'=pC-bb^\top;\quad p=0:\ b=0,\ C'=C",
            Source::new(SourceKind::Book, "Boyd and Vandenberghe, Convex Optimization (2004), Appendix A.5.5, Schur complement. Binary64 fields per Oracle Numerical Computation Guide, Table 2-4.")
                .with_url("https://web.stanford.edu/~boyd/cvxbook/bv_cvxbook.pdf#page=664"),
            &["p", "b", "C"],
            &[("lowerTriangle", "products of row and column units")],
            &[("positiveSemidefinite", "boolean")],
            "formulas::stats",
            "covariance_psd",
            &["crate:stkcraft-engine"],
            "stats.covariance.psd.property",
        )
        .with_assumptions([
            "Symmetric 6x6 covariance with 21 finite binary64 values in lower-triangle row order.",
            "Checks the represented numbers exactly. No tolerance, diagonal adjustment or statistical calibration.",
        ]),
        public_spec(
            "stats.mean.sample",
            "Sample arithmetic mean",
            Domain::Stats,
            "\\bar{x} = \\frac{1}{n} \\sum_{i=1}^{n} x_i",
            Source::new(SourceKind::Derived, "Standard definition of the arithmetic mean; validation by hand-computed unit vectors"),
            &["x_i", "n"],
            &[("samples", "any")],
            &[("mean", "any")],
            "formulas::stats",
            "sample_mean",
            &["crate:stkcraft-report"],
            "stats.mean.sample.unit",
        ),
    ];
    stkcraft_trace::function_result(
        "mathlib::formulas::stats::specs",
        || stkcraft_trace::json!({"input":{"domain":"stats"},"output":{"count":specs.len()}}),
    );
    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent integer oracle by Laplace expansion, at most six levels.
    // Entries here are below 1024, so even 6! products fit in i128.
    fn determinant(a: &[[i128; 6]; 6], rows: u32, columns: u32) -> i128 {
        if rows == 0 {
            return 1;
        }
        let first = rows.trailing_zeros() as usize;
        let mut sign = 1;
        let mut sum = 0;
        for column in 0..6 {
            let bit = 1 << column;
            if columns & bit != 0 {
                sum += sign * a[first][column] * determinant(a, rows & (rows - 1), columns ^ bit);
                sign = -sign;
            }
        }
        sum
    }

    fn compare(a: [[i128; 6]; 6]) -> bool {
        let reference = (1..64).all(|mask| determinant(&a, mask, mask) >= 0);
        let mut lower = [0.; 21];
        for (i, row) in a.iter().enumerate() {
            for j in 0..=i {
                lower[i * (i + 1) / 2 + j] = row[j] as f64;
            }
        }
        assert_eq!(covariance_psd(&lower), Some(reference), "{a:?}");
        reference
    }

    #[test]
    fn covariance_matches_principal_minors() {
        // Exhaust all six independent entries of a 3x3 block. Interleave
        // zero rows to exercise zero pivots before and after elimination.
        for mut code in 0..5_u32.pow(6) {
            let mut matrix = [[0i128; 6]; 6];
            for (i, j) in [(0, 0), (2, 0), (2, 2), (5, 0), (5, 2), (5, 5)] {
                let v = i128::from(code % 5) - 2;
                code /= 5;
                matrix[i][j] = v;
                matrix[j][i] = v;
            }
            compare(matrix);
        }
        // A nonsingular triangular factor followed by a dependent sixth
        // row gives rank five. Perturbing the last variance tests both sides.
        for seed in 0..64 {
            let mut factor = [[0i128; 5]; 6];
            let mut last = [0i128; 5];
            for (i, row) in factor.iter_mut().take(5).enumerate() {
                for (j, entry) in row.iter_mut().take(i + 1).enumerate() {
                    let value = if i == j { 1 + (seed + i) % 3 } else { (seed * (i + 1) + 3 * j + i * i) % 7 };
                    *entry = if i == j { value as i128 } else { value as i128 - 3 };
                    last[j] -= *entry;
                }
            }
            factor[5] = last;
            let gram: [[i128; 6]; 6] = std::array::from_fn(|i| std::array::from_fn(|j| factor[i].iter().zip(factor[j]).map(|(a, b)| a * b).sum()));
            for delta in [-1, 0, 1] {
                let mut matrix = gram;
                matrix[5][5] += delta;
                assert_eq!(compare(matrix), delta >= 0);
            }
        }
    }

    #[test]
    fn covariance_trace_identifies_formula_without_values() {
        #[derive(Default)]
        struct Capture(std::sync::Mutex<Vec<serde_json::Value>>);
        impl stkcraft_trace::Sink for Capture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let mut matrix = [123.875; 21];
        for (v, expected) in [(f64::NAN, None), (123.875, Some(true)), (0., Some(false))] {
            matrix[0] = v;
            assert_eq!(covariance_psd(&matrix), expected);
        }
        // Finish the suppression report before inspecting the capture. An assertion
        // under the sink lock must never poison a subsequent drop-time write.
        drop(guard);
        let records = std::mem::take(&mut *sink.0.lock().unwrap());
        let decoder = "mathlib::binary64::decode";
        let fields: Vec<_> = records.iter().filter(|r| r["function"] == decoder).collect();
        let limit = stkcraft_trace::MAX_RECORDS_PER_FUNCTION as usize;
        assert_eq!(fields.len(), limit);
        assert_eq!(records.last().unwrap()["suppressed"][decoder], 3 * matrix.len() - limit);
        for (i, field) in fields.iter().enumerate() {
            let expected = if i == 0 { ("Nan", None) } else { ("Normal", Some(true)) };
            assert_eq!(field["input"], serde_json::json!({"encoding":"IEEE 754 binary64","class":expected.0}));
            assert_eq!(field["output"], serde_json::json!({"decoded":i != 0,"implicit_unit":expected.1}));
            assert_eq!(field["error"], i == 0);
        }
        let rows: Vec<_> = records.iter().filter(|r| r["function"] == "mathlib::formulas::stats::covariance_psd").collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(records.len(), rows.len() + fields.len() + 1);
        for (row, (value, error)) in rows.iter().zip([(None, true), (Some(true), false), (Some(false), false)]) {
            assert_eq!(row["function"], "mathlib::formulas::stats::covariance_psd");
            assert_eq!(row["input"]["formula"], SAFETY_COVARIANCE_FORMULA);
            assert_eq!(row["output"]["positive_semidefinite"], serde_json::json!(value));
            assert_eq!(row["error"], error);
            assert!(!row.to_string().contains("123.875"));
        }
    }

    #[test]
    fn covariance_resolves_single_bit_boundaries_without_float_products() {
        let mut lower = [-0.; 21];
        assert_eq!(covariance_psd(&lower), Some(true));
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            lower[20] = x;
            assert_eq!(covariance_psd(&lower), None);
        }
        let tiny = f64::from_bits(1);
        for scale in [tiny, f64::MIN_POSITIVE, 1., 1e18, f64::MAX] {
            lower[0] = scale;
            lower[20] = scale;
            lower[15] = -scale;
            assert_eq!(covariance_psd(&lower), Some(true));
            lower[15] = f64::from_bits(scale.to_bits() - 1);
            assert_eq!(covariance_psd(&lower), Some(true));
            if scale != f64::MAX {
                lower[15] = f64::from_bits(scale.to_bits() + 1);
                assert_eq!(covariance_psd(&lower), Some(false));
            }
        }
        let mut extreme = [0.; 21];
        for i in [0, 2, 5, 9, 14] {
            extreme[i] = f64::MAX;
        }
        extreme[20] = tiny;
        assert_eq!(covariance_psd(&extreme), Some(true));
        extreme[15] = 1.;
        assert_eq!(covariance_psd(&extreme), Some(false));
    }

    #[test]
    fn mean_of_hand_computed_sample() {
        assert_eq!(sample_mean(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
        assert_eq!(sample_mean(&[-2.0, 2.0]), Some(0.0));
        assert!(sample_mean(&[]).is_none());
        assert!(sample_mean(&[1.0, f64::NAN]).is_none());
    }
}
