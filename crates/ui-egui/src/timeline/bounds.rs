//! Read the active source at paint time. Never retain a copied crossing
//! across track changes, scrubbing, or a new worker result.
use super::*;
use stkcraft_engine::intervals::BoundaryEvidence;

// Five numeric columns need at least 112 pt each after the label and gutters.
const ROW_WIDTH: f32 = 820.;

/// Show both selected limits and at most one interior change. Source
/// identities are independent of the current ordering of the eye toggles.
pub(super) fn combined(
    ui: &mut egui::Ui,
    scene: &Scenario,
    lang: Language,
    (report, layers): (&Comparison, &layers::Layers),
    (a, b, cursor): (f64, f64, f64),
    index: usize,
    reveal: bool,
) -> bool {
    use stkcraft_engine::intervals::{Change, Coverage};
    let tokens = Tokens::get();
    let shown = report.transitions.focus(a, b, cursor).is_some_and(|focus| {
        let bindings: Vec<_> = layers.rows.iter().filter_map(|layer| Some((layer.run.evidence.as_ref()?.context_sha256(), layer))).collect();
        let mut points = vec![(lang.t("Start").to_owned(), focus.first)];
        if let Some((point, i, n)) = focus.interior {
            points.push((format!("{} {i}/{n}", lang.t("Within window")), point));
        }
        points.push((lang.t("End").to_owned(), focus.last));
        let side = |c: &Option<Coverage>| c.as_ref().map_or_else(|| "—".to_owned(), |c| c.tracks.to_string());
        let votes = |c: &Option<Coverage>| c.as_ref().and_then(|c| c.members.as_ref()).map_or_else(|| "—".to_owned(), |m| m.len().to_string());
        let section = |ui: &mut egui::Ui, (name, p): &(String, &Change)| {
            egui::Frame::new().fill(tokens.list_bg).corner_radius(5.).inner_margin(7).show(ui, |ui| {
                ui.set_min_width(ui.available_width().max(0.));
                let label = if p.before.is_none() {
                    lang.t("Start of analysis")
                } else if p.after.is_none() {
                    lang.t("End of analysis")
                } else {
                    name.as_str()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.strong(label);
                    ui.monospace(format!("{} ns", p.offset_ns));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(tokens.text_dim, format!("{} {} → {}", lang.t("Track count"), side(&p.before), side(&p.after)));
                    if report.coincidence.is_some() {
                        ui.colored_label(tokens.text_dim, format!("{} {} → {}", lang.t("Distinct objects"), votes(&p.before), votes(&p.after)));
                    }
                });
                for edge in &p.edges {
                    if let Some(s) = report.transitions.source(edge) {
                        let object = |id| scene.object_by_id(id).map_or_else(|| format!("#{id}"), |o| o.name().to_owned());
                        let (from, to) = (object(s.from_id), object(s.to_id));
                        let mark = if edge.start { "+" } else { "−" };
                        let clip = if edge.clipped { lang.t("Clipped") } else { lang.t("Crossing") };
                        let short = s.context_sha256.get(..10).unwrap_or_default();
                        let binding = bindings.iter().find(|(sha, _)| *sha == s.context_sha256).map(|(_, layer)| layer);
                        let prefix = binding.map_or_else(String::new, |layer| format!("L{} ", layer.swatch.saturating_add(1)));
                        let side = match &layers.pair {
                            Some(p) if p.a.context == s.context_sha256 => "A · ",
                            Some(p) if p.b.context == s.context_sha256 => "B · ",
                            _ => "",
                        };
                        let text = format!("{mark} {side}{prefix}{from} → {to} #{} · {short}", edge.number);
                        ui.add(egui::Label::new(text).truncate()).on_hover_ui(|ui| {
                            ui.strong(format!("{clip} · {from} #{} → {to} #{}", s.from_id, s.to_id));
                            if let Some(deg) = binding.and_then(|layer| layer.run.filters.min_elevation_deg) {
                                ui.label(format!("El ≥ {deg}°"));
                            }
                            ui.monospace(format!("SHA-256 {}", s.context_sha256));
                        });
                    }
                }
            });
        };
        let content = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            ui.spacing_mut().interact_size.y = 17.;
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} #{}", lang.t("Window sources"), index + 1));
                ui.colored_label(tokens.text_dim, lang.t("TAI offsets from scenario epoch · ns"));
            });
            if ui.available_width() >= 278. * points.len() as f32 {
                ui.columns(points.len(), |columns| {
                    for (col, point) in columns.iter_mut().zip(&points) {
                        section(col, point);
                    }
                });
            } else {
                for point in &points {
                    section(ui, point);
                }
            }
            ui.colored_label(tokens.text_dim, lang.t("Detected windows only. Combined timing accuracy is unverified."));
        });
        if reveal {
            content.response.scroll_to_me(None);
        }
        true
    });
    stkcraft_trace::function_result("ui::timeline::bounds::combined", || {
        json!({
        "input":{"window":index,"pair":layers.pair.as_ref().map(|p|&p.digest),"range_tai_min":[a,b],"cursor_min":cursor,"source_set_sha256":report.source_set_sha256,"reveal":reveal},
        "output":{"shown":shown},"error":(!shown).then_some("no_current_window")})
    });
    shown
}

