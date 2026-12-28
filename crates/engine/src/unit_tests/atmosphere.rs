use super::*;
use AtmosphereError as Error;
use chrono::Datelike;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use stkcraft_modules::atmosphere::{CAPABILITIES, NRL_TOOL, WORKFLOW};

fn sample(integrator: &str) -> (Engine, String) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    engine
        .execute(
            "propagator.set",
            &json!({"name":name, "propagator":"hpop", "gravityDegree":0, "drag":true,
        "stepSeconds":10., "integrator":integrator}),
        )
        .unwrap();
    let scene = engine.scenario.as_mut().unwrap();
    let epoch = tle_epoch_tai(scene.satellites[0].orbit_source.tle().unwrap()).unwrap();
    let span = stkcraft_time::TimeSpan::from_seconds_f64(60.).unwrap();
    scene.epoch = epoch;
    scene.start = epoch.checked_sub(span).unwrap();
    scene.stop = epoch.checked_add(span).unwrap();
    scene.set_constant_eop(stkcraft_frames::Eop::default()).unwrap();
    (engine, name)
}

fn service(pin: [u8; 32]) -> SpaceEnv {
    let workflow =
        json!({"structuredContent":{"status":"ok","library_version":VERSION,"skill_name":"spacelibre-spaceenv","skill_markdown":"fixture"}});
    let caps = json!({"structuredContent":{"status":"ok","library_version":VERSION,"available_tools":[WORKFLOW,CAPABILITIES,NRL_TOOL]}});
    SpaceEnv::discover(Model::Nrlmsise00, pin, &workflow, &caps).unwrap()
}

fn trial<'a>(revision: &'a SceneRevision, target: &'a StateIdentity, minutes: f64) -> Experiment<'a> {
    Experiment { revision, target, minutes, service: service([1; 32]), max_samples: 32, allow_predicted_drivers: false, replay_sha256: None }
}

// Synthetic samples isolate protocol behavior. Never used as observations.
#[derive(Default)]
struct Host {
    requests: Vec<Value>,
    deny: Option<u32>,
    predicted: bool,
    bad_source: bool,
    wrong_stage: bool,
    missing: bool,
    unavailable: bool,
    malformed: bool,
    changed: bool,
}

struct Grant(Option<Value>);

impl SpaceEnvPermit for Grant {
    fn call(self, request: &DensityRequest) -> Option<Value> {
        assert_eq!(request.tool(), NRL_TOOL);
        self.0
    }
}

impl SpaceEnvHost for Host {
    type Permit = Grant;

    fn forcing(&mut self, model: Model, mut stage: Stage) -> Option<Forcing> {
        assert_eq!(model, Model::Nrlmsise00);
        if self.wrong_stage {
            stage.height_m += 1.;
        }
        let drivers =
            Drivers::Nrlmsise00(Activity { daily_f107_sfu: 150., mean81_f107_sfu: 150., ap: Ap::Daily(4.), local_apparent_solar_time_hours: 16. });
        (!self.missing).then_some(Forcing {
            stage,
            drivers,
            predicted: self.predicted,
            source_sha256: if self.bad_source { [0; 32] } else { Sha256::digest(b"synthetic").into() },
        })
    }

    fn authorize(&mut self, review: Review<'_>) -> Option<Grant> {
        if Some(review.ordinal) == self.deny {
            return None;
        }
        let args = review.request.arguments();
        assert_eq!(review.forcing.stage.height_m, args["altitude_m"].as_f64().unwrap());
        assert!(review.revision.eop.is_some());
        self.requests.push(args.clone());
        let mut response = json!({"structuredContent":{"status":"ok","library_version":VERSION,"model":"NRLMSISE00","explicit_input":args,
            "density_kg_m3":1e-12,"effective_density_kg_m3":if self.changed {3e-12} else {2e-12}}});
        if self.malformed {
            response["structuredContent"]["effective_density_kg_m3"] = Value::Null;
        }
        Some(Grant((!self.unavailable).then_some(response)))
    }
}

