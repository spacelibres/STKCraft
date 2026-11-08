//! The example formula catalog (M13 skeleton).
//!
//! Every entry is [`Status::Planned`]: the metadata shape and provenance rules are real, the
//! implementations and test vectors are not written yet. `docs/mathlib.md` carries the full table;
//! this module is the machine-readable seed that `cargo xtask mathlib` will later generate the docs
//! from. Sources are cited (author, year, section, DOI/URL) and never copied as text.

use crate::registry::{Domain, FormulaSpec, Implementation, ProofStatus, Quantity, Registry, Source, SpecError, Status, TestKind, TestVector};

mod access;
mod frames;
mod num;
mod orbit;
mod sensor;
mod stats;
mod time;

/// Build one planned entry with the shared defaults (status planned, proof unproved, one unit test).
///
/// Kept as one flat constructor so each catalog row reads like the table in `docs/mathlib.md`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn planned_spec(
    id: &str,
    name: &str,
    domain: Domain,
    latex: &str,
    source: Source,
    symbols: &[&str],
    inputs: &[(&str, &str)],
    outputs: &[(&str, &str)],
    module: &str,
    item: &str,
    used_by: &[&str],
    test_id: &str,
) -> FormulaSpec {
    FormulaSpec::new(id, name, domain)
        .with_status(Status::Planned)
        .with_symbols(symbols.iter().copied())
        .with_latex(latex)
        .with_source(source)
        .with_assumptions(["示例条目：尚未实现，假设与适用范围在实现时按出处补全。"])
        .with_inputs(inputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
        .with_outputs(outputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
        .with_implementation(Implementation::new(module, item))
        .with_tests([TestVector::new(test_id, TestKind::Unit)])
        .with_used_by(used_by.iter().copied())
}

/// The full example catalog, ordered by domain then id.
pub fn catalog() -> Vec<FormulaSpec> {
    let mut specs = Vec::new();
    specs.extend(num::specs());
    specs.extend(time::specs());
    specs.extend(frames::specs());
    specs.extend(orbit::specs());
    specs.extend(access::specs());
    specs.extend(sensor::specs());
    specs.extend(stats::specs());
    specs
}

/// The example catalog as a validated [`Registry`].
pub fn registry() -> Result<Registry, SpecError> {
    Registry::with_specs(catalog())
}

/// Number of planned entries in the example catalog.
pub const fn catalog_len() -> usize {
    18
}

/// Domains that must be present in the example catalog.
pub const CAPACITY_DOMAINS: [Domain; 7] = [Domain::Num, Domain::Time, Domain::Frames, Domain::Orbit, Domain::Access, Domain::Sensor, Domain::Stats];

/// Proof status helper used by tests: derived geometry entries are not formalized.
pub(crate) fn not_formalizable() -> ProofStatus {
    ProofStatus::NotFormalizable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_populated_and_planned() {
        let specs = catalog();
        assert_eq!(specs.len(), catalog_len());
        assert!((10..=20).contains(&specs.len()), "example catalog must have 10-20 entries");
        for spec in &specs {
            assert_eq!(spec.status, Status::Planned, "{}", spec.id);
        }
    }

    #[test]
    fn catalog_registers_and_validates() {
        let registry = registry().unwrap();
        assert_eq!(registry.validate(), Ok(()));
        assert_eq!(registry.len(), catalog_len());
        let domains = registry.domains();
        for domain in CAPACITY_DOMAINS {
            assert!(domains.contains(&domain), "missing domain {domain}");
        }
    }

    #[test]
    fn catalog_ids_are_unique_and_valid() {
        let registry = registry().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for spec in registry.iter() {
            assert!(seen.insert(spec.id.clone()), "duplicate id {}", spec.id);
            assert_eq!(crate::registry::validate_id(&spec.id).unwrap(), spec.domain);
        }
    }

    #[test]
    fn planned_entries_cite_sources_and_users() {
        for spec in catalog() {
            assert!(!spec.source.citation.trim().is_empty(), "{} has no source", spec.id);
            assert!(!spec.tests.is_empty(), "{} has no test", spec.id);
            assert!(!spec.used_by.is_empty(), "{} has no used_by", spec.id);
        }
    }
}
