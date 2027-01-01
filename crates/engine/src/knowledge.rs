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
// Group identity supports editing without an implicit position or propagation model.
const EDITABLE_OBJECTS: [&str; 6] = ["Satellite", "Facility", "Target", "Sensor", "Constellation", "Chain"];

fn repo_root() -> Option<PathBuf> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().and_then(Path::parent).map(Path::to_path_buf)
}

fn docs_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(current) = std::env::current_dir() {
        candidates.push(current.join("docs"));
    }
    if let Some(root) = repo_root() {
        candidates.push(root.join("docs"));
    }
    candidates.into_iter().find(|path| path.is_dir())
}

fn knowledge_root() -> Option<PathBuf> {
    let current = std::env::current_dir().ok()?;
    let direct = current.join("knowledge");
    if direct.is_dir() {
        return Some(direct);
    }
    repo_root().map(|root| root.join("knowledge"))
}

fn knowledge_version_from_disk() -> u32 {
    let Some(root) = knowledge_root() else {
        return 1;
    };
    let Ok(text) = std::fs::read_to_string(root.join("pack.json")) else {
        return 1;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return 1;
    };
    value.get("knowledgeVersion").and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok()).filter(|version| *version > 0).unwrap_or(1)
}

fn command_namespace(id: &str) -> String {
    id.split('.').next().unwrap_or("misc").to_string()
}

fn command_applies_to(id: &str) -> Vec<String> {
    let names: Vec<&str> = match id {
        "object.relative" => stkcraft_knowledge::objects::RELATIVE_ENDPOINTS.to_vec(),
        "object.create.satellite" | "object.elements" => vec!["Satellite"],
        "object.create.facility" | "facility.set" => vec!["Facility"],
        "object.create.target" | "target.set" => vec!["Target"],
        "object.create.sensor" | "sensor.set" | "sensor.pointing" => vec!["Sensor"],
        "object.create.chain" | "chain.set" | "chain.access" => vec!["Chain"],
        "object.create.constellation" | "constellation.set" | "constellation.access" => vec!["Constellation"],
        "object.visible" | "object.state" | "propagate.track" => stkcraft_knowledge::objects::RELATIVE_ENDPOINTS.to_vec(),
        "object.info" | "object.rename" | "object.remove" | "object.delete" => EDITABLE_OBJECTS.to_vec(),
        // Sensors inherit their parent state but do not implement a subpoint query.
        "object.subpoint" => vec!["Satellite", "Facility", "Target", "Sensor"],
        "satellite.state" | "satellite.set" | "propagator.set" | "object.import.oem" | "oem.reverify" => vec!["Satellite"],
        "access.settings" | "access.intervals.import" | "access.intervals.export" => vec!["Access"],
        "access.compute" | "report.preview" | "report.generate" | "report.chart" => vec!["Access", "Satellite", "Facility", "Target", "Sensor"],
        "object.list" | "units.set" | "body.set" | "frame.set" | "time.set" | "time.format" => vec!["Scenario"],
        _ if id.starts_with("scenario.") || id.starts_with("eop.") || id.starts_with("timeline.") => vec!["Scenario"],
        // Kernel administration, undo, AI and discovery belong to the
        // session. Unknown commands need an explicit object mapping.
        _ => Vec::new(),
    };
    // Only registry identifiers arrive here. Log the category, never labels or object names.
    stkcraft_trace::function_result("engine::command_applies_to", || {
        json!({"input":{"interval_file":id.starts_with("access.intervals."),"preview":id=="report.preview","report":id.starts_with("report."),"modeled_state":matches!(id,"object.state"|"propagate.track"),"sensor":matches!(id,"object.create.sensor"|"sensor.set" | "sensor.pointing")},
            "output":{"object_types":names.len()}})
    });
    names.into_iter().map(str::to_string).collect()
}

