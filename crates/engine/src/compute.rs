//! An exclusive, connection-scoped view of an Engine. The worker owns a
//! detached snapshot, so the owner can still query and edit between polls.
use crate::{AnalysisJob, Engine, EngineError, PendingAnalysis, error_class, hex_digest, invalid_params, kernel_set_identity};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
pub use stkcraft_compute_api::*;
use stkcraft_trace::function_result;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    Trusted,
}

/// Unique for the lifetime of this process. It is not a credential.
#[derive(Debug, PartialEq, Eq)]
pub struct TaskKey {
    session: u64,
    request: u64,
}

struct Active {
    key: TaskKey,
    snapshot: Snapshot,
    pending: PendingAnalysis,
    stopping: bool,
    writes_output: bool,
}

/// No listener, global task table, implicit persistence or GUI. Keep this
/// object alive for one session. Dropping it cancels outstanding analysis.
///
/// For an existing engine, call `submit` with a fresh snapshot and a
/// strictly increasing request ID. A native analysis returns a task key.
/// Retain the key and call `poll` on subsequent event-loop turns until a
/// terminal phase is returned. Do not hold a shared engine lock while waiting.
///
/// ```
/// use stkcraft_engine::{Engine, EngineError, compute::*};
/// use serde_json::json;
/// # fn main() -> Result<(), EngineError> {
/// let mut engine = Engine::new();
/// let mut client = LocalClient::new(&mut engine, Access::ReadOnly)?;
/// let request = Request {
///     protocol_version: PROTOCOL_VERSION, request_id: 1,
///     expected: client.snapshot(), method: "kernel.list".into(),
///     params: json!({"summary":true}),
/// };
/// if let Submission::Complete(reply) = client.submit(request)? {
///     assert_eq!(reply.result["loadedKernelSetSha256"], reply.snapshot.kernel_set_sha256);
/// }
/// # Ok(())
/// # }
/// ```
pub struct LocalClient<'a> {
    engine: &'a mut Engine,
    access: Access,
    session: u64,
    revision: u64,
    last: u64,
    active: Option<Active>,
}

