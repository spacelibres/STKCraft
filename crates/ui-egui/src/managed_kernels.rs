//! External, hash-pinned kernel catalog and bounded background loader.

#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Clone, Debug)]
struct Entry {
    group: String,
    file: String,
    sha256: String,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn parse_catalog(input: &str) -> Result<Vec<Entry>, String> {
    let __trace =
        stkcraft_trace::begin("ui::managed_kernels::parse_catalog", || stkcraft_trace::json!({"input_bytes":input.len(),"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut entries = Vec::new();
        for line in input.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let columns: Vec<_> = line.split('\t').collect();
            let [group, file, sha256] = columns.as_slice() else { return Err("invalid kernel catalog row".into()) };
            if entries.len() >= 128
                || (*group != "time" && stkcraft_ephem::BodyCatalog::get(group).is_none())
                || file.len() > 128
                || !if *group == "time" { file.ends_with(".tls") } else { file.ends_with(".bsp") }
                || !file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
                || *file == ".bsp"
                || file.starts_with('.')
                || sha256.len() != 64
                || !sha256.bytes().all(|b| b.is_ascii_hexdigit())
                || entries.iter().any(|entry: &Entry| entry.file.eq_ignore_ascii_case(file))
            {
                return Err("invalid or duplicate kernel catalog entry".into());
            }
            entries.push(Entry { group: (*group).into(), file: (*file).into(), sha256: (*sha256).into() });
        }
        if !entries.iter().any(|entry| entry.group == "sun") {
            return Err("kernel catalog has no planetary base".into());
        }
        Ok(entries)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => stkcraft_trace::json!({"status":"ok","entry_count":v.len()}),
            Err(_) => stkcraft_trace::json!({"status":"error"}),
        }
    });
    __result
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn files_for_focus<'a>(entries: &'a [Entry], focus: &str) -> Vec<&'a str> {
    let __trace =
        stkcraft_trace::begin("ui::managed_kernels::files_for_focus", || stkcraft_trace::json!({"entry_count":entries.len(),"focus_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let Some(body) = stkcraft_ephem::BodyCatalog::get(focus) else { return Vec::new() };
        let group = if body.parent == Some("sun") { body.id } else { body.parent.unwrap_or(body.id) };
        entries
            .iter()
            .filter(|entry| entry.group == "time" || entry.group == "sun" || entry.group == group)
            .map(|entry| entry.file.as_str())
            .collect()
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"selected_count":value.len(),"paths_redacted":true})
    });
    __result
}

