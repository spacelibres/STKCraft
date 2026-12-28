//! Bounded background PCK validation for the interactive view.

use std::sync::Arc;
use stkcraft_engine::{Engine, GmValidationKey, MissionSnapshot, ValidatedGm};

#[cfg(not(target_arch = "wasm32"))]
struct Worker {
    key: GmValidationKey,
    request_generation: u64,
    receiver: std::sync::mpsc::Receiver<ValidatedGm>,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use stkcraft_scenario::{BodyId, ElementFrame, OrbitElements, OrbitSource};

    #[test]
    fn refresh_discards_a_previous_worker_even_with_identical_binding() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        let scenario = engine.scenario.as_mut().unwrap();
        let satellite = scenario.satellites.first_mut().unwrap();
        satellite.body = BodyId::Mars;
        satellite.orbit_source = OrbitSource::Elements(OrbitElements {
            dynamical_convention: stkcraft_scenario::DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: scenario.epoch,
            frame: ElementFrame::Icrf,
            semi_major_axis_km: 4000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        });
        scenario
            .set_gm_binding(stkcraft_scenario::GmBinding {
                dynamical_convention: stkcraft_scenario::DynamicalConvention::BarycentricTdbScaled,
                naif_id: 499,
                path: "missing.tpc".into(),
                sha256: "0".repeat(64),
                variable: "BODY499_GM".into(),
                gm_bits: format!("{:016x}", 4000.0_f64.to_bits()),
                source_kind: "user-supplied".into(),
            })
            .unwrap();
        let task = engine.prepare_gm_validation().unwrap();
        let key = task.key().clone();
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let mut cache = GmValidationCache {
            key: Some(key.clone()),
            ready: None,
            request_generation: 1,
            worker: Some(Worker { key, request_generation: 1, receiver }),
            status: None,
        };
        cache.invalidate();
        sender.send(task.validate()).unwrap();
        cache.update(&mut engine, &egui::Context::default());
        assert!(cache.snapshot().is_none(), "the pre-refresh result must not be published");
    }

    #[test]
    fn changing_binding_outside_commands_invalidates_old_snapshot() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        let scenario = engine.scenario.as_mut().unwrap();
        scenario
            .set_gm_binding(stkcraft_scenario::GmBinding {
                dynamical_convention: stkcraft_scenario::DynamicalConvention::BarycentricTdbScaled,
                naif_id: 499,
                path: "missing.tpc".into(),
                sha256: "0".repeat(64),
                variable: "BODY499_GM".into(),
                gm_bits: format!("{:016x}", 4000.0_f64.to_bits()),
                source_kind: "user-supplied".into(),
            })
            .unwrap();
        let verified = engine.prepare_gm_validation().unwrap().validate();
        assert!(engine.mission_snapshot_from_validation(&verified).is_ok());
        engine.scenario.as_mut().unwrap().gm_bindings[0].gm_bits = format!("{:016x}", 5000.0_f64.to_bits());
        assert!(engine.mission_snapshot_from_validation(&verified).is_err());
    }
}

/// The mission snapshot the interactive views and the scene PNG export resolve states from.
pub enum VerifiedMission<'e> {
    /// No background verification result exists yet.
    None,
    /// A result exists but belongs to an earlier scenario, binding or kernel generation.
    Stale,
    Verified(MissionSnapshot<'e>),
}

impl<'e> VerifiedMission<'e> {
    /// Trace class of the outcome; carries no names or paths.
    pub fn class(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Stale => "stale",
            Self::Verified(_) => "verified",
        }
    }

    pub fn snapshot(self) -> Option<MissionSnapshot<'e>> {
        match self {
            Self::Verified(mission) => Some(mission),
            Self::None | Self::Stale => None,
        }
    }
}

#[derive(Default)]
pub struct GmValidationCache {
    key: Option<GmValidationKey>,
    ready: Option<Arc<ValidatedGm>>,
    request_generation: u64,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<Worker>,
    pub status: Option<String>,
}

impl GmValidationCache {
    pub fn snapshot(&self) -> Option<&ValidatedGm> {
        self.ready.as_deref()
    }

    /// The single place a verified result becomes a mission snapshot: used by every interactive
    /// view and by the scene PNG export, so they cannot resolve states from different sources.
    /// Runs every frame, so it is not traced itself; the export trace records its class.
    pub fn mission<'e>(&self, engine: &'e Engine) -> VerifiedMission<'e> {
        match self.ready.as_deref() {
            None => VerifiedMission::None,
            Some(validated) => engine.mission_snapshot_from_validation(validated).map_or(VerifiedMission::Stale, VerifiedMission::Verified),
        }
    }

    /// Publish a verification result synchronously (tests only; production uses the worker).
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn publish_for_test(&mut self, validated: ValidatedGm) {
        self.key = Some(validated.key().clone());
        self.ready = Some(Arc::new(validated));
        self.status = None;
    }

    /// Explicit refresh discards the previous verification before starting another.
    pub fn invalidate(&mut self) {
        self.key = None;
        self.ready = None;
        self.request_generation = self.request_generation.saturating_add(1);
    }

    pub fn update(&mut self, engine: &mut Engine, ctx: &egui::Context) {
        if !engine.scenario.as_ref().is_some_and(|scenario| {
            !scenario.gm_bindings.is_empty()
                && scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_)))
        }) {
            self.key = None;
            self.ready = None;
            engine.clear_published_gm();
            return;
        }
        let task = match engine.prepare_gm_validation() {
            Ok(task) => task,
            Err(_) => {
                self.key = None;
                self.ready = None;
                engine.clear_published_gm();
                return;
            }
        };
        let key = task.key().clone();
        if self.key.as_ref() != Some(&key) {
            self.request_generation = self.request_generation.saturating_add(1);
            self.key = Some(key.clone());
            self.ready = None;
            self.status = None;
            engine.clear_published_gm();
        }
        if self.request_generation == u64::MAX {
            self.ready = None;
            engine.clear_published_gm();
            self.status = Some("PCK verification request counter exhausted".into());
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(worker) = &self.worker {
                match worker.receiver.try_recv() {
                    Ok(value) => {
                        let matches = worker.key == key
                            && value.key() == &key
                            && worker.request_generation == self.request_generation
                            && self.request_generation != u64::MAX;
                        self.worker = None;
                        if matches {
                            // Every consumer in this process uses this one verification.
                            let ready = Arc::new(value);
                            engine.publish_gm_validation(Arc::clone(&ready));
                            self.ready = Some(ready);
                            self.status = None;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        let matches = worker.key == key && worker.request_generation == self.request_generation;
                        self.worker = None;
                        if matches {
                            self.status = Some("PCK verification worker stopped".into());
                        }
                    }
                }
            }
            if self.ready.is_none() && self.worker.is_none() && self.status.is_none() {
                let (sender, receiver) = std::sync::mpsc::sync_channel(1);
                let repaint = ctx.clone();
                match std::thread::Builder::new().name("stkcraft-pck-validation".into()).spawn(move || {
                    let result = task.validate();
                    let _ = sender.send(result);
                    repaint.request_repaint();
                }) {
                    Ok(_) => {
                        self.worker = Some(Worker { key, request_generation: self.request_generation, receiver });
                    }
                    Err(error) => {
                        self.status = Some(format!("PCK verification worker: {error}"));
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (task, key, ctx);
            self.status = Some("PCK background verification unavailable on web".into());
        }
    }
}
