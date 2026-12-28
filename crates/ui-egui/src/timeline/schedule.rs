//! The immutable schedule is derived from complete, verified access solves.
//! It never enters the access model, duration filters, snap targets or CSV.
use super::*;
use stkcraft_engine::intervals::{Schedule as Projection, ScheduleRow, ScheduleStatus, TimeOffset, Track, compare};
use stkcraft_trace::function_result;

#[derive(Default)]
pub(super) struct Editor {
    pub applied: Option<Arc<Schedule>>,
    pub cursor: usize,
    draft: String,
    error: bool,
}

pub(super) struct Schedule {
    pub data: Projection,
    swatch: usize,
}

impl Schedule {
    fn derive(engine: &Engine, layers: &layers::Layers, source: usize, offset: i128) -> Option<Self> {
        let result = (|| {
            let scene = engine.scenario.as_ref()?;
            if layers.revision.as_ref() != engine.scene_revision().as_ref() || !(1..=layers::MAX_TRACKS).contains(&layers.rows.len()) {
                return None;
            }
            // compare checks all stamps and the full window vectors before
            // canonicalizing. Never identify a source by label or row position.
            let inputs = layers
                .rows
                .iter()
                .map(|l| {
                    let run = &l.run;
                    Some(Track { proof: run.evidence.as_ref()?, from: &run.overlay.from, to: &run.overlay.to, windows: &run.overlay.windows })
                })
                .collect::<Option<Vec<_>>>()?;
            let report = compare(engine, &inputs).ok()?;
            let set = &report.source_set_sha256;
            if layers.schedule.applied.as_ref().is_some_and(|s| &s.data.source_set != set) {
                return None;
            }
            let query = TimeOffset::new(source, offset, set)?;
            let data = report.transitions.schedule(&query, set)?;
            let track = data.track_index(inputs.iter().map(|input| (input.proof.context_sha256(), input.windows.len())))?;
            let layer = layers.rows.get(track)?;
            let run = &layer.run;
            if layers.revision.as_ref() != Some(&run.revision)
                || scene.object(&run.overlay.from)?.id() != data.identity.from_id
                || scene.object(&run.overlay.to)?.id() != data.identity.to_id
            {
                return None;
            }
            Some(Self { data, swatch: layer.swatch })
        })();
        function_result(
            "ui::timeline::Schedule::derive",
            || json!({"input":{"tracks":layers.rows.len(),"source":source,"offset_ns":offset.to_string(),"revision_current":layers.revision==engine.scene_revision(),"time_scale":"TAI"},"output":result.as_ref().map(|s|json!({"source_set_sha256":s.data.source_set,"sha256":s.data.digest,"count":s.data.count,"total_ns":s.data.total_ns.to_string()})),"error":result.is_none()}),
        );
        result
    }
}

trait Item {
    fn reason(&self) -> &'static str;
    fn tip(&self, lang: Language) -> String;
    fn target(&self, action: &str) -> Option<f64>;
}

impl Item for ScheduleRow {
    fn reason(&self) -> &'static str {
        let label = match self.status {
            ScheduleStatus::Inside => "Inside period",
            ScheduleStatus::ClippedStart => "Start clipped",
            ScheduleStatus::ClippedStop => "End clipped",
            ScheduleStatus::BeforeDomain => "Before period",
            ScheduleStatus::AfterDomain => "After period",
        };
        function_result(
            "ui::timeline::schedule::Item::reason",
            || json!({"input":{"number":self.number,"status":format!("{:?}", self.status)},"output":{"label":label}}),
        );
        label
    }

    fn tip(&self, lang: Language) -> String {
        let [lo, hi] = self.original.map(|edge| edge.offset_ns);
        let reason = self.reason();
        let [a, b] = self.shifted;
        let mut text = format!("#{} · {} · TAI · ns\n{}  [{lo}, {hi})\nΔt  [{a}, {b})", self.number, lang.t(reason), lang.t("Source"));
        if let Some(s) = self.retained {
            text.push_str(&format!("\n{}  [{}, {}) · {} ns", lang.t("Schedule"), s.start_ns, s.stop_ns, s.width_ns));
        }
        function_result(
            "ui::timeline::schedule::Item::tip",
            || json!({"input":{"number":self.number,"time_scale":"TAI","reason":reason},"output":{"retained":self.retained.is_some(),"bytes":text.len()}}),
        );
        text
    }

    /// Only projection and the display clock use floating minutes. Source
    /// jumps use the original transition minute, even on an excluded row.
    fn target(&self, action: &str) -> Option<f64> {
        let result = match action {
            "schedule_origin_start" => Some(self.original[0].minutes),
            "schedule_origin_stop" => Some(self.original[1].minutes),
            "schedule_seek" => self.retained.map(|s| stkcraft_time::TimeSpan::from_nanoseconds(s.start_ns).seconds_f64() / 60.),
            _ => None,
        };
        function_result(
            "ui::timeline::schedule::Item::target",
            || json!({"input":{"number":self.number,"time_scale":"TAI","action":match action{"schedule_origin_start"|"schedule_origin_stop"|"schedule_seek"=>action,_=>"unknown"}},"output":{"minutes":result},"error":result.is_none()}),
        );
        result
    }
}

