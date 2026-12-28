use super::*;
use EnvironmentError as Error;
use std::sync::{Arc, Mutex};
use stkcraft_modules::environment::{CAPABILITIES, FIELD_TOOL, SPECTRUM_TOOL, WORKFLOW};

// Synthetic protocol fixture, no physical reference values.
fn dataset() -> Dataset {
    let workflow = json!({"structuredContent":{"status":"ok","library_version":VERSION,"skill_name":"spacelibre-spaceenv","skill_markdown":"test"}});
    let sha256 = "a".repeat(64);
    let caps = json!({"structuredContent":{"status":"ok","library_version":VERSION,"available_tools":[WORKFLOW,CAPABILITIES,FIELD_TOOL,SPECTRUM_TOOL],
        "coefficient_inputs":[{"id":"cof","model":"IGRF00","format":"IgfrCof","bytes":1234,"sha256":sha256,
            "validity_decimal_year":[1900.,2030.],"geodetic_height_range_km":[-1.,600.]}],"radiation_inputs":[]}});
    let selection = Selection { product: Product::Igrf, id: "cof", sha256: &sha256 };
    assert!(Dataset::discover([0; 32], selection, &workflow, &caps).is_none());
    Dataset::discover([1; 32], selection, &workflow, &caps).unwrap()
}

struct Permit(bool);
impl SpaceEnvPermit<RegisteredRequest> for Permit {
    fn call(self, request: &RegisteredRequest) -> Option<Value> {
        assert_eq!(request.tool(), FIELD_TOOL);
        let args = request.arguments();
        assert_eq!(args.as_object().unwrap().len(), 5);
        Some(json!({"structuredContent":{"status":"ok","library_version":VERSION,"input":request.dataset().registration(),
            "model_kind":"internal_only","frame":"geodetic NED","decimal_year":args["decimal_year"],
            "position":{"ellipsoid":"WGS84","latitude_deg":args["latitude_deg"],"longitude_deg":args["longitude_deg"],"height_km":args["height_km"]},
            "field_t":[3e-6,4e-6,0.],"field_nt":[3000.,4000.,0.],"total_t":if self.0 {5e-6} else {6e-6}}}))
    }
}

fn site() -> Engine {
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"local-only"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2025-01-01T00:00:00Z","startMinutes":0.,"stopMinutes":1440.})).unwrap();
    engine.execute("object.create.facility", &json!({"name":"never-transmit","lat":0.,"lon":120.,"height":100.,"body":"earth"})).unwrap();
    engine
}

#[test]
fn uses_stored_coordinates_and_a_single_local_permit() {
    let mut engine = site();
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity("never-transmit", 0.).unwrap();
    let sample = Sample::Magnetic { target: &target, minutes: 0. };
    let data = dataset();
    let mut calls = 0;
    let run = engine
        .sample_spaceenv(&revision, &data, sample, |review| {
            calls += 1;
            assert_eq!(review.revision, &revision);
            assert_eq!(review.request.dataset(), &data);
            assert_eq!(review.request.dataset().field_echo(), FieldEcho::Exact);
            assert_eq!(
                review.request.arguments(),
                &json!({"coefficient_id":"cof","latitude_deg":0.,"longitude_deg":120.,"height_km":100.,"decimal_year":2025.})
            );
            Some(Permit(true))
        })
        .unwrap();
    assert_eq!(calls, 1);
    let subpoint = engine.execute("object.subpoint", &json!({"name":"never-transmit","minutes":0.})).unwrap();
    assert!(
        matches!(run.evidence,Evidence::Magnetic{epoch_tai,state_context,..} if epoch_tai==target.epoch_tai && state_context==subpoint["stateContext"])
    );
    assert_eq!(engine.scene_revision(), Some(revision.clone()));
    assert_eq!(engine.sample_spaceenv(&revision, &data, sample, |_| None::<Permit>), Err(Error::Denied));
    engine.execute("scenario.set", &json!({"startMinutes":0.,"stopMinutes":60.})).unwrap();
    assert_eq!(engine.sample_spaceenv(&revision, &data, sample, |_| Some(Permit(true))), Err(Error::Stale));
}

#[test]
fn stale_sites_undefined_north_missing_provenance_and_wrong_model_stop_before_review() {
    let mut engine = site();
    let revision = engine.scene_revision().unwrap();
    let scene = engine.scenario.as_mut().unwrap();
    let target = scene.state_identity("never-transmit", 0.).unwrap();
    scene.facilities[0].lat_deg = 90.;
    let polar = scene.state_identity("never-transmit", 0.).unwrap();
    let data = dataset();
    let mut reviews = 0;
    let mut audit = |_: Review<'_>| {
        reviews += 1;
        Some(Permit(true))
    };
    let spectrum =
        |source_sha256| Sample::Spectrum { source_sha256, native_l: 2., native_b_over_b0: 1., energies_mev: &[1.], kind: SpectrumKind::Integral };
    assert_eq!(engine.sample_spaceenv(&revision, &data, Sample::Magnetic { target: &target, minutes: 0. }, &mut audit), Err(Error::Stale));
    assert_eq!(engine.sample_spaceenv(&revision, &data, Sample::Magnetic { target: &polar, minutes: 0. }, &mut audit), Err(Error::State));
    assert_eq!(engine.sample_spaceenv(&revision, &data, spectrum([0; 32]), &mut audit), Err(Error::Source));
    assert_eq!(engine.sample_spaceenv(&revision, &data, spectrum([2; 32]), &mut audit), Err(Error::Domain));
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let scene = engine.scenario.as_mut().unwrap();
    scene.eop = None;
    let satellite = scene.state_identity(&scene.satellites[0].name, 0.).unwrap();
    let revision = engine.scene_revision().unwrap();
    assert_eq!(engine.sample_spaceenv(&revision, &data, Sample::Magnetic { target: &satellite, minutes: 0. }, &mut audit), Err(Error::State));
    assert_eq!(reviews, 0);
}

#[test]
fn local_traces_capture_failures_and_results_without_project_names() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, v: Value) {
            self.0.lock().unwrap().push(v);
        }
    }
    let engine = site();
    let revision = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity("never-transmit", 0.).unwrap();
    let sink = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let data = dataset();
    let sample = Sample::Magnetic { target: &target, minutes: 0. };
    engine.sample_spaceenv(&revision, &data, sample, |_| Some(Permit(true))).unwrap();
    assert_eq!(engine.sample_spaceenv(&revision, &data, sample, |_| Some(Permit(false))), Err(Error::Unavailable));
    assert!(engine.geodetic_point("never-transmit", f64::NAN).is_err());
    assert!(Epoch::from_iso_utc("2016-12-31T23:59:60Z").unwrap().model_utc().is_err());
    assert!(data.request(Input::Field { decimal_year: 2500., latitude_deg: 0., longitude_deg: 0., height_km: 0. }).is_none());
    let logs = sink.0.lock().unwrap();
    for name in [
        "time::Epoch::model_utc",
        "engine::Engine::geodetic_point",
        "engine::Engine::sample_spaceenv",
        "modules::environment::discover",
        "modules::environment::Dataset::discover",
        "modules::environment::Dataset::request",
        "modules::environment::RegisteredRequest::model_output",
    ] {
        let rows = logs.iter().filter(|row| row["function"] == name).collect::<Vec<_>>();
        assert!(rows.iter().any(|r| r["error"].is_null() || r["error"] == false), "{name}");
        assert!(rows.iter().any(|r| r["error"].is_string() || r["error"] == true), "{name}");
        assert!(!format!("{rows:?}").contains("never-transmit"));
    }
}
