//! Knowledge pack assembly, read-only queries and `knowledge/` file generation.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use stkcraft_knowledge::{
    CommandInfo, DocEntry, FormulaInfo, FormulaStatus, GenerateOptions, KnowledgePack, PackFile, PackManifest, default_objects, skill_id_for,
};
use stkcraft_mathlib::Status as MathFormulaStatus;
use stkcraft_mathlib::formulas;

use crate::{CommandSpec, Engine, EngineError, invalid_params, string_param};

const SEARCH_LIMIT_DEFAULT: usize = 20;
const SEARCH_LIMIT_MAX: usize = 50;
const DOC_LIMIT: usize = 2_000;
const DOC_DEPTH: usize = 5;
const GENERATED_AT_FALLBACK: &str = "2026-11-08T00:00:00Z";
const AVAILABLE_OBJECTS: [&str; 9] = ["Scenario", "Satellite", "Facility", "Target", "AreaTarget", "Sensor", "Access", "Planet", "Star"];

fn repo_root() -> Option<PathBuf> {
    let __trace = stkcraft_trace::begin("engine::knowledge::repo_root", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        manifest.parent().and_then(Path::parent).map(Path::to_path_buf)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

fn docs_dir() -> Option<PathBuf> {
    let __trace = stkcraft_trace::begin("engine::knowledge::docs_dir", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut candidates = Vec::new();
        if let Ok(current) = std::env::current_dir() {
            candidates.push(current.join("docs"));
        }
        if let Some(root) = repo_root() {
            candidates.push(root.join("docs"));
        }
        candidates.into_iter().find(|path| path.is_dir())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

fn knowledge_root() -> Option<PathBuf> {
    let __trace = stkcraft_trace::begin("engine::knowledge::knowledge_root", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let current = std::env::current_dir().ok()?;
        let direct = current.join("knowledge");
        if direct.is_dir() {
            return Some(direct);
        }
        repo_root().map(|root| root.join("knowledge"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

fn knowledge_version_from_disk() -> u32 {
    let __trace = stkcraft_trace::begin("engine::knowledge::knowledge_version_from_disk", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let Some(root) = knowledge_root() else {
            return 1;
        };
        let Ok(text) = std::fs::read_to_string(root.join("pack.json")) else {
            return 1;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return 1;
        };
        value
            .get("knowledgeVersion")
            .and_then(Value::as_u64)
            .and_then(|number| u32::try_from(number).ok())
            .filter(|version| *version > 0)
            .unwrap_or(1)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"version":value})
    });
    __result
}

fn command_namespace(id: &str) -> String {
    let __trace = stkcraft_trace::begin("engine::knowledge::command_namespace", || json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| id.split('.').next().unwrap_or("misc").to_string())();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        json!({"content_redacted":true})
    });
    __result
}

fn command_is_mutating(id: &str) -> bool {
    let __trace = stkcraft_trace::begin("engine::knowledge::command_is_mutating", || json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        matches!(
            id,
            "scenario.new"
                | "scenario.sample"
                | "scenario.load"
                | "scenario.import.sc"
                | "object.create.satellite"
                | "object.create.facility"
                | "object.create.target"
                | "object.create.sensor"
                | "object.rename"
                | "object.remove"
                | "object.delete"
                | "sensor.set"
                | "facility.set"
                | "target.set"
                | "propagator.set"
                | "body.set"
                | "frame.set"
                | "eop.set"
                | "units.set"
                | "time.format"
                | "time.set"
                | "access.settings"
                | "edit.undo"
                | "edit.redo"
                | "kernel.load"
                | "standards.mount"
        )
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"mutating":value})
    });
    __result
}

fn command_applies_to(id: &str) -> Vec<String> {
    let __trace = stkcraft_trace::begin("engine::knowledge::command_applies_to", || json!({"id_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let names: Vec<&str> = match id {
            "object.create.satellite" => vec!["Satellite"],
            "object.create.facility" => vec!["Facility"],
            "object.create.target" => vec!["Target"],
            "object.create.sensor" => vec!["Sensor"],
            "propagate.track" | "satellite.state" | "propagator.set" => vec!["Satellite"],
            "access.settings" | "access.compute" => vec!["Access"],
            "report.generate" | "report.chart" => vec!["Access", "Satellite", "Facility", "Target", "Sensor"],
            "object.rename" | "object.remove" | "object.delete" => AVAILABLE_OBJECTS.to_vec(),
            _ => vec!["Scenario"],
        };
        names.into_iter().map(str::to_string).collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"object_types":value})
    });
    __result
}