#[test]
fn stages_are_distinct_ordered_and_bound_to_the_input_and_replay() {
    for (integrator, count) in [("rk4", 4), ("rkf45", 6)] {
        let (engine, name) = sample(integrator);
        let revision = engine.scene_revision().unwrap();
        for minutes in [10. / 60., -10. / 60.] {
            let target = engine.scenario.as_ref().unwrap().state_identity(&name, minutes).unwrap();
            let experiment = trial(&revision, &target, minutes);
            let mut host = Host::default();
            let run = engine.hpop_with_spaceenv(experiment, &mut host).unwrap();
            assert_eq!(run.samples, count);
            assert_eq!(run.epoch_tai, target.epoch_tai);
            assert!(!run.predicted_drivers && !run.predicted_eop);
            assert_eq!(host.requests.len(), count as usize);
            let utc = engine.scenario.as_ref().unwrap().epoch.to_utc().unwrap();
            assert_eq!(host.requests[0]["day_of_year"], utc.ordinal());
            if integrator == "rk4" {
                assert_eq!(host.requests[1]["utc_seconds"], host.requests[2]["utc_seconds"]);
                assert_ne!(host.requests[1]["altitude_m"], host.requests[2]["altitude_m"]);
                let span = host.requests[3]["utc_seconds"].as_f64().unwrap() - host.requests[0]["utc_seconds"].as_f64().unwrap();
                assert!((span - minutes * 60.).abs() < 1e-9);
            }
            let replay = Experiment { replay_sha256: Some(run.replay_sha256), ..experiment };
            assert_eq!(engine.hpop_with_spaceenv(replay, &mut Host::default()).unwrap(), run);
            assert_eq!(run.provider_sha256, [1; 32]);
            let other = service([2; 32]);
            assert_eq!(engine.hpop_with_spaceenv(Experiment { service: other, ..replay }, &mut Host::default()), Err(Error::Replay));
            host.changed = true;
            assert_eq!(engine.hpop_with_spaceenv(replay, &mut host), Err(Error::Replay));
            assert_eq!(engine.scene_revision().as_ref(), Some(&revision));
        }
    }
}

#[test]
fn no_silent_fallback_or_calls_beyond_consent() {
    let (engine, name) = sample("rk4");
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity(&name, 0.1).unwrap();
    let experiment = trial(&revision, &target, 0.1);
    for (mut host, error, calls) in [
        (Host { missing: true, ..Default::default() }, Error::Drivers, 0),
        (Host { wrong_stage: true, ..Default::default() }, Error::Drivers, 0),
        (Host { bad_source: true, ..Default::default() }, Error::Drivers, 0),
        (Host { predicted: true, ..Default::default() }, Error::Drivers, 0),
        (Host { deny: Some(2), ..Default::default() }, Error::Denied, 2),
        (Host { unavailable: true, ..Default::default() }, Error::Unavailable, 1),
        (Host { malformed: true, ..Default::default() }, Error::Unavailable, 1),
    ] {
        assert_eq!(engine.hpop_with_spaceenv(experiment, &mut host), Err(error));
        assert_eq!(host.requests.len(), calls);
    }
    let mut host = Host::default();
    assert_eq!(engine.hpop_with_spaceenv(Experiment { max_samples: 1, ..experiment }, &mut host), Err(Error::Budget));
    assert_eq!(host.requests.len(), 1);
    host.predicted = true;
    assert!(engine.hpop_with_spaceenv(Experiment { allow_predicted_drivers: true, ..experiment }, &mut host).unwrap().predicted_drivers);
}

#[test]
fn stale_sources_missing_orientation_and_unknown_commands_are_rejected() {
    let (mut engine, name) = sample("rk4");
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity(&name, 0.1).unwrap();
    let experiment = trial(&revision, &target, 0.1);
    let mut host = Host::default();
    assert!(engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop","drag":true,"dragModel":"NRLMSISE00"})).is_err());
    let scene = engine.scenario.as_mut().unwrap();
    if let OrbitSource::Tle { tle, .. } = &mut scene.satellites[0].orbit_source {
        tle.mean_motion_rev_day += 0.01;
    }
    assert_eq!(engine.hpop_with_spaceenv(experiment, &mut host), Err(Error::Stale));
    let scene = engine.scenario.as_mut().unwrap();
    scene.eop = None;
    let next = scene.state_identity(&name, 0.1).unwrap();
    assert_eq!(engine.hpop_with_spaceenv(experiment, &mut host), Err(Error::Stale));
    let revision = engine.scene_revision().unwrap();
    assert_eq!(engine.hpop_with_spaceenv(trial(&revision, &next, 0.1), &mut host), Err(Error::Orientation));
    assert!(host.requests.is_empty());
}

#[test]
fn refused_rkf45_steps_are_included_in_consent_and_budget() {
    let (mut engine, name) = sample("rkf45");
    engine
        .execute(
            "propagator.set",
            &json!({"name":name,"propagator":"hpop","drag":true,"gravityDegree":0,
        "stepSeconds":60.,"integrator":"rkf45","relTol":1e-13}),
        )
        .unwrap();
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity(&name, 1.).unwrap();
    let experiment = trial(&revision, &target, 1.);
    let mut host = Host::default();
    assert_eq!(engine.hpop_with_spaceenv(Experiment { max_samples: 7, ..experiment }, &mut host), Err(Error::Budget));
    assert_eq!(host.requests.len(), 7);
    // A retry begins at the same position and time. No reuse of the first grant.
    assert_eq!(host.requests[0], host.requests[6]);
    let mut host = Host { deny: Some(6), ..Default::default() };
    assert_eq!(engine.hpop_with_spaceenv(experiment, &mut host), Err(Error::Denied));
    assert_eq!(host.requests.len(), 6);
}

#[test]
fn inserted_utc_second_cannot_be_folded_into_a_density_request() {
    let (mut engine, name) = sample("rk4");
    let scene = engine.scenario.as_mut().unwrap();
    if let OrbitSource::Tle { tle, .. } = &mut scene.satellites[0].orbit_source {
        tle.epoch_year = 2016;
        tle.epoch_day = 366. + 86399.25 / 86400.;
        scene.epoch = tle_epoch_tai(tle).unwrap();
    }
    scene.start = scene.epoch;
    scene.stop = scene.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(5.).unwrap()).unwrap();
    let minutes = 2. / 60.;
    let target = scene.state_identity(&name, minutes).unwrap();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host::default();
    assert_eq!(engine.hpop_with_spaceenv(trial(&revision, &target, minutes), &mut host), Err(Error::Domain));
    assert_eq!(host.requests.len(), 1);
    assert_eq!(host.requests[0]["day_of_year"], 366);
    assert!((host.requests[0]["utc_seconds"].as_f64().unwrap() - 86399.25).abs() < 1e-6);
}

