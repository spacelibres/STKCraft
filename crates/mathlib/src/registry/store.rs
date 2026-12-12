//! Registry, id/domain validation and the error type that guards the public catalog.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::spec::{Domain, FormulaSpec, ProofStatus, SCHEMA_VERSION};

/// Why a [`FormulaSpec`] was refused or a lookup failed.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SpecError {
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
    let __trace = stkcraft_trace::begin(
        "mathlib::registry::validate_spec",
        || stkcraft_trace::json!({"schema_version":spec.schema_version,"domain":format!("{:?}",spec.domain),"test_count":spec.tests.len(),"use_count":spec.used_by.len(),"id_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        if spec.lean.is_some() && spec.proof_status == ProofStatus::NotFormalizable {
            return Err(SpecError::LeanWithNonFormalizable { id: spec.id.clone(), status: spec.proof_status });
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Validate an id and return the domain its first segment names.
pub fn validate_id(id: &str) -> Result<Domain, SpecError> {
    let __trace = stkcraft_trace::begin("mathlib::registry::validate_id", || stkcraft_trace::json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","domain":format!("{:?}",v)}),
            Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// One id segment: non-empty ASCII letters/digits/underscore, starting with a letter.
fn valid_segment(segment: &str) -> bool {
    let __trace = stkcraft_trace::begin("mathlib::registry::valid_segment", || stkcraft_trace::json!({"segment_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        !segment.is_empty()
            && segment.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            && segment.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"valid":value})
    });
    __result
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
        let __trace = stkcraft_trace::begin("mathlib::registry::new", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { schema_version: SCHEMA_VERSION, specs: BTreeMap::new() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"schema_version":value.schema_version,"count":value.specs.len()})
        });
        __result
    }

    /// Build a registry from entries, rejecting the first invalid or duplicate entry.
    pub fn with_specs<I>(specs: I) -> Result<Self, SpecError>
    where
        I: IntoIterator<Item = FormulaSpec>,
    {
        let __trace = stkcraft_trace::begin("mathlib::registry::with_specs", || stkcraft_trace::json!({"specs":"iterator"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut registry = Self::new();
            for spec in specs {
                registry.register(spec)?;
            }
            Ok(registry)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => stkcraft_trace::json!({"status":"ok","count":v.specs.len()}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Validate an entry and add it. Duplicate ids are refused, not overwritten.
    pub fn register(&mut self, spec: FormulaSpec) -> Result<(), SpecError> {
        let __trace = stkcraft_trace::begin(
            "mathlib::registry::register",
            || stkcraft_trace::json!({"count":self.specs.len(),"schema_version":spec.schema_version,"domain":format!("{:?}",spec.domain),"id_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            validate_spec(&spec)?;
            if self.specs.contains_key(&spec.id) {
                return Err(SpecError::DuplicateId(spec.id));
            }
            self.specs.insert(spec.id.clone(), spec);
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => stkcraft_trace::json!({"status":"ok","count":self.specs.len()}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Look up a formula by its stable id.
    pub fn get(&self, id: &str) -> Option<&FormulaSpec> {
        let __trace = stkcraft_trace::begin("mathlib::registry::get", || stkcraft_trace::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.get(id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"found":value.is_some()})
        });
        __result
    }

    /// Whether the registry holds this id.
    pub fn contains(&self, id: &str) -> bool {
        let __trace = stkcraft_trace::begin("mathlib::registry::contains", || stkcraft_trace::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.contains_key(id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"found":value})
        });
        __result
    }

    /// Number of registered formulas.
    pub fn len(&self) -> usize {
        let __trace = stkcraft_trace::begin("mathlib::registry::len", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.len())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"count":value})
        });
        __result
    }

    /// Whether the registry is empty (used by `validate`).
    pub fn is_empty(&self) -> bool {
        let __trace = stkcraft_trace::begin("mathlib::registry::is_empty", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.is_empty())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"empty":value})
        });
        __result
    }

    /// Schema version of the stored catalog.
    pub fn schema_version(&self) -> u32 {
        let __trace = stkcraft_trace::begin("mathlib::registry::schema_version", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.schema_version)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"schema_version":value})
        });
        __result
    }

    /// Iterate over entries in id order.
    pub fn iter(&self) -> impl Iterator<Item = &FormulaSpec> {
        let __trace = stkcraft_trace::begin("mathlib::registry::iter", || stkcraft_trace::json!({"count":self.specs.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.values())();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"iterator":"deferred","size_hint":__result.size_hint()}));
        __result
    }

    /// Iterate over stable ids in sorted order.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        let __trace = stkcraft_trace::begin("mathlib::registry::ids", || stkcraft_trace::json!({"count":self.specs.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.keys().map(String::as_str))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"iterator":"deferred","size_hint":__result.size_hint()}));
        __result
    }

    /// Entries of one domain, in id order.
    pub fn by_domain(&self, domain: Domain) -> impl Iterator<Item = &FormulaSpec> {
        let __trace = stkcraft_trace::begin(
            "mathlib::registry::by_domain",
            || stkcraft_trace::json!({"count":self.specs.len(),"domain":format!("{:?}",domain)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.specs.values().filter(move |spec| spec.domain == domain))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"iterator":"deferred","size_hint":__result.size_hint()}));
        __result
    }

    /// The set of domains covered by the registry.
    pub fn domains(&self) -> BTreeSet<Domain> {
        let __trace = stkcraft_trace::begin("mathlib::registry::domains", || stkcraft_trace::json!({"count":self.specs.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result: BTreeSet<Domain> = (|| self.specs.values().map(|spec| spec.domain).collect())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"domains":value.iter().map(|v|format!("{:?}",v)).collect::<Vec<_>>()})
        });
        __result
    }

    /// Re-validate the whole catalog. Used by `xtask mathlib` and by tests.
    pub fn validate(&self) -> Result<(), SpecError> {
        let __trace = stkcraft_trace::begin("mathlib::registry::validate", || stkcraft_trace::json!({"count":self.specs.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.specs.is_empty() {
                return Err(SpecError::EmptyRegistry);
            }
            for spec in self.specs.values() {
                validate_spec(spec)?;
            }
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => stkcraft_trace::json!({"status":"ok"}),
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{Implementation, LeanRef, Quantity, Source, SourceKind, TestKind, TestVector};

    fn valid_spec(id: &str, domain: Domain) -> FormulaSpec {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::valid_spec", || stkcraft_trace::json!({"id":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            FormulaSpec::new(id, "example", domain)
                .with_symbols(["x"])
                .with_latex("x = x")
                .with_source(Source::new(SourceKind::Book, "Example Book 2000, ch. 1"))
                .with_inputs([Quantity::new("x", "m", "input")])
                .with_outputs([Quantity::new("y", "m", "output")])
                .with_implementation(Implementation::new("formulas::num::example", "run"))
                .with_tests([TestVector::new("num.example.unit", TestKind::Unit)])
                .with_used_by(["crate:stkcraft-math"])
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn accepts_valid_spec() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::accepts_valid_spec", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut registry = Registry::new();
            registry.register(valid_spec("num.example.unit_formula", Domain::Num)).unwrap();
            assert_eq!(registry.len(), 1);
            assert!(registry.contains("num.example.unit_formula"));
            assert_eq!(registry.validate(), Ok(()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_missing_source() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_missing_source", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("num.example.no_source", Domain::Num);
            spec.source = Source::new(SourceKind::Book, "   ");
            let error = Registry::new().register(spec).unwrap_err();
            assert_eq!(error, SpecError::MissingSource("num.example.no_source".to_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_missing_tests() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_missing_tests", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("num.example.no_test", Domain::Num);
            spec.tests.clear();
            let error = Registry::new().register(spec).unwrap_err();
            assert_eq!(error, SpecError::MissingTests("num.example.no_test".to_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_missing_used_by() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_missing_used_by", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("num.example.no_user", Domain::Num);
            spec.used_by.clear();
            let error = Registry::new().register(spec).unwrap_err();
            assert_eq!(error, SpecError::MissingUsedBy("num.example.no_user".to_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_invalid_ids() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_invalid_ids", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            for id in ["", "num", "Num.Example.Unit", "num..unit", "num.example.unit-x", "num.example."] {
                let error = validate_id(id).unwrap_err();
                assert!(matches!(error, SpecError::EmptyId | SpecError::InvalidId(_)), "{id:?} -> {error:?}");
            }
            let spec = valid_spec("num.example.valid_id", Domain::Num);
            let mut broken = spec;
            broken.id = "num".to_string();
            assert!(matches!(Registry::new().register(broken), Err(SpecError::InvalidId(_))));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_domain_prefix_mismatch() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_domain_prefix_mismatch", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("num.example.wrong_domain", Domain::Num);
            spec.domain = Domain::Time;
            let error = Registry::new().register(spec).unwrap_err();
            assert_eq!(error, SpecError::DomainMismatch { id: "num.example.wrong_domain".to_string(), domain: Domain::Time });
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_duplicate_ids() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_duplicate_ids", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut registry = Registry::new();
            registry.register(valid_spec("num.example.duplicate", Domain::Num)).unwrap();
            let error = registry.register(valid_spec("num.example.duplicate", Domain::Num)).unwrap_err();
            assert_eq!(error, SpecError::DuplicateId("num.example.duplicate".to_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_lean_reference_marked_not_formalizable() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_lean_reference_marked_not_formalizable", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("frames.example.conflict", Domain::Frames);
            spec.lean = Some(LeanRef::new("stkcraft-formal", "Stkcraft.Frames", "chain_assoc", "pending-pin"));
            spec.proof_status = ProofStatus::NotFormalizable;
            let error = Registry::new().register(spec).unwrap_err();
            assert!(matches!(error, SpecError::LeanWithNonFormalizable { .. }));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let __trace =
            stkcraft_trace::begin("crates::mathlib::src::registry::store::rejects_unsupported_schema_version", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut spec = valid_spec("num.example.old_schema", Domain::Num);
            spec.schema_version = 0;
            let error = Registry::new().register(spec).unwrap_err();
            assert!(matches!(error, SpecError::UnsupportedSchemaVersion { version: 0, .. }));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn unknown_lookup_is_none() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::unknown_lookup_is_none", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry = Registry::new();
            assert!(registry.get("num.unknown.item").is_none());
            assert!(!registry.contains("num.unknown.item"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn empty_registry_is_invalid() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::empty_registry_is_invalid", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(Registry::new().validate(), Err(SpecError::EmptyRegistry));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn domain_views_are_consistent() {
        let __trace = stkcraft_trace::begin("crates::mathlib::src::registry::store::domain_views_are_consistent", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let registry =
                Registry::with_specs([valid_spec("num.example.first", Domain::Num), valid_spec("time.example.first", Domain::Time)]).unwrap();
            assert_eq!(registry.by_domain(Domain::Num).count(), 1);
            assert_eq!(registry.by_domain(Domain::Time).count(), 1);
            assert!(registry.domains().contains(&Domain::Num));
            assert_eq!(registry.ids().collect::<Vec<_>>(), vec!["num.example.first", "time.example.first"]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
