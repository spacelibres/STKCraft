//! Two independently seekable columns. Formatting never supplies a seek value.
use super::*;
use stkcraft_trace::function_result;

impl StkApp {
    pub(crate) fn draw_access_report_rows(&mut self, ui: &mut egui::Ui) {
        let mut seek = None;
        let mut source = None;
        let mut count = None;
        let mut applied = false;
        if let Some((revision, draft)) = &self.report_preview
            && let Some(data) = &draft.access
        {
            count = Some(data.rows.len());
            source = Some(data.table_sha256.as_str());
            let current = self.engine.lock().ok().map(|e| e.minutes);
            let lang = self.language;
            let eop = data.orientation.label(lang);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} {}  ·  {:.3} s", lang.t("Access gaps"), data.gaps, data.gap_seconds))
                    .on_hover_text(format!("{} … {} min · TAI\n{} s", data.span.0, data.span.1, data.gap_seconds));
                ui.colored_label(Tokens::get().warn, format!("TAI · {eop} · {}", lang.t("Unverified"))).on_hover_ui(|ui| {
                    ui.monospace(format!("SHA-256 {}", data.table_sha256));
                    if let Some(hash) = &data.context_sha256 {
                        ui.monospace(format!("{} SHA-256 {hash}", lang.t("Access")));
                    }
                });
            });
            if data.rows.is_empty() {
                ui.label(lang.t("No access intervals"));
            } else {
                let h = ui.spacing().interact_size.y;
                let width = ((ui.available_width() - 117.) * 0.5).clamp(70., 138.);
                let font = FontId::monospace(11.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.add_sized([30., h], egui::Label::new("#"));
                    for title in ["Start", "End"] {
                        ui.add_sized([width, h], egui::Label::new(format!("{} · min", lang.t(title))).truncate());
                    }
                    ui.add_sized([60., h], egui::Label::new("Δt · s"));
                })
                .response
                .on_hover_text("TAI");
                ui.push_id(("access_samples", &data.table_sha256), |ui| {
                    egui::ScrollArea::vertical().max_height(178.).show_rows(ui, h, data.rows.len(), |ui, range| {
                        for i in range {
                            let Some(row) = data.rows.get(i) else { continue };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.;
                                ui.add_sized([30., h], egui::Label::new(RichText::new(row.window.to_string()).font(font.clone())));
                                for m in [row.start_minutes, row.end_minutes] {
                                    let text = format!("{m:.5}");
                                    let button = egui::Button::selectable(current == Some(m), RichText::new(text).font(font.clone())).truncate();
                                    if ui.add_sized([width, h], button).on_hover_text(format!("{m} min · TAI")).clicked() {
                                        seek = Some(m);
                                    }
                                }
                                let seconds = row.duration_minutes * 60.;
                                let text = if !(0.001..1e5).contains(&seconds) { format!("{seconds:.2e}") } else { format!("{seconds:.3}") };
                                ui.add_sized([60., h], egui::Label::new(RichText::new(text).font(font.clone())).truncate())
                                    .on_hover_text(format!("{seconds} s"));
                            });
                        }
                    });
                });
            }
            if let Some(at) = seek {
                applied = self
                    .engine
                    .lock()
                    .ok()
                    .filter(|e| draft.matches(self, e))
                    .is_some_and(|mut e| crate::seek::seek(&mut e, Some(revision), at, &mut self.playing).is_ok());
                if !applied {
                    self.report_status = lang.t("Inputs changed. Run again.").into();
                }
                ui.ctx().request_repaint();
            }
        }
        function_result("ui::draw_access_report_rows", || {
            json!({"input":{"count":count,"table_sha256":source,"time_scale":"TAI","units":["min","s"],
                "daily_unused":self.report_preview.as_ref().and_then(|(_,draft)|draft.access.as_ref()).map(|t|t.orientation==crate::analysis::AccessOrientation::Unused)},
            "output":{"seek_min":seek,"applied":applied},"error":seek.is_some()&&!applied})
        });
    }
}
