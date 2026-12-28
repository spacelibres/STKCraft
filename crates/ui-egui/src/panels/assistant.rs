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
        self.ai_consent = false;
        let enabled = if let Ok(mut engine) = self.engine.lock() {
            let _scope = engine.debug_trace_scope();
            engine.set_ai_provider(stkcraft_engine::AiProvider::Mock);
            engine.set_ai_enabled(true);
            self.ai_status = self.language.t("AI: local mock enabled").to_string();
            true
        } else {
            false
        };
        stkcraft_trace::function_result(
            "ui::enable_ai",
            || serde_json::json!({"input":{"local":true},"output":{"enabled":enabled},"error":!enabled}),
        );
    }

    pub(crate) fn ask_ai(&mut self) {
        // Consent covers this submission, including a failed one. Never reuse it on retry.
        let consent = std::mem::take(&mut self.ai_consent);
        let params = serde_json::json!({"question":self.ai_question,"consent":consent});
        self.ai_answer.clear();
        self.ai_citations.clear();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let _scope = engine.debug_trace_scope();
        // A control client may have remounted between paint and submission.
        if engine.standards_revision() != self.standards_revision {
            stkcraft_trace::function_result("ui::ask_ai", || serde_json::json!({"input":{"consent":consent},"error":"remounted"}));
            drop(engine);
            self.refresh_standards();
            return;
        }
        let response = engine.execute("ai.ask", &params);
        let count = response.as_ref().ok().and_then(|v| v.get("citations")).and_then(serde_json::Value::as_array).map_or(0, Vec::len);
        stkcraft_trace::function_result("ui::ask_ai", || {
            serde_json::json!({
                "input":{"consent":consent,"question_bytes":self.ai_question.len()},"output":{"citations":count},
                "error":response.as_ref().err().map(stkcraft_engine::error_class)
            })
        });
        match response {
            Ok(result) => {
                self.ai_answer = result.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                if let Some(values) = result.get("citations").and_then(serde_json::Value::as_array) {
                    self.ai_citations = values.iter().map(|v| self.reference_label(v)).collect::<Vec<_>>().join("\n\n");
                }
                self.ai_status = format!("{}: {} {}", self.language.t("AI"), self.language.t("citations"), count);
            }
            Err(err) => self.ai_status = format!("{}: {err}", self.language.t("AI failed")),
        }
    }

    fn reference_label(&self, v: &serde_json::Value) -> String {
        let text = |key: &str| v.get(key).and_then(serde_json::Value::as_str).unwrap_or("—");
        let page = v.get("page").and_then(serde_json::Value::as_u64);
        let suffix = page.map(|n| format!(" · PDF {n}")).unwrap_or_default();
        let label = format!(
            "{}{}\n{} {} · {} {}\nsha256 {}",
            text("path"),
            suffix,
            self.language.t("Version"),
            text("version"),
            self.language.t("license"),
            text("license"),
            text("sha256")
        );
        stkcraft_trace::function_result(
            "ui::reference_label",
            || serde_json::json!({"input":{"page":page,"version_known":v.get("version").is_some_and(serde_json::Value::is_string)},"output":{"label_bytes":label.len()}}),
        );
        label
    }

    pub(crate) fn mount_standards(&mut self) {
        let params = serde_json::json!({"path": self.standards_path});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let _scope = engine.debug_trace_scope();
        let response = engine.execute("standards.mount", &params);
        stkcraft_trace::function_result("ui::mount_standards", || {
            serde_json::json!({
                "input":{"path_set":!self.standards_path.is_empty()},"output":{"mounted":response.is_ok()},"error":response.as_ref().err().map(stkcraft_engine::error_class)
            })
        });
        drop(engine);
        match response {
            Ok(_) => self.refresh_standards(),
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards mount failed")),
        }
    }

    pub(crate) fn sync_standards(&mut self) {
        let revision = self.engine.try_lock().ok().map(|engine| engine.standards_revision());
        let changed = revision.is_some_and(|value| value != self.standards_revision);
        stkcraft_trace::function_result("ui::sync_standards", || {
            serde_json::json!({
                "input":{"previous":self.standards_revision,"current":revision},"output":{"refresh":changed},"error":revision.is_none().then_some("busy")
            })
        });
        if changed {
            self.refresh_standards();
        }
    }

    pub(crate) fn refresh_standards(&mut self) {
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let _scope = engine.debug_trace_scope();
        let revision = engine.standards_revision();
        let response = engine.execute("standards.status", &serde_json::Value::Null);
        stkcraft_trace::function_result("ui::refresh_standards", || {
            serde_json::json!({
                "input":{"previous":self.standards_revision},"output":{"revision":revision},"error":response.as_ref().err().map(stkcraft_engine::error_class)
            })
        });
        if revision != self.standards_revision {
            self.standards_revision = revision;
            self.standards_hits.clear();
            self.standards_selected = None;
            self.standards_result.clear();
            self.ai_consent = false;
            self.ai_answer.clear();
            self.ai_citations.clear();
            self.ai_status = self.language.t("AI: idle").to_string();
        }
        match response {
            Ok(result) => {
                self.standards_status = if result.get("mounted").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                    format!("{}: {}", self.language.t("Standards"), result.get("documents").and_then(serde_json::Value::as_u64).unwrap_or(0))
                } else {
                    self.language.t("Standards: not mounted").to_string()
                };
            }
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards status failed")),
        }
    }

    pub(crate) fn search_standards(&mut self) {
        self.standards_hits.clear();
        self.standards_selected = None;
        self.standards_result.clear();
        let params = serde_json::json!({"query":self.standards_query,"limit":8});
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let _scope = engine.debug_trace_scope();
        let response = engine.execute("standards.search", &params);
        let failed = response.is_err();
        match response {
            Ok(result) => {
                if let Some(hits) = result.get("hits").and_then(serde_json::Value::as_array) {
                    for hit in hits {
                        let text = |k: &str| hit.get(k).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                        self.standards_hits.push(ReferenceHit {
                            path: text("path"),
                            title: text("title"),
                            snippet: text("snippet"),
                            sha256: text("sha256"),
                            page: hit.get("page").and_then(serde_json::Value::as_u64),
                        });
                    }
                }
                self.standards_status = format!("{}: {} {}", self.language.t("Standards"), self.standards_hits.len(), self.language.t("hits"));
                self.standards_selected = (!self.standards_hits.is_empty()).then_some(0);
            }
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards search failed")),
        }
        stkcraft_trace::function_result(
            "ui::search_standards",
            || serde_json::json!({"input":{"query_bytes":self.standards_query.len()},"output":{"hits":self.standards_hits.len()},"error":failed}),
        );
    }

    pub(crate) fn get_standard(&mut self) {
        self.standards_result.clear();
        let Ok(mut engine) = self.engine.lock() else {
            return;
        };
        let _scope = engine.debug_trace_scope();
        let Some(hit) = self.standards_selected.and_then(|i| self.standards_hits.get(i)) else {
            self.standards_result = self.language.t("Select a search hit first").to_string();
            stkcraft_trace::function_result("ui::get_standard", || serde_json::json!({"input":{"selected":false},"error":"no_selection"}));
            return;
        };
        let mut params = serde_json::json!({"path":hit.path,"sha256":hit.sha256});
        if let Some(page) = hit.page {
            params["page"] = serde_json::json!(page);
        }
        let response = engine.execute("standards.get", &params);
        stkcraft_trace::function_result("ui::get_standard", || {
            serde_json::json!({
                "input":{"selected":true,"page":hit.page},"output":{"source":response.as_ref().ok().and_then(|v|v.get("sha256"))},
                "error":response.as_ref().err().map(stkcraft_engine::error_class)
            })
        });
        match response {
            Ok(result) => {
                let excerpt = result.get("excerpt").and_then(serde_json::Value::as_str).unwrap_or("");
                self.standards_result = format!(
                    "{}\n{}: {}\n{}: {}",
                    hit.title,
                    self.language.t("Citation"),
                    self.reference_label(result.get("citation").unwrap_or(&serde_json::Value::Null)),
                    self.language.t("Excerpt"),
                    excerpt
                );
                self.standards_status = format!("{}: {}", self.language.t("Standards loaded"), hit.path);
            }
            Err(err) => self.standards_status = format!("{}: {err}", self.language.t("Standards get failed")),
        }
    }

    pub(crate) fn draw_ai(&mut self, ui: &mut egui::Ui) {
        self.sync_standards();
        stkcraft_trace::function_result("ui::draw_ai", || {
            serde_json::json!({
                "input":{"revision":self.standards_revision},"output":{"has_answer":!self.ai_answer.is_empty(),"has_citations":!self.ai_citations.is_empty()}
            })
        });
        ui.heading(self.language.t("AI Assistant"));
        ui.label(&self.ai_status);
        if ui.button(self.language.t("Enable local mock AI")).clicked() {
            self.enable_ai();
        }
        if icons::button(ui, Icon::Refresh, 18., self.language.t("Refresh AI status")).clicked() {
            self.refresh_ai_status();
        }
        ui.checkbox(&mut self.ai_consent, self.language.t("Consent to send the question"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Ask"));
            if ui.add(egui::TextEdit::singleline(&mut self.ai_question).desired_width(180.0)).changed() {
                self.ai_consent = false;
            }
            if icons::button(ui, Icon::Send, 18., self.language.t("Ask")).clicked() {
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
        self.sync_standards();
        stkcraft_trace::function_result(
            "ui::draw_standards",
            || serde_json::json!({"input":{"hits":self.standards_hits.len()},"output":{"selected":self.standards_selected,"detail":!self.standards_result.is_empty()}}),
        );
        ui.heading(self.language.t("Standards Library"));
        ui.horizontal(|ui| {
            ui.label(self.language.t("Path"));
            ui.add(egui::TextEdit::singleline(&mut self.standards_path).desired_width(180.0));
            if icons::button(ui, Icon::Link, 18., self.language.t("Mount")).clicked() {
                self.mount_standards();
            }
            if icons::button(ui, Icon::Refresh, 18., self.language.t("Refresh")).clicked() {
                self.refresh_standards();
            }
        });
        ui.label(&self.standards_status);
        ui.horizontal(|ui| {
            ui.label(self.language.t("Search"));
            ui.add(egui::TextEdit::singleline(&mut self.standards_query).desired_width(160.0));
            if icons::button(ui, Icon::Search, 18., self.language.t("Search")).clicked() {
                self.search_standards();
            }
        });
        egui::ScrollArea::vertical().max_height(110.0).id_salt("standards-hits").show(ui, |ui| {
            for (index, hit) in self.standards_hits.iter().enumerate() {
                let selected = self.standards_selected == Some(index);
                let suffix = hit.page.map(|n| format!(" · PDF {n}")).unwrap_or_default();
                if ui.selectable_label(selected, format!("{} — {}{}", hit.title, hit.path, suffix)).clicked() {
                    self.standards_selected = Some(index);
                    self.standards_result.clear();
                }
                if !hit.snippet.is_empty() {
                    ui.small(&hit.snippet);
                }
            }
        });
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Open, 18., self.language.t("Get document")).clicked() {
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
            if icons::button(ui, Icon::Refresh, 18., self.language.t("Refresh")).clicked() {
                self.refresh_knowledge();
            }
            ui.label(&self.knowledge_status);
        });
        ui.horizontal(|ui| {
            ui.label(self.language.t("Search"));
            ui.add(egui::TextEdit::singleline(&mut self.knowledge_query).desired_width(160.0));
            if icons::button(ui, Icon::Search, 18., self.language.t("Search")).clicked() {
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
        stkcraft_trace::function_result(
            "ui::draw_knowledge",
            || serde_json::json!({"input":{"query_bytes":self.knowledge_query.len()},"output":{"hits":hits.len(),"selected":self.knowledge_selected.is_some(),"detail":!self.knowledge_detail.is_empty()}}),
        );
        ui.label(self.language.t("Skill details"));
        egui::ScrollArea::vertical().max_height(260.0).id_salt("knowledge-detail").show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.knowledge_detail).desired_rows(12).desired_width(f32::INFINITY).interactive(false));
        });
    }
}
