//! Registry, id/domain validation and the error type that guards the public catalog.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::spec::{Domain, FormulaSpec, ProofStatus, SCHEMA_VERSION};

/// Why a [`FormulaSpec`] was refused or a lookup failed.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SpecError {
    #[error("missing, duplicate or invalid scoped evidence, or unsupported algorithm proof claim")]
    InvalidEvidence,
    #[error("formula id is empty")]
    EmptyId,
    #[error("formula id {0:?} must be domain-prefixed dot-separated with at least three segments, e.g. num.integrate.rk4")]
    InvalidId(String),
    #[error("formula id {id:?} does not match its domain {domain}")]
    DomainMismatch { id: String, domain: Domain },
    #[error("formula {0:?} is missing a source citation")]
    MissingSource(String),
    #[error("formula {0:?} is missing test vectors")]
    MissingTests(String),
    #[error("formula {0:?} is missing used_by references")]
    MissingUsedBy(String),
    #[error("formula {0:?} is missing symbols")]
    MissingSymbols(String),
    #[error("formula {0:?} is missing a LaTeX form")]
    MissingLatex(String),
    #[error("formula {0:?} is missing an implementation path")]
    MissingImplementation(String),
    #[error("formula {id:?} has a Lean reference but proof status {status:?} is not formalizable")]
    LeanWithNonFormalizable { id: String, status: ProofStatus },
    #[error("formula {id:?} uses unsupported schema version {version} (expected {SCHEMA_VERSION})")]
    UnsupportedSchemaVersion { id: String, version: u32 },
    #[error("duplicate formula id {0:?}")]
    DuplicateId(String),
    #[error("formula registry is empty")]
    EmptyRegistry,
}

