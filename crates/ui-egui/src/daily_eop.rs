//! Native local file form. The command owns all parsing and policy checks.
use crate::*;
use stkcraft_scenario::{CIO_MODEL, EQUINOX_MODEL};

#[derive(Default)]
pub(crate) struct Input {
    pub(crate) revision: Option<stkcraft_engine::SceneRevision>,
    pub(crate) path: String,
    pub(crate) digest: String,
    pub(crate) predictions: bool,
    pub(crate) cio: bool,
    pub(crate) replace: bool,
    error: Option<String>,
}

impl StkApp {
    pub(crate) fn apply_daily_eop(&mut self) {
        let input = &mut self.eop_input;
        let model = if input.cio { CIO_MODEL } else { EQUINOX_MODEL };
        let outcome = match self.engine.lock() {
            Ok(mut engine) if input.revision.is_some() && input.revision == engine.scene_revision() => {
                let unchanged = engine
                    .scenario
                    .as_ref()
                    .filter(|s| s.earth_rotation().model() == model)
                    .and_then(|s| s.daily_eop())
                    .is_some_and(|(p, _)| p.sha256.eq_ignore_ascii_case(input.digest.trim()) && p.allow_predicted == input.predictions);
                match engine.execute(
                    "eop.load",
                    &json!({"path":input.path,"sha256":input.digest.trim(),"allowPredicted":input.predictions,"rotationModel":model,"replace":input.replace}),
                ) {
                    Ok(_) => {
                        self.dirty |= !unchanged;
                        self.playing = false;
                        *input = Input::default();
                        "bound"
                    }
                    Err(err) => {
                        input.error = Some(err.to_string());
                        "rejected"
                    }
                }
            }
            _ => {
                input.error = Some(self.language.t("Inputs changed. Run again.").into());
                "stale"
            }
        };
        stkcraft_trace::function_result("ui::StkApp::apply_daily_eop", || {
            json!({
               "input":{"command":"eop.load","rotation":model},"output":{"outcome":outcome,"dirty":self.dirty},"error":outcome!="bound"
            })
        });
    }

    pub(crate) fn draw_daily_eop(&mut self, ui: &mut egui::Ui) {
        let lang = self.language;
        let palette = Tokens::get();
        ui.spacing_mut().item_spacing.y = 6.;
        ui.spacing_mut().interact_size.y = 24.;
        ui.label(egui::RichText::new(&self.eop_summary).color(palette.text_dim));
        ui.separator();
        let draft = &mut self.eop_input;
        let mut pinned = false;
        let mut available = false;
        let mut selected = false;
        if let Ok(engine) = self.engine.lock() {
            available = engine.has_cio_tables();
            selected = engine.scenario.as_ref().is_some_and(|s| s.earth_rotation().model() == CIO_MODEL);
            let revision = engine.scene_revision();
            let policy = engine.scenario.as_ref().and_then(|s| s.daily_eop()).map(|(p, _)| p);
            pinned = policy.is_some();
            if revision != draft.revision {
                *draft = Input { revision, cio: selected, ..Input::default() };
                if let Some(p) = policy {
                    draft.digest = p.sha256.clone();
                    draft.predictions = p.allow_predicted;
                }
            }
        }
        let mut submit = false;
        ui.add_enabled_ui(!cfg!(target_arch = "wasm32") && draft.revision.is_some(), |ui| {
            ui.strong(lang.t("Earth rotation"));
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut draft.cio, false, "P03 · GAST");
                ui.add_enabled_ui(available, |ui| {
                    ui.radio_value(&mut draft.cio, true, "IERS 2010 · CIO");
                });
            });
            if !available {
                ui.label(lang.t("CIO requires --iers-cio-dir at startup"));
            }
            ui.add_space(4.);
            ui.label(lang.t("Path"));
            ui.add(egui::TextEdit::singleline(&mut draft.path).char_limit(4096).desired_width(f32::INFINITY));
            ui.label("SHA-256");
            ui.add(
                egui::TextEdit::multiline(&mut draft.digest)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(2)
                    .char_limit(128)
                    .desired_width(f32::INFINITY),
            );
            ui.colored_label(palette.text_dim, lang.t("SHA-256 confirms content identity, not the source's authority"));
            ui.separator();
            ui.checkbox(&mut draft.predictions, lang.t("Allow predicted EOP"));
            if pinned {
                ui.checkbox(&mut draft.replace, lang.t("Replace EOP file or policy"));
            }
            let ready = (!draft.cio || available) && (!pinned || draft.cio == selected || draft.replace);
            submit = tool(ui, Icon::Load, lang.t("Load"), ready && !draft.path.is_empty() && draft.digest.trim().len() == 64, false).clicked();
            if let Some(error) = &draft.error {
                ui.colored_label(Tokens::get().warn, error);
            }
        });
        stkcraft_trace::function_result("ui::StkApp::draw_daily_eop", || {
            json!({
                "input":{"pinned":pinned,"predictions":draft.predictions,"cio_available":available,"cio_selected":selected},"output":{"submitted":submit,"draft_cio":draft.cio},"error":draft.error.is_some()
            })
        });
        if submit {
            self.apply_daily_eop();
            ui.ctx().request_repaint();
        }
    }
}