/// The knowledge catalog projection of the command registry. DEBUG contract
/// `engine::knowledge_commands`: the command count in; the count per declared effect and the count
/// of commands with declared parameters out. It is also the traced boundary for the const
/// `Effect::as_str` it calls.
fn knowledge_commands(commands: &[CommandSpec]) -> Vec<CommandInfo> {
    let infos: Vec<CommandInfo> = commands
        .iter()
        .map(|spec| {
            // The read-only flag is the command's own declared effect, never a list kept here.
            let info = CommandInfo::new(spec.id, spec.label, command_namespace(spec.id))
                .with_effect(spec.effect.as_str())
                .with_applies_to(command_applies_to(spec.id));
            // Required parameters come from the declared schema, never from a list kept here.
            match spec.params {
                Some(declared) => info.with_param_schema((declared.schema)()),
                None => info,
            }
        })
        .collect();
    stkcraft_trace::function_result("engine::knowledge_commands", || {
        let count = |effect: &str| infos.iter().filter(|info| info.effect == effect).count();
        json!({"input": {"commands": commands.len()},
            "output": {"read_only": count("read_only"), "mutating": count("mutating"), "destructive": count("destructive"), "external": count("external"),
                "described": infos.iter().filter(|info| info.param_schema.is_some()).count()}})
    });
    infos
}

fn math_formula_status(status: MathFormulaStatus) -> FormulaStatus {
    match status {
        MathFormulaStatus::Public => FormulaStatus::Public,
        MathFormulaStatus::Planned => FormulaStatus::Planned,
        MathFormulaStatus::Deprecated => FormulaStatus::Deprecated,
    }
}