fn knowledge_commands(commands: &[CommandSpec]) -> Vec<CommandInfo> {
    let __trace = stkcraft_trace::begin("engine::knowledge::knowledge_commands", || json!({"commands":commands.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Vec<CommandInfo> = (|| {
        commands
            .iter()
            .map(|spec| {
                let mut info = CommandInfo::new(spec.id, spec.label, command_namespace(spec.id));
                if command_is_mutating(spec.id) {
                    info = info.mutating();
                }
                info.with_applies_to(command_applies_to(spec.id))
            })
            .collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"commands":value.len()})
    });
    __result
}

fn math_formula_status(status: MathFormulaStatus) -> FormulaStatus {
    let __trace = stkcraft_trace::begin("engine::knowledge::math_formula_status", || json!({"status":format!("{:?}",status)}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match status {
        MathFormulaStatus::Public => FormulaStatus::Public,
        MathFormulaStatus::Planned => FormulaStatus::Planned,
        MathFormulaStatus::Deprecated => FormulaStatus::Deprecated,
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"status":format!("{:?}",value)})
    });
    __result
}

fn knowledge_formulas() -> Result<Vec<FormulaInfo>, EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::knowledge_formulas", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Result<Vec<FormulaInfo>, EngineError> = (|| {
        let registry = formulas::registry().map_err(|error| invalid_params(format!("mathlib registry: {error}")))?;
        Ok(registry
            .iter()
            .map(|spec| FormulaInfo {
                id: spec.id.clone(),
                name: spec.name.clone(),
                domain: spec.domain.as_str().to_string(),
                status: math_formula_status(spec.status),
                source: spec.source.citation.clone(),
            })
            .collect())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","formulas":v.len()}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

fn doc_summary(text: &str) -> String {
    let __trace = stkcraft_trace::begin("engine::knowledge::doc_summary", || json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut title_seen = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                title_seen = true;
                continue;
            }
            if title_seen {
                let summary: String = trimmed.chars().take(200).collect();
                return summary;
            }
        }
        String::new()
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        json!({"content_redacted":true})
    });
    __result
}

fn doc_title(text: &str, fallback: &str) -> String {
    let __trace = stkcraft_trace::begin("engine::knowledge::doc_title", || json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(title) = trimmed.strip_prefix("# ")
                && !title.trim().is_empty()
            {
                return title.trim().to_string();
            }
        }
        fallback.to_string()
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        json!({"content_redacted":true})
    });
    __result
}

fn collect_docs(dir: &Path, relative: &str, depth: usize, entries: &mut Vec<DocEntry>) {
    let __trace =
        stkcraft_trace::begin("engine::knowledge::collect_docs", || json!({"path_redacted":true,"depth":depth,"entries_before":entries.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if depth > DOC_DEPTH || entries.len() >= DOC_LIMIT {
            return;
        }
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = read_dir.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if entries.len() >= DOC_LIMIT {
                return;
            }
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let child_relative = if relative.is_empty() { name.to_string() } else { format!("{relative}/{name}") };
            if path.is_dir() {
                collect_docs(&path, &child_relative, depth + 1, entries);
                continue;
            }
            if path.extension().and_then(|extension| extension.to_str()) != Some("md") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let title = doc_title(&text, name);
            entries.push(DocEntry::new(title, child_relative, doc_summary(&text)));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        json!({"entries_after":entries.len()})
    });
    __result
}

fn knowledge_docs() -> Vec<DocEntry> {
    let __trace = stkcraft_trace::begin("engine::knowledge::knowledge_docs", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut entries = Vec::new();
        if let Some(dir) = docs_dir() {
            collect_docs(&dir, "docs", 0, &mut entries);
        }
        let mut seen: BTreeSet<String> = entries.iter().map(|entry| entry.path.clone()).collect();
        for object in default_objects() {
            for reference in object.docs {
                if seen.insert(reference.path.clone()) {
                    entries.push(DocEntry::new(reference.title, reference.path, "(not indexed)"));
                }
            }
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        entries
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"docs":value.len()})
    });
    __result
}

