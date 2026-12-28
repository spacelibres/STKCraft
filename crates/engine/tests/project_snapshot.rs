//! Reuse the public API from a separate Cargo consumer or run this integration
//! test with the local P2az project, pinned ISS encodings and daily EOP.
//! This checks replay compatibility. Both paths use the same science engine.
use serde_json::json;
use std::{env, path::PathBuf};
use stkcraft_engine::{Engine, ProjectOems, ProjectSources};
use stkcraft_frames::Frame;
use stkcraft_scenario::Scenario;

const XML: &str = "d520a15e974a8cc4b5ede06ff0fb8f51dc50002115e60d8841f75a12c42e5aad";
const KVN: &str = "ffc7214b2db8a0b8560c06094478f857a6eed5d98293e9993070e0b84c17c183";
const EOP: &str = "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961";

fn input(key: &str) -> Result<PathBuf, &'static str> {
    env::var_os(key).map(PathBuf::from).ok_or("missing source")
}

#[test]
#[ignore = "requires trusted STKCRAFT_P2AZ_DIR/europe.stkcraft, STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn native_and_detached_iss_states_match_for_one_day() -> Result<(), &'static str> {
    let file = input("STKCRAFT_P2AZ_DIR")?.join("europe.stkcraft");
    let eop = input("STKCRAFT_IERS_A")?;
    let oem = input("STKCRAFT_ISS_OEM_XML")?;

    // Only the trusted original goes through native scenario.load.
    let mut native = Engine::new();
    native.execute("scenario.load", &json!({"path":file})).map_err(|_| "native open")?;
    let mut copy = native.require_scenario().map_err(|_| "missing project")?.clone();
    assert_eq!(copy.daily_eop().ok_or("no EOP selection")?.0.sha256, EOP);
    assert!(copy.satellites.iter().any(|s| s.name == "ISS" && s.orbit_source.oem().is_some_and(|o| o.sha256 == XML)));
    native.execute("eop.load", &json!({"path":eop,"sha256":EOP})).map_err(|_| "daily EOP")?;
    assert!(copy.detach_source_paths().map_err(|_| "detach")?);
    let bytes = copy.to_json_bytes().map_err(|_| "save")?;
    let portable = Scenario::from_json_bytes(&bytes).map_err(|_| "restore")?;
    let session = Engine::from_project_snapshot(portable, Some(&oem), Some(&eop)).map_err(|_| "snapshot")?;
    assert!(session.require_scenario().map_err(|_| "session")?.to_json_bytes().map_err(|_| "resave")? == bytes);
    assert!(!session.can_undo());
    let mut opened = Engine::new();
    let info = opened.open_native_project(&file, Some(&eop)).map_err(|_| "startup")?;
    assert_eq!(info["canUndo"], false);
    assert_eq!(info, opened.execute("scenario.info", &json!({})).map_err(|_| "startup summary")?);
    compare_day(&opened, &session, "ISS")?;
    compare_day(&native, &session, "ISS")
}

fn compare_day(native: &Engine, session: &Engine, name: &str) -> Result<(), &'static str> {
    compare_minutes(native, session, name, 0..=1440)
}

