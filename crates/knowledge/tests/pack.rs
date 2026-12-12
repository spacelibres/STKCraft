//! Integration tests for the knowledge pack skeleton: generation, validation, skills, search.

use stkcraft_knowledge::{
    CommandInfo, DocEntry, DocRef, FormulaInfo, FormulaRef, KnowledgeError, KnowledgePack, ObjectStatus, SearchKind, default_objects, skill_id_for,
};

fn commands() -> Vec<CommandInfo> {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::commands", || stkcraft_trace::json!({}));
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
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::formulas", || stkcraft_trace::json!({}));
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
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::docs", || stkcraft_trace::json!({}));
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

#[allow(clippy::expect_used)] // test fixture: a broken fixture must fail the test loudly
fn pack() -> KnowledgePack {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::pack", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || KnowledgePack::generate(&commands(), &formulas(), &docs(), 3).expect("sample pack must generate"))();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn pack_has_twelve_objects_and_skills() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::pack_has_twelve_objects_and_skills", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        let summary = pack.summary();
        assert_eq!(summary.schema_version, 1);
        assert_eq!(summary.version, 3);
        assert_eq!(summary.skills, 12);
        assert_eq!(summary.objects, 12);
        assert_eq!(summary.commands, commands().len());
        for object in
            ["Scenario", "Satellite", "Facility", "Target", "AreaTarget", "Sensor", "Constellation", "Chain", "Access", "Coverage", "Planet", "Star"]
        {
            assert!(pack.skill(object).is_some(), "missing skill for {object}");
        }
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn skill_ids_are_kebab_case() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::skill_ids_are_kebab_case", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        assert_eq!(skill_id_for("AreaTarget"), "skill.area-target");
        assert_eq!(skill_id_for("Scenario"), "skill.scenario");
        let pack = pack();
        assert_eq!(pack.skill("AreaTarget").map(|skill| skill.id.as_str()), Some("skill.area-target"));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn generate_rejects_bad_inputs() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::generate_rejects_bad_inputs", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let commands = commands();
        let formulas = formulas();
        let docs = docs();

        let mut duplicate_commands = commands.clone();
        duplicate_commands.push(commands[0].clone());
        assert!(matches!(
            KnowledgePack::generate(&duplicate_commands, &formulas, &docs, 1),
            Err(KnowledgeError::DuplicateCommand(id)) if id == "scenario.new"
        ));

        let mut objects = default_objects();
        objects.retain(|object| object.object_type != "Star");
        assert!(matches!(
            KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, 1),
            Err(KnowledgeError::MissingRequiredObject(object)) if object == "Star"
        ));

        let mut objects = default_objects();
        objects[0].formulas.push(FormulaRef::new("num.unknown", "time"));
        assert!(matches!(KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, 1), Err(KnowledgeError::UnknownFormula { .. })));

        let mut objects = default_objects();
        objects[1].parent_types.push("Galaxy".to_string());
        assert!(matches!(
            KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, 1),
            Err(KnowledgeError::UnknownParent { parent, .. }) if parent == "Galaxy"
        ));

        let mut objects = default_objects();
        objects[0].docs.push(DocRef::new("缺失", "docs/missing.md"));
        assert!(matches!(
            KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, 1),
            Err(KnowledgeError::UnknownDoc { path, .. }) if path == "docs/missing.md"
        ));

        let mut objects = default_objects();
        objects[6].properties.clear();
        assert!(matches!(
            KnowledgePack::generate_with(&objects, &commands, &formulas, &docs, 1),
            Err(KnowledgeError::EmptyProperties(object)) if object == "Constellation"
        ));

        let mut planned_command = commands.clone();
        planned_command
            .push(CommandInfo::new("constellation.create", "Create constellation", "constellation").mutating().with_applies_to(["Constellation"]));
        assert!(matches!(
            KnowledgePack::generate(&planned_command, &formulas, &docs, 1),
            Err(KnowledgeError::MutatingCommandOnIncomplete { command, .. }) if command == "constellation.create"
        ));

        assert!(matches!(KnowledgePack::generate(&commands, &formulas, &docs, 0), Err(KnowledgeError::InvalidVersion)));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn validate_catches_tampering() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::validate_catches_tampering", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut pack = pack();
        pack.skills[0].commands.push(stkcraft_knowledge::SkillCommand {
            id: "unknown.command".to_string(),
            label: "Unknown".to_string(),
            read_only: true,
            required_params: Vec::new(),
        });
        assert!(matches!(pack.validate(), Err(KnowledgeError::UnknownCommand { .. })));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn skills_project_commands_per_object_status() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::skills_project_commands_per_object_status", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        let satellite = pack.skill("Satellite").expect("satellite skill");
        assert!(satellite.commands.iter().any(|command| command.id == "propagate.compute"));
        assert!(satellite.commands.iter().any(|command| command.id == "object.create"));
        assert_eq!(satellite.status, ObjectStatus::Available);

        let constellation = pack.skill("Constellation").expect("constellation skill");
        assert!(constellation.commands.is_empty(), "planned objects must not expose commands");
        assert_eq!(constellation.status, ObjectStatus::Planned);

        let coverage = pack.skill("Coverage").expect("coverage skill");
        assert!(coverage.commands.is_empty());
        assert_eq!(coverage.status, ObjectStatus::Placeholder);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn lookups_and_helpers_work() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::lookups_and_helpers_work", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        assert!(pack.command("object.create").is_some());
        assert!(pack.command("nope").is_none());
        assert!(pack.formula("orbit.sgp4.initl").is_some());
        assert!(pack.formula("nope").is_none());
        assert!(pack.doc("docs/mathlib.md").is_some());
        assert!(pack.doc("docs/nope.md").is_none());
        assert!(!pack.properties_of("Satellite").is_empty());
        assert!(pack.properties_of("Nope").is_empty());
        assert!(!pack.formulas_of("Satellite").is_empty());
        assert!(pack.docs_of("Satellite").iter().any(|doc| doc.path == "docs/architecture.md"));
        assert!(stkcraft_knowledge::pack::covers_required_objects(&pack));
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn search_prefers_exact_ids_and_is_deterministic() {
    let __trace =
        stkcraft_trace::begin("crates::knowledge::tests::pack::search_prefers_exact_ids_and_is_deterministic", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        let exact = pack.search("skill.satellite", 10);
        assert_eq!(exact.hits.first().map(|hit| hit.kind), Some(SearchKind::Skill));
        assert_eq!(exact.hits.first().map(|hit| hit.id.as_str()), Some("skill.satellite"));

        let prefix = pack.search("propagate", 10);
        assert!(prefix.hits.iter().any(|hit| hit.kind == SearchKind::Command && hit.id == "propagate.compute"));

        let keyword = pack.search("sensor", 10);
        assert!(keyword.hits.iter().any(|hit| hit.kind == SearchKind::Object));
        assert!(keyword.hits.iter().any(|hit| hit.kind == SearchKind::Skill));
        assert!(keyword.hits.iter().any(|hit| hit.id == "sensor.fov.conic"));

        let first = pack.search("orbit", 5);
        let second = pack.search("orbit", 5);
        assert_eq!(first, second);
        assert!(first.total > first.hits.len() || first.total == first.hits.len());

        assert_eq!(pack.search("", 10).total, 0);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn search_is_bounded_and_reports_truncation() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::search_is_bounded_and_reports_truncation", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        let results = pack.search("o", 3);
        assert_eq!(results.hits.len(), 3);
        assert!(results.truncated);
        assert!(results.total > 3);
        let clamped = pack.search("o", 999);
        assert!(clamped.hits.len() <= stkcraft_knowledge::MAX_SEARCH_LIMIT);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn pack_round_trips_through_json() {
    let __trace = stkcraft_trace::begin("crates::knowledge::tests::pack::pack_round_trips_through_json", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let pack = pack();
        let json = serde_json::to_string(&pack).expect("pack serializes");
        assert!(json.contains("\"knowledgeVersion\":3"), "{json}");
        assert!(json.contains("\"schemaVersion\":1"), "{json}");
        let parsed: KnowledgePack = serde_json::from_str(&json).expect("pack deserializes");
        assert_eq!(parsed, pack);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