fn knowledge_formulas() -> Result<Vec<FormulaInfo>, EngineError> {
    let result: Result<Vec<FormulaInfo>, EngineError> = (|| {
        let registry = formulas::registry().map_err(|error| invalid_params(format!("mathlib registry: {error}")))?;
        let proofs = stkcraft_mathlib::evidence::records().map_err(|_| invalid_params("mathlib evidence unavailable"))?;
        registry
            .iter()
            .map(|spec| {
                let proof = proofs.iter().find(|p| p.formula_id == spec.id).ok_or_else(|| invalid_params("missing scoped evidence"))?;
                let mut evidence=json!({
                    "algorithmStatus":spec.proof_status,"scopedProof":proof,"assumptions":spec.assumptions,
                    "inputs":spec.inputs,"outputs":spec.outputs,"implementation":spec.implementation,
                    "testReferences":spec.tests,
                    "regression":stkcraft_mathlib::evidence::test_contract(&spec.id).map(|v|v.0),
                    "numericalAccuracy":"unverified","rustCorrespondence":"unverified"
                });
                // Local instance checks are never part of the registry's certificate count.
                if spec.id=="access.interval.accumulate" {
                    let model = stkcraft_mathlib::interval_machine::checked_for(&proof.inputs_sha256)
                        .map_err(|_| invalid_params("fixed-width interval evidence unavailable"))?;
                    evidence["fixedWidthModel"] = json!(model);
                    let ordinal=json!({
                        "theorem":stkcraft_compute_api::timeline::ORDINAL_THEOREM,
                        "algorithm":stkcraft_compute_api::timeline::transitions::ordinal::ALGORITHM,
                        "proofSha256":stkcraft_compute_api::timeline::ORDINAL_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::ORDINAL_RUST_SHA256,
                        "requiresTheorem":stkcraft_compute_api::timeline::DURATION_THEOREM,
                        "partitionTheorem":stkcraft_compute_api::timeline::ORDINAL_PARTITION_THEOREM,
                        "partitionProofSha256":stkcraft_mathlib::PARTITION_PROOF_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"orderedDurationMatchesOnly",
                        "exclusiveParameters":["firstIntervals","lastIntervals"],"minimum":1,
                        "maximum":stkcraft_compute_api::timeline::transitions::ordinal::MAX_INTERVALS,
                        "rowOrigin":1,"durationFirst":true,"order":"chronological",
                        "returnPath":"intervalReport.ordinalSelection","timeScale":"TAI","unit":"ns",
                        "rust":"stkcraft_compute_api::timeline::durations::selected_intervals","archiveRequiresTransitions":true,
                        "commandRequiresTransitions":false,"algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                        "checks":["prefixOrSuffix","originalOrdinals","stableOrder","boundedCount","durationDecomposition","retainedAndExcludedPartitionBudget"],
                        "remaining":["sourceClassification","endpointQuantization","eventCompleteness","rustCorrespondence"]
                    });
                    let extrema=json!({
                        "theorem":stkcraft_compute_api::timeline::EXTREMA_THEOREM,
                        "proofSha256":stkcraft_compute_api::timeline::EXTREMA_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::EXTREMA_RUST_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                        "operands":["includeIntervalExtrema","includeTransitions"],
                        "returnPath":"intervalReport.intervalExtrema","timeScale":"TAI","unit":"ns",
                        "scope":"completeLists","tieBreak":"first","rowOrigin":1,"emptyExtrema":null,
                        "usesDisplayFilters":false,"spanIncludesInteriorGaps":true,
                        "rust":"stkcraft_compute_api::timeline::transitions::extrema::IntervalSummary::from_intervals",
                        "archiveReplay":"stkcraft_compute_api::timeline::durations::checked_interval_extrema",
                        "checks":["firstMaximum","firstMinimum","spanDuration","interiorGapBudget"],
                        "algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                        "remaining":["sourceClassification","endpointQuantization","eventCompleteness","rustCorrespondence"]
                    });
                    let gaps=json!({
                        "theorem":stkcraft_compute_api::timeline::GAP_EXTREMA_THEOREM,
                        "proofSha256":stkcraft_compute_api::timeline::GAP_EXTREMA_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::GAP_EXTREMA_RUST_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                        "operands":["includeGapExtrema","includeTransitions"],
                        "returnPath":"intervalReport.gapExtrema","timeScale":"TAI","unit":"ns",
                        "scope":"completeLists","tieBreak":"first","rowOrigin":1,"emptyExtrema":null,
                        "usesDisplayFilters":false,"includesScenarioMargins":false,"positiveOnly":true,
                        "rust":"stkcraft_compute_api::timeline::transitions::gap_extrema::GapSummary::from_intervals",
                        "archiveReplay":"stkcraft_compute_api::timeline::durations::checked_gap_extrema",
                        "checks":["firstMaximum","firstMinimum","adjacentRows","interiorGapBudget"],
                        "algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                        "remaining":["sourceClassification","endpointQuantization","eventCompleteness","rustCorrespondence"]
                    });
                    let schedule=json!({
                        "theorem":stkcraft_compute_api::timeline::OFFSET_THEOREM,
                        "proofSha256":stkcraft_compute_api::timeline::OFFSET_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::OFFSET_RUST_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                        "algorithm":stkcraft_compute_api::timeline::transitions::offset::ALGORITHM,
                        "operands":["offsetSource","timeOffsetNs","expectedSourceSetSha256"],
                        "sourceOrder":"intervalReport.sources","sourceOrigin":1,"commandRequiresTransitions":true,
                        "returnPath":"intervalReport.fixedTimeOffset","timeScale":"TAI","unit":"ns",
                        "boundary":"[start,stop)","input":"completeDetectedSourceWindows","positive":"later",
                        "scope":"scheduleOnly","clip":"originalAnalysisDomain","affectsCoverage":false,
                        "usesDisplayFilters":false,"registration":"onDemandOnly",
                        "rust":"stkcraft_compute_api::timeline::durations::selected_time_offset",
                        "archiveReplay":"stkcraft_compute_api::timeline::durations::checked_time_offset",
                        "checks":["translation","rawDuration","order","clippedMembership","excludedRows","retainedTotalNs"],
                        "remaining":["eventCompleteness","physicalAccuracy","rustCorrespondence"]
                    });
                    let difference=json!({
                        "theorem":stkcraft_compute_api::timeline::PAIR_THEOREM,
                        "proofSha256":stkcraft_compute_api::timeline::PAIR_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::PAIR_RUST_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                        "scope":"reportedIntegerSourceWindowsOnly","registration":"onDemandOnly",
                        "algorithm":stkcraft_compute_api::timeline::transitions::difference::ALGORITHM,
                        "operands":["leftSource","rightSource","expectedSourceSetSha256"],
                        "sourceOrder":"intervalReport.sources","sourceOrigin":1,"commandRequiresTransitions":true,
                        "returnPath":"intervalReport.difference","outputs":["minus","reverseMinus","xor"],
                        "timeScale":"TAI","unit":"ns","boundary":"[start,stop)","input":"completeDetectedSourceWindows",
                        "changeOrigin":1,"affectsCoverage":false,"usesDisplayFilters":false,
                        "rust":"stkcraft_compute_api::timeline::durations::selected_difference",
                        "archiveReplay":"stkcraft_compute_api::timeline::durations::checked_difference",
                        "offline":"cargo xtask lean --timeline <compact-json-file> <independently-retained-sha256>",
                        "algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                        "remaining":["sourceClassification","endpointQuantization","eventCompleteness","physicalAccuracy","rustCorrespondence"]
                    });
                    let grouping=json!({
                        "theorem":stkcraft_compute_api::timeline::GAP_GROUP_THEOREM,
                        "proofSha256":stkcraft_compute_api::timeline::GAP_GROUP_PROOF_SHA256,
                        "rustSourceSha256":stkcraft_compute_api::timeline::GAP_GROUP_RUST_SHA256,
                        "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                        "scope":"reportedIntervalsAndGapGroups","registration":"onDemandOnly",
                        "algorithm":stkcraft_compute_api::timeline::transitions::grouping::ALGORITHM,
                        "exclusiveParameters":["keepGapsAtLeastNs","keepGapsAtMostNs"],"commandRequiresTransitions":false,
                        "returnPath":"intervalReport.gapGrouping","archiveReplay":"stkcraft_compute_api::timeline::durations::checked_grouping",
                        "parentDigests":["sourceSetSha256","durationSelectionSha256","ordinalSelectionSha256"],
                        "rust":"stkcraft_compute_api::timeline::groups::GapRule::group",
                        "offline":"cargo xtask lean --groups <at-least|at-most> <ns> <compact-json-file> <independently-retained-sha256>",
                        "archiveRequiresTransitions":true,"timeScale":"TAI","unit":"ns","rowOrigin":1,
                        "order":["duration","ordinal","grouping"],"ordinalHoles":"separate",
                        "retainBoundary":{"at-least":"gap >= threshold","at-most":"gap <= threshold"},
                        "affectsCoverage":false,"checks":["originalOrdinals","stableOrder","internalGaps","retainedBoundaries","spanEqualsSelectedPlusBridged"],
                        "algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                        "remaining":["sourceClassification","endpointQuantization","eventCompleteness","physicalAccuracy","rustCorrespondence"]
                    });
                    evidence["timelineAudit"]=json!({
                        "command":"timeline.compute","requiresTransitions":true,
                        "algorithm":stkcraft_compute_api::timeline::INTERVAL_ALGORITHM,
                        "algorithmStatus":spec.proof_status,"scope":"reportedIntegerDurationsOnly",
                        "timeScale":"TAI","unit":"ns","registration":"onDemandOnly",
                        "rust":"stkcraft_compute_api::timeline::durations::checked_durations","feature":"access-evidence",
                        "offline":"cargo xtask lean --timeline <compact-json-file> <independently-retained-sha256>",
                        "checks":["positiveWidths","orderedDisjointRows","seriesTotals","coveragePlusGaps"],
                        "remaining":["archiveAuthenticity","minuteConversion","sourceClassification","rustCorrespondence","eventCompleteness","physicalAccuracy"],
                        "ordinalSelection":ordinal,"gapGrouping":grouping,"difference":difference,"fixedTimeOffset":schedule,"intervalExtrema":extrema,
                        "durationSelection":{
                            "theorem":stkcraft_compute_api::timeline::DURATION_THEOREM,
                            "algorithm":stkcraft_compute_api::timeline::transitions::filter::ALGORITHM,
                            "proofSha256":stkcraft_compute_api::timeline::DURATION_PROOF_SHA256,
                            "rustSourceSha256":stkcraft_compute_api::timeline::DURATION_RUST_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"orderedWidthsOnly",
                            "parameters":["minimumDurationNs","maximumDurationNs"],"inclusive":true,"rowOrigin":1,
                            "returnPath":"intervalReport.durationSelection","timeScale":"TAI","unit":"ns",
                            "rust":"stkcraft_compute_api::timeline::durations::selected_durations","archiveRequiresTransitions":true,
                            "commandRequiresTransitions":false,"algorithmStatus":spec.proof_status,"rustCorrespondence":"unverified",
                            "checks":["originalOrdinals","stableOrder","inclusiveBounds","selectedTotal"],
                            "remaining":["sourceClassification","endpointQuantization","eventCompleteness","rustCorrespondence"]
                        },
                        "partition":{
                            "theorem":"Stkcraft.timeline_partition","scope":"reportedAnyAndGapsOnly","boundary":"[start,stop)",
                            "formulaInputsSha256":proof.inputs_sha256,"proofSha256":stkcraft_mathlib::PARTITION_PROOF_SHA256,
                            "rustSourceSha256":stkcraft_mathlib::PARTITION_RUST_SHA256,"leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,
                            "rust":"stkcraft_mathlib::partition::checked_partition","algorithmStatus":spec.proof_status,
                            "rustCorrespondence":"unverified","registration":"onDemandOnly","timeScale":"TAI","unit":"ns",
                            "requires":["positiveDomain","oneEpoch","contiguousPositiveRuns","maximalAlternatingLanes"],
                            "checks":["oneHitInside","zeroHitsOutside","laneDurations","coveragePlusGaps"],
                            "remaining":["sourceClassification","endpointQuantization","eventCompleteness","physicalAccuracy","rustCorrespondence"],
                            "offline":"cargo xtask lean --partition <compact-json-file> <independently-retained-sha256>"
                        },
                        "chainLemma":{"theorem":"Stkcraft.chain_access","proofSha256":stkcraft_mathlib::CHAIN_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"givenPathFamilyAndLinkWindows",
                            "remaining":["graphEnumeration","eventCompleteness","physicalAccuracy","rustCorrespondence"]},
                        "routingLemma":{"theorem":"Stkcraft.duration_routing","proofSha256":stkcraft_mathlib::ROUTING_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"remainingDurationOrderAndLongestCoverageBoundPerComponent",
                            "requires":["validWindows","furthestValidEnd","instantSwitch","commonEpoch"],
                            "remaining":["eventCompleteness","physicalAccuracy","rustCorrespondence"]},
                        "mapSeamLemma":{"theorem":"Stkcraft.strand_map_seam","proofSha256":stkcraft_mathlib::MAP_SEAM_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"shorterWrapAndIdenticalBorderOrdinate",
                            "requires":["equirectangularViewport","shorterWrappedSegment","positiveWrappedWidth"],
                            "remaining":["floatingPointRounding","pixels","rustCorrespondence"]},
                        "frameLemma":{"theorem":"Stkcraft.strand_frame","proofSha256":stkcraft_mathlib::FRAME_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"orderedSegmentMembershipClippedToOriginalWindow",
                            "requires":["orderedDisjointSpans","firstEndAfterCursor","originalWindowLimit"],"timeScale":"TAI","unit":"ns",
                            "remaining":["binarySearchCorrespondence","sourceWindows","rendering"]},
                        "samplingLemma":{"theorem":"Stkcraft.strand_sampling","proofSha256":stkcraft_mathlib::SAMPLING_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"constantWindowMembershipWithinEdgeCompleteCell",
                            "requires":["halfOpenCell","noInteriorWindowEdge","commonEpoch"],"timeScale":"TAI","unit":"ns",
                            "returnPath":"chain.sampling","remaining":["gridConstruction","eventCompleteness","physicalAccuracy","rustCorrespondence"]},
                        "finiteSetLemma":{"theorem":"Stkcraft.timeline_group","proofSha256":stkcraft_mathlib::TRANSITION_PROOF_SHA256,
                            "leanVersion":proof.lean_version,"mathlibRev":proof.mathlib_rev,"scope":"oneGroupedUpdateAndDistinctVotes"}
                    });
                    evidence["timelineAudit"]["gapExtrema"] = gaps;
                }
                Ok(FormulaInfo {
                    id: spec.id.clone(),
                    name: spec.name.clone(),
                    domain: spec.domain.as_str().to_string(),
                    status: math_formula_status(spec.status),
                    source: spec.source.citation.clone(),
                    evidence: Some(evidence),
                })
            })
            .collect()
    })();
    stkcraft_trace::function_result("engine::knowledge_formulas", || {
        json!({
            "input":{"mathlib":stkcraft_mathlib::evidence::MATHLIB_REV,"timeline_proof_sha256":stkcraft_mathlib::TRANSITION_PROOF_SHA256,
                "partition_proof_sha256":stkcraft_mathlib::PARTITION_PROOF_SHA256,"duration_proof_sha256":stkcraft_compute_api::timeline::DURATION_PROOF_SHA256,"ordinal_proof_sha256":stkcraft_compute_api::timeline::ORDINAL_PROOF_SHA256,
                "gap_proof_sha256":stkcraft_compute_api::timeline::GAP_GROUP_PROOF_SHA256,"offset_proof_sha256":stkcraft_compute_api::timeline::OFFSET_PROOF_SHA256},
            "output":{"count":result.as_ref().ok().map(Vec::len),"interval_model":result.as_ref().ok().is_some_and(|rows|
                rows.iter().any(|r| r.evidence.as_ref().is_some_and(|v| v.get("fixedWidthModel").is_some())))},
            "error":result.as_ref().err().map(crate::error_class)
        })
    });
    result
}

