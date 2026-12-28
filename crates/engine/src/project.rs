//! Authorized host selections for one detached project. Never persisted in a scene.
use crate::*;

/// A startup failure contains only a stable classification, never a file name,
/// a parsing error with project contents, or a caller-supplied string.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NativeProjectError {
    #[error("cannot load project ({0})")]
    Project(&'static str),
    #[error("project has no daily EOP binding")]
    MissingDaily,
    #[error("cannot bind daily EOP ({0})")]
    Daily(&'static str),
}

#[derive(Default)]
pub(crate) struct BoundFiles {
    pub(crate) oem: HashMap<stkcraft_scenario::OemSource, PathBuf>,
    pub(crate) eop: Option<PathBuf>,
    pub(crate) gm: HashMap<i32, (GmBinding, PathBuf)>,
    pub(crate) cio: Vec<PathBuf>,
}

/// OEM files selected independently by the authorized host. Neither variant
/// is a command parameter or a field in a project file.
pub enum ProjectOems<'a> {
    /// Compatibility mode. A lone path cannot choose between multiple satellites.
    Single(&'a Path),
    /// Pairs of lowercase SHA-256 and absolute local path, in any order.
    /// Only referenced digests are opened. An empty slice disables OEM provisioning.
    BySha256(&'a [(&'a str, &'a Path)]),
}

/// Host-only provisioning for a single session. The host authorizes each file
/// independently of the document. No command or project field selects a path.
pub struct ProjectSources<'a> {
    pub oems: ProjectOems<'a>,
    pub eop: Option<&'a Path>,
    /// Lowercase SHA-256 and absolute text PCK path. GM is checked on use.
    pub gm_pcks: &'a [(&'a str, &'a Path)],
    /// Native directory containing the three pinned IERS 2010 tables.
    pub cio_directory: Option<&'a Path>,
}

impl Engine {
    /// Open an explicitly selected, trusted native project through scenario.load.
    /// An explicit EOP selection is required to match the saved policy. Load both
    /// in isolation so failure preserves the exact live scene, history and files.
    /// For untrusted portable projects use a detached scene with ProjectSources.
    pub fn open_native_project(&mut self, path: &Path, daily: Option<&Path>) -> Result<Value, NativeProjectError> {
        use NativeProjectError::{Daily, MissingDaily, Project};
        let _trace = self.debug_trace_scope();
        let result = (|| {
            let text = path.to_str().ok_or(Project("encoding"))?;
            let params = json!({"path":text});
            let Some(file) = daily else {
                return self.execute("scenario.load", &params).map_err(|e| Project(error_class(&e)));
            };
            // Never transfer private snapshot tables to a different project.
            // Only the host's global CIO selection may be reused on startup.
            let mut next = Engine::new();
            if self.project_files.cio.is_empty() {
                next.cio = self.cio.clone();
            }
            if matches!(self.gm_policy, GmSnapshotPolicy::Published(_)) {
                next.gm_policy = GmSnapshotPolicy::Published(None);
            }
            let mut info = next.execute("scenario.load", &params).map_err(|e| Project(error_class(&e)))?;
            let scene = next.require_scenario().map_err(|e| Project(error_class(&e)))?;
            if scene.daily_eop().is_none() {
                return Err(MissingDaily);
            }
            if !local_source_path(file) || file.as_os_str().is_empty() {
                return Err(Daily("path"));
            }
            let selected = std::path::absolute(file).map_err(|_| Daily("path"))?;
            let bound = next.restore_project_eop(&selected).map_err(|e| Daily(error_class(&e)))?;
            info["eop"] = bound["eop"].clone();

            // Publication has no fallible operations. Preserve host kernels,
            // diagnostics and pending worker identity. Reloading is one revision.
            self.reset_history();
            self.scenario = next.scenario;
            self.minutes = next.minutes;
            self.oem_sources = next.oem_sources;
            self.project_files = Arc::new(BoundFiles { eop: Some(selected), ..Default::default() });
            self.scenario_revision = self.scenario_revision.saturating_add(1);
            Ok(info)
        })();
        stkcraft_trace::function_result("engine::Engine::open_native_project", || {
            json!({"input":{"project_bytes":path.as_os_str().len(),"daily_requested":daily.is_some()},
                "output":{"opened":result.is_ok(),"revision":self.scenario_revision,
                    "start_minutes_tai":result.as_ref().ok().map(|_|self.minutes),
                    "daily_sha256":result.as_ref().ok().and_then(|_|self.scenario.as_ref()?.daily_eop()).map(|(d,_)|&d.sha256)},
                "error":result.as_ref().err().map(|e|match e {Project(_)=>"project",MissingDaily=>"missing_daily",Daily(_)=>"daily_eop"})})
        });
        result
    }

    // Host restoration uses exactly the command loader, without a user edit.
    // Omitting replace, allowPredicted and rotationModel preserves the saved policy.
    fn restore_project_eop(&mut self, path: &Path) -> Result<Value, EngineError> {
        let result = (|| {
            let text = path.to_str().ok_or_else(|| invalid_params("invalid daily EOP path encoding"))?;
            let (saved, _) = self.require_scenario()?.daily_eop().ok_or_else(|| invalid_params("missing daily EOP binding"))?;
            let params = json!({"path":text,"sha256":saved.sha256});
            cmd_eop_load(self, &params)
        })();
        stkcraft_trace::function_result("engine::Engine::restore_project_eop", || {
            let scene = self.scenario.as_ref();
            let source = scene.and_then(|s| s.daily_eop()).map(|(d, _)| d);
            json!({"input":{"sha256":source.map(|d|&d.sha256),"allow_predicted":source.map(|d|d.allow_predicted),
                    "rotation_model":scene.map(|s|s.earth_rotation().model()),"path_bytes":path.as_os_str().len()},
                  "output":{"bound":result.is_ok()},"error_class":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// Start a fresh session from a decoded, detached project. The host must
    /// authorize the project and select any absolute local paths independently.
    /// A single path is only used with one OEM satellite. For an explicit
    /// multi-source selection use [`Self::from_project_sources`].
    pub fn from_project_snapshot(scene: Scenario, oem: Option<&Path>, eop: Option<&Path>) -> Result<Self, EngineError> {
        let count = scene.satellites.len();
        let selection = oem.map_or(ProjectOems::BySha256(&[]), ProjectOems::Single);
        let result = Self::from_project_sources(scene, selection, eop);
        stkcraft_trace::function_result("engine::Engine::from_project_snapshot", || {
            let engine = result.as_ref().ok();
            json!({"input":{"satellites":count,"oem_supplied":oem.is_some(),"eop_supplied":eop.is_some()},
               "output":{"start_tai_minutes":engine.map(|e| e.minutes),
                  "oem_verified":engine.map(|e|e.oem_sources.values().filter(|r|r.is_ok()).count()),
                  "eop_verified":engine.and_then(|e|e.scenario.as_ref()?.daily_eop()).map(|(_,t)|t.is_some())},
               "error_class":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// Restore a detached project after host authorization. Check the entire
    /// selection before I/O. Missing or mismatched files disable dependent
    /// computations only. GM remains detached. Paths never enter saved history.
    pub fn from_project_sources(scene: Scenario, oems: ProjectOems<'_>, eop: Option<&Path>) -> Result<Self, EngineError> {
        let count = scene.satellites.len();
        let (mode, supplied) = match oems {
            ProjectOems::Single(_) => ("single", 1),
            ProjectOems::BySha256(files) => ("sha256", files.len()),
        };
        let result = ProjectSources { oems, eop, gm_pcks: &[], cio_directory: None }.open(scene);
        stkcraft_trace::function_result("engine::Engine::from_project_sources", || {
            let engine = result.as_ref().ok();
            json!({"input":{"satellites":count,"selection":mode,"oem_files":supplied,"eop_supplied":eop.is_some()},
               "output":{"start_tai_minutes":engine.map(|e| e.minutes),
                  "oem_selected":engine.map(|e|e.project_files.oem.len()),
                  "oem_verified":engine.map(|e|e.oem_sources.values().filter(|r|r.is_ok()).count()),
                  "eop_verified":engine.and_then(|e|e.scenario.as_ref()?.daily_eop()).map(|(_,t)|t.is_some())},
               "error_class":result.as_ref().err().map(error_class)})
        });
        result
    }
}

impl<'a> ProjectSources<'a> {
    /// Open a fresh session after authorization. Reject malformed selections before I/O.
    /// Missing or mismatched data leaves the affected computations unavailable.
    pub fn open(self, mut scene: Scenario) -> Result<Engine, EngineError> {
        let Self { oems, eop, gm_pcks, cio_directory } = self;
        let count = scene.satellites.len();
        let model = scene.earth_rotation().model();
        let supplied = match oems {
            ProjectOems::Single(_) => 1,
            ProjectOems::BySha256(files) => files.len(),
        };
        let result: Result<Engine, EngineError> = (|| {
            if scene.detach_source_paths()?
                || scene.daily_eop().is_some_and(|(_, table)| table.is_some())
                || matches!(scene.earth_rotation(), stkcraft_frames::EarthRotation::Iers2010(Some(_)))
            {
                return Err(invalid_params("expected a detached project snapshot"));
            }
            let valid = |p: &Path| p.is_absolute() && stkcraft_scenario::validate_scenario_path(p).is_ok() && local_source_path(p);
            if eop.is_some_and(|path| !valid(path)) || cio_directory.is_some_and(|path| !valid(path)) {
                return Err(invalid_params("project data requires absolute host paths"));
            }
            #[cfg(target_arch = "wasm32")]
            if cio_directory.is_some() {
                return Err(invalid_params("CIO directory provisioning requires a native host"));
            }
            let index = |files: &'a [(&'a str, &'a Path)], limit: usize| {
                if files.len() > limit {
                    return Err(invalid_params("too many host file selections"));
                }
                let mut paths = HashMap::new();
                for &(digest, path) in files {
                    if !valid(path) || !stkcraft_scenario::is_canonical_source_digest(digest) {
                        return Err(invalid_params("expected a lowercase SHA-256 and absolute host path"));
                    }
                    if paths.insert(digest, path).is_some() {
                        return Err(invalid_params("duplicate SHA-256 selection"));
                    }
                }
                Ok(paths)
            };
            let mut selected = BoundFiles::default();
            let mut sources = scene.satellites.iter().filter_map(|sat| sat.orbit_source.oem());
            match oems {
                ProjectOems::Single(path) => {
                    if !valid(path) {
                        return Err(invalid_params("project data requires absolute host paths"));
                    }
                    if let (Some(source), None) = (sources.next(), sources.next()) {
                        selected.oem.insert(source.clone(), path.to_owned());
                    }
                }
                ProjectOems::BySha256(files) => {
                    let paths = index(files, stkcraft_scenario::MAX_OEM_SOURCES)?;
                    for source in sources {
                        if let Some(path) = paths.get(source.sha256.as_str()) {
                            // A file can be used under several interpolation policies.
                            selected.oem.entry(source.clone()).or_insert_with(|| path.to_path_buf());
                        }
                    }
                }
            }
            let paths = index(gm_pcks, stkcraft_scenario::MAX_GM_FILES)?;
            for binding in &scene.gm_bindings {
                if let Some(path) = paths.get(binding.sha256.to_ascii_lowercase().as_str()) {
                    selected.gm.insert(binding.naif_id, (binding.clone(), path.to_path_buf()));
                }
            }
            let mut engine = Engine::new();
            engine.minutes = scene.analysis_minutes()?.0;
            if scene.daily_eop().is_some() {
                selected.eop = eop.map(Path::to_owned);
                #[cfg(not(target_arch = "wasm32"))]
                if model == stkcraft_frames::CIO_MODEL
                    && eop.is_some()
                    && let Some(dir) = cio_directory
                {
                    selected.cio = stkcraft_frames::CIO_TABLES.iter().map(|(name, _)| dir.join(name)).collect();
                    let _ = engine.bind_cio_directory(dir);
                }
            }
            engine.project_files = Arc::new(selected);
            engine.scenario = Some(scene);
            engine.verify_oem_sources();
            if let Some(path) = eop.filter(|_| engine.project_files.eop.is_some()) {
                // Detached snapshots retain independent inertial computations
                // when the selected file is unavailable or mismatched.
                let _ = engine.restore_project_eop(path);
            }
            Ok(engine)
        })();
        stkcraft_trace::function_result("engine::ProjectSources::open", || {
            let engine = result.as_ref().ok();
            json!({"input":{"satellites":count,"oem_files":supplied,"eop_supplied":eop.is_some(),"rotation_model":model,
                    "gm_pcks":gm_pcks.len(),"cio_supplied":cio_directory.is_some()},
               "output":{"start_tai_minutes":engine.map(|e| e.minutes),
                  "oem_verified":engine.map(|e|e.oem_sources.values().filter(|r|r.is_ok()).count()),
                  "gm_selected":engine.map(|e|e.project_files.gm.len()),"cio_verified":engine.map(|e|e.cio.is_some()),
                  "eop_verified":engine.and_then(|e|e.scenario.as_ref()?.daily_eop()).map(|(_,t)|t.is_some())},
               "error_class":result.as_ref().err().map(error_class)})
        });
        result
    }
}
