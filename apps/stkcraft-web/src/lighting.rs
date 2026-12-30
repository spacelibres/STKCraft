//! Project the verified report on the same playhead as access and chain tracks.
use super::{PROTOCOL_VERSION, Request, Snapshot, Value, View, escape, function_result, json};
use std::fmt::Write;
use stkcraft_report::lighting::{Lighting, Playback};
use stkcraft_time::Epoch;

pub(crate) struct Display {
    pub play: Playback,
    snapshot: Snapshot,
    // Used only until a saved timeline takes over the clock.
    pub solo: Option<Clock>,
}

use crate::timeline::Clock;

impl Display {
    pub(crate) fn phase_label(&self, minutes: f64) -> Option<&'static str> {
        let active = self.play.active(minutes).and_then(|index| self.play.clips.get(index));
        let label = active.map(|clip| match (clip.state, self.play.analytic) {
            (Lighting::Sunlight, false) => " · 日照",
            (Lighting::Penumbra, false) => " · 半影",
            (Lighting::Umbra, false) => " · 本影",
            (Lighting::Sunlight, true) => " · ≈日照",
            (Lighting::Penumbra, true) => " · ≈半影",
            (Lighting::Umbra, true) => " · ≈本影",
        });
        function_result(
            "web::Display::phase_label",
            || json!({"input":{"tai_min":minutes,"id":self.play.object_id,"analytic":self.play.analytic},"output":{"phase":label}}),
        );
        label
    }
}

impl View {
    pub(crate) fn close_lighting(&mut self) {
        let solo = self.light_display().and_then(|d| d.solo);
        if let Some(clock) = solo {
            self.space.paused_minutes = Some(clock.cursor);
        }
        self.light = None;
        self.playing = false;
        function_result(
            "web::View::close_lighting",
            || json!({"input":{"solo":solo.is_some()},"output":{"paused_tai_min":self.space.paused_minutes}}),
        );
    }

    pub(crate) fn lighting_request(&self, analytic: bool) -> Option<Value> {
        let result = (|| {
            if !self.lighting_supported || self.scene["centralBody"] != "earth" || !self.snapshot.as_ref()?.has_scenario {
                return None;
            }
            let id = self.space.selected.filter(|x| self.space.satellites.contains(x))?;
            Some(Playback::request(self.names.get(&id)?, analytic, "csv"))
        })();
        function_result(
            "web::View::lighting_request",
            || json!({"input":{"selected":self.space.selected,"analytic":analytic},"output":{"ready":result.is_some()},"error":result.is_none()}),
        );
        result
    }

    pub(crate) fn accept_lighting(&mut self, req: &Request, data: &Value) -> bool {
        let ok = (|| {
            let id = self.space.selected?;
            if req.protocol_version != PROTOCOL_VERSION
                || req.method != "report.preview"
                || self.snapshot.as_ref() != Some(&req.expected)
                || self.lighting_request(req.params["sunSource"] == "analyticPreview")? != req.params
                || self.pending.as_ref().is_some_and(|p| {
                    let r = p.request();
                    r.request_id != req.request_id
                        || r.method != req.method
                        || r.params != req.params
                        || r.expected != req.expected
                        || r.protocol_version != req.protocol_version
                })
                || data.pointer("/stateContext/loadedKernelSetSha256")?.as_str()? != req.expected.kernel_set_sha256
                || data.pointer("/stateContext/eopSha256")? != &json!(req.expected.eop_sha256)
            {
                return None;
            }
            let time = |key: &str| serde_json::from_value::<Epoch>(self.scene.get(key)?.clone()).ok();
            let times = [time("epochTai")?, time("startTai")?, time("stopTai")?];
            let play = Playback::checked(data, &req.params, u32::try_from(id).ok()?, times)?;
            let start = self.scene["startMinutes"].as_f64()?;
            let stop = self.scene["stopMinutes"].as_f64()?;
            if !start.is_finite() || !stop.is_finite() || start >= stop {
                return None;
            }
            let solo = if self.model.is_none() {
                Some(self.light.as_ref().and_then(|d| d.solo).unwrap_or(Clock { start, stop, cursor: self.moment()?.minutes, left: start, zoom: 0 }))
            } else {
                None
            };
            self.light = Some(Display { play, snapshot: req.expected.clone(), solo });
            self.space.windows.timeline = true;
            self.space.windows.front = Some(stkcraft_render::workspace::Panel::Timeline);
            self.status.clear();
            self.playing = false;
            Some(())
        })()
        .is_some();
        function_result(
            "web::View::accept_lighting",
            || json!({"input":{"revision":req.expected.scenario_revision,"request_id":req.request_id,"selected":self.space.selected},"output":{"accepted":ok},"error":!ok}),
        );
        ok
    }

    pub(crate) fn light_display(&self) -> Option<&Display> {
        let shown = self.light.as_ref().filter(|d| Some(&d.snapshot) == self.snapshot.as_ref());
        function_result(
            "web::View::light_display",
            || json!({"input":{"revision":self.snapshot.as_ref().map(|s|s.scenario_revision)},"output":{"context":shown.map(|d|&d.play.digest)},"error":self.light.is_some()&&shown.is_none()}),
        );
        shown
    }

    pub(crate) fn light_seek(&mut self, index: usize) -> bool {
        let ok = (|| {
            let display = self.light_display()?;
            let at = display.play.clips.get(index)?.center();
            let id = u64::from(display.play.object_id);
            if let Some(m) = self.model.as_mut() {
                m.seek(at, m.zoom);
                self.page = m.cursor_row()?.0;
            } else {
                let m = self.light.as_mut()?.solo.as_mut()?;
                m.seek(at, m.zoom);
            }
            self.space.selected = Some(id);
            self.space.aim = Some(id);
            self.playing = false;
            Some(())
        })()
        .is_some();
        function_result(
            "web::View::light_seek",
            || json!({"input":{"clip":index},"output":{"selected":self.space.selected,"tai_min":self.moment().map(|m|m.minutes)},"error":!ok}),
        );
        ok
    }

