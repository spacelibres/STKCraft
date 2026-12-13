//! AI assistant, standards library and knowledge panels.

use crate::*;

impl StkApp {
    pub(crate) fn refresh_ai_status(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("ai.status", &serde_json::Value::Null) {
            Ok(result) => {
                self.ai_status = format!(
                    "{}: enabled={} provider={} model={} key={} standardsMounted={}",
                    self.language.t("AI"),
                    result.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    result.get("provider").and_then(serde_json::Value::as_str).unwrap_or("?"),
                    result.get("model").and_then(serde_json::Value::as_str).unwrap_or("?"),
                    result.get("keyAvailable").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    result.get("standardsMounted").and_then(serde_json::Value::as_bool).unwrap_or(false),
                );
            }
            Err(err) => self.ai_status = format!("{}: {err}", self.language.t("AI status failed")),
        }
    }

    pub(crate) fn enable_ai(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        engine.set_ai_enabled(true);
        self.ai_status = self.language.t("AI: local mock enabled").to_string();
    }

    pub(crate) fn ask_ai(&mut self) {
        let params = serde_json::json!({"question": self.ai_question, "consent": self.ai_consent});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("ai.ask", &params) {
            Ok(result) => {
                self.ai_answer = result.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                let mut citations = Vec::new();
                if let Some(values) = result.get("Citations").and_then(serde_json::Value::as_array) {
                    for citation in values {
                        let text = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                        citations.push(format!(
                            "{} — {} (v{}, {} {})",
                            text("title"),
                            text("path"),
                            text("Version"),
                            self.language.t("license"),
                            text("license")
                        ));
                    }
                }
                self.ai_status = format!("{}: {} {}", self.language.t("AI"), self.language.t("citations"), citations.len());
                self.ai_citations = citations.join("\n");
            }
            Err(err) => {
                self.ai_answer.clear();
                self.ai_citations.clear();
                self.ai_status = format!("{}: {err}", self.language.t("AI failed"));
            }
        }
    }