/// The UI also accepts an explicit positive sign. The shared API sees
/// only a checked integer and serializes the canonical decimal form.
fn parse_offset(draft: &str) -> Option<i128> {
    let result = (1..=40)
        .contains(&draft.len())
        .then(|| draft.parse::<i128>().ok())
        .flatten()
        .filter(|ns| draft == ns.to_string() || (*ns > 0 && draft == format!("+{ns}")));
    function_result("ui::timeline::schedule::parse_offset", || {
        json!({
            "input":{"bytes":draft.len(),"time_scale":"TAI"},"output":{"offset_ns":result.map(|ns|ns.to_string())},"error":result.is_none()
        })
    });
    result
}

impl StkApp {
    pub(crate) fn schedule_command(&mut self, action: &str) -> bool {
        let shared = self.engine.clone();
        let Ok(mut engine) = shared.lock() else {
            function_result("ui::schedule_command", || json!({"input":{"engine":false},"error":true}));
            return false;
        };
        let _scope = engine.debug_trace_scope();
        let layers = &mut self.timeline.layers;
        let accepted = (|| {
            let revision = engine.scene_revision()?;
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() || layers.revision.as_ref() != Some(&revision) {
                return None;
            }
            let editor = &mut layers.schedule;
            if action == "schedule" && editor.applied.is_some() {
                *editor = Editor::default();
                return Some(());
            }
            let (source, offset) = if action == "schedule" {
                (1, 0)
            } else {
                let current = editor.applied.as_ref()?;
                match action {
                    "schedule_apply" => {
                        editor.error = true;
                        (current.data.source, parse_offset(&editor.draft)?)
                    }
                    "schedule_source" if layers.rows.len() > 1 => (current.data.source % layers.rows.len() + 1, current.data.offset),
                    "schedule_prev" | "schedule_next" => {
                        let next = if action == "schedule_prev" { editor.cursor.checked_sub(1)? } else { editor.cursor.checked_add(1)? };
                        current.data.rows.get(next)?;
                        editor.cursor = next;
                        return Some(());
                    }
                    "schedule_origin_start" | "schedule_origin_stop" | "schedule_seek" => {
                        let minutes = current.data.rows.get(editor.cursor)?.target(action)?;
                        crate::seek::seek(&mut engine, Some(&revision), minutes, &mut self.playing).ok()?;
                        return Some(());
                    }
                    _ => return None,
                }
            };
            let Some(next) = Schedule::derive(&engine, layers, source, offset) else {
                if layers.schedule.applied.is_none() {
                    self.timeline.notice = Some("Pin computed tracks first");
                } else {
                    layers.schedule.error = true;
                }
                return None;
            };
            let cursor = if action == "schedule_apply" { layers.schedule.cursor } else { 0 };
            layers.schedule = Editor { applied: Some(Arc::new(next)), cursor, draft: offset.to_string(), error: false };
            self.windows.timeline = true;
            self.timeline.notice = None;
            Some(())
        })()
        .is_some();
        function_result(
            "ui::schedule_command",
            || json!({"input":{"action":match action{"schedule"|"schedule_apply"|"schedule_source"|"schedule_next"|"schedule_prev"|"schedule_origin_start"|"schedule_origin_stop"|"schedule_seek"=>action,_=>"unknown"},"time_scale":"TAI","tracks":layers.rows.len()},"output":{"schedule_sha256":layers.schedule.applied.as_ref().map(|s|&s.data.digest),"index":layers.schedule.cursor,"minutes":engine.minutes,"accepted":accepted},"error":!accepted}),
        );
        accepted
    }
}