fn edge(ui: &mut egui::Ui, lang: Language, start: bool, value: &BoundaryEvidence, epoch: stkcraft_time::Epoch, reason: &str) {
    // Verified instants and the epoch all have portable i64 seconds, so
    // their difference in nanoseconds fits in i128 without rounding.
    let [lo, mid, hi] = value.tai.map(|t| t.tai_nanoseconds() - epoch.tai_nanoseconds());
    let tokens = Tokens::get();
    let title = lang.t(if start { "Start" } else { "End" });
    let kind = lang.t(if value.radius_ns == Some(0) {
        "Time boundary"
    } else if value.radius_ns.is_some() {
        "Crossing"
    } else {
        "Clipped"
    });
    let mut readings = vec![(if value.radius_ns.is_some() { "Estimate" } else { "Fixed limit" }, mid.to_string())];
    if let Some(radius) = value.radius_ns {
        readings.extend([
            ("Lower bound", lo.to_string()),
            ("Upper bound", hi.to_string()),
            ("Bracket width", value.width_ns.to_string()),
            ("Search radius", radius.to_string()),
        ]);
    }
    let horizontal = ui.available_width() >= ROW_WIDTH;
    egui::Frame::new().fill(tokens.list_bg).corner_radius(5.).inner_margin(8).show(ui, |ui| {
        ui.set_min_width(ui.available_width().max(0.));
        let heading = |ui: &mut egui::Ui| {
            ui.strong(format!("{title} · {kind}"));
            let short = reason.strip_prefix(lang.t("Rejected at boundary")).and_then(|v| v.strip_prefix(" · ")).unwrap_or(reason);
            ui.add(egui::Label::new(short).truncate()).on_hover_text(reason);
        };
        if horizontal {
            // Keep the time ruler visible when the inspector opens. Reserve a
            // stable column for each quantity, including a single fixed limit.
            ui.horizontal(|ui| {
                let label_width = (ui.available_width() * 0.25).clamp(188., 420.);
                ui.allocate_ui_with_layout(vec2(label_width, 0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_width(label_width);
                    heading(ui);
                });
                ui.columns(5, |cols| {
                    for (column, (name, number)) in cols.iter_mut().zip(readings) {
                        column.vertical_centered(|ui| {
                            ui.colored_label(tokens.text_dim, lang.t(name));
                            ui.monospace(number);
                        });
                    }
                });
            });
        } else {
            heading(ui);
            for (name, number) in readings {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(tokens.text_dim, lang.t(name));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(number));
                });
            }
        }
    });
    stkcraft_trace::function_result("ui::timeline::bounds::edge", || {
        json!({"input":{"start":start,"epoch_tai":epoch.parts().ok(),"width_ns":value.width_ns.to_string()},
           "output":{"estimate_offset_ns":mid.to_string(),"radius_ns":value.radius_ns.map(|r|r.to_string()),"clip":value.radius_ns.is_none(),"horizontal":horizontal}})
    });
}

pub(super) fn show(ui: &mut egui::Ui, scene: &Scenario, lang: Language, run: &AccessRun, index: usize, reveal: bool) -> bool {
    let side_by_side = (676.0..ROW_WIDTH).contains(&ui.available_width());
    let proof = run.evidence.as_ref();
    let shown = (|| {
        let proof = proof?;
        let event = proof.events().get(index)?;
        let span = run.spans.get(index)?;
        if event.estimate_ns != span.duration_ns {
            return None;
        }
        let both_fixed = event.start.radius_ns.is_none() && event.stop.radius_ns.is_none();
        let content = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.;
            ui.spacing_mut().interact_size.y = 17.;
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} #{}", lang.t("Window bounds"), index + 1));
                ui.colored_label(Tokens::get().text_dim, lang.t("TAI offsets from scenario epoch · ns"));
            });
            let first = boundary(lang, run, index, true);
            let last = boundary(lang, run, index, false);
            if side_by_side {
                ui.columns(2, |columns| {
                    if let [a, b] = columns {
                        edge(a, lang, true, &event.start, scene.epoch, &first);
                        edge(b, lang, false, &event.stop, scene.epoch, &last);
                    }
                });
            } else {
                edge(ui, lang, true, &event.start, scene.epoch, &first);
                edge(ui, lang, false, &event.stop, scene.epoch, &last);
            }
            ui.horizontal_wrapped(|ui| {
                ui.strong(lang.t("Duration"));
                ui.monospace(format!("{} ns", event.estimate_ns));
                if !both_fixed {
                    ui.monospace(format!("[{}, {}] ns", event.min_ns, event.max_ns));
                }
            });
            ui.colored_label(
                Tokens::get().text_dim,
                lang.t(if both_fixed {
                    "Both limits are fixed. Actual crossing times are unknown."
                } else {
                    "Bounds assume crossings inside the brackets. Missed events and physical accuracy are unverified."
                }),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("SHA-256");
                ui.add(egui::Label::new(RichText::new(proof.context_sha256()).monospace().size(12.)).selectable(true).wrap());
            });
        });
        if reveal {
            content.response.scroll_to_me(None);
        }
        Some(())
    })()
    .is_some();
    stkcraft_trace::function_result("ui::timeline::bounds::show", || {
        json!({"input":{"window":index,"source_sha256":proof.map(|p|p.context_sha256()),"epoch_tai":scene.epoch.parts().ok(),"frame":"ECEF","reveal":reveal},
        "output":{"side_by_side":side_by_side,"shown":shown},"error":(!shown).then_some("missing_or_inconsistent_window")})
    });
    shown
}
