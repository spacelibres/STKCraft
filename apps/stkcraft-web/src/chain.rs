//! Chain sessions share the desktop projection. Only the view layout and
//! clip positions are browser-specific. The server remains the event solver.
use super::{Timeline, Value, View, function_result, json};
use std::fmt::Write;
use stkcraft_report::chain::{ChainMode, ChainPlayback, DurationOrder, StrandGrid, checked_chain_playback};
use stkcraft_report::intervals::Span;
use stkcraft_scenario::chain::Chain;
use stkcraft_time::TimeSpan;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Options {
    shortest: bool,
    grid: Option<StrandGrid>,
}

pub(crate) struct Display {
    pub(super) playback: ChainPlayback,
    mode: Option<ChainMode>,
    options: Options,
}

impl Options {
    pub(super) fn request(self, name: &str) -> Option<Value> {
        let result = (|| {
            let mut p = json!({"name":name,"durationOrder":if self.shortest{"shortest"}else{"longest"},"includeTransitions":true});
            if let Some(g) = self.grid {
                if g.step_ns % 1_000_000_000 != 0 || !(1..=86_400).contains(&(g.step_ns / 1_000_000_000)) {
                    return None;
                }
                p["sampleStepNs"] = json!(g.step_ns.to_string());
                p["includeStrandEdges"] = json!(g.include_edges);
            }
            Some(p)
        })();
        function_result(
            "web::chain::Options::request",
            || json!({"input":{"shortest":self.shortest,"step_ns":self.grid.map(|g|g.step_ns.to_string()),"edges":self.grid.map(|g|g.include_edges)},"output":{"fields":result.as_ref().and_then(Value::as_object).map(|m|m.len())},"error":result.is_none()}),
        );
        result
    }

    pub(super) fn checked(self, c: &Chain, params: &Value, data: &Value, old: Option<&Display>) -> Option<Display> {
        let result = (|| {
            if &self.request(&c.name)? != params || data.pointer("/chain/frame").is_some() {
                return None;
            }
            let order = if self.shortest { DurationOrder::Shortest } else { DurationOrder::Longest };
            let playback = checked_chain_playback(c, data, order, self.grid).ok()?;
            let mode = match old {
                Some(d) if d.mode.is_none() || d.mode == Some(ChainMode::All) || d.options.grid.is_some() == self.grid.is_some() => d.mode,
                _ if self.grid.is_some() => Some(ChainMode::Sampled),
                _ => Some(ChainMode::Continuous),
            };
            Some(Display { playback, mode, options: self })
        })();
        function_result(
            "web::chain::Options::checked",
            || json!({"input":{"object_id":c.object_id,"sampled":self.grid.is_some(),"shortest":self.shortest},"output":{"steps":result.as_ref().map(|d|d.playback.route().steps.len())},"error":result.is_none()}),
        );
        result
    }
}