/// Validate one entry without storing it.
///
/// The check is deliberately stricter than the C1 help text: a formula without a source, tests or a
/// `used_by` reference can never reach the public registry, and the id prefix must match the domain.
pub fn validate_spec(spec: &FormulaSpec) -> Result<(), SpecError> {
    let result = (|| {
        let prefix_domain = validate_id(&spec.id)?;
        if prefix_domain != spec.domain {
            return Err(SpecError::DomainMismatch { id: spec.id.clone(), domain: spec.domain });
        }
        if spec.schema_version != SCHEMA_VERSION {
            return Err(SpecError::UnsupportedSchemaVersion { id: spec.id.clone(), version: spec.schema_version });
        }
        if !spec.source.is_present() {
            return Err(SpecError::MissingSource(spec.id.clone()));
        }
        if spec.tests.is_empty() || spec.tests.iter().any(|test| test.id.trim().is_empty()) {
            return Err(SpecError::MissingTests(spec.id.clone()));
        }
        if spec.used_by.is_empty() || spec.used_by.iter().any(|user| user.trim().is_empty()) {
            return Err(SpecError::MissingUsedBy(spec.id.clone()));
        }
        if spec.symbols.is_empty() || spec.symbols.iter().any(|symbol| symbol.trim().is_empty()) {
            return Err(SpecError::MissingSymbols(spec.id.clone()));
        }
        if spec.latex.trim().is_empty() {
            return Err(SpecError::MissingLatex(spec.id.clone()));
        }
        if spec.implementation.crate_name.trim().is_empty()
            || spec.implementation.module.trim().is_empty()
            || spec.implementation.item.trim().is_empty()
        {
            return Err(SpecError::MissingImplementation(spec.id.clone()));
        }
        // A LeanRef records a mathematical statement. No executable-refinement certificate exists yet.
        if spec.proof_status == ProofStatus::Proved {
            return Err(SpecError::InvalidEvidence);
        }
        if spec.lean.is_some() && spec.proof_status == ProofStatus::NotFormalizable {
            return Err(SpecError::LeanWithNonFormalizable { id: spec.id.clone(), status: spec.proof_status });
        }
        Ok(())
    })();
    stkcraft_trace::function_result("mathlib::registry::validate_spec", || {
        stkcraft_trace::json!({
            "input":{"domain":spec.domain,"proof":spec.proof_status,"lean":spec.lean.is_some()},"output":{"valid":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

/// Validate an id and return the domain its first segment names.
pub fn validate_id(id: &str) -> Result<Domain, SpecError> {
    if id.is_empty() {
        return Err(SpecError::EmptyId);
    }
    let mut segments = id.split('.');
    let prefix = segments.next().unwrap_or_default();
    let domain = Domain::from_prefix(prefix).ok_or_else(|| SpecError::InvalidId(id.to_string()))?;
    let mut count = 1_usize;
    for segment in segments {
        count += 1;
        if !valid_segment(segment) {
            return Err(SpecError::InvalidId(id.to_string()));
        }
    }
    if count < 3 {
        return Err(SpecError::InvalidId(id.to_string()));
    }
    Ok(domain)
}

/// One id segment: non-empty ASCII letters/digits/underscore, starting with a letter.
fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && segment.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
}

/// Ordered, self-describing catalog of formula entries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    schema_version: u32,
    specs: BTreeMap<String, FormulaSpec>,
}

impl Registry {
    /// An empty registry carrying the current schema version.
    pub fn new() -> Self {
        Self { schema_version: SCHEMA_VERSION, specs: BTreeMap::new() }
    }

    /// Build a registry from entries, rejecting the first invalid or duplicate entry.
    pub fn with_specs<I>(specs: I) -> Result<Self, SpecError>
    where
        I: IntoIterator<Item = FormulaSpec>,
    {
        let mut registry = Self::new();
        for spec in specs {
            registry.register(spec)?;
        }
        Ok(registry)
    }

    /// Validate an entry and add it. Duplicate ids are refused, not overwritten.
    pub fn register(&mut self, spec: FormulaSpec) -> Result<(), SpecError> {
        validate_spec(&spec)?;
        if self.specs.contains_key(&spec.id) {
            return Err(SpecError::DuplicateId(spec.id));
        }
        self.specs.insert(spec.id.clone(), spec);
        Ok(())
    }

    /// Look up a formula by its stable id.
    pub fn get(&self, id: &str) -> Option<&FormulaSpec> {
        self.specs.get(id)
    }

    /// Whether the registry holds this id.
    pub fn contains(&self, id: &str) -> bool {
        self.specs.contains_key(id)
    }

    /// Number of registered formulas.
    pub fn len(&self) -> usize {
        self.specs.len()
    }

    /// Whether the registry is empty (used by `validate`).
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    /// Schema version of the stored catalog.
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Iterate over entries in id order.
    pub fn iter(&self) -> impl Iterator<Item = &FormulaSpec> {
        self.specs.values()
    }

    /// Iterate over stable ids in sorted order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.specs.keys().map(String::as_str)
    }

    /// Entries of one domain, in id order.
    pub fn by_domain(&self, domain: Domain) -> impl Iterator<Item = &FormulaSpec> {
        self.specs.values().filter(move |spec| spec.domain == domain)
    }

    /// The set of domains covered by the registry.
    pub fn domains(&self) -> BTreeSet<Domain> {
        self.specs.values().map(|spec| spec.domain).collect()
    }

    /// Re-validate the whole catalog. Used by `xtask mathlib` and by tests.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.specs.is_empty() {
            return Err(SpecError::EmptyRegistry);
        }
        for spec in self.specs.values() {
            validate_spec(spec)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{Implementation, LeanRef, Quantity, Source, SourceKind, TestKind, TestVector};

    fn valid_spec(id: &str, domain: Domain) -> FormulaSpec {
        FormulaSpec::new(id, "example", domain)
            .with_symbols(["x"])
            .with_latex("x = x")
            .with_source(Source::new(SourceKind::Book, "Example Book 2000, ch. 1"))
            .with_inputs([Quantity::new("x", "m", "input")])
            .with_outputs([Quantity::new("y", "m", "output")])
            .with_implementation(Implementation::new("formulas::num::example", "run"))
            .with_tests([TestVector::new("num.example.unit", TestKind::Unit)])
            .with_used_by(["crate:stkcraft-math"])
    }

    #[test]
    fn accepts_valid_spec() {
        let mut registry = Registry::new();
        registry.register(valid_spec("num.example.unit_formula", Domain::Num)).unwrap();
        assert_eq!(registry.len(), 1);
        assert!(registry.contains("num.example.unit_formula"));
        assert_eq!(registry.validate(), Ok(()));
    }

    #[test]
    fn rejects_missing_source() {
        let mut spec = valid_spec("num.example.no_source", Domain::Num);
        spec.source = Source::new(SourceKind::Book, "   ");
        let error = Registry::new().register(spec).unwrap_err();
        assert_eq!(error, SpecError::MissingSource("num.example.no_source".to_string()));
    }

    #[test]
    fn rejects_missing_tests() {
        let mut spec = valid_spec("num.example.no_test", Domain::Num);
        spec.tests.clear();
        let error = Registry::new().register(spec).unwrap_err();
        assert_eq!(error, SpecError::MissingTests("num.example.no_test".to_string()));
    }

    #[test]
    fn rejects_missing_used_by() {
        let mut spec = valid_spec("num.example.no_user", Domain::Num);
        spec.used_by.clear();
        let error = Registry::new().register(spec).unwrap_err();
        assert_eq!(error, SpecError::MissingUsedBy("num.example.no_user".to_string()));
    }

    #[test]
    fn rejects_invalid_ids() {
        for id in ["", "num", "Num.Example.Unit", "num..unit", "num.example.unit-x", "num.example."] {
            let error = validate_id(id).unwrap_err();
            assert!(matches!(error, SpecError::EmptyId | SpecError::InvalidId(_)), "{id:?} -> {error:?}");
        }
        let spec = valid_spec("num.example.valid_id", Domain::Num);
        let mut broken = spec;
        broken.id = "num".to_string();
        assert!(matches!(Registry::new().register(broken), Err(SpecError::InvalidId(_))));
    }

    #[test]
    fn rejects_domain_prefix_mismatch() {
        let mut spec = valid_spec("num.example.wrong_domain", Domain::Num);
        spec.domain = Domain::Time;
        let error = Registry::new().register(spec).unwrap_err();
        assert_eq!(error, SpecError::DomainMismatch { id: "num.example.wrong_domain".to_string(), domain: Domain::Time });
    }

    #[test]
    fn rejects_duplicate_ids() {
        let mut registry = Registry::new();
        registry.register(valid_spec("num.example.duplicate", Domain::Num)).unwrap();
        let error = registry.register(valid_spec("num.example.duplicate", Domain::Num)).unwrap_err();
        assert_eq!(error, SpecError::DuplicateId("num.example.duplicate".to_string()));
    }

    #[test]
    fn rejects_lean_reference_marked_not_formalizable() {
        let mut spec = valid_spec("frames.example.conflict", Domain::Frames);
        spec.lean = Some(LeanRef::new("stkcraft-formal", "Stkcraft.Frames", "chain_assoc", "pending-pin"));
        spec.proof_status = ProofStatus::NotFormalizable;
        let error = Registry::new().register(spec).unwrap_err();
        assert!(matches!(error, SpecError::LeanWithNonFormalizable { .. }));
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let mut spec = valid_spec("num.example.old_schema", Domain::Num);
        spec.schema_version = 0;
        let error = Registry::new().register(spec).unwrap_err();
        assert!(matches!(error, SpecError::UnsupportedSchemaVersion { version: 0, .. }));
    }

    #[test]
    fn unknown_lookup_is_none() {
        let registry = Registry::new();
        assert!(registry.get("num.unknown.item").is_none());
        assert!(!registry.contains("num.unknown.item"));
    }

    #[test]
    fn empty_registry_is_invalid() {
        assert_eq!(Registry::new().validate(), Err(SpecError::EmptyRegistry));
    }

    #[test]
    fn domain_views_are_consistent() {
        let registry = Registry::with_specs([valid_spec("num.example.first", Domain::Num), valid_spec("time.example.first", Domain::Time)]).unwrap();
        assert_eq!(registry.by_domain(Domain::Num).count(), 1);
        assert_eq!(registry.by_domain(Domain::Time).count(), 1);
        assert!(registry.domains().contains(&Domain::Num));
        assert_eq!(registry.ids().collect::<Vec<_>>(), vec!["num.example.first", "time.example.first"]);
    }
}