    pub(super) fn light_tools(&self) -> String {
        let mut s = String::new();
        if self.lighting_supported && self.scene["centralBody"] == "earth" {
            let disabled = if self.space.selected.is_some_and(|id| self.space.satellites.contains(&id)) && !self.busy && self.pending.is_none() {
                ""
            } else {
                "disabled"
            };
            for (cmd, title, glyph) in
                [("lighting", "卫星光照 · DE440s + LSK", glyph!("sun")), ("lighting-preview", "低精度光照预览 · 解析太阳", glyph!("triangle-alert"))]
            {
                let _ = write!(s, r#"<button data-cmd="{cmd}" aria-label="{title}" title="{title}" {disabled}>{glyph}</button>"#);
            }
        }
        function_result(
            "web::View::light_tools",
            || json!({"input":{"selected":self.space.selected,"supported":self.lighting_supported},"output":{"shown":!s.is_empty()}}),
        );
        s
    }

    pub(super) fn light_rows(&self, out: &mut String, left: f64, span: f64, cursor: f64) {
        let before = out.len();
        if let Some(d) = self.light_display() {
            let name = escape(&d.play.target);
            let source = if d.play.analytic { "≈ Meeus" } else { "DE440s" };
            let context = &d.play.digest;
            let active = d.play.active(cursor);
            for (state, key, color) in [(Lighting::Sunlight, "日照", 1), (Lighting::Penumbra, "半影", 0), (Lighting::Umbra, "本影", 2)] {
                let _ = write!(
                    out,
                    r#"<div class="row lighting color{color}"><div class="head" title="{name} · {source} · 精度未验证 · {context}"><b>{key}</b><span>{name}</span>"#
                );
                if state == Lighting::Sunlight {
                    let _ = write!(
                        out,
                        r#"<small>{source}</small><button data-cmd="light-close" title="关闭光照轨" aria-label="关闭光照轨">{}</button>"#,
                        glyph!("ui-close")
                    );
                }
                out.push_str(r#"</div><div class="lane" data-cmd="seek">"#);
                for (i, c) in d.play.clips.iter().enumerate().filter(|(_, c)| c.state == state) {
                    let x = |ns: i128| ((ns as f64 / 60e9 - left) / span).clamp(0., 1.) * 100.;
                    let a = x(c.start_ns);
                    let width = x(c.stop_ns) - a;
                    if width <= 0. {
                        continue;
                    }
                    let title = format!("{name} · {key} · {source} · {}", escape(&c.info));
                    let current = active == Some(i);
                    let _ = write!(
                        out,
                        r#"<button class="clip light-clip" data-cmd="light-clip" data-index="{i}" aria-current="{current}" title="{title}" aria-label="{title}" style="left:{a:.8}%;width:{width:.8}%"></button>"#
                    );
                }
                out.push_str("</div></div>");
            }
        }
        function_result(
            "web::View::light_rows",
            || json!({"input":{"left_tai_min":left,"span_tai_min":span,"cursor_tai_min":cursor},"output":{"bytes":out.len()-before}}),
        );
    }

    pub(super) fn solo_board(&self, m: Clock) -> String {
        let (icon, label) = if self.playing { (glyph!("pause"), "暂停预览") } else { (glyph!("play"), "播放预览") };
        let mut html = format!(
            r#"<section class="wrap board light-only"><div class="bar"><div class="player"><button data-cmd="home" title="回到起点" aria-label="回到起点">{}</button><button id="play" data-cmd="play" class="play" title="{label}" aria-label="{label}">{icon}</button><strong id="time">{:.4}</strong><small>TAI min</small></div><div class="tools">"#,
            glyph!("ui-reset"),
            m.cursor
        );
        for (cmd, label, svg) in [("out", "缩小", glyph!("zoom-out")), ("in", "放大", glyph!("zoom-in")), ("fit", "全览", glyph!("ui-fit"))] {
            let _ = write!(html, r#"<button data-cmd="{cmd}" title="{label}" aria-label="{label}">{svg}</button>"#);
        }
        html.push_str(r#"</div></div><div class="ruler"><div class="head">光照<span>距历元 / min</span></div><div class="scale" data-cmd="seek">"#);
        let width = m.span();
        for k in 0..=8 {
            let t = m.left + width * f64::from(k) / 8.;
            let number = if width > 8. && (t - t.round()).abs() < 1e-7 { format!("{t:.0}") } else { format!("{t:.3}") };
            let _ = write!(html, r#"<span style="left:{}%">{number}</span>"#, f64::from(k) * 12.5);
        }
        html.push_str(r#"</div></div><div class="tracks-scroll"><div class="lanes">"#);
        self.light_rows(&mut html, m.left, width, m.cursor);
        let _ = write!(
            html,
            r#"<div class="guide"><i id="line" style="left:{:.7}%"></i></div></div></div><div class="scrub"><span>浏览时段</span><input id="position" type="range" min="0" max="1000000" value="{:.0}" aria-label="移动时间游标"></div></section>"#,
            (m.cursor - m.left) / width * 100.,
            (m.cursor - m.start) / (m.stop - m.start) * 1e6
        );
        function_result("web::View::solo_board", || json!({"input":{"zoom":m.zoom,"cursor_tai_min":m.cursor},"output":{"bytes":html.len()}}));
        html
    }
}
