//! Statistics and error propagation used by reports.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;

/// Arithmetic mean of a finite, non-empty sample.
pub fn sample_mean(samples: &[f64]) -> Option<f64> {
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::stats::sample_mean",
        || stkcraft_trace::json!({"count":samples.len(),"values":samples.iter().take(64).map(|v|stkcraft_trace::number(*v)).collect::<Vec<_>>(),"truncated":samples.len()>64}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"mean":value.map(stkcraft_trace::number)})
    });
    __result
}

/// Statistics entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::stats::specs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        vec![public_spec(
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
        )]
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value.len()})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_of_hand_computed_sample() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::stats::mean_of_hand_computed_sample", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(sample_mean(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
            assert_eq!(sample_mean(&[-2.0, 2.0]), Some(0.0));
            assert!(sample_mean(&[]).is_none());
            assert!(sample_mean(&[1.0, f64::NAN]).is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
