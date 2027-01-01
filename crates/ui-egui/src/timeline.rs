//! Read-only projection of a completed access. Clicks return exact TAI
//! offsets to time.set, without performing another access computation.
use crate::*;
use egui::{Rect, RichText, Sense, pos2, vec2};
use intervals::Operation;
use stkcraft_engine::SceneRevision;
use stkcraft_engine::intervals::Comparison;
use stkcraft_render::timeline::Timeline;

mod aer;
mod bounds;
mod difference;
mod duration;
mod graphics;
mod intervals;
mod layers;
mod lighting;
mod orientation;
mod profiles;
mod range;
mod report;
mod schedule;
mod stations;
mod summary;
mod tracks;
mod transport;
mod views;

const ROWS: usize = 6;
pub(crate) type ChainRequest = (stkcraft_engine::intervals::DurationOrder, Option<stkcraft_engine::intervals::StrandGrid>);

#[derive(Default)]
pub(crate) struct TimelineState {
    pub view_name: String,
    pub views_open: bool,
    pub route_grid: Option<stkcraft_engine::intervals::StrandGrid>,
    pub view_status: String,
    pub batch: Option<stations::Stations>,
    pub notice: Option<&'static str>,
    pub startup_stations: bool,
    pub startup_intervals: Option<&'static str>,
    pub startup_aer: bool,
    pub startup_orbit: bool,
    pub startup_report: bool,
    pressed_lighting: Option<std::sync::Weak<stkcraft_engine::LightingPlayback>>,
    pressed_lla: Option<(std::sync::Weak<crate::analysis::LlaPreview>, usize)>,
    pressed_orbit: Option<(std::sync::Weak<Vec<stkcraft_engine::OrbitSample>>, bool)>,
    pub expired: bool,
    range_error: bool,
    step_ms: Option<u32>,
    transport_error: bool,
    bounds_open: bool,
    reveal_bounds: bool,
    page: usize,
    active: Option<usize>,
    gesture: Option<SceneRevision>,
    pressed_track: Option<std::sync::Weak<Vec<serde_json::Value>>>,
    pressed_comparison: Option<std::sync::Weak<Comparison>>,
    pressed_pair: Option<std::sync::Weak<difference::Pair>>,
    pressed_schedule: Option<(std::sync::Weak<schedule::Schedule>, usize)>,
    pressed_aer: Option<std::sync::Weak<Vec<stkcraft_engine::AerSample>>>,
    pressed_summary: Option<std::sync::Weak<Vec<stkcraft_engine::AerPassSummary>>>,
    pressed_rates: Option<std::sync::Weak<Vec<stkcraft_engine::AerRateSample>>>,
    pressed_detail: Option<Operation>,
    pressed_solo: bool,
    pressed_duration: Option<duration::Criteria>,
    copy_requested: Option<(std::sync::Weak<Comparison>, Option<Operation>)>,
    layers: layers::Layers,
}

fn clock(scene: &Scenario, minutes: f64) -> String {
    let label = scene.time_at(minutes).map(|epoch| format_clock(scene, epoch)).unwrap_or_else(|_| "—".into());
    stkcraft_trace::function_result("ui::timeline::clock", || {
        json!({"input":{"minutes":minutes,"time_scale":"TAI","format":scene.display.time_format.as_str()},
            "output":{"formatted":label!="—"},"error":(label=="—").then_some("unrepresentable_time")})
    });
    label
}

/// A cause refers to a rejected sample, not to the formatted time in the
/// cell. Only interpret the event paired with this exact crossing.
fn boundary(lang: Language, run: &AccessRun, index: usize, start: bool) -> String {
    let result = (|| {
        let &(a, b) = run.overlay.windows.get(index)?;
        let at = if start { a } else { b };
        let edge = run.events.get(index)?.get(if start { "start" } else { "stop" })?;
        let lo = edge.get("lowerMinutes")?.as_f64()?;
        let hi = edge.get("upperMinutes")?.as_f64()?;
        if !(lo..=hi).contains(&at) {
            return None;
        }
        match edge.get("cause")?.as_str()? {
            "analysisStart" if start => Some(lang.t("Start of analysis").to_owned()),
            "analysisStop" if !start => Some(lang.t("End of analysis").to_owned()),
            "constraints" | "timeInterval" => {
                let mut reasons = Vec::new();
                for condition in edge.get("failedConditions")?.as_array()?.iter().take(5) {
                    let key = match condition.as_str()? {
                        "degenerate" => "Degenerate geometry",
                        "fromMask" => "Source elevation mask",
                        "toMask" => "Destination elevation mask",
                        "fromFov" => "Source field of view",
                        "toFov" => "Destination field of view",
                        _ => return None,
                    };
                    reasons.push(lang.t(key).to_owned());
                }
                for item in edge.get("constraintIndices")?.as_array()?.iter().take(64) {
                    let i = usize::try_from(item.as_u64()?).ok()?;
                    let c = run.constraints.get(i)?;
                    let key = match c.as_str().or_else(|| c.get("type")?.as_str())? {
                        "minElevation" => "min elevation",
                        "range" => "range",
                        "rangeRate" => "Range rate",
                        "intervals" => {
                            let f = stkcraft_scenario::timeline::TemporalFilter::parse(c)?;
                            let label = f.caption([lang.t("From"), lang.t("To"), lang.t("Include"), lang.t("Exclude"), lang.t("Duration")]);
                            reasons.push(format!("{label} #{i}"));
                            continue;
                        }
                        "azimuth" | "sunGroundElevation" => {
                            let angle = stkcraft_scenario::timeline::AngleFilter::parse(c)?;
                            let label = angle.caption([lang.t("From"), lang.t("To"), lang.t("Azimuth"), lang.t("Sun ground elevation")]);
                            reasons.push(format!("{label} #{i}"));
                            continue;
                        }
                        "lighting" => {
                            let end = match c.get("endpoint")?.as_str()? {
                                "from" => lang.t("From"),
                                "to" => lang.t("To"),
                                _ => return None,
                            };
                            let phase = serde_json::from_value::<stkcraft_scenario::timeline::LightingCondition>(c.get("condition")?.clone()).ok()?;
                            let caption = phase.caption([lang.t("Sunlight"), lang.t("Penumbra"), lang.t("Umbra")]);
                            reasons.push(format!("{end} · {caption} #{i}"));
                            continue;
                        }
                        "los" => "line of sight (Earth occultation)",
                        "cone" => "cone",
                        "rect" => "rect",
                        "tracking" => "tracking",
                        _ => return None,
                    };
                    let mut reason = lang.t(key).to_owned();
                    if let Some(deg) = c.get("minElevationDeg").and_then(serde_json::Value::as_f64) {
                        reason.push_str(&format!(" {deg}°"));
                    }
                    reasons.push(format!("{reason} #{i}"));
                }
                (!reasons.is_empty()).then(|| format!("{} · {}", lang.t("Rejected at boundary"), reasons.join(", ")))
            }
            _ => None,
        }
    })();
    stkcraft_trace::function_result("ui::timeline::boundary", || {
        json!({"input":{"index":index,"start":start,"events":run.events.len(),"time_scale":"TAI","frame":"ECEF"},
            "output":{"known":result.is_some()},"error":result.is_none().then_some("boundary_unavailable")})
    });
    result.unwrap_or_else(|| lang.t("Boundary cause unavailable").to_owned())
}

