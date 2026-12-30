use super::*;

// Vallado et al., AIAA 2006-6753 Rev 3, appendices D/E, case 00005.
// Our own envelope for the two published TEME vectors used by engine tests.
const OEM: &str = "CCSDS_OEM_VERS = 2.0
CREATION_DATE = 2026-12-30T00:00:00
ORIGINATOR = PUBLIC
META_START
OBJECT_NAME = Vanguard
OBJECT_ID = 1958-002B
CENTER_NAME = EARTH
REF_FRAME = TEME
TIME_SYSTEM = UTC
START_TIME = 2000-06-27T18:50:19.733568
STOP_TIME = 2000-06-28T00:50:19.733568
META_STOP
2000-06-27T18:50:19.733568 7022.46529266 -1400.08296755 0.03995155 1.893841015 6.405893759 4.534807250
2000-06-28T00:50:19.733568 -7154.03120202 -3783.17682504 -3536.19412294 4.741887409 -4.151817765 -2.093935425
";

fn project(model: &str, duration: u32) -> Vec<u8> {
    let mut e = Engine::new();
    e.execute("scenario.new", &json!({"name":"Reference"})).unwrap();
    e.execute("scenario.set", &json!({"epoch":"2000-06-27T18:50:19.733568Z"})).unwrap();
    e.execute("scenario.set", &json!({"startMinutes":0,"durationMinutes":duration})).unwrap();
    e.execute(
        "object.create.satellite",
        &json!({"name":"Vanguard","body":"earth",
            "line1":"1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
            "line2":"2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667"
        }),
    )
    .unwrap();
    e.execute("propagator.set", &json!({"name":"Vanguard","propagator":model})).unwrap();
    e.require_scenario().unwrap().to_json_bytes().unwrap()
}

fn spec() -> Spec {
    Spec {
        reference: "public".into(),
        object_id: 1,
        oem_object_id: "1958-002B".into(),
        propagator: "sgp4".into(),
        frame: "TEME".into(),
        time_system: "UTC".into(),
        step_seconds: 21600,
        position_limit_km: 1e-4,
        velocity_limit_km_s: 1e-7,
    }
}

#[test]
fn published_nodes_and_xml_are_compared_without_interpolation() {
    let case = Case::new(&project("sgp4", 360), spec()).unwrap();
    let (raw, pass) = case.measure(OEM.as_bytes()).unwrap();
    let mut result: Value = serde_json::from_slice(&raw).unwrap();
    println!("published TEME nodes: {}", result["rows"]);
    assert!(pass);
    assert_eq!(result["samples"], 2);
    assert_eq!(result["referenceAuthenticated"], false);
    assert_eq!(result["productParity"], "unverified");
    let xml = ndm_xml::write_oem_xml(&ccsds::parse_oem(OEM).unwrap()).unwrap();
    let (raw, pass) = case.measure(xml.as_bytes()).unwrap();
    assert!(pass);
    let other: Value = serde_json::from_slice(&raw).unwrap();
    assert_ne!(result["referenceSha256"], other["referenceSha256"]);
    result["referenceSha256"] = other["referenceSha256"].clone();
    assert_eq!(result, other);
}

#[test]
fn bad_grid_identity_and_axis_metadata_fail_before_acceptance() {
    let p = project("sgp4", 360);
    let c = Case::new(&p, spec()).unwrap();
    for (from, to) in [
        ("Vanguard", "Other"),
        ("1958-002B", "1958-002C"),
        ("EARTH", "MOON"),
        ("TEME", "ICRF"),
        ("UTC", "TAI"),
        ("2000-06-28T00:50:19.733568 -7154", "2000-06-28T00:50:19.733567999 -7154"),
        ("META_STOP", "USEABLE_STOP_TIME = 2000-06-27T22:00:00\nMETA_STOP"),
        ("META_STOP", "REF_FRAME_EPOCH = 2000-06-27T19:00:00\nMETA_STOP"),
        ("-3783.17682504", "NaN"),
        ("2.0\nCREATION_DATE", "1.0\nCREATION_DATE"),
    ] {
        let raw = OEM.replace(from, to);
        assert_ne!(raw, OEM);
        assert!(c.measure(raw.as_bytes()).is_err(), "{from}");
    }
    let last = OEM.lines().last().unwrap();
    assert!(c.measure(OEM.replace(last, "").as_bytes()).is_err());
    assert!(c.measure(format!("{OEM}{last}\n").as_bytes()).is_err());
    for bad in [
        Spec { step_seconds: 0, ..spec() },
        Spec { step_seconds: 7, ..spec() },
        Spec { step_seconds: 1, ..spec() },
        Spec { position_limit_km: 0., ..spec() },
        Spec { velocity_limit_km_s: f64::NAN, ..spec() },
        Spec { reference: "stk-13".into(), ..spec() },
        Spec { object_id: 0, ..spec() },
        Spec { propagator: "j2".into(), ..spec() },
    ] {
        assert!(Case::new(&p, bad).is_err());
    }
}

