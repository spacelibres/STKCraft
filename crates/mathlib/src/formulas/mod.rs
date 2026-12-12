//! The public formula catalog (M13).
//!
//! Every entry is [`Status::Public`]: the metadata, pure Rust implementation and independent test
//! vectors are in the domain modules. `docs/mathlib.md` carries the generated table; this module is
//! the machine-readable source of truth. Sources are cited and never copied as text.

use crate::registry::{Domain, FormulaSpec, Implementation, ProofStatus, Quantity, Registry, Source, SpecError, Status, TestKind, TestVector};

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
    let __trace = stkcraft_trace::begin(
        "mathlib::formulas::mod::public_spec",
        || stkcraft_trace::json!({"domain":format!("{:?}",domain),"symbols":symbols.len(),"inputs":inputs.len(),"outputs":outputs.len(),"uses":used_by.len(),"content_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let test_kind = if test_id.ends_with(".published") {
            TestKind::Published
        } else if test_id.ends_with(".property") {
            TestKind::Property
        } else if test_id.ends_with(".boundary") {
            TestKind::Boundary
        } else {
            TestKind::Unit
        };
        let tolerance = match test_kind {
            TestKind::Published => "1e-10 relative to published vector",
            TestKind::Property => "1e-12 relative invariant",
            TestKind::Boundary => "1e-12 absolute at boundary",
            TestKind::Unit => "1e-12 absolute",
        };
        FormulaSpec::new(id, name, domain)
            .with_status(Status::Public)
            .with_symbols(symbols.iter().copied())
            .with_latex(latex)
            .with_source(source)
            .with_assumptions(["纯 Rust 实现；数值有限性与适用域由公开测试和边界测试约束。"])
            .with_inputs(inputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
            .with_outputs(outputs.iter().map(|(name, unit)| Quantity::new(*name, *unit, *name)))
            .with_implementation(Implementation::new(module, item))
            .with_tests([TestVector::new(test_id, test_kind).with_tolerance(tolerance)])
            .with_used_by(used_by.iter().copied())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"domain":format!("{:?}",value.domain),"status":format!("{:?}",value.status),"tests":value.tests.len(),"content_redacted":true})
    });
    __result
}

/// The full public catalog, ordered by domain then id.
pub fn catalog() -> Vec<FormulaSpec> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::mod::catalog", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut specs = Vec::new();
        specs.extend(num::specs());
        specs.extend(time::specs());
        specs.extend(frames::specs());
        specs.extend(orbit::specs());
        specs.extend(access::specs());
        specs.extend(sensor::specs());
        specs.extend(stats::specs());
        specs
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"count":value.len()})
    });
    __result
}

/// The public catalog as a validated [`Registry`].
pub fn registry() -> Result<Registry, SpecError> {
    let __trace = stkcraft_trace::begin("mathlib::formulas::mod::registry", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| Registry::with_specs(catalog()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","count":v.len()}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Number of public entries in the formula catalog.
pub const fn catalog_len() -> usize {
    18
}

/// Domains that must be present in the public catalog.
pub const CAPACITY_DOMAINS: [Domain; 7] = [Domain::Num, Domain::Time, Domain::Frames, Domain::Orbit, Domain::Access, Domain::Sensor, Domain::Stats];

/// Proof status helper used by tests: derived geometry entries are not formalized.
pub(crate) fn not_formalizable() -> ProofStatus {
    let __trace = stkcraft_trace::begin("mathlib::formulas::mod::not_formalizable", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| ProofStatus::NotFormalizable)();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"proof_status":format!("{:?}",value)})
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_populated_and_public() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::mod::catalog_is_populated_and_public", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let specs = catalog();
            assert_eq!(specs.len(), catalog_len());
            assert!((10..=20).contains(&specs.len()), "catalog must have 10-20 entries");
            for spec in &specs {
                assert_eq!(spec.status, Status::Public, "{}", spec.id);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn catalog_registers_and_validates() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::mod::catalog_registers_and_validates", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = registry().unwrap();
            assert_eq!(registry.validate(), Ok(()));
            assert_eq!(registry.len(), catalog_len());
            let domains = registry.domains();
            for domain in CAPACITY_DOMAINS {
                assert!(domains.contains(&domain), "missing domain {domain}");
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn catalog_ids_are_unique_and_valid() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::formulas::mod::catalog_ids_are_unique_and_valid", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = registry().unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for spec in registry.iter() {
                assert!(seen.insert(spec.id.clone()), "duplicate id {}", spec.id);
                assert_eq!(crate::registry::validate_id(&spec.id).unwrap(), spec.domain);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn public_entries_cite_sources_and_users() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::formulas::mod::public_entries_cite_sources_and_users", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for spec in catalog() {
                assert!(!spec.source.citation.trim().is_empty(), "{} has no source", spec.id);
                assert!(!spec.tests.is_empty(), "{} has no test", spec.id);
                assert!(!spec.used_by.is_empty(), "{} has no used_by", spec.id);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
