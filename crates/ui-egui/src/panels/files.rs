//! Scenario files and object create, rename and delete actions.

use crate::*;

impl StkApp {
    pub(crate) fn remember_recent(&mut self, path: &Path) {
        let text = path.to_string_lossy().to_string();
        self.recent_projects.retain(|existing| existing != &text);
        self.recent_projects.insert(0, text);
        self.recent_projects.truncate(8);
        save_recent_projects(&self.recent_projects);
    }

    pub(crate) fn select_first_satellite(&mut self) {
        let shared = self.engine.clone();
        let locked = shared.lock();
        let scene = locked.as_ref().ok().and_then(|e| e.scenario.as_ref());
        if let Some((s, sat)) = scene.and_then(|s| s.satellites.first().map(|sat| (s, sat))) {
            self.remember_object(s, ObjectRef::Satellite(sat));
        } else {
            self.refresh_selection(None);
        }
        stkcraft_trace::function_result(
            "ui::select_first_satellite",
            || json!({"input":{"scene":scene.is_some()},"output":{"selected":self.selected.is_some()},"error":locked.is_err()}),
        );
    }

    pub(crate) fn new_scenario(&mut self) {
        let name = self.language.t("New Scenario").to_string();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("scenario.new", &json!({"name": name})) {
            Ok(_) => {
                self.selected = None;
                self.dirty = false;
                self.save_path.clear();
                self.status = self.language.t("New Scenario").to_string();
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("New Scenario")),
        }
    }

