use crate::safety::*;
use crate::{Engine, Frame};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use stkcraft_scenario::StateIdentity;

// These matrices are structural fixtures only, never measured orbital uncertainty.
fn sample() -> (Engine, [StateIdentity; 2]) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let scenario = engine.scenario.as_ref().unwrap();
    let identities = [0, 1].map(|i| scenario.state_identity(&scenario.satellites[i].name, 0.).unwrap());
    (engine, identities)
}

fn inputs(states: &[StateIdentity; 2]) -> [CovarianceInput<'_>; 2] {
    std::array::from_fn(|i| {
        let mut matrix = [[Some(0.); 6]; 6];
        for (r, row) in matrix.iter_mut().enumerate() {
            row[r] = Some(123.625 + i as f64);
        }
        CovarianceInput { state: &states[i], frame: Frame::Icrf, matrix }
    })
}

#[derive(Default)]
struct Host {
    grants: [bool; 2],
    reviews: usize,
    unavailable: bool,
    calls: Arc<Mutex<Vec<EarthIcrfPair>>>,
}

struct Permit {
    calls: Arc<Mutex<Vec<EarthIcrfPair>>>,
    unavailable: bool,
}

impl SpaceSafetyHost for Host {
    type Permit = Permit;

    fn authorize_pair(&mut self, review: Review<'_>) -> Option<Permit> {
        self.reviews += 1;
        assert_eq!(review.recipient, "spacesafety");
        if review.object_ids != [1, 2] || review.pair.objects[1].covariance_lower[20] != 124.625 || !self.grants.into_iter().all(|ok| ok) {
            return None;
        }
        Some(Permit { calls: self.calls.clone(), unavailable: self.unavailable })
    }
}

impl SpaceSafetyPermit for Permit {
    fn deliver(self, pair: EarthIcrfPair) -> Result<(), Unavailable> {
        self.calls.lock().unwrap().push(pair);
        if self.unavailable { Err(Unavailable) } else { Ok(()) }
    }
}

#[test]
fn safety_authorization_is_for_one_exact_pair_and_is_never_cached_or_retried() {
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host::default();
    for grants in [[false, false], [true, false], [false, true]] {
        host.grants = grants;
        assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host), Err(HandoffError::Denied));
    }
    host.grants = [true, true];
    let mut reversed = inputs(&ids);
    reversed.reverse();
    assert_eq!(engine.handoff_spacesafety(&revision, 0., reversed, &mut host), Err(HandoffError::Denied));
    let mut changed = inputs(&ids);
    changed[1].matrix[5][5] = Some(1.);
    assert_eq!(engine.handoff_spacesafety(&revision, 0., changed, &mut host), Err(HandoffError::Denied));
    assert!(host.calls.lock().unwrap().is_empty());
    engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host).unwrap();
    host.grants = [false, false];
    assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host), Err(HandoffError::Denied));
    host.grants = [true, true];
    host.unavailable = true;
    assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host), Err(HandoffError::Unavailable));
    assert_eq!(host.reviews, 8);
    let calls = host.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    let EarthIcrfPair { epoch_tai, objects } = &calls[0];
    assert_eq!(*epoch_tai, ids[0].epoch_tai.parts().unwrap());
    for (i, EarthIcrfObject { position_km, velocity_km_per_tai_s, covariance_lower }) in objects.iter().enumerate() {
        let name = &engine.scenario.as_ref().unwrap().satellites[i].name;
        let state = engine.mission_state(name, Frame::Icrf, 0.).unwrap();
        assert_eq!(*position_km, [state.position.x, state.position.y, state.position.z]);
        assert_eq!(*velocity_km_per_tai_s, [state.velocity.x, state.velocity.y, state.velocity.z]);
        assert_eq!(covariance_lower[0], 123.625 + i as f64);
        assert_eq!(covariance_lower[20], covariance_lower[0]);
        assert_eq!(covariance_lower[1], 0.);
    }
}

