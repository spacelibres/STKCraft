//! Schedules are a separate projection. Access, filters, playback events
//! and the immutable download always continue to use the original solve.
use super::*;
use std::fmt::Write;
use stkcraft_compute_api::timeline::{
    durations::selected_schedule,
    transitions::{Schedule as Projection, ScheduleRow, ScheduleStatus},
};
use stkcraft_time::TimeSpan;

pub(crate) struct Schedule {
    pub data: Projection,
    pub track: usize,
    pub cursor: usize,
    pub draft: String,
    pub invalid: bool,
}

impl Schedule {
    /// Bind the complete checked set before applying a display order or solo.
    pub(super) fn bind(m: &Timeline, data: Projection) -> Option<Self> {
        let result = data.track_index(m.tracks.iter().map(|t| (t.context_sha256.as_str(), t.windows.len()))).map(|track| Self {
            track,
            cursor: 0,
            draft: data.offset.to_string(),
            invalid: false,
            data,
        });
        function_result("web::Schedule::bind", || {
            json!({
                "input":{"tracks":m.tracks.len(),"time_scale":"TAI"},"output":result.as_ref().map(|s|json!({
                    "source_set_sha256":s.data.source_set,"digest":s.data.digest,"track":s.track,"source":s.data.source,
                    "offset_ns":s.data.offset.to_string(),"retained":s.data.count,"total_ns":s.data.total_ns.to_string()
                })),"error":result.is_none()
            })
        });
        result
    }
}

impl View {
    pub fn schedule_input(&mut self, draft: &str) -> bool {
        let ok = if let Some(s) = self.schedule.as_mut().filter(|_| !self.busy && self.pending.is_none()) {
            // Keep one excess character to reject, never truncate to a valid integer.
            s.draft = draft.chars().take(41).collect();
            s.invalid = false;
            true
        } else {
            false
        };
        function_result("web::View::schedule_input", || json!({"input":{"bytes":draft.len()},"output":{"accepted":ok},"error":!ok}));
        ok
    }

    pub fn schedule_action(&mut self, cmd: &str, clip: Option<usize>) -> bool {
        let operation = match cmd {
            "schedule" | "offsetsource" | "applyoffset" | "offsetprev" | "offsetnext" | "offsetstart" | "offsetstop" | "offsetseek"
            | "offsetclip" => cmd,
            _ => "unknown",
        };
        let result = (|| {
            let req = self.accepted.as_ref()?;
            if self.busy || self.pending.is_some() || req.params.get("includeTransitions")? != true {
                return None;
            }
            let m = self.model.as_mut()?;
            let (source, offset, cursor) = if cmd == "schedule" {
                if self.schedule.take().is_some() {
                    return Some(());
                }
                (1, 0, 0)
            } else {
                let s = self.schedule.as_mut()?;
                match cmd {
                    "offsetsource" if m.tracks.len() > 1 => (s.data.source % m.tracks.len() + 1, s.data.offset, 0),
                    "applyoffset" => {
                        s.invalid = true;
                        let parsed = s.draft.parse::<i128>().ok()?;
                        if parsed.to_string() != s.draft && !(parsed > 0 && s.draft == format!("+{parsed}")) {
                            return None;
                        }
                        (s.data.source, parsed, s.cursor)
                    }
                    "offsetprev" | "offsetnext" => {
                        let i = if cmd == "offsetprev" { s.cursor.checked_sub(1)? } else { s.cursor.checked_add(1)? };
                        s.data.rows.get(i)?;
                        s.cursor = i;
                        return Some(());
                    }
                    _ => {
                        let i = if cmd == "offsetclip" && m.solo.is_none() {
                            clip?
                        } else if cmd == "offsetclip" {
                            return None;
                        } else {
                            s.cursor
                        };
                        let row = s.data.rows.get(i)?;
                        let minutes = |n| TimeSpan::from_nanoseconds(n).seconds_f64() / 60.;
                        let t = match cmd {
                            "offsetstart" => row.original[0].minutes,
                            "offsetstop" => row.original[1].minutes,
                            "offsetseek" => minutes(row.retained?.start_ns),
                            "offsetclip" => minutes(row.retained?.start_ns).midpoint(minutes(row.retained?.stop_ns)),
                            _ => return None,
                        };
                        m.seek(t, m.zoom);
                        s.cursor = i;
                        self.page = m.cursor_row()?.0;
                        self.playing = false;
                        return Some(());
                    }
                }
            };
            let hash = self.data.pointer("/intervalReport/sourceSetSha256")?.as_str()?;
            let query = TimeOffset::new(source, offset, hash)?;
            let index = if source_queries(&req.params).ok()?.1.is_some() {
                // Keep the downloaded receipt bound to its exact original
                // request even after switching local source or displacement.
                let verified = checked_schedule(&self.bytes, &self.digest, &req.params)?;
                if verified.source_set != hash {
                    return None;
                }
                m.transitions.schedule(&query, hash)?
            } else {
                selected_schedule(&self.bytes, &self.digest, &query)?
            };
            let mut next = Schedule::bind(m, index)?;
            next.cursor = cursor;
            self.schedule = Some(next);
            self.playing = false;
            Some(())
        })();
        function_result("web::View::schedule_action", || {
            json!({
                "input":{"operation":operation,"clip":clip,"time_scale":"TAI","bytes":self.bytes.len()},
                "output":{"digest":self.schedule.as_ref().map(|s|&s.data.digest),"cursor":self.schedule.as_ref().map(|s|s.cursor),"minutes":self.model.as_ref().map(|m|m.cursor)},"error":result.is_none()
            })
        });
        result.is_some()
    }
}