fn doc_summary(text: &str) -> String {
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
}

fn doc_title(text: &str, fallback: &str) -> String {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(title) = trimmed.strip_prefix("# ") {
            if !title.trim().is_empty() {
                return title.trim().to_string();
            }
        }
    }
    fallback.to_string()
}

fn collect_docs(dir: &Path, relative: &str, depth: usize, entries: &mut Vec<DocEntry>) {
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
}

fn knowledge_docs() -> Vec<DocEntry> {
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
}

pub(crate) fn build_knowledge_pack(commands: &[CommandSpec]) -> Result<KnowledgePack, EngineError> {
    let objects = default_objects();
    let commands = knowledge_commands(commands);
    let formulas = knowledge_formulas()?;
    let docs = knowledge_docs();
    let version = knowledge_version_from_disk();
    Ok(KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, version)?)
}

fn loaded_manifest(root: &Path) -> Option<PackManifest> {
    let text = std::fs::read_to_string(root.join("pack.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn manifest_for(pack: &KnowledgePack, previous: Option<&PackManifest>) -> Result<PackManifest, EngineError> {
    let generated_at = previous.map(|manifest| manifest.generated_at.as_str()).unwrap_or(GENERATED_AT_FALLBACK);
    let mut options = GenerateOptions::new(generated_at, env!("CARGO_PKG_VERSION"));
    if let Some(previous) = previous {
        options = options.with_previous(previous);
    }
    Ok(PackManifest::for_pack(pack, &options)?)
}

fn expected_files(root: &Path) -> Result<(KnowledgePack, PackManifest, Vec<PackFile>), EngineError> {
    let engine = Engine::new();
    let mut pack = build_knowledge_pack(engine.commands())?;
    let previous = loaded_manifest(root);
    let manifest = manifest_for(&pack, previous.as_ref())?;
    pack.version = manifest.knowledge_version;
    let files = pack.files(&manifest)?;
    Ok((pack, manifest, files))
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
    let path = root.join(&file.path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| invalid_params(format!("knowledge: cannot create {}: {error}", parent.display())))?;
    }
    std::fs::write(&path, file.contents.as_bytes())
        .map_err(|error| invalid_params(format!("knowledge: cannot write {}: {error}", path.display())))?;
    Ok(file.contents.len())
}

/// Write the deterministic `knowledge/` layout with an atomic directory swap.
pub fn write_knowledge_files(root: &Path) -> Result<KnowledgeWriteReport, EngineError> {
    let (_, manifest, files) = expected_files(root)?;
    let parent = root.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = root.file_name().map(|name| name.to_string_lossy().to_string()).ok_or_else(|| invalid_params("knowledge root has no file name"))?;
    let temporary = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    if temporary.exists() {
        std::fs::remove_dir_all(&temporary).map_err(|error| invalid_params(format!("knowledge: cannot clean {}: {error}", temporary.display())))?;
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
                std::fs::remove_dir_all(root).map_err(|error| invalid_params(format!("knowledge: cannot replace {}: {error}", root.display())))?;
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
}

/// Compare the generated pack with the files currently under one root.
pub fn check_knowledge_files(root: &Path) -> Result<KnowledgeCheckReport, EngineError> {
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
}

impl Engine {
    /// Build (once) and return the read-only knowledge pack for this engine's command catalog.
    pub fn knowledge_pack(&mut self) -> Result<&KnowledgePack, EngineError> {
        if self.knowledge.is_none() {
            self.knowledge = Some(build_knowledge_pack(&self.commands)?);
        }
        self.knowledge.as_ref().ok_or_else(|| invalid_params("knowledge pack is unavailable"))
    }
}

/// DEBUG contract `engine::cmd_knowledge_status`: no inputs; the pack version and the command and
/// described-command counts out, or the error class.
pub(crate) fn cmd_knowledge_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let status = knowledge_status(engine);
    stkcraft_trace::function_result("engine::cmd_knowledge_status", || match &status {
        Ok(value) => {
            json!({"output": {"knowledge_version": value["knowledgeVersion"], "commands": value["commands"], "described": value["describedCommands"]}})
        }
        Err(error) => json!({"error_class": crate::error_class(error)}),
    });
    status
}

fn knowledge_status(engine: &mut Engine) -> Result<Value, EngineError> {
    let result = (|| {
        let pack = engine.knowledge_pack()?;
        let summary = pack.summary();
        Ok(json!({
            "schemaVersion": summary.schema_version,
            "knowledgeVersion": summary.version,
            "commands": summary.commands,
            "objects": summary.objects,
            "skills": summary.skills,
            "formulas": summary.formulas,
            "assembly":crate::modules::assembly_identity(),
            "modules":crate::modules::catalog(),
            "verification":{
                "scopedTheorems":pack.formulas.iter().filter(|s|s.evidence.as_ref().is_some_and(|e|e["scopedProof"].is_object())).count(),
                "certifiedOutputs":pack.formulas.iter().filter_map(|s|s.evidence.as_ref()).map(|e|{
                    let proof=&e["scopedProof"];
                    usize::from(proof["certifiedOutput"].is_object())+proof["additionalOutputs"].as_array().map_or(0,Vec::len)
                }).sum::<usize>(),
                "provedAlgorithms":pack.formulas.iter().filter(|s|s.evidence.as_ref().is_some_and(|e|e["algorithmStatus"]=="proved")).count(),
                "inventoryComplete":stkcraft_mathlib::PROJECT_INVENTORY_COMPLETE
            },
            "docs": summary.docs,
            "describedCommands": pack.commands.iter().filter(|command| command.param_schema.is_some()).count(),
            "requiredObjectsCovered": true,
        }))
    })();
    stkcraft_trace::function_result(
        "engine::knowledge_status",
        || json!({"input":{},"output":result.as_ref().ok().map(|v:&Value|json!({"assembly":v.get("assembly"),"verification":v.get("verification"),"module_count":v.get("modules").and_then(Value::as_object).map(serde_json::Map::len)})),"error":result.as_ref().err().map(crate::error_class)}),
    );
    result
}

pub(crate) fn cmd_knowledge_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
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
}

