//! Statistics and error propagation used by reports.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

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

/// Statistics entries (public).
pub fn specs() -> Vec<FormulaSpec> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_of_hand_computed_sample() {
        assert_eq!(sample_mean(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
        assert_eq!(sample_mean(&[-2.0, 2.0]), Some(0.0));
        assert!(sample_mean(&[]).is_none());
        assert!(sample_mean(&[1.0, f64::NAN]).is_none());
    }
}
