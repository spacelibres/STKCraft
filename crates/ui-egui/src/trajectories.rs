//! Background sampling and epoch-safe reuse of external SPK trajectory windows.
use std::collections::HashMap;
use stkcraft_ephem::trajectory::{BodyTrajectories, BodyTrajectorySample, TrajectoryUnavailable};
use stkcraft_math::Vec3;

fn rebase(batch: &BodyTrajectories, epoch_et: f64, positions: &HashMap<String, Vec3>) -> BodyTrajectories {
    let __trace = stkcraft_trace::begin(
        "ui::trajectories::rebase",
        || stkcraft_trace::json!({"epoch_et":stkcraft_trace::number(epoch_et),"trajectory_count":batch.trajectories.len(),"position_count":positions.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut result =
            BodyTrajectories { host_id: batch.host_id.clone(), epoch_et, trajectories: Vec::new(), unavailable: batch.unavailable.clone() };
        let Some(host) = positions.get(&batch.host_id) else { return result };
        for trajectory in &batch.trajectories {
            let valid = positions.get(&trajectory.body_id).and_then(|body| {
                if !epoch_et.is_finite() || epoch_et < trajectory.start_et || epoch_et > trajectory.stop_et {
                    return None;
                }
                let relative = *body - *host;
                if ![relative.x, relative.y, relative.z].into_iter().all(f64::is_finite) {
                    return None;
                }
                let mut updated = trajectory.clone();
                let index = updated.samples.partition_point(|sample| sample.et < epoch_et);
                if let Some(sample) = updated.samples.get_mut(index).filter(|sample| (sample.et - epoch_et).abs() < 1e-6) {
                    sample.position_km?;
                    sample.et = epoch_et;
                    sample.position_km = Some(relative);
                } else {
                    let before = updated.samples.get(index.checked_sub(1)?)?;
                    let after = updated.samples.get(index)?;
                    before.position_km?;
                    after.position_km?;
                    updated.samples.insert(index, BodyTrajectorySample { et: epoch_et, position_km: Some(relative) });
                }
                updated.epoch_et = epoch_et;
                Some(updated)
            });
            if let Some(trajectory) = valid {
                result.trajectories.push(trajectory);
            } else {
                result.unavailable.push(TrajectoryUnavailable {
                    body_id: trajectory.body_id.clone(),
                    reason: "current epoch outside sampled continuous coverage".into(),
                });
            }
        }
        result
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"trajectory_count":value.trajectories.len(),"unavailable_count":value.unavailable.len(),"epoch_et":value.epoch_et})
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
struct Worker {
    revision: Option<stkcraft_engine::SceneRevision>,
    receiver: std::sync::mpsc::Receiver<Result<Vec<BodyTrajectories>, String>>,
}

/// One bounded background worker; stale kernel generations are never reused.
#[derive(Default)]
pub struct TrajectoryCache {
    revision: Option<stkcraft_engine::SceneRevision>,
    batches: HashMap<String, BodyTrajectories>,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<Worker>,
    #[cfg(not(target_arch = "wasm32"))]
    last_request: Option<(Vec<String>, f64)>,
    pub status: Option<String>,
}

impl TrajectoryCache {
    pub fn is_pending(&self) -> bool {
        let __trace = stkcraft_trace::begin("ui::trajectories::is_pending", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.worker.is_some()
            }
            #[cfg(target_arch = "wasm32")]
            {
                false
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"pending":value})
        });
        __result
    }

    pub fn update(
        &mut self,
        engine: &stkcraft_engine::Engine,
        hosts: &[String],
        epoch_et: f64,
        positions: &HashMap<String, Vec3>,
        ctx: &egui::Context,
    ) -> Vec<BodyTrajectories> {
        let __trace = stkcraft_trace::begin(
            "ui::trajectories::update",
            || stkcraft_trace::json!({"host_count":hosts.len(),"epoch_et":stkcraft_trace::number(epoch_et),"position_count":positions.len(),"cached_batches":self.batches.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let revision = engine.scene_revision();
            if self.revision != revision {
                self.batches.clear();
                self.revision = revision.clone();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.last_request = None;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(worker) = &self.worker {
                match worker.receiver.try_recv() {
                    Ok(result) => {
                        let worker_revision = worker.revision.clone();
                        self.worker = None;
                        match result {
                            Ok(batches) if worker_revision == revision => {
                                for batch in batches {
                                    self.batches.insert(batch.host_id.clone(), batch);
                                }
                                self.status = None;
                            }
                            Ok(_) => {}
                            Err(error) => self.status = Some(format!("SPK trajectory: {error}")),
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.worker = None;
                        self.status = Some("SPK trajectory worker stopped".into());
                    }
                }
            }
            if positions.is_empty() || hosts.is_empty() || !epoch_et.is_finite() {
                return Vec::new();
            }
            let mut ready = Vec::new();
            let mut missing = Vec::new();
            for host in hosts {
                if let Some(batch) = self.batches.get(host) {
                    let current = rebase(batch, epoch_et, positions);
                    if current.trajectories.len() != batch.trajectories.len()
                        || batch.unavailable.iter().any(|item| positions.contains_key(&item.body_id))
                    {
                        missing.push(host.clone());
                    }
                    ready.push(current);
                } else {
                    missing.push(host.clone());
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if !missing.is_empty() && self.worker.is_none() {
                let now = ctx.input(|input| input.time);
                let allowed = self.last_request.as_ref().is_none_or(|(previous, when)| previous != &missing || now < *when || now - *when >= 2.0);
                if allowed {
                    let queries: Result<Vec<_>, _> = missing.iter().map(|host| engine.prepare_body_trajectories(host)).collect();
                    match queries {
                        Ok(queries) => {
                            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
                            let repaint = ctx.clone();
                            let trace_sink = stkcraft_trace::current_sink();
                            match std::thread::Builder::new().name("stkcraft-spk-trajectories".into()).spawn(move || {
                                stkcraft_trace::with_inherited_sink(trace_sink, || {
                                    let result = queries.iter().map(|query| query.sample().map_err(|error| error.to_string())).collect();
                                    let _ = sender.send(result);
                                    repaint.request_repaint();
                                });
                            }) {
                                Ok(_) => {
                                    self.worker = Some(Worker { revision, receiver });
                                    self.last_request = Some((missing, now));
                                    self.status = Some("SPK trajectories: sampling".into());
                                }
                                Err(error) => self.status = Some(format!("SPK trajectory worker: {error}")),
                            }
                        }
                        Err(error) => self.status = Some(format!("SPK trajectory: {error}")),
                    }
                } else {
                    // A stale or out-of-range window must be retried even when the UI is otherwise idle.
                    ctx.request_repaint_after(std::time::Duration::from_secs(2));
                }
            }
            #[cfg(target_arch = "wasm32")]
            if !missing.is_empty() {
                let _ = (engine, ctx);
                self.status = Some("SPK trajectory sampling is unavailable on web".into());
            }
            ready
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"batches":value.len(),"cached_batches":self.batches.len(),"pending":self.is_pending(),"status_present":self.status.is_some()})
        });
        __result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_ephem::trajectory::{BodyTrajectory, BodyTrajectorySample};

    #[test]
    fn cached_windows_use_current_real_state_and_never_bridge_gaps() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::trajectories::cached_windows_use_current_real_state_and_never_bridge_gaps", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut batch = BodyTrajectories {
                host_id: "earth".into(),
                epoch_et: 0.0,
                unavailable: vec![],
                trajectories: vec![BodyTrajectory {
                    body_id: "moon".into(),
                    host_id: "earth".into(),
                    epoch_et: 0.0,
                    start_et: -10.0,
                    stop_et: 10.0,
                    window_method: "test",
                    sources: vec!["real.bsp".into()],
                    samples: vec![
                        BodyTrajectorySample { et: -10.0, position_km: Some(Vec3::new(0.0, 2.0, 0.0)) },
                        BodyTrajectorySample { et: 0.0, position_km: Some(Vec3::new(1.0, 2.0, 0.0)) },
                        BodyTrajectorySample { et: 10.0, position_km: Some(Vec3::new(2.0, 2.0, 0.0)) },
                    ],
                }],
            };
            let positions = HashMap::from([("earth".into(), Vec3::new(100.0, 0.0, 0.0)), ("moon".into(), Vec3::new(104.0, 5.0, 0.0))]);
            let updated = rebase(&batch, 3.0, &positions);
            assert_eq!(updated.epoch_et, 3.0);
            assert!(updated.trajectories[0].samples.iter().any(|sample| sample.et == 3.0 && sample.position_km == Some(Vec3::new(4.0, 5.0, 0.0))));
            batch.trajectories[0].samples.insert(2, BodyTrajectorySample { et: 2.0, position_km: None });
            let gap = rebase(&batch, 3.0, &positions);
            assert!(gap.trajectories.is_empty(), "a cached gap must not be bridged");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn kernel_generation_change_clears_stale_sampling_throttle() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::trajectories::kernel_generation_change_clears_stale_sampling_throttle", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = stkcraft_engine::Engine::new();
            engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
            let mut cache =
                TrajectoryCache { revision: engine.scene_revision(), last_request: Some((vec!["saturn".into()], 0.0)), ..Default::default() };
            engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
            let ctx = egui::Context::default();
            cache.update(&engine, &[], 0.0, &HashMap::new(), &ctx);
            assert!(cache.last_request.is_none(), "a changed kernel set must allow immediate resampling");
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