trait Row {
    fn reason(&self) -> &'static str;
    fn description(&self) -> String;
}

impl Row for ScheduleRow {
    fn reason(&self) -> &'static str {
        let label = match self.status {
            ScheduleStatus::Inside => "域内",
            ScheduleStatus::ClippedStart => "起点已裁剪",
            ScheduleStatus::ClippedStop => "终点已裁剪",
            ScheduleStatus::BeforeDomain => "分析域之前",
            ScheduleStatus::AfterDomain => "分析域之后",
        };
        function_result(
            "web::schedule::Row::reason",
            || json!({"input":{"number":self.number,"status":format!("{:?}",self.status)},"output":{"label":label}}),
        );
        label
    }

    fn description(&self) -> String {
        let n = self.number;
        let reason = self.reason();
        let mut label = format!(
            "#{n} · {} · TAI ns · 原始 [{}, {}) · 平移 [{}, {})",
            reason, self.original[0].offset_ns, self.original[1].offset_ns, self.shifted[0], self.shifted[1]
        );
        if let Some(span) = self.retained {
            let (a, b) = (span.start_ns, span.stop_ns);
            let _ = write!(label, " · 保留 [{a}, {b})");
        }
        function_result(
            "web::schedule::Row::description",
            || json!({"input":{"number":n,"reason":reason,"time_scale":"TAI","unit":"ns"},"output":{"bytes":label.len()}}),
        );
        label
    }
}

