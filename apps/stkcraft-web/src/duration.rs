//! Read-only presentation of checked intervals. No edit changes a job,
//! the saved scenario, the transition partition or the downloaded JSON.
use super::{View, function_result, json};
use serde_json::{Map, Value};
use stkcraft_compute_api::timeline::durations::{DurationFilter, IntervalLimit, parse_duration_seconds};
use stkcraft_compute_api::timeline::groups::GapRule;

/// A frozen copy of only the selection keys. A request never includes
/// drafts, and a reconnect uses Recovery's original request instead.
#[derive(Default)]
pub(super) struct Choice {
    pub duration: Option<DurationFilter>,
    pub limit: Option<IntervalLimit>,
    pub gap: Option<GapRule>,
    pub fields: Map<String, Value>,
}

impl Choice {
    fn gap_text(&self) -> String {
        let ns = self.gap.map(|rule| match rule {
            GapRule::KeepAtLeast(t) | GapRule::KeepAtMost(t) => t,
        });
        let text = ns
            .map(|n| format!("{}.{:09}", n / 1_000_000_000, n % 1_000_000_000).trim_end_matches('0').trim_end_matches('.').to_owned())
            .unwrap_or_default();
        function_result(
            "web::duration::Choice::gap_text",
            || json!({"input":{"time_scale":"TAI","ns":ns.map(|n|n.to_string())},"output":{"seconds":text}}),
        );
        text
    }

    pub(super) fn checked(params: &Value) -> Option<Self> {
        let result = (|| {
            let duration = DurationFilter::from_params(params).ok()?;
            let limit = IntervalLimit::from_params(params).ok()?;
            let gap = GapRule::from_params(params).ok()?;
            let fields = ["minimumDurationNs", "maximumDurationNs", "firstIntervals", "lastIntervals", "keepGapsAtLeastNs", "keepGapsAtMostNs"]
                .into_iter()
                .filter_map(|k| Some((k.to_owned(), params.get(k)?.clone())))
                .collect();
            Some(Self { duration, limit, gap, fields })
        })();
        function_result("web::duration::Choice::checked", || {
            json!({
                "input":{"gap_min":params.get("keepGapsAtLeastNs").is_some(),"gap_max":params.get("keepGapsAtMostNs").is_some(),"first":params.get("firstIntervals").is_some(),"last":params.get("lastIntervals").is_some(),"time_scale":"TAI"},
                "output":{"query":result.as_ref().map(|c|&c.fields)},"error":result.is_none()
            })
        });
        result
    }
}

#[derive(Clone, Copy)]
enum Invalid {
    Empty,
    Minimum,
    Maximum,
    Order,
    Count,
    Gap,
}

#[derive(Default)]
pub struct Editor {
    pub(super) applied: Choice,
    last: bool,
    keep_small: bool,
    pub open: bool,
    pub draft: [String; 4],
    invalid: Option<Invalid>,
}

impl Editor {
    pub fn input(&mut self, id: &str, value: &str) -> bool {
        let index = match id {
            "duration-min" => Some(0),
            "duration-max" => Some(1),
            "duration-count" => Some(2),
            "duration-gap" => Some(3),
            _ => None,
        };
        let field = index.filter(|_| self.open).and_then(|i| self.draft.get_mut(i));
        let accepted = field.is_some();
        if let Some(field) = field {
            // Keep an overflow character. Pasting a number longer than the
            // allowed 40 (duration) or 5 (count) must not validate its prefix.
            *field = value.chars().take(if index == Some(2) { 6 } else { 41 }).collect();
        }
        function_result("web::duration::Editor::input", || {
            json!({
                "input":{"field":index,"open":self.open,"bytes":value.len(),"unit":if index==Some(2){"intervals"}else{"s"},"time_scale":"TAI"},
                "output":{"accepted":accepted},"error":!accepted
            })
        });
        accepted
    }

    pub fn indexed_fields(&self) -> Option<Map<String, Value>> {
        let ok = !self.open && !self.applied.fields.is_empty();
        function_result("web::duration::Editor::indexed_fields", || {
            json!({
                "input":{"open":self.open,"active":!self.applied.fields.is_empty()},"output":{"query":ok.then_some(&self.applied.fields)},"error":!ok
            })
        });
        ok.then(|| self.applied.fields.clone())
    }

