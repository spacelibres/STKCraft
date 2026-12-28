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
        Self { key: key.into(), value_type: value_type.into(), unit: None, required: false, description: description.into() }
    }

    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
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
        Self { kind: kind.into(), fields: fields.into_iter().map(Into::into).collect(), description: description.into() }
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
        Self { id: id.into(), role: role.into() }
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
        Self { title: title.into(), path: path.into(), anchor: None }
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
        Self {
            object_type: object_type.into(),
            display_name: display_name.into(),
            status,
            parent_types: Vec::new(),
            properties: Vec::new(),
            constraints: Vec::new(),
            formulas: Vec::new(),
            docs: Vec::new(),
        }
    }

    pub fn with_parents<I, S>(mut self, parents: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.parent_types = parents.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_properties<I>(mut self, properties: I) -> Self
    where
        I: IntoIterator<Item = Property>,
    {
        self.properties = properties.into_iter().collect();
        self
    }

    pub fn with_constraints<I>(mut self, constraints: I) -> Self
    where
        I: IntoIterator<Item = Constraint>,
    {
        self.constraints = constraints.into_iter().collect();
        self
    }

    pub fn with_formulas<I>(mut self, formulas: I) -> Self
    where
        I: IntoIterator<Item = FormulaRef>,
    {
        self.formulas = formulas.into_iter().collect();
        self
    }

    pub fn with_docs<I>(mut self, docs: I) -> Self
    where
        I: IntoIterator<Item = DocRef>,
    {
        self.docs = docs.into_iter().collect();
        self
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
    /// The command's declared effect (`read_only`, `mutating`, `destructive` or `external`);
    /// `read_only` above is true exactly when this is `read_only`. Empty in packs written before it.
    #[serde(default)]
    pub effect: String,
    pub applies_to: Vec<String>,
    pub required_params: Vec<String>,
    /// JSON Schema of the command's declared parameters; absent while it is not described.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param_schema: Option<serde_json::Value>,
}

impl CommandInfo {
    /// A read-only catalog entry. DEBUG contract `knowledge::CommandInfo::new`: the namespace in;
    /// the effect out. Ids and labels are public command metadata but are not recorded.
    pub fn new(id: impl Into<String>, label: impl Into<String>, namespace: impl Into<String>) -> Self {
        let info = Self {
            id: id.into(),
            label: label.into(),
            namespace: namespace.into(),
            read_only: true,
            effect: "read_only".to_string(),
            applies_to: Vec::new(),
            required_params: Vec::new(),
            param_schema: None,
        };
        stkcraft_trace::function_result(
            "knowledge::CommandInfo::new",
            || stkcraft_trace::json!({"input": {"namespace": info.namespace}, "output": {"effect": info.effect, "read_only": info.read_only}}),
        );
        info
    }

    /// Mark the entry as changing state. DEBUG contract `knowledge::CommandInfo::mutating`: the
    /// previous effect in; the new effect and read-only flag out.
    pub fn mutating(mut self) -> Self {
        let previous = std::mem::replace(&mut self.effect, "mutating".to_string());
        self.read_only = false;
        stkcraft_trace::function_result(
            "knowledge::CommandInfo::mutating",
            || stkcraft_trace::json!({"input": {"previous_effect": previous}, "output": {"effect": self.effect, "read_only": self.read_only}}),
        );
        self
    }

    /// Set the declared effect by name; only `read_only` keeps the command read-only. DEBUG
    /// contract `knowledge::CommandInfo::with_effect`: the effect name in; the read-only flag out.
    pub fn with_effect(mut self, effect: &str) -> Self {
        self.read_only = effect == "read_only";
        self.effect = effect.to_string();
        stkcraft_trace::function_result(
            "knowledge::CommandInfo::with_effect",
            || stkcraft_trace::json!({"input": {"effect": self.effect}, "output": {"read_only": self.read_only}}),
        );
        self
    }

    pub fn with_applies_to<I, S>(mut self, objects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.applies_to = objects.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_required_params<I, S>(mut self, params: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.required_params = params.into_iter().map(Into::into).collect();
        self
    }

    /// Attach the declared parameter schema; the required parameters become the schema's
    /// `required` keys. DEBUG contract `knowledge::CommandInfo::with_param_schema`: the schema's
    /// property count in; the required-key count out, or `not_an_object` when the schema is not an
    /// object schema (then nothing is attached).
    pub fn with_param_schema(mut self, schema: serde_json::Value) -> Self {
        let properties = schema.get("properties").and_then(serde_json::Value::as_object).map_or(0, serde_json::Map::len);
        let attached = schema.is_object();
        if attached {
            self.required_params = schema
                .get("required")
                .and_then(serde_json::Value::as_array)
                .map(|keys| keys.iter().filter_map(serde_json::Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            self.param_schema = Some(schema);
        }
        stkcraft_trace::function_result("knowledge::CommandInfo::with_param_schema", || {
            if attached {
                stkcraft_trace::json!({"input": {"properties": properties}, "output": {"required": self.required_params.len()}})
            } else {
                stkcraft_trace::json!({"input": {"properties": properties}, "error_class": "not_an_object"})
            }
        });
        self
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
    /// Optional for older packs. Absence conveys no verification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<serde_json::Value>,
}

impl FormulaInfo {
    pub fn public(id: impl Into<String>, name: impl Into<String>, domain: impl Into<String>, source: impl Into<String>) -> Self {
        let info =
            Self { id: id.into(), name: name.into(), domain: domain.into(), status: FormulaStatus::Public, source: source.into(), evidence: None };
        stkcraft_trace::function_result(
            "knowledge::FormulaInfo::public",
            || serde_json::json!({"input":{"id_bytes":info.id.len(),"source_bytes":info.source.len()},"output":{"evidence":false}}),
        );
        info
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
        Self { title: title.into(), path: path.into(), summary: summary.into() }
    }
}

/// Command reference inside a skill (projection, not a second definition).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCommand {
    pub id: String,
    pub label: String,
    pub read_only: bool,
    /// The catalog command's declared effect; empty in skills written before it existed.
    #[serde(default)]
    pub effect: String,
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