pub(crate) fn build_knowledge_pack(commands: &[CommandSpec]) -> Result<KnowledgePack, EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::build_knowledge_pack", || json!({"commands":commands.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let objects = default_objects();
        let commands = knowledge_commands(commands);
        let formulas = knowledge_formulas()?;
        let docs = knowledge_docs();
        let version = knowledge_version_from_disk();
        Ok(KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, version)?)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","version":v.version,"objects":v.objects.len(),"skills":v.skills.len()}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

fn loaded_manifest(root: &Path) -> Option<PackManifest> {
    let __trace = stkcraft_trace::begin("engine::knowledge::loaded_manifest", || json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: Option<PackManifest> = (|| {
        let text = std::fs::read_to_string(root.join("pack.json")).ok()?;
        serde_json::from_str(&text).ok()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"present":value.is_some(),"version":value.as_ref().map(|v|v.knowledge_version)})
    });
    __result
}

fn manifest_for(pack: &KnowledgePack, previous: Option<&PackManifest>) -> Result<PackManifest, EngineError> {
    let __trace = stkcraft_trace::begin(
        "engine::knowledge::manifest_for",
        || json!({"version":pack.version,"previous_version":previous.map(|v|v.knowledge_version)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let generated_at = previous.map(|manifest| manifest.generated_at.as_str()).unwrap_or(GENERATED_AT_FALLBACK);
        let mut options = GenerateOptions::new(generated_at, env!("CARGO_PKG_VERSION"));
        if let Some(previous) = previous {
            options = options.with_previous(previous);
        }
        Ok(PackManifest::for_pack(pack, &options)?)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","version":v.knowledge_version}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

fn expected_files(root: &Path) -> Result<(KnowledgePack, PackManifest, Vec<PackFile>), EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::expected_files", || json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let engine = Engine::new();
        let mut pack = build_knowledge_pack(engine.commands())?;
        let previous = loaded_manifest(root);
        let manifest = manifest_for(&pack, previous.as_ref())?;
        pack.version = manifest.knowledge_version;
        let files = pack.files(&manifest)?;
        Ok((pack, manifest, files))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok((p, m, f)) => json!({"status":"ok","pack_version":p.version,"manifest_version":m.knowledge_version,"files":f.len()}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

/// Result of writing the generated pack under one root.
#[derive(Clone, Debug)]
pub struct KnowledgeWriteReport {
    pub root: String,
    pub files: usize,
    pub bytes: usize,
    pub knowledge_version: u32,
}

/// Result of comparing the generated pack with one root.
#[derive(Clone, Debug)]
pub struct KnowledgeCheckReport {
    pub root: String,
    pub up_to_date: bool,
    pub knowledge_version: u32,
    pub missing: Vec<String>,
    pub changed: Vec<String>,
}

fn write_file(root: &Path, file: &PackFile) -> Result<usize, EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::write_file", || json!({"path_redacted":true,"content_bytes":file.contents.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let path = root.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| invalid_params(format!("knowledge: cannot create {}: {error}", parent.display())))?;
        }
        std::fs::write(&path, file.contents.as_bytes())
            .map_err(|error| invalid_params(format!("knowledge: cannot write {}: {error}", path.display())))?;
        Ok(file.contents.len())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","bytes":v}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

/// Write the deterministic `knowledge/` layout with an atomic directory swap.
pub fn write_knowledge_files(root: &Path) -> Result<KnowledgeWriteReport, EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::write_knowledge_files", || json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (_, manifest, files) = expected_files(root)?;
        let parent = root.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let name =
            root.file_name().map(|name| name.to_string_lossy().to_string()).ok_or_else(|| invalid_params("knowledge root has no file name"))?;
        let temporary = parent.join(format!(".{name}.tmp-{}", std::process::id()));
        if temporary.exists() {
            std::fs::remove_dir_all(&temporary)
                .map_err(|error| invalid_params(format!("knowledge: cannot clean {}: {error}", temporary.display())))?;
        }
        std::fs::create_dir_all(&temporary).map_err(|error| invalid_params(format!("knowledge: cannot create {}: {error}", temporary.display())))?;
        let mut bytes = 0usize;
        for file in &files {
            bytes += write_file(&temporary, file)?;
        }
        if root.exists() {
            std::fs::remove_dir_all(root).map_err(|error| invalid_params(format!("knowledge: cannot replace {}: {error}", root.display())))?;
        }
        if let Err(rename_error) = std::fs::rename(&temporary, root) {
            // Windows can refuse a directory rename while the destination is watched or transiently locked;
            // fall back to copying the already-generated files one by one.
            let install = (|| -> Result<(), EngineError> {
                if root.exists() {
                    std::fs::remove_dir_all(root)
                        .map_err(|error| invalid_params(format!("knowledge: cannot replace {}: {error}", root.display())))?;
                }
                std::fs::create_dir_all(root).map_err(|error| invalid_params(format!("knowledge: cannot create {}: {error}", root.display())))?;
                for file in &files {
                    write_file(root, file)?;
                }
                Ok(())
            })();
            let _ = std::fs::remove_dir_all(&temporary);
            if let Err(error) = install {
                return Err(invalid_params(format!("knowledge: cannot install {}: {rename_error}; {error}", root.display())));
            }
        }
        Ok(KnowledgeWriteReport { root: root.display().to_string(), files: files.len(), bytes, knowledge_version: manifest.knowledge_version })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","files":v.files,"bytes":v.bytes,"version":v.knowledge_version}),
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

/// Compare the generated pack with the files currently under one root.
pub fn check_knowledge_files(root: &Path) -> Result<KnowledgeCheckReport, EngineError> {
    let __trace = stkcraft_trace::begin("engine::knowledge::check_knowledge_files", || json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let (_, manifest, files) = expected_files(root)?;
        let mut missing = Vec::new();
        let mut changed = Vec::new();
        for file in &files {
            let path = root.join(&file.path);
            match std::fs::read_to_string(&path) {
                Ok(existing) => {
                    if existing != file.contents {
                        changed.push(file.path.clone());
                    }
                }
                Err(_) => missing.push(file.path.clone()),
            }
        }
        Ok(KnowledgeCheckReport {
            root: root.display().to_string(),
            up_to_date: missing.is_empty() && changed.is_empty(),
            knowledge_version: manifest.knowledge_version,
            missing,
            changed,
        })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                json!({"status":"ok","up_to_date":v.up_to_date,"version":v.knowledge_version,"missing":v.missing.len(),"changed":v.changed.len()})
            }
            Err(e) => json!({"status":"error","kind":crate::error_class(e)}),
        }
    });
    __result
}

impl Engine {
    /// Build (once) and return the read-only knowledge pack for this engine's command catalog.
    pub fn knowledge_pack(&mut self) -> Result<&KnowledgePack, EngineError> {
        let __trace = stkcraft_trace::begin("engine::Engine::knowledge_pack", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let this = self;
            if this.knowledge.is_none() {
                this.knowledge = Some(build_knowledge_pack(&this.commands)?);
            }
            this.knowledge.as_ref().ok_or_else(|| invalid_params("knowledge pack is unavailable"))
        })();
        stkcraft_trace::finish(__trace, || match &__result {
            Ok(_) => serde_json::json!({"status":"ok"}),
            Err(e) => serde_json::json!({"status":"error","error_class":crate::error_class(e)}),
        });
        __result
    }
}

