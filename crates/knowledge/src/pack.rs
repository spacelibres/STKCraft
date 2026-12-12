//! Generation, validation and lookups for the read-only knowledge pack.

use std::collections::BTreeSet;

use crate::model::{
    CommandInfo, DocEntry, DocRef, FormulaInfo, FormulaRef, KnowledgePack, ObjectDefinition, ObjectEntry, ObjectStatus, Property, SCHEMA_VERSION,
    Skill, SkillCommand,
};
use crate::objects::default_objects;

/// Maximum number of object definitions accepted by one pack.
pub const MAX_OBJECTS: usize = 64;
/// Maximum number of commands accepted by one pack.
pub const MAX_COMMANDS: usize = 2_000;
/// The 12 object types that V0.1.0 must cover.
pub const REQUIRED_OBJECTS: [&str; 12] =
    ["Scenario", "Satellite", "Facility", "Target", "AreaTarget", "Sensor", "Constellation", "Chain", "Access", "Coverage", "Planet", "Star"];

/// Why a pack could not be generated or did not validate.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum KnowledgeError {
    #[error("knowledge version must be at least 1")]
    InvalidVersion,
    #[error("unsupported pack schema version {found} (expected {SCHEMA_VERSION})")]
    UnsupportedSchemaVersion { found: u32 },
    #[error("pack has no skills")]
    EmptyPack,
    #[error("object catalog is limited to {MAX_OBJECTS} entries, got {0}")]
    TooManyObjects(usize),
    #[error("command catalog is limited to {MAX_COMMANDS} entries, got {0}")]
    TooManyCommands(usize),
    #[error("duplicate command id {0:?}")]
    DuplicateCommand(String),
    #[error("duplicate formula id {0:?}")]
    DuplicateFormula(String),
    #[error("duplicate document path {0:?}")]
    DuplicateDoc(String),
    #[error("duplicate object type {0:?}")]
    DuplicateObject(String),
    #[error("missing required object type {0:?}")]
    MissingRequiredObject(String),
    #[error("object {0:?} has no properties")]
    EmptyProperties(String),
    #[error("object {object:?} references unknown parent type {parent:?}")]
    UnknownParent { object: String, parent: String },
    #[error("skill {skill:?} references unknown formula {formula:?}")]
    UnknownFormula { skill: String, formula: String },
    #[error("skill {skill:?} references document {path:?} that is not in the pack")]
    UnknownDoc { skill: String, path: String },
    #[error("skill {skill:?} lists command {command:?} that is not in the catalog")]
    UnknownCommand { skill: String, command: String },
    #[error("command {command:?} is not applicable to object {object:?}")]
    CommandNotApplicable { command: String, object: String },
    #[error("{status:?} object {object:?} must not expose mutating command {command:?}")]
    MutatingCommandOnIncomplete { object: String, status: ObjectStatus, command: String },
    #[error("object type {0:?} has no skill")]
    MissingSkill(String),
    #[error("skill {skill:?} does not match object type {object:?}")]
    SkillObjectMismatch { skill: String, object: String },
    #[error("generatedAt must not be empty")]
    MissingGeneratedAt,
    #[error("appVersion must not be empty")]
    EmptyAppVersion,
    #[error("apiVersion must be at least 1")]
    InvalidApiVersion,
    #[error("generator name and version must not be empty")]
    EmptyGenerator,
    #[error("compatible range is invalid (min app version empty or maxApiVersion below apiVersion)")]
    InvalidCompatibility,
    #[error("a source hash is not a 64-character lowercase SHA-256")]
    InvalidSourceHash,
    #[error("manifest source hash does not match segment {segment:?}")]
    ManifestSourceMismatch { segment: String },
    #[error("manifest counts for {segment:?} are {found}, expected {expected}")]
    ManifestCountsMismatch { segment: String, expected: usize, found: usize },
    #[error("knowledgeVersion overflow")]
    VersionOverflow,
    #[error("serialization failed: {0}")]
    Serialization(String),
}

/// Counters and version of a generated pack (what `packInfo` returns).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackInfo {
    pub schema_version: u32,
    pub version: u32,
    pub commands: usize,
    pub objects: usize,
    pub skills: usize,
    pub formulas: usize,
    pub docs: usize,
}

