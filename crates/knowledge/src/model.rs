//! Data model of the knowledge pack and of the one-skill-per-object projection.
//!
//! Field names follow `docs/knowledge-and-skills.md`; JSON uses camelCase for struct fields and
//! lowercase for the enums. The pack is immutable after generation.

use serde::{Deserialize, Serialize};

/// Structure version of the pack itself. Breaking changes bump it (independently of skills).
pub const SCHEMA_VERSION: u32 = 1;

/// Lifecycle of an object skill. Only `available` may carry mutating commands or examples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectStatus {
    Available,
    Partial,
    #[default]
    Planned,
    Placeholder,
}

/// Visibility of a formula in the pack: public entries are usable, planned ones are id-only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormulaStatus {
    Public,
    #[default]
    Planned,
    Deprecated,
}

/// One property projected from the upstream object schema.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Property {
    pub key: String,
    pub value_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub required: bool,
    pub description: String,
}

impl Property {
    pub fn new(key: impl Into<String>, value_type: impl Into<String>, description: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::Property::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { key: key.into(), value_type: value_type.into(), unit: None, required: false, description: description.into() })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"required":__result.required,"unit_present":__result.unit.is_some()}));
        __result
    }

    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::Property::with_unit",
            || serde_json::json!({"required":self.required,"unit_present":self.unit.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.unit = Some(unit.into());
            self
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"required":__result.required,"unit_present":__result.unit.is_some()}));
        __result
    }

    pub fn required(mut self) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::Property::required",
            || serde_json::json!({"required":self.required,"unit_present":self.unit.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.required = true;
            self
        })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"required":__result.required,"unit_present":__result.unit.is_some()}));
        __result
    }
}

/// One constraint projected from the upstream object schema (range, oneOf, dependency, path rule).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Constraint {
    pub kind: String,
    pub fields: Vec<String>,
    pub description: String,
}

impl Constraint {
    pub fn new<I, S>(kind: impl Into<String>, fields: I, description: impl Into<String>) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin("knowledge::model::Constraint::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { kind: kind.into(), fields: fields.into_iter().map(Into::into).collect(), description: description.into() })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"field_count":__result.fields.len()}));
        __result
    }
}

/// Reference to a mathlib formula and the role it plays for this object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaRef {
    pub id: String,
    pub role: String,
}

impl FormulaRef {
    pub fn new(id: impl Into<String>, role: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::FormulaRef::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { id: id.into(), role: role.into() })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"content_redacted":true}));
        __result
    }
}

/// Reference to a repository document; text is never copied into the pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRef {
    pub title: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
}

impl DocRef {
    pub fn new(title: impl Into<String>, path: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::DocRef::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { title: title.into(), path: path.into(), anchor: None })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"anchor_present":__result.anchor.is_some(),"path_redacted":true}));
        __result
    }
}

/// Hand-maintained shape of one object type: the source of truth for its skill projection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectDefinition {
    pub object_type: String,
    pub display_name: String,
    pub status: ObjectStatus,
    pub parent_types: Vec<String>,
    pub properties: Vec<Property>,
    pub constraints: Vec<Constraint>,
    pub formulas: Vec<FormulaRef>,
    pub docs: Vec<DocRef>,
}

impl ObjectDefinition {
    pub fn new(object_type: impl Into<String>, display_name: impl Into<String>, status: ObjectStatus) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::new",
            || serde_json::json!({"status":format!("{:?}",status),"text_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            object_type: object_type.into(),
            display_name: display_name.into(),
            status,
            parent_types: Vec::new(),
            properties: Vec::new(),
            constraints: Vec::new(),
            formulas: Vec::new(),
            docs: Vec::new(),
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }

    pub fn with_parents<I, S>(mut self, parents: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::with_parents",
            || serde_json::json!({"status":format!("{:?}",self.status),"parents":self.parent_types.len(),"properties":self.properties.len(),"constraints":self.constraints.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.parent_types = parents.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }

    pub fn with_properties<I>(mut self, properties: I) -> Self
    where
        I: IntoIterator<Item = Property>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::with_properties",
            || serde_json::json!({"status":format!("{:?}",self.status),"parents":self.parent_types.len(),"properties":self.properties.len(),"constraints":self.constraints.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.properties = properties.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }

    pub fn with_constraints<I>(mut self, constraints: I) -> Self
    where
        I: IntoIterator<Item = Constraint>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::with_constraints",
            || serde_json::json!({"status":format!("{:?}",self.status),"parents":self.parent_types.len(),"properties":self.properties.len(),"constraints":self.constraints.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.constraints = constraints.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }

    pub fn with_formulas<I>(mut self, formulas: I) -> Self
    where
        I: IntoIterator<Item = FormulaRef>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::with_formulas",
            || serde_json::json!({"status":format!("{:?}",self.status),"parents":self.parent_types.len(),"properties":self.properties.len(),"constraints":self.constraints.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.formulas = formulas.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }

    pub fn with_docs<I>(mut self, docs: I) -> Self
    where
        I: IntoIterator<Item = DocRef>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::ObjectDefinition::with_docs",
            || serde_json::json!({"status":format!("{:?}",self.status),"parents":self.parent_types.len(),"properties":self.properties.len(),"constraints":self.constraints.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.docs = docs.into_iter().collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"status":format!("{:?}",__result.status),"parents":__result.parent_types.len(),"properties":__result.properties.len(),"constraints":__result.constraints.len(),"formulas":__result.formulas.len(),"docs":__result.docs.len()}),
        );
        __result
    }
}

/// One command from the upstream CommandSpec registry, projected without implementation details.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    pub id: String,
    pub label: String,
    pub namespace: String,
    pub read_only: bool,
    pub applies_to: Vec<String>,
    pub required_params: Vec<String>,
}

impl CommandInfo {
    pub fn new(id: impl Into<String>, label: impl Into<String>, namespace: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::CommandInfo::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            id: id.into(),
            label: label.into(),
            namespace: namespace.into(),
            read_only: true,
            applies_to: Vec::new(),
            required_params: Vec::new(),
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"read_only":__result.read_only,"applies_to":__result.applies_to.len(),"required_params":__result.required_params.len()}),
        );
        __result
    }

