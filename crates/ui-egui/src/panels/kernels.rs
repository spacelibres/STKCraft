//! STK `.sc` import and SPICE kernel panels.

use crate::*;

impl StkApp {
    pub(crate) fn format_import_report(&self, value: &serde_json::Value) -> String {
        let mut lines = Vec::new();
        let text = |value: &serde_json::Value, key: &str| value.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
        lines.push(format!("{}: {}", self.language.t("root"), text(value, "root")));
        lines.push(format!("{}: {}", self.language.t("main file"), text(value, "mainFile")));
        lines.push(format!("{}: {}", self.language.t("fidelity"), text(value, "fidelity")));
        if let Some(counts) = value.get("counts") {
            lines.push(format!(
                "{}: {} ({} {}), {} {}",
                self.language.t("Objects"),
                counts.get("objects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                self.language.t("importable"),
                counts.get("importableObjects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                self.language.t("unknown items"),
                counts.get("unknownItems").and_then(serde_json::Value::as_u64).unwrap_or(0)
            ));
        }
        if let Some(scenario) = value.get("scenario").filter(|scenario| scenario.is_object()) {
            lines.push(format!("{}: {} (v{})", self.language.t("Scenario"), text(scenario, "name"), text(scenario, "version")));
        }
        if let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) {
            for object in objects {
                lines.push(format!(
                    "  {} [{}] {}={}",
                    text(object, "name"),
                    text(object, "kind"),
                    self.language.t("importable"),
                    object.get("importable").and_then(serde_json::Value::as_bool).unwrap_or(false)
                ));
            }
        }
        if let Some(items) = value.get("unknownItems").and_then(serde_json::Value::as_array) {
            for item in items {
                lines.push(format!("  {} {} [{}]: {}", self.language.t("unknown"), text(item, "path"), text(item, "kind"), text(item, "reason")));
            }
        }
        if value.get("imported").and_then(serde_json::Value::as_bool).unwrap_or(false) {
            lines.push(format!(
                "{}: {}",
                self.language.t("imported objects"),
                value.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0)
            ));
            if let Some(issues) = value.get("importIssues").and_then(serde_json::Value::as_array) {
                for issue in issues {
                    if let Some(issue) = issue.as_str() {
                        lines.push(format!("  {}: {issue}", self.language.t("issue")));
                    }
                }
            }
        }
        lines.join("\n")
    }

    pub(crate) fn scan_stk_import(&mut self, import: bool) {
        let params = serde_json::json!({"path": self.stk_import_path, "import": import});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("scenario.import.sc", &params) {
            Ok(result) => {
                self.stk_import_report = self.format_import_report(&result);
                let objects = result.get("counts").and_then(|counts| counts.get("Objects")).and_then(serde_json::Value::as_u64).unwrap_or(0);
                let fidelity = result.get("fidelity").and_then(serde_json::Value::as_str).unwrap_or("?");
                self.stk_import_status = if import {
                    format!(
                        "{}: {} {} · {} {fidelity}",
                        self.language.t("STK import"),
                        self.language.t("imported"),
                        result.get("importedObjects").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        self.language.t("fidelity")
                    )
                } else {
                    format!(
                        "{}: {} {objects} · {} {fidelity}",
                        self.language.t("STK import"),
                        self.language.t("scanned"),
                        self.language.t("fidelity")
                    )
                };
            }
            Err(err) => {
                self.stk_import_report.clear();
                self.stk_import_status = format!("{}: {err}", self.language.t("STK import failed"));
            }
        }
    }