pub(crate) fn check_payload(params: &Value) -> Result<(), EngineError> {
    let result = validate_params(params).map_err(invalid_params);
    function_result(
        "engine::compute::check_payload",
        || json!({"input":{"object":params.is_object()},"output":{"accepted":result.is_ok()},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

impl<'a> LocalClient<'a> {
    pub fn new(engine: &'a mut Engine, access: Access) -> Result<Self, EngineError> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let _scope = engine.debug_trace_scope();
        // Rust 1.85 supports fetch_update, predating the newer try_update name.
        #[allow(deprecated)]
        let result = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| EngineError::AnalysisWorker)
            .map(|id| Self { engine, access, session: id as u64, revision: 0, last: 0, active: None });
        function_result(
            "engine::LocalClient::new",
            || json!({"input":{"read_only":access==Access::ReadOnly},"output":{"opened":result.is_ok()},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }

    /// Blocking adapter for an exclusive one-shot host (CLI, stdio). Do not
    /// run this under an interactive host's shared engine mutex.
    pub fn execute(&mut self, method: &str, params: Value) -> Result<Value, EngineError> {
        let _scope = self.engine.debug_trace_scope();
        let result = (|| {
            let request_id = self.last.checked_add(1).ok_or(EngineError::StaleAnalysis)?;
            if method.len() > 128 {
                return Err(invalid_params("command id too long"));
            }
            let request = Request { protocol_version: PROTOCOL_VERSION, request_id, expected: self.snapshot(), method: method.into(), params };
            match self.dispatch(request, true)? {
                Submission::Complete(reply) => Ok(reply.result),
                Submission::Accepted(_) => Err(EngineError::AnalysisWorker),
            }
        })();
        function_result(
            "engine::LocalClient::execute",
            || json!({"input":{"method_bytes":method.len()},"output":{"ok":result.is_ok(),"revision":self.revision},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }

    fn dispatch(&mut self, request: Request, wait: bool) -> Result<Submission<TaskKey>, EngineError> {
        let _scope = self.engine.debug_trace_scope();
        let Request { protocol_version, request_id, expected, method, params } = request;
        let expected_revision = expected.revision;
        let spec = self.engine.commands().iter().find(|c| c.id == method);
        let command = spec.map(|s| s.id);
        let read = spec.is_some_and(|s| s.effect.is_read_only());
        let result = (|| {
            if protocol_version != PROTOCOL_VERSION || request_id == 0 || request_id <= self.last {
                return Err(invalid_params("unsupported protocol or non-increasing request id"));
            }
            if method.len() > 128 {
                return Err(invalid_params("command id too long"));
            }
            if expected != self.snapshot() || self.revision == u64::MAX {
                return Err(EngineError::StaleAnalysis);
            }
            let id = command.ok_or(EngineError::UnknownCommand(method))?;
            if self.access == Access::ReadOnly && !read {
                return Err(invalid_params("command requires trusted local access"));
            }
            // Reserve before any externally visible work. Failed invocations
            // cannot be replayed with the same request id.
            self.last = request_id;
            if self.active.is_some() && AnalysisJob::supports(id) {
                return Err(EngineError::AnalysisBusy);
            }
            if !wait && cfg!(not(target_arch = "wasm32")) && AnalysisJob::supports(id) {
                let pending = self.engine.start_analysis(id, params)?;
                let key = TaskKey { session: self.session, request: request_id };
                self.active = Some(Active {
                    key: TaskKey { session: self.session, request: request_id },
                    snapshot: expected,
                    pending,
                    stopping: false,
                    writes_output: !read,
                });
                return Ok(Submission::Accepted(key));
            }
            let value = run_to_completion(self.engine, id, params)?;
            if !read {
                self.revision += 1;
            }
            Ok(Submission::Complete(Reply { request_id, snapshot: self.snapshot(), result: value }))
        })();
        function_result("engine::LocalClient::dispatch", || {
            json!({
                "input":{"protocol_version":protocol_version,"command":command,"request_id":request_id,"wait":wait,"expected_revision":expected_revision},
                "output":{"revision":self.revision,"accepted":matches!(result,Ok(Submission::Accepted(_)))},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    fn active_for(&mut self, key: &TaskKey) -> Result<&mut Active, EngineError> {
        let result = self.active.as_mut().filter(|a| a.key == *key).ok_or_else(|| invalid_params("unknown or consumed local task"));
        function_result(
            "engine::LocalClient::active_for",
            || json!({"input":{"request_id":key.request},"output":{"active":result.is_ok()},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }
}

/// Keep local paths and diagnostics (which may include filenames) on the host.
pub fn project_sources(value: &mut Value) {
    let mut count = 0usize;
    // Unpinned local constants retain source paths for the host only.
    for name in ["gm", "radii"] {
        if let Some(fields) = value.get_mut(name).and_then(|v| v.get_mut("source")).and_then(Value::as_object_mut) {
            fields.retain(|key, _| key == "sha256");
            count += 1;
        }
    }
    // Unpinned local kernel.orientation retains its legacy path. Neither
    // MCP nor a remote compute client may receive it, even with no pin.
    if let Some(fields) = value.as_object_mut()
        && matches!(fields.get("kind").and_then(Value::as_str), Some("pck" | "ck"))
        && fields.remove("kernel").is_some()
    {
        count += 1;
    }
    for (key, allowed) in [
        ("kernels", &["kind", "loadOrigin", "sha256", "bytes", "segments", "frame1Axes"][..]),
        ("gmBindings", &["body", "sha256", "variable", "gmBits", "sourceKind", "dynamicalConvention"][..]),
    ] {
        if let Some(rows) = value.get_mut(key).and_then(Value::as_array_mut) {
            for fields in rows.iter_mut().filter_map(Value::as_object_mut) {
                fields.retain(|key, _| allowed.contains(&key.as_str()));
                count += 1;
            }
        }
    }
    if let Some(rows) = value.get_mut("objects").and_then(Value::as_array_mut) {
        for source in rows.iter_mut().filter_map(|v| v.get_mut("oem").and_then(Value::as_object_mut)) {
            source.remove("file");
            count += 1;
        }
    }
    function_result("engine::compute::project_sources", || json!({"input":{"source_rows":count},"output":{"projected":count}}));
}

/// Synchronous adapters share the same admission slot and publication checks
/// as pending analyses. Lightweight commands remain available during a job.
pub fn run_to_completion(engine: &mut Engine, method: &str, params: Value) -> Result<Value, EngineError> {
    let _scope = engine.debug_trace_scope();
    let analysis = AnalysisJob::supports(method);
    let result = if method.len() > 128 {
        Err(invalid_params("command id too long"))
    } else if analysis {
        engine.prepare_analysis(method, params).and_then(|job| job.run().publish(engine))
    } else {
        check_payload(&params).and_then(|()| engine.execute(method, &params))
    };
    function_result(
        "engine::compute::run_to_completion",
        || json!({"input":{"analysis":analysis,"method_bytes":method.len()},"output":{"ok":result.is_ok(),"revision":engine.scenario_revision},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

impl ComputeClient for LocalClient<'_> {
    type Error = EngineError;
    type Task = TaskKey;

    fn capabilities(&self) -> Capabilities {
        let _scope = self.engine.debug_trace_scope();
        let read_only = self.access == Access::ReadOnly;
        let commands = self
            .engine
            .commands()
            .iter()
            .filter(|s| !read_only || s.effect.is_read_only())
            .filter_map(|s| {
                Some(Command {
                    id: s.id.into(),
                    effect: s.effect.as_str().into(),
                    task: cfg!(not(target_arch = "wasm32")) && AnalysisJob::supports(s.id),
                    input_schema: self.engine.param_schema(s.id)?,
                })
            })
            .collect::<Vec<_>>();
        function_result(
            "engine::LocalClient::capabilities",
            || json!({"input":{"read_only":read_only},"output":{"protocol":PROTOCOL_VERSION,"commands":commands.len(),"native":cfg!(not(target_arch="wasm32"))}}),
        );
        Capabilities {
            protocol_version: PROTOCOL_VERSION,
            backend_id: "local".into(),
            software_version: env!("CARGO_PKG_VERSION").into(),
            read_only,
            max_in_flight: 1,
            max_request_bytes: MAX_REQUEST_BYTES,
            max_depth: MAX_DEPTH,
            max_nodes: MAX_NODES,
            persistent_tasks: false,
            commands,
        }
    }

    fn snapshot(&self) -> Snapshot {
        let _scope = self.engine.debug_trace_scope();
        let scene = self.engine.scene_revision();
        let snapshot = Snapshot {
            session_id: self.session,
            revision: self.revision,
            scenario_revision: self.engine.scenario_revision,
            has_scenario: scene.is_some(),
            kernel_set_sha256: scene
                .as_ref()
                .map(|s| s.kernel_set_sha256())
                .unwrap_or_else(|| hex_digest(&kernel_set_identity(&self.engine.kernels))),
            eop_sha256: scene.as_ref().and_then(|s| s.eop_sha256()),
        };
        function_result("engine::LocalClient::snapshot", || {
            json!({"input":{"revision":self.revision},"output":{"scenario_revision":snapshot.scenario_revision,
            "has_scenario":snapshot.has_scenario,"kernel_set_sha256":snapshot.kernel_set_sha256,"eop_sha256":snapshot.eop_sha256}})
        });
        snapshot
    }

    fn submit(&mut self, request: Request) -> Result<Submission<TaskKey>, EngineError> {
        let _scope = self.engine.debug_trace_scope();
        let request_id = request.request_id;
        let result = self.dispatch(request, false);
        function_result(
            "engine::LocalClient::submit",
            || json!({"input":{"request_id":request_id},"output":{"accepted":matches!(result,Ok(Submission::Accepted(_)))},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }

    fn poll(&mut self, key: &mut TaskKey) -> Result<Update, EngineError> {
        let _scope = self.engine.debug_trace_scope();
        let result = (|| {
            let active = self.active.as_mut().filter(|a| a.key == *key).ok_or_else(|| invalid_params("unknown or consumed local task"))?;
            let done = active.pending.try_finish(self.engine);
            let writes_output = active.writes_output;
            let mut progress = Progress {
                request_id: key.request,
                snapshot: active.snapshot.clone(),
                state_calls: active.pending.state_calls() as u64,
                phase: if active.stopping { Phase::CancelRequested } else { Phase::Running },
                error_class: None,
            };
            let mut value = None;
            if let Some(outcome) = done {
                self.active = None;
                match outcome {
                    Ok(output) => {
                        if writes_output {
                            self.revision = self.revision.saturating_add(1);
                        }
                        progress.phase = Phase::Completed;
                        value = Some(output);
                    }
                    Err(err) => {
                        progress.error_class = Some(error_class(&err).into());
                        progress.phase = match err {
                            EngineError::StaleAnalysis => Phase::Stale,
                            EngineError::AnalysisCancelled => Phase::Cancelled,
                            EngineError::AnalysisWorker => Phase::Interrupted,
                            _ => Phase::Failed,
                        };
                    }
                }
            }
            Ok(Update { progress, result: value })
        })();
        function_result(
            "engine::LocalClient::poll",
            || json!({"input":{"request_id":key.request},"output":result.as_ref().ok().map(|v|json!({"phase":v.progress.phase,"state_calls":v.progress.state_calls,"failure":v.progress.error_class})),"error":result.as_ref().err().map(error_class)}),
        );
        result
    }

    fn cancel(&mut self, key: &mut TaskKey) -> Result<Progress, EngineError> {
        let _scope = self.engine.debug_trace_scope();
        let result = self.active_for(key).map(|a| {
            a.stopping = true;
            a.pending.cancel();
            Progress {
                request_id: key.request,
                snapshot: a.snapshot.clone(),
                state_calls: a.pending.state_calls() as u64,
                phase: Phase::CancelRequested,
                error_class: None,
            }
        });
        function_result(
            "engine::LocalClient::cancel",
            || json!({"input":{"request_id":key.request},"output":{"requested":result.is_ok()},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }
}
