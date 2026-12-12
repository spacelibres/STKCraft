//! Pack manifest (`pack.json`), source hashes, monotonic knowledgeVersion and drift detection.
//!
//! The manifest is what `--check` compares: it stores one SHA-256 per upstream source segment, the
//! counts of the pack, the generator identity, the pinned compatibility range and `generatedAt`
//! (which is deliberately excluded from all hashes so the pack regenerates byte-identically except
//! for that single field).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::{CommandInfo, DocEntry, FormulaInfo, KnowledgePack, SCHEMA_VERSION, Skill};
use crate::pack::KnowledgeError;

/// Source segments that feed the pack; every one has its own hash in the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceSegment {
    Commands,
    Objects,
    Skills,
    Formulas,
    Docs,
}

impl SourceSegment {
    /// All segments, in manifest order.
    pub const ALL: [SourceSegment; 5] =
        [SourceSegment::Commands, SourceSegment::Objects, SourceSegment::Skills, SourceSegment::Formulas, SourceSegment::Docs];

    /// Stable lowercase name used in JSON and drift reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            SourceSegment::Commands => "commands",
            SourceSegment::Objects => "objects",
            SourceSegment::Skills => "skills",
            SourceSegment::Formulas => "formulas",
            SourceSegment::Docs => "docs",
        }
    }
}

impl std::fmt::Display for SourceSegment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let __trace = stkcraft_trace::begin("knowledge::manifest::SourceSegment::fmt", || serde_json::json!({"segment":self.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| formatter.write_str(self.as_str()))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"}})
        });
        __result
    }
}

/// One SHA-256 hex digest per source segment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceHashes {
    pub commands: String,
    pub objects: String,
    pub skills: String,
    pub formulas: String,
    pub docs: String,
}

impl SourceHashes {
    /// Recompute the five hashes from a pack (skills hashed without their per-file content hash).
    pub fn from_pack(pack: &KnowledgePack) -> Result<Self, KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::from_pack",
            || serde_json::json!({"commands":pack.commands.len(),"objects":pack.objects.len(),"skills":pack.skills.len(),"formulas":pack.formulas.len(),"docs":pack.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            Ok(Self {
                commands: hash_json(&pack.commands)?,
                objects: hash_json(&pack.objects)?,
                skills: hash_json(&pack.skills)?,
                formulas: hash_json(&pack.formulas)?,
                docs: hash_json(&pack.docs)?,
            })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","commands":v.commands,"objects":v.objects,"skills":v.skills,"formulas":v.formulas,"docs":v.docs})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Hash of one segment, for drift reporting.
    pub fn get(&self, segment: SourceSegment) -> &str {
        let __trace = stkcraft_trace::begin("knowledge::manifest::SourceHashes::get", || serde_json::json!({"segment":segment.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match segment {
            SourceSegment::Commands => &self.commands,
            SourceSegment::Objects => &self.objects,
            SourceSegment::Skills => &self.skills,
            SourceSegment::Formulas => &self.formulas,
            SourceSegment::Docs => &self.docs,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"hash":value})
        });
        __result
    }

    /// Whether every digest is a lowercase 64-character SHA-256.
    pub fn is_well_formed(&self) -> bool {
        let __trace = stkcraft_trace::begin("knowledge::manifest::is_well_formed", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| SourceSegment::ALL.iter().all(|segment| is_sha256_hex(self.get(*segment))))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"valid":value})
        });
        __result
    }
}

/// Entry counts; `--check` compares them with the actual pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackCounts {
    pub commands: usize,
    pub objects: usize,
    pub skills: usize,
    pub formulas: usize,
    pub docs: usize,
}

impl PackCounts {
    pub fn of(pack: &KnowledgePack) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::of",
            || serde_json::json!({"commands":pack.commands.len(),"objects":pack.objects.len(),"skills":pack.skills.len(),"formulas":pack.formulas.len(),"docs":pack.docs.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            commands: pack.commands.len(),
            objects: pack.objects.len(),
            skills: pack.skills.len(),
            formulas: pack.formulas.len(),
            docs: pack.docs.len(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"commands":value.commands,"objects":value.objects,"skills":value.skills,"formulas":value.formulas,"docs":value.docs})
        });
        __result
    }

    pub fn get(&self, segment: SourceSegment) -> usize {
        let __trace = stkcraft_trace::begin("knowledge::manifest::PackCounts::get", || serde_json::json!({"segment":segment.as_str()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match segment {
            SourceSegment::Commands => self.commands,
            SourceSegment::Objects => self.objects,
            SourceSegment::Skills => self.skills,
            SourceSegment::Formulas => self.formulas,
            SourceSegment::Docs => self.docs,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"count":value})
        });
        __result
    }
}

