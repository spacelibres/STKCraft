//! A local view over complete solves. All hit testing and transport use
//! selected offsets. Evidence is always looked up by the original ordinal.
use super::*;
use std::borrow::Cow;
use stkcraft_engine::intervals::{
    DurationFilter, DurationSelection, GapRule, GroupedIntervals, IntervalEnd, IntervalGroup, IntervalLimit, Span, parse_duration_seconds as limit,
};
use stkcraft_trace::function_result;

// One immutable predicate for painting, picking, transport and stale
// gesture rejection. No view operation alters the underlying solve.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) struct Criteria {
    duration: Option<DurationFilter>,
    ordinal: Option<IntervalLimit>,
    gap: Option<GapRule>,
}

pub(super) struct Projection<'a> {
    pub windows: Cow<'a, [(f64, f64)]>,
    pub selected: Option<DurationSelection>,
    pub grouped: Option<GroupedIntervals>,
    pub invalid: bool,
}

impl<'a> Projection<'a> {
    pub fn new(filter: Option<Criteria>, windows: &'a [(f64, f64)], spans: &[Span]) -> Self {
        let view = if let Some(filter) = filter {
            let selection = (|| {
                if windows.len() != spans.len() {
                    return None;
                }
                let rows = spans.iter().map(|s| (s.start_ns, s.end_ns));
                // Flatten only the original members. Using group envelopes as
                // windows would create fictional hits in the gaps.
                let grouped = match filter.gap {
                    Some(rule) => Some(rule.group(rows.clone(), filter.duration, filter.ordinal)?),
                    None => None,
                };
                let selected = match (&grouped, filter.ordinal) {
                    (Some(set), _) => DurationSelection {
                        original_count: set.original_count,
                        numbers: set.groups.iter().flat_map(|g| g.numbers.iter().copied()).collect(),
                        total_ns: set.selected_ns,
                    },
                    (None, Some(cut)) => {
                        let kept = cut.select(rows, filter.duration)?;
                        DurationSelection { original_count: kept.original_count, numbers: kept.numbers, total_ns: kept.total_ns }
                    }
                    (None, None) => filter.duration?.select(rows)?,
                };
                let subset = selected.numbers.iter().map(|n| windows.get(n.checked_sub(1)?).copied()).collect::<Option<Vec<_>>>()?;
                Some(Self { windows: Cow::Owned(subset), selected: Some(selected), grouped, invalid: false })
            })();
            // Broken input must never fall back to an apparently valid full track.
            selection.unwrap_or(Self { windows: Cow::Borrowed(&[]), selected: None, grouped: None, invalid: true })
        } else {
            Self { windows: Cow::Borrowed(windows), selected: None, grouped: None, invalid: false }
        };
        function_result("ui::duration::Projection::new", || {
            json!({
                "input":{"rows":windows.len(),"spans":spans.len(),"filtered":filter.is_some(),"gap":filter.and_then(|q|q.gap).map(|v|format!("{v:?}")),"ordinal":filter.and_then(|q|q.ordinal).map(|cut|format!("{cut:?}")),"time_scale":"TAI","unit":"ns"},
                "output":{"visible":view.windows.len(),"groups":view.grouped.as_ref().map(|s|s.groups.len()),"bridged_ns":view.grouped.as_ref().map(|s|s.bridged_ns.to_string()),"total_ns":view.selected.as_ref().map(|s|s.total_ns.to_string())},"error":view.invalid
            })
        });
        view
    }

    pub fn original(&self, rank: usize) -> Option<usize> {
        let index = match &self.selected {
            Some(s) => s.numbers.get(rank).and_then(|n| n.checked_sub(1)),
            None => (rank < self.windows.len()).then_some(rank),
        };
        function_result("ui::duration::Projection::original", || {
            json!({
                "input":{"rank":rank,"visible":self.windows.len()},"output":{"index":index},"error":index.is_none()
            })
        });
        index
    }

