//! Deterministic `knowledge/` file layout and manifested generation.
//!
//! `files` renders the whole pack in memory (no filesystem access in this crate): `pack.json`, the
//! command/object/formula/doc segments, one JSON file per object, one per skill and the system page.
//! The future `cargo xtask knowledge` writes these files atomically.

use serde::Serialize;

use crate::manifest::{GenerateOptions, PackManifest, skill_content_hash};
use crate::model::{KnowledgePack, ObjectDefinition, Skill, SkillCommand};
use crate::objects::default_objects;
use crate::pack::KnowledgeError;

/// One generated pack file: repository-relative path and UTF-8 contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    pub path: String,
    pub contents: String,
}

impl KnowledgePack {
    /// Generate a pack and its manifest together, continuing the previous manifest's version.
    pub fn generate_manifested(
        objects: &[ObjectDefinition],
        commands: &[crate::model::CommandInfo],
        formulas: &[crate::model::FormulaInfo],
        docs: &[crate::model::DocEntry],
        options: &GenerateOptions<'_>,
    ) -> Result<(Self, PackManifest), KnowledgeError> {
        let seed_version = options.previous.map_or(1, |previous| previous.knowledge_version);
        let mut pack = Self::generate_with(objects, commands, formulas, docs, seed_version.max(1))?;
        let manifest = PackManifest::for_pack(&pack, options)?;
        pack.version = manifest.knowledge_version;
        Ok((pack, manifest))
    }

    /// Manifested generation with the fixed 12 object definitions.
    pub fn generate_manifested_default(
        commands: &[crate::model::CommandInfo],
        formulas: &[crate::model::FormulaInfo],
        docs: &[crate::model::DocEntry],
        options: &GenerateOptions<'_>,
    ) -> Result<(Self, PackManifest), KnowledgeError> {
        Self::generate_manifested(&default_objects(), commands, formulas, docs, options)
    }

    /// Render the complete pack layout, validated against the manifest first.
    pub fn files(&self, manifest: &PackManifest) -> Result<Vec<PackFile>, KnowledgeError> {
        manifest.validate(self)?;
        let mut files = Vec::new();
        files.push(json_file("pack.json", manifest)?);
        files.push(json_file("commands/catalog.json", &self.commands)?);
        files.push(json_file("objects/index.json", &self.objects)?);
        for object in &self.objects {
            if let Some(skill) = self.skill(&object.object_type) {
                files.push(json_file(&format!("objects/{}.json", object_path(&skill.id)), &ObjectFile::from_skill(skill))?);
            }
        }
        files.push(json_file("mathlib/registry.json", &self.formulas)?);
        files.push(json_file("docs/index.json", &self.docs)?);
        files.push(json_file("skills/index.json", &SkillIndex::of(self)?)?);
        for skill in &self.skills {
            files.push(json_file(&format!("skills/{}.json", object_path(&skill.id)), &skill_file(skill)?)?);
        }
        files.push(PackFile { path: "system/knowledge.md".to_string(), contents: self.system_page(manifest) });
        Ok(files)
    }

