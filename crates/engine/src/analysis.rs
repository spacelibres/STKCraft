//! One bounded local analysis per session. Only the original engine can publish it.
//! The control server runs jobs on its connection thread. Native UI jobs use a
//! worker and a one-result mailbox. Neither run path holds the session mutex.
use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

#[derive(Default)]
pub(super) struct Slot {
    pub(super) busy: Arc<AtomicBool>,
    pub(super) standards_root: Arc<std::sync::RwLock<Option<PathBuf>>>,
    // Only detached command engines carry progress and a provisional export.
    progress: Option<Arc<Progress>>,
    export: Option<StagedFile>,
    cancel_probe: Option<Box<dyn Fn(usize) -> bool + Send + Sync>>,
}

#[derive(Default)]
struct Progress {
    cancelled: AtomicBool,
    calls: AtomicUsize,
}

struct Permit(Arc<AtomicBool>);

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
        stkcraft_trace::function_result("engine::analysis::Permit::drop", || json!({"input":{"held":true},"output":{"released":true}}));
    }
}

/// A project save does not advance the scenario revision. Take a separate,
/// metadata-only guard on the requested output before releasing the lock.
/// No user file is read while a session guard is held.
#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    bytes: u64,
    created: Option<std::time::SystemTime>,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl FileStamp {
    fn read(path: &Path) -> Result<Option<Self>, EngineError> {
        let result = (|| {
            let metadata = match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                other => other.map_err(|_| invalid_params("path: unable to verify output"))?,
            };
            if !metadata.is_file() || metadata.permissions().readonly() {
                return Err(invalid_params("path: expected a writable regular file"));
            }
            #[cfg(unix)]
            use std::os::unix::fs::MetadataExt;
            Ok(Some(Self {
                bytes: metadata.len(),
                created: metadata.created().ok(),
                modified: metadata.modified().map_err(|_| invalid_params("path: modification time unavailable"))?,
                #[cfg(unix)]
                identity: (metadata.dev(), metadata.ino(), metadata.ctime(), metadata.ctime_nsec()),
            }))
        })();
        stkcraft_trace::function_result("engine::analysis::FileStamp::read", || {
            json!({
                "input":{"absolute":path.is_absolute()},"output":{"exists":result.as_ref().ok().map(Option::is_some)},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

struct StagedFile {
    temporary: Option<PathBuf>,
    destination: PathBuf,
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        let cleanup = self.temporary.take().map(std::fs::remove_file);
        stkcraft_trace::function_result("engine::analysis::StagedFile::drop", || {
            json!({
                "input":{"pending":cleanup.is_some()},"output":{"removed":cleanup.as_ref().is_some_and(Result::is_ok)},
                "error":cleanup.as_ref().is_some_and(Result::is_err)
            })
        });
    }
}

impl Slot {
    /// Check the closest existing ancestor so new files and directories are
    /// covered as well as existing links. Reject ambiguous or inaccessible paths.
    pub(super) fn check_library_path(&self, path: &Path) -> Result<std::sync::RwLockReadGuard<'_, Option<PathBuf>>, EngineError> {
        let mut mounted = false;
        let result = (|| {
            let roots = self.standards_root.read().map_err(|_| EngineError::AnalysisWorker)?;
            let Some(root) = roots.as_ref() else { return Ok(roots) };
            mounted = true;
            let failed = || invalid_params("path: cannot verify destination outside the mounted library");
            let absolute = std::path::absolute(path).map_err(|_| failed())?;
            // A path with absent components before '..' may resolve differently after mkdir.
            if absolute.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
                return Err(failed());
            }
            for ancestor in absolute.ancestors().take(256) {
                match ancestor.symlink_metadata() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => return Err(failed()),
                    Ok(metadata) if ancestor == absolute && metadata.is_symlink() => return Err(failed()),
                    Ok(_) => {}
                }
                let resolved = ancestor.canonicalize().map_err(|_| failed())?;
                if resolved.starts_with(root) {
                    return Err(invalid_params("path: mounted standards library is read-only"));
                }
                return Ok(roots);
            }
            Err(failed())
        })();
        stkcraft_trace::function_result("engine::analysis::Slot::check_library_path", || {
            json!({
                "input":{"mounted":mounted,"detached":self.progress.is_some()},"output":{"allowed":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    pub(super) fn checkpoint(&self) -> Result<(), ScenarioError> {
        // Network polling is more expensive than an atomic load. Preserve a
        // cheap cancellation check on every evaluation for interactive jobs.
        if let (Some(progress), Some(probe)) = (&self.progress, &self.cancel_probe)
            && probe(progress.calls.load(Ordering::Relaxed))
        {
            progress.cancelled.store(true, Ordering::Release);
        }
        let result = match &self.progress {
            None => Ok(()),
            Some(p) if p.cancelled.load(Ordering::Acquire) => Err(ScenarioError::InvalidValue("analysis cancelled".into())),
            Some(p) => {
                p.calls.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        };
        stkcraft_trace::function_result("engine::analysis::Slot::checkpoint", || {
            json!({
                "input":{"detached":self.progress.is_some()},"output":{"state_calls":self.progress.as_ref().map(|p| p.calls.load(Ordering::Relaxed))},
                "error":result.is_err().then_some("cancelled")
            })
        });
        result
    }

    /// Synchronous commands retain their existing writer. A worker cannot
    /// touch the final path, even if cancelled during PNG compression or I/O.
    pub(super) fn write_output(&mut self, path: &Path, bytes: &[u8]) -> Result<u64, EngineError> {
        static NONCE: AtomicUsize = AtomicUsize::new(0);
        let mut staged = None;
        let result = (|| {
            // A concurrent mount must not change the protected root between the check and staging.
            let _protected = self.check_library_path(path)?;
            let Some(progress) = &self.progress else { return write_report_bytes(path, bytes) };
            if progress.cancelled.load(Ordering::Acquire) {
                return Err(EngineError::AnalysisCancelled);
            }
            if let Ok(meta) = path.symlink_metadata()
                && (!meta.is_file() || meta.permissions().readonly())
            {
                return Err(invalid_params("path: expected a writable regular file"));
            }
            let length = u64::try_from(bytes.len()).map_err(|_| invalid_params("report is too large"))?;
            let failure = |e: std::io::Error| invalid_params(format!("path: cannot stage report: {}", e.kind()));
            for _ in 0..16 {
                let next = NONCE.fetch_add(1, Ordering::Relaxed);
                let temporary = path.with_file_name(format!(".stkcraft-{}-{next}.tmp", std::process::id()));
                if temporary == path {
                    continue;
                }
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                let mut file = match options.open(&temporary) {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    other => other.map_err(failure)?,
                };
                staged = Some(StagedFile { temporary: Some(temporary), destination: path.into() });
                file.write_all(bytes).and_then(|()| file.flush()).map_err(failure)?;
                return Ok(length);
            }
            Err(invalid_params("path: report staging files busy"))
        })();
        if staged.is_some() {
            self.export = staged;
        }
        stkcraft_trace::function_result("engine::analysis::Slot::write_output", || {
            json!({
                "input":{"bytes":bytes.len(),"detached":self.progress.is_some()},"output":{"staged":self.export.is_some(),"bytes":result.as_ref().ok()},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

#[derive(Clone)]
struct Inputs {
    session: Arc<AtomicBool>,
    revision: Option<SceneRevision>,
    published_policy: bool,
    timeline: Option<stkcraft_scenario::timeline::TimelineView>,
    chain: Option<stkcraft_scenario::Chain>,
    destination: Option<FileStamp>,
    progress: Arc<Progress>,
}

impl Inputs {
    fn matches(&self, engine: &Engine) -> bool {
        let session = Arc::ptr_eq(&self.session, &engine.analysis.busy);
        let current = session
            && self.published_policy == matches!(engine.gm_policy, GmSnapshotPolicy::Published(_))
            && engine.scene_revision() == self.revision
            && self.timeline.as_ref().is_none_or(|view| engine.scenario.as_ref().is_some_and(|s| s.timeline_views().contains(view)))
            && self.chain.as_ref().is_none_or(|chain|matches!(engine.scenario.as_ref().and_then(|s|s.object(&chain.name)),Some(stkcraft_scenario::ObjectRef::Chain(live)) if live==chain));
        stkcraft_trace::function_result("engine::analysis::Inputs::matches", || {
            json!({
                "input":{"same_session":session,"revision":self.revision.as_ref().map(|r|r.revision),"live_revision":engine.scenario_revision,"timeline":self.timeline.is_some(),"chain_id":self.chain.as_ref().map(|c|c.object_id)},
                "output":{"current":current}
            })
        });
        current
    }
}

pub struct AnalysisJob {
    inputs: Inputs,
    permit: Permit,
    worker: Engine,
    id: &'static str,
    params: Value,
}

pub struct CompletedAnalysis {
    inputs: Inputs,
    scenario: Option<Scenario>,
    _permit: Permit,
    result: Result<Value, EngineError>,
    export: Option<StagedFile>,
}

/// Dropping the handle requests cancellation. Only polling can publish.
pub struct PendingAnalysis {
    inputs: Inputs,
    receiver: Receiver<CompletedAnalysis>,
}

impl Engine {
    /// Capture a bounded read-only scenario, sharing heavy immutable sources.
    /// No history, credentials, AI configuration or standards index is copied.
    pub fn prepare_analysis(&self, id: &str, params: Value) -> Result<AnalysisJob, EngineError> {
        let _scope = self.debug_trace_scope();
        let command = self.commands.iter().find(|s| s.id == id && AnalysisJob::supports(id)).map(|s| s.id);
        let result = (|| {
            let id = command.ok_or_else(|| invalid_params("unsupported analysis command"))?;
            crate::compute::check_payload(&params)?;
            if self.scenario_revision == u64::MAX {
                return Err(EngineError::StaleAnalysis);
            }
            let session = self.analysis.busy.clone();
            session.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).map_err(|_| EngineError::AnalysisBusy)?;
            let permit = Permit(session.clone());
            let inputs = Inputs {
                session,
                revision: self.scene_revision(),
                progress: Arc::default(),
                published_policy: matches!(self.gm_policy, GmSnapshotPolicy::Published(_)),
                chain: if id == "chain.access" {
                    match params.get("name").and_then(Value::as_str).and_then(|n| self.scenario.as_ref()?.object(n)) {
                        Some(stkcraft_scenario::ObjectRef::Chain(c)) => Some(c.clone()),
                        _ => return Err(invalid_params("expected chain")),
                    }
                } else {
                    None
                },
                timeline: if id == "timeline.compute" {
                    self.scenario
                        .as_ref()
                        .and_then(|s| s.timeline_views().iter().find(|v| Some(v.name.as_str()) == params.get("name").and_then(Value::as_str)))
                        .cloned()
                } else {
                    None
                },
                destination: if matches!(id, "report.generate" | "report.chart") && params.get("path").is_some() {
                    let path = report_path(&params)?;
                    self.check_session_output(&path)?;
                    FileStamp::read(&path)?
                } else {
                    None
                },
            };
            let mut worker = Engine::new();
            worker.scenario = self.scenario.clone();
            worker.scenario_revision = self.scenario_revision;
            worker.minutes = self.minutes;
            worker.kernels = self.kernels.clone();
            worker.oem_sources = self.oem_sources.clone();
            worker.project_files = self.project_files.clone();
            worker.cio = self.cio.clone();
            worker.diagnostics = self.diagnostics.clone();
            worker.analysis.progress = Some(inputs.progress.clone());
            worker.analysis.standards_root = self.analysis.standards_root.clone();
            // A cloned Scenario has a new identity. Re-key only an already
            // current verification. Stale/pending inputs must stay unavailable.
            if let GmSnapshotPolicy::Published(published) = &self.gm_policy {
                let snapshot = published.as_ref().and_then(|v| {
                    if self.prepare_gm_validation().ok()?.key != v.key {
                        return None;
                    }
                    Some(Arc::new(ValidatedGm {
                        key: worker.prepare_gm_validation().ok()?.key,
                        gm: v.gm.clone(),
                        checked_utc: v.checked_utc.clone(),
                    }))
                });
                worker.gm_policy = GmSnapshotPolicy::Published(snapshot);
            }
            Ok(AnalysisJob { inputs, permit, worker, id, params })
        })();
        stkcraft_trace::function_result("engine::Engine::prepare_analysis", || {
            json!({
                "input":{"command":command,"revision":self.scenario_revision,"kernels":self.kernels.len(),"oem":self.oem_sources.len()},
                "output":result.as_ref().ok().map(|j|json!({"kernel_set":j.inputs.revision.as_ref().map(SceneRevision::kernel_set_sha256),
                    "eop":j.inputs.revision.as_ref().and_then(SceneRevision::eop_sha256),"published_policy":j.inputs.published_policy})),
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    pub fn start_analysis(&self, id: &str, params: Value) -> Result<PendingAnalysis, EngineError> {
        let _scope = self.debug_trace_scope();
        let result = self.prepare_analysis(id, params).and_then(AnalysisJob::start);
        stkcraft_trace::function_result("engine::Engine::start_analysis", || {
            json!({
                "input":{"revision":self.scenario_revision,"threaded":cfg!(not(target_arch="wasm32"))},
                "output":{"submitted":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

impl AnalysisJob {
    /// Run a prepared snapshot, preserving any cancellation probe installed by the host.
    pub fn start(self) -> Result<PendingAnalysis, EngineError> {
        let id = self.id;
        let inputs = self.inputs.clone();
        let (sender, receiver) = sync_channel(1);
        let run = move || {
            let _ = sender.send(self.run());
        };
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::thread::Builder::new().name("stkcraft-analysis".into()).spawn(run).map(|_| ()).map_err(|_| EngineError::AnalysisWorker);
        #[cfg(target_arch = "wasm32")]
        let started = {
            run();
            Ok(())
        };
        let result = started.map(|()| PendingAnalysis { inputs, receiver });
        stkcraft_trace::function_result("engine::AnalysisJob::start", || {
            json!({"input":{"command":id,"threaded":cfg!(not(target_arch="wasm32"))},
                "output":{"submitted":result.is_ok()},"error":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// Limit background execution to handlers that never mutate session data
    /// and whose only external effects pass through the staging writer.
    pub fn supports(id: &str) -> bool {
        let supported = matches!(
            id,
            "propagate.track" | "access.compute" | "timeline.compute" | "chain.access" | "report.preview" | "report.generate" | "report.chart"
        );
        stkcraft_trace::function_result("engine::AnalysisJob::supports", || {
            json!({
                "input":{"command":supported.then_some(id)},"output":{"supported":supported}
            })
        });
        supported
    }

    /// Attach a host cancellation check without a dependency on a transport.
    /// It runs in the detached worker before each state call. The
    /// transport must also check immediately before attempting publication.
    pub fn set_cancel_probe(&mut self, probe: impl Fn(usize) -> bool + Send + Sync + 'static) {
        self.worker.analysis.cancel_probe = Some(Box::new(probe));
        stkcraft_trace::function_result("engine::AnalysisJob::set_cancel_probe", || {
            json!({
                "input":{"command":self.id},"output":{"period_state_calls":1}
            })
        });
    }

    /// Execute without a guard. A detached engine never mutates the live one.
    pub fn run(mut self) -> CompletedAnalysis {
        let _scope = self.worker.debug_trace_scope();
        let result = if self.inputs.progress.cancelled.load(Ordering::Acquire) {
            Err(EngineError::AnalysisCancelled)
        } else {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.worker.execute(self.id, &self.params)))
                .unwrap_or(Err(EngineError::AnalysisWorker))
        };
        stkcraft_trace::function_result("engine::AnalysisJob::run", || {
            json!({
                "input":{"command":self.id,"revision":self.worker.scenario_revision},
                "output":{"state_calls":self.inputs.progress.calls.load(Ordering::Relaxed),"staged":self.worker.analysis.export.is_some()},
                "error":result.as_ref().err().map(error_class)
            })
        });
        CompletedAnalysis {
            inputs: self.inputs,
            scenario: self.worker.scenario.take(),
            _permit: self.permit,
            result,
            export: self.worker.analysis.export.take(),
        }
    }
}

impl CompletedAnalysis {
    /// Only the final metadata check and link/rename need the original
    /// session lock. Report generation, compression and bulk writing do not.
    pub fn publish(mut self, engine: &Engine) -> Result<Value, EngineError> {
        let _scope = engine.debug_trace_scope();
        let staged = self.export.is_some();
        let result = (|| {
            if self.inputs.progress.cancelled.load(Ordering::Acquire) {
                return Err(EngineError::AnalysisCancelled);
            }
            if !self.inputs.matches(engine) {
                return Err(EngineError::StaleAnalysis);
            }
            // Even when the command revision still matches, a direct Rust
            // caller may have edited public scenario fields in place.
            if let (Some(snapshot), Some(live)) = (&self.scenario, &engine.scenario)
                && !snapshot.same_analysis_inputs(live)
            {
                return Err(EngineError::StaleAnalysis);
            }
            let value = self.result?;
            if let Some(file) = &mut self.export {
                engine.check_session_output(&file.destination)?;
                let temp = file.temporary.as_ref().ok_or(EngineError::AnalysisWorker)?;
                if FileStamp::read(&file.destination)? != self.inputs.destination {
                    return Err(EngineError::StaleAnalysis);
                }
                let failure = |e: std::io::Error| invalid_params(format!("path: cannot publish report: {}", e.kind()));
                if self.inputs.destination.is_none() {
                    // Claim a new destination without replacing a concurrent
                    // creator. Drop unlinks the staging name after success.
                    std::fs::hard_link(temp, &file.destination).map_err(failure)?;
                } else {
                    std::fs::rename(temp, &file.destination).map_err(failure)?;
                    file.temporary = None;
                }
            }
            Ok(value)
        })();
        stkcraft_trace::function_result("engine::CompletedAnalysis::publish", || {
            json!({
                "input":{"revision":engine.scenario_revision,"staged":staged,"state_calls":self.inputs.progress.calls.load(Ordering::Relaxed)},
                "output":{"published":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

impl PendingAnalysis {
    pub fn is_current(&self, engine: &Engine) -> bool {
        let current = self.inputs.matches(engine);
        stkcraft_trace::function_result("engine::PendingAnalysis::is_current", || {
            json!({
                "input":{"revision":engine.scenario_revision},"output":{"current":current}
            })
        });
        current
    }

    pub fn state_calls(&self) -> usize {
        let calls = self.inputs.progress.calls.load(Ordering::Relaxed);
        stkcraft_trace::function_result("engine::PendingAnalysis::state_calls", || {
            json!({
                "input":{"revision":self.inputs.revision.as_ref().map(|r|r.revision)},"output":{"calls":calls}
            })
        });
        calls
    }

    pub fn cancel(&self) {
        let previous = self.inputs.progress.cancelled.swap(true, Ordering::AcqRel);
        stkcraft_trace::function_result("engine::PendingAnalysis::cancel", || {
            json!({
                "input":{"already_requested":previous},"output":{"cancel_requested":true}
            })
        });
    }

    /// Wait at most `timeout` for the worker. A timeout leaves the handle live.
    /// Like try_finish, a ready result consumes the mailbox and checks the live scenario.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait_for(&mut self, engine: &Engine, timeout: Duration) -> Option<Result<Value, EngineError>> {
        use std::sync::mpsc::RecvTimeoutError;
        let result = match self.receiver.recv_timeout(timeout) {
            Ok(done) => Some(done.publish(engine)),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(EngineError::AnalysisWorker)),
        };
        stkcraft_trace::function_result("engine::PendingAnalysis::wait_for", || {
            json!({"input":{"revision":engine.scenario_revision,"timeout_s":timeout.as_secs_f64()},
                "output":{"ready":result.is_some()},"error":result.as_ref().and_then(|r|r.as_ref().err()).map(error_class)})
        });
        result
    }

    pub fn try_finish(&mut self, engine: &Engine) -> Option<Result<Value, EngineError>> {
        let result = match self.receiver.try_recv() {
            Ok(done) => Some(done.publish(engine)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(EngineError::AnalysisWorker)),
        };
        stkcraft_trace::function_result("engine::PendingAnalysis::try_finish", || {
            json!({
                "input":{"revision":engine.scenario_revision},"output":{"ready":result.is_some()},
                "error":result.as_ref().and_then(|r|r.as_ref().err()).map(error_class)
            })
        });
        result
    }
}

impl Drop for PendingAnalysis {
    fn drop(&mut self) {
        let previous = self.inputs.progress.cancelled.swap(true, Ordering::AcqRel);
        stkcraft_trace::function_result("engine::PendingAnalysis::drop", || {
            json!({
                "input":{"already_requested":previous},"output":{"closed":true}
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic interruption at the second real resolver call. This tests
    /// cancellation inside the solver, independently of OS scheduling latency.
    struct Interrupt {
        progress: Arc<Progress>,
        checkpoints: AtomicUsize,
        leak: AtomicBool,
    }
    impl stkcraft_trace::Sink for Interrupt {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            if fields.to_string().contains("private-site-name") {
                self.leak.store(true, Ordering::Relaxed);
            }
            if fields.get("function").and_then(Value::as_str) == Some("engine::analysis::Slot::checkpoint")
                && self.checkpoints.fetch_add(1, Ordering::Relaxed) == 1
            {
                self.progress.cancelled.store(true, Ordering::Release);
            }
        }
    }

    #[test]
    fn running_solver_observes_cancellation_without_reporting_a_physical_failure() {
        let mut engine = Engine::new();
        engine.execute("scenario.demo", &Value::Null).unwrap();
        engine.execute("object.create.facility", &json!({"name":"private-site-name","lat":1,"lon":2,"height":0,"body":"earth"})).unwrap();
        for (id, params) in [
            ("access.compute", json!({"from":"private-site-name","to":"ISS (ZARYA)","stopMinutes":60})),
            ("propagate.track", json!({"name":"private-site-name","minutes":5,"step":1})),
            ("propagate.track", json!({"name":"private-site-name","frame":"ecef","fromMinutes":0,"toMinutes":5,"sampleSeconds":60})),
            ("report.preview", json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":60})),
            ("report.generate", json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":60})),
        ] {
            let job = engine.prepare_analysis(id, params).unwrap();
            let capture =
                Arc::new(Interrupt { progress: job.inputs.progress.clone(), checkpoints: AtomicUsize::new(0), leak: AtomicBool::new(false) });
            let _trace = stkcraft_trace::install(capture.clone());
            let done = job.run();
            assert!(done.result.is_err());
            assert!(matches!(done.publish(&engine), Err(EngineError::AnalysisCancelled)));
            assert_eq!(capture.progress.calls.load(Ordering::Relaxed), 2);
            assert!(capture.checkpoints.load(Ordering::Relaxed) >= 3);
            assert!(!capture.leak.load(Ordering::Relaxed));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn bounded_analysis_wait_keeps_a_timed_out_handle_live_and_cancellable() {
        let mut e = Engine::new();
        e.execute("scenario.new", &json!({"name":"YARL"})).unwrap();
        e.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
        let args = json!({"name":"YARL","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37});
        let expected = e.execute("propagate.track", &args).unwrap();
        for cancel in [false, true] {
            let mut job = e.prepare_analysis("propagate.track", args.clone()).unwrap();
            let (ready, arrived) = sync_channel(1);
            let (go, wait) = sync_channel(1);
            let wait = std::sync::Mutex::new(wait);
            job.set_cancel_probe(move |n| {
                if n != 0 {
                    return false;
                }
                ready.send(()).is_err() || wait.lock().unwrap().recv_timeout(Duration::from_secs(10)).is_err()
            });
            let mut pending = job.start().unwrap();
            arrived.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(pending.wait_for(&e, Duration::ZERO).is_none());
            assert_eq!(pending.state_calls(), 0);
            assert!(matches!(e.prepare_analysis("propagate.track", args.clone()), Err(EngineError::AnalysisBusy)));
            if cancel {
                pending.cancel();
            }
            go.send(()).unwrap();
            let outcome = pending.wait_for(&e, Duration::from_secs(10)).unwrap();
            if cancel {
                assert!(matches!(outcome, Err(EngineError::AnalysisCancelled)));
            } else {
                assert_eq!(outcome.unwrap(), expected);
            }
            assert!(matches!(pending.wait_for(&e, Duration::from_secs(5)), Some(Err(EngineError::AnalysisWorker))));
        }
    }

    #[test]
    fn worker_failure_and_abandoned_ticket_do_not_keep_the_permit() {
        let engine = Engine::new();
        let mut job = engine.prepare_analysis("access.compute", Value::Null).unwrap();
        let command = job.worker.commands.iter_mut().find(|s| s.id == "access.compute").unwrap();
        command.run = |_, _| panic!("injected worker failure");
        assert!(matches!(job.run().publish(&engine), Err(EngineError::AnalysisWorker)));
        drop(engine.prepare_analysis("report.generate", Value::Null).unwrap());
        assert!(engine.prepare_analysis("access.compute", Value::Null).is_ok());
    }
}
