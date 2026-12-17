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
        let name = self
            .engine
            .lock()
            .ok()
            .and_then(|engine| engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())));
        self.selected = name;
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
                return;
            };
            engine.execute("scenario.load", &json!({"path": path.to_string_lossy()}))
        };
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
        if let Some(path) = rfd::FileDialog::new().add_filter("CCSDS OEM", &["oem", "txt"]).pick_file() {
            self.import_oem_path(&path);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn import_oem_dialog(&mut self) {
        self.status = "Importing local OEM files is not available on web yet".to_string();
    }

    /// Run `object.import.oem` for a chosen file and report the satellite and its coverage, or the
    /// refusal, in the status line. The satellite name defaults to the OEM OBJECT_NAME.
    pub(crate) fn import_oem_path(&mut self, path: &std::path::Path) {
        let params = serde_json::json!({"path": path.display().to_string()});
        let status = {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("object.import.oem", &params) {
                Ok(result) => {
                    let text = |value: &serde_json::Value| value.as_str().unwrap_or("?").to_string();
                    format!(
                        "{}: {} ({} – {})",
                        self.language.t("OEM imported"),
                        text(&result["object"]),
                        text(&result["coverage"]["startUtc"]),
                        text(&result["coverage"]["stopUtc"])
                    )
                }
                Err(err) => format!("{}: {err}", self.language.t("OEM import failed")),
            }
        };
        self.status = status;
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
        let Some(name) = self.confirm_delete.take() else {
            return;
        };
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("object.delete", &json!({"name": name})) {
            Ok(_) => {
                self.dirty = true;
                if self.selected.as_deref() == Some(name.as_str()) {
                    self.selected = None;
                }
                self.hidden.remove(&name);
                self.status = format!("{} {}", self.language.t("Delete"), name);
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Delete")),
        }
    }

    pub(crate) fn cancel_delete_object(&mut self) {
        self.confirm_delete = None;
    }

    pub(crate) fn apply_object_action(&mut self, action: ObjectAction) {
        match action {
            ObjectAction::Create(kind) => self.begin_create(kind),
            ObjectAction::Rename(name) => {
                self.rename_new_name = name.clone();
                self.rename_target = Some(name);
            }
            ObjectAction::Delete(name) => {
                self.confirm_delete = Some(name);
            }
            ObjectAction::ToggleHidden(name) => {
                if self.hidden.contains(&name) {
                    self.hidden.remove(&name);
                } else {
                    self.hidden.insert(name);
                }
            }
        }
    }

    pub(crate) fn apply_create_dialog(&mut self) {
        let Some(dialog) = self.create_dialog.clone() else {
            return;
        };
        let (id, params) = match dialog.kind {
            CreateKind::Satellite if dialog.use_tle => {
                ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "tle": [dialog.tle1, dialog.tle2]}))
            }
            CreateKind::Satellite if dialog.use_spk => {
                let Ok(spk_target) = dialog.spk_target.trim().parse::<i32>() else {
                    self.status = format!("{}: {}", self.language.t("Create object"), self.language.t("SPK target must be an integer"));
                    return;
                };
                ("object.create.satellite", json!({"name": dialog.name, "body": body_slug(dialog.body), "spkTarget": spk_target}))
            }
            CreateKind::Satellite => {
                let elements = match dialog.elements.parse_for_body(self.language, dialog.body) {
                    Ok(elements) => elements,
                    Err(error) => {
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
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute(id, &params) {
            Ok(_) => {
                self.selected = Some(dialog.name.clone());
                self.dirty = true;
                self.create_dialog = None;
                self.status = format!("{} {}", self.language.t("Create"), dialog.name);
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Create object")),
        }
    }

    pub(crate) fn apply_rename(&mut self) {
        let Some(name) = self.rename_target.clone() else {
            return;
        };
        let new_name = self.rename_new_name.trim().to_string();
        if new_name.is_empty() {
            self.status = format!("{}: empty", self.language.t("Rename"));
            return;
        }
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("object.rename", &json!({"name": name, "newName": new_name})) {
            Ok(_) => {
                if self.selected.as_deref() == Some(name.as_str()) {
                    self.selected = Some(new_name.clone());
                }
                self.hidden.remove(&name);
                self.rename_target = None;
                self.dirty = true;
                self.status = format!("{} {}", self.language.t("Rename"), new_name);
            }
            Err(err) => self.status = format!("{}: {err}", self.language.t("Rename")),
        }
    }
}

#[cfg(test)]
#[path = "../unit_tests/oem_import_ui_tests.rs"]
mod oem_import_ui_tests;
