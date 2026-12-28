//! Bounded AER report preview with exact-time seeking.
use super::*;
use stkcraft_trace::function_result;

impl StkApp {
    pub(crate) fn draw_aer_rows(&mut self, ui: &mut egui::Ui) {
        let mut seek = None;
        let mut count = None;
        let mut failure = false;
        let mut follow = None;
        if let Some((revision, draft)) = &self.report_preview
            && (draft.rates.is_some() || draft.aer.is_some())
        {
            let (len, identity, header) = if let Some(rows) = &draft.rates {
                (rows.len(), Arc::as_ptr(rows) as usize, format!("{:>3} {:>9} {:>8} {:>8} {:>8}", "#", "TAI min", "Az °/s", "El °/s", "R km/s"))
            } else if let Some(rows) = &draft.aer {
                (rows.len(), Arc::as_ptr(rows) as usize, format!("{:>3} {:>9} {:>7} {:>7} {:>8}", "#", "TAI min", "Az °", "El °", "R km"))
            } else {
                (0, 0, String::new())
            };
            count = Some(len);
            let current = self.engine.lock().ok().map(|e| e.minutes);
            if len == 0 {
                ui.label(self.language.t("No access intervals"));
            } else {
                let font = FontId::monospace(11.);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(header).font(font.clone()));
                });
                let height = ui.spacing().interact_size.y;
                // Follow only an exact sampled instant, once per change. Reapplying
                // the same scroll offset every frame would fight manual scrolling.
                let selected = current.and_then(|at| {
                    if let Some(rows) = &draft.rates {
                        rows.binary_search_by(|r| r.minutes.total_cmp(&at)).ok()
                    } else {
                        draft.aer.as_ref()?.binary_search_by(|r| r.minutes.total_cmp(&at)).ok()
                    }
                });
                let id = ui.make_persistent_id(("aer_follow", identity, draft.aer_mode));
                let changed = ui.data_mut(|data| {
                    let previous = data.get_temp::<Option<usize>>(id).flatten();
                    if previous != selected {
                        data.insert_temp(id, selected);
                    }
                    previous != selected
                });
                let mut list = egui::ScrollArea::vertical().id_salt(("aer_samples", identity, draft.aer_mode)).max_height(160.);
                if changed && let Some(index) = selected {
                    let offset = index.saturating_sub(1) as f32 * (height + ui.spacing().item_spacing.y);
                    list = list.vertical_scroll_offset(offset);
                    follow = Some(index);
                }
                list.show_rows(ui, height, len, |ui, range| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    for index in range {
                        if let Some(r) = draft.rates.as_ref().and_then(|rows| rows.get(index)) {
                            let number = |v: Option<f64>| match v {
                                Some(v) if v != 0.0 && !(0.0001..100.).contains(&v.abs()) => format!("{v:.2e}"),
                                Some(v) => format!("{v:.4}"),
                                None => "—".into(),
                            };
                            let exact = |v: Option<f64>| v.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                            let text = format!(
                                "{:>3} {:>9.4} {:>8} {:>8} {:>8}",
                                r.window,
                                r.minutes,
                                number(r.azimuth_rate_deg_s),
                                number(r.elevation_rate_deg_s),
                                number(Some(r.range_rate_km_s))
                            );
                            let button = egui::Button::selectable(current == Some(r.minutes), RichText::new(text).font(font.clone()));
                            if ui
                                .add_sized([ui.available_width(), height], button)
                                .on_hover_text(format!(
                                    "{} min · TAI\nAz {} °/s\nEl {} °/s\nR {} km/s",
                                    r.minutes,
                                    exact(r.azimuth_rate_deg_s),
                                    exact(r.elevation_rate_deg_s),
                                    r.range_rate_km_s
                                ))
                                .clicked()
                            {
                                seek = Some(r.minutes);
                            }
                            continue;
                        }
                        let Some(row) = draft.aer.as_ref().and_then(|rows| rows.get(index)) else {
                            continue;
                        };
                        let az = row.azimuth_deg.map(|a| format!("{a:.2}")).unwrap_or_else(|| "—".into());
                        let el = if row.elevation_deg != 0.0 && row.elevation_deg.abs() < 0.005 {
                            format!("{:.1e}", row.elevation_deg)
                        } else {
                            format!("{:.2}", row.elevation_deg)
                        };
                        let text = format!("{:>3} {:>9.4} {:>7} {:>7} {:>8.2}", row.window, row.minutes, az, el, row.range_km);
                        let button = egui::Button::selectable(current == Some(row.minutes), RichText::new(text).font(font.clone()));
                        if ui
                            .add_sized([ui.available_width(), height], button)
                            .on_hover_text(format!(
                                "{} min · TAI\nAz {}°  El {}°  R {} km",
                                row.minutes,
                                row.azimuth_deg.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                                row.elevation_deg,
                                row.range_km
                            ))
                            .clicked()
                        {
                            seek = Some(row.minutes);
                        }
                    }
                });
            }
            if let Some(at) = seek {
                let result = self
                    .engine
                    .lock()
                    .ok()
                    .filter(|e| draft.matches(self, e))
                    .map(|mut e| crate::seek::seek(&mut e, Some(revision), at, &mut self.playing));
                if !matches!(result, Some(Ok(()))) {
                    failure = true;
                    self.report_status = self.language.t("Inputs changed. Run again.").into();
                }
                ui.ctx().request_repaint();
            }
        }
        function_result("ui::draw_aer_rows", || {
            json!({"input":{"rows":count,"aer_mode":format!("{:?}",self.aer_mode),"time_scale":"TAI","axes":"geodetic_enu"},
            "output":{"follow_index":follow,"seek_min":seek,"applied":seek.is_some()&&!failure},"error":failure})
        });
    }
}
