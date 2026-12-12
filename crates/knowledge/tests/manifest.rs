//! Manifest, source-hash, knowledgeVersion, drift and file-layout tests.

use stkcraft_knowledge::{
    CommandInfo, DocEntry, Drift, FormulaInfo, GenerateOptions, KnowledgeError, KnowledgePack, PackManifest, SourceSegment, hash_commands, sha256_hex,
};

fn commands() -> Vec<CommandInfo> {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::commands", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let editable = ["Satellite", "Facility", "Target", "AreaTarget", "Sensor", "Planet", "Star"];
        let access_objects = ["Facility", "Target", "AreaTarget", "Sensor", "Access"];
        vec![
            CommandInfo::new("scenario.new", "New scenario", "scenario").mutating().with_applies_to(["Scenario"]).with_required_params(["name"]),
            CommandInfo::new("scenario.save", "Save scenario", "scenario").mutating().with_applies_to(["Scenario"]),
            CommandInfo::new("scenario.info", "Scenario info", "scenario").with_applies_to(["Scenario"]),
            CommandInfo::new("object.create", "Create object", "object").mutating().with_applies_to(editable).with_required_params(["type", "name"]),
            CommandInfo::new("object.set", "Set object property", "object").mutating().with_applies_to(editable),
            CommandInfo::new("propagate.compute", "Propagate", "propagate").with_applies_to(["Satellite"]),
            CommandInfo::new("access.compute", "Compute access", "access").with_applies_to(access_objects),
            CommandInfo::new("report.compute", "Compute report", "report").with_applies_to(["Access"]),
        ]
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn formulas() -> Vec<FormulaInfo> {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::formulas", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        vec![
            FormulaInfo::public("time.scale.tai", "TAI scale", "time", "IERS Conventions 2010, ch. 2"),
            FormulaInfo::public("time.leap.taiMinusUtc", "TAI-UTC offset", "time", "IERS Bulletin C"),
            FormulaInfo::public("frames.precession.iau2006", "IAU 2006 precession", "frames", "Capitaine 2003"),
            FormulaInfo::public("frames.geodetic.wgs84", "WGS84 geodetic", "frames", "NIMA TR8350.2"),
            FormulaInfo::public("orbit.twobody.kepler", "Kepler equation", "orbit", "Vallado 2013"),
            FormulaInfo::public("orbit.j2.secular", "J2 secular drift", "orbit", "Vallado 2013"),
            FormulaInfo::public("orbit.sgp4.initl", "SGP4 INITL", "orbit", "Hoots & Roehrich 1980"),
            FormulaInfo::public("orbit.forces.j2j4", "J2-J4 acceleration", "orbit", "Montenbruck & Gill 2000"),
            FormulaInfo::public("access.visibility.lineOfSight", "Line of sight", "access", "Derived"),
            FormulaInfo::public("sensor.fov.conic", "Conic FOV", "sensor", "Derived"),
        ]
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

fn docs() -> Vec<DocEntry> {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::docs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        vec![
            DocEntry::new("架构", "docs/architecture.md", "crate 分层与数据流"),
            DocEntry::new("对标评估", "docs/target-app-parity.md", "V0.1.0 对标目标"),
            DocEntry::new("公式库", "docs/mathlib.md", "FormulaSpec 与出处"),
            DocEntry::new("路线图", "docs/roadmap.md", "里程碑与版本阶梯"),
        ]
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
    __result
}

const GENERATED_AT: &str = "2026-11-08T00:00:00Z";

#[allow(clippy::expect_used)] // test fixture: a broken fixture must fail the test loudly
fn tracked() -> (KnowledgePack, PackManifest) {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::tracked", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let options = GenerateOptions::new(GENERATED_AT, "0.1.0");
        KnowledgePack::generate_manifested_default(&commands(), &formulas(), &docs(), &options).expect("tracked pack must generate")
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn manifest_layout_has_hashes_counts_and_version() {
    let __trace =
        stkcraft_trace::begin("crates::knowledge::tests::manifest::manifest_layout_has_hashes_counts_and_version", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (pack, manifest) = tracked();
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.knowledge_version, 1);
        assert_eq!(pack.version(), manifest.knowledge_version);
        assert_eq!(manifest.generated_at, GENERATED_AT);
        assert_eq!(manifest.app_version, "0.1.0");
        assert_eq!(manifest.api_version, 1);
        assert!(manifest.sources.is_well_formed());
        let counts = manifest.counts;
        assert_eq!(counts.skills, 12);
        assert_eq!(counts.commands, pack.commands.len());
        assert_eq!(counts.objects, pack.objects.len());
        assert_eq!(counts.formulas, pack.formulas.len());
        assert_eq!(counts.docs, pack.docs.len());
        assert_eq!(manifest.validate(&pack), Ok(()));

        let json = serde_json::to_string(&manifest).expect("manifest serializes");
        for key in
            ["\"knowledgeVersion\":1", "\"generatedAt\":\"2026-11-08T00:00:00Z\"", "\"sources\"", "\"counts\":{", "\"generator\"", "\"compatible\""]
        {
            assert!(json.contains(key), "manifest JSON missing {key}: {json}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn unchanged_sources_reuse_knowledge_version() {
    let __trace =
        stkcraft_trace::begin("crates::knowledge::tests::manifest::unchanged_sources_reuse_knowledge_version", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (_, first) = tracked();
        let options = GenerateOptions::new("2026-11-09T12:00:00Z", "0.1.0").with_previous(&first);
        let (_, second) = KnowledgePack::generate_manifested_default(&commands(), &formulas(), &docs(), &options).expect("regenerate");
        assert_eq!(second.knowledge_version, first.knowledge_version);
        assert_ne!(second.generated_at, first.generated_at, "generatedAt is excluded from the hashes");
        let drift = second.drift(&first);
        assert!(drift.is_up_to_date(), "{:?}", drift.items);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn changed_command_bumps_version_and_is_reported() {
    let __trace =
        stkcraft_trace::begin("crates::knowledge::tests::manifest::changed_command_bumps_version_and_is_reported", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (_, first) = tracked();
        let mut changed_commands = commands();
        changed_commands[0].label = "New scenario (renamed)".to_string();
        let options = GenerateOptions::new("2026-11-09T12:00:00Z", "0.1.0").with_previous(&first);
        let (_, second) = KnowledgePack::generate_manifested_default(&changed_commands, &formulas(), &docs(), &options).expect("regenerate");
        assert_eq!(second.knowledge_version, first.knowledge_version + 1);
        let drift = second.drift(&first);
        assert!(!drift.is_up_to_date());
        assert!(drift.items.contains(&Drift::SourceChanged { segment: SourceSegment::Commands }), "{:?}", drift.items);
        assert!(!drift.items.contains(&Drift::KnowledgeVersionNotBumped), "{:?}", drift.items);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn unbumped_and_unnecessary_bumps_are_detected() {
    let __trace =
        stkcraft_trace::begin("crates::knowledge::tests::manifest::unbumped_and_unnecessary_bumps_are_detected", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (_, first) = tracked();
        let mut changed_commands = commands();
        changed_commands[0].label = "renamed".to_string();
        let options = GenerateOptions::new(GENERATED_AT, "0.1.0").with_previous(&first);
        let (_, second) = KnowledgePack::generate_manifested_default(&changed_commands, &formulas(), &docs(), &options).expect("regenerate");

        let mut not_bumped = second.clone();
        not_bumped.knowledge_version = first.knowledge_version;
        assert!(not_bumped.drift(&first).items.contains(&Drift::KnowledgeVersionNotBumped));

        let mut bumped_without_change = first.clone();
        bumped_without_change.knowledge_version = first.knowledge_version + 1;
        assert!(bumped_without_change.drift(&first).items.contains(&Drift::KnowledgeVersionBumpedWithoutChange));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn files_render_the_documented_layout_deterministically() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::files_render_the_documented_layout_deterministically", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (pack, manifest) = tracked();
        let files = pack.files(&manifest).expect("files render");
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        for expected in [
            "pack.json",
            "commands/catalog.json",
            "objects/index.json",
            "mathlib/registry.json",
            "docs/index.json",
            "skills/index.json",
            "system/knowledge.md",
        ] {
            assert!(paths.contains(&expected), "missing {expected}");
        }
        let skill_files =
            files.iter().filter(|file| file.path.starts_with("skills/") && file.path.ends_with(".json") && file.path != "skills/index.json").count();
        assert_eq!(skill_files, 12);
        assert!(paths.contains(&"skills/satellite.json"));
        assert!(paths.contains(&"skills/area-target.json"));
        assert!(paths.contains(&"objects/satellite.json"));

        for file in &files {
            if file.path.ends_with(".json") {
                let value: serde_json::Value = serde_json::from_str(&file.contents).expect("generated JSON parses");
                assert!(value.is_object() || value.is_array(), "{}", file.path);
            }
            assert!(!file.contents.contains("TODO"), "{}", file.path);
        }
        let pack_file = files.iter().find(|file| file.path == "pack.json").expect("pack.json");
        let pack_json: serde_json::Value = serde_json::from_str(&pack_file.contents).expect("pack json");
        assert_eq!(pack_json["knowledgeVersion"], serde_json::json!(1));
        assert_eq!(pack_json["schemaVersion"], serde_json::json!(1));

        let skill_file = files.iter().find(|file| file.path == "skills/satellite.json").expect("satellite skill file");
        let skill_json: serde_json::Value = serde_json::from_str(&skill_file.contents).expect("skill json");
        let hash = skill_json["contentHash"].as_str().expect("contentHash present");
        assert_eq!(hash.len(), 12);

        let again = pack.files(&manifest).expect("files render twice");
        assert_eq!(files, again, "generation must be deterministic");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn manifest_validation_rejects_tampering() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::manifest_validation_rejects_tampering", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let (pack, manifest) = tracked();
        let mut wrong_counts = manifest.clone();
        wrong_counts.counts.skills += 1;
        assert!(matches!(wrong_counts.validate(&pack), Err(KnowledgeError::ManifestCountsMismatch { .. })));

        let mut wrong_hash = manifest.clone();
        wrong_hash.sources.commands = "0".repeat(64);
        assert!(matches!(wrong_hash.validate(&pack), Err(KnowledgeError::ManifestSourceMismatch { .. })));

        let mut malformed_hash = manifest.clone();
        malformed_hash.sources.docs = "not-a-hash".to_string();
        assert!(matches!(malformed_hash.validate(&pack), Err(KnowledgeError::InvalidSourceHash)));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn options_are_validated() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::options_are_validated", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let empty = GenerateOptions::new("", "0.1.0");
        assert!(matches!(
            KnowledgePack::generate_manifested_default(&commands(), &formulas(), &docs(), &empty),
            Err(KnowledgeError::MissingGeneratedAt)
        ));

        let no_app = GenerateOptions::new(GENERATED_AT, "  ");
        assert!(matches!(
            KnowledgePack::generate_manifested_default(&commands(), &formulas(), &docs(), &no_app),
            Err(KnowledgeError::EmptyAppVersion)
        ));

        let bad_api = GenerateOptions::new(GENERATED_AT, "0.1.0").with_api_version(0);
        assert!(matches!(
            KnowledgePack::generate_manifested_default(&commands(), &formulas(), &docs(), &bad_api),
            Err(KnowledgeError::InvalidApiVersion)
        ));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn hashes_are_sha256_and_stable() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::manifest::hashes_are_sha256_and_stable", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let first = hash_commands(&commands()).expect("hash");
        let second = hash_commands(&commands()).expect("hash");
        assert_eq!(first, second);
        assert_eq!(first.len(), 64);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