    pub(crate) fn mount_standards(&mut self) {
        let params = serde_json::json!({"path": self.standards_path});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.mount", &params) {
            Ok(result) => {
                self.standards_status = format!(
                    "{}: {} · {} · {}",
                    self.language.t("Standards"),
                    result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    result.get("skipped").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                );
                self.standards_hits.clear();
                self.standards_selected = None;
                self.standards_result.clear();
            }
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards mount failed")),
        }
    }

    pub(crate) fn refresh_standards(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.status", &serde_json::Value::Null) {
            Ok(result) => {
                self.standards_status = if result.get("mounted").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                    format!(
                        "{}: {} · {} · {}",
                        self.language.t("Standards"),
                        result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("terms").and_then(serde_json::Value::as_u64).unwrap_or(0),
                        result.get("root").and_then(serde_json::Value::as_str).unwrap_or(""),
                    )
                } else {
                    self.language.t("Standards: not mounted").to_string()
                };
            }
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards status failed")),
        }
    }

    pub(crate) fn search_standards(&mut self) {
        let params = serde_json::json!({"query": self.standards_query, "limit": 8});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.search", &params) {
            Ok(result) => {
                self.standards_hits.clear();
                if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                    for hit in hits {
                        let path = hit.get("path").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        let snippet = hit.get("snippet").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        self.standards_hits.push((path, title, snippet));
                    }
                }
                self.standards_status = format!("{}: {} {}", self.language.t("Standards"), self.standards_hits.len(), self.language.t("hits"));
                if self.standards_selected.is_none() {
                    self.standards_selected = self.standards_hits.first().map(|hit| hit.0.clone());
                }
            }
            Err(err) => {
                self.standards_hits.clear();
                self.standards_status = format!("{}: {err}", self.language.t("Standards search failed"));
            }
        }
    }

    pub(crate) fn get_standard(&mut self) {
        let Some(path) = self.standards_selected.clone() else {
            self.standards_result = self.language.t("Select a search hit first").to_string();
            return;
        };
        let params = serde_json::json!({"path": path});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("standards.get", &params) {
            Ok(result) => {
                let text = |key: &str| result.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                let citation = result.get("citation").cloned().unwrap_or(serde_json::Value::Null);
                let cite = |key: &str| citation.get(key).and_then(serde_json::Value::as_str).unwrap_or("");
                self.standards_result = format!(
                    "{} — {} (v{}, {} {})\n{}: {} · {} · sha256 {}\n{}: {}",
                    text("title"),
                    text("path"),
                    text("Version"),
                    self.language.t("license"),
                    text("license"),
                    self.language.t("Citation"),
                    cite("title"),
                    cite("path"),
                    cite("sha256"),
                    self.language.t("Excerpt"),
                    text("excerpt"),
                );
                self.standards_status = format!("{}: {}", self.language.t("Standards loaded"), text("path"));
            }
            Err(err) => {
                self.standards_result.clear();
                self.standards_status = format!("{}: {err}", self.language.t("Standards get failed"));
            }
        }
    }

    pub(crate) fn draw_ai(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("AI Assistant"));
        ui.label(&self.ai_status);
        if ui.button(self.language.t("Enable local mock AI")).clicked() {
            self.enable_ai();
        }
        if ui.button(self.language.t("Refresh AI status")).clicked() {
            self.refresh_ai_status();
        }
        ui.checkbox(&mut self.ai_consent, self.language.t("Consent to send the question"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Ask"));
            ui.add(egui::TextEdit::singleline(&mut self.ai_question).desired_width(180.0));
            if ui.button(self.language.t("Ask")).clicked() {
                self.ask_ai();
            }
        });
        ui.label(self.language.t("Answer"));
        egui::ScrollArea::vertical().max_height(120.0).id_salt("ai-answer").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.ai_answer).desired_rows(4).desired_width(f32::INFINITY).interactive(false));
        });
        ui.label(self.language.t("Citations"));
        egui::ScrollArea::vertical().max_height(100.0).id_salt("ai-citations").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.ai_citations).desired_rows(3).desired_width(f32::INFINITY).interactive(false));
        });
    }

    pub(crate) fn draw_standards(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Standards Library"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Path"));
            ui.add(egui::TextEdit::singleline(&mut self.standards_path).desired_width(180.0));
            if ui.button(self.language.t("Mount")).clicked() {
                self.mount_standards();
            }
            if ui.button(self.language.t("Refresh")).clicked() {
                self.refresh_standards();
            }
        });
        ui.label(&self.standards_status);
        ui.horizontal(|ui| {
            ui.label(self.language.t("Search"));
            ui.add(egui::TextEdit::singleline(&mut self.standards_query).desired_width(160.0));
            if ui.button(self.language.t("Search")).clicked() {
                self.search_standards();
            }
        });
        egui::ScrollArea::vertical().max_height(110.0).id_salt("standards-hits").show(ui, |ui| {
            for (path, title, snippet) in &self.standards_hits {
                let selected = self.standards_selected.as_deref() == Some(path.as_str());
                if ui.selectable_label(selected, format!("{title} — {path}")).clicked() {
                    self.standards_selected = Some(path.clone());
                }
                if !snippet.is_empty() {
                    ui.small(snippet);
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(self.language.t("Get document")).clicked() {
                self.get_standard();
            }
        });
        egui::ScrollArea::vertical().max_height(160.0).id_salt("standards-result").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.standards_result).desired_rows(6).desired_width(f32::INFINITY).interactive(false));
        });
    }

    pub(crate) fn refresh_knowledge(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("knowledge.status", &serde_json::Value::Null) {
            Ok(result) => {
                let number = |key: &str| result.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0);
                self.knowledge_status = format!(
                    "{}: v{} · {} {} · {} {} · {} {} · {} {} · {} {}",
                    self.language.t("Knowledge"),
                    number("knowledgeVersion"),
                    number("commands"),
                    self.language.t("Commands"),
                    number("objects"),
                    self.language.t("Objects"),
                    number("skills"),
                    self.language.t("skills"),
                    number("formulas"),
                    self.language.t("formulas"),
                    number("docs"),
                    self.language.t("docs"),
                );
            }
            Err(err) => self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge status failed")),
        }
    }

    pub(crate) fn search_knowledge(&mut self) {
        let params = serde_json::json!({"query": self.knowledge_query, "limit": 20});
        let mut auto_load: Option<String> = None;
        {
            let Ok(mut engine) = self.engine.lock() else {
                return;
            };
            match engine.execute("knowledge.search", &params) {
                Ok(result) => {
                    self.knowledge_hits.clear();
                    if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                        for hit in hits {
                            let kind = hit.get("kind").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let id = hit.get("id").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            let title = hit.get("title").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                            if auto_load.is_none() && matches!(kind.as_str(), "skill" | "object") {
                                auto_load = Some(id.clone());
                            }
                            self.knowledge_hits.push((kind, id, title));
                        }
                    }
                    let total = result.get("total").and_then(serde_json::Value::as_u64).unwrap_or(self.knowledge_hits.len() as u64);
                    self.knowledge_status =
                        format!("{}: {} {} \"{}\"", self.language.t("Knowledge"), total, self.language.t("hits"), self.knowledge_query);
                }
                Err(err) => {
                    self.knowledge_hits.clear();
                    self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge search failed"));
                }
            }
        }
        if let Some(id) = auto_load {
            let summary = self.knowledge_status.clone();
            self.load_knowledge_skill(&id);
            if !self.knowledge_detail.is_empty() {
                self.knowledge_status = summary;
            }
        }
    }

    pub(crate) fn format_skill(&self, skill: &serde_json::Value) -> String {
        let text = |key: &str| skill.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
        let mut lines = Vec::new();
        lines.push(format!("{} — {} ({})", text("displayName"), text("id"), text("Status")));
        lines.push(format!("{}: {}", self.language.t("Object type"), text("objectType")));
        if let Some(parents) = skill.get("parentTypes").and_then(serde_json::Value::as_array) {
            let names: Vec<String> = parents.iter().filter_map(|parent| parent.as_str().map(str::to_string)).collect();
            if !names.is_empty() {
                lines.push(format!("{}: {}", self.language.t("Parents"), names.join(", ")));
            }
        }
        lines.push(format!("{}:", self.language.t("Commands")));
        if let Some(commands) = skill.get("Commands").and_then(serde_json::Value::as_array) {
            for command in commands {
                let params: Vec<String> = command
                    .get("requiredParams")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                lines.push(format!(
                    "  {} — {} (readOnly={}, params=[{}])",
                    command.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                    command.get("label").and_then(serde_json::Value::as_str).unwrap_or(""),
                    command.get("readOnly").and_then(serde_json::Value::as_bool).unwrap_or(true),
                    params.join(", ")
                ));
            }
        }
        lines.push(format!("{}:", self.language.t("Properties")));
        if let Some(properties) = skill.get("Properties").and_then(serde_json::Value::as_array) {
            for property in properties {
                let unit = property.get("unit").and_then(serde_json::Value::as_str).unwrap_or("");
                lines.push(format!(
                    "  {}: {} {} required={} — {}",
                    property.get("key").and_then(serde_json::Value::as_str).unwrap_or(""),
                    property.get("valueType").and_then(serde_json::Value::as_str).unwrap_or(""),
                    if unit.is_empty() { String::new() } else { format!("[{unit}]") },
                    property.get("required").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    property.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push(format!("{}:", self.language.t("Constraints")));
        if let Some(constraints) = skill.get("constraints").and_then(serde_json::Value::as_array) {
            for constraint in constraints {
                let fields: Vec<String> = constraint
                    .get("fields")
                    .and_then(serde_json::Value::as_array)
                    .map(|values| values.iter().filter_map(|value| value.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                lines.push(format!(
                    "  {} [{}] — {}",
                    constraint.get("kind").and_then(serde_json::Value::as_str).unwrap_or(""),
                    fields.join(", "),
                    constraint.get("description").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push(format!("{}:", self.language.t("formulas")));
        if let Some(formulas) = skill.get("formulas").and_then(serde_json::Value::as_array) {
            for formula in formulas {
                lines.push(format!(
                    "  {} — {}",
                    formula.get("id").and_then(serde_json::Value::as_str).unwrap_or(""),
                    formula.get("role").and_then(serde_json::Value::as_str).unwrap_or("")
                ));
            }
        }
        lines.push(format!("{}:", self.language.t("docs")));
        if let Some(docs) = skill.get("docs").and_then(serde_json::Value::as_array) {
            for doc in docs {
                let anchor = doc.get("anchor").and_then(serde_json::Value::as_str).unwrap_or("");
                lines.push(format!(
                    "  {} — {}{}",
                    doc.get("title").and_then(serde_json::Value::as_str).unwrap_or(""),
                    doc.get("path").and_then(serde_json::Value::as_str).unwrap_or(""),
                    if anchor.is_empty() { String::new() } else { format!("#{anchor}") }
                ));
            }
        }
        lines.join("\n")
    }

    pub(crate) fn load_knowledge_skill(&mut self, id: &str) {
        let params = serde_json::json!({"id": id});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        match engine.execute("knowledge.skill", &params) {
            Ok(result) => {
                self.knowledge_detail = self.format_skill(&result);
                self.knowledge_status = format!("{}: {id}", self.language.t("Knowledge loaded"));
            }
            Err(err) => {
                self.knowledge_detail.clear();
                self.knowledge_status = format!("{}: {err}", self.language.t("Knowledge skill failed"));
            }
        }
    }

    pub(crate) fn draw_knowledge(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.language.t("Knowledge"));
        ui.horizontal(|ui| {
            if ui.button(self.language.t("Refresh")).clicked() {
                self.refresh_knowledge();
            }
            ui.label(&self.knowledge_status);
        });
        ui.horizontal(|ui| {
            ui.label(self.language.t("Search"));
            ui.add(egui::TextEdit::singleline(&mut self.knowledge_query).desired_width(160.0));
            if ui.button(self.language.t("Search")).clicked() {
                self.search_knowledge();
            }
        });
        let hits = self.knowledge_hits.clone();
        let mut selected_change: Option<String> = None;
        let mut load: Option<String> = None;
        egui::ScrollArea::vertical().max_height(110.0).id_salt("knowledge-hits").show(ui, |ui| {
            for (kind, id, title) in &hits {
                let selected = self.knowledge_selected.as_deref() == Some(id.as_str());
                if ui.selectable_label(selected, format!("[{kind}] {title} — {id}")).clicked() {
                    selected_change = Some(id.clone());
                    if matches!(kind.as_str(), "skill" | "object") {
                        load = Some(id.clone());
                    }
                }
            }
        });
        if let Some(id) = selected_change {
            self.knowledge_selected = Some(id);
        }
        if let Some(id) = load {
            self.load_knowledge_skill(&id);
        }
        ui.label(self.language.t("Skill details"));
        egui::ScrollArea::vertical().max_height(260.0).id_salt("knowledge-detail").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.knowledge_detail).desired_rows(12).desired_width(f32::INFINITY).interactive(false));
        });
    }
}
