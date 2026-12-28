//! Host-selected NAIF sets. Capture cheap immutable handles under the engine
//! lock, verify outside it, then publish an entire set or leave it untouched.
use crate::*;
use stkcraft_ephem::kernel_catalog::{Catalog, CatalogError, Entry, read_native};
use stkcraft_trace::function_result;

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error("{file}: {reason}")]
    File { file: String, sha256: String, reason: &'static str },
    #[error("{0}")]
    Session(&'static str),
}

impl LoadError {
    // The diagnostics mapping is observed at every traced public boundary.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Catalog(error) => error.0,
            Self::File { reason, .. } | Self::Session(reason) => reason,
        }
    }
}

pub struct KernelDirectory {
    root: PathBuf,
    catalog: Catalog,
}

pub struct FocusLoad {
    root: PathBuf,
    entries: Vec<Entry>,
    owner: Arc<()>,
    revision: u64,
    current: Vec<Arc<LoadedKernel>>,
    diagnostics: Option<diagnostics::Diagnostics>,
}

pub struct VerifiedFocus {
    owner: Arc<()>,
    revision: u64,
    previous: usize,
    kernels: Vec<Arc<LoadedKernel>>,
    additions: Vec<Entry>,
}

impl KernelDirectory {
    /// Read only the bounded manifest and resolve the trusted directory.
    pub fn open(root: &Path) -> Result<Self, LoadError> {
        let result = (|| {
            let root = root.canonicalize().map_err(|_| LoadError::Session("kernel_directory_unavailable"))?;
            if !root.is_dir() {
                return Err(LoadError::Session("not_a_kernel_directory"));
            }
            let catalog = Catalog::parse(&read_native()?)?;
            Ok(Self { root, catalog })
        })();
        function_result("engine::KernelDirectory::open", || {
            json!({
                "input":{"source":"external_naif_catalog"},"output":{"opened":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }

    /// Snapshot just the loaded set. No new file is touched by this operation.
    pub fn request(&self, engine: &Engine, focus: &str) -> Result<FocusLoad, LoadError> {
        let _scope = engine.debug_trace_scope();
        let result = self
            .catalog
            .for_focus(focus)
            .map(|entries| FocusLoad {
                root: self.root.clone(),
                entries: entries.into_iter().cloned().collect(),
                owner: engine.kernel_load_identity.clone(),
                revision: engine.scenario_revision,
                current: engine.kernels.clone(),
                diagnostics: engine.diagnostics.clone(),
            })
            .map_err(LoadError::from);
        function_result("engine::KernelDirectory::request", || {
            json!({
                "input":{"focus":stkcraft_ephem::BodyCatalog::get(focus).map(|b|b.id),"generation":engine.kernel_generation(),"revision":engine.scenario_revision},
                "output":{"files":result.as_ref().ok().map(|v|v.entries.len())},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }
}

impl FocusLoad {
    /// All filesystem work, including LSK parsing, runs here. Reuse verified
    /// in-memory sources only when kind, canonical location and digest agree.
    pub fn verify(self) -> Result<VerifiedFocus, LoadError> {
        let _scope = self.diagnostics.map(|log| stkcraft_trace::install(Arc::new(log)));
        let previous = self.current.len();
        let count = self.entries.len();
        let result = (|| {
            let mut kernels = self.current;
            let mut additions = Vec::new();
            let mut seen = BTreeSet::new();
            for entry in self.entries {
                let error = |reason| LoadError::File { file: entry.file.clone(), sha256: entry.sha256.clone(), reason };
                let path = self.root.join(&entry.file).canonicalize().map_err(|e| {
                    error(match e.kind() {
                        std::io::ErrorKind::NotFound => "file_not_found",
                        std::io::ErrorKind::PermissionDenied => "permission_denied",
                        _ => "path_resolution_failed",
                    })
                })?;
                if !path.starts_with(&self.root) {
                    return Err(error("path_outside_kernel_directory"));
                }
                if !seen.insert(path.clone()) {
                    return Err(error("duplicate_resolved_path"));
                }
                let time = entry.group == "time";
                if let Some(existing) = kernels.iter().find(|k| k.path == path) {
                    let required = if time { "lsk" } else { "spk" };
                    if existing.kind() != required || !existing.content_sha256.eq_ignore_ascii_case(&entry.sha256) {
                        return Err(error("loaded_source_conflict"));
                    }
                    if time {
                        validate_managed_lsk(existing).map_err(|_| error("invalid_time_model"))?;
                    }
                    continue;
                }
                if kernels.len() >= MAX_LOADED_KERNELS {
                    return Err(error("kernel_capacity"));
                }
                let metadata = path.metadata().map_err(|_| error("kernel_io_failed"))?;
                if !metadata.is_file() || (time && metadata.len() > 1024 * 1024) {
                    return Err(error("invalid_kernel_file"));
                }
                let expected = if time { KernelExpectation::NonSpk } else { KernelExpectation::Spk };
                let mut candidate = read_kernel_file(&path, expected, Some(&entry.sha256)).map_err(|e| {
                    error(match e {
                        EngineError::Spice(SpiceError::Integrity(_)) => "integrity_check_failed",
                        EngineError::Spice(SpiceError::Io(_)) => "kernel_io_failed",
                        EngineError::Spice(SpiceError::Unsupported(_)) => "unsupported_kernel",
                        _ => "malformed_kernel",
                    })
                })?;
                if time {
                    validate_managed_lsk(&candidate).map_err(|_| error("invalid_time_model"))?;
                }
                candidate.origin = KernelLoadOrigin::Managed;
                check_kernel_capacity(&kernels, &candidate).map_err(|_| error("kernel_capacity"))?;
                // Never re-prioritize a manual source or depend on worker completion order.
                let at = kernels.iter().position(|k| k.origin == KernelLoadOrigin::Manual || k.path > candidate.path).unwrap_or(kernels.len());
                kernels.insert(at, Arc::new(candidate));
                additions.push(entry);
            }
            Ok(VerifiedFocus { owner: self.owner, revision: self.revision, previous, kernels, additions })
        })();
        function_result("engine::FocusLoad::verify", || {
            json!({
                "input":{"generation":previous,"files":count,"revision":self.revision},
                "output":result.as_ref().ok().map(|v|json!({"added":v.additions.len(),"kernel_set_sha256":hex_digest(&kernel_set_identity(&v.kernels))})),
                "error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }
}

impl VerifiedFocus {
    /// Commit to the captured session only. Kernels are append-only. A changed
    /// count invalidates the staged vector even when all requested paths match.
    pub fn install(self, engine: &mut Engine) -> Result<(), LoadError> {
        let _scope = engine.debug_trace_scope();
        let result = if !Arc::ptr_eq(&self.owner, &engine.kernel_load_identity) {
            Err(LoadError::Session("wrong_kernel_session"))
        } else if self.revision != engine.scenario_revision || self.previous != engine.kernel_generation() {
            Err(LoadError::Session("stale_kernel_set"))
        } else {
            if !self.additions.is_empty() {
                engine.kernels = self.kernels;
                if let Some(scene) = &mut engine.scenario {
                    scene.invalidate_state_sources();
                }
                for entry in &self.additions {
                    engine.record_managed_kernel_loaded(&entry.file, &entry.sha256);
                }
            }
            Ok(())
        };
        function_result("engine::VerifiedFocus::install", || {
            json!({
                "input":{"generation":self.previous,"revision":self.revision,"additions":self.additions.len()},
                "output":{"generation":engine.kernel_generation(),"applied":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }
}

impl ProjectSources<'_> {
    /// Open a detached snapshot with the reviewed DE440s and naif0012 pair.
    /// The authorized native host chooses a local directory. Neither the
    /// project nor a compute command can select files. When requested this
    /// pair is mandatory: never publish a partially equipped session.
    pub fn open_with_planetary_base(self, scene: Scenario, root: &Path) -> Result<Engine, EngineError> {
        let result = (|| {
            if !root.is_absolute() || !local_source_path(root) || stkcraft_scenario::validate_scenario_path(root).is_err() {
                return Err(invalid_params("expected an absolute local kernel directory"));
            }
            let mut engine = self.open(scene)?;
            let directory = KernelDirectory::open(root).map_err(|e| invalid_params(e.code()))?;
            if !local_source_path(&directory.root) {
                return Err(invalid_params("kernel directory must resolve locally"));
            }
            directory
                .request(&engine, "earth")
                .and_then(FocusLoad::verify_project_base)
                .and_then(|base| base.install(&mut engine))
                .map_err(|e| invalid_params(e.code()))?;
            Ok(engine)
        })();
        function_result("engine::ProjectSources::open_with_planetary_base", || {
            json!({
                "input":{"source":modules::propagation::lunisolar::SPK_SHA256,"time":modules::propagation::lunisolar::LSK_SHA256},
                "output":{"kernels":result.as_ref().ok().map(Engine::kernel_generation),"start_tai_minutes":result.as_ref().ok().map(|e|e.minutes)},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

impl FocusLoad {
    // The runtime catalog can be overridden by the operator. Require the
    // model's reviewed pair before touching any catalog-selected file.
    fn verify_project_base(self) -> Result<VerifiedFocus, LoadError> {
        use modules::propagation::lunisolar::{LSK_SHA256, SPK_SHA256};
        let count = self.entries.len();
        let approved = count == 2
            && [("time", "naif0012.tls", LSK_SHA256), ("sun", "de440s.bsp", SPK_SHA256)]
                .iter()
                .all(|&(group, file, digest)| self.entries.iter().any(|e| e.group == group && e.file == file && e.sha256 == digest));
        let result = if approved { self.verify() } else { Err(LoadError::Session("unexpected_planetary_base")) };
        function_result("engine::FocusLoad::verify_project_base", || {
            json!({
                "input":{"entries":count,"spk":SPK_SHA256,"lsk":LSK_SHA256},
                "output":{"approved":approved,"verified":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }
}

/// Synchronous entry point for headless clients. Interactive hosts can use
/// KernelDirectory::request, FocusLoad::verify and VerifiedFocus::install.
pub fn load_focused_kernels(engine: &mut Engine, root: &Path, focus: &str) -> Result<(), LoadError> {
    let _scope = engine.debug_trace_scope();
    let result = KernelDirectory::open(root).and_then(|d| d.request(engine, focus)).and_then(FocusLoad::verify).and_then(|v| v.install(engine));
    if let Err(LoadError::File { file, sha256, reason }) = &result {
        engine.record_managed_kernel_failure(file, sha256, reason);
    }
    function_result("engine::managed::load_focused_kernels", || {
        json!({
            "input":{"focus":stkcraft_ephem::BodyCatalog::get(focus).map(|b|b.id)},
            "output":{"generation":engine.kernel_generation(),"applied":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
        })
    });
    result
}

/// A single-flight native loader for interactive clients. Missing or changed
/// files are probed on a worker. File metadata is a retry hint only.
pub struct FocusLoader {
    directory: KernelDirectory,
    owner: std::sync::Weak<()>,
    focus: Option<&'static str>,
    worker: Option<Worker>,
    state: LoadStatus,
    retry: Option<(std::time::Instant, Signatures)>,
}

#[derive(Debug)]
pub enum LoadStatus {
    Pending,
    Ready,
    Failed(LoadError),
}

type Signatures = Vec<Option<(u64, Option<std::time::SystemTime>, bool)>>;
struct Worker {
    obsolete: bool,
    receiver: std::sync::mpsc::Receiver<WorkerReply>,
}
struct WorkerReply {
    signatures: Signatures,
    result: Option<Result<VerifiedFocus, LoadError>>,
}

impl FocusLoader {
    pub fn new(root: &Path) -> Result<Self, LoadError> {
        let result = KernelDirectory::open(root).map(|directory| Self {
            directory,
            owner: Default::default(),
            focus: None,
            worker: None,
            state: LoadStatus::Pending,
            retry: None,
        });
        function_result("engine::FocusLoader::new", || {
            json!({
                "input":{"source":"external_naif_catalog"},"output":{"created":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }

    /// Called by the host under its normal session lock. A change of focus
    /// retires even a result already waiting in the completion channel.
    pub fn poll(&mut self, engine: &mut Engine, focus: &str) -> &LoadStatus {
        let _scope = engine.debug_trace_scope();
        let body = stkcraft_ephem::BodyCatalog::get(focus).map(|b| b.id);
        let owner = Arc::downgrade(&engine.kernel_load_identity);
        let changed = !owner.ptr_eq(&self.owner) || self.focus != body;
        if changed {
            self.owner = owner;
            self.focus = body;
            self.state = LoadStatus::Pending;
            self.retry = None;
            if let Some(worker) = &mut self.worker {
                worker.obsolete = true;
            }
        }
        if let Some(worker) = &self.worker {
            let obsolete = worker.obsolete;
            let reply = match worker.receiver.try_recv() {
                Ok(reply) => Some(reply),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(WorkerReply { signatures: vec![], result: Some(Err(LoadError::Session("worker_disconnected"))) })
                }
            };
            if let Some(reply) = reply {
                self.worker = None;
                // This module is excluded on wasm. Only native workers use wall-clock backoff.
                #[allow(clippy::disallowed_methods)]
                let completed = std::time::Instant::now();
                if !obsolete {
                    if let Some(result) = reply.result {
                        self.state = match result.and_then(|verified| verified.install(engine)) {
                            Ok(()) => LoadStatus::Ready,
                            Err(LoadError::Session("stale_kernel_set")) => LoadStatus::Pending,
                            Err(error) => {
                                if let LoadError::File { file, sha256, reason } = &error {
                                    engine.record_managed_kernel_failure(file, sha256, reason);
                                    self.retry = Some((completed, reply.signatures));
                                }
                                LoadStatus::Failed(error)
                            }
                        };
                    } else {
                        self.retry = Some((completed, reply.signatures));
                    }
                }
            }
        }
        let retry = self.retry.as_ref().is_some_and(|(since, _)| since.elapsed() >= std::time::Duration::from_secs(2));
        if self.worker.is_none() && (matches!(self.state, LoadStatus::Pending) || retry) {
            let signatures = self.retry.take().map(|(_, s)| s);
            match self.directory.request(engine, focus).and_then(|request| request.start(signatures)) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => self.state = LoadStatus::Failed(error),
            }
        }
        function_result("engine::FocusLoader::poll", || {
            json!({
                "input":{"focus":body,"changed":changed,"retry":retry,"revision":engine.scenario_revision},
                "output":{"worker":self.worker.is_some(),"ready":matches!(self.state,LoadStatus::Ready),"generation":engine.kernel_generation()},
                "error":match &self.state{LoadStatus::Failed(e)=>Some(e.code()),_=>None}
            })
        });
        &self.state
    }
}

impl FocusLoad {
    fn start(self, previous: Option<Signatures>) -> Result<Worker, LoadError> {
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let files = self.entries.len();
        let retry = previous.is_some();
        let result = std::thread::Builder::new()
            .name("stkcraft-naif-loader".into())
            .spawn(move || {
                let signatures: Signatures = self
                    .entries
                    .iter()
                    .map(|e| {
                        let path = self.root.join(&e.file);
                        path.metadata().ok().map(|m| (m.len(), m.modified().ok(), m.is_file()))
                    })
                    .collect();
                let result = (previous.as_ref() != Some(&signatures)).then(|| self.verify());
                let _ = sender.send(WorkerReply { signatures, result });
            })
            .map(|_| Worker { obsolete: false, receiver })
            .map_err(|_| LoadError::Session("worker_start_failed"));
        function_result("engine::FocusLoad::start", || {
            json!({
                "input":{"files":files,"retry":retry},"output":{"started":result.is_ok()},"error":result.as_ref().err().map(LoadError::code)
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif")
    }

    fn detached() -> ProjectSources<'static> {
        ProjectSources { oems: ProjectOems::BySha256(&[]), eop: None, gm_pcks: &[], cio_directory: None }
    }

    #[test]
    fn project_base_rejects_ambiguous_sources_before_file_access() {
        let rows = propagation_trace::capture(|| {
            let scene = Scenario::empty("private-project");
            for root in [PathBuf::from("private-path"), std::env::temp_dir().join("../private-path"), PathBuf::from("//private-path/data")] {
                let Err(error) = detached().open_with_planetary_base(scene.clone(), &root) else { panic!() };
                assert!(!error.to_string().contains("private-"));
            }
            let dir = KernelDirectory {
                root: std::env::temp_dir().join("unavailable-test-base"),
                catalog: Catalog::parse(include_str!("../../../assets/naif/kernels.tsv")).unwrap(),
            };
            for mode in ["missing", "extra", "swapped", "digest", "file"] {
                let mut request = dir.request(&Engine::new(), "earth").unwrap();
                let original = request.entries[0].clone();
                match mode {
                    "missing" => {
                        request.entries.pop();
                    }
                    "extra" => request.entries.push(original),
                    "swapped" => request.entries[1] = original,
                    "digest" => request.entries[0].sha256 = "0".repeat(64),
                    _ => request.entries[0].file = "private-path.tls".into(),
                }
                assert!(matches!(request.verify_project_base(), Err(LoadError::Session("unexpected_planetary_base"))));
            }
        });
        assert!(rows.iter().any(|r| r["function"] == "engine::ProjectSources::open_with_planetary_base" && r["error"] == "invalid_params"));
        assert!(rows.iter().any(|r| r["function"] == "engine::FocusLoad::verify_project_base" && r["error"] == "unexpected_planetary_base"));
        assert!(!rows.iter().any(|r| r["function"] == "engine::FocusLoad::verify"));
        assert!(!serde_json::to_string(&rows).unwrap().contains("private-"));
    }

    #[test]
    #[ignore = "requires verified DE440s and naif0012.tls"]
    fn project_base_is_atomic_and_does_not_modify_the_saved_snapshot() {
        let rows = propagation_trace::capture(|| {
            let scene = Scenario::empty("project");
            let raw = scene.to_json_bytes().unwrap();
            let dir = root().canonicalize().unwrap();
            let mut engine = detached().open_with_planetary_base(scene.clone(), &dir).unwrap();
            let plain = detached().open(scene).unwrap();
            assert_eq!(plain.kernel_generation(), 0);
            assert_eq!(engine.kernel_generation(), 2);
            assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), raw);
            let summary = engine.execute("kernel.list", &json!({"summary":true})).unwrap();
            let key = &summary["loadedKernelSetSha256"];
            let state = engine.execute("kernel.state", &json!({"target":399,"center":0,"et":0,"expectedKernelSetSha256":key})).unwrap();
            assert_eq!(state["loadedKernelSetSha256"], *key);
            assert_eq!(state["velocityTimeScale"], "TDB");
            assert_eq!(state["kernels"][0]["frame1Axes"], "icrf");
            assert!(state["kernels"][0].get("path").is_none());
        });
        for name in ["engine::ProjectSources::open_with_planetary_base", "engine::FocusLoad::verify_project_base"] {
            assert!(rows.iter().any(|r| r["function"] == name && r["error"].is_null()), "{name}");
        }
    }

    fn settle(loader: &mut FocusLoader, e: &mut Engine, focus: &str) {
        for _ in 0..6000 {
            loader.poll(e, focus);
            if loader.worker.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("kernel worker did not settle");
    }

    #[test]
    fn managed_directory_rejects_missing_and_invalid_focus_and_retries_files() {
        let dir = std::env::temp_dir().join(format!("stk-ephem-probe-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        assert!(FocusLoader::new(&dir.join("absent")).is_err());
        let mut loader = FocusLoader::new(&dir).unwrap();
        let mut e = Engine::new();
        assert!(matches!(loader.poll(&mut e, "no body"), LoadStatus::Failed(_)));
        settle(&mut loader, &mut e, "earth");
        assert!(matches!(&loader.state,LoadStatus::Failed(err) if err.code()=="file_not_found"));
        // A failed result stays terminal until a worker observes a change.
        let retry = |loader: &mut FocusLoader| {
            let since = &mut loader.retry.as_mut().unwrap().0;
            *since -= Duration::from_secs(3);
        };
        retry(&mut loader);
        settle(&mut loader, &mut e, "earth");
        assert!(matches!(&loader.state,LoadStatus::Failed(err) if err.code()=="file_not_found"));
        // A directory in the required file slot is invalid input, never ephemeris evidence.
        let bad = dir.join("naif0012.tls");
        std::fs::create_dir(&bad).unwrap();
        retry(&mut loader);
        settle(&mut loader, &mut e, "earth");
        assert!(matches!(&loader.state,LoadStatus::Failed(err) if err.code()=="invalid_kernel_file"));
        assert_eq!(e.kernel_generation(), 0);
        std::fs::remove_dir(bad).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn managed_summary_is_strict_and_binds_before_state_evaluation() {
        let mut e = Engine::new();
        let summary = e.execute("kernel.list", &json!({"summary":true})).unwrap();
        let digest = &summary["loadedKernelSetSha256"];
        assert_eq!(digest.as_str().unwrap().len(), 64);
        assert_eq!(summary["kernels"], json!([]));
        assert_eq!(e.execute("kernel.list", &Value::Null).unwrap(), json!({"count":0,"kernels":[]}));
        for invalid in [Value::Null, json!(1), json!("true")] {
            assert!(e.execute("kernel.list", &json!({"summary":invalid})).is_err());
            assert!(e.execute("kernel.state", &json!({"target":399,"et":0.,"expectedKernelSetSha256":invalid})).is_err());
        }
        assert!(matches!(
            e.execute("kernel.state", &json!({"target":399,"et":0.,"expectedKernelSetSha256":"0".repeat(64)})),
            Err(EngineError::StaleAnalysis)
        ));
        assert!(matches!(
            e.execute("kernel.state", &json!({"target":399,"et":0.,"expectedKernelSetSha256":digest})),
            Err(EngineError::InvalidParams(_))
        ));
    }

    #[test]
    #[ignore = "requires verified DE440s and naif0012.tls"]
    fn managed_focus_rejects_obsolete_clients_and_preserves_manual_priority() {
        let mut e = Engine::new();
        e.execute("scenario.new", &json!({})).unwrap();
        let directory = KernelDirectory::open(&root()).unwrap();
        let prepare = |engine: &Engine| directory.request(engine, "moon").unwrap().verify().unwrap();
        let before = e.scene_revision().unwrap();
        let wrong = prepare(&e);
        let mut other = Engine::new();
        assert_eq!(wrong.install(&mut other).unwrap_err().code(), "wrong_kernel_session");
        assert_eq!(other.kernel_generation(), 0);
        let stale = prepare(&e);
        let time = root().join("naif0012.tls").canonicalize().unwrap();
        let sha = "678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b";
        e.execute("kernel.load", &json!({"path":time,"expectedKind":"non-spk","sha256":sha})).unwrap();
        let manual = e.scene_revision().unwrap();
        assert_ne!(before, manual);
        assert_eq!(stale.install(&mut e).unwrap_err().code(), "stale_kernel_set");
        assert_eq!(e.scene_revision().unwrap(), manual);
        let ready = prepare(&e);
        ready.install(&mut e).unwrap();
        let live = e.scene_revision().unwrap();
        let list = e.execute("kernel.list", &json!({"summary":true})).unwrap();
        assert_eq!(list["loadedKernelSetSha256"], live.kernel_set_sha256());
        assert_eq!(list["count"], 2);
        assert!(validate_managed_lsk(e.kernels.first().unwrap()).is_err());
        assert!(validate_managed_lsk(e.kernels.last().unwrap()).is_ok());
        assert_eq!(list["kernels"][0]["loadOrigin"], "managed-catalog");
        assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
        assert_eq!(list["kernels"][1]["sha256"], sha);
        assert!(!list.to_string().contains("path"));
        prepare(&e).install(&mut e).unwrap();
        assert_eq!(e.scene_revision().unwrap(), live);
        let old = prepare(&e);
        e.execute("scenario.new", &json!({"name":"replacement"})).unwrap();
        assert_eq!(old.install(&mut e).unwrap_err().code(), "stale_kernel_set");
        assert_eq!(e.kernel_generation(), 2);
        assert!(matches!(
            e.execute("kernel.state", &json!({"target":399,"et":0.,"expectedKernelSetSha256":manual.kernel_set_sha256()})),
            Err(EngineError::StaleAnalysis)
        ));
    }

    #[test]
    #[ignore = "requires verified DE440s and naif0012.tls"]
    fn managed_focus_change_discards_unpublished_result() {
        let mut loader = FocusLoader::new(&root()).unwrap();
        let mut engine = Engine::new();
        assert!(matches!(loader.poll(&mut engine, "earth"), LoadStatus::Pending));
        settle(&mut loader, &mut engine, "unknown");
        assert!(matches!(&loader.state, LoadStatus::Failed(_)));
        assert_eq!(engine.kernel_generation(), 0);
        settle(&mut loader, &mut engine, "moon");
        assert!(matches!(&loader.state, LoadStatus::Ready));
        assert_eq!(engine.kernel_generation(), 2);
    }
}
