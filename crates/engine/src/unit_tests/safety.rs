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