pub(crate) fn cmd_knowledge_search(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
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
        let mut response = serde_json::to_value(&results).map_err(|error| invalid_params(format!("knowledge search: {error}")))?;
        // An exact formula query can attach at most one evidence record. Broad search stays compact.
        if let Some(info) = pack.formulas.iter().find(|f| f.id.eq_ignore_ascii_case(results.query.trim())) {
            response["formula"] = json!(info);
        }
        Ok(response)
    })();
    stkcraft_trace::function_result("engine::cmd_knowledge_search", || {
        json!({
            "input":{"query_bytes":params.get("query").and_then(Value::as_str).map(str::len),"limit":params.get("limit").and_then(Value::as_u64)},
            "output":{"formula":result.as_ref().ok().is_some_and(|v:&Value|v.get("formula").is_some()),"total":result.as_ref().ok().and_then(|v|v.get("total"))},
            "error":result.as_ref().err().map(crate::error_class)
        })
    });
    result
}

pub(crate) fn cmd_knowledge_skill(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let id = string_param(params, "id")?;
        let include = crate::optional_bool(params, "includeSchemas", false)?;
        let pack = engine.knowledge_pack()?;
        let wanted = skill_id_for(id);
        let skill = pack
            .skills
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(id) || s.object_type.eq_ignore_ascii_case(id) || s.id == wanted)
            .ok_or_else(|| invalid_params("id: unknown knowledge skill"))?;
        let mut card = serde_json::to_value(skill).map_err(|_| invalid_params("knowledge skill serialization failed"))?;
        if include {
            // Project the exact command definitions. A missing schema must never
            // be treated as permission to invoke a method with arbitrary input.
            let methods =
                card.get_mut("commands").and_then(Value::as_array_mut).ok_or_else(|| invalid_params("knowledge skill methods unavailable"))?;
            for method in methods {
                let key = string_param(method, "id")?;
                let schema = pack
                    .commands
                    .iter()
                    .find(|entry| entry.id == key)
                    .and_then(|entry| entry.param_schema.as_ref())
                    .ok_or_else(|| invalid_params("missing registered parameters"))?;
                method["inputSchema"] = schema.clone();
            }
        }
        Ok(card)
    })();
    stkcraft_trace::function_result("engine::cmd_knowledge_skill", || {
        let card = result.as_ref().ok();
        json!({"input":{"id_bytes":params.get("id").and_then(Value::as_str).map(str::len),"include_schemas":params.get("includeSchemas").and_then(Value::as_bool)},
            "output":{"type":card.and_then(|v|v.get("objectType")),"methods":card.and_then(|v|v.get("commands")?.as_array()).map(Vec::len)},
            "error":result.as_ref().err().map(crate::error_class)})
    });
    result
}

pub(crate) fn cmd_knowledge_system(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let pack = engine.knowledge_pack()?;
    let manifest = manifest_for(pack, None)?;
    Ok(json!({
        "uri": "stkcraft://knowledge/system",
        "mimeType": "text/markdown",
        "knowledgeVersion": pack.version(),
        "markdown": pack.system_page(&manifest),
    }))
}
