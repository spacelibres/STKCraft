//! Integration tests for the knowledge pack skeleton: generation, validation, skills, search.

mod support;
use stkcraft_knowledge::{
    CommandInfo, DocEntry, DocRef, FormulaRef, KnowledgeError, KnowledgePack, ObjectStatus, SearchKind, default_objects, skill_id_for,
};
use support::formulas;

fn commands() -> Vec<CommandInfo> {
    let editable = ["Satellite", "Facility", "Target", "Sensor"];
    let access_objects = ["Satellite", "Facility", "Target", "Sensor", "Access"];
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
}

fn docs() -> Vec<DocEntry> {
    vec![
        DocEntry::new("架构", "docs/architecture.md", "crate 分层与数据流"),
        DocEntry::new("对标评估", "docs/target-app-parity.md", "V0.1.0 对标目标"),
        DocEntry::new("公式库", "docs/mathlib.md", "FormulaSpec 与出处"),
        DocEntry::new("路线图", "docs/roadmap.md", "里程碑与版本阶梯"),
    ]
}

#[allow(clippy::expect_used)] // test fixture: a broken fixture must fail the test loudly
fn pack() -> KnowledgePack {
    KnowledgePack::generate(&commands(), &formulas(), &docs(), 3).expect("sample pack must generate")
}

#[test]
fn pack_has_twelve_objects_and_skills() {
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
}

#[test]
fn skill_ids_are_kebab_case() {
    assert_eq!(skill_id_for("AreaTarget"), "skill.area-target");
    assert_eq!(skill_id_for("Scenario"), "skill.scenario");
    let pack = pack();
    assert_eq!(pack.skill("AreaTarget").map(|skill| skill.id.as_str()), Some("skill.area-target"));
}

#[test]
fn generate_rejects_bad_inputs() {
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
    planned_command.push(CommandInfo::new("area.create", "Create area", "area").mutating().with_applies_to(["AreaTarget"]));
    assert!(matches!(
        KnowledgePack::generate(&planned_command, &formulas, &docs, 1),
        Err(KnowledgeError::MutatingCommandOnIncomplete { command, .. }) if command == "area.create"
    ));

    assert!(matches!(KnowledgePack::generate(&commands, &formulas, &docs, 0), Err(KnowledgeError::InvalidVersion)));
}

#[test]
fn validate_catches_tampering() {
    let mut pack = pack();
    pack.skills[0].commands.push(stkcraft_knowledge::SkillCommand {
        id: "unknown.command".to_string(),
        label: "Unknown".to_string(),
        read_only: true,
        effect: "read_only".to_string(),
        required_params: Vec::new(),
    });
    assert!(matches!(pack.validate(), Err(KnowledgeError::UnknownCommand { .. })));
}

#[test]
fn skills_project_commands_per_object_status() {
    let pack = pack();
    let satellite = pack.skill("Satellite").expect("satellite skill");
    assert!(satellite.commands.iter().any(|command| command.id == "propagate.compute"));
    assert!(satellite.commands.iter().any(|command| command.id == "object.create"));
    assert_eq!(satellite.status, ObjectStatus::Available);

    let constellation = pack.skill("Constellation").expect("constellation skill");
    assert_eq!(constellation.status, ObjectStatus::Available);
    let chain = pack.skill("Chain").expect("chain skill");
    assert_eq!(chain.status, ObjectStatus::Available);
    assert!(pack.skill("AreaTarget").unwrap().commands.is_empty(), "planned objects must not expose commands");

    let coverage = pack.skill("Coverage").expect("coverage skill");
    assert!(coverage.commands.is_empty());
    assert_eq!(coverage.status, ObjectStatus::Placeholder);
}

#[test]
fn lookups_and_helpers_work() {
    let pack = pack();
    assert!(pack.command("object.create").is_some());
    assert!(pack.command("nope").is_none());
    assert!(pack.formula("orbit.sgp4.initl").is_some());
    assert!(pack.formula("nope").is_none());
    assert!(pack.doc("docs/mathlib.md").is_some());
    assert!(pack.doc("docs/nope.md").is_none());
    assert!(!pack.properties_of("Satellite").is_empty());
    assert!(pack.properties_of("Nope").is_empty());
    for object in ["Satellite", "Facility", "Target", "Sensor"] {
        for id in ["frames.geodetic.inverse", "frames.geodetic.motion"] {
            assert!(pack.formulas_of(object).iter().any(|f| f.id == id), "{object} lacks {id}");
        }
        if object != "Satellite" {
            assert!(pack.formulas_of(object).iter().any(|f| f.id == "frames.geodetic.wgs84"), "{object} lacks site conversion");
            assert!(pack.formulas_of(object).iter().any(|f| f.id == "frames.geodetic.spheroid"), "{object} lacks owner-fixed conversion");
        }
    }
    for object in ["Scenario", "Access"] {
        assert!(pack.formulas_of(object).iter().any(|f| f.id == "access.interval.accumulate"));
    }
    for id in ["frames.precession.angles", "frames.obliquity.iau2006", "frames.equinoxes.principal", "frames.bias.j2000"] {
        assert!(pack.formulas_of("Scenario").iter().any(|f| f.id == id), "missing {id}");
    }
    for object in ["Facility", "Target", "Sensor", "Access"] {
        for id in ["access.aer.localHorizontal", "access.aer.localRates"] {
            assert!(pack.formulas_of(object).contains(&FormulaRef::new(id, "access")), "{object} lacks {id}");
        }
    }
    for object in ["Satellite", "Facility", "Target", "Sensor", "Access"] {
        for id in ["access.visibility.lineOfSight", "access.range.rate"] {
            assert!(pack.formulas_of(object).iter().any(|v| v.id == id), "{object} lacks {id}");
        }
    }
    for id in [
        "access.event.bracket",
        "access.window.duration",
        "frames.geodetic.inverse",
        "sensor.fov.conic",
        "sensor.fov.rectangular",
        "sensor.pointing.nadir",
    ] {
        assert!(pack.formulas_of("Access").iter().any(|v| v.id == id), "Access lacks {id}");
    }
    assert!(pack.docs_of("Satellite").iter().any(|doc| doc.path == "docs/architecture.md"));
    assert!(stkcraft_knowledge::pack::covers_required_objects(&pack));
}

#[test]
fn search_prefers_exact_ids_and_is_deterministic() {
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
}

#[test]
fn search_is_bounded_and_reports_truncation() {
    let pack = pack();
    let results = pack.search("o", 3);
    assert_eq!(results.hits.len(), 3);
    assert!(results.truncated);
    assert!(results.total > 3);
    let clamped = pack.search("o", 999);
    assert!(clamped.hits.len() <= stkcraft_knowledge::MAX_SEARCH_LIMIT);
}

#[test]
fn pack_round_trips_through_json() {
    let pack = pack();
    let json = serde_json::to_string(&pack).expect("pack serializes");
    assert!(json.contains("\"knowledgeVersion\":3"), "{json}");
    assert!(json.contains("\"schemaVersion\":1"), "{json}");
    let parsed: KnowledgePack = serde_json::from_str(&json).expect("pack deserializes");
    assert_eq!(parsed, pack);
}