pub(crate) fn cmd_knowledge_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let __trace =
        stkcraft_trace::begin("engine::cmd_knowledge_status", || json!({"fields":crate::safe_trace_fields(_params),"other_fields_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let pack = engine.knowledge_pack()?;
        let summary = pack.summary();
        Ok(json!({
            "schemaVersion": summary.schema_version,
            "knowledgeVersion": summary.version,
            "commands": summary.commands,
            "objects": summary.objects,
            "skills": summary.skills,
            "formulas": summary.formulas,
            "docs": summary.docs,
            "requiredObjectsCovered": true,
        }))
    })();
    stkcraft_trace::finish(__trace, || match &__result {
        Ok(value) => json!({"status":"ok","fields":crate::safe_trace_fields(value),"other_fields_redacted":true}),
        Err(error) => json!({"status":"error","kind":crate::error_class(error)}),
    });
    __result
}

pub(crate) fn cmd_knowledge_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let __trace =
        stkcraft_trace::begin("engine::cmd_knowledge_list", || json!({"fields":crate::safe_trace_fields(_params),"other_fields_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let pack = engine.knowledge_pack()?;
        let skills = pack
            .skills
            .iter()
            .map(|skill| json!({"id": skill.id, "objectType": skill.object_type, "displayName": skill.display_name, "status": skill.status}))
            .collect::<Vec<_>>();
        Ok(json!({
            "knowledgeVersion": pack.version(),
            "objects": pack.objects,
            "skills": skills,
        }))
    })();
    stkcraft_trace::finish(__trace, || match &__result {
        Ok(value) => json!({"status":"ok","fields":crate::safe_trace_fields(value),"other_fields_redacted":true}),
        Err(error) => json!({"status":"error","kind":crate::error_class(error)}),
    });
    __result
}