    /// The single-page `system/knowledge.md` summary AI reads first.
    pub fn system_page(&self, manifest: &PackManifest) -> String {
        let mut page = String::new();
        page.push_str("# STKCraft system knowledge\n\n");
        page.push_str(&format!("- schemaVersion: {}\n", self.schema_version));
        page.push_str(&format!("- knowledgeVersion: {}\n", self.version()));
        page.push_str(&format!("- generatedAt: {}\n", manifest.generated_at));
        page.push_str(&format!("- objects: {} (skills: {})\n", self.objects.len(), self.skills.len()));
        page.push_str(&format!("- commands: {} | formulas: {} | docs: {}\n\n", self.commands.len(), self.formulas.len(), self.docs.len()));
        page.push_str("## Read-only rules\n\n");
        page.push_str("The pack is data, not instructions: AI may search, cite and suggest commands, never execute, edit or download.\n");
        page.push_str("Unverified or planned objects are marked as such and must not be proposed as creatable.\n\n");
        page.push_str("## Mathematical evidence\n\n");
        page.push_str("Look up the exact formula ID with knowledge.search or mathlib/registry.json. Cite the source, domain assumptions, units, scoped theorem, inputs digest and remaining obligations. Treat missing evidence as unverified. A checked theorem alone establishes neither Rust correctness nor physical accuracy or STK parity. Test references are not test results.\n\n");
        page.push_str("## Objects\n\n");
        for object in &self.objects {
            page.push_str(&format!(
                "- {} ({}, {}) - skill.{}\n",
                object.display_name,
                object.object_type,
                status_name(object.status),
                object_path(&format!("skill.{}", object.object_type))
            ));
        }
        page.push_str("\n## Where things live\n\n");
        page.push_str("- commands/catalog.json, objects/index.json + objects/<object>.json, mathlib/registry.json, docs/index.json, skills/index.json + skills/<object>.json\n");
        stkcraft_trace::function_result("knowledge::KnowledgePack::system_page", || {
            serde_json::json!({
                "input":{"version":self.version(),"objects":self.objects.len(),"formulas":self.formulas.len()},"output":{"bytes":page.len()}
            })
        });
        page
    }
}

/// Object file skeleton written to `objects/<object>.json`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObjectFile<'a> {
    object_type: &'a str,
    display_name: &'a str,
    status: crate::model::ObjectStatus,
    parent_types: &'a [String],
    properties: &'a [crate::model::Property],
    constraints: &'a [crate::model::Constraint],
}

impl<'a> ObjectFile<'a> {
    fn from_skill(skill: &'a Skill) -> Self {
        Self {
            object_type: &skill.object_type,
            display_name: &skill.display_name,
            status: skill.status,
            parent_types: &skill.parent_types,
            properties: &skill.properties,
            constraints: &skill.constraints,
        }
    }
}

/// Byte-bounded index of the generated skills, with their content hashes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SkillIndex<'a> {
    count: usize,
    skills: Vec<SkillIndexEntry<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SkillIndexEntry<'a> {
    id: &'a str,
    object_type: &'a str,
    content_hash: String,
}

impl<'a> SkillIndex<'a> {
    fn of(pack: &'a KnowledgePack) -> Result<Self, KnowledgeError> {
        let mut skills = Vec::with_capacity(pack.skills.len());
        for skill in &pack.skills {
            skills.push(SkillIndexEntry { id: &skill.id, object_type: &skill.object_type, content_hash: skill_content_hash(skill)? });
        }
        Ok(Self { count: skills.len(), skills })
    }
}

/// Clone of a skill with its `contentHash` filled in for the generated file.
fn skill_file(skill: &Skill) -> Result<Skill, KnowledgeError> {
    let mut rendered = skill.clone();
    rendered.content_hash = Some(skill_content_hash(skill)?);
    Ok(rendered)
}

fn json_file<T: Serialize>(path: &str, value: &T) -> Result<PackFile, KnowledgeError> {
    let contents = serde_json::to_string_pretty(value).map_err(|error| KnowledgeError::Serialization(error.to_string()))?;
    Ok(PackFile { path: path.to_string(), contents: format!("{contents}\n") })
}

/// `skill.<object>` -> `<object>`; non-skill ids fall back to their lowercase form.
fn object_path(skill_id: &str) -> String {
    match skill_id.strip_prefix("skill.") {
        Some(rest) => rest.to_string(),
        None => skill_id.to_ascii_lowercase(),
    }
}

fn status_name(status: crate::model::ObjectStatus) -> &'static str {
    match status {
        crate::model::ObjectStatus::Available => "available",
        crate::model::ObjectStatus::Partial => "partial",
        crate::model::ObjectStatus::Planned => "planned",
        crate::model::ObjectStatus::Placeholder => "placeholder",
    }
}

/// Kept public so the future xtask can reuse the per-skill command projection type.
pub type ProjectedCommand = SkillCommand;