impl Editor {
    pub fn controls(&mut self, ui: &mut egui::Ui, lang: Language, rows: &[layers::Layer], idle: bool) -> Option<&'static str> {
        let mut action = None;
        let width = ui.available_width();
        let t = Tokens::get();
        if let Some(s) = &self.applied {
            let current = s.data.rows.get(self.cursor);
            let label =
                rows.iter().find(|l| l.swatch == s.swatch).map(|l| format!("{} → {}", l.run.overlay.from, l.run.overlay.to)).unwrap_or_default();
            let pin = format!("L{} · #{}", s.swatch.saturating_add(1), s.data.source);
            let source_help = format!("{pin}  {label}\nSHA-256 {}\nΣ SHA-256 {}", s.data.identity.context_sha256, s.data.source_set);
            let summary = format!(
                "{} · Δt {:+} ns · TAI\n{}/{} · Σ {} ns\nSHA-256 {}",
                lang.t("Schedule only, no access test"),
                s.data.offset,
                s.data.count,
                s.data.rows.len(),
                s.data.total_ns,
                s.data.digest
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                if tool(ui, Icon::Swap, &format!("{} · Alt+T\n{source_help}", lang.t("Next schedule source")), idle && rows.len() > 1, false)
                    .clicked()
                {
                    action = Some("ui.timeline.schedule_source");
                }
                ui.strong(&pin).on_hover_text(&source_help);
                if !(410.0..680.0).contains(&width) {
                    let w = if width < 410. { (width - 104.).clamp(40., 165.) } else { 130. };
                    ui.add_sized(vec2(w, 24.), egui::Label::new(label).truncate()).on_hover_text(source_help);
                }
                if width < 410. {
                    ui.end_row();
                }
                let caption = ui.monospace("Δt").on_hover_text(lang.t("Signed time offset in nanoseconds"));
                // Reserve an extra character so a long paste fails instead of
                // being truncated into a valid decimal displacement.
                let edit = egui::TextEdit::singleline(&mut self.draft)
                    .id_salt(("schedule-ns", &s.data.digest))
                    .char_limit(41)
                    .desired_width(if width < 410. { (width - 92.).clamp(80., 240.) } else { 190. })
                    .font(egui::TextStyle::Monospace);
                // A single-line TextEdit consumes Enter. Inspect it first,
                // then require this field to own the keystroke.
                let enter = ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Enter));
                let response = ui.add_enabled(idle, edit).labelled_by(caption.id);
                if response.changed() {
                    self.error = false;
                }
                if idle && enter && (response.lost_focus() || response.has_focus()) {
                    action = Some("ui.timeline.schedule_apply");
                }
                response.on_hover_text(lang.t("Signed time offset in nanoseconds"));
                ui.monospace("ns").on_hover_text(&summary);
                if tool(ui, Icon::Apply, &format!("{} · Enter", lang.t("Apply time offset")), idle, false).clicked() {
                    action = Some("ui.timeline.schedule_apply");
                }
                if self.error {
                    ui.colored_label(t.warn, lang.t("Invalid offset, previous schedule retained"));
                }
                if width >= 960. {
                    ui.separator();
                    ui.label(lang.t("Schedule only, no access test")).on_hover_text(&summary);
                    ui.monospace(format!("{}/{}", s.data.count, s.data.rows.len())).on_hover_text(&summary);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                let help = current.map(|w| w.tip(lang)).unwrap_or_else(|| lang.t("No source windows").into());
                if tool(ui, Icon::Previous, &format!("{} · Alt+J", lang.t("Previous schedule row")), idle && self.cursor > 0, false).clicked() {
                    action = Some("ui.timeline.schedule_prev");
                }
                ui.monospace(format!("{}/{}", current.map_or(0, |w| w.number), s.data.rows.len())).on_hover_text(&help);
                if tool(
                    ui,
                    Icon::Next,
                    &format!("{} · Alt+K", lang.t("Next schedule row")),
                    idle && self.cursor.saturating_add(1) < s.data.rows.len(),
                    false,
                )
                .clicked()
                {
                    action = Some("ui.timeline.schedule_next");
                }
                for (icon, id, text, key, enabled) in [
                    (Icon::MarkIn, "ui.timeline.schedule_origin_start", "Original start", "Alt+I", current.is_some()),
                    (Icon::MarkOut, "ui.timeline.schedule_origin_stop", "Original end", "Alt+O", current.is_some()),
                    (Icon::Schedule, "ui.timeline.schedule_seek", "Scheduled start", "Shift+T", current.is_some_and(|r| r.retained.is_some())),
                ] {
                    if tool(ui, icon, &format!("{} · {key}\n{help}", lang.t(text)), idle && enabled, false).clicked() {
                        action = Some(id);
                    }
                }
                let reason = current.map_or("No source windows", |w| w.reason());
                ui.colored_label(if reason == "Inside period" { t.text_dim } else { t.warn }, lang.t(reason)).on_hover_text(help);
            });
            // Only repeat the value when the visible draft may disagree
            // with the clips or the field may scroll a long decimal.
            if self.draft != s.data.offset.to_string() || self.draft.len() > 19 {
                let mut value = RichText::new(format!("Δt {:+} ns", s.data.offset)).monospace();
                if self.draft != s.data.offset.to_string() {
                    value = value.color(t.warn);
                }
                ui.add(egui::Label::new(value).wrap()).on_hover_text(summary);
            }
        }
        function_result(
            "ui::timeline::schedule::Editor::controls",
            || json!({"input":{"width_pt":width,"idle":idle,"sha256":self.applied.as_ref().map(|s|&s.data.digest)},"output":{"command":action,"cursor":self.cursor,"invalid":self.error}}),
        );
        action
    }
}