    /// Zero-based group and first visible rank for a table row. The
    /// original numbers remain sorted even after a tail cut with holes.
    pub fn member(&self, rank: usize) -> Option<(usize, usize, &IntervalGroup)> {
        let result = (|| {
            let groups = &self.grouped.as_ref()?.groups;
            let numbers = &self.selected.as_ref()?.numbers;
            let n = numbers.get(rank)?;
            let id = groups.partition_point(|g| g.numbers.last().is_some_and(|last| last < n));
            let group = groups.get(id)?;
            let offset = group.numbers.binary_search(n).ok()?;
            Some((id, rank.checked_sub(offset)?, group))
        })();
        function_result("ui::duration::Projection::member", || {
            json!({"input":{"rank":rank,"visible":self.windows.len(),"grouped":self.grouped.is_some()},
                "output":{"group_and_first_rank":result.map(|(id,first,_)|(id,first))},"error":result.is_none()})
        });
        result
    }

    /// Visible position and original zero-based index. Preserve the source
    /// convention for a seek to the exact stop and half-open combined sets.
    pub fn at(&self, minutes: f64, combined: bool) -> Option<(usize, usize)> {
        let result = self
            .windows
            .iter()
            .position(|&(a, b)| if combined { (a..b).contains(&minutes) } else { (a..=b).contains(&minutes) })
            .and_then(|rank| Some((rank, self.original(rank)?)));
        function_result("ui::duration::Projection::at", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","combined":combined,"visible":self.windows.len()},
                "output":{"rank_and_index":result},"error":self.invalid
            })
        });
        result
    }
}

const INVALID_GAP: &str = "Invalid gap in seconds";
const GAP_MIN: &str = "Keep gaps ≥ threshold";
const GAP_MAX: &str = "Keep gaps ≤ threshold";
const GAP_TIP: &str = "Group across other gaps. Leave blank to disable grouping.";
const INVALID_COUNT: &str = "Enter a count from 1 to 20001";
const INVALID_RANGE: &str = "Invalid duration range";
const COUNT_TIP: &str = "After duration filtering, keep 1–20001 intervals per lane. Leave N blank for all.";

#[derive(Default, Clone, PartialEq, Eq)]
struct Draft {
    bounds: [String; 2],
    count: String,
    last: bool,
    gap: String,
    keep_small: bool,
}

impl Draft {
    fn criteria(&self) -> Result<Criteria, &'static str> {
        let [lo, hi] = &self.bounds;
        let result = (|| {
            let duration = if lo.is_empty() && hi.is_empty() {
                None
            } else {
                let lo = limit(lo).map_err(|_| INVALID_RANGE)?;
                let hi = limit(hi).map_err(|_| INVALID_RANGE)?;
                Some(DurationFilter::new(lo, hi).ok_or(INVALID_RANGE)?)
            };
            let ordinal = if self.count.is_empty() {
                None
            } else {
                // A pasted sign, decimal or overlong number must not silently
                // turn into a valid count. The shared type enforces the cap.
                let end = if self.last { IntervalEnd::Last } else { IntervalEnd::First };
                let count = self.count.as_str();
                if count.len() > 5 || count.starts_with('0') || !count.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(INVALID_COUNT);
                }
                Some(count.parse().ok().and_then(|n| IntervalLimit::new(end, n)).ok_or(INVALID_COUNT)?)
            };
            let gap =
                limit(&self.gap).map_err(|_| INVALID_GAP)?.map(|ns| if self.keep_small { GapRule::KeepAtMost(ns) } else { GapRule::KeepAtLeast(ns) });
            if duration.is_none() && ordinal.is_none() && gap.is_none() {
                return Err(INVALID_RANGE);
            }
            Ok(Criteria { duration, ordinal, gap })
        })();
        function_result("ui::duration::Draft::criteria", || {
            json!({
                "input":{"minimum_bytes":lo.len(),"maximum_bytes":hi.len(),"count_bytes":self.count.len(),"gap_bytes":self.gap.len(),"keep_small":self.keep_small,"last":self.last,"unit":"s","time_scale":"TAI"},
                "output":{"gap_ns":result.ok().and_then(|q|q.gap).map(|v|format!("{v:?}")),"duration":result.ok().is_some_and(|q|q.duration.is_some()),"ordinal":result.ok().and_then(|q|q.ordinal).map(|cut|format!("{cut:?}"))},
                "error":result.is_err(),"reason":result.err()
            })
        });
        result
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub applied: Option<Criteria>,
    pub open: bool,
    draft: Draft,
    saved: Draft,
    focus: Option<usize>,
    error: Option<&'static str>,
}

