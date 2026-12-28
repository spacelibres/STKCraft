//! Integration checks for the public catalog: counts, serialization and validation guards.

use stkcraft_mathlib::formulas::{CAPACITY_DOMAINS, catalog, catalog_len, registry};
use stkcraft_mathlib::{Domain, Registry, SpecError, Status, validate_spec};

#[test]
fn public_catalog_matches_declared_length() {
    let catalogue = catalog();
    assert_eq!(catalogue.len(), catalog_len());
    assert_eq!(catalogue.len(), 48);
    assert!(catalogue.iter().any(|spec| spec.id == stkcraft_modules::SAFETY_COVARIANCE_FORMULA && spec.domain == Domain::Stats));
}

#[test]
fn catalog_validates_per_domain() {
    let registry = registry().expect("example catalog must validate");
    registry.validate().expect("catalog must stay valid");
    let per_domain = CAPACITY_DOMAINS.iter().map(|domain| registry.by_domain(*domain).count()).sum::<usize>();
    assert_eq!(per_domain, registry.len(), "every catalog entry belongs to a covered domain");
    assert!(registry.by_domain(Domain::Coverage).count() == 0, "coverage formulas are V0.2+");
}

#[test]
fn serialized_registry_uses_camel_case_and_schema_version() {
    let registry = registry().expect("example catalog must validate");
    let json = serde_json::to_string_pretty(&registry).expect("registry serializes");
    assert!(json.contains("\"schemaVersion\": 1"), "{json}");
    assert!(json.contains("\"proofStatus\": \"unproved\""), "{json}");
    assert!(json.contains("\"used_by\"") || json.contains("\"usedBy\""), "used_by must serialize");
    let parsed: Registry = serde_json::from_str(&json).expect("registry deserializes");
    assert_eq!(parsed.len(), registry.len());
    assert_eq!(parsed.schema_version(), registry.schema_version());
    assert_eq!(parsed.ids().collect::<Vec<_>>(), registry.ids().collect::<Vec<_>>());
}

#[test]
fn tampered_formula_is_rejected() {
    let mut catalogue = catalog();
    let Some(first) = catalogue.first_mut() else {
        panic!("example catalog must not be empty");
    };
    first.source.citation = "   ".to_string();
    assert!(matches!(validate_spec(first), Err(SpecError::MissingSource(_))));
}

#[test]
fn every_formula_is_public_tested_and_cited() {
    for spec in catalog() {
        assert_eq!(spec.status, Status::Public, "{} must be public", spec.id);
        assert!(!spec.source.citation.trim().is_empty(), "{} lacks source", spec.id);
        assert!(!spec.tests.is_empty(), "{} lacks tests", spec.id);
        assert!(!spec.used_by.is_empty(), "{} lacks used_by", spec.id);
        assert!(spec.implementation.crate_name == "stkcraft-mathlib");
        assert!(spec.implementation.module.starts_with("formulas::"), "{} module path", spec.id);
        assert!(
            spec.tests.iter().all(|test| test.tolerance.as_ref().is_some_and(|tolerance| !tolerance.trim().is_empty())),
            "{} test tolerance",
            spec.id
        );
    }
}