    pub(crate) fn sample_scenario(&mut self) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.demo", &Default::default()).or_else(|_| engine.execute("scenario.sample", &Default::default()))
        };
        match result {
            Ok(_) => {
                self.select_first_satellite();
                self.dirty = false;
                self.status = self.language.t("Load sample").to_string();
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Load sample")),
        }
    }

    pub(crate) fn open_path(&mut self, path: &std::path::Path) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                stkcraft_trace::function_result(
                    "ui::StkApp::open_path",
                    || json!({"input":{"path_bytes":path.as_os_str().len()},"output":{"opened":false},"error":"lock"}),
                );
                return;
            };
            engine.open_native_project(path, None)
        };
        stkcraft_trace::function_result(
            "ui::StkApp::open_path",
            || json!({"input":{"path_bytes":path.as_os_str().len()},"output":{"opened":result.is_ok()},"error":result.is_err()}),
        );
        match result {
            Ok(info) => {
                self.select_first_satellite();
                self.dirty = false;
                self.save_path = path.to_string_lossy().to_string();
                self.remember_recent(path);
                self.status = format!("{} {}", self.language.t("Open…"), path.display());
                if let Some(bindings) = info.get("gmBindings").and_then(serde_json::Value::as_array) {
                    let failures: Vec<String> = bindings
                        .iter()
                        .filter_map(|binding| {
                            let status = binding.get("status")?.as_str()?;
                            (!status.starts_with("content matched;") && !status.contains("pending background PCK verification"))
                                .then(|| format!("{}: {status}", binding.get("variable").and_then(serde_json::Value::as_str).unwrap_or("?")))
                        })
                        .collect();
                    if !failures.is_empty() {
                        self.status = format!("{}: {}", self.language.t("PCK binding unavailable"), failures.join("; "));
                    }
                }
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Open…")),
        }
    }

    pub(crate) fn save_to_path(&mut self, path: &std::path::Path) {
        let result = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            engine.execute("scenario.save", &json!({"path": path.to_string_lossy()}))
        };
        match result {
            Ok(result) => {
                self.save_path = path.to_string_lossy().to_string();
                self.remember_recent(path);
                self.dirty = false;
                self.status = format!(
                    "{} {} ({} bytes)",
                    self.language.t("Saved"),
                    path.display(),
                    result.get("bytes").and_then(serde_json::Value::as_u64).unwrap_or(0)
                );
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Save")),
        }
    }

    pub(crate) fn save_current(&mut self) {
        let path = self.save_path.trim().to_string();
        if path.is_empty() {
            self.save_as_dialog();
        } else {
            self.save_to_path(std::path::Path::new(&path));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).pick_file() {
            self.request_file(PendingFile::Open(path));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_as_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().add_filter("STKCraft", &["stkcraft"]).save_file() {
            self.request_file(PendingFile::SaveAs(path));
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn open_dialog(&mut self) {
        self.status = "Opening local files is not available on web yet".to_string();
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn save_as_dialog(&mut self) {
        self.status = "Saving local files is not available on web yet".to_string();
    }

    /// `object.import.oem` from a menu or the palette: choose the file, then run the command. Only
    /// this interactive path opens a dialog; programmatic calls pass `path` directly. Tested from the
    /// chosen path on in `unit_tests/oem_import_ui_tests.rs`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn import_oem_dialog(&mut self) {
        let path = rfd::FileDialog::new().add_filter("CCSDS OEM", &["oem", "txt", "xml"]).pick_file();
        stkcraft_trace::function_result(
            "ui::import_oem_dialog",
            || stkcraft_trace::json!({"input":{"format":"OEM"},"output":{"selected":path.is_some()}}),
        );
        if let Some(path) = path {
            self.import_oem_path(&path);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn import_oem_dialog(&mut self) {
        self.status = "Importing local OEM files is not available on web yet".to_string();
    }

    /// Run `object.import.oem` for a chosen file and report the satellite and its coverage, or the
    /// refusal, in the status line. The satellite name defaults to the OEM OBJECT_NAME.
    #[cfg(any(not(target_arch = "wasm32"), test))]
    pub(crate) fn import_oem_path(&mut self, path: &std::path::Path) {
        let params = serde_json::json!({"path":path.display().to_string()});
        let reply = self
            .engine
            .lock()
            .map_err(|_| "engine unavailable".to_string())
            .and_then(|mut engine| engine.execute("object.import.oem", &params).map_err(|err| err.to_string()));
        let exact = reply
            .as_ref()
            .ok()
            .and_then(|v| v.get("segments"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|rows| rows.iter().any(|s| s.get("methodSource").and_then(serde_json::Value::as_str) == Some("samplesOnly")));
        stkcraft_trace::function_result("ui::import_oem_path", || {
            stkcraft_trace::json!({
                "input":{"path_bytes":path.as_os_str().len()},"output":{"imported":reply.is_ok(),"samples_only":exact},
                "error":reply.is_err().then_some("import_failed")
            })
        });
        self.status = match reply {
            Ok(result) => {
                let text = |v: &serde_json::Value| v.as_str().unwrap_or("?").to_string();
                let notice =
                    if exact { format!("{} ", self.language.t("Segments without interpolation support exact samples only.")) } else { String::new() };
                format!(
                    "{}{}: {} ({} – {})",
                    notice,
                    self.language.t("OEM imported"),
                    text(&result["object"]),
                    text(&result["coverage"]["startUtc"]),
                    text(&result["coverage"]["stopUtc"])
                )
            }
            Err(err) => format!("{}: {err}", self.language.t("OEM import failed")),
        };
    }

    pub(crate) fn request_file(&mut self, action: PendingFile) {
        self.pending_file = Some(action);
    }

    pub(crate) fn run_file_action(&mut self, action: PendingFile) {
        match action {
            PendingFile::New => self.new_scenario(),
            PendingFile::Sample => self.sample_scenario(),
            PendingFile::OpenDialog => self.open_dialog(),
            PendingFile::Open(path) => self.open_path(&path),
            PendingFile::Save => self.save_current(),
            PendingFile::SaveAsDialog => self.save_as_dialog(),
            PendingFile::SaveAs(path) => self.save_to_path(&path),
        }
    }

    pub(crate) fn begin_create(&mut self, kind: CreateKind) {
        self.create_dialog = Some(CreateDialog::new(kind));
    }

    pub(crate) fn request_object_action(&mut self, action: ObjectAction) {
        self.pending_object = Some(action);
    }

    pub(crate) fn confirm_delete_object(&mut self) {
        let outcome = (|| {
            let Some((name, expected)) = self.confirm_delete.take() else { return "no_target" };
            let shared = self.engine.clone();
            let Ok(mut engine) = shared.lock() else { return "lock" };
            if engine.scene_revision().as_ref() != Some(&expected) {
                self.status = self.language.t("Inputs changed. Run again.").into();
                return "stale";
            }
            match engine.execute("object.delete", &json!({"name":name})) {
                Ok(_) => {
                    self.dirty = true;
                    self.refresh_selection(engine.scenario.as_ref());
                    self.hidden.remove(&name);
                    self.status = format!("{} {}", self.language.t("Delete"), name);
                    "deleted"
                }
                Err(err) => {
                    self.status = format!("{}: {err}", self.language.t("Delete"));
                    "rejected"
                }
            }
        })();
        stkcraft_trace::function_result("ui::confirm_delete_object", || {
            json!({"input":{"pending":outcome!="no_target"},
            "output":{"outcome":outcome,"dirty":self.dirty},"error":outcome!="deleted"})
        });
    }

    pub(crate) fn cancel_delete_object(&mut self) {
        self.confirm_delete = None;
    }

    pub(crate) fn apply_object_action(&mut self, action: ObjectAction) {
        // Commands from other clients may replace an object while a dialog is open.
        let target = |name: String| {
            let e = self.engine.lock().ok()?;
            let scene = e.scenario.as_ref()?;
            scene.object(&name)?;
            if self.selected.as_ref() == Some(&name) && self.selection_name(scene) != Some(name.as_str()) {
                return None;
            }
            Some((name, e.scene_revision()?))
        };
        let mut stale = false;
        let kind = match action {
            ObjectAction::Create(kind) => {
                self.begin_create(kind);
                "create"
            }
            ObjectAction::Rename(name) => {
                self.rename_target = target(name.clone());
                self.rename_new_name = name;
                stale = self.rename_target.is_none();
                "rename"
            }
            ObjectAction::Delete(name) => {
                self.confirm_delete = target(name);
                stale = self.confirm_delete.is_none();
                "delete"
            }
            ObjectAction::ToggleHidden(name) => {
                if self.hidden.contains(&name) {
                    self.hidden.remove(&name);
                } else {
                    self.hidden.insert(name);
                }
                "visibility"
            }
        };
        if stale {
            self.status = self.language.t("Inputs changed. Run again.").into();
        }
        stkcraft_trace::function_result("ui::apply_object_action", || json!({"input":{"action":kind},"output":{"accepted":!stale},"error":stale}));
    }

    pub(crate) fn apply_create_dialog(&mut self) {
        let Some(dialog) = self.create_dialog.clone() else {
            stkcraft_trace::function_result("ui::apply_create_dialog", || json!({"input":{"dialog":false},"error":"no_dialog"}));
            return;
        };
        let (id, params) = match dialog.kind {
            CreateKind::Constellation => ("object.create.constellation", json!({"name":dialog.name,"memberIds":[]})),
            CreateKind::Satellite if dialog.use_tle => {
                ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "tle": [dialog.tle1, dialog.tle2]}))
            }
            CreateKind::Satellite if dialog.use_spk => {
                let Ok(spk_target) = dialog.spk_target.trim().parse::<i32>() else {
                    stkcraft_trace::function_result("ui::apply_create_dialog", || json!({"input":{"spk":true},"error":"invalid_target"}));
                    self.status = format!("{}: {}", self.language.t("Create object"), self.language.t("SPK target must be an integer"));
                    return;
                };
                ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "spkTarget": spk_target}))
            }
            CreateKind::Satellite => {
                let elements = match dialog.elements.parse_for_body(self.language, dialog.body) {
                    Ok(elements) => elements,
                    Err(error) => {
                        stkcraft_trace::function_result("ui::apply_create_dialog", || json!({"input":{"elements":true},"error":"invalid_elements"}));
                        self.status = format!("{}: {error}", self.language.t("Create object"));
                        return;
                    }
                };
                ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "orbit":elements}))
            }
            CreateKind::Facility => (
                "object.create.facility",
                json!({"name": dialog.name, "body": body_slug(dialog.body), "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}),
            ),
            CreateKind::Target => (
                "object.create.target",
                json!({"name": dialog.name, "body": body_slug(dialog.body), "lat": dialog.lat, "lon": dialog.lon, "height": dialog.height}),
            ),
            CreateKind::Sensor => (
                "object.create.sensor",
                json!({"name": dialog.name, "parent": dialog.parent, "halfAngleDeg": dialog.half, "azDeg": dialog.az, "elDeg": dialog.el}),
            ),
        };
        let shared = self.engine.clone();
        let Ok(mut engine) = shared.lock() else {
            stkcraft_trace::function_result("ui::apply_create_dialog", || json!({"input":{"command":id},"error":"lock"}));
            return;
        };
        match engine.execute(id, &params) {
            Ok(_) => {
                if let Some(s) = engine.scenario.as_ref()
                    && let Some(o) = s.object(&dialog.name)
                {
                    self.remember_object(s, o);
                }
                self.dirty = true;
                self.create_dialog = None;
                self.status = format!("{} {}", self.language.t("Create"), dialog.name);
                if matches!(dialog.kind, CreateKind::Constellation) {
                    self.active_tab = RightTab::Properties;
                    self.windows.inspector = true;
                }
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Create object")),
        }
        stkcraft_trace::function_result(
            "ui::apply_create_dialog",
            || json!({"input":{"command":id},"output":{"created":self.create_dialog.is_none()},"error":self.create_dialog.is_some()}),
        );
    }

    pub(crate) fn apply_rename(&mut self) {
        let outcome = (|| {
            let Some((name, expected)) = self.rename_target.clone() else { return "no_target" };
            let new_name = self.rename_new_name.trim().to_string();
            if new_name.is_empty() {
                self.status = format!("{}: empty", self.language.t("Rename"));
                return "empty";
            }
            let shared = self.engine.clone();
            let Ok(mut engine) = shared.lock() else { return "lock" };
            if engine.scene_revision().as_ref() != Some(&expected) {
                self.rename_target = None;
                self.status = self.language.t("Inputs changed. Run again.").into();
                return "stale";
            }
            self.refresh_selection(engine.scenario.as_ref());
            match engine.execute("object.rename", &json!({"name": name,"newName":new_name})) {
                Ok(_) => {
                    self.refresh_selection(engine.scenario.as_ref());
                    if self.hidden.remove(&name) {
                        self.hidden.insert(new_name.clone());
                    }
                    self.rename_target = None;
                    self.dirty = true;
                    self.status = format!("{} {}", self.language.t("Rename"), new_name);
                    "renamed"
                }
                Err(err) => {
                    self.status = format!("{}: {err}", self.language.t("Rename"));
                    "rejected"
                }
            }
        })();
        stkcraft_trace::function_result("ui::apply_rename", || {
            json!({"input":{"pending":outcome!="no_target"},
        "output":{"outcome":outcome,"dirty":self.dirty},"error":outcome!="renamed"})
        });
    }
}

#[cfg(test)]
#[path = "../unit_tests/oem_import_ui_tests.rs"]
mod oem_import_ui_tests;