#[test]
fn seven_day_plans_and_frame_matched_states() {
    for (model, axes) in [("sgp4", "ICRF"), ("j2", "EME2000"), ("j4", "GCRF"), ("twobody", "TEME")] {
        let c = Case::new(&project(model, 10080), Spec { propagator: model.into(), frame: axes.into(), step_seconds: 60, ..spec() }).unwrap();
        assert_eq!(c.grid.len(), 10081);
        // Synthetic round trip exercises the data path, with no accuracy claim.
        let case = Case::new(&project(model, 360), Spec { propagator: model.into(), frame: axes.into(), ..spec() }).unwrap();
        let mut o = ccsds::parse_oem(OEM).unwrap();
        let s = &mut o.segments[0];
        s.ref_frame = axes.into();
        for (row, (_, minutes)) in s.states.iter_mut().zip(&case.grid) {
            let t = case.engine.mission_state(&case.name, case.frame, *minutes).unwrap();
            let (p, v) = (t.position, t.velocity);
            row.position = [p.x, p.y, p.z];
            row.velocity = [v.x, v.y, v.z];
        }
        assert!(case.measure(ccsds::write_oem(&o).as_bytes()).unwrap().1);
    }
}

#[test]
fn strict_distances_compare_unrounded_operands_and_keep_first_tie() {
    let mut m = Maximum::default();
    let test = |m: &mut Maximum, i, x, y, l| m.observe(i, x, y, l, "km").unwrap().2;
    assert!(!test(&mut m, 1, [3., 4., 0.], [0.; 3], 5.));
    assert!(test(&mut m, 2, [0., 0., 5.], [0.; 3], 6.));
    assert_eq!(m.node, 1);
    let t = f64::from_bits(1);
    assert!(test(&mut m, 3, [1., 0., 0.], [t, 0., 0.], 1.));
    assert!(!test(&mut m, 4, [t, t, 0.], [0.; 3], t));
    assert!(!test(&mut m, 5, [1., 0., 0.], [-t, 0., 0.], 1.));
    assert!(m.observe(6, [f64::INFINITY; 3], [0.; 3], 2., "km").is_err());
    assert!(m.observe(6, [0.; 3], [0.; 3], -1., "km").is_err());
}