/// Keep brief passes distinguishable from an empty result at every zoom.
pub(crate) fn duration_label(minutes: f64) -> String {
    let seconds = minutes * 60.;
    let label = if seconds > 0. && seconds < 0.001 {
        format!("{seconds:.3e} s")
    } else if seconds > 0. && seconds < 1. {
        format!("{:.3} ms", seconds * 1000.)
    } else {
        format!("{minutes:.3} min")
    };
    stkcraft_trace::function_result("ui::timeline::duration_label", || json!({"input":{"duration_min":minutes},"output":{"label":label}}));
    label
}

impl TimelineState {
    pub(crate) fn has_tracks(&self) -> bool {
        let count = self.layers.rows.len();
        stkcraft_trace::function_result("ui::TimelineState::has_tracks", || json!({"input":{"rows":count},"output":{"has_tracks":count>0}}));
        count > 0
    }

    pub fn begin_run(&mut self) {
        self.page = 0;
        self.active = None;
        self.expired = false;
        self.notice = None;
        self.layers.selected = None;
        self.layers.detail = None;
        self.layers.detached = false;
        self.layers.live_hidden = false;
        self.layers.solo = false;
        stkcraft_trace::function_result(
            "ui::timeline::begin_run",
            || json!({"input":{"pinned":self.layers.rows.len()},"output":{"page":self.page,"selected_live":true}}),
        );
    }
}

/// A filter changes the visible count, never the original row numbers.
pub(crate) fn interval_tip(spans: &[stkcraft_engine::intervals::Span], lang: Language) -> Option<String> {
    let summary = stkcraft_engine::intervals::IntervalSummary::from_intervals(spans.iter().map(|s| (s.start_ns, s.end_ns)));
    let tip = summary.map(|s| {
        let mut text = format!("{} · {} · TAI / ns", lang.t("Complete list"), s.count);
        if let Some(e) = s.extrema {
            text.push_str(&format!(
                "\n{} · {}\n{} Δt · {}\n{} Δt · {}\n{} · {}\n{} · {}\n{} #{} · {}\n{} #{} · {}",
                lang.t("Interval span"),
                e.span.width_ns,
                lang.t("Start"),
                e.span.start_ns,
                lang.t("End"),
                e.span.stop_ns,
                lang.t("Duration"),
                s.total_ns,
                lang.t("Interior gaps"),
                e.interior_gap_ns,
                lang.t("Longest"),
                e.longest.number,
                e.longest.span.width_ns,
                lang.t("Shortest"),
                e.shortest.number,
                e.shortest.span.width_ns,
            ));
        }
        if let Some(gaps) = stkcraft_engine::intervals::GapSummary::from_intervals(spans.iter().map(|s| (s.start_ns, s.end_ns)))
            && let Some(e) = gaps.extrema
        {
            for (key, gap) in [("Longest gap", e.longest), ("Shortest gap", e.shortest)] {
                text.push_str(&format!("\n{} #{}–{} · {}", lang.t(key), gap.before, gap.after, gap.span.width_ns));
            }
        }
        text
    });
    stkcraft_trace::function_result("ui::timeline::interval_tip", || {
        json!({
            "input":{"time_scale":"TAI","unit":"ns","rows":spans.len()},
            "output":{"shown":tip.is_some(),"total_ns":summary.map(|s|s.total_ns.to_string())},"error":tip.is_none()
        })
    });
    tip
}