/// Generator identity recorded in `pack.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratorInfo {
    pub name: String,
    pub version: String,
}

impl GeneratorInfo {
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::manifest::GeneratorInfo::new", || serde_json::json!({"inputs_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { name: name.into(), version: version.into() })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            serde_json::json!({"name_redacted":true,"version_redacted":true})
        });
        __result
    }

    /// The in-tree generator identity.
    pub fn default_generator() -> Self {
        let __trace = stkcraft_trace::begin("knowledge::manifest::default_generator", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self::new("stkcraft-knowledge", env!("CARGO_PKG_VERSION")))();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"name":value.name,"version":value.version})
        });
        __result
    }
}

/// Pinned compatibility range read by the app at startup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatible {
    pub min_app_version: String,
    pub max_api_version: u32,
}

/// The `pack.json` content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    pub schema_version: u32,
    #[serde(rename = "knowledgeVersion")]
    pub knowledge_version: u32,
    pub generated_at: String,
    pub generator: GeneratorInfo,
    pub app_version: String,
    pub api_version: u32,
    pub compatible: Compatible,
    pub sources: SourceHashes,
    pub counts: PackCounts,
}

/// Inputs for a manifested generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerateOptions<'a> {
    pub previous: Option<&'a PackManifest>,
    pub generated_at: &'a str,
    pub app_version: &'a str,
    pub api_version: u32,
    pub generator: GeneratorInfo,
}

impl<'a> GenerateOptions<'a> {
    /// Options for a fresh pack (knowledgeVersion starts at 1).
    pub fn new(generated_at: &'a str, app_version: &'a str) -> Self {
        let __trace = stkcraft_trace::begin("knowledge::manifest::GenerateOptions::new", || serde_json::json!({"timestamps_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self { previous: None, generated_at, app_version, api_version: 1, generator: GeneratorInfo::default_generator() })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"api_version":value.api_version,"previous_present":value.previous.is_some()})
        });
        __result
    }

    /// Continue from a previous manifest so unchanged sources keep the same knowledgeVersion.
    pub fn with_previous(mut self, previous: &'a PackManifest) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::GenerateOptions::with_previous",
            || serde_json::json!({"old_previous":self.previous.is_some(),"previous_version":previous.knowledge_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.previous = Some(previous);
            self
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"previous_present":value.previous.is_some(),"api_version":value.api_version})
        });
        __result
    }

    pub fn with_api_version(mut self, api_version: u32) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::GenerateOptions::with_api_version",
            || serde_json::json!({"old_version":self.api_version,"new_version":api_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.api_version = api_version;
            self
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"api_version":value.api_version})
        });
        __result
    }

    pub fn with_generator(mut self, generator: GeneratorInfo) -> Self {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::GenerateOptions::with_generator",
            || serde_json::json!({"api_version":self.api_version,"generator_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.generator = generator;
            self
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"api_version":value.api_version,"generator_redacted":true})
        });
        __result
    }
}

/// One drift item between the current manifest and a previous one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Drift {
    SchemaChanged { previous: u32, current: u32 },
    SourceChanged { segment: SourceSegment },
    CountsChanged { segment: SourceSegment },
    KnowledgeVersionNotBumped,
    KnowledgeVersionBumpedWithoutChange,
}

impl Drift {
    /// Stable one-line description for CI output.
    pub fn describe(&self) -> String {
        let __trace =
            stkcraft_trace::begin("knowledge::manifest::describe", || serde_json::json!({"drift_kind":format!("{:?}",std::mem::discriminant(self))}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| match self {
            Drift::SchemaChanged { previous, current } => format!("schema changed: {previous} -> {current}"),
            Drift::SourceChanged { segment } => format!("source changed: {segment}"),
            Drift::CountsChanged { segment } => format!("counts changed: {segment}"),
            Drift::KnowledgeVersionNotBumped => "knowledgeVersion was not bumped although sources changed".to_string(),
            Drift::KnowledgeVersionBumpedWithoutChange => "knowledgeVersion was bumped although sources are unchanged".to_string(),
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"description":value})
        });
        __result
    }
}