#[test]
fn safety_invalid_data_never_reaches_review_or_service() {
    let (engine, ids) = sample();
    let (other, mut foreign) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host { grants: [true, true], ..Default::default() };
    assert_eq!(other.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host), Err(HandoffError::Stale));
    assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&foreign), &mut host), Err(HandoffError::Mismatch));
    foreign = ids.clone();
    foreign[1].epoch_tai = engine.scenario.as_ref().unwrap().time_at(0.25).unwrap();
    assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&foreign), &mut host), Err(HandoffError::Mismatch));
    for time in [f64::NAN, f64::INFINITY, -1., 0.25] {
        assert!(engine.handoff_spacesafety(&revision, time, inputs(&ids), &mut host).is_err());
    }
    for which in 0..2 {
        for invalid in [None, Some(f64::NAN), Some(-1.)] {
            let mut pair = inputs(&ids);
            pair[which].matrix[1][1] = invalid;
            assert_eq!(engine.handoff_spacesafety(&revision, 0., pair, &mut host), Err(HandoffError::Covariance));
        }
        let mut pair = inputs(&ids);
        pair[which].frame = Frame::Teme;
        assert_eq!(engine.handoff_spacesafety(&revision, 0., pair, &mut host), Err(HandoffError::Mismatch));
    }
    let mut pair = inputs(&ids);
    pair[0].state = &ids[1];
    assert_eq!(engine.handoff_spacesafety(&revision, 0., pair, &mut host), Err(HandoffError::Mismatch));
    assert_eq!(host.reviews, 0);
    assert!(host.calls.lock().unwrap().is_empty());
}

#[test]
fn safety_rejects_indefinite_covariance_before_pair_review() {
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host { grants: [true, true], ..Default::default() };
    for which in 0..2 {
        let mut pair = inputs(&ids);
        // Every 2x2 principal minor is positive. The 3x3 block has negative
        // quadratic form along (1,1,1), despite positive diagonal entries.
        for i in [0, 2, 5] {
            for j in [0, 2, 5] {
                pair[which].matrix[i][j] = Some(if i == j { 1. } else { -0.75 });
            }
        }
        assert!(checked_covariance_entries(&pair[which].matrix).is_some());
        assert_eq!(engine.handoff_spacesafety(&revision, 0., pair, &mut host), Err(HandoffError::Covariance));
        let mut pair = inputs(&ids);
        pair[which].matrix[0][0] = Some(0.);
        pair[which].matrix[0][3] = None;
        pair[which].matrix[3][0] = Some(f64::from_bits(1));
        assert_eq!(engine.handoff_spacesafety(&revision, 0., pair, &mut host), Err(HandoffError::Covariance));
    }
    assert_eq!(host.reviews, 0);
    assert!(host.calls.lock().unwrap().is_empty());
}

#[test]
fn safety_accepts_singular_covariance_without_regularization() {
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host { grants: [true, true], ..Default::default() };
    let mut pair = inputs(&ids);
    let axis = [0., -1., 2., 0., 0.5, -3.];
    for (i, row) in pair[0].matrix.iter_mut().enumerate() {
        for (j, value) in row.iter_mut().enumerate() {
            *value = (j <= i).then_some(axis[i] * axis[j]);
        }
    }
    let expected = checked_covariance_entries(&pair[0].matrix).unwrap().map(f64::to_bits);
    engine.handoff_spacesafety(&revision, 0., pair, &mut host).unwrap();
    let calls = host.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].objects[0].covariance_lower.map(f64::to_bits), expected);
}

use sha2::{Digest, Sha256};
use stkcraft_formats::{
    ccsds::{Covariance, ExtraField, Opm, StateVector, write_opm},
    ndm_xml::write_opm_xml,
};