    pub(crate) fn refresh_kernels(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("kernel.list", &serde_json::Value::Null) {
            Ok(result) => {
                let mut lines = Vec::new();
                if let Some(kernels) = result.get("kernels").and_then(serde_json::Value::as_array) {
                    for kernel in kernels {
                        let path = kernel.get("path").and_then(serde_json::Value::as_str).unwrap_or("");
                        let kind = kernel.get("kind").and_then(serde_json::Value::as_str).unwrap_or("");
                        let bytes = kernel.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0);
                        let segments = kernel.get("segments").and_then(serde_json::Value::as_array).map(Vec::len).unwrap_or(0);
                        lines.push(format!("{kind} · {path} · {bytes} · {segments}"));
                    }
                }
                self.kernel_list_text = if lines.is_empty() { self.language.t("No kernels loaded").to_string() } else { lines.join("\n") };
                self.kernel_status =
                    format!("{}: {}", self.language.t("Kernels"), result.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0));
                self.kernel_list_generation = Some(engine.kernel_generation());
            }
            Err(err) => self.kernel_status = format!("{}: {err}", self.language.t("Kernel list failed")),
        }
    }

    pub(crate) fn refresh_kernels_if_changed(&mut self) {
        let generation = self.engine.lock().ok().map(|engine| engine.kernel_generation());
        if generation.is_some() && generation != self.kernel_list_generation {
            self.refresh_kernels();
        }
    }

    pub(crate) fn load_kernel(&mut self) {
        // Non-SPK expectation rejects a renamed SPK before hashing a potentially huge file on the UI thread.
        let mut params = serde_json::json!({"path": self.kernel_path, "expectedKind": "non-spk"});
        if !self.kernel_gm_sha256.trim().is_empty() {
            params["sha256"] = serde_json::json!(self.kernel_gm_sha256.trim());
        }
        let status = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("kernel.load", &params) {
                Ok(result) => format!(
                    "{}: {} ({})",
                    self.language.t("Kernel loaded"),
                    result.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                    result.get("kind").and_then(serde_json::Value::as_str).unwrap_or("?")
                ),
                Err(err) if err.to_string().contains("SPK requires an explicit SHA-256") => {
                    self.language.t("Use the manual SPK fields and expected SHA-256").to_string()
                }
                Err(err) => format!("{}: {err}", self.language.t("Kernel load failed")),
            }
        };
        self.refresh_kernels();
        self.kernel_status = status;
    }

    pub(crate) fn start_manual_spk(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Ok(engine) = self.engine.lock() else { return };
            self.manual_spk_loader.start(&engine, Path::new(&self.manual_spk_path), &self.manual_spk_sha256, ctx);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            self.manual_spk_loader.start_unavailable();
        }
    }

    pub(crate) fn query_kernel(&mut self) {
        let params = serde_json::json!({"target": self.kernel_target, "center": self.kernel_center, "et": self.kernel_et});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("kernel.state", &params) {
            Ok(result) => {
                let number = |key: &str| result.get(key).and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN);
                let Some(sources) = result.get("kernels").and_then(serde_json::Value::as_array) else {
                    self.kernel_state_text.clear();
                    self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                    return;
                };
                let mut source_text = Vec::with_capacity(sources.len());
                for source in sources {
                    let Some((path, hash, origin)) = source
                        .get("path")
                        .and_then(serde_json::Value::as_str)
                        .zip(source.get("sha256").and_then(serde_json::Value::as_str))
                        .zip(source.get("loadOrigin").and_then(serde_json::Value::as_str))
                        .map(|((path, hash), origin)| (path, hash, origin))
                    else {
                        self.kernel_state_text.clear();
                        self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                        return;
                    };
                    let origin_label = match origin {
                        "user-supplied" => self.language.t("User-supplied source"),
                        "managed-catalog" => self.language.t("Managed catalog"),
                        _ => origin,
                    };
                    source_text.push(format!(
                        "{}: {path}\nSHA-256: {hash}\n{}: {origin_label} ({origin})",
                        self.language.t("Kernel path"),
                        self.language.t("Kernel load origin")
                    ));
                }
                let Some((coordinate_convention, velocity_scale)) = result
                    .get("coordinateConvention")
                    .and_then(serde_json::Value::as_str)
                    .zip(result.get("velocityTimeScale").and_then(serde_json::Value::as_str))
                else {
                    self.kernel_state_text.clear();
                    self.kernel_status = self.language.t("Kernel source metadata unavailable").to_string();
                    return;
                };
                let sources = if source_text.is_empty() { self.language.t("No contributing kernels").to_string() } else { source_text.join("\n") };
                let coordinate_label = if coordinate_convention == "unverified" {
                    format!("{} ({coordinate_convention})", self.language.t("Unverified"))
                } else {
                    coordinate_convention.to_string()
                };
                self.kernel_state_text = format!(
                    "target {} center {} et {:.3}\nframe {}\nx {:.6} y {:.6} z {:.6} km\nvx {:.9} vy {:.9} vz {:.9} km/s\n{}: {}\n{}: {}\n{}\n{}",
                    result.get("target").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    result.get("center").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    number("et"),
                    result.get("frame").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    number("x"),
                    number("y"),
                    number("z"),
                    number("vx"),
                    number("vy"),
                    number("vz"),
                    self.language.t("Coordinate convention"),
                    coordinate_label,
                    self.language.t("Velocity time scale"),
                    velocity_scale,
                    sources,
                    self.language.t("SHA-256 confirms content identity, not the source's authority")
                );
                self.kernel_status = self.language.t("Kernel state: ok").to_string();
            }
            Err(err) => {
                self.kernel_state_text.clear();
                self.kernel_status = format!("{}: {err}", self.language.t("Kernel state failed"));
            }
        }
    }

    pub(crate) fn bind_kernel_gm(&mut self) {
        let Some(convention) = self.kernel_gm_convention else {
            self.kernel_status = self.language.t("Choose a dynamical convention").to_string();
            return;
        };
        if convention == DynamicalConvention::GeocentricTtScaled && self.kernel_gm_body != 399 {
            self.kernel_status = self.language.t("TT dynamical convention requires an Earth host").to_string();
            return;
        }
        let params = serde_json::json!({"body": self.kernel_gm_body, "path": self.kernel_path, "sha256": self.kernel_gm_sha256, "dynamicalConvention": convention});
        let Ok(mut engine) = self.engine.lock() else { return };
        match engine.execute("kernel.bind_gm", &params) {
            Ok(result) => {
                self.dirty = true;
                self.kernel_status = format!(
                    "{} · {}: {} · {}",
                    self.language.t("Host GM bound"),
                    self.language.t("User-supplied source"),
                    result.get("variable").and_then(serde_json::Value::as_str).unwrap_or(""),
                    result.get("sha256").and_then(serde_json::Value::as_str).unwrap_or("")
                );
            }
            Err(error) => self.kernel_status = format!("{}: {error}", self.language.t("Host GM binding failed")),
        }
    }

    pub(crate) fn draw_import(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Import STK .sc"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Path"));
            ui.add(egui::TextEdit::singleline(&mut self.stk_import_path).desired_width(200.0));
        });
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Search, 18., self.language.t("Scan")).clicked() {
                self.scan_stk_import(false);
            }
            if icons::button(ui, Icon::Import, 18., self.language.t("Import")).clicked() {
                self.scan_stk_import(true);
            }
        });
        stkcraft_trace::function_result(
            "ui::draw_import",
            || serde_json::json!({"input":{"path_supplied":!self.stk_import_path.is_empty()},"output":{"status":!self.stk_import_status.is_empty(),"report_bytes":self.stk_import_report.len()}}),
        );
        ui.label(&self.stk_import_status);
        egui::ScrollArea::vertical().max_height(160.0).id_salt("import-report").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.stk_import_report).desired_rows(8).desired_width(f32::INFINITY).interactive(false));
        });
    }

    pub(crate) fn draw_kernels(&mut self, ui: &mut egui::Ui) {
        let daily = egui::CollapsingHeader::new("IERS · finals2000A")
            .default_open(self.engine.lock().ok().is_some_and(|e| e.scenario.as_ref().is_some_and(|s| s.daily_eop().is_some())))
            .show(ui, |ui| self.draw_daily_eop(ui));
        stkcraft_trace::function_result("ui::StkApp::draw_kernels", || {
            json!({
               "input":{"pending_spk":self.manual_spk_loader.is_pending()},"output":{"daily_panel":daily.body_returned.is_some()}
            })
        });
        ui.heading(self.language.t("SPICE Kernels"));
        let manual_pending = self.manual_spk_loader.is_pending();
        ui.label(self.language.t("Manual SPK file"));
        ui.add_enabled(!manual_pending, egui::TextEdit::singleline(&mut self.manual_spk_path).desired_width(280.0));
        ui.label(self.language.t("Expected SPK SHA-256"));
        ui.add_enabled(!manual_pending, egui::TextEdit::singleline(&mut self.manual_spk_sha256).desired_width(280.0));
        ui.label(self.language.t("SHA-256 confirms content identity, not the source's authority"));
        if tool(ui, Icon::Success, self.language.t("Verify and load SPK"), !self.manual_spk_loader.is_pending(), false).clicked() {
            self.start_manual_spk(ui.ctx());
        }
        match &self.manual_spk_loader.status {
            manual_spk::Status::Idle => {}
            #[cfg(not(target_arch = "wasm32"))]
            manual_spk::Status::Pending => {
                ui.label(self.language.t("Verifying user-provided SPK in background"));
            }
            #[cfg(not(target_arch = "wasm32"))]
            manual_spk::Status::Loaded { path, sha256 } => {
                ui.label(self.language.t("User-provided SPK loaded; SHA-256 confirms content, not source"));
                ui.label(format!("{}: {path}", self.language.t("Verified SPK path")));
                ui.label(format!("SHA-256: {sha256}"));
                ui.label(self.language.t("The path may later point to changed content"));
            }
            #[cfg(not(target_arch = "wasm32"))]
            manual_spk::Status::Stale => {
                ui.label(self.language.t("Loaded kernels changed during verification; retry SPK loading"));
            }
            #[cfg(not(target_arch = "wasm32"))]
            manual_spk::Status::Failed(error) => {
                ui.label(format!("{}: {error}", self.language.t("SPK load failed")));
            }
            #[cfg(target_arch = "wasm32")]
            manual_spk::Status::Unavailable => {
                ui.label(self.language.t("Manual SPK loading is unavailable on web"));
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(self.language.t("Path"));
            ui.add(egui::TextEdit::singleline(&mut self.kernel_path).desired_width(200.0));
            if icons::button(ui, Icon::Load, 18., self.language.t("Load")).clicked() {
                self.load_kernel();
            }
            if icons::button(ui, Icon::Refresh, 18., self.language.t("Refresh")).clicked() {
                self.refresh_kernels();
            }
        });
        ui.label(&self.kernel_status);
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Refresh, 18., self.language.t("Refresh PCK verification")).clicked() {
                self.gm_validation.invalidate();
            }
            if let Some(snapshot) = self.gm_validation.snapshot() {
                ui.label(format!(
                    "{}: {} · {}",
                    self.language.t("PCK snapshot checked at"),
                    snapshot.checked_utc(),
                    self.language.t("Source file may have changed")
                ));
            } else {
                ui.label(self.language.t("PCK snapshot unavailable or pending"));
            }
        });
        ui.horizontal(|ui| {
            ui.label("SHA-256");
            ui.add(egui::TextEdit::singleline(&mut self.kernel_gm_sha256).desired_width(300.0));
        });
        draw_dynamical_convention(ui, self.language, "gm-convention", &mut self.kernel_gm_convention);
        ui.horizontal(|ui| {
            ui.label(self.language.t("Host NAIF ID"));
            ui.add(egui::DragValue::new(&mut self.kernel_gm_body).range(-1_000_000..=1_000_000));
            if icons::button(ui, Icon::Link, 18., self.language.t("Bind host GM")).clicked() {
                self.bind_kernel_gm();
            }
        });
        egui::ScrollArea::vertical().max_height(90.0).id_salt("kernel-list").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.kernel_list_text).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
        });
        ui.separator();
        ui.label(self.language.t("SPK state query"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut self.kernel_target).range(-1_000_000..=1_000_000).prefix("target "));
            ui.add(egui::DragValue::new(&mut self.kernel_center).range(-1_000_000..=1_000_000).prefix("center "));
            ui.add(egui::DragValue::new(&mut self.kernel_et).speed(1.0).prefix("et "));
            if icons::button(ui, Icon::Search, 18., self.language.t("Query")).clicked() {
                self.query_kernel();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut self.kernel_state_text).desired_rows(8).desired_width(f32::INFINITY).interactive(false));
    }
}