    pub fn mutating(mut self) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::CommandInfo::mutating",
            || serde_json::json!({"read_only":self.read_only,"applies_to":self.applies_to.len(),"required_params":self.required_params.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.read_only = false;
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"read_only":__result.read_only,"applies_to":__result.applies_to.len(),"required_params":__result.required_params.len()}),
        );
        __result
    }

    pub fn with_applies_to<I, S>(mut self, objects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::CommandInfo::with_applies_to",
            || serde_json::json!({"read_only":self.read_only,"applies_to":self.applies_to.len(),"required_params":self.required_params.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.applies_to = objects.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"read_only":__result.read_only,"applies_to":__result.applies_to.len(),"required_params":__result.required_params.len()}),
        );
        __result
    }

    pub fn with_required_params<I, S>(mut self, params: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let __trace = stkcraft_trace::begin(
            "knowledge::model::CommandInfo::with_required_params",
            || serde_json::json!({"read_only":self.read_only,"applies_to":self.applies_to.len(),"required_params":self.required_params.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.required_params = params.into_iter().map(Into::into).collect();
            self
        })();
        stkcraft_trace::finish(
            __trace,
            || serde_json::json!({"read_only":__result.read_only,"applies_to":__result.applies_to.len(),"required_params":__result.required_params.len()}),
        );
        __result
    }
}

/// Public subset of a mathlib formula: no implementation, no test vectors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaInfo {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub status: FormulaStatus,
    pub source: String,
}

impl FormulaInfo {
    pub fn public(id: impl Into<String>, name: impl Into<String>, domain: impl Into<String>, source: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::FormulaInfo::public", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { id: id.into(), name: name.into(), domain: domain.into(), status: FormulaStatus::Public, source: source.into() })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"status":format!("{:?}",__result.status)}));
        __result
    }
}

/// One entry of the documentation index (title/summary only, no document text).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocEntry {
    pub title: String,
    pub path: String,
    pub summary: String,
}

impl DocEntry {
    pub fn new(title: impl Into<String>, path: impl Into<String>, summary: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::model::DocEntry::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { title: title.into(), path: path.into(), summary: summary.into() })();
        stkcraft_trace::finish(__trace, || serde_json::json!({"content_redacted":true}));
        __result
    }
}

/// Command reference inside a skill (projection, not a second definition).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCommand {
    pub id: String,
    pub label: String,
    pub read_only: bool,
    pub required_params: Vec<String>,
}

/// One object's generated skill; the read-only card AI and humans consume.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub schema_version: u32,
    pub id: String,
    pub object_type: String,
    pub display_name: String,
    pub status: ObjectStatus,
    pub parent_types: Vec<String>,
    pub properties: Vec<Property>,
    pub commands: Vec<SkillCommand>,
    pub constraints: Vec<Constraint>,
    pub formulas: Vec<FormulaRef>,
    pub docs: Vec<DocRef>,
    /// SHA-256 prefix of the canonical skill JSON (filled by file generation; omitted otherwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
}

/// Summary row of the object catalog (the full shape lives in the skill).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectEntry {
    pub object_type: String,
    pub display_name: String,
    pub status: ObjectStatus,
    pub parent_types: Vec<String>,
}

/// The versioned, read-only pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgePack {
    pub schema_version: u32,
    /// Monotonic `knowledgeVersion`: any upstream change bumps it by one.
    #[serde(rename = "knowledgeVersion")]
    pub version: u32,
    pub commands: Vec<CommandInfo>,
    pub objects: Vec<ObjectEntry>,
    pub skills: Vec<Skill>,
    pub formulas: Vec<FormulaInfo>,
    pub docs: Vec<DocEntry>,
}
