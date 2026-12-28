//! Discrete events have their own lanes. No line is interpolated between passes.
use super::*;
use stkcraft_engine::AerPassSummary;
use stkcraft_trace::function_result;

const LABELS: [&str; 4] = ["El max °", "R min km", "El min °", "R max km"];

fn events(row: &AerPassSummary) -> [(f64, f64); 4] {
    let values = [
        (row.max_elevation_minutes, row.max_elevation_deg),
        (row.min_range_minutes, row.min_range_km),
        (row.min_elevation_minutes, row.min_elevation_deg),
        (row.max_range_minutes, row.max_range_km),
    ];
    function_result("ui::timeline::summary::events", || {
        json!({"input":{"window":row.window,"span_min":[row.start_minutes,row.stop_minutes],"time_scale":"TAI","axes":"geodetic_enu"},
        "output":{"events":values,"time_unit":"min","units":["deg","km","deg","km"]}})
    });
    values
}

pub(super) fn markers(
    p: &egui::Painter,
    area: Rect,
    left: f32,
    axis: &Timeline,
    view: (f64, f64),
    rows: &[AerPassSummary],
    pointer: Option<egui::Pos2>,
) -> Option<(f64, String)> {
    let t = Tokens::get();
    let height = area.height() / 4.;
    let span = axis.range.1 - axis.range.0;
    let colors = [t.tracks[0], t.tracks[1], t.tracks[0], t.tracks[1]];
    let mut hit = None;
    let mut best = 9.;
    let plot = Rect::from_min_max(pos2(left, area.top()), area.max);
    let fg = p.with_clip_rect(plot.expand(2.));
    let project = |minutes: f64| ((minutes - axis.range.0) / span - view.0) / (view.1 - view.0);
    let x = |f: f64| left + plot.width() * f as f32;
    for (i, (label, color)) in LABELS.into_iter().zip(colors).enumerate() {
        let top = area.top() + height * i as f32;
        p.hline(area.x_range(), top, Stroke::new(1., t.track_text.gamma_multiply(0.18)));
        p.text(pos2(area.left() + 10., top + height * 0.5), Align2::LEFT_CENTER, label, FontId::monospace(12.), color);
    }
    let mut next_label = [left; 4];
    for row in rows {
        let a = project(row.start_minutes);
        let b = project(row.stop_minutes);
        if b < 0. || a > 1. {
            continue;
        }
        for (i, (((at, value), color), edge)) in events(row).into_iter().zip(colors).zip(next_label.iter_mut()).enumerate() {
            let y = area.top() + height * (i as f32 + 0.5);
            fg.rect_filled(
                Rect::from_min_max(pos2(x(a.max(0.)), y - height * 0.32), pos2(x(b.min(1.)), y + height * 0.32)),
                2.,
                color.gamma_multiply(0.11),
            );
            let f = project(at);
            if !(0.0..=1.).contains(&f) {
                continue;
            }
            let pt = pos2(x(f), y);
            let d = pointer.map(|v| v.distance(pt)).unwrap_or(f32::INFINITY);
            if d < best {
                best = d;
                hit = Some((at, format!("#{}   {}   {value}\n{at} min · TAI", row.window, LABELS.get(i).copied().unwrap_or_default())));
            }
            fg.circle_filled(pt, if d < 9. { 5. } else { 3.5 }, color);
            if f64::from(plot.width()) * (b - a) > 120. && pt.x + 9. > *edge {
                let text = fg.layout_no_wrap(format!("#{}  {value:.4}", row.window), FontId::monospace(11.), t.track_text);
                let end = pt.x + 9. + text.size().x;
                let limit = rows.get(row.window).map_or(area.right(), |next| x(project(next.start_minutes)).min(area.right()) - 6.);
                if end <= limit {
                    *edge = end + 6.;
                    fg.galley(pos2(pt.x + 9., y - text.size().y * 0.5), text, t.track_text);
                }
            }
        }
    }
    function_result("ui::timeline::summary::markers", || {
        json!({"input":{"windows":rows.len(),"span_min":axis.range,"time_scale":"TAI","viewport":view,"units":["deg","km"]},
        "output":{"hovered_min":hit.as_ref().map(|v|v.0)}})
    });
    hit
}

impl StkApp {
    pub(crate) fn draw_summary_rows(&mut self, ui: &mut egui::Ui) {
        let mut seek = None;
        let mut count = None;
        let mut failure = false;
        if let Some((revision, draft)) = &self.report_preview
            && let Some(rows) = &draft.summary
        {
            count = Some(rows.len());
            let current = self.engine.lock().ok().map(|e| e.minutes);
            if rows.is_empty() {
                ui.label(self.language.t("No access intervals"));
            } else {
                let font = FontId::monospace(11.);
                let identity = Arc::as_ptr(rows) as usize;
                let height = ui.spacing().interact_size.y;
                let selected = current.and_then(|at| {
                    let index = rows.partition_point(|r| r.stop_minutes < at);
                    rows.get(index).filter(|r| r.start_minutes <= at).map(|_| index)
                });
                let changed = ui.data_mut(|data| {
                    let id = ui.make_persistent_id(("summary_follow", identity));
                    let previous = data.get_temp::<Option<usize>>(id).flatten();
                    if previous != selected {
                        data.insert_temp(id, selected);
                    }
                    previous != selected
                });
                let mut list = egui::ScrollArea::vertical().id_salt(("summary_rows", identity)).max_height(225.);
                if changed && let Some(index) = selected {
                    list = list.vertical_scroll_offset(index as f32 * 6. * (height + ui.spacing().item_spacing.y));
                }
                list.show_rows(ui, height, rows.len().saturating_mul(6), |ui, range| {
                    for i in range {
                        let Some(row) = rows.get(i / 6) else {
                            continue;
                        };
                        let width = ui.available_width();
                        let line = i % 6;
                        if line == 0 || line == 5 {
                            let label = if line == 0 {
                                format!("#{}   {:.4} – {:.4}  TAI min", row.window, row.start_minutes, row.stop_minutes)
                            } else {
                                format!("{}  {:.4}°   {:.4} km", self.language.t("Time mean"), row.mean_elevation_deg, row.mean_range_km)
                            };
                            ui.add_sized([width, height], egui::Label::new(RichText::new(label).font(font.clone()).strong()).truncate())
                                .on_hover_text(format!(
                                    "{} – {} min · TAI\n{}°   {} km",
                                    row.start_minutes, row.stop_minutes, row.mean_elevation_deg, row.mean_range_km
                                ));
                            continue;
                        }
                        let index = line - 1;
                        let Some((&label, &(at, value))) = LABELS.get(index).zip(events(row).get(index)) else {
                            continue;
                        };
                        let text = format!("{label:<9} {value:>10.4}   {at:>10.5}");
                        if ui
                            .add_sized([width, height], egui::Button::selectable(current == Some(at), RichText::new(text).font(font.clone())))
                            .on_hover_text(format!("{label}  {value}\n{at} min · TAI"))
                            .clicked()
                        {
                            seek = Some(at);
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
        function_result("ui::draw_summary_rows", || {
            json!({"input":{"windows":count,"time_scale":"TAI","axes":"geodetic_enu","units":["min","deg","km"]},
            "output":{"seek_min":seek,"applied":seek.is_some()&&!failure},"error":failure})
        });
    }
}