/// Result of comparing a manifest with the previous one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftReport {
    pub up_to_date: bool,
    pub items: Vec<Drift>,
}

impl DriftReport {
    pub fn is_up_to_date(&self) -> bool {
        let __trace = stkcraft_trace::begin("knowledge::manifest::is_up_to_date", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.up_to_date)();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"up_to_date":value})
        });
        __result
    }
}

impl PackManifest {
    /// Build the manifest for an already-generated pack.
    pub fn for_pack(pack: &KnowledgePack, options: &GenerateOptions<'_>) -> Result<Self, KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::for_pack",
            || serde_json::json!({"version":pack.version,"api_version":options.api_version,"previous_present":options.previous.is_some()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if options.generated_at.trim().is_empty() {
                return Err(KnowledgeError::MissingGeneratedAt);
            }
            if options.app_version.trim().is_empty() {
                return Err(KnowledgeError::EmptyAppVersion);
            }
            if options.api_version == 0 {
                return Err(KnowledgeError::InvalidApiVersion);
            }
            if options.generator.name.trim().is_empty() || options.generator.version.trim().is_empty() {
                return Err(KnowledgeError::EmptyGenerator);
            }
            let sources = SourceHashes::from_pack(pack)?;
            let knowledge_version = next_knowledge_version(options.previous, &sources, SCHEMA_VERSION)?;
            let manifest = Self {
                schema_version: SCHEMA_VERSION,
                knowledge_version,
                generated_at: options.generated_at.to_string(),
                generator: options.generator.clone(),
                app_version: options.app_version.to_string(),
                api_version: options.api_version,
                compatible: Compatible { min_app_version: options.app_version.to_string(), max_api_version: options.api_version },
                sources,
                counts: PackCounts::of(pack),
            };
            manifest.validate(pack)?;
            Ok(manifest)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    serde_json::json!({"status":"ok","knowledge_version":v.knowledge_version,"schema_version":v.schema_version,"api_version":v.api_version})
                }
                Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }

    /// Validate the manifest against the pack it describes.
    pub fn validate(&self, pack: &KnowledgePack) -> Result<(), KnowledgeError> {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::validate",
            || serde_json::json!({"knowledge_version":self.knowledge_version,"schema_version":self.schema_version,"pack_version":pack.version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.schema_version != SCHEMA_VERSION || self.schema_version != pack.schema_version() {
                return Err(KnowledgeError::UnsupportedSchemaVersion { found: self.schema_version });
            }
            if self.knowledge_version == 0 {
                return Err(KnowledgeError::InvalidVersion);
            }
            if self.generated_at.trim().is_empty() {
                return Err(KnowledgeError::MissingGeneratedAt);
            }
            if self.generator.name.trim().is_empty() || self.generator.version.trim().is_empty() {
                return Err(KnowledgeError::EmptyGenerator);
            }
            if self.api_version == 0 {
                return Err(KnowledgeError::InvalidApiVersion);
            }
            if self.compatible.min_app_version.trim().is_empty() || self.compatible.max_api_version < self.api_version {
                return Err(KnowledgeError::InvalidCompatibility);
            }
            if !self.sources.is_well_formed() {
                return Err(KnowledgeError::InvalidSourceHash);
            }
            let recomputed = SourceHashes::from_pack(pack)?;
            for segment in SourceSegment::ALL {
                if self.sources.get(segment) != recomputed.get(segment) {
                    return Err(KnowledgeError::ManifestSourceMismatch { segment: segment.to_string() });
                }
                let expected = PackCounts::of(pack).get(segment);
                let found = self.counts.get(segment);
                if expected != found {
                    return Err(KnowledgeError::ManifestCountsMismatch { segment: segment.to_string(), expected, found });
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

    /// Compare with the previous manifest: what changed and whether the version moved correctly.
    pub fn drift(&self, previous: &PackManifest) -> DriftReport {
        let __trace = stkcraft_trace::begin(
            "knowledge::manifest::drift",
            || serde_json::json!({"version":self.knowledge_version,"previous_version":previous.knowledge_version}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut items = Vec::new();
            if self.schema_version != previous.schema_version {
                items.push(Drift::SchemaChanged { previous: previous.schema_version, current: self.schema_version });
            }
            let mut sources_changed = false;
            for segment in SourceSegment::ALL {
                if self.sources.get(segment) != previous.sources.get(segment) {
                    sources_changed = true;
                    items.push(Drift::SourceChanged { segment });
                }
                if self.counts.get(segment) != previous.counts.get(segment) {
                    items.push(Drift::CountsChanged { segment });
                }
            }
            if sources_changed && self.knowledge_version == previous.knowledge_version {
                items.push(Drift::KnowledgeVersionNotBumped);
            }
            if !sources_changed && self.knowledge_version != previous.knowledge_version {
                items.push(Drift::KnowledgeVersionBumpedWithoutChange);
            }
            DriftReport { up_to_date: items.is_empty(), items }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"up_to_date":value.up_to_date,"items":value.items.len()})
        });
        __result
    }
}

/// Next monotonic `knowledgeVersion`: unchanged sources keep the previous version.
pub fn next_knowledge_version(previous: Option<&PackManifest>, sources: &SourceHashes, schema_version: u32) -> Result<u32, KnowledgeError> {
    let __trace = stkcraft_trace::begin(
        "knowledge::manifest::next_knowledge_version",
        || serde_json::json!({"previous_version":previous.map(|p|p.knowledge_version),"schema_version":schema_version}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match previous {
        None => Ok(1),
        Some(previous) => {
            if previous.knowledge_version == 0 {
                return Err(KnowledgeError::InvalidVersion);
            }
            if previous.schema_version == schema_version && previous.sources == *sources {
                Ok(previous.knowledge_version)
            } else {
                previous.knowledge_version.checked_add(1).ok_or(KnowledgeError::VersionOverflow)
            }
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","version":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// SHA-256 of the canonical JSON encoding of a serializable value.
pub fn hash_json<T: Serialize + ?Sized>(value: &T) -> Result<String, KnowledgeError> {
    let __trace = stkcraft_trace::begin("knowledge::manifest::hash_json", || serde_json::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let bytes = serde_json::to_vec(value).map_err(|error| KnowledgeError::Serialization(error.to_string()))?;
        Ok(sha256_hex(&bytes))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","hash":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// SHA-256 hex digest of a skill without its own `contentHash` field.
pub fn skill_content_hash(skill: &Skill) -> Result<String, KnowledgeError> {
    let __trace = stkcraft_trace::begin("knowledge::manifest::skill_content_hash", || serde_json::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut hashed = skill.clone();
        hashed.content_hash = None;
        Ok(short_hash(&hash_json(&hashed)?))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","hash":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// SHA-256 of arbitrary bytes, lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let __trace = stkcraft_trace::begin("knowledge::manifest::sha256_hex", || serde_json::json!({"bytes":bytes.len(),"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let digest = Sha256::digest(bytes);
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"hash":value})
    });
    __result
}

/// First 12 hex characters of a digest (what skills store and AI cites).
pub fn short_hash(hash: &str) -> String {
    let __trace = stkcraft_trace::begin("knowledge::manifest::short_hash", || serde_json::json!({"hash_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| hash.chars().take(12).collect())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"hash":value})
    });
    __result
}

/// True when `hash` is exactly 64 lowercase hex characters.
pub fn is_sha256_hex(hash: &str) -> bool {
    let __trace = stkcraft_trace::begin("knowledge::manifest::is_sha256_hex", || serde_json::json!({"hash_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"valid":value})
    });
    __result
}

/// Convenience: the canonical command list hash for `CommandInfo` slices.
pub fn hash_commands(commands: &[CommandInfo]) -> Result<String, KnowledgeError> {
    let __trace = stkcraft_trace::begin("knowledge::manifest::hash_commands", || serde_json::json!({"commands":commands.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| hash_json(commands))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","hash":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Convenience: the canonical formula list hash for `FormulaInfo` slices.
pub fn hash_formulas(formulas: &[FormulaInfo]) -> Result<String, KnowledgeError> {
    let __trace = stkcraft_trace::begin("knowledge::manifest::hash_formulas", || serde_json::json!({"formulas":formulas.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| hash_json(formulas))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","hash":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}

/// Convenience: the canonical doc list hash for `DocEntry` slices.
pub fn hash_docs(docs: &[DocEntry]) -> Result<String, KnowledgeError> {
    let __trace = stkcraft_trace::begin("knowledge::manifest::hash_docs", || serde_json::json!({"docs":docs.len()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| hash_json(docs))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","hash":v}),
            Err(e) => serde_json::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
        }
    });
    __result
}