#[test]
fn pinned_replay_preserves_failed_measurements_and_rejects_edits() {
    let dir = std::env::temp_dir().join(format!("stkcraft-comparison-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (p, s, o, f, r) = (path("project"), path("spec"), path("oem"), path("plan"), path("report"));
    let raw = OEM.replace("4.741887409", "4.641887409");
    fs::write(&p, project("sgp4", 360)).unwrap();
    fs::write(&s, serde_json::to_vec(&spec()).unwrap()).unwrap();
    fs::write(&o, &raw).unwrap();
    let args = ["plan".into(), p.clone(), s, f.clone()];
    run(&args).unwrap();
    assert!(run(&args).is_err());
    assert!(run(&[]).is_err());
    let mut measure = vec!["measure".into(), p.clone(), f.clone(), sha(&fs::read(&f).unwrap()), o.clone(), sha(raw.as_bytes()), r.clone()];
    assert!(run(&measure).unwrap_err().to_string().contains("strict limit"));
    let data = fs::read(&r).unwrap();
    let report: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(report["failedSamples"], 1);
    assert_eq!(report["worstVelocityNode"], 1);
    assert_eq!(report["rows"][1]["positionPass"], true);
    assert_eq!(report["rows"][1]["velocityPass"], false);
    measure[0] = "verify".into();
    measure.push(sha(&data));
    assert!(run(&measure).unwrap_err().to_string().contains("strict limit"));
    fs::write(&r, b"{}").unwrap();
    measure[7] = sha(b"{}");
    assert!(run(&measure).unwrap_err().to_string().contains("does not reproduce"));
    fs::remove_file(&r).unwrap();
    measure.truncate(7);
    measure[0] = "measure".into();
    fs::write(&o, OEM).unwrap();
    assert!(run(&measure).unwrap_err().to_string().contains("SHA-256"));
    measure[5] = sha(OEM.as_bytes());
    run(&measure).unwrap();
    measure[0] = "verify".into();
    measure.push(sha(&fs::read(&r).unwrap()));
    run(&measure).unwrap();
    let mut changed = fs::read(&p).unwrap();
    changed.push(b' ');
    fs::write(&p, changed).unwrap();
    assert!(run(&measure).unwrap_err().to_string().contains("project, plan"));
    assert!(input(&o, 1, None).is_err());
    fs::remove_dir_all(dir).unwrap();
}

// The reference values at intermediate points are deliberately generated by
// the mission service. Test seven full days of coverage and missing-node
// detection only. Never use this round trip as an accuracy measurement.
#[test]
fn full_week_rechecks_every_hour_and_rejects_a_missing_middle_node() {
    for model in ["sgp4", "j2"] {
        let case = Case::new(&project(model, 10080), Spec { propagator: model.into(), step_seconds: 3600, ..spec() }).unwrap();
        let mut doc = ccsds::parse_oem(OEM).unwrap();
        let segment = &mut doc.segments[0];
        segment.states.clear();
        for (epoch, minutes) in &case.grid {
            let row = case.engine.mission_state(&case.name, case.frame, *minutes).unwrap();
            let (p, v) = (row.position, row.velocity);
            segment.states.push(ccsds::StateVector {
                epoch: epoch.to_utc().unwrap().format("%Y-%m-%dT%H:%M:%S%.9f").to_string(),
                position: [p.x, p.y, p.z],
                velocity: [v.x, v.y, v.z],
            });
        }
        segment.stop_time = segment.states.last().unwrap().epoch.clone();
        segment.accelerations.resize(segment.states.len(), None);
        let (report, pass) = case.measure(ccsds::write_oem(&doc).as_bytes()).unwrap();
        assert!(pass);
        assert_eq!(serde_json::from_slice::<Value>(&report).unwrap()["samples"], 169);
        doc.segments[0].states.remove(84);
        doc.segments[0].accelerations.pop();
        assert!(case.measure(ccsds::write_oem(&doc).as_bytes()).is_err());
    }
}

#[test]
fn tai_reference_and_declared_versions_do_not_authenticate_source() {
    let p = project("sgp4", 360);
    let case = Case::new(&p, Spec { reference: "stk-11.0.0".into(), time_system: "TAI".into(), ..spec() }).unwrap();
    let raw = OEM.replace("UTC", "TAI").replace("50:19.733568", "50:51.733568");
    let (report, pass) = case.measure(raw.as_bytes()).unwrap();
    let doc: Value = serde_json::from_slice(&report).unwrap();
    assert!(pass);
    assert_eq!(doc["referenceAuthenticated"], false);
    assert_eq!(doc["productParity"], "unverified");
    assert_eq!(doc["referenceDeclared"], "stk-11.0.0");
    let p13 = Case::new(&p, Spec { reference: "stk-13.1.0".into(), time_system: "TAI".into(), ..spec() }).unwrap();
    assert_ne!(case.plan, p13.plan);
    let mut changed = raw.replace("7022.46529266", "7022.56529266");
    changed = changed.replace("4.741887409", "4.751887409");
    let (report, pass) = case.measure(changed.as_bytes()).unwrap();
    let doc: Value = serde_json::from_slice(&report).unwrap();
    assert!(!pass);
    assert_eq!(doc["failedSamples"], 2);
    assert_eq!(doc["worstPositionNode"], 0);
    assert_eq!(doc["worstVelocityNode"], 1);
}