    pub(super) fn controls(&self) -> (String, String) {
        let (icon, apply, clear) = (glyph!("ui-filter"), glyph!("ui-apply"), glyph!("ui-clear"));
        let open = self.open;
        let active = !self.applied.fields.is_empty();
        let class = if active || open { "active" } else { "" };
        let [lo, hi] = self.applied.duration.map(DurationFilter::seconds_text).unwrap_or_default();
        let range = match (lo.is_empty(), hi.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("≥ {lo} s"),
            (true, false) => format!("≤ {hi} s"),
            _ if lo == hi => format!("= {lo} s"),
            _ => format!("{lo} – {hi} s"),
        };
        let range = if let Some(n) = self.applied.fields.get("firstIntervals").or_else(|| self.applied.fields.get("lastIntervals")) {
            let direction = if self.applied.fields.contains_key("lastIntervals") { "末" } else { "首" };
            let join = if range.is_empty() { "" } else { " · " };
            format!("{range}{join}{direction} {n} 段")
        } else {
            range
        };
        let range = if let Some(rule) = self.applied.gap {
            let join = if range.is_empty() { "" } else { " · " };
            let symbol = if matches!(rule, GapRule::KeepAtLeast(_)) { "≥" } else { "≤" };
            format!("{range}{join}保留间隔 {symbol} {} s", self.applied.gap_text())
        } else {
            range
        };
        let tip = format!("区间筛选 {range} · F");
        let reset = format!(r#"<button data-cmd="clearduration" title="清除区间筛选 · Shift+F" aria-label="清除区间筛选">{clear}</button>"#);
        let toggle = format!(
            r#"<button class="{class}" data-cmd="duration" title="{tip}" aria-label="{tip}" aria-expanded="{open}" aria-pressed="{active}" aria-keyshortcuts="F">{icon}</button>"#
        );

        // Draft strings are assigned via input.value only, never via HTML.
        let mut fields = if active && !open {
            format!(r#"<div class="duration-fields"><span class="duration-value" title="{tip}">{range}</span>{reset}</div>"#)
        } else {
            String::new()
        };
        if open {
            let (first, last) = (!self.last, self.last);
            let (large, small) = (!self.keep_small, self.keep_small);
            let symbol = if small { "≤" } else { "≥" };
            let (wide, narrow) = (glyph!("ui-gap-large"), glyph!("ui-gap-small"));
            let bad_gap = matches!(self.invalid, Some(Invalid::Gap | Invalid::Empty));
            let (prev, next) = (glyph!("ui-prev-edge"), glyph!("ui-next-edge"));
            let (bad_min, bad_max, bad_count, message) = match self.invalid {
                None => (false, false, false, ""),
                Some(Invalid::Empty) => (true, true, true, "请填入时长、段数或间隔。"),
                Some(Invalid::Minimum) => (true, false, false, "最短时长须为非负秒数，最多 9 位小数。"),
                Some(Invalid::Maximum) => (false, true, false, "最长时长须为非负秒数，最多 9 位小数。"),
                Some(Invalid::Order) => (true, true, false, "时长下限不能超过上限。"),
                Some(Invalid::Gap) => (false, false, false, "间隔须为非负秒数，最多 9 位小数。"),
                Some(Invalid::Count) => (false, false, true, "N 须为 1–20001 的整数，不能以 0 开头。"),
            };
            let error = if self.invalid.is_some() { format!(r#"<span role="alert">{message}</span>"#) } else { String::new() };
            fields = format!(
                r#"<div class="duration-fields" role="group" aria-label="先按时长筛选，含边界，再逐轨取首尾，最后按间隔分组">
                <label>≥<input id="duration-min" type="text" inputmode="decimal" maxlength="41" autocomplete="off" placeholder="不限" aria-invalid="{bad_min}" aria-label="最短时长，秒" title="最短时长，含边界 · 秒">s</label>
                <label>≤<input id="duration-max" type="text" inputmode="decimal" maxlength="41" autocomplete="off" placeholder="不限" aria-invalid="{bad_max}" aria-label="最长时长，秒" title="最长时长，含边界 · 秒">s</label>
                <div class="ordinal">
                <button data-cmd="firstintervals" aria-pressed="{first}" title="每轨首 N 段 · Alt+Home" aria-label="每轨首 N 段" aria-keyshortcuts="Alt+Home">{prev}</button>
                <button data-cmd="lastintervals" aria-pressed="{last}" title="每轨末 N 段 · Alt+End" aria-label="每轨末 N 段" aria-keyshortcuts="Alt+End">{next}</button>
                <label>N<input id="duration-count" type="text" inputmode="numeric" maxlength="6" autocomplete="off" placeholder="不限" aria-invalid="{bad_count}" aria-label="每轨段数" title="每轨保留段数 · 1–20001"></label>
                </div>
                <div class="gap-rule">
                <button data-cmd="keeplarge" aria-pressed="{large}" title="保留大于或等于阈值的间隔 · Alt+PageUp" aria-label="保留较长间隔" aria-keyshortcuts="Alt+PageUp">{wide}</button>
                <button data-cmd="keepsmall" aria-pressed="{small}" title="保留小于或等于阈值的间隔 · Alt+PageDown" aria-label="保留较短间隔" aria-keyshortcuts="Alt+PageDown">{narrow}</button>
                <label>{symbol}<input id="duration-gap" type="text" inputmode="decimal" maxlength="41" autocomplete="off" placeholder="间隔" aria-invalid="{bad_gap}" aria-label="保留间隔 {symbol} 阈值，秒" title="以保留的间隔分组 · TAI 秒 · 空白关闭分组">s</label>
                </div>
                <button class="apply" data-cmd="applyduration" title="应用本地筛选 · Enter" aria-label="应用本地筛选">{apply}</button>{reset}{error}</div>"#
            );
        }
        function_result("web::duration::Editor::controls", || {
            json!({
                "input":{"open":open,"active":active,"invalid":self.invalid.is_some(),"last":self.last,"keep_small":self.keep_small,"query":self.applied.fields},"output":{"bytes":toggle.len()+fields.len()}
            })
        });
        (toggle, fields)
    }
}

impl View {
    pub fn duration_action(&mut self, command: &str) -> bool {
        let editor = &mut self.duration;
        let apply = command == "applyduration";
        let clear = command == "clearduration";
        let ok = (|| {
            let m = self.model.as_mut()?;
            let applied = match command {
                "duration" | "firstintervals" | "lastintervals" | "keeplarge" | "keepsmall" => {
                    if !editor.open || command == "duration" {
                        let [lo, hi] = editor.applied.duration.map(DurationFilter::seconds_text).unwrap_or_default();
                        let fields = &editor.applied.fields;
                        let n = fields.get("firstIntervals").or_else(|| fields.get("lastIntervals"));
                        editor.last = fields.contains_key("lastIntervals");
                        editor.keep_small = matches!(editor.applied.gap, Some(GapRule::KeepAtMost(_)));
                        editor.draft = [lo, hi, n.map(Value::to_string).unwrap_or_default(), editor.applied.gap_text()];
                        editor.invalid = None;
                    }
                    if command == "duration" {
                        editor.open = !editor.open;
                    } else {
                        editor.open = true;
                        if matches!(command, "firstintervals" | "lastintervals") {
                            editor.last = command == "lastintervals";
                        } else {
                            editor.keep_small = command == "keepsmall";
                        }
                    }
                    return Some(());
                }
                "applyduration" if editor.open => {
                    let [lo, hi, count, gap] = &editor.draft;
                    let mut params = json!({});
                    let key = if editor.keep_small { "keepGapsAtMostNs" } else { "keepGapsAtLeastNs" };
                    for (key, text, issue) in
                        [("minimumDurationNs", lo, Invalid::Minimum), ("maximumDurationNs", hi, Invalid::Maximum), (key, gap, Invalid::Gap)]
                    {
                        let Ok(bound) = parse_duration_seconds(text) else {
                            editor.invalid = Some(issue);
                            return None;
                        };
                        if let Some(ns) = bound {
                            params[key] = json!(ns.to_string());
                        }
                    }
                    if lo.is_empty() && hi.is_empty() && count.is_empty() && gap.is_empty() {
                        editor.invalid = Some(Invalid::Empty);
                        return None;
                    }
                    if DurationFilter::from_params(&params).is_err() {
                        editor.invalid = Some(Invalid::Order);
                        return None;
                    }
                    if !count.is_empty() {
                        editor.invalid = Some(Invalid::Count);
                        if count.starts_with('0') || !count.bytes().all(|b| b.is_ascii_digit()) {
                            return None;
                        }
                        let key = if editor.last { "lastIntervals" } else { "firstIntervals" };
                        params[key] = json!(count.parse::<u64>().ok()?);
                    }
                    let choice = Choice::checked(&params)?;
                    editor.invalid = None;
                    choice
                }
                "clearduration" => Choice::default(),
                _ => return None,
            };
            m.project_duration(applied.duration, applied.limit, applied.gap).then_some(())?;
            *editor = Editor { applied, ..Default::default() };
            self.page = m.cursor_row()?.0;
            Some(())
        })()
        .is_some();
        if ok {
            self.playing = false;
        }
        function_result("web::View::duration_action", || {
            json!({
                "input":{"apply":apply,"clear":clear,"toggle":command=="duration","first":command=="firstintervals","last":command=="lastintervals","gap_min":command=="keeplarge","gap_max":command=="keepsmall","time_scale":"TAI","unit":"s"},
                "output":{"open":editor.open,"query":editor.applied.fields,"page":self.page,"invalid":editor.invalid.is_some()},"error":!ok
            })
        });
        ok
    }
}
