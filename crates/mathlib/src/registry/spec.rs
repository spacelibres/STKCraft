//! Formula metadata types: the shape of a [`FormulaSpec`] and its supporting records.
//!
//! Field names follow `docs/mathlib.md`; the JSON form uses camelCase for the struct fields and
//! lowercase/snake_case for the enums.

use serde::{Deserialize, Serialize};

/// Current [`FormulaSpec`] schema version. Breaking changes bump this and the mathlib major version.
pub const SCHEMA_VERSION: u32 = 1;

/// The seven public formula domains. `orbit` is also reachable through the `astro` id prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    Num,
    Time,
    Frames,
    Orbit,
    Access,
    Sensor,
    Coverage,
    Stats,
}

impl Domain {
    /// Every domain, in registry order.
    pub const ALL: [Domain; 8] =
        [Domain::Num, Domain::Time, Domain::Frames, Domain::Orbit, Domain::Access, Domain::Sensor, Domain::Coverage, Domain::Stats];

    /// Stable lowercase name used in ids and JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Domain::Num => "num",
            Domain::Time => "time",
            Domain::Frames => "frames",
            Domain::Orbit => "orbit",
            Domain::Access => "access",
            Domain::Sensor => "sensor",
            Domain::Coverage => "coverage",
            Domain::Stats => "stats",
        }
    }

    /// Map the first id segment to a domain. `astro` is the historical alias of `orbit`.
    pub fn from_prefix(prefix: &str) -> Option<Self> {
        let __trace = stkcraft_trace::begin("mathlib::spec::Domain::from_prefix", || stkcraft_trace::json!({"prefix_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match prefix {
            "num" => Some(Domain::Num),
            "time" => Some(Domain::Time),
            "frames" => Some(Domain::Frames),
            "orbit" | "astro" => Some(Domain::Orbit),
            "access" => Some(Domain::Access),
            "sensor" => Some(Domain::Sensor),
            "coverage" => Some(Domain::Coverage),
            "stats" => Some(Domain::Stats),
            _ => None,
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"domain":__result.map(|v|format!("{:?}",v))}));
        __result
    }
}

impl std::fmt::Display for Domain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let __trace = stkcraft_trace::begin("mathlib::spec::Domain::fmt", || stkcraft_trace::json!({"domain":self.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| f.write_str(self.as_str()))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
        __result
    }
}

/// Lifecycle of a formula: implemented and gated, planned (spec only) or deprecated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Public,
    #[default]
    Planned,
    Deprecated,
}

/// Formal-proof state of a core identity. Only `proved` may be reported as verified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofStatus {
    Proved,
    #[default]
    Unproved,
    NotFormalizable,
}

/// What kind of publication a formula comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Book,
    Paper,
    Standard,
    /// Independent derivation from geometry/definitions with a named basis (no original paper).
    Derived,
}

/// What kind of test backs a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TestKind {
    /// Published reference vectors (e.g. SGP4 verification set).
    Published,
    /// Property/invariant test (conservation, round-trip, bounds).
    Property,
    /// Unit test on a hand-computed value.
    Unit,
    /// Boundary or hostile-input test.
    Boundary,
}

/// Structured provenance: citation plus optional DOI/URL. Nothing is copied from the source text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub kind: SourceKind,
    pub citation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Source {
    pub fn new(kind: SourceKind, citation: impl Into<String>) -> Self {
        let __trace =
            stkcraft_trace::begin("mathlib::spec::Source::new", || stkcraft_trace::json!({"inputs_redacted":true,"kind":format!("{:?}",kind)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { kind, citation: citation.into(), doi: None, url: None })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"kind":format!("{:?}",__result.kind),"citation_present":!__result.citation.is_empty(),"doi_present":__result.doi.is_some(),"url_present":__result.url.is_some()}),
        );
        __result
    }

    pub fn with_doi(mut self, doi: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::Source::with_doi",
            || stkcraft_trace::json!({"kind":format!("{:?}",self.kind),"citation_present":!self.citation.is_empty(),"doi_present":self.doi.is_some(),"url_present":self.url.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.doi = Some(doi.into());
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"kind":format!("{:?}",__result.kind),"citation_present":!__result.citation.is_empty(),"doi_present":__result.doi.is_some(),"url_present":__result.url.is_some()}),
        );
        __result
    }

    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::Source::with_url",
            || stkcraft_trace::json!({"kind":format!("{:?}",self.kind),"citation_present":!self.citation.is_empty(),"doi_present":self.doi.is_some(),"url_present":self.url.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.url = Some(url.into());
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"kind":format!("{:?}",__result.kind),"citation_present":!__result.citation.is_empty(),"doi_present":__result.doi.is_some(),"url_present":__result.url.is_some()}),
        );
        __result
    }

    /// A source counts as present only when the citation has non-whitespace text.
    pub fn is_present(&self) -> bool {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::Source::is_present",
            || stkcraft_trace::json!({"kind":format!("{:?}",self.kind),"citation_present":!self.citation.is_empty(),"doi_present":self.doi.is_some(),"url_present":self.url.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| !self.citation.trim().is_empty())();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"result":__result}));
        __result
    }
}

/// A named input or output with an explicit unit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quantity {
    pub name: String,
    pub unit: String,
    pub description: String,
}

impl Quantity {
    pub fn new(name: impl Into<String>, unit: impl Into<String>, description: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("mathlib::spec::Quantity::new", || stkcraft_trace::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { name: name.into(), unit: unit.into(), description: description.into() })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"content_redacted":true}));
        __result
    }
}