fn table(
    ui: &mut egui::Ui,
    scene: &Scenario,
    cursor: f64,
    run: Option<&AccessRun>,
    lang: Language,
    state: &mut TimelineState,
    command: &mut Option<&'static str>,
) -> Option<f64> {
    let comparison = state.layers.comparison.clone();
    let pair = state.layers.pair.clone();
    let detail = state.layers.detail.zip(comparison.as_deref()).and_then(|(kind, r)| Some((kind, r, kind.series(r, pair.as_deref())?)));
    let (windows, spans) = if let Some((_, _, series)) = detail {
        (series.windows.as_slice(), series.spans.as_slice())
    } else if let Some(run) = run {
        (run.overlay.windows.as_slice(), run.spans.as_slice())
    } else {
        stkcraft_trace::function_result("ui::timeline::table", || json!({"input":{"time_scale":"TAI"},"error":"no_result"}));
        return None;
    };
    let view = duration::Projection::new(state.layers.duration.applied, windows, spans);
    let count = view.windows.len();
    let active = view.at(cursor, detail.is_some());
    if state.active != active.map(|(_, index)| index)
        && let Some((rank, _)) = active
    {
        state.page = rank / ROWS;
    }
    state.active = active.map(|(_, index)| index);
    let on_page = |page: usize| active.filter(|(rank, _)| *rank / ROWS == page).map(|(_, index)| index);
    let caption = |total: f64| {
        if view.invalid {
            lang.t("Invalid duration range").to_owned()
        } else if let Some(s) = &view.selected {
            let count = format!("{count}/{} {}", s.original_count, lang.t("window(s)"));
            if view.grouped.is_some() { count } else { format!("{count} · {}", duration_label(s.total_ns as f64 / 60e9)) }
        } else {
            format!("{} {} · {}", count, lang.t("window(s)"), duration_label(total))
        }
    };
    let summary = |ui: &mut egui::Ui| {
        if !view.invalid
            && windows.len() == spans.len()
            && let Some(text) = interval_tip(spans, lang)
        {
            ui.label(text);
        }
    };
    let stacked_info = ui.available_width() < 352.;
    let pages = count.div_ceil(ROWS);
    state.page = state.page.min(pages.saturating_sub(1));
    ui.horizontal_wrapped(|ui| {
        if let Some((kind, report, series)) = detail {
            let title = ui.strong(intervals::label(kind, lang, report));
            if let Some(p) = &pair {
                title.on_hover_text(p.description(kind, lang));
            }
            if kind == Operation::Coincidence
                && let Some(c) = &report.coincidence
            {
                for (enabled, step, title, id) in [
                    (c.minimum_objects > 1, "−1", "Decrease minimum objects", "ui.timeline.fewer"),
                    (c.minimum_objects < c.member_ids.len(), "+1", "Increase minimum objects", "ui.timeline.more"),
                ] {
                    if tool(ui, if step == "+1" { Icon::Add } else { Icon::Remove }, lang.t(title), enabled, false).clicked() {
                        *command = Some(id);
                    }
                }
                if let Some(anchor) = scene.object_by_id(c.anchor_id) {
                    let arrow = if c.anchor_role == "to" { format!("→ {}", anchor.name()) } else { format!("{} →", anchor.name()) };
                    ui.label(arrow).on_hover_ui(|ui| {
                        ui.strong(lang.t("Distinct objects"));
                        for &id in &c.member_ids {
                            if let Some(obj) = scene.object_by_id(id) {
                                ui.label(format!("#{id}  {}", obj.name()));
                            }
                        }
                        ui.monospace(format!("SHA-256 {}", c.context_sha256));
                    });
                }
                ui.separator();
            }
            ui.label(caption(series.total_seconds / 60.0)).on_hover_ui(summary);
            let active = on_page(state.page).is_some();
            if tool(ui, Icon::Time, &format!("{} · B", lang.t("Window sources")), active, active && state.bounds_open).clicked() {
                *command = Some("ui.timeline.bounds");
            }
            if view.selected.is_none()
                && !view.invalid
                && let Some(i) = series.longest
                && let Some(span) = spans.get(i)
            {
                let seconds = span.duration_ns as f64 / 1e9;
                let duration = if seconds < 1. { duration_label(seconds / 60.) } else { format!("{seconds:.3} s") };
                ui.label(format!("{} #{} · {}", lang.t("Longest"), i + 1, duration));
            }
            if stacked_info {
                ui.end_row();
            } else {
                ui.separator();
            }
            let members = pair.as_ref().map_or_else(
                || format!("{} · {}", report.table.count, lang.t("Includes hidden pins")),
                |p| format!("A #{} · B #{}", p.a.number, p.b.number),
            );
            ui.label(members).on_hover_ui(|ui| {
                for layer in &state.layers.rows {
                    let side = if let Some(p) = &pair {
                        match layer.run.evidence.as_ref().map(|e| e.context_sha256()) {
                            Some(hash) if hash == p.a.context => "A · ",
                            Some(hash) if hash == p.b.context => "B · ",
                            _ => continue,
                        }
                    } else {
                        ""
                    };
                    ui.label(format!("{side}{} → {}", layer.run.overlay.from, layer.run.overlay.to));
                }
                ui.monospace(format!("{} … {} min · TAI", report.table.range.0, report.table.range.1));
                ui.monospace(format!("SHA-256 {}", report.source_set_sha256));
            });
            if icons::button(
                ui,
                Icon::Copy,
                16.,
                &format!(
                    "{}\n{}",
                    lang.t("Copy CSV"),
                    lang.t(if pair.is_some() {
                        "CSV contains the combined tracks, without A/B differences"
                    } else if view.selected.is_some() {
                        "CSV includes all intervals"
                    } else if kind == Operation::Coincidence {
                        "Copy concurrent CSV"
                    } else {
                        "Copy combined CSV"
                    })
                ),
            )
            .clicked()
            {
                *command = Some("ui.timeline.copy_intervals");
            }
        } else if let Some(run) = run {
            ui.strong(format!("{} → {}", run.overlay.from, run.overlay.to));
            for (label, id) in [("Select source", "ui.timeline.source"), ("Select destination", "ui.timeline.destination")] {
                if icons::button(ui, if id == "ui.timeline.source" { Icon::Source } else { Icon::Destination }, 16., lang.t(label)).clicked() {
                    *command = Some(id);
                }
            }
            ui.separator();
            ui.label(caption(run.duration_minutes)).on_hover_ui(summary);
            if let Some(proof) = &run.evidence {
                let active = on_page(state.page).is_some_and(|i| proof.events().get(i).is_some());
                if tool(ui, Icon::Time, &format!("{} · B", lang.t("Window bounds")), active, active && state.bounds_open).clicked() {
                    *command = Some("ui.timeline.bounds");
                }
            }
            ui.separator();
        }
        if tool(ui, Icon::Target, lang.t("Focus interval"), state.active.is_some(), false).clicked() {
            *command = Some("ui.timeline.focus");
        }
        if stacked_info {
            ui.end_row();
        }
        ui.label(format!("{} {} s  ·  {} {} s", lang.t("Step"), scene.access.step_seconds, lang.t("Tolerance"), scene.access.tolerance_seconds));
        if pages > 1 {
            ui.separator();
            if tool(ui, Icon::Previous, lang.t("Previous page"), state.page > 0, false).clicked() {
                state.page = state.page.saturating_sub(1);
            }
            ui.monospace(format!("{} / {pages}", state.page + 1));
            if tool(ui, Icon::Next, lang.t("Next page"), state.page + 1 < pages, false).clicked() {
                state.page += 1;
            }
        }
    });
    if let Some(set) = &view.grouped {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.strong(format!("G × {}", set.groups.len())).on_hover_text(lang.t("Interval groups"));
            for (icon, title, ns) in [(Icon::Clip, "Selected duration", set.selected_ns), (Icon::GapLarge, "Gaps within groups", set.bridged_ns)] {
                ui.separator();
                let tip = format!("{}\n{ns} ns · TAI", lang.t(title));
                icons::show(ui, icon, 16., Tokens::get().track_text).on_hover_text(&tip);
                ui.monospace(duration_label(ns as f64 / 60e9)).on_hover_text(tip);
            }
        });
    }
    let mut jump = None;
    if view.invalid {
        ui.colored_label(Tokens::get().warn, lang.t("Invalid duration range"));
    } else if count == 0 {
        ui.label(lang.t(if !windows.is_empty() {
            "No duration match"
        } else if detail.is_some() {
            "No matching intervals"
        } else {
            "No access intervals"
        }));
    } else {
        let mut expanded = false;
        if state.bounds_open
            && let Some(index) = on_page(state.page)
        {
            let reveal = std::mem::take(&mut state.reveal_bounds);
            if let Some((_, report, series)) = detail {
                if let Some(&(a, b)) = series.windows.get(index) {
                    expanded = bounds::combined(ui, scene, lang, (report, &state.layers), (a, b, cursor), index, reveal);
                }
            } else if let Some(source) = run {
                expanded = bounds::show(ui, scene, lang, source, index, reveal);
            }
        }
        let start = state.page * ROWS;
        let available = ui.available_width();
        // Pair the two UTC endpoints vertically when four columns no
        // longer fit. Keep full timestamps, the same targets and page size.
        let grouped = view.grouped.is_some();
        let extra = if grouped { 60. } else { 0. };
        let compact = available < 628. + extra;
        let time_width = if compact { (available - 84.).max(210.) } else { ((available - 177. - extra) * 0.5).max(226.) };
        let span = if compact { 84. + time_width } else { 157. + extra + 2. * time_width };
        let t = Tokens::get();
        egui::ScrollArea::horizontal().id_salt(("time-cells", compact)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            ui.set_min_width(span);
            ui.horizontal(|ui| {
                let mut heading = |width: f32, title: String| {
                    ui.add_sized([width, 20.], egui::Label::new(RichText::new(title).strong()));
                };
                if compact {
                    heading(80., if grouped { "G # / Δt · s" } else { "# / Δt · s" }.into());
                    heading(time_width, format!("{} / {} · UTC", lang.t("Start"), lang.t("End")));
                } else {
                    if grouped {
                        heading(56., "G".into());
                    }
                    heading(45., "#".into());
                    heading(time_width, lang.t("Start").into());
                    heading(time_width, lang.t("End").into());
                    heading(100., format!("{} (s)", lang.t("Duration")));
                }
            });
            for (rank, &(a, b)) in view.windows.iter().enumerate().skip(start).take(ROWS) {
                let Some(index) = view.original(rank) else {
                    continue;
                };
                let Some(span) = spans.get(index) else {
                    continue;
                };
                let selected = state.active == Some(index);
                let row_color = if selected {
                    t.tab_active
                } else if rank % 2 == 0 {
                    t.list_bg
                } else {
                    t.list_row
                };
                let mid = a + (b - a) * 0.5;
                let duration = span.duration_ns as f64 / 1e9;
                let seconds = if duration < 0.001 { format!("{duration:.3e}") } else { format!("{duration:.3}") };
                let member = if grouped { view.member(rank) } else { None };
                let mut row_jump = None;
                ui.push_id(index, |ui| {
                    let mut number = |ui: &mut egui::Ui| {
                        if let Some((id, first, group)) = member
                            && let Some(&(a, b)) = view.windows.get(first)
                        {
                            let width = if compact { 36. } else { 56. };
                            let tag = RichText::new(format!("G{}", id + 1)).monospace().size(11.).color(t.track_text);
                            let badge = ui.add_sized([width, 21.], egui::Button::new(tag).fill(t.tab_active).corner_radius(2.));
                            if badge.clicked() {
                                // The midpoint of the whole envelope may be inside a gap.
                                row_jump = Some(a.midpoint(b));
                            }
                            badge.on_hover_ui(|ui| {
                                if let Some((lo, hi)) = group.numbers.first().zip(group.numbers.last()) {
                                    ui.strong(format!("G{} · #{lo} – #{hi}", id + 1));
                                }
                                ui.label(lang.t("Go to first member"));
                                ui.monospace(format!("{} · {} ns · TAI", lang.t("Selected duration"), group.selected_ns));
                                ui.monospace(format!("{} · {} ns · TAI", lang.t("Gaps within groups"), group.bridged_ns));
                            });
                        }
                    };
                    let mut target = None;
                    let mut cell = |ui: &mut egui::Ui, width: f32, value: String, at: f64, key: &'static str, start: Option<bool>| {
                        let label = RichText::new(value).monospace().color(t.text);
                        let label = if compact && available < 352. { label.size(11.) } else { label };
                        let button = egui::Button::new(label).fill(row_color).corner_radius(2.0);
                        let response = ui.add_sized([width, 21.0], button);
                        if response.clicked() {
                            target = Some(at);
                        }
                        response.on_hover_ui(|ui| {
                            ui.strong(lang.t(key));
                            ui.monospace(format!("{at} min · TAI"));
                            if let (Some(run), Some(first)) = (run, start)
                                && detail.is_none()
                            {
                                ui.label(boundary(lang, run, index, first));
                            } else {
                                ui.monospace(format!("{} ns · TAI", span.duration_ns));
                            }
                        });
                    };
                    let ordinal = format!("#{}", index + 1);
                    if compact {
                        ui.horizontal(|ui| {
                            number(ui);
                            cell(ui, if grouped { 40. } else { 80. }, ordinal, mid, "Go to midpoint", None);
                            cell(ui, time_width, clock(scene, a), a, "Go to start", Some(true));
                        });
                        ui.horizontal(|ui| {
                            cell(ui, 80., seconds, mid, "Go to midpoint", None);
                            cell(ui, time_width, clock(scene, b), b, "Go to end", Some(false));
                        });
                    } else {
                        ui.horizontal(|ui| {
                            number(ui);
                            cell(ui, 45., ordinal, mid, "Go to midpoint", None);
                            cell(ui, time_width, clock(scene, a), a, "Go to start", Some(true));
                            cell(ui, time_width, clock(scene, b), b, "Go to end", Some(false));
                            cell(ui, 100., seconds, mid, "Go to midpoint", None);
                        });
                    }
                    row_jump = target.or(row_jump);
                });
                jump = row_jump.or(jump);
            }
        });
        if !expanded
            && detail.is_none()
            && let Some(run) = run
            && let Some(i) = on_page(state.page)
        {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{} #{}", lang.t("Access"), i + 1));
                ui.label(format!("{} · {}", lang.t("Start"), boundary(lang, run, i, true)));
                ui.separator();
                ui.label(format!("{} · {}", lang.t("End"), boundary(lang, run, i, false)));
            });
        }
    }
    stkcraft_trace::function_result("ui::timeline::table", || {
        json!({"input":{"derived":detail.map(|(k,_,_)|format!("{k:?}")),"windows":windows.len(),"width_pt":ui.available_width(),"pair":pair.as_ref().map(|v|&v.digest),"interval_filter":state.layers.duration.applied.is_some(),"time_scale":"TAI","spans_ns":spans.len(),"format":scene.display.time_format.as_str(),"active":state.active},
            "error":view.invalid,"output":{"shown":count,"groups":view.grouped.as_ref().map(|s|s.groups.len()),"bridged_ns":view.grouped.as_ref().map(|s|s.bridged_ns.to_string()),"page":state.page,"pages":pages,"cursor_tai_min":cursor,"bounds_mode":state.bounds_open,"seek_minutes":jump,"action":command}})
    });
    jump
}

