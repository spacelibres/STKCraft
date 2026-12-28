//! The native engine owns kernel policy, verification and publication.
//! This adapter only supplies the current focus and schedules repaint.
#![cfg(not(target_arch = "wasm32"))]
use stkcraft_engine::managed::{FocusLoader, LoadStatus};
use stkcraft_trace::{function_result, json};

pub struct ManagedKernels {
    loader: FocusLoader,
    pending: bool,
    focus: Option<&'static str>,
    pub status: Option<String>,
}

impl ManagedKernels {
    pub fn new(root: std::path::PathBuf) -> Result<Self, String> {
        let result = FocusLoader::new(&root).map(|loader| Self { loader, pending: true, focus: None, status: None });
        function_result("ui::ManagedKernels::new", || {
            json!({
                "input":{"source":"external_naif_catalog"},"output":{"created":result.is_ok()},"error":result.as_ref().err().map(|e|e.code())
            })
        });
        result.map_err(|e| e.to_string())
    }

    pub fn is_pending(&self, focus: &str) -> bool {
        let body = stkcraft_ephem::BodyCatalog::get(focus).map(|b| b.id);
        let pending = self.pending || body != self.focus;
        function_result("ui::ManagedKernels::is_pending", || json!({"input":{"focus":body,"selected":self.focus},"output":{"pending":pending}}));
        pending
    }

    pub fn update(&mut self, engine: &mut stkcraft_engine::Engine, focus: &str, ctx: &egui::Context) {
        self.focus = stkcraft_ephem::BodyCatalog::get(focus).map(|b| b.id);
        let was_pending = self.pending;
        let state = self.loader.poll(engine, focus);
        self.pending = matches!(state, LoadStatus::Pending);
        self.status = match state {
            LoadStatus::Pending => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                self.focus.map(|body| format!("Verifying NAIF · {body}"))
            }
            LoadStatus::Ready => None,
            LoadStatus::Failed(e) => {
                ctx.request_repaint_after(std::time::Duration::from_secs(2));
                Some(e.to_string())
            }
        };
        if was_pending != self.pending {
            ctx.request_repaint();
        }
        function_result("ui::ManagedKernels::update", || {
            json!({
                "input":{"focus":self.focus,"was_pending":was_pending},
                "output":{"pending":self.pending,"generation":engine.kernel_generation()},
                "error":match state{LoadStatus::Failed(e)=>Some(e.code()),_=>None}
            })
        });
    }
}

/// Compatibility entry point. New clients depend directly on stkcraft-engine.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_focused_kernels(engine: &mut stkcraft_engine::Engine, root: &std::path::Path, focus: &str) -> Result<(), String> {
    let result = stkcraft_engine::managed::load_focused_kernels(engine, root, focus);
    stkcraft_trace::function_result("ui::load_focused_kernels", || {
        stkcraft_trace::json!({
            "input":{"focus":stkcraft_ephem::BodyCatalog::get(focus).map(|b|b.id)},"output":{"loaded":result.is_ok(),"generation":engine.kernel_generation()},
            "error":result.as_ref().err().map(|e|e.code())
        })
    });
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_a_directory_retires_the_previous_loader_on_failure() {
        let mut app = crate::StkApp::new(std::sync::Arc::new(std::sync::Mutex::new(stkcraft_engine::Engine::new())));
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        app.set_kernel_directory(root.clone());
        assert!(app.managed_kernels.is_some());
        app.set_kernel_directory(root.join("Cargo.toml"));
        assert!(app.managed_kernels.is_none());
        assert!(app.status.contains("not_a_kernel_directory"));
    }

    #[test]
    fn synchronous_loading_reports_missing_selected_kernel() {
        let root = std::env::temp_dir().join(format!("stkcraft-empty-kernels-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut engine = stkcraft_engine::Engine::new();
        let error = load_focused_kernels(&mut engine, &root, "saturn").unwrap_err();
        assert!(error.contains("naif0012.tls"), "{error}");
        assert_eq!(engine.kernel_generation(), 0);
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn missing_managed_kernel_emits_actionable_log_without_directory() {
        let root = std::env::temp_dir().join(format!("stkcraft-kernel-log-{}", std::process::id()));
        let logs = root.join("logs");
        std::fs::create_dir_all(&root).unwrap();
        let mut engine = stkcraft_engine::Engine::new();
        engine.set_diagnostics(stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&logs, true).unwrap());
        let mut manager = ManagedKernels::new(root.clone()).unwrap();
        let ctx = egui::Context::default();
        manager.update(&mut engine, "earth", &ctx);
        assert!(manager.is_pending("earth"));
        for _ in 0..200 {
            manager.update(&mut engine, "earth", &ctx);
            if !manager.is_pending("earth") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(manager.status.as_ref().is_some_and(|s| s.contains("naif0012.tls")));
        assert!(!manager.is_pending("earth"), "failed files must not keep analysis waiting");
        let file = std::fs::read_dir(logs.join("error")).unwrap().next().unwrap().unwrap().path();
        let content = std::fs::read_to_string(file).unwrap();
        let events: Vec<serde_json::Value> = content.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let failure = events.iter().find(|event| event["event"] == "kernel.managed_failure").unwrap();
        assert_eq!(failure["level"], "ERROR");
        assert_eq!(failure["fields"]["reason"], "file_not_found");
        assert_eq!(failure["fields"]["kernel"], "naif0012.tls");
        assert!(!content.contains(&root.to_string_lossy().to_string()));
    }

    #[test]
    #[ignore = "requires local verified NAIF DE440s and SAT441 files"]
    fn real_kernel_focus_switch_loads_the_corresponding_satellites() {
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
    }
}