impl KnowledgePack {
    /// Generate the pack from the fixed 12 object definitions.
    pub fn generate(commands: &[CommandInfo], formulas: &[FormulaInfo], docs: &[DocEntry], version: u32) -> Result<Self, KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::pack::generate",
            || serde_json::json!({"commands":commands.len(),"formulas":formulas.len(),"docs":docs.len(),"version":version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::generate_with(&default_objects(), commands, formulas, docs, version))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","version":v.version,"commands":v.commands.len(),"objects":v.objects.len(),"skills":v.skills.len(),"formulas":v.formulas.len(),"docs":v.docs.len()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Generate the pack from explicit object definitions (used by tests and by the future xtask).
    pub fn generate_with(
        objects: &[ObjectDefinition],
        commands: &[CommandInfo],
        formulas: &[FormulaInfo],
        docs: &[DocEntry],
        version: u32,
    ) -> Result<Self, KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::pack::generate_with",
            || serde_json::json!({"objects":objects.len(),"commands":commands.len(),"formulas":formulas.len(),"docs":docs.len(),"version":version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if version == 0 {
                return Err(KnowledgeError::InvalidVersion);
            }
            if objects.is_empty() {
                return Err(KnowledgeError::EmptyPack);
            }
            if objects.len() > MAX_OBJECTS {
                return Err(KnowledgeError::TooManyObjects(objects.len()));
            }
            if commands.len() > MAX_COMMANDS {
                return Err(KnowledgeError::TooManyCommands(commands.len()));
            }
            let mut object_types = BTreeSet::new();
            for object in objects {
                if !object_types.insert(object.object_type.as_str()) {
                    return Err(KnowledgeError::DuplicateObject(object.object_type.clone()));
                }
            }
            for required in REQUIRED_OBJECTS {
                if !object_types.contains(required) {
                    return Err(KnowledgeError::MissingRequiredObject(required.to_string()));
                }
            }
            let mut command_ids = BTreeSet::new();
            for command in commands {
                if !command_ids.insert(command.id.as_str()) {
                    return Err(KnowledgeError::DuplicateCommand(command.id.clone()));
                }
            }
            let mut formula_ids = BTreeSet::new();
            for formula in formulas {
                if !formula_ids.insert(formula.id.as_str()) {
                    return Err(KnowledgeError::DuplicateFormula(formula.id.clone()));
                }
            }
            let mut doc_paths = BTreeSet::new();
            for doc in docs {
                if !doc_paths.insert(doc.path.as_str()) {
                    return Err(KnowledgeError::DuplicateDoc(doc.path.clone()));
                }
            }

            let mut skills = Vec::with_capacity(objects.len());
            let mut object_entries = Vec::with_capacity(objects.len());
            for object in objects {
                if object.properties.is_empty() {
                    return Err(KnowledgeError::EmptyProperties(object.object_type.clone()));
                }
                for parent in &object.parent_types {
                    if !object_types.contains(parent.as_str()) {
                        return Err(KnowledgeError::UnknownParent { object: object.object_type.clone(), parent: parent.clone() });
                    }
                }
                let skill_id = skill_id_for(&object.object_type);
                let mut skill_commands = Vec::new();
                for command in commands {
                    if !command.applies_to.iter().any(|applies| applies == &object.object_type) {
                        continue;
                    }
                    if matches!(object.status, ObjectStatus::Planned | ObjectStatus::Placeholder) && !command.read_only {
                        return Err(KnowledgeError::MutatingCommandOnIncomplete {
                            object: object.object_type.clone(),
                            status: object.status,
                            command: command.id.clone(),
                        });
                    }
                    skill_commands.push(SkillCommand {
                        id: command.id.clone(),
                        label: command.label.clone(),
                        read_only: command.read_only,
                        required_params: command.required_params.clone(),
                    });
                }
                for formula in &object.formulas {
                    if !formula_ids.contains(formula.id.as_str()) {
                        return Err(KnowledgeError::UnknownFormula { skill: skill_id.clone(), formula: formula.id.clone() });
                    }
                }
                for doc in &object.docs {
                    if !doc_paths.contains(doc.path.as_str()) {
                        return Err(KnowledgeError::UnknownDoc { skill: skill_id.clone(), path: doc.path.clone() });
                    }
                }
                object_entries.push(ObjectEntry {
                    object_type: object.object_type.clone(),
                    display_name: object.display_name.clone(),
                    status: object.status,
                    parent_types: object.parent_types.clone(),
                });
                skills.push(Skill {
                    schema_version: SCHEMA_VERSION,
                    id: skill_id,
                    object_type: object.object_type.clone(),
                    display_name: object.display_name.clone(),
                    status: object.status,
                    parent_types: object.parent_types.clone(),
                    properties: object.properties.clone(),
                    commands: skill_commands,
                    constraints: object.constraints.clone(),
                    formulas: object.formulas.clone(),
                    docs: object.docs.clone(),
                    content_hash: None,
                });
            }
            let pack = Self {
                schema_version: SCHEMA_VERSION,
                version,
                commands: commands.to_vec(),
                objects: object_entries,
                skills,
                formulas: formulas.to_vec(),
                docs: docs.to_vec(),
            };
            pack.validate()?;
            Ok(pack)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","version":v.version,"commands":v.commands.len(),"objects":v.objects.len(),"skills":v.skills.len(),"formulas":v.formulas.len(),"docs":v.docs.len()})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Re-validate the pack: required objects, skill/command/formula/doc cross-references and limits.
    pub fn validate(&self) -> Result<(), KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::pack::validate",
            || serde_json::json!({"version":self.version,"schema_version":self.schema_version,"commands":self.commands.len(),"objects":self.objects.len(),"skills":self.skills.len(),"formulas":self.formulas.len(),"docs":self.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.schema_version != SCHEMA_VERSION {
                return Err(KnowledgeError::UnsupportedSchemaVersion { found: self.schema_version });
            }
            if self.version == 0 {
                return Err(KnowledgeError::InvalidVersion);
            }
            if self.skills.is_empty() {
                return Err(KnowledgeError::EmptyPack);
            }
            if self.skills.len() > MAX_OBJECTS || self.objects.len() > MAX_OBJECTS {
                return Err(KnowledgeError::TooManyObjects(self.objects.len().max(self.skills.len())));
            }
            if self.commands.len() > MAX_COMMANDS {
                return Err(KnowledgeError::TooManyCommands(self.commands.len()));
            }
            let object_types: BTreeSet<&str> = self.objects.iter().map(|object| object.object_type.as_str()).collect();
            if object_types.len() != self.objects.len() {
                return Err(KnowledgeError::DuplicateObject(String::new()));
            }
            for required in REQUIRED_OBJECTS {
                if !object_types.contains(required) {
                    return Err(KnowledgeError::MissingRequiredObject(required.to_string()));
                }
            }
            let command_ids: BTreeSet<&str> = self.commands.iter().map(|command| command.id.as_str()).collect();
            let formula_ids: BTreeSet<&str> = self.formulas.iter().map(|formula| formula.id.as_str()).collect();
            let doc_paths: BTreeSet<&str> = self.docs.iter().map(|doc| doc.path.as_str()).collect();
            let mut seen_skills = BTreeSet::new();
            for skill in &self.skills {
                if !seen_skills.insert(skill.id.as_str()) {
                    return Err(KnowledgeError::DuplicateObject(skill.object_type.clone()));
                }
                if !object_types.contains(skill.object_type.as_str()) {
                    return Err(KnowledgeError::SkillObjectMismatch { skill: skill.id.clone(), object: skill.object_type.clone() });
                }
                if skill.properties.is_empty() {
                    return Err(KnowledgeError::EmptyProperties(skill.object_type.clone()));
                }
                for parent in &skill.parent_types {
                    if !object_types.contains(parent.as_str()) {
                        return Err(KnowledgeError::UnknownParent { object: skill.object_type.clone(), parent: parent.clone() });
                    }
                }
                for command in &skill.commands {
                    let Some(catalog_command) = self.commands.iter().find(|candidate| candidate.id == command.id) else {
                        return Err(KnowledgeError::UnknownCommand { skill: skill.id.clone(), command: command.id.clone() });
                    };
                    if !command_ids.contains(catalog_command.id.as_str()) {
                        return Err(KnowledgeError::UnknownCommand { skill: skill.id.clone(), command: command.id.clone() });
                    }
                    if !catalog_command.applies_to.iter().any(|applies| applies == &skill.object_type) {
                        return Err(KnowledgeError::CommandNotApplicable { command: command.id.clone(), object: skill.object_type.clone() });
                    }
                    if matches!(skill.status, ObjectStatus::Planned | ObjectStatus::Placeholder) && !command.read_only {
                        return Err(KnowledgeError::MutatingCommandOnIncomplete {
                            object: skill.object_type.clone(),
                            status: skill.status,
                            command: command.id.clone(),
                        });
                    }
                }
                for formula in &skill.formulas {
                    if !formula_ids.contains(formula.id.as_str()) {
                        return Err(KnowledgeError::UnknownFormula { skill: skill.id.clone(), formula: formula.id.clone() });
                    }
                }
                for doc in &skill.docs {
                    if !doc_paths.contains(doc.path.as_str()) {
                        return Err(KnowledgeError::UnknownDoc { skill: skill.id.clone(), path: doc.path.clone() });
                    }
                }
            }
            for object in &self.objects {
                if !self.skills.iter().any(|skill| skill.object_type == object.object_type) {
                    return Err(KnowledgeError::MissingSkill(object.object_type.clone()));
                }
            }
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => serde_json::json!({"status":"ok"}),
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Pack version (the monotonic `knowledgeVersion`).
    pub fn version(&self) -> u32 {
        let __trace = stkcraft_trace::begin("knowledge::pack::version", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.version)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"version":value})
        });
        __result
    }

    /// Structure version of this pack.
    pub fn schema_version(&self) -> u32 {
        let __trace = stkcraft_trace::begin("knowledge::pack::schema_version", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.schema_version)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"schema_version":value})
        });
        __result
    }

    /// Skill of one object type, e.g. `skill("Satellite")`.
    pub fn skill(&self, object_type: &str) -> Option<&Skill> {
        let __trace = stkcraft_trace::begin("knowledge::pack::skill", || serde_json::json!({"object_type_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.skills.iter().find(|skill| skill.object_type == object_type))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Command projection by stable id.
    pub fn command(&self, id: &str) -> Option<&CommandInfo> {
        let __trace = stkcraft_trace::begin("knowledge::pack::command", || serde_json::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.commands.iter().find(|command| command.id == id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Formula projection by stable id.
    pub fn formula(&self, id: &str) -> Option<&FormulaInfo> {
        let __trace = stkcraft_trace::begin("knowledge::pack::formula", || serde_json::json!({"id_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.formulas.iter().find(|formula| formula.id == id))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Documentation index entry by path.
    pub fn doc(&self, path: &str) -> Option<&DocEntry> {
        let __trace = stkcraft_trace::begin("knowledge::pack::doc", || serde_json::json!({"path_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.docs.iter().find(|doc| doc.path == path))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"found":value.is_some(),"content_redacted":true})
        });
        __result
    }

    /// Counters and versions, as returned by `packInfo`.
    pub fn summary(&self) -> PackInfo {
        let __trace = stkcraft_trace::begin("knowledge::pack::summary", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| PackInfo {
            schema_version: self.schema_version,
            version: self.version,
            commands: self.commands.len(),
            objects: self.objects.len(),
            skills: self.skills.len(),
            formulas: self.formulas.len(),
            docs: self.docs.len(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"version":value.version,"schema_version":value.schema_version,"commands":value.commands,"objects":value.objects,"skills":value.skills,"formulas":value.formulas,"docs":value.docs})
        });
        __result
    }
}

/// `skill.<kebab-case object type>`, e.g. `skill.area-target`.
pub fn skill_id_for(object_type: &str) -> String {
    let __trace = stkcraft_trace::begin("knowledge::pack::skill_id_for", || serde_json::json!({"object_type_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut out = String::with_capacity(object_type.len() + 6);
        out.push_str("skill.");
        for (index, character) in object_type.chars().enumerate() {
            if character.is_ascii_uppercase() {
                if index > 0 {
                    out.push('-');
                }
                out.push(character.to_ascii_lowercase());
            } else {
                out.push(character);
            }
        }
        out
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"id_redacted":true})
    });
    __result
}

/// Convenience: are all 12 required object types covered by this pack?
pub fn covers_required_objects(pack: &KnowledgePack) -> bool {
    let __trace = stkcraft_trace::begin("knowledge::pack::covers_required_objects", || serde_json::json!({"objects":pack.objects.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| REQUIRED_OBJECTS.iter().all(|required| pack.skill(required).is_some()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"covered":value})
    });
    __result
}

// Re-exported helper types kept here so callers do not need the model path twice.
impl KnowledgePack {
    /// Properties of one object skill (empty when the object is unknown).
    pub fn properties_of(&self, object_type: &str) -> &[Property] {
        let __trace = stkcraft_trace::begin("knowledge::pack::properties_of", || serde_json::json!({"object_type_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self.skill(object_type) {
            Some(skill) => skill.properties.as_slice(),
            None => &[],
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value.len(),"content_redacted":true})
        });
        __result
    }

    /// Formulas referenced by one object skill (empty when the object is unknown).
    pub fn formulas_of(&self, object_type: &str) -> &[FormulaRef] {
        let __trace = stkcraft_trace::begin("knowledge::pack::formulas_of", || serde_json::json!({"object_type_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self.skill(object_type) {
            Some(skill) => skill.formulas.as_slice(),
            None => &[],
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value.len(),"content_redacted":true})
        });
        __result
    }

    /// Docs referenced by one object skill (empty when the object is unknown).
    pub fn docs_of(&self, object_type: &str) -> &[DocRef] {
        let __trace = stkcraft_trace::begin("knowledge::pack::docs_of", || serde_json::json!({"object_type_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self.skill(object_type) {
            Some(skill) => skill.docs.as_slice(),
            None => &[],
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value.len(),"content_redacted":true})
        });
        __result
    }
}