fn compare_minutes(native: &Engine, session: &Engine, name: &str, minutes: impl IntoIterator<Item = i32>) -> Result<(), &'static str> {
    for minute in minutes {
        for fixed in [false, true] {
            let components = |engine: &Engine| {
                let t = f64::from(minute);
                let s = if fixed { engine.mission_state_body_fixed(name, t) } else { engine.mission_state(name, Frame::Icrf, t) }
                    .map_err(|_| "state unavailable")?;
                let v = [s.position.x, s.position.y, s.position.z, s.velocity.x, s.velocity.y, s.velocity.z];
                assert!(v.iter().all(|x| x.is_finite()));
                Ok::<_, &'static str>(v.map(f64::to_bits))
            };
            assert_eq!(components(native)?, components(session)?, "{name} elapsed TAI minutes {minute}, body fixed {fixed}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the archived ISS project, pinned XML, daily IERS, STKCRAFT_CIO_DIR and STKCRAFT_GM_PCK"]
fn replay_pinned_pck_and_cio_without_exporting_host_paths() -> Result<(), &'static str> {
    const GM: &str = "924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140";
    let file = input("STKCRAFT_P2AZ_DIR")?.join("europe.stkcraft");
    let eop = input("STKCRAFT_IERS_A")?;
    let oem = input("STKCRAFT_ISS_OEM_XML")?;
    let cio = input("STKCRAFT_CIO_DIR")?;
    let pck = input("STKCRAFT_GM_PCK")?;
    let mut native = Engine::new();
    native.execute("scenario.load", &json!({"path":file})).map_err(|_| "native open")?;
    native.bind_cio_directory(&cio).map_err(|_| "CIO tables")?;
    native
        .execute("eop.load", &json!({"path":eop,"sha256":EOP,"replace":true,"rotationModel":stkcraft_frames::CIO_MODEL}))
        .map_err(|_| "daily CIO")?;
    for body in [399, 301] {
        native
            .execute("kernel.bind_gm", &json!({"body":body,"path":pck,"sha256":GM,"dynamicalConvention":"barycentricTdbScaled"}))
            .map_err(|_| "DE440 body GM")?;
    }
    // Synthetic test orbit, independent of the measured ISS ephemeris.
    let epoch = native.require_scenario().map_err(|_| "scene")?.epoch.parts().map_err(|_| "epoch")?;
    native
        .execute(
            "object.create.satellite",
            &json!({"name":"TestElements","body":"earth","orbit":{
        "epochTai":epoch,"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":7000.0,
        "eccentricity":0.001,"inclinationDeg":51.6,"raanDeg":10.0,"argPerigeeDeg":20.0,"trueAnomalyDeg":30.0}}),
        )
        .map_err(|_| "elements")?;
    let mut scene = native.require_scenario().map_err(|_| "scene")?.clone();
    scene.detach_source_paths().map_err(|_| "detach")?;
    let open = |scene, dir: Option<&std::path::Path>| {
        ProjectSources { oems: ProjectOems::BySha256(&[(XML, &oem)]), eop: Some(&eop), gm_pcks: &[(GM, &pck)], cio_directory: dir }.open(scene)
    };
    assert!(open(scene.clone(), Some(&cio)).is_err(), "live daily data must be rejected");
    let bytes = scene.to_json_bytes().map_err(|_| "encode")?;
    let decode = || Scenario::from_json_bytes(&bytes).map_err(|_| "decode");
    let mut session = open(decode()?, Some(&cio)).map_err(|_| "restore")?;
    assert!(session.require_scenario().map_err(|_| "session")?.to_json_bytes().map_err(|_| "save")? == bytes);
    let status = session.execute("scenario.info", &json!({})).map_err(|_| "GM status")?;
    let bindings = status["gmBindings"].as_array().ok_or("body list")?;
    assert_eq!(bindings.len(), 2);
    assert!(bindings.iter().all(|v| v["status"].as_str().is_some_and(|s| s.starts_with("content matched;"))));
    let ep = json!({"minutes":0,"rotation":"mission"});
    let reference = native.execute("eop.at", &ep).map_err(|_| "native CIO")?;
    assert_eq!(reference["earthFixed"]["mission"]["model"], stkcraft_frames::CIO_MODEL);
    assert_eq!(session.execute("eop.at", &ep).map_err(|_| "session CIO")?, reference);
    compare_minutes(&native, &session, "ISS", [0, 1, 360, 720, 1080, 1440])?;
    // A verified DE440 constant does not supply the missing spatial scale.
    for engine in [&native, &session] {
        assert!(engine.mission_state("TestElements", Frame::Icrf, 0.0).is_err_and(|e| e.to_string().contains("TDB-scaled elements unavailable")));
    }
    for dir in [None, Some(pck.as_path())] {
        let mut missing = open(decode()?, dir).map_err(|_| "restore unbound")?;
        assert_eq!(missing.require_scenario().map_err(|_| "restored model")?.earth_rotation().model(), stkcraft_frames::CIO_MODEL);
        assert!(missing.execute("eop.at", &ep).is_err());
        assert!(missing.mission_state_body_fixed("ISS", 0.0).is_err());
        assert!(missing.mission_state("ISS", Frame::Icrf, 0.0).is_ok());
    }
    Ok(())
}

#[test]
#[ignore = "requires the archived ISS project, STKCRAFT_ISS_OEM_KVN, STKCRAFT_ISS_OEM_XML and STKCRAFT_IERS_A"]
fn two_iss_encodings_replay_against_their_own_native_states() -> Result<(), &'static str> {
    let file = input("STKCRAFT_P2AZ_DIR")?.join("europe.stkcraft");
    let kvn = input("STKCRAFT_ISS_OEM_KVN")?;
    let xml = input("STKCRAFT_ISS_OEM_XML")?;
    let eop = input("STKCRAFT_IERS_A")?;
    let mut native = Engine::new();
    native.execute("scenario.load", &json!({"path":file})).map_err(|_| "native open")?;
    // Two representations of the same vehicle, never an independent encounter pair.
    native
        .execute(
            "object.import.oem",
            &json!({"path":kvn,"name":"ISS-KVN","sha256":KVN,
        "missingInterpolation":{"method":"HERMITE","degree":3}}),
        )
        .map_err(|_| "KVN import")?;
    let mut detached = native.require_scenario().map_err(|_| "missing project")?.clone();
    assert_eq!(detached.daily_eop().ok_or("no EOP selection")?.0.sha256, EOP);
    native.execute("eop.load", &json!({"path":eop,"sha256":EOP})).map_err(|_| "daily EOP")?;
    detached.detach_source_paths().map_err(|_| "detach")?;
    let bytes = detached.to_json_bytes().map_err(|_| "serialize")?;
    let portable = Scenario::from_json_bytes(&bytes).map_err(|_| "restore")?;
    let files = [(KVN, kvn.as_path()), (XML, xml.as_path())];
    let mut session = Engine::from_project_sources(portable, ProjectOems::BySha256(&files), Some(&eop)).map_err(|_| "open")?;
    let verified = session.execute("oem.reverify", &json!({})).map_err(|_| "reverify")?;
    let rows = verified["sources"].as_array().ok_or("no source list")?;
    assert_eq!(rows.len(), 2);
    for (name, digest) in [("ISS", XML), ("ISS-KVN", KVN)] {
        assert!(rows.iter().any(|r| r["object"] == name && r["status"] == "verified" && r["sha256"] == digest));
        compare_day(&native, &session, name)?;
    }
    assert!(session.require_scenario().map_err(|_| "session")?.to_json_bytes().map_err(|_| "resave")? == bytes);
    Ok(())
}