impl View {
    pub(super) fn schedule_controls(&self, m: &Timeline) -> (String, String) {
        let ready = !m.tracks.is_empty() && self.data.pointer("/intervalReport/transitions").is_some();
        let locked = self.busy || self.pending.is_some();
        let disabled = |inactive: bool| if inactive || locked { "disabled" } else { "" };
        let icon = glyph!("ui-schedule");
        let toggle = if ready {
            format!(
                r#"<button data-cmd="schedule" aria-pressed="{}" title="固定时间偏移 · T" aria-label="固定时间偏移" aria-keyshortcuts="T" {}>{icon}</button>"#,
                self.schedule.is_some(),
                disabled(false)
            )
        } else {
            String::new()
        };
        let mut bar = String::new();
        if let Some(s) = &self.schedule
            && let Some(t) = m.tracks.get(s.track)
        {
            let n = s.data.rows.len();
            let row = s.data.rows.get(s.cursor);
            let number = row.map_or(0, |w| w.number);
            let reason = row.map_or("来源无窗口", |w| w.reason());
            let detail = row.map_or_else(|| reason.into(), |w| w.description());
            let source = s.data.source;
            let id = s.track.saturating_add(1);
            let name = format!("{} → {}", escape(&t.from), escape(&t.to));
            let operand = format!("来源 #{source} · 轨道 {id} · {name} · SHA-256 {} · 来源集合 {}", t.context_sha256, s.data.source_set);
            let tip = format!(
                "仅排程，未检验可见性 · Δt {:+} ns · {}/{n} · Σ {} ns · SHA-256 {}",
                s.data.offset, s.data.count, s.data.total_ns, s.data.digest
            );
            let _ = write!(
                bar,
                r#"<div class="offsetbar" role="group" aria-label="固定时间偏移">
                <button class="offsetsource" data-cmd="offsetsource" title="切换来源 · Alt+T · {operand}" aria-label="切换来源 · {operand}" aria-keyshortcuts="Alt+T" {}>{}<b>L{id} · #{source}</b><span>{name}</span></button>
                <div class="offsetfield"><label title="有符号 TAI 纳秒">Δt <input id="offset-ns" type="text" autocomplete="off" spellcheck="false" maxlength="41" aria-label="偏移量，TAI 纳秒" aria-invalid="{}" {}> ns</label>
                <button data-cmd="applyoffset" title="应用偏移 · Enter" aria-label="应用偏移" {}>{}</button></div><div class="offsetnav">"#,
                disabled(m.tracks.len() < 2),
                glyph!("ui-swap"),
                s.invalid,
                disabled(false),
                disabled(false),
                glyph!("ui-apply")
            );
            for (cmd, text, key, image, inactive) in [
                ("offsetprev", "上一排程行", "Alt+J", glyph!("ui-previous"), s.cursor == 0),
                ("offsetnext", "下一排程行", "Alt+K", glyph!("ui-next"), number >= n),
                ("offsetstart", "原始起点", "Alt+I", glyph!("ui-mark-in"), row.is_none()),
                ("offsetstop", "原始终点", "Alt+O", glyph!("ui-mark-out"), row.is_none()),
                ("offsetseek", "排程起点", "Shift+T", icon, row.is_none_or(|r| r.retained.is_none())),
            ] {
                let _ = write!(
                    bar,
                    r#"<button data-cmd="{cmd}" title="{text} · {key} · {detail}" aria-keyshortcuts="{key}" aria-label="{text}" {}>{image}</button>"#,
                    disabled(inactive)
                );
                if cmd == "offsetprev" {
                    let _ = write!(bar, r#"<code title="{detail}">{number}/{n}</code>"#);
                }
            }
            let _ = write!(
                bar,
                r#"</div><span class="offsetstatus" role="status" title="{detail}">{reason}</span><small title="{tip}">仅排程 · {}/{n}</small>"#,
                s.data.count
            );
            if s.invalid {
                let _ = write!(bar, r#"<span role="alert">偏移无效，仍用 {:+} ns</span>"#, s.data.offset);
            }
            bar.push_str("</div>");
        }
        function_result(
            "web::View::schedule_controls",
            || json!({"input":{"ready":ready,"locked":locked,"digest":self.schedule.as_ref().map(|s|&s.data.digest)},"output":{"button_bytes":toggle.len(),"bar_bytes":bar.len()}}),
        );
        (toggle, bar)
    }
}

impl Schedule {
    pub(super) fn lane(&self, out: &mut String, m: &Timeline, width: f64, locked: bool) {
        let label = format!("排程 · L{} · Δt {:+} ns", self.track.saturating_add(1), self.data.offset);
        let _ = write!(
            out,
            r#"<div class="row schedule" data-series="schedule"><div class="head" title="{label} · 未检验可见性">{}<b>排程</b><code>{:+} ns</code></div><div class="lane" data-cmd="seek">"#,
            glyph!("ui-schedule"),
            self.data.offset
        );
        let mut shown = 0;
        let minutes = |v| TimeSpan::from_nanoseconds(v).seconds_f64() / 60.;
        for (i, row) in self.data.rows.iter().enumerate() {
            let Some(span) = row.retained else { continue };
            let (start, end) = (span.start_ns, span.stop_ns);
            let (a, b) = (minutes(start), minutes(end));
            if b <= m.left {
                continue;
            }
            if a >= m.left + width {
                break;
            }
            let x = ((a - m.left) / width).max(0.) * 100.;
            let size = ((b - m.left) / width).min(1.) * 100. - x;
            let tip = row.description();
            let edge = if start != row.shifted[0] && a >= m.left {
                "cutstart"
            } else if end != row.shifted[1] && b <= m.left + width {
                "cutend"
            } else {
                ""
            };
            let _ = write!(
                out,
                r#"<button class="clip offset {edge}" data-cmd="offsetclip" data-index="{i}" aria-pressed="{}" style="left:{x:.8}%;width:{size:.8}%" aria-label="{tip}" title="{tip}" {}></button>"#,
                i == self.cursor,
                if locked { "disabled" } else { "" }
            );
            shown += 1;
        }
        out.push_str("</div></div>");
        function_result(
            "web::Schedule::lane",
            || json!({"input":{"digest":self.data.digest,"left_tai_min":m.left,"width_min":width,"locked":locked},"output":{"clips":shown,"selected":self.cursor}}),
        );
    }
}