fn messages(engine: &Engine) -> [Opm; 2] {
    [0, 1].map(|i| {
        let name = &engine.require_scenario().unwrap().satellites[i].name;
        let state = engine.mission_state(name, Frame::Icrf, 0.).unwrap();
        let epoch = state.identity.epoch_tai.to_utc().unwrap().format("%Y-%m-%dT%H:%M:%S%.9fZ").to_string();
        let p = state.position;
        let v = state.velocity;
        let matrix = std::array::from_fn(|r| std::array::from_fn(|c| if c == r { 123.625 + i as f64 } else { 0. }));
        Opm {
            version: "3.0".into(),
            creation_date: epoch.clone(),
            originator: "SYNTHETIC_PRIVATE".into(),
            object_name: name.clone(),
            object_id: Some(format!("TEST-{i}")),
            center_name: "EARTH".into(),
            ref_frame: "ICRF".into(),
            time_system: "UTC".into(),
            state: StateVector { epoch, position: [p.x, p.y, p.z], velocity: [v.x, v.y, v.z] },
            covariance: Some(Covariance { matrix }),
            extra: vec![ExtraField { key: "COV_REF_FRAME".into(), value: "ICRF".into() }],
        }
    })
}

fn sources<'a>(ids: &'a [StateIdentity; 2], texts: &'a [String; 2], xml: [bool; 2]) -> [OpmInput<'a>; 2] {
    [0, 1].map(|i| OpmInput {
        state: &ids[i],
        expected_object_id: ["TEST-0", "TEST-1"][i],
        expected_sha256: Sha256::digest(&texts[i]).into(),
        message: if xml[i] { OpmMessage::Xml(&texts[i]) } else { OpmMessage::Kvn(&texts[i]) },
    })
}

#[test]
fn safety_opm_binds_both_original_messages_before_review() {
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let original = messages(&engine);
    for xml in [false, true] {
        let write = if xml { write_opm_xml } else { write_opm };
        let mut host = Host { grants: [true, true], ..Default::default() };
        for i in 0..2 {
            for case in 0..15 {
                let mut pair = original.clone();
                let m = &mut pair[i];
                match case {
                    0 => m.object_name.push('X'),
                    1 => m.object_id = None,
                    2 => m.object_id = Some("OTHER".into()),
                    3 => m.center_name = "MARS".into(),
                    4 => m.ref_frame = "TEME".into(),
                    5 => m.extra[0].value = "RTN".into(),
                    6 => m.state.epoch = m.state.epoch.replace(".000000000Z", ".000000001Z"),
                    7 => m.time_system = "TDB".into(),
                    8 => m.version = "2.0".into(),
                    9 => m.state.position[2] = m.state.position[2].next_up(),
                    10 => m.state.velocity[1] = m.state.velocity[1].next_down(),
                    11 => m.covariance = None,
                    12 => m.extra.push(ExtraField { key: "REF_FRAME_EPOCH".into(), value: m.state.epoch.clone() }),
                    13 => m.time_system = "UT1".into(),
                    _ => {
                        let a = &mut m.covariance.as_mut().unwrap().matrix;
                        a[1][0] = 300.;
                        a[0][1] = 300.;
                    }
                }
                let text = pair.each_ref().map(write);
                assert!(
                    engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&sources(&ids, &text, [xml; 2])), &mut host).is_err(),
                    "case {case} object {i} xml {xml}"
                );
            }
        }
        let text = original.each_ref().map(write);
        let mut bad = sources(&ids, &text, [xml; 2]);
        bad[0].expected_sha256[10] ^= 1;
        assert_eq!(engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&bad), &mut host), Err(HandoffError::Mismatch));
        let mut bad = sources(&ids, &text, [xml; 2]);
        bad[1].expected_object_id = bad[0].expected_object_id;
        assert!(engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&bad), &mut host).is_err());
        let (_, foreign) = sample();
        assert!(engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&sources(&foreign, &text, [xml; 2])), &mut host).is_err());
        assert_eq!(host.reviews, 0);
        assert!(host.calls.lock().unwrap().is_empty());
        engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&sources(&ids, &text, [xml; 2])), &mut host).unwrap();
        assert_eq!(host.reviews, 1);
        assert_eq!(host.calls.lock().unwrap().len(), 1);
    }
}