impl Editor {
    pub fn change(&mut self, action: &str) -> bool {
        let before = self.applied;
        let ok = match action {
            "duration" => {
                self.open = !self.open;
                self.focus = self.open.then_some(0);
                self.draft.clone_from(&self.saved);
                self.error = None;
                true
            }
            "first_intervals" | "last_intervals" | "keep_gaps_at_least" | "keep_gaps_at_most" => {
                if !self.open {
                    self.draft.clone_from(&self.saved);
                }
                self.open = true;
                if matches!(action, "first_intervals" | "last_intervals") {
                    self.focus = Some(2);
                    self.draft.last = action == "last_intervals";
                } else {
                    self.focus = Some(3);
                    self.draft.keep_small = action == "keep_gaps_at_most";
                }
                true
            }
            "apply_duration" if self.open => match self.draft.criteria() {
                Ok(filter) => {
                    self.saved.clone_from(&self.draft);
                    self.applied = Some(filter);
                    self.open = false;
                    self.error = None;
                    self.focus = None;
                    true
                }
                Err(error) => {
                    self.error = Some(error);
                    self.focus = Some(match error {
                        INVALID_COUNT => 2,
                        INVALID_GAP => 3,
                        _ => 0,
                    });
                    false
                }
            },
            "clear_duration" => {
                *self = Self::default();
                true
            }
            _ => false,
        };
        function_result("ui::duration::Editor::change", || {
            json!({
                "input":{"gap_min":action=="keep_gaps_at_least","gap_max":action=="keep_gaps_at_most","apply":action=="apply_duration","clear":action=="clear_duration","active":before.is_some(),"time_scale":"TAI"},
                "output":{"open":self.open,"last":self.draft.last,"keep_small":self.draft.keep_small,"active":self.applied.is_some(),"changed":before!=self.applied},"error":!ok
            })
        });
        ok
    }

