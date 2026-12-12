//! Bounded background PCK validation for the interactive view.

use std::sync::Arc;
use stkcraft_engine::{Engine, GmValidationKey, ValidatedGm};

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
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::gm_validation::refresh_discards_a_previous_worker_even_with_identical_binding", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
            cache.update(&engine, &egui::Context::default());
            assert!(cache.snapshot().is_none(), "the pre-refresh result must not be published");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn changing_binding_outside_commands_invalidates_old_snapshot() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::gm_validation::changing_binding_outside_commands_invalidates_old_snapshot", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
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
        let __trace = stkcraft_trace::begin("ui::gm_validation::snapshot", || stkcraft_trace::json!({"ready":self.ready.is_some()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.ready.as_deref())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"ready":value.is_some()})
        });
        __result
    }

    /// Explicit refresh discards the previous verification before starting another.
    pub fn invalidate(&mut self) {
        let __trace = stkcraft_trace::begin(
            "ui::gm_validation::invalidate",
            || stkcraft_trace::json!({"ready":self.ready.is_some(),"generation":self.request_generation}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.key = None;
            self.ready = None;
            self.request_generation = self.request_generation.saturating_add(1);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"ready":self.ready.is_some(),"generation":self.request_generation})
        });
        __result
    }

    pub fn update(&mut self, engine: &Engine, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::gm_validation::update",
            || stkcraft_trace::json!({"ready":self.ready.is_some(),"generation":self.request_generation}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !engine.scenario.as_ref().is_some_and(|scenario| {
                !scenario.gm_bindings.is_empty()
                    && scenario.satellites.iter().any(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_)))
            }) {
                self.key = None;
                self.ready = None;
                return;
            }
            let task = match engine.prepare_gm_validation() {
                Ok(task) => task,
                Err(_) => {
                    self.key = None;
                    self.ready = None;
                    return;
                }
            };
            let key = task.key().clone();
            if self.key.as_ref() != Some(&key) {
                self.request_generation = self.request_generation.saturating_add(1);
                self.key = Some(key.clone());
                self.ready = None;
                self.status = None;
            }
            if self.request_generation == u64::MAX {
                self.ready = None;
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
                                self.ready = Some(Arc::new(value));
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
                    let trace_sink = stkcraft_trace::current_sink();
                    match std::thread::Builder::new().name("stkcraft-pck-validation".into()).spawn(move || {
                        stkcraft_trace::with_inherited_sink(trace_sink, || {
                            let result = task.validate();
                            let _ = sender.send(result);
                            repaint.request_repaint();
                        });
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
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"ready":self.ready.is_some(),"generation":self.request_generation,"status_present":self.status.is_some()})
        });
        __result
    }
}