#[test]
fn safety_opm_requires_the_same_exact_instant_across_time_scales() {
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host { grants: [true, true], ..Default::default() };
    // Scenario::sample at UTC midnight. The time module's leap table gives
    // TAI-UTC = 37 s here. TT-TAI = 32.184 s and GPS-TAI = -19 s.
    for (system, epoch) in
        [("UTC", "2026-312T00:00:00Z"), ("TAI", "2026-11-08T00:00:37"), ("TT", "2026-11-08T00:01:09.184"), ("GPS", "2026-11-08T00:00:18")]
    {
        let mut pair = messages(&engine);
        pair[0].time_system = system.into();
        pair[0].state.epoch = epoch.into();
        let text = [write_opm(&pair[0]), write_opm_xml(&pair[1])];
        let good = sources(&ids, &text, [false, true]);
        engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(&good), &mut host).unwrap();
        assert_eq!(host.calls.lock().unwrap().last().unwrap().epoch_tai, ids[0].epoch_tai.parts().unwrap());
    }
    assert_eq!(host.reviews, 4);
}

#[test]
fn safety_opm_mixed_encodings_require_one_confirmation_and_trace_only_metadata() {
    #[derive(Default)]
    struct Sink(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Sink {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            if matches!(fields["function"].as_str(), Some("engine::safety::OpmInput::read_pinned" | "engine::Engine::handoff_spacesafety_pair")) {
                self.0.lock().unwrap().push(fields);
            }
        }
    }
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut original = messages(&engine);
    original[0].extra.clear();
    let text = [write_opm(&original[0]), write_opm_xml(&original[1])];
    let good = sources(&ids, &text, [false, true]);
    let mut host = Host::default();
    let sink = Arc::new(Sink::default());
    let _guard = stkcraft_trace::install(sink.clone());
    let run = |input: &[OpmInput; 2], host: &mut Host| engine.handoff_spacesafety_pair(&revision, 0., PairInput::Opm(input), host);
    let mut wrong = sources(&ids, &text, [false, true]);
    wrong[1].expected_sha256 = [0; 32];
    assert_eq!(run(&wrong, &mut host), Err(HandoffError::Mismatch));
    assert_eq!(host.reviews, 0);
    assert_eq!(run(&good, &mut host), Err(HandoffError::Denied));
    host.grants = [true, true];
    run(&good, &mut host).unwrap();
    assert_eq!(host.reviews, 2);
    assert_eq!(host.calls.lock().unwrap().len(), 1);
    let rows = sink.0.lock().unwrap();
    for key in ["engine::safety::OpmInput::read_pinned", "engine::Engine::handoff_spacesafety_pair"] {
        let mut both = [false; 2];
        for row in rows.iter().filter(|v| v["function"] == key) {
            both[usize::from(row["error"].is_null())] = true;
        }
        assert_eq!(both, [true, true]);
    }
    for sensitive in ["SYNTHETIC_PRIVATE", "TEST-0", "TEST-1", "123.625", "ISS", "position_km", "object_id"] {
        assert!(!format!("{rows:?}").contains(sensitive));
    }
}

#[test]
fn safety_debug_is_metadata_only() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            if fields["function"] == "engine::Engine::handoff_spacesafety" {
                self.0.lock().unwrap().push(fields);
            }
        }
    }
    let (engine, ids) = sample();
    let revision = engine.scene_revision().unwrap();
    let mut host = Host::default();
    let sink = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(sink.clone());
    assert_eq!(engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host), Err(HandoffError::Denied));
    host.grants = [true, true];
    engine.handoff_spacesafety(&revision, 0., inputs(&ids), &mut host).unwrap();
    let logs = sink.0.lock().unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0]["error"], "Denied");
    assert_eq!(logs[1]["output"]["delivered"], true);
    assert_eq!(logs[1]["input"]["frame"], "ICRF");
    for secret in ["ISS", "GPS", "123.625", "124.625", "object_id", "session", "revision", "position_km"] {
        assert!(!format!("{logs:?}").contains(secret));
    }
}
