//! The public formula catalog (M13).
//!
//! Every entry is [`Status::Public`]: the metadata, pure Rust implementation and independent test
//! vectors are in the domain modules. `docs/mathlib.md` carries the generated table; this module is
//! the machine-readable source of truth. Sources are cited and never copied as text.

use crate::registry::{Domain, FormulaSpec, Implementation, LeanRef, Quantity, Registry, Source, SpecError, Status, TestKind, TestVector};

pub mod access;
pub mod frames;
pub mod num;
pub mod orbit;
pub mod sensor;
pub mod stats;
pub mod time;

/// Build one public entry with the shared defaults (status public, proof unproved, one test vector).
///
/// Kept as one flat constructor so each catalog row reads like the table in `docs/mathlib.md`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn public_spec(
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
    let test_kind = if test_id.ends_with(".published") {
        TestKind::Published
    } else if test_id.ends_with(".property") {
        TestKind::Property
    } else if test_id.ends_with(".boundary") {
        TestKind::Boundary
    } else {
        TestKind::Unit
    };
    // A test ID describes a class of checks. Only a measured or specified bound may set tolerance.
    let mut test = TestVector::new(test_id, test_kind);
    if let Some((_, criterion)) = crate::evidence::test_contract(id) {
        test = test.with_tolerance(criterion);
    }
    let spec = FormulaSpec::new(id, name, domain)
        .with_status(Status::Public)
        .with_symbols(symbols.iter().copied())
        .with_latex(latex)
        .with_source(source)
        .with_assumptions(["Finite inputs in the stated units. Further domain restrictions require the cited source and the implementation checks."])
        .with_inputs(inputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
        .with_outputs(outputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
        .with_implementation(Implementation::new(module, item))
        .with_tests([test])
        .with_used_by(used_by.iter().copied());
    stkcraft_trace::function_result("mathlib::formulas::public_spec", || {
        stkcraft_trace::json!({
            "input":{"domain":domain,"inputs":inputs.len(),"outputs":outputs.len()},"output":{"id":spec.id,"test_kind":test_kind}
        })
    });
    spec
}

/// The full public catalog, ordered by domain then id.
pub fn catalog() -> Vec<FormulaSpec> {
    let mut specs = Vec::new();
    specs.extend(num::specs());
    specs.extend(time::specs());
    specs.extend(frames::specs());
    specs.extend(orbit::specs());
    specs.extend(access::specs());
    specs.extend(sensor::specs());
    specs.extend(stats::specs());
    if let Ok(evidence) = crate::evidence::records() {
        for spec in &mut specs {
            if let Some(proof) = evidence.iter().find(|row| row.formula_id == spec.id) {
                spec.lean = Some(LeanRef::new("stkcraft_formal", "Stkcraft.Scientific", &proof.theorem, &proof.mathlib_rev));
            }
        }
    }
    stkcraft_trace::function_result("mathlib::formulas::catalog", || {
        stkcraft_trace::json!({
            "input":{"declared_count":catalog_len()},"output":{"count":specs.len()},"error":catalog_len()!=specs.len()
        })
    });
    specs
}

/// The public catalog as a validated [`Registry`].
pub fn registry() -> Result<Registry, SpecError> {
    let result = Registry::with_specs(catalog()).and_then(|registry| {
        crate::evidence::validate(&registry, &crate::evidence::records()?)?;
        Ok(registry)
    });
    stkcraft_trace::function_result("mathlib::formulas::registry", || {
        stkcraft_trace::json!({
            "input":{"expected":catalog_len()},"output":{"count":result.as_ref().ok().map(Registry::len)},"error":result.is_err()
        })
    });
    result
}

/// Constant catalog size. The traced catalog builder and the catalog
/// tests check the runtime entry count without I/O in this const function.
pub const fn catalog_len() -> usize {
    48
}

/// Domains that must be present in the public catalog.
pub const CAPACITY_DOMAINS: [Domain; 7] = [Domain::Num, Domain::Time, Domain::Frames, Domain::Orbit, Domain::Access, Domain::Sensor, Domain::Stats];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_populated_and_public() {
        assert!(crate::evidence::test_contract("missing.formula.id").is_none());
        let specs = catalog();
        assert_eq!(specs.len(), catalog_len());
        assert!(specs.iter().any(|spec| spec.id == "access.aer.localRates"));
        assert!(specs.iter().any(|spec| spec.id == "access.aer.localHorizontal"));
        for spec in &specs {
            assert_eq!(spec.status, Status::Public, "{}", spec.id);
            if spec.id == "frames.cio.iers2010" {
                assert!(spec.tests.iter().any(|t| t.tolerance.as_deref().is_some_and(|value| value.contains("SOFA"))));
            }
            assert!(
                spec.tests.iter().filter_map(|t| t.tolerance.as_deref()).all(|value| !matches!(
                    value,
                    "1e-10 relative to published vector" | "1e-12 relative invariant" | "1e-12 absolute at boundary" | "1e-12 absolute"
                )),
                "test kind alone cannot establish tolerance"
            );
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
    fn public_entries_cite_sources_and_users() {
        for spec in catalog() {
            assert!(!spec.source.citation.trim().is_empty(), "{} has no source", spec.id);
            assert!(!spec.tests.is_empty(), "{} has no test", spec.id);
            assert!(!spec.used_by.is_empty(), "{} has no used_by", spec.id);
        }
    }
}