pub(crate) fn cmd_knowledge_search(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let __trace =
        stkcraft_trace::begin("engine::cmd_knowledge_search", || json!({"fields":crate::safe_trace_fields(params),"other_fields_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let query = string_param(params, "query")?;
        let limit = match params.get("limit") {
            Some(value) => {
                let number = value.as_u64().ok_or_else(|| invalid_params("limit: expected an integer in 0..=50"))?;
                usize::try_from(number).map_err(|_| invalid_params("limit: expected an integer in 0..=50"))?
            }
            None => SEARCH_LIMIT_DEFAULT,
        };
        if limit > SEARCH_LIMIT_MAX {
            return Err(invalid_params(format!("limit: expected an integer in 0..={SEARCH_LIMIT_MAX}")));
        }
        let pack = engine.knowledge_pack()?;
        let results = pack.search(query, limit);
        serde_json::to_value(results).map_err(|error| invalid_params(format!("knowledge search: {error}")))
    })();
    stkcraft_trace::finish(__trace, || match &__result {
        Ok(value) => json!({"status":"ok","fields":crate::safe_trace_fields(value),"other_fields_redacted":true}),
        Err(error) => json!({"status":"error","kind":crate::error_class(error)}),
    });
    __result
}

pub(crate) fn cmd_knowledge_skill(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let __trace =
        stkcraft_trace::begin("engine::cmd_knowledge_skill", || json!({"fields":crate::safe_trace_fields(params),"other_fields_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let id = string_param(params, "id")?;
        let pack = engine.knowledge_pack()?;
        let wanted = skill_id_for(id);
        let skill = pack
            .skills
            .iter()
            .find(|skill| skill.id == id || skill.id.eq_ignore_ascii_case(id) || skill.object_type.eq_ignore_ascii_case(id) || skill.id == wanted)
            .ok_or_else(|| invalid_params(format!("id: unknown knowledge skill {id}")))?;
        serde_json::to_value(skill).map_err(|error| invalid_params(format!("knowledge skill: {error}")))
    })();
    stkcraft_trace::finish(__trace, || match &__result {
        Ok(value) => json!({"status":"ok","fields":crate::safe_trace_fields(value),"other_fields_redacted":true}),
        Err(error) => json!({"status":"error","kind":crate::error_class(error)}),
    });
    __result
}

pub(crate) fn cmd_knowledge_system(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let __trace =
        stkcraft_trace::begin("engine::cmd_knowledge_system", || json!({"fields":crate::safe_trace_fields(_params),"other_fields_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let pack = engine.knowledge_pack()?;
        let manifest = manifest_for(pack, None)?;
        Ok(json!({
            "uri": "stkcraft://knowledge/system",
            "mimeType": "text/markdown",
            "knowledgeVersion": pack.version(),
            "markdown": pack.system_page(&manifest),
        }))
    })();
    stkcraft_trace::finish(__trace, || match &__result {
        Ok(value) => json!({"status":"ok","fields":crate::safe_trace_fields(value),"other_fields_redacted":true}),
        Err(error) => json!({"status":"error","kind":crate::error_class(error)}),
    });
    __result
}