    pub fn button(&self, ui: &mut egui::Ui, lang: Language, enabled: bool) -> Option<&'static str> {
        let [lo, hi] = &self.saved.bounds;
        let caption = match (lo.is_empty(), hi.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("≥ {lo} s"),
            (true, false) => format!("≤ {hi} s"),
            _ if lo == hi => format!("= {lo} s"),
            _ => format!("{lo} – {hi} s"),
        };
        let mut tip = format!("{} · F\n{}", lang.t("Filter intervals"), lang.t(COUNT_TIP));
        if !caption.is_empty() {
            tip.push_str(&format!("\n{caption} · TAI"));
        }
        let count = &self.saved.count;
        if !count.is_empty() {
            let heading = lang.t(if self.saved.last { "Last N intervals" } else { "First N intervals" });
            tip.push_str(&format!("\n{heading} · N = {count}"));
        }
        let gap = &self.saved.gap;
        let small = self.saved.keep_small;
        if !gap.is_empty() {
            tip.push_str(&format!("\n{} · {gap} s · TAI", lang.t(if small { GAP_MAX } else { GAP_MIN })));
        }
        let mut cmd = tool(ui, Icon::Filter, &tip, enabled, self.open || self.applied.is_some()).clicked().then_some("ui.timeline.duration");
        if self.applied.is_some() && !self.open {
            let color = Tokens::get().track_text;
            if !count.is_empty() {
                let icon = if self.saved.last { Icon::NextEdge } else { Icon::PrevEdge };
                icons::show(ui, icon, 16., color).on_hover_text(&tip);
                ui.label(RichText::new(format!("N={count}")).monospace().color(color)).on_hover_text(&tip);
                if !caption.is_empty() || !gap.is_empty() {
                    ui.separator();
                }
            }
            if !gap.is_empty() {
                icons::show(ui, if small { Icon::GapSmall } else { Icon::GapLarge }, 16., color).on_hover_text(&tip);
                let symbol = if small { "≤" } else { "≥" };
                let label = RichText::new(format!("{symbol} {gap} s")).monospace().color(color);
                ui.add(egui::Label::new(label).truncate()).on_hover_text(&tip);
            }
            if !caption.is_empty() {
                if !gap.is_empty() {
                    ui.separator();
                    icons::show(ui, Icon::Clip, 16., color).on_hover_text(&tip);
                }
                let label = RichText::new(&caption).monospace().color(color);
                ui.add(egui::Label::new(label).truncate()).on_hover_text(tip);
            }
            if tool(ui, Icon::Clear, &format!("{} · Shift+F", lang.t("Clear interval filter")), enabled, false).clicked() {
                cmd = Some("ui.timeline.clear_duration");
            }
        }
        function_result(
            "ui::duration::Editor::button",
            || json!({"input":{"enabled":enabled,"open":self.open,"filtered":self.applied.is_some(),"ordinal":!count.is_empty(),"grouped":!gap.is_empty(),"keep_small":small},"output":{"command":cmd}}),
        );
        cmd
    }

    pub fn fields(&mut self, ui: &mut egui::Ui, lang: Language) -> Option<&'static str> {
        let mut command = None;
        // Read key events before a single-line editor consumes them. Route
        // shortcuts only for the focused field, never an unrelated text edit.
        let shortcut = ui.input(|i| {
            i.events.iter().find_map(|event| {
                let egui::Event::Key { key, modifiers, pressed: true, repeat: false, .. } = event else { return None };
                use egui::{Key, Modifiers};
                match (*key, *modifiers) {
                    (Key::Home, Modifiers::ALT) => Some("ui.timeline.first_intervals"),
                    (Key::End, Modifiers::ALT) => Some("ui.timeline.last_intervals"),
                    (Key::PageUp, Modifiers::ALT) => Some("ui.timeline.keep_gaps_at_least"),
                    (Key::PageDown, Modifiers::ALT) => Some("ui.timeline.keep_gaps_at_most"),
                    (Key::F, Modifiers::SHIFT) => Some("ui.timeline.clear_duration"),
                    (Key::Escape, Modifiers::NONE) => Some("ui.timeline.duration"),
                    (Key::Enter, Modifiers::NONE) => Some("ui.timeline.apply_duration"),
                    _ => None,
                }
            })
        });
        let available = ui.available_width();
        let narrow = available < 520.;
        let stack_gap = available < 780.;
        let width = ((available
            - if narrow {
                106.
            } else if stack_gap {
                280.
            } else {
                558.
            })
            * 0.5)
            .clamp(72., 144.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4., 4.);
            ui.strong(if narrow { "Δt · s".to_owned() } else { format!("{} · s", lang.t("Duration")) })
                .on_hover_text(lang.t("Inclusive limits in TAI seconds"));
            let mut field = |ui: &mut egui::Ui, i: usize, value: &mut String, caption: &str, symbol: &str| {
                let label = ui.strong(symbol).on_hover_text(caption);
                let edit = egui::TextEdit::singleline(value)
                    .id_salt(("duration-limit", i))
                    // Keep an extra digit for rejection instead of silently
                    // accepting a valid prefix of an out-of-range paste.
                    .char_limit(if i == 2 { 6 } else { 41 })
                    .desired_width(match i {
                        2 => 52.,
                        3 => 130.,
                        _ => width,
                    })
                    .font(egui::TextStyle::Monospace);
                let r = ui.add(edit).labelled_by(label.id);
                if self.focus == Some(i) {
                    self.focus = None;
                    r.request_focus();
                }
                if r.changed() {
                    self.error = None;
                }
                if r.has_focus() || r.lost_focus() {
                    command = shortcut;
                }
                r.on_hover_text(caption);
            };
            let [lo, hi] = &mut self.draft.bounds;
            field(ui, 0, lo, lang.t("Minimum duration"), "≥");
            field(ui, 1, hi, lang.t("Maximum duration"), "≤");
            if narrow {
                ui.end_row();
            } else {
                ui.separator();
            }
            field(ui, 2, &mut self.draft.count, lang.t(COUNT_TIP), "N");
            let mut choice = None;
            for (last, icon, title, key, id) in [
                (false, Icon::PrevEdge, "First N intervals", "Alt+Home", "ui.timeline.first_intervals"),
                (true, Icon::NextEdge, "Last N intervals", "Alt+End", "ui.timeline.last_intervals"),
            ] {
                if tool(ui, icon, &format!("{} · {key}", lang.t(title)), true, self.draft.last == last).clicked() {
                    choice = Some(id);
                }
            }
            if stack_gap && (!narrow || available < 460.) {
                ui.end_row();
            } else {
                ui.separator();
            }
            let small = self.draft.keep_small;
            let description = format!("{} · TAI (s)\n{}", lang.t(if small { GAP_MAX } else { GAP_MIN }), lang.t(GAP_TIP));
            field(ui, 3, &mut self.draft.gap, &description, if small { "≤" } else { "≥" });
            ui.strong("s").on_hover_text(&description);
            for (keep_small, icon, title, key, id) in [
                (false, Icon::GapLarge, GAP_MIN, "Alt+PageUp", "ui.timeline.keep_gaps_at_least"),
                (true, Icon::GapSmall, GAP_MAX, "Alt+PageDown", "ui.timeline.keep_gaps_at_most"),
            ] {
                let tip = format!("{} · {key}\n{}", lang.t(title), lang.t(GAP_TIP));
                if tool(ui, icon, &tip, true, small == keep_small).clicked() {
                    choice = Some(id);
                }
            }
            command = choice.or(command);
            ui.separator();
            if tool(ui, Icon::Apply, &format!("{} · Enter", lang.t("Apply interval filter")), true, false).clicked() {
                command = Some("ui.timeline.apply_duration");
            }
            if tool(ui, Icon::Clear, &format!("{} · Shift+F", lang.t("Clear interval filter")), true, false).clicked() {
                command = Some("ui.timeline.clear_duration");
            }
            if let Some(error) = self.error {
                ui.colored_label(Tokens::get().warn, lang.t(error));
            }
        });
        function_result("ui::duration::Editor::fields", || {
            json!({
                "input":{"unit":"s","time_scale":"TAI","width_pt":available,"gap_bytes":self.draft.gap.len(),"keep_small":self.draft.keep_small,"last":self.draft.last},
                "output":{"command":command,"wrapped":stack_gap},"error":self.error.is_some()
            })
        });
        command
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test-only access keeps the projection private to the timeline.
    impl TimelineState {
        pub(crate) fn check_group_projection(&self, expected: &serde_json::Value) {
            let layers = &self.layers;
            let view = if let Some(kind) = layers.detail {
                let series = kind.series(layers.comparison.as_ref().unwrap(), layers.pair.as_deref()).unwrap();
                Projection::new(layers.duration.applied, &series.windows, &series.spans)
            } else {
                let run = &layers.rows[layers.selected.unwrap()].run;
                Projection::new(layers.duration.applied, &run.overlay.windows, &run.spans)
            };
            assert!(!view.invalid);
            let actual = view.grouped.as_ref().unwrap();
            assert_eq!(expected["originalCount"], actual.original_count);
            assert_eq!(expected["eligibleCount"], actual.eligible_count);
            assert_eq!(expected["selectedNs"], actual.selected_ns.to_string());
            assert_eq!(expected["bridgedNs"], actual.bridged_ns.to_string());
            assert_eq!(expected["groups"].as_array().unwrap().len(), actual.groups.len());
            let mut first = 0;
            for (id, group) in actual.groups.iter().enumerate() {
                assert_eq!(
                    expected["groups"][id],
                    json!({
                        "numbers":group.numbers, "gapsNs":group.gaps_ns.iter().map(u128::to_string).collect::<Vec<_>>(),
                        "startOffsetNs":group.start_ns.to_string(), "endOffsetNs":group.stop_ns.to_string(),
                        "selectedNs":group.selected_ns.to_string(), "bridgedNs":group.bridged_ns.to_string()
                    })
                );
                for (i, n) in group.numbers.iter().enumerate() {
                    let rank = first + i;
                    assert_eq!(view.member(rank), Some((id, first, group)));
                    assert_eq!(view.original(rank), Some(n - 1));
                    let (a, b) = view.windows[rank];
                    assert_eq!(view.at(a.midpoint(b), layers.detail.is_some()), Some((rank, n - 1)));
                    if i > 0 {
                        let end = view.windows[rank - 1].1;
                        if a > end {
                            assert!(view.at(end.midpoint(a), layers.detail.is_some()).is_none());
                        }
                    }
                }
                first += group.numbers.len();
            }
            assert_eq!(first, view.windows.len());
            assert!(view.member(first).is_none());
        }
    }

    #[test]
    fn duration_control_commands_require_a_scene_and_reject_stale_input() {
        let shared = Arc::new(std::sync::Mutex::new(Engine::new()));
        let mut app = StkApp::new(shared.clone());
        for action in ["duration", "first_intervals", "last_intervals", "keep_gaps_at_least", "keep_gaps_at_most", "apply_duration", "clear_duration"]
        {
            assert!(!app.timeline_command(action));
            assert!(menus::navigation_commands(Language::En).iter().any(|(id, _, _)| id == &format!("ui.timeline.{action}")));
        }
        shared.lock().unwrap().execute("scenario.new", &json!({})).unwrap();
        app.run_command("ui.timeline.duration");
        assert!(app.windows.timeline && app.timeline.layers.duration.open);
        app.timeline.layers.duration.draft.bounds = ["1".into(), String::new()];
        shared.lock().unwrap().execute("scenario.new", &json!({})).unwrap();
        assert!(!app.timeline_command("apply_duration"));
        assert!(app.timeline.layers.duration.applied.is_none());
    }

    #[test]
    fn europe_union_gap_equality_and_one_ns_do_not_change_members() {
        // First two union rows (TAI minutes), P2bm europe-0.json SHA-256
        // b2f6af5d4ad5f4d0bb741a0b4b9646bf97a57a98c3f750ff83679e339c004abd.
        let windows = [(815.7046127319336, 825.6832962036133), (911.4088363647461, 923.1372756958008)];
        let series = stkcraft_engine::intervals::Series::from_windows(windows.to_vec()).unwrap();
        let threshold = 5_143_532_409_668;
        for (rule, joined) in [
            (GapRule::KeepAtLeast(threshold), false),
            (GapRule::KeepAtMost(threshold), false),
            (GapRule::KeepAtLeast(threshold + 1), true),
            (GapRule::KeepAtMost(threshold - 1), true),
        ] {
            let filter = Criteria { duration: None, ordinal: None, gap: Some(rule) };
            let view = Projection::new(Some(filter), &windows, &series.spans);
            let (id, first, group) = view.member(1).unwrap();
            let expected = usize::from(!joined);
            assert_eq!((id, first), (expected, expected));
            assert_eq!(group.bridged_ns, if joined { threshold } else { 0 });
            assert_eq!(view.windows.as_ref(), windows);
            assert_eq!(view.at(windows[0].1.midpoint(windows[1].0), true), None);
            assert_eq!(view.at(windows[1].0, true), Some((1, 1)));
            assert_eq!(view.selected.unwrap().total_ns, 598_721_008_301 + 703_706_359_863);
        }
    }

    #[test]
    fn gap_controls_apply_only_explicit_valid_thresholds() {
        let mut editor = Editor::default();
        assert!(editor.change("keep_gaps_at_least"));
        assert!(!editor.change("apply_duration"));
        assert!(editor.applied.is_none());
        editor.draft.gap = "5143.532409668".into();
        assert!(editor.change("apply_duration"));
        let saved = editor.applied;
        assert_eq!(saved.unwrap().gap, Some(GapRule::KeepAtLeast(5_143_532_409_668)));
        assert!(editor.change("keep_gaps_at_most"));
        for bad in ["0.0000000001", "-1", "NaN", "340282366920938463463374607431.768211456"] {
            editor.draft.gap = bad.into();
            assert!(!editor.change("apply_duration"));
            assert_eq!(editor.error, Some(INVALID_GAP));
            assert_eq!(editor.focus, Some(3));
            assert_eq!(editor.applied, saved);
        }
        assert!(editor.change("duration"));
        assert!(!editor.open && editor.draft == editor.saved);
        assert!(editor.change("keep_gaps_at_most"));
        editor.draft.gap = "0".into();
        assert!(editor.change("apply_duration"));
        assert_eq!(editor.applied.unwrap().gap, Some(GapRule::KeepAtMost(0)));
    }

    #[test]
    fn duration_control_decimal_limits_are_exact_and_bounded() {
        assert_eq!(limit(""), Ok(None));
        assert_eq!(limit("0.000000001"), Ok(Some(1)));
        assert_eq!(limit("41.257781982"), Ok(Some(41_257_781_982)));
        assert_eq!(limit("340282366920938463463374607431.768211455"), Ok(Some(u128::MAX)));
        for bad in ["340282366920938463463374607431.768211456", "-0", "+1", "NaN", "1e5", "5.", ".2", " 1", "0.0000000001", "1,25", &"0".repeat(41)] {
            assert!(limit(bad).is_err(), "{bad}");
        }
        let mut e = Editor::default();
        assert!(!e.change("apply_duration"));
        assert!(e.change("duration"));
        assert!(!e.change("apply_duration"));
        e.draft.bounds = ["".into(), "41.257781982".into()];
        assert!(e.change("apply_duration"));
        let previous = e.applied;
        assert_eq!(previous.and_then(|q| q.duration), DurationFilter::new(None, Some(41_257_781_982)));
        assert!(e.change("duration"));
        e.draft.bounds = ["60".into(), "41.257781982".into()];
        assert!(!e.change("apply_duration"));
        assert!(e.error.is_some() && e.open && e.applied == previous);
        assert!(e.change("duration"));
        assert!(!e.open && e.draft == e.saved);
        assert!(e.change("clear_duration"));
        assert!(e.applied.is_none());
    }

    #[test]
    fn ordinal_controls_validate_the_entire_draft_before_applying() {
        let mut e = Editor::default();
        assert!(e.change("last_intervals"));
        assert_eq!(e.focus, Some(2));
        e.draft.count = "20001".into();
        assert!(e.change("apply_duration"));
        let expected = Some(Criteria { gap: None, duration: None, ordinal: IntervalLimit::new(IntervalEnd::Last, 20001) });
        assert_eq!(e.applied, expected);
        assert!(e.change("first_intervals"));
        e.draft.bounds = ["0.000000001".into(), String::new()];
        for bad in ["0", "-1", "01", "1.0", "1e2", "+1", " 1", "2 ", "20002", "200010", "１２", "NaN"] {
            e.draft.count = bad.into();
            assert!(!e.change("apply_duration"), "{bad}");
            assert!(e.open && e.error == Some(INVALID_COUNT));
            assert_eq!(e.applied, expected);
        }
        e.draft.count = "1".into();
        e.draft.bounds[1] = "0".into();
        assert!(!e.change("apply_duration"));
        assert_eq!(e.error, Some(INVALID_RANGE));
        assert_eq!(e.applied, expected);
        e.draft.bounds[1].clear();
        assert!(e.change("apply_duration"));
        assert_eq!(
            e.applied,
            Some(Criteria { gap: None, duration: DurationFilter::new(Some(1), None), ordinal: IntervalLimit::new(IntervalEnd::First, 1) })
        );
        assert!(e.change("duration"));
        e.draft.count.clear();
        assert!(e.change("apply_duration"));
        assert_eq!(e.applied, Some(Criteria { gap: None, duration: DurationFilter::new(Some(1), None), ordinal: None }));
        assert!(e.change("clear_duration"));
        assert!(e.applied.is_none() && !e.open && e.saved == Draft::default());
    }

    #[test]
    fn duration_control_projection_and_editor_trace_errors_without_draft_text() {
        #[derive(Default)]
        struct Audit(std::sync::Mutex<Vec<serde_json::Value>>);
        impl stkcraft_trace::Sink for Audit {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, fields: serde_json::Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let sink = Arc::new(Audit::default());
        let _scope = stkcraft_trace::install(sink.clone());
        let mut editor = Editor::default();
        assert!(editor.change("duration"));
        editor.draft.bounds = ["sensitive-input".into(), String::new()];
        assert!(!editor.change("apply_duration"));
        let ctx = egui::Context::default();
        let render = |e: &mut Editor| {
            ctx.run_ui(Default::default(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    e.button(ui, Language::En, true);
                    e.fields(ui, Language::En);
                });
            })
        };
        render(&mut editor).textures_delta.clear();
        editor.draft.bounds = ["0".into(), "".into()];
        editor.draft.count = "sensitive-input".into();
        assert!(!editor.change("apply_duration"));
        editor.draft.count = "1".into();
        assert!(editor.change("keep_gaps_at_least"));
        editor.draft.gap = "sensitive-input".into();
        assert!(!editor.change("apply_duration"));
        editor.draft.gap = "0".into();
        assert!(editor.change("apply_duration"));
        assert!(editor.change("duration"));
        render(&mut editor).textures_delta.clear();
        // Exercise the invalid projection path with a deliberately missing
        // span. These are structural checks only.
        let windows = [(0., 1.)];
        let broken = Projection::new(editor.applied, &windows, &[]);
        assert!(broken.invalid && broken.windows.is_empty());
        assert!(broken.at(0., false).is_none() && broken.original(0).is_none());
        let spans = stkcraft_engine::intervals::Series::from_windows(windows.to_vec()).unwrap().spans;
        let valid = Projection::new(editor.applied, &windows, &spans);
        assert!(!valid.invalid);
        assert_eq!(valid.at(1., false), Some((0, 0)));
        assert_eq!(valid.at(1., true), None);
        assert_eq!(valid.original(1), None);
        assert_eq!(valid.member(0).unwrap().1, 0);
        assert!(valid.member(1).is_none());
        let records = sink.0.lock().unwrap();
        for name in [
            "Projection::new",
            "Projection::original",
            "Projection::member",
            "Projection::at",
            "Draft::criteria",
            "limit",
            "Editor::fields",
            "Editor::change",
        ] {
            for error in [false, true] {
                assert!(
                    records.iter().any(|r| r["function"]
                        == if name == "limit" {
                            "compute_api::durations::parse_duration_seconds".to_owned()
                        } else {
                            format!("ui::duration::{name}")
                        }
                        && r["error"] == error),
                    "{name} error={error}"
                );
            }
        }
        assert!(records.iter().any(|r| r["function"] == "ui::duration::Editor::button" && r["input"]["filtered"] == true));
        assert!(!records.iter().any(|r| r.to_string().contains("sensitive-input")));
    }
}