impl Schedule {
    /// Project into exactly the parent ruler's viewport. Outline-only clips
    /// are never painted as observations, and never contribute to snapping.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        left: f32,
        view: (f64, f64),
        lang: Language,
        (hover, selected): (Option<egui::Pos2>, usize),
    ) -> (Option<String>, Option<(usize, f64)>) {
        let t = Tokens::get();
        let y = rect.center().y;
        let color = t.tracks[3];
        let lane = Rect::from_min_max(pos2(left, rect.top()), rect.max);
        let head = Rect::from_min_max(rect.min, pos2(left - 5., rect.bottom()));
        let header = painter.with_clip_rect(head);
        let hover = hover.filter(|p| rect.contains(*p));
        let mut tip = hover.map(|_| {
            format!(
                "{} · L{} · Δt {:+} ns\nΣ {} ns · TAI\nSHA-256 {}",
                lang.t("Schedule only, no access test"),
                self.swatch.saturating_add(1),
                self.data.offset,
                self.data.total_ns,
                self.data.digest
            )
        });
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1., t.track_text.gamma_multiply(0.18)));
        icons::paint(&header, Rect::from_center_size(pos2(rect.left() + 14., y), vec2(16., 16.)), Icon::Schedule, color);
        let title =
            if head.width() >= 146. { format!("{} · L{}", lang.t("Schedule"), self.swatch.saturating_add(1)) } else { lang.t("Schedule").into() };
        header.text(pos2(rect.left() + 29., y), Align2::LEFT_CENTER, title, FontId::proportional(12.), t.track_text);
        let mut nearest = None;
        let mut best = f32::INFINITY;
        let mut painted = 0;
        let clip = painter.with_clip_rect(lane);
        let visible = view.0 < view.1 && lane.width() >= 2.;
        if visible {
            let x = |v: f64| left + lane.width() * (((v - view.0) / (view.1 - view.0)).clamp(0., 1.) as f32);
            for (i, row) in self.data.rows.iter().enumerate() {
                let Some(w) = row.retained else { continue };
                let a = stkcraft_time::TimeSpan::from_nanoseconds(w.start_ns).seconds_f64() / 60.;
                let b = stkcraft_time::TimeSpan::from_nanoseconds(w.stop_ns).seconds_f64() / 60.;
                if b <= view.0 || a >= view.1 {
                    continue;
                }
                let (l, r) = (x(a), x(b));
                let end = (l + 2.).max(r).min(lane.right());
                let bar = Rect::from_min_max(pos2(l.min(end - 2.), rect.top() + 5.), pos2(end, rect.bottom() - 5.));
                let tint = if i == selected { t.interval_active } else { color };
                clip.rect_stroke(bar, 2., Stroke::new(if i == selected { 2. } else { 1.5 }, tint), egui::StrokeKind::Inside);
                if bar.width() > 38. {
                    clip.text(bar.center(), Align2::CENTER_CENTER, format!("#{}", row.number), FontId::monospace(11.), t.track_text);
                }
                for (boundary, edge, at, on_axis) in [(w.start_ns, row.shifted[0], l, a >= view.0), (w.stop_ns, row.shifted[1], r, b <= view.1)] {
                    if boundary != edge && on_axis {
                        clip.vline(at.max(left + 1.).min(rect.right() - 1.), bar.y_range(), Stroke::new(3., t.warn));
                    }
                }
                painted += 1;
                if let Some(p) = hover.filter(|p| lane.contains(*p) && bar.expand(3.).contains(*p)) {
                    let distance = (p.x - r).max(l - p.x).max(0.);
                    let score = if (l..r).contains(&p.x) { 0. } else { 1. + distance };
                    if score < best {
                        best = score;
                        nearest = Some((i, a.midpoint(b)));
                        tip = Some(row.tip(lang));
                    }
                }
            }
        }
        function_result(
            "ui::timeline::Schedule::paint",
            || json!({"input":{"sha256":self.data.digest,"viewport_min":view,"time_scale":"TAI","width_pt":rect.width(),"selected":selected},"output":{"painted":painted,"pick":nearest},"error":!visible}),
        );
        (tip, nearest)
    }
}