#[test]
fn stage_diagnostics_are_opt_in_and_cover_both_paths() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let (engine, name) = sample("rk4");
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity(&name, 0.1).unwrap();
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    let experiment = trial(&revision, &target, 0.1);
    engine.hpop_with_spaceenv(experiment, &mut Host::default()).unwrap();
    assert_eq!(engine.hpop_with_spaceenv(experiment, &mut Host { malformed: true, ..Default::default() }), Err(Error::Unavailable));
    // Disconnect before assertions. A failing assertion must not re-enter
    // a poisoned capture lock when the engine is dropped.
    drop(guard);
    let logs = sink.0.lock().unwrap();
    for function in [
        "engine::Engine::hpop_with_spaceenv",
        "astro::propagate_hpop_from_sources",
        "astro::drag_teme",
        "astro::hpop_accel",
        "astro::rk4_step",
        "astro::hpop_state",
        "modules::atmosphere::DensityRequest::density_kg_m3",
    ] {
        let calls = logs.iter().filter(|entry| entry["function"] == function).collect::<Vec<_>>();
        assert!(calls.iter().any(|e| e["error"].is_null() || e["error"] == false), "{function}");
        assert!(calls.iter().any(|e| e["error"].is_string() || e["error"] == true), "{function}");
    }
}

#[test]
fn harmonic_gravity_binds_external_drag_replay() {
    let (mut engine, name) = sample("rk4");
    let mut previous = None;
    for degree in [4, 8] {
        engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop","gravityDegree":degree,"drag":true,"stepSeconds":10.})).unwrap();
        let revision = engine.scene_revision().unwrap();
        let target = engine.require_scenario().unwrap().state_identity(&name, 0.1).unwrap();
        let experiment = trial(&revision, &target, 0.1);
        let result = engine.hpop_with_spaceenv(experiment, &mut Host::default()).unwrap();
        let replay = Experiment { replay_sha256: Some(result.replay_sha256), ..experiment };
        assert_eq!(engine.hpop_with_spaceenv(replay, &mut Host::default()).unwrap(), result);
        if let Some(old) = previous {
            assert_eq!(engine.hpop_with_spaceenv(Experiment { replay_sha256: Some(old), ..experiment }, &mut Host::default()), Err(Error::Replay));
        }
        previous = Some(result.replay_sha256);
    }
}

#[test]
fn missing_lunisolar_kernels_prevent_external_disclosure() {
    let (mut engine, name) = sample("rk4");
    engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop","drag":true,"srp":true})).unwrap();
    let revision = engine.scene_revision().unwrap();
    let target = engine.require_scenario().unwrap().state_identity(&name, 0.1).unwrap();
    let mut host = Host::default();
    assert_eq!(engine.hpop_with_spaceenv(trial(&revision, &target, 0.1), &mut host), Err(Error::Orbit));
    assert!(host.requests.is_empty());
}

