//! One user-initiated SPK verification, prepared without the engine lock.

#[cfg(not(target_arch = "wasm32"))]
use stkcraft_engine::{Engine, EngineError, PreparedManualSpk};

#[derive(Debug, Default)]
pub enum Status {
    #[default]
    Idle,
    #[cfg(not(target_arch = "wasm32"))]
    Pending,
    #[cfg(not(target_arch = "wasm32"))]
    Loaded { path: String, sha256: String },
    #[cfg(not(target_arch = "wasm32"))]
    Stale,
    #[cfg(not(target_arch = "wasm32"))]
    Failed(String),
    #[cfg(target_arch = "wasm32")]
    Unavailable,
}

#[cfg(not(target_arch = "wasm32"))]
struct Worker {
    receiver: std::sync::mpsc::Receiver<Result<PreparedManualSpk, String>>,
}

#[derive(Default)]
pub struct ManualSpkLoader {
    pub status: Status,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<Worker>,
}

impl ManualSpkLoader {
    pub fn is_pending(&self) -> bool {
        let __trace = stkcraft_trace::begin("ui::manual_spk::is_pending", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                matches!(self.status, Status::Pending)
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

    #[cfg(not(target_arch = "wasm32"))]
    pub fn start(&mut self, engine: &Engine, path: &std::path::Path, sha256: &str, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::manual_spk::start",
            || stkcraft_trace::json!({"path_redacted":true,"hash_supplied":!sha256.is_empty(),"pending":self.is_pending()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if self.worker.is_some() {
                return;
            }
            let ticket = match engine.begin_manual_spk_load(path, sha256) {
                Ok(ticket) => ticket,
                Err(error) => {
                    self.status = Status::Failed(error.to_string());
                    return;
                }
            };
            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
            let repaint = ctx.clone();
            let trace_sink = stkcraft_trace::current_sink();
            match std::thread::Builder::new().name("stkcraft-manual-spk".into()).spawn(move || {
                stkcraft_trace::with_inherited_sink(trace_sink, || {
                    let result = ticket.prepare().map_err(|error| error.to_string());
                    let _ = sender.send(result);
                    repaint.request_repaint();
                });
            }) {
                Ok(_) => {
                    self.worker = Some(Worker { receiver });
                    self.status = Status::Pending;
                }
                Err(error) => {
                    self.status = Status::Failed(error.to_string());
                }
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"pending":self.is_pending()})
        });
        __result
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn update(&mut self, engine: &mut Engine, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin("ui::manual_spk::update", || stkcraft_trace::json!({"pending":self.is_pending()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let Some(worker) = &self.worker else { return };
            match worker.receiver.try_recv() {
                Ok(result) => {
                    self.worker = None;
                    self.status = match result {
                        Ok(prepared) => match engine.finish_manual_spk_load(prepared) {
                            Ok(result) => {
                                match (
                                    result.get("path").and_then(serde_json::Value::as_str),
                                    result.get("sha256").and_then(serde_json::Value::as_str),
                                ) {
                                    (Some(path), Some(sha256)) => Status::Loaded { path: path.to_string(), sha256: sha256.to_string() },
                                    _ => Status::Failed("SPK was installed but its returned identity is unavailable".into()),
                                }
                            }
                            Err(EngineError::StaleKernelLoad) => Status::Stale,
                            Err(error) => Status::Failed(error.to_string()),
                        },
                        Err(error) => Status::Failed(error),
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.status = Status::Failed("SPK verification worker stopped".into());
                }
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"pending":self.is_pending()})
        });
        __result
    }

    #[cfg(target_arch = "wasm32")]
    pub fn start_unavailable(&mut self) {
        let __trace = stkcraft_trace::begin("ui::manual_spk::start_unavailable", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.status = Status::Unavailable;
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"pending":self.is_pending()})
        });
        __result
    }
}