#[cfg(not(target_arch = "wasm32"))]
type WorkerResult = Result<stkcraft_engine::VerifiedSpk, (&'static str, String)>;

#[cfg(not(target_arch = "wasm32"))]
pub struct ManagedKernels {
    root: std::path::PathBuf,
    entries: Vec<Entry>,
    attempted: std::collections::BTreeSet<String>,
    failures: std::collections::BTreeMap<String, String>,
    signatures: std::collections::BTreeMap<String, Option<(u64, Option<std::time::SystemTime>)>>,
    worker: Option<(String, std::sync::mpsc::Receiver<WorkerResult>)>,
    pub status: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ManagedKernels {
    pub fn new(root: std::path::PathBuf) -> Result<Self, String> {
        let __trace = stkcraft_trace::begin("ui::managed_kernels::new", || stkcraft_trace::json!({"root_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let root = root.canonicalize().map_err(|error| format!("kernel directory {}: {error}", root.display()))?;
            if !root.is_dir() {
                return Err("kernel directory is not a directory".into());
            }
            let catalog = stkcraft_render::load_kernel_catalog().map_err(|error| error.to_string())?;
            let entries = parse_catalog(&catalog)?;
            Ok(Self {
                root,
                entries,
                attempted: Default::default(),
                failures: Default::default(),
                signatures: Default::default(),
                worker: None,
                status: None,
            })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => stkcraft_trace::json!({"status":"ok","entry_count":v.entries.len()}),
                Err(_) => stkcraft_trace::json!({"status":"error"}),
            }
        });
        __result
    }

    pub fn is_pending(&self) -> bool {
        let __trace = stkcraft_trace::begin("ui::managed_kernels::is_pending", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.worker.is_some())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"pending":value})
        });
        __result
    }

    pub fn update(&mut self, engine: &mut stkcraft_engine::Engine, focus: &str, ctx: &egui::Context) {
        let __trace = stkcraft_trace::begin(
            "ui::managed_kernels::update",
            || stkcraft_trace::json!({"focus_redacted":true,"entry_count":self.entries.len(),"pending":self.is_pending()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if let Some((name, receiver)) = &self.worker {
                match receiver.try_recv() {
                    Ok(result) => {
                        let name = name.clone();
                        self.worker = None;
                        let result =
                            result.and_then(|kernel| engine.install_verified_spk(kernel).map_err(|error| ("installation_failed", error.to_string())));
                        if let Err((reason, error)) = result {
                            if let Some(entry) = self.entries.iter().find(|entry| entry.file == name) {
                                engine.record_managed_kernel_failure(&entry.file, &entry.sha256, reason);
                            }
                            self.failures.insert(name, error);
                        } else if let Some(entry) = self.entries.iter().find(|entry| entry.file == name) {
                            engine.record_managed_kernel_loaded(&entry.file, &entry.sha256);
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        if let Some(entry) = self.entries.iter().find(|entry| entry.file == *name) {
                            engine.record_managed_kernel_failure(&entry.file, &entry.sha256, "worker_disconnected");
                        }
                        self.failures.insert(name.clone(), "kernel loading worker stopped".into());
                        self.worker = None;
                    }
                }
            }
            let names = files_for_focus(&self.entries, focus);
            for name in &names {
                if self.failures.contains_key(*name) {
                    let current = file_signature(&self.root.join(name));
                    if self.signatures.get(*name) != Some(&current) {
                        self.attempted.remove(*name);
                        self.failures.remove(*name);
                    }
                }
            }
            let system =
                stkcraft_ephem::BodyCatalog::get(focus).map(|body| if body.parent == Some("sun") { body.id } else { body.parent.unwrap_or(body.id) });
            let missing_catalog = system
                .filter(|group| *group != "earth" && *group != "sun")
                .filter(|group| stkcraft_ephem::BodyCatalog::children(group).next().is_some())
                .filter(|group| !self.entries.iter().any(|entry| entry.group == *group));
            self.status = names
                .iter()
                .find_map(|name| self.failures.get(*name).cloned())
                .or_else(|| missing_catalog.map(|group| format!("No verified satellite SPK catalog entry for {group}")));
            if names.iter().any(|name| self.failures.contains_key(*name)) {
                ctx.request_repaint_after(std::time::Duration::from_secs(2));
            }
            if self.worker.is_some() {
                return;
            }
            let Some(entry) =
                self.entries.iter().find(|entry| names.contains(&entry.file.as_str()) && !self.attempted.contains(&entry.file)).cloned()
            else {
                return;
            };
            self.attempted.insert(entry.file.clone());
            let path = self.root.join(&entry.file);
            self.signatures.insert(entry.file.clone(), file_signature(&path));
            if engine.has_kernel_path(&path) {
                ctx.request_repaint();
                return;
            }
            let resolved = match path.canonicalize() {
                Ok(path) if path.starts_with(&self.root) => path,
                Ok(_) => {
                    engine.record_managed_kernel_failure(&entry.file, &entry.sha256, "path_outside_kernel_directory");
                    self.failures.insert(entry.file, "kernel path escapes its configured directory".into());
                    ctx.request_repaint();
                    return;
                }
                Err(error) => {
                    let reason = match error.kind() {
                        std::io::ErrorKind::NotFound => "file_not_found",
                        std::io::ErrorKind::PermissionDenied => "permission_denied",
                        _ => "path_resolution_failed",
                    };
                    engine.record_managed_kernel_failure(&entry.file, &entry.sha256, reason);
                    self.failures.insert(entry.file, format!("{}: {error}", path.display()));
                    ctx.request_repaint();
                    return;
                }
            };
            if entry.group == "time" {
                match engine.install_verified_lsk(&resolved, &entry.sha256) {
                    Ok(()) => engine.record_managed_kernel_loaded(&entry.file, &entry.sha256),
                    Err(error) => {
                        engine.record_managed_kernel_failure(&entry.file, &entry.sha256, managed_kernel_error(&error));
                        self.failures.insert(entry.file, error.to_string());
                    }
                }
                ctx.request_repaint();
                return;
            }
            let (sender, receiver) = std::sync::mpsc::sync_channel(1);
            let repaint = ctx.clone();
            let name = entry.file.clone();
            let trace_sink = stkcraft_trace::current_sink();
            match std::thread::Builder::new().name("stkcraft-naif-loader".into()).spawn(move || {
                stkcraft_trace::with_inherited_sink(trace_sink, || {
                    let result = stkcraft_engine::Engine::prepare_verified_spk(&resolved, &entry.sha256)
                        .map_err(|error| (managed_kernel_error(&error), error.to_string()));
                    let _ = sender.send(result);
                    repaint.request_repaint();
                });
            }) {
                Ok(_) => {
                    self.status = Some(format!("Verifying {name}"));
                    self.worker = Some((name, receiver));
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(error) => {
                    if let Some(entry) = self.entries.iter().find(|entry| entry.file == name) {
                        engine.record_managed_kernel_failure(&entry.file, &entry.sha256, "worker_start_failed");
                    }
                    self.failures.insert(name, format!("kernel loader: {error}"));
                }
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"pending":self.is_pending(),"failure_count":self.failures.len(),"status_present":self.status.is_some()})
        });
        __result
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn managed_kernel_error(error: &stkcraft_engine::EngineError) -> &'static str {
    let trace = stkcraft_trace::begin(
        "ui::managed_kernels::managed_kernel_error",
        || serde_json::json!({"error_kind":format!("{:?}",std::mem::discriminant(error))}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let result = (|| {
        use stkcraft_engine::EngineError;
        use stkcraft_ephem::spice::SpiceError;
        match error {
            EngineError::Spice(SpiceError::Integrity(_)) => "integrity_check_failed",
            EngineError::Spice(SpiceError::Malformed(_)) => "malformed_kernel",
            EngineError::Spice(SpiceError::Unsupported(_)) => "unsupported_kernel",
            EngineError::Spice(SpiceError::Io(_)) => "kernel_io_failed",
            _ => "kernel_load_failed",
        }
    })();
    stkcraft_trace::finish(trace, || serde_json::json!({"category":result}));
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn file_signature(path: &std::path::Path) -> Option<(u64, Option<std::time::SystemTime>)> {
    let __trace = stkcraft_trace::begin("ui::managed_kernels::file_signature", || stkcraft_trace::json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| std::fs::metadata(path).ok().map(|metadata| (metadata.len(), metadata.modified().ok())))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"available":value.is_some(),"size_bytes":value.map(|v|v.0)})
    });
    __result
}

/// Synchronous counterpart for headless exports, using the same verified catalog as the UI.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_focused_kernels(engine: &mut stkcraft_engine::Engine, root: &std::path::Path, focus: &str) -> Result<(), String> {
    let __trace =
        stkcraft_trace::begin("ui::managed_kernels::load_focused_kernels", || stkcraft_trace::json!({"root_redacted":true,"focus_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let manager = ManagedKernels::new(root.to_path_buf())?;
        let names = files_for_focus(&manager.entries, focus);
        if names.is_empty() {
            return Err(format!("no verified kernel catalog entry for {focus}"));
        }
        let body = stkcraft_ephem::BodyCatalog::get(focus).ok_or_else(|| format!("unknown body {focus}"))?;
        let group = if body.parent == Some("sun") { body.id } else { body.parent.unwrap_or(body.id) };
        if group != "sun"
            && group != "earth"
            && stkcraft_ephem::BodyCatalog::children(group).next().is_some()
            && !manager.entries.iter().any(|entry| entry.group == group)
        {
            return Err(format!("no verified satellite SPK catalog entry for {group}"));
        }
        let mut prepared = Vec::new();
        for entry in manager.entries.iter().filter(|entry| names.contains(&entry.file.as_str())) {
            let path = manager.root.join(&entry.file);
            if engine.has_kernel_path(&path) {
                continue;
            }
            let resolved = path.canonicalize().map_err(|error| format!("{}: {error}", path.display()))?;
            if !resolved.starts_with(&manager.root) {
                return Err(format!("kernel path escapes its directory: {}", path.display()));
            }
            if entry.group == "time" {
                engine.install_verified_lsk(&resolved, &entry.sha256).map_err(|error| error.to_string())?;
            } else {
                prepared.push(stkcraft_engine::Engine::prepare_verified_spk(&resolved, &entry.sha256).map_err(|error| error.to_string())?);
            }
        }
        for kernel in prepared {
            engine.install_verified_spk(kernel).map_err(|error| error.to_string())?;
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => stkcraft_trace::json!({"status":"ok"}),
            Err(_) => stkcraft_trace::json!({"status":"error"}),
        }
    });
    __result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_rejects_path_escape_duplicate_and_bad_hash() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::managed_kernels::catalog_rejects_path_escape_duplicate_and_bad_hash", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let hash = "a".repeat(64);
            assert!(parse_catalog(&format!("saturn\t../bad.bsp\t{hash}\n")).is_err());
            assert!(parse_catalog(&format!("saturn\tsat.bsp\t{hash}\nsaturn\tsat.bsp\t{hash}\n")).is_err());
            assert!(parse_catalog("saturn\tsat.bsp\tnot-a-hash\n").is_err());
            assert!(parse_catalog(&format!("saturn\tsat.bsp\t{hash}\n")).is_err(), "a planetary base is required");
            let rows = parse_catalog(&format!("sun\tde440s.bsp\t{hash}\nsaturn\tsat441.bsp\t{hash}\n")).unwrap();
            assert_eq!(files_for_focus(&rows, "titan"), vec!["de440s.bsp", "sat441.bsp"]);
            assert_eq!(files_for_focus(&rows, "moon"), vec!["de440s.bsp"]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn synchronous_loading_reports_missing_selected_kernel() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::managed_kernels::synchronous_loading_reports_missing_selected_kernel", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = std::env::temp_dir().join(format!("stkcraft-empty-kernels-{}", std::process::id()));
            std::fs::create_dir_all(&root).unwrap();
            let mut engine = stkcraft_engine::Engine::new();
            let error = load_focused_kernels(&mut engine, &root, "saturn").unwrap_err();
            assert!(error.contains("naif0012.tls"), "{error}");
            assert_eq!(engine.kernel_generation(), 0);
            std::fs::remove_dir(&root).unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_managed_kernel_emits_actionable_log_without_directory() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::managed_kernels::missing_managed_kernel_emits_actionable_log_without_directory", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = std::env::temp_dir().join(format!("stkcraft-kernel-log-{}", std::process::id()));
            let logs = root.join("logs");
            std::fs::create_dir_all(&root).unwrap();
            let mut engine = stkcraft_engine::Engine::new();
            engine.set_diagnostics(stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&logs, true).unwrap());
            let mut manager = ManagedKernels::new(root.clone()).unwrap();
            manager.update(&mut engine, "earth", &egui::Context::default());
            let file = std::fs::read_dir(logs.join("error")).unwrap().next().unwrap().unwrap().path();
            let content = std::fs::read_to_string(file).unwrap();
            let events: Vec<serde_json::Value> = content.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
            let failure = events.iter().find(|event| event["event"] == "kernel.managed_failure").unwrap();
            assert_eq!(failure["level"], "ERROR");
            assert_eq!(failure["fields"]["reason"], "file_not_found");
            assert_eq!(failure["fields"]["kernel"], "naif0012.tls");
            assert!(!content.contains(&root.to_string_lossy().to_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn a_missing_kernel_is_retried_when_the_file_appears() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::managed_kernels::a_missing_kernel_is_retried_when_the_file_appears", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = std::env::temp_dir().join(format!("stkcraft-kernel-retry-{}", std::process::id()));
            std::fs::create_dir_all(&root).unwrap();
            if root.join("de440s.bsp").exists() {
                std::fs::remove_file(root.join("de440s.bsp")).unwrap();
            }
            let mut manager = ManagedKernels::new(root.clone()).unwrap();
            // Isolate SPK retry behavior; the LSK has its own verified-loading tests.
            manager.entries.retain(|entry| entry.group != "time");
            let mut engine = stkcraft_engine::Engine::new();
            let ctx = egui::Context::default();
            manager.update(&mut engine, "earth", &ctx);
            assert!(manager.failures.contains_key("de440s.bsp"));
            std::fs::write(root.join("de440s.bsp"), b"not a kernel").unwrap();
            manager.update(&mut engine, "earth", &ctx);
            assert!(manager.worker.is_some(), "a newly available file must be verified without restarting");
            for _ in 0..100 {
                manager.update(&mut engine, "earth", &ctx);
                if manager.worker.is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(manager.worker.is_none());
            std::fs::remove_file(root.join("de440s.bsp")).unwrap();
            std::fs::remove_dir(root).unwrap();
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    #[ignore = "requires local verified NAIF DE440s and SAT441 files"]
    fn real_kernel_focus_switch_loads_the_corresponding_satellites() {
        let __trace =
            stkcraft_trace::begin("crates::ui-egui::src::managed_kernels::real_kernel_focus_switch_loads_the_corresponding_satellites", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
            let mut manager = ManagedKernels::new(root.clone()).unwrap();
            let mut engine = stkcraft_engine::Engine::new();
            let ctx = egui::Context::default();
            for _ in 0..2400 {
                manager.update(&mut engine, "earth", &ctx);
                if engine.has_kernel_path(&root.join("de440s.bsp")) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert!(engine.has_kernel_path(&root.join("de440s.bsp")), "{:?}", manager.status);
            assert!(!engine.has_kernel_path(&root.join("sat441.bsp")));
            for _ in 0..2400 {
                manager.update(&mut engine, "titan", &ctx);
                if engine.has_kernel_path(&root.join("sat441.bsp")) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert!(engine.has_kernel_path(&root.join("sat441.bsp")), "{:?}", manager.status);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