#[test]
fn plain_drag_identifies_the_unverified_density_for_every_degree() {
    let (mut engine, name) = sample("rk4");
    let catalog = crate::modules::catalog();
    let profile = &catalog["environment"]["drag"]["legacyProfile"];
    assert_eq!(profile["status"], "unverified");
    for degree in [0, 2, 4, 8] {
        engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop","gravityDegree":degree,"drag":true})).unwrap();
        let state = engine.execute("object.state", &json!({"name":name,"minutes":0.1,"frame":"teme"})).unwrap();
        let row = &state["stateContext"]["sources"][0];
        assert_eq!(row["dragDensityModel"], *profile);
        assert_eq!(row["dragFrameModel"], stkcraft_astro::HpopConfig::DRAG_FRAME_MODEL);
        let identity = engine.scenario.as_ref().unwrap().state_identity(&name, 0.1).unwrap();
        use crate::modules::{atmosphere::LEGACY_ID, propagation::egm96};
        let field = (degree >= 4).then_some((egm96::MODEL_ID, egm96::SUBSET_SHA256));
        let expected = serde_json::to_vec(&(&identity.inputs, field, (stkcraft_astro::HpopConfig::DRAG_FRAME_MODEL, LEGACY_ID))).unwrap();
        assert_eq!(row["inputSha256"], format!("{:x}", Sha256::digest(expected)));
        engine.execute("propagator.set", &json!({"name":name,"propagator":"hpop","gravityDegree":degree,"drag":false})).unwrap();
        let other = engine.execute("object.state", &json!({"name":name,"minutes":0.1,"frame":"teme"})).unwrap();
        assert!(other["stateContext"]["sources"][0].get("dragDensityModel").is_none());
    }
}

#[test]
fn gfz_solar_angle_is_stage_scoped_and_greenwich_noon_is_twelve() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    use std::f64::consts::{FRAC_PI_2, PI};
    let tai = stkcraft_time::Epoch::from_iso_utc("2024-01-01T12:00:00Z").unwrap();
    let day = tai.to_utc().unwrap().date_naive();
    let stamp = |i| (day + chrono::TimeDelta::days(i)).format("%Y-%m-%dT00:00:00Z").to_string();
    let meta = json!({"source":"GFZ Potsdam","license":"CC BY 4.0"});
    let f = json!({"meta":meta,"datetime":(-40..=40).map(stamp).collect::<Vec<_>>(),"Fobs":vec![150;81]}).to_string();
    let d = json!({"meta":meta,"datetime":[stamp(0)],"Ap":[4],"Apstatus":["def"]}).to_string();
    fn pin(s: &str) -> PinnedJson<'_> {
        PinnedJson { bytes: s.as_bytes(), sha256: Sha256::digest(s.as_bytes()).into() }
    }
    let archive = GfzArchive::open(pin(&f), pin(&d), None).unwrap();
    let point = Stage { epoch_tai: tai, latitude_rad: 0., longitude_rad: 0., height_m: 400000. };
    let sun = ApparentSun { epoch_tai: tai, greenwich_hour_angle_rad: 0., source_sha256: [1; 32], predicted: true };
    let trace = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(trace.clone());
    for (west, east, hours) in [(0., 0., 12.), (0., FRAC_PI_2, 18.), (FRAC_PI_2, 0., 18.), (0., -FRAC_PI_2, 6.), (0., PI, 0.), (0., -PI, 0.)] {
        let stage = Stage { longitude_rad: east, ..point };
        let forcing = stage.gfz_forcing(&archive, ApMode::Daily, ApparentSun { greenwich_hour_angle_rad: west, ..sun }).unwrap();
        assert!(forcing.predicted);
        assert_eq!(forcing.stage, stage);
        assert!(matches!(forcing.drivers,Drivers::Nrlmsise00(a) if a.local_apparent_solar_time_hours==hours));
    }
    let other = tai.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(1.).unwrap()).unwrap();
    for invalid in [
        ApparentSun { epoch_tai: other, ..sun },
        ApparentSun { greenwich_hour_angle_rad: f64::NAN, ..sun },
        ApparentSun { source_sha256: [0; 32], ..sun },
    ] {
        assert!(matches!(point.gfz_forcing(&archive, ApMode::Daily, invalid), Err(WeatherError::SolarTime)));
    }
    for invalid in [Stage { latitude_rad: FRAC_PI_2, ..point }, Stage { longitude_rad: f64::INFINITY, ..point }, Stage { height_m: -1., ..point }] {
        assert!(invalid.gfz_forcing(&archive, ApMode::Daily, sun).is_err());
    }
    crate::modules::atmosphere::legacy_profile();
    drop(guard);
    let logs = trace.0.lock().unwrap();
    let called = |entry: &&Value| entry["function"] == "engine::Stage::gfz_forcing";
    assert!(logs.iter().filter(called).any(|v| v["error"].is_null() && v["output"]["predicted"] == true));
    assert!(logs.iter().filter(called).any(|v| v["error"].is_string()));
    assert!(logs.iter().any(|v| v["function"] == "modules::atmosphere::legacy_profile" && v["output"]["status"] == "unverified"));
}
