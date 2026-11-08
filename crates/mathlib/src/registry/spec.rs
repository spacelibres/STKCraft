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
        match prefix {
            "num" => Some(Domain::Num),
            "time" => Some(Domain::Time),
            "frames" => Some(Domain::Frames),
            "orbit" | "astro" => Some(Domain::Orbit),
            "access" => Some(Domain::Access),
            "sensor" => Some(Domain::Sensor),
            "coverage" => Some(Domain::Coverage),
            "stats" => Some(Domain::Stats),
            _ => None,
        }
    }
}

impl std::fmt::Display for Domain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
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
        Self { kind, citation: citation.into(), doi: None, url: None }
    }

    pub fn with_doi(mut self, doi: impl Into<String>) -> Self {
        self.doi = Some(doi.into());
        self
    }

    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// A source counts as present only when the citation has non-whitespace text.
    pub fn is_present(&self) -> bool {
        !self.citation.trim().is_empty()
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
        Self { name: name.into(), unit: unit.into(), description: description.into() }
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
        Self { crate_name: "stkcraft-mathlib".to_string(), module: module.into(), item: item.into() }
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
        Self { id: id.into(), kind, tolerance: None }
    }

    pub fn with_tolerance(mut self, tolerance: impl Into<String>) -> Self {
        self.tolerance = Some(tolerance.into());
        self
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
        Self { project: project.into(), module: module.into(), theorem: theorem.into(), mathlib_rev: mathlib_rev.into() }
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
        Self {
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
        }
    }

    pub fn with_status(mut self, status: Status) -> Self {
        self.status = status;
        self
    }

    pub fn with_symbols<I, S>(mut self, symbols: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.symbols = symbols.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_latex(mut self, latex: impl Into<String>) -> Self {
        self.latex = latex.into();
        self
    }

    pub fn with_source(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    pub fn with_assumptions<I, S>(mut self, assumptions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.assumptions = assumptions.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_inputs<I>(mut self, inputs: I) -> Self
    where
        I: IntoIterator<Item = Quantity>,
    {
        self.inputs = inputs.into_iter().collect();
        self
    }

    pub fn with_outputs<I>(mut self, outputs: I) -> Self
    where
        I: IntoIterator<Item = Quantity>,
    {
        self.outputs = outputs.into_iter().collect();
        self
    }

    pub fn with_implementation(mut self, implementation: Implementation) -> Self {
        self.implementation = implementation;
        self
    }

    pub fn with_tests<I>(mut self, tests: I) -> Self
    where
        I: IntoIterator<Item = TestVector>,
    {
        self.tests = tests.into_iter().collect();
        self
    }

    pub fn with_used_by<I, S>(mut self, used_by: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.used_by = used_by.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_lean(mut self, lean: LeanRef) -> Self {
        self.lean = Some(lean);
        self
    }

    pub fn with_proof_status(mut self, proof_status: ProofStatus) -> Self {
        self.proof_status = proof_status;
        self
    }
}