impl View {
    pub(crate) fn compute_method(&self) -> &'static str {
        let method = if self.chains.contains_key(&self.pick) { "chain.access" } else { "timeline.compute" };
        function_result("web::View::compute_method", || json!({"input":{"view":self.pick},"output":{"method":method}}));
        method
    }

    pub(crate) fn chain_action(&mut self, cmd: &str, lane: Option<&str>, index: Option<usize>) -> bool {
        let result = (|| {
            if !self.chains.contains_key(&self.pick) {
                return None;
            }
            if matches!(cmd, "chain-mode" | "chain-clip") {
                let d = self.route.as_mut()?;
                let mode = match lane? {
                    "all" => ChainMode::All,
                    "route" => ChainMode::Continuous,
                    "grid" if d.options.grid.is_some() => ChainMode::Sampled,
                    _ => return None,
                };
                if cmd == "chain-mode" {
                    d.mode = (d.mode != Some(mode)).then_some(mode);
                } else {
                    let span = d.spans(mode)?.get(index?)?;
                    let m = self.model.as_mut()?;
                    m.seek(span.start_ns as f64 / 60e9, m.zoom);
                    self.page = m.cursor_row()?.0;
                    self.playing = false;
                    d.mode = Some(mode);
                }
                return Some(());
            }
            if self.busy || self.pending.is_some() {
                return None;
            }
            let options = &mut self.route_options;
            match cmd {
                "chain-long" => options.shortest = false,
                "chain-short" => options.shortest = true,
                "chain-grid" => options.grid = options.grid.is_none().then_some(StrandGrid { step_ns: 300_000_000_000, include_edges: false }),
                "chain-edges" => {
                    let g = options.grid.as_mut()?;
                    g.include_edges = !g.include_edges;
                }
                "chain-step" => {
                    let seconds = u64::try_from(index?).ok().filter(|n| (1..=86_400).contains(n))?;
                    options.grid.as_mut()?.step_ns = seconds * 1_000_000_000;
                }
                _ => return None,
            }
            Some(())
        })();
        function_result(
            "web::View::chain_action",
            || json!({"input":{"view":self.pick,"mode":cmd=="chain-mode","clip":cmd=="chain-clip","step":cmd=="chain-step","index":index},"output":{"shortest":self.route_options.shortest,"step_ns":self.route_options.grid.map(|g|g.step_ns.to_string()),"accepted":result.is_some()},"error":result.is_none()}),
        );
        result.is_some()
    }

    pub(super) fn chain_controls(&self) -> String {
        let mut html = String::new();
        if self.chains.contains_key(&self.pick) {
            let lock = if self.busy || self.pending.is_some() { "disabled" } else { "" };
            let opt = self.route_options;
            let button = |cmd: &str, icon: &str, title: &str, active: bool| {
                format!(r#"<button data-cmd="{cmd}" title="{title}" aria-label="{title}" aria-pressed="{active}" {lock}>{icon}</button>"#)
            };
            html.push_str(r#"<div class="chain-bar">"#);
            html.push_str(&button("chain-long", glyph!("ui-gap-large"), "剩余时间最长的路径", !opt.shortest));
            html.push_str(&button("chain-short", glyph!("ui-gap-small"), "剩余时间最短的路径", opt.shortest));
            html.push_str(&button("chain-grid", glyph!("clock"), "等步长采样", opt.grid.is_some()));
            if let Some(g) = opt.grid {
                let seconds = g.step_ns / 1_000_000_000;
                let _ = write!(
                    html,
                    r#"<label><input id="chain-step" type="number" value="{seconds}" min="1" max="86400" step="1" aria-label="采样步长（秒）" title="采样步长（1 至 86400 秒）" {lock}> s</label>"#
                );
                html.push_str(&button("chain-edges", glyph!("ui-next-edge"), "补入全部路径窗口边界", g.include_edges));
            }
            if let Some(r) = &self.route {
                if r.options != opt {
                    html.push_str("<small>待重新计算 · 仍显示上次结果</small>");
                } else if let Some(s) = r.playback.route().sampling.as_ref() {
                    let _ = write!(
                        html,
                        "<small>n={} · 漏显 {:.3} s · 过期 {:.3} s</small>",
                        s.samples.len(),
                        s.missed_ns as f64 / 1e9,
                        s.expired_ns as f64 / 1e9
                    );
                }
            }
            html.push_str("</div>");
        }
        function_result("web::View::chain_controls", || json!({"input":{"view":self.pick,"busy":self.busy},"output":{"bytes":html.len()}}));
        html
    }

    // Do not fall back to a focused source when there is a gap or expired sample.
    pub(crate) fn chain_links(&self) -> Vec<(u64, u64, usize)> {
        let result = (|| {
            let c = self.chains.get(&self.pick)?;
            let accepted = self.accepted.as_ref()?;
            if self.snapshot.as_ref() != Some(&accepted.expected)
                || accepted.method != "chain.access"
                || self.data.pointer("/chain/objectId")? != c.object_id
            {
                return None;
            }
            let d = self.route.as_ref()?;
            let m = self.model.as_ref()?;
            let Some(mode) = d.mode else { return Some(Vec::new()) };
            let ns = TimeSpan::from_seconds_f64(m.cursor * 60.).ok()?.as_nanoseconds();
            let f = d.playback.frame_at_ns(ns, mode)?;
            let color = if mode == ChainMode::All { 0 } else { f.strands.first().copied().unwrap_or(0) };
            let mut lines = Vec::new();
            for (from, to) in f.links {
                let i = c.definition.connections.iter().position(|c| c.from_id == from && c.to_id == to)?;
                let (a, b) = (u64::from(from), u64::from(to));
                if m.shown(i) && !self.space.hidden.contains(&a) && !self.space.hidden.contains(&b) {
                    lines.push((a, b, color));
                }
            }
            Some(lines)
        })();
        function_result(
            "web::View::chain_links",
            || json!({"input":{"view":self.pick,"tai_min":self.model.as_ref().map(|m|m.cursor),"revision":self.snapshot.as_ref().map(|s|s.scenario_revision)},"output":{"links":result.as_ref().map(Vec::len)},"error":result.is_none()}),
        );
        result.unwrap_or_default()
    }
}

impl Display {
    fn spans(&self, mode: ChainMode) -> Option<&[Span]> {
        let r = self.playback.route();
        let spans = match mode {
            ChainMode::All => Some(r.coverage.any.spans.as_slice()),
            ChainMode::Continuous => Some(r.service.spans.as_slice()),
            ChainMode::Sampled => r.sampling.as_ref().map(|s| s.spans.as_slice()),
        };
        function_result(
            "web::chain::Display::spans",
            || json!({"input":{"mode":format!("{mode:?}")},"output":{"count":spans.map(<[_]>::len)},"error":spans.is_none()}),
        );
        spans
    }

    pub(super) fn lanes(&self, out: &mut String, m: &Timeline) {
        let r = self.playback.route();
        let width = m.span();
        let start = out.len();
        let route = if self.options.shortest { "剩余时间最短" } else { "剩余时间最长" };
        for (mode, id, icon, label) in [
            (ChainMode::All, "all", glyph!("ui-link"), "完整链路".into()),
            (ChainMode::Continuous, "route", glyph!("ui-timeline"), route.to_string()),
            (ChainMode::Sampled, "grid", glyph!("clock"), format!("采样路径 · {} s", self.options.grid.map_or(0, |g| g.step_ns / 1_000_000_000))),
        ] {
            let Some(spans) = self.spans(mode) else { continue };
            let active = self.mode == Some(mode);
            let selected = if active { "chosen" } else { "" };
            let _ = write!(
                out,
                r#"<div class="row chain {selected}"><button class="head" data-cmd="chain-mode" data-mode="{id}" aria-pressed="{active}" title="{label} · 切换三维连线">{icon}<span>{label}</span><small>{}</small></button><div class="lane" data-cmd="seek">"#,
                spans.len()
            );
            for (i, w) in spans.iter().enumerate() {
                let x = (w.start_ns as f64 / 60e9 - m.left) / width;
                let end = (w.end_ns as f64 / 60e9 - m.left) / width;
                if x >= 1. {
                    break;
                }
                if end <= 0. {
                    continue;
                }
                let a = x.max(0.);
                let b = end.min(1.);
                let sample = r.sampling.as_ref().filter(|_| mode == ChainMode::Sampled);
                let step = match mode {
                    ChainMode::Continuous => r.steps.get(i),
                    ChainMode::Sampled => sample.and_then(|s| s.steps.get(i)),
                    ChainMode::All => None,
                };
                let color = step.map_or(0, |s| s.strand);
                let path = step.map_or_else(String::new, |s| format!("P{}", s.strand + 1));
                let until = sample.and_then(|s| s.valid_until_ns.get(i)).copied().unwrap_or(w.end_ns);
                let boundary = ((until as f64 / 60e9 - m.left) / width).max(a).min(b);
                let visible = if b > a { 100. * (boundary - a) / (b - a) } else { 0. };
                let expired = if until < w.end_ns { format!(r#"<i class="expired" style="left:{visible:.6}%"></i>"#) } else { String::new() };
                let tip = format!("{label} {path} · [{}, {}) TAI ns · 有效至 {until} ns", w.start_ns, w.end_ns);
                let _ = write!(
                    out,
                    r#"<button class="clip color{color}" data-cmd="chain-clip" data-mode="{id}" data-index="{i}" style="left:{:.7}%;width:{:.7}%" title="{tip}" aria-label="{tip}">{path}{expired}</button>"#,
                    100. * a,
                    100. * (b - a)
                );
            }
            out.push_str("</div></div>");
        }
        function_result(
            "web::chain::Display::lanes",
            || json!({"input":{"left_tai_min":m.left,"width_min":width,"sampled":r.sampling.is_some()},"output":{"bytes":out.len()-start}}),
        );
    }
}