/// The unique in-crate implementation path of a formula.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Implementation {
    pub crate_name: String,
    pub module: String,
    pub item: String,
}

impl Implementation {
    /// Implementation inside `stkcraft-mathlib` (the normal case).
    pub fn new(module: impl Into<String>, item: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("mathlib::spec::Implementation::new", || stkcraft_trace::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { crate_name: "stkcraft-mathlib".to_string(), module: module.into(), item: item.into() })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"content_redacted":true}));
        __result
    }
}

/// One test that backs a formula.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestVector {
    pub id: String,
    pub kind: TestKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<String>,
}

impl TestVector {
    pub fn new(id: impl Into<String>, kind: TestKind) -> Self {
        let __trace =
            stkcraft_trace::begin("mathlib::spec::TestVector::new", || stkcraft_trace::json!({"inputs_redacted":true,"kind":format!("{:?}",kind)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { id: id.into(), kind, tolerance: None })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"kind":format!("{:?}",__result.kind),"tolerance_present":__result.tolerance.is_some()}),
        );
        __result
    }

    pub fn with_tolerance(mut self, tolerance: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::TestVector::with_tolerance",
            || stkcraft_trace::json!({"kind":format!("{:?}",self.kind),"tolerance_present":self.tolerance.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.tolerance = Some(tolerance.into());
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"kind":format!("{:?}",__result.kind),"tolerance_present":__result.tolerance.is_some()}),
        );
        __result
    }
}

/// Reference to the Lean 4 statement that formalizes a core identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeanRef {
    pub project: String,
    pub module: String,
    pub theorem: String,
    pub mathlib_rev: String,
}

impl LeanRef {
    pub fn new(project: impl Into<String>, module: impl Into<String>, theorem: impl Into<String>, mathlib_rev: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("mathlib::spec::LeanRef::new", || stkcraft_trace::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { project: project.into(), module: module.into(), theorem: theorem.into(), mathlib_rev: mathlib_rev.into() })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"content_redacted":true}));
        __result
    }
}

/// One auditable formula entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaSpec {
    pub id: String,
    pub name: String,
    pub domain: Domain,
    pub status: Status,
    pub symbols: Vec<String>,
    pub latex: String,
    pub source: Source,
    pub assumptions: Vec<String>,
    pub inputs: Vec<Quantity>,
    pub outputs: Vec<Quantity>,
    pub implementation: Implementation,
    pub tests: Vec<TestVector>,
    pub used_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lean: Option<LeanRef>,
    pub proof_status: ProofStatus,
    pub schema_version: u32,
}

impl FormulaSpec {
    /// New planned entry with an empty source/tests/used_by: the registry will reject it until filled.
    pub fn new(id: impl Into<String>, name: impl Into<String>, domain: Domain) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::new",
            || stkcraft_trace::json!({"inputs_redacted":true,"domain":format!("{:?}",domain)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            id: id.into(),
            name: name.into(),
            domain,
            status: Status::Planned,
            symbols: Vec::new(),
            latex: String::new(),
            source: Source::new(SourceKind::Derived, String::new()),
            assumptions: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            implementation: Implementation::new(String::new(), String::new()),
            tests: Vec::new(),
            used_by: Vec::new(),
            lean: None,
            proof_status: ProofStatus::Unproved,
            schema_version: SCHEMA_VERSION,
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_status(mut self, status: Status) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_status",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version,"new_status":format!("{:?}",status)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.status = status;
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_symbols<I, S>(mut self, symbols: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_symbols",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.symbols = symbols.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_latex(mut self, latex: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_latex",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.latex = latex.into();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_source(mut self, source: Source) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_source",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.source = source;
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_assumptions<I, S>(mut self, assumptions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_assumptions",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.assumptions = assumptions.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_inputs<I>(mut self, inputs: I) -> Self
    where
        I: IntoIterator<Item = Quantity>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_inputs",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.inputs = inputs.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_outputs<I>(mut self, outputs: I) -> Self
    where
        I: IntoIterator<Item = Quantity>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_outputs",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.outputs = outputs.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_implementation(mut self, implementation: Implementation) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_implementation",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.implementation = implementation;
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_tests<I>(mut self, tests: I) -> Self
    where
        I: IntoIterator<Item = TestVector>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_tests",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.tests = tests.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_used_by<I, S>(mut self, used_by: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_used_by",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.used_by = used_by.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_lean(mut self, lean: LeanRef) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_lean",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.lean = Some(lean);
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }

    pub fn with_proof_status(mut self, proof_status: ProofStatus) -> Self {
        let __trace = stkcraft_trace::begin(
            "mathlib::spec::FormulaSpec::with_proof_status",
            || stkcraft_trace::json!({"domain":format!("{:?}",self.domain),"status":format!("{:?}",self.status),"symbols":self.symbols.len(),"inputs":self.inputs.len(),"outputs":self.outputs.len(),"tests":self.tests.len(),"used_by":self.used_by.len(),"lean_present":self.lean.is_some(),"proof_status":format!("{:?}",self.proof_status),"schema_version":self.schema_version,"new_proof_status":format!("{:?}",proof_status)}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.proof_status = proof_status;
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || stkcraft_trace::json!({"domain":format!("{:?}",__result.domain),"status":format!("{:?}",__result.status),"symbols":__result.symbols.len(),"inputs":__result.inputs.len(),"outputs":__result.outputs.len(),"tests":__result.tests.len(),"used_by":__result.used_by.len(),"lean_present":__result.lean.is_some(),"proof_status":format!("{:?}",__result.proof_status),"schema_version":__result.schema_version}),
        );
        __result
    }
}