impl StkApp {
    pub(crate) fn draw_timeline(&mut self, ui: &mut egui::Ui) {
        let shared = Arc::clone(&self.engine);
        let lang = self.language;
        let Ok(mut engine) = shared.lock() else {
            stkcraft_trace::function_result("ui::draw_timeline", || json!({"input":{"engine":false},"error":"lock"}));
            return;
        };
        let _trace = engine.debug_trace_scope();
        let Some(scene) = engine.scenario.as_ref() else {
            ui.label(lang.t("No scenario"));
            self.timeline = TimelineState::default();
            stkcraft_trace::function_result("ui::draw_timeline", || json!({"input":{"scenario":false},"error":"no_scenario"}));
            return;
        };
        let minutes = engine.minutes;
        let draft = self
            .report_preview
            .as_ref()
            .and_then(|(revision, draft)| (engine.scene_revision().as_ref() == Some(revision) && draft.matches(self, &engine)).then_some(draft));
        let aer = draft.filter(|d| d.linked).and_then(|d| d.aer.clone());
        let summary = draft.filter(|d| d.linked).and_then(|d| d.summary.clone());
        let rates = draft.filter(|d| d.linked).and_then(|d| d.rates.clone());
        let lighting = draft.and_then(|d| d.lighting.clone());
        let lla = draft.and_then(|d| d.lla.clone());
        let orbit = draft.and_then(|d| d.orbit.clone());
        let profiles = lighting
            .as_ref()
            .map(|p| profiles::Profile::Lighting(p, lang, minutes))
            .or_else(|| orbit.as_ref().map(|rows| profiles::Profile::Orbit(rows, self.orbit_velocity)))
            .or_else(|| lla.as_ref().and_then(|v| v.plots.get(self.lla_view)).map(profiles::Profile::Lla))
            .or_else(|| aer.as_ref().filter(|rows| !rows.is_empty()).map(|r| profiles::Profile::Aer(r)))
            .or_else(|| rates.as_ref().filter(|rows| !rows.is_empty()).map(|r| profiles::Profile::Rates(r)))
            .or_else(|| summary.as_ref().filter(|rows| !rows.is_empty()).map(|r| profiles::Profile::Summary(r)));
        let orbit_target = self.orbit_target(&engine);
        let lighting_target = orbit_target.filter(|name| {
            matches!(
                engine.scenario.as_ref().and_then(|s| s.object(name)),
                Some(stkcraft_scenario::ObjectRef::Satellite(s)) if s.body == stkcraft_scenario::BodyId::Earth
            )
        });
        let mut state = std::mem::take(&mut self.timeline);
        let run = self.current_access(&engine);
        let stale = state.expired || (run.is_none() && self.access_run.is_some());
        let count = run.map(|r| r.overlay.windows.len());
        let revision = engine.scene_revision();
        let had_scene = state.layers.revision.is_some();
        let was_looping = state.layers.marks.looping;
        let replaced = state.layers.sync(revision.as_ref());
        if replaced {
            state.range_error = false;
            state.bounds_open = false;
            state.reveal_bounds = false;
            state.transport_error = false;
            state.page = 0;
            state.active = None;
            // A view name from a previous project must not preselect a
            // replacement edit or leave a successful replay status behind.
            if had_scene {
                state.view_status.clear();
                state.view_name.clear();
            }
        }
        let source = state.layers.selected.and_then(|i| state.layers.rows.get(i)).map(|l| l.run.as_ref()).or(run).filter(|_| !state.layers.detached);
        if ui.input(|i| i.pointer.primary_pressed()) {
            state.gesture = revision.clone();
            state.pressed_track = source.map(|r| Arc::downgrade(&r.events));
            state.pressed_detail = state.layers.detail;
            state.pressed_solo = state.layers.solo;
            state.pressed_duration = state.layers.duration.applied;
            state.pressed_aer = aer.as_ref().map(Arc::downgrade);
            state.pressed_summary = summary.as_ref().map(Arc::downgrade);
            state.pressed_rates = rates.as_ref().map(Arc::downgrade);
            state.pressed_lighting = lighting.as_ref().map(Arc::downgrade);
            state.pressed_lla = lla.as_ref().map(|s| (Arc::downgrade(s), self.lla_view));
            state.pressed_orbit = orbit.as_ref().map(|s| (Arc::downgrade(s), self.orbit_velocity));
            state.pressed_comparison = state.layers.comparison.as_ref().map(Arc::downgrade);
            state.pressed_pair = state.layers.pair.as_ref().map(Arc::downgrade);
            state.pressed_schedule = state.layers.schedule.applied.as_ref().map(|s| (Arc::downgrade(s), state.layers.schedule.cursor));
        }
        // A worker can finish between pointer down and up. Never transfer
        // a table click or an unpin gesture to the result that just arrived.
        let same_source = state.gesture.is_none()
            || (state.gesture == revision
                && state.pressed_detail == state.layers.detail
                && state.pressed_solo == state.layers.solo
                && state.pressed_duration == state.layers.duration.applied
                && match (&state.pressed_lighting, &lighting) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_lla, &lla) {
                    (None, None) => true,
                    (Some((a, v)), Some(b)) => *v == self.lla_view && a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_orbit, &orbit) {
                    (None, None) => true,
                    (Some((a, v)), Some(b)) => *v == self.orbit_velocity && a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_summary, &summary) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_rates, &rates) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_aer, &aer) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_schedule, &state.layers.schedule.applied) {
                    (Some((a, i)), Some(b)) => *i == state.layers.schedule.cursor && a.ptr_eq(&Arc::downgrade(b)),
                    (None, None) => true,
                    _ => false,
                }
                && match (&state.pressed_pair, &state.layers.pair) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_comparison, &state.layers.comparison) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                    _ => false,
                }
                && match (&state.pressed_track, source) {
                    (Some(pressed), Some(r)) => pressed.ptr_eq(&Arc::downgrade(&r.events)),
                    (None, None) => true,
                    _ => false,
                });
        let mut command = None;
        let mut open_access = false;
        let idle = self.panel_analysis.is_none() && self.startup_analysis.is_none();
        let replaying = matches!(self.panel_analysis.as_ref().map(|p| &p.intent), Some(AnalysisIntent::Timeline { .. }));
        if !replaying && !ui.ctx().egui_wants_keyboard_input() {
            command = ui.input_mut(|i| {
                if let Some((key,mods,id))=i.events.iter().find_map(|e|{
                    let egui::Event::Key{key,modifiers,pressed:true,repeat:false,..}=e else {return None};
                    let cmd=match (*key,*modifiers) {
                        (egui::Key::T,egui::Modifiers::NONE) if idle && !state.layers.rows.is_empty() => "ui.timeline.schedule",
                        (egui::Key::T,egui::Modifiers::ALT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_source",
                        (egui::Key::T,egui::Modifiers::SHIFT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_seek",
                        (egui::Key::I,egui::Modifiers::ALT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_origin_start",
                        (egui::Key::O,egui::Modifiers::ALT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_origin_stop",
                        (egui::Key::J,egui::Modifiers::ALT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_prev",
                        (egui::Key::K,egui::Modifiers::ALT) if state.layers.schedule.applied.is_some() => "ui.timeline.schedule_next",
                        (egui::Key::D,egui::Modifiers::NONE) if state.layers.rows.len()>=2 => "ui.timeline.difference",
                        (egui::Key::D,egui::Modifiers::SHIFT) if state.layers.pair.is_some() => "ui.timeline.swap_sources",
                        (egui::Key::A,egui::Modifiers::ALT) if state.layers.pair.is_some() => "ui.timeline.next_a",
                        (egui::Key::B,egui::Modifiers::ALT) if state.layers.pair.is_some() => "ui.timeline.next_b",
                        _=>return None,
                    };
                    Some((*key,*modifiers,cmd))
                }) {
                    i.consume_key(mods,key);
                    Some(id)
                } else if i.consume_key(egui::Modifiers::SHIFT, egui::Key::I) {
                    Some("ui.timeline.goto_in")
                } else if i.consume_key(egui::Modifiers::SHIFT, egui::Key::O) {
                    Some("ui.timeline.goto_out")
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::I) {
                    Some("ui.timeline.mark_in")
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::O) {
                    Some("ui.timeline.mark_out")
                } else if i.events.iter().any(|event| matches!(event,egui::Event::Key{key:egui::Key::S,pressed:true,repeat:false,modifiers,..} if modifiers.is_none())) {
                    i.consume_key(egui::Modifiers::NONE,egui::Key::S);
                    Some("ui.timeline.solo")
                } else if i.events.iter().any(|event| matches!(event,egui::Event::Key{key:egui::Key::B,pressed:true,repeat:false,modifiers,..} if modifiers.is_none())) {
                    i.consume_key(egui::Modifiers::NONE,egui::Key::B);
                    Some("ui.timeline.bounds")
                } else if let Some(modifiers) = i.events.iter().find_map(|event| match event {
                    egui::Event::Key { key:egui::Key::F, pressed:true, repeat:false, modifiers,.. }
                        if modifiers.is_none() || *modifiers==egui::Modifiers::SHIFT => Some(*modifiers),
                    _ => None,
                }) {
                    i.consume_key(modifiers,egui::Key::F);
                    Some(if modifiers.shift { "ui.timeline.clear_duration" } else { "ui.timeline.duration" })
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::X) {
                    Some("ui.timeline.mark_clip")
                } else if i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown) {
                    Some("ui.timeline.next")
                } else if i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp) {
                    Some("ui.timeline.previous")
                } else {
                    let &(id, _, key, modifiers, _) = menus::TRANSPORT.iter().find(|(_, _, key, modifiers, _)| {
                        i.events.iter().any(|event| matches!(event, egui::Event::Key { key: pressed, modifiers: held, pressed: true, .. } if key == pressed && modifiers == held))
                    })?;
                    i.consume_key(modifiers, key).then_some(id)
                }
            });
        }
        let width = ui.available_width();
        let transport_in_clock = width >= 1180.;
        theme::tool_row(ui, "timeline-clock", |ui| {
            // Preserve both time scales. At phone widths reserve the first
            // line for the timestamp instead of clipping the UTC suffix.
            if width >= 450. {
                ui.label(RichText::new(lang.t("Timeline")).strong().size(15.));
                ui.add_space(12.);
            }
            ui.spacing_mut().item_spacing.x = 4.0;
            let size = if width < 360. { 11.5 } else { 13. };
            ui.label(RichText::new(clock(scene, minutes)).monospace().color(Tokens::get().track_text).size(size));
            ui.colored_label(Tokens::get().text_dim, format!("{} · UTC", scene.display.time_format.as_str().to_ascii_uppercase()));
            if width < 800. {
                ui.end_row();
            } else {
                ui.separator();
            }
            ui.label(RichText::new(format!("{minutes:+.6} min · TAI")).monospace().size(if width < 360. { 10.5 } else { 12. }));
            if self.dirty {
                ui.label(format!("● {}", lang.t("Unsaved")));
            }
            if transport_in_clock {
                ui.separator();
                if let Some(action) = state.transport_controls(ui, lang, self.playing, self.speed, !replaying) {
                    command = Some(action);
                }
            }
            // In a wrapping row available_width includes the occupied clock
            // cells. Reserving that width again splits the zoom controls.
            if width >= 800. {
                ui.add_space((ui.available_width() - 178.).clamp(4., 4096.));
            }
            for (enabled, icon, id, key) in [
                (true, Icon::Height, "ui.timeline.height", "Track height"),
                (state.layers.zoom > 0, Icon::ZoomOut, "ui.timeline.out", "Zoom -"),
                (state.layers.zoom < stkcraft_scenario::timeline::MAX_ZOOM_POWER, Icon::ZoomIn, "ui.timeline.in", "Zoom +"),
                (true, Icon::Fit, "ui.timeline.fit", "Fit timeline"),
                (true, Icon::Close, "ui.window.time", "Close"),
            ] {
                if id == "ui.timeline.out" || id == "ui.window.time" {
                    ui.separator();
                }
                if tool(ui, icon, lang.t(key), enabled && (!replaying || id == "ui.window.time"), icon == Icon::Height && state.layers.compact)
                    .clicked()
                {
                    command = Some(id);
                }
            }
        });
        ui.separator();
        theme::tool_row(ui, "timeline-layers", |ui| {
            open_access = icons::button(ui, Icon::Access, 18., lang.t("Access")).clicked();
            let target = self.station_target(scene);
            let station_tip = format!(
                "{} → {}\n{}",
                lang.t("All stations"),
                target.unwrap_or_default(),
                lang.t("Compute and pin each station for the selected satellite")
            );
            if tool(ui, Icon::Stations, &station_tip, idle, false).clicked() {
                command = Some("ui.timeline.stations");
            }
            if tool(
                ui,
                Icon::Stack,
                &format!("{} ({})", lang.t("Views"), scene.timeline_views().len() + scene.chains().len()),
                true,
                state.views_open,
            )
            .clicked()
            {
                command = Some("ui.timeline.views");
            }
            if let Some(id) = state.layers.duration.button(ui, lang, !replaying) {
                command = Some(id);
            }
            if run.is_some() && tool(ui, Icon::Pin, lang.t("Pin track"), !replaying && state.layers.can_pin(run), false).clicked() {
                command = Some("ui.timeline.pin");
            }
            if !state.layers.rows.is_empty()
                && tool(ui, Icon::Merge, lang.t("Combine tracks"), idle, state.layers.comparison.is_some() && state.layers.pair.is_none()).clicked()
            {
                command = Some("ui.timeline.intervals");
            }
            if !state.layers.rows.is_empty()
                && tool(ui, Icon::Schedule, &format!("{} · T", lang.t("Fixed time offset")), idle, state.layers.schedule.applied.is_some()).clicked()
            {
                command = Some("ui.timeline.schedule");
            }
            if state.layers.rows.len() >= 2
                && tool(ui, Icon::Difference, &format!("{} · D", lang.t("Compare two tracks")), idle, state.layers.pair.is_some()).clicked()
            {
                command = Some("ui.timeline.difference");
            }
            if source.is_some() && state.layers.detail.is_none() && tool(ui, Icon::Report, lang.t("Report"), idle, false).clicked() {
                command = Some("ui.timeline.report");
            }
            if source.is_some() && state.layers.detail.is_none() {
                ui.separator();
                for (icon, label, selected, help, id) in [
                    (Icon::Aer, "AER", aer.is_some(), "Geometric AER · unverified", "ui.timeline.aer"),
                    (
                        Icon::Rates,
                        lang.t("AER rates"),
                        rates.is_some(),
                        "Range rate is positive when receding. Angular rates are unavailable at the vertical.",
                        "ui.timeline.aer_rates",
                    ),
                    (Icon::Summary, lang.t("AER summary"), summary.is_some(), "Per pass: extrema and time averages", "ui.timeline.aer_summary"),
                ] {
                    if tool(ui, icon, &format!("{label}\n{}", lang.t(help)), idle && source.is_some_and(|r| r.evidence.is_some()), selected).clicked()
                    {
                        command = Some(id);
                    }
                }
            }
            if let Some(name) = lighting_target {
                let matched = lighting.as_ref().is_some_and(|p| p.target == name);
                for (is_preview, icon, id, key) in [
                    (false, Icon::Sun, "ui.timeline.lighting", "Satellite lighting"),
                    (true, Icon::Warning, "ui.timeline.lighting_preview", "Low precision lighting preview"),
                ] {
                    let active = matched && lighting.as_ref().is_some_and(|p| p.analytic == is_preview);
                    let label = if active { "Close lighting tracks" } else { key };
                    let source = if is_preview { "≈ Meeus" } else { "DE440s" };
                    if tool(ui, icon, &format!("{} · {name} · {source}", lang.t(label)), idle, active).clicked() {
                        command = Some(if active { "ui.timeline.lighting_close" } else { id });
                    }
                }
            }
            if let Some(data) = &lighting {
                if lighting_target != Some(data.target.as_str()) && tool(ui, Icon::Close, lang.t("Close lighting tracks"), idle, false).clicked() {
                    command = Some("ui.timeline.lighting_close");
                }
                let caption = if data.analytic { "≈ Meeus" } else { "DE440s" };
                ui.label(RichText::new(format!("{} · {caption}", data.target.chars().take(16).collect::<String>())).small()).on_hover_text(format!(
                    "{} · {}\n{}",
                    data.target,
                    lang.t("Unverified"),
                    data.digest
                ));
            }
            if let Some(name) = orbit_target
                && tool(ui, Icon::Planet, &format!("ICRF · {name}"), idle, orbit.is_some()).clicked()
            {
                command = Some("ui.timeline.orbit");
            }
            if orbit.is_some() {
                ui.strong(self.report_target.chars().take(22).collect::<String>()).on_hover_text(&self.report_target);
                for (velocity, key, id) in [(false, "Position", "ui.timeline.position"), (true, "Velocity", "ui.timeline.velocity")] {
                    if tool(ui, if velocity { Icon::Velocity } else { Icon::Position }, lang.t(key), true, self.orbit_velocity == velocity).clicked()
                    {
                        command = Some(id);
                    }
                }
            }
            if !state.layers.rows.is_empty() || run.is_some() {
                if ui.available_width() < 158. {
                    ui.end_row();
                } else {
                    ui.separator();
                }
                let solo = state.layers.solo;
                let label = lang.t(if solo { "End solo" } else { "Solo track" });
                if tool(ui, Icon::Solo, &format!("{label} · S"), !replaying && state.layers.detail.is_none() && source.is_some(), solo).clicked() {
                    command = Some("ui.timeline.solo");
                }
                let hidden = solo || state.layers.live_hidden || state.layers.rows.iter().any(|l| !l.visible);
                if hidden && tool(ui, Icon::ShowAll, lang.t("Show all tracks"), !replaying, false).clicked() {
                    command = Some("ui.timeline.show_all");
                }
            }
            let pinned = state.layers.selected.filter(|_| state.layers.detail.is_none());
            for (enabled, icon, id, key) in [
                (pinned.is_some_and(|i| i > 0), Icon::Up, "ui.timeline.up", "Move track up"),
                (pinned.is_some_and(|i| i + 1 < state.layers.rows.len()), Icon::Down, "ui.timeline.down", "Move track down"),
                (pinned.is_some(), Icon::Unpin, "ui.timeline.remove", "Unpin track"),
            ] {
                if state.layers.detail.is_some() || state.layers.rows.is_empty() {
                    continue;
                }
                if tool(ui, icon, lang.t(key), enabled && !replaying, false).clicked() {
                    command = Some(id);
                }
            }
        });
        if !transport_in_clock {
            theme::tool_row(ui, "timeline-transport", |ui| {
                if let Some(action) = state.transport_controls(ui, lang, self.playing, self.speed, !replaying) {
                    command = Some(action);
                }
            });
        }
        if state.layers.duration.open
            && let Some(id) = ui.add_enabled_ui(!replaying, |ui| state.layers.duration.fields(ui, lang)).inner
        {
            command = Some(id);
        }
        let marks = state.layers.marks;
        let marked = marks.enter.zip(marks.exit);
        let can_mark_clip = !replaying && (source.is_some() || state.layers.detail.is_some());
        if state.views_open
            && let Some(id) = state.view_editor(ui, scene, lang, idle)
        {
            command = Some(id);
        }
        if !scene.analysis_minutes().is_ok_and(|(a, b)| (a..=b).contains(&minutes)) {
            ui.colored_label(Tokens::get().warn, lang.t("Time outside scenario"));
        }
        if let Some(pair) = &state.layers.pair
            && let Some(id) = pair.controls(ui, lang, &state.layers, idle)
        {
            command = Some(id);
        }
        if state.layers.schedule.applied.is_some()
            && let Some(id) = state.layers.schedule.controls(ui, lang, &state.layers.rows, idle)
        {
            command = Some(id);
        }
        let prior_detail = state.layers.detail;
        let prior = state.layers.selected;
        let was_detached = state.layers.detached;
        let action = if replaying {
            ui.add_enabled_ui(false, |ui| tracks::tracks(ui, scene, minutes, run, lang, &mut state.layers, None)).inner
        } else {
            tracks::tracks(ui, scene, minutes, run, lang, &mut state.layers, profiles)
        };
        theme::tool_row(ui, "timeline-marks", |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let mark_tip = lang.t("Shift-drag the ruler to mark a range");
            if width >= 352. {
                ui.strong(lang.t("Playback range")).on_hover_text(mark_tip);
            }
            for (key, label, id, at, go, tip) in [
                ("I", "Mark in", "ui.timeline.mark_in", marks.enter, "ui.timeline.goto_in", "Go to in"),
                ("O", "Mark out", "ui.timeline.mark_out", marks.exit, "ui.timeline.goto_out", "Go to out"),
            ] {
                if tool(
                    ui,
                    if key == "I" { Icon::MarkIn } else { Icon::MarkOut },
                    &format!("{} · {key}\n{mark_tip}", lang.t(label)),
                    !replaying,
                    at.is_some(),
                )
                .clicked()
                {
                    command = Some(id);
                }
                let value = at.map(|m| format!("{m:.6}")).unwrap_or_else(|| "—".into());
                if ui
                    .add_enabled(!replaying && at.is_some(), egui::Button::new(RichText::new(value).monospace()))
                    .on_hover_text(format!(
                        "{} · Shift+{key}\n{}",
                        lang.t(tip),
                        at.map(|m| format!("{m} min · TAI\n{}", clock(scene, m))).unwrap_or_default()
                    ))
                    .clicked()
                {
                    command = Some(go);
                }
            }
            ui.monospace("min · TAI");
            if width < 650. && (marks.enter.is_some() || marks.exit.is_some()) {
                ui.end_row();
            } else {
                ui.separator();
            }
            if tool(ui, Icon::Clip, &format!("{} · X", lang.t("Mark interval")), can_mark_clip, false).clicked() {
                command = Some("ui.timeline.mark_clip");
            }
            for (icon, enabled, key, id, chosen) in [
                (Icon::ZoomIn, marked.is_some(), "Zoom to range", "ui.timeline.fit_range", false),
                (Icon::Loop, marked.is_some(), "Loop range", "ui.timeline.loop_range", marks.looping),
                (Icon::Time, marked.is_some() && self.scenario_edit.is_none(), "Use marks for analysis", "ui.timeline.edit_period", false),
                (Icon::Clear, marks.enter.is_some() || marks.exit.is_some(), "Clear marks", "ui.timeline.clear_range", false),
            ] {
                if (marks.enter.is_some() || marks.exit.is_some()) && tool(ui, icon, lang.t(key), !replaying && enabled, chosen).clicked() {
                    command = Some(id);
                }
            }
            if let Some((a, b)) = marked {
                let dt = (b - a) * 60.;
                let value = if dt < 0.001 { format!("{dt:.3e}") } else { format!("{dt:.3}") };
                ui.monospace(format!("Δt {value} s")).on_hover_text(format!("{dt} s"));
            }
            if state.range_error {
                ui.colored_label(Tokens::get().warn, lang.t("Choose an interval or check the mark order"));
            }
        });
        if !same_source {
            state.layers.selected = prior;
            state.layers.detached = was_detached;
        } else if action.picked {
            state.layers.detail = None;
            state.notice = None;
        } else if let Some(kind) = action.detail {
            state.layers.solo = false;
            state.layers.detail = Some(kind);
            state.notice = None;
        }
        if same_source && let Some(index) = action.schedule_index {
            state.layers.schedule.cursor = index;
        }
        if let Some(overlay) = action.overlay {
            command = Some(overlay);
        } else if action.toggle {
            command = Some("ui.timeline.visibility");
        } else if action.solo && (!state.layers.solo || prior == state.layers.selected) {
            // Clicking another S while isolating already moved the focus to that source.
            command = Some("ui.timeline.solo");
        }
        if prior != state.layers.selected || was_detached != state.layers.detached || prior_detail != state.layers.detail {
            state.active = None;
            state.page = 0;
        }
        let mut jump = action.jump;
        if !same_source {
            command = None;
            jump = None;
        }
        let pinned = state.layers.selected.and_then(|i| state.layers.rows.get(i)).map(|l| Arc::clone(&l.run));
        let selected = pinned.as_deref().or(run).filter(|_| !state.layers.detached);
        let derived = state.layers.detail.zip(state.layers.comparison.as_deref());
        if selected.is_none() && derived.is_none() {
            state.active = None;
        }
        if let Some(key) = state.notice {
            ui.colored_label(Tokens::get().warn, lang.t(key));
        }
        if stale && pinned.is_none() {
            ui.colored_label(Tokens::get().warn, lang.t("Access changed. Recompute."));
        } else if matches!(self.panel_analysis.as_ref().map(|p| &p.intent), Some(AnalysisIntent::Access { .. }))
            || self.startup_analysis == Some(RightTab::Access)
        {
            ui.label(lang.t("Computing access"));
        } else if selected.is_none() && derived.is_none() && !replaying && !state.layers.detached {
            ui.colored_label(
                Tokens::get().text_dim,
                if self.access_status == "Access: not computed" { lang.t("Access: not computed") } else { &self.access_status },
            );
        }
        let mut table_seek = None;
        if selected.is_some() || derived.is_some() {
            table_seek = table(ui, scene, minutes, selected, lang, &mut state, &mut command).filter(|_| same_source);
            jump = table_seek.or(jump);
            if !same_source {
                command = None;
            }
        }
        if replaced && was_looping {
            self.playing = false;
        }
        if same_source
            && !replaying
            && let Some((a, b)) = action.mark
        {
            // The gesture is bound to the rendered snapshot while the lock
            // is held. Discard a reversed or collapsed TAI pair atomically.
            state.range_error = !state.layers.marks.update(scene, Some(a), Some(b));
            if !state.range_error && was_looping {
                self.playing = false;
            }
            ui.ctx().request_repaint();
        }
        let held = ui.input(|i| i.pointer.primary_down());
        let target = jump.map(|at| {
            let expected = state.gesture.as_ref().or(revision.as_ref());
            crate::seek::seek(&mut engine, expected, at, &mut self.playing)
        });
        // The playhead can already be on the first member while the
        // user browses another page of the group. Re-anchor even in that
        // case, but only after the revision-checked seek succeeds.
        if table_seek.is_some() && matches!(target, Some(Ok(_))) {
            state.active = None;
        }
        if let Some(Err(error)) = &target {
            self.status = error.to_string();
            ui.colored_label(Tokens::get().warn, &self.status);
        }
        if !held {
            state.gesture = None;
            state.layers.drag_mark = None;
            state.pressed_track = None;
            state.pressed_aer = None;
            state.pressed_summary = None;
            state.pressed_rates = None;
            state.pressed_lla = None;
            state.pressed_lighting = None;
            state.pressed_orbit = None;
            state.pressed_comparison = None;
            state.pressed_pair = None;
            state.pressed_schedule = None;
            state.pressed_detail = None;
        }
        if jump.is_some() {
            ui.ctx().request_repaint();
        }
        self.timeline = state;
        if same_source && action.picked {
            self.track_endpoint(&engine, false);
        }
        drop(engine);
        if open_access {
            self.run_command("ui.window.access");
        }
        if let Some(id) = command {
            self.run_command(id);
        }
        if let Some((request, detail)) = self.timeline.copy_requested.take()
            && detail == self.timeline.layers.detail
            && let Some(report) = self.timeline.layers.comparison.as_ref()
            && request.ptr_eq(&Arc::downgrade(report))
            && shared.lock().is_ok_and(|e| e.scene_revision() == revision)
        {
            if detail == Some(Operation::Coincidence) {
                if let Some(csv) = report.coincidence_csv() {
                    ui.ctx().copy_text(csv);
                }
            } else {
                ui.ctx().copy_text(report.to_csv());
            }
        }
        if same_source && let Some((from, to)) = action.reorder {
            for _ in 0..from.abs_diff(to) {
                self.run_command(if from < to { "ui.timeline.down" } else { "ui.timeline.up" });
            }
        }
        stkcraft_trace::function_result("ui::draw_timeline", || {
            json!({"input":{"minutes":minutes,"width_pt":width,"time_scale":"TAI","windows":count,"schedule":self.timeline.layers.schedule.applied.as_ref().map(|v|&v.data.digest),"difference":self.timeline.layers.pair.as_ref().map(|v|&v.digest),"expired":stale,"summary_rows":summary.as_ref().map(|r|r.len()),"rate_rows":rates.as_ref().map(|r|r.len()),
                "kernel_set":revision.as_ref().map(SceneRevision::kernel_set_sha256),"eop":revision.as_ref().and_then(SceneRevision::eop_sha256)},
                "output":{"derived":self.timeline.layers.detail.map(|k|format!("{k:?}")),"active":self.timeline.active,"seek_minutes":jump,"table_seek":table_seek.is_some(),"applied":target.as_ref().map(Result::is_ok),"access_opened":open_access,"layers":self.timeline.layers.rows.len(),"solo":self.timeline.layers.solo,"action":command},
                "error":target.as_ref().and_then(|r|r.as_ref().err()).map(|_|"seek_failed")})
        });
    }
}
