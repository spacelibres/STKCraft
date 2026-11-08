//! Statistics and error propagation used by reports.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::planned_spec;

/// Statistics entries (all planned).
pub fn specs() -> Vec<FormulaSpec> {
    vec![planned_spec(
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