#[cfg(test)]
impl TimelineState {
    pub(crate) fn schedule_draft(&mut self, draft: &str) {
        self.layers.schedule.draft = draft.into();
    }

    pub(crate) fn schedule_selection(&self) -> Option<(usize, usize, i128, String)> {
        let s = self.layers.schedule.applied.as_ref()?;
        Some((s.data.source, self.layers.schedule.cursor, s.data.offset, s.data.digest.clone()))
    }

    pub(crate) fn check_invalid_view(&self) {
        let ctx = egui::Context::default();
        let s = self.layers.schedule.applied.as_ref().unwrap();
        let at = s.data.rows[0].original[0].minutes;
        ctx.run_ui(Default::default(), |ui| {
            let rect = ui.available_rect_before_wrap();
            assert_eq!(s.paint(ui.painter(), rect, rect.center().x, (at, at), Language::En, (None, 0)), (None, None));
        })
        .textures_delta
        .clear();
    }

    pub(crate) fn verify_schedule(&self, report: &serde_json::Value) {
        let v = &report["fixedTimeOffset"];
        let s = self.layers.schedule.applied.as_ref().unwrap();
        assert_eq!(s.data.source_set, report["sourceSetSha256"]);
        assert_eq!(s.data.identity.context_sha256, v["source"]["contextSha256"]);
        assert_eq!(s.data.digest, v["contextSha256"]);
        assert_eq!(s.data.source, v["offsetSource"]);
        assert_eq!(s.data.offset.to_string(), v["timeOffsetNs"]);
        assert_eq!(s.data.count, v["count"]);
        assert_eq!(s.data.total_ns.to_string(), v["totalNs"]);
        let layer = self.layers.rows.iter().find(|l| l.swatch == s.swatch).unwrap();
        assert_eq!(layer.run.evidence.as_ref().unwrap().context_sha256(), s.data.identity.context_sha256);
        let expected = v["rows"].as_array().unwrap();
        assert_eq!(s.data.rows.len(), expected.len());
        for (item, r) in s.data.rows.iter().zip(expected) {
            assert_eq!(item.number, r["number"]);
            for (i, field) in ["sourceStartChange", "sourceStopChange"].iter().enumerate() {
                let k = r[field].as_u64().unwrap() as usize;
                let change = &report["transitions"]["changes"][k - 1];
                assert_eq!(item.original[i].change, k);
                assert_eq!(item.original[i].offset_ns.to_string(), change["offsetNs"]);
                let m = layer.run.overlay.windows[item.number - 1];
                assert_eq!(item.original[i].minutes, if i == 0 { m.0 } else { m.1 });
            }
            assert_eq!(item.shifted[0].to_string(), r["shiftedStartNs"]);
            assert_eq!(item.shifted[1].to_string(), r["shiftedStopNs"]);
            assert_eq!(
                item.reason(),
                match r["status"].as_str().unwrap() {
                    "inside" => "Inside period",
                    "clippedStart" => "Start clipped",
                    "clippedStop" => "End clipped",
                    "beforeDomain" => "Before period",
                    "afterDomain" => "After period",
                    _ => panic!("unknown status"),
                }
            );
            assert!(item.tip(Language::En).contains(item.reason()));
            let w = &r["window"];
            assert_eq!(item.retained.is_none(), w.is_null());
            if let Some(span) = item.retained {
                assert_eq!(span.start_ns.to_string(), w["startOffsetNs"]);
                assert_eq!(span.stop_ns.to_string(), w["stopOffsetNs"]);
                assert_eq!(span.width_ns.to_string(), w["durationNs"]);
            }
        }
    }
}

#[test]
fn signed_offset_input_is_bounded_and_exact() {
    for n in [i128::MIN, -1, 0, 1, i128::MAX] {
        assert_eq!(parse_offset(&n.to_string()), Some(n));
        if n > 0 {
            assert_eq!(parse_offset(&format!("+{n}")), Some(n));
        }
    }
    for s in [
        "",
        "-0",
        "+0",
        " 1",
        "01",
        "--1",
        "1.2",
        "1e9",
        "１",
        "1 ns",
        "170141183460469231731687303715884105728",
        "-170141183460469231731687303715884105729",
        &"1".repeat(41),
    ] {
        assert_eq!(parse_offset(s), None);
    }
}
