//! A presentation cache for the shared, complete source difference. Never
//! reconstruct a solve from painted clips, floating labels or the eye state.
use super::*;
use stkcraft_engine::intervals::{Series, SourcePair, Span};
use stkcraft_trace::function_result;

pub(super) struct Binding {
    pub number: usize,
    swatch: usize,
    pub context: String,
}

pub(super) struct Pair {
    pub a: Binding,
    pub b: Binding,
    pub source_set: String,
    pub digest: String,
    pub minus: Series,
    pub reverse: Series,
    pub xor: Series,
}

impl Pair {
    pub fn select(scene: &Scenario, layers: &layers::Layers, report: &Comparison, action: &str) -> Option<Self> {
        let count = report.table.count;
        let previous = layers.pair.as_deref();
        let result = (|| {
            if count != layers.rows.len() || !(2..=layers::MAX_TRACKS).contains(&count) {
                return None;
            }
            let (left, right) = if action == "difference" {
                (1, 2)
            } else {
                let old = previous.filter(|p| p.source_set == report.source_set_sha256)?;
                let (a, b) = (old.a.number, old.b.number);
                // Canonical positions are one-based. Skip the other operand.
                let next = |x: usize, y: usize| (1..count).map(|n| (x - 1 + n) % count + 1).find(|v| *v != y);
                match action {
                    "swap_sources" => (b, a),
                    "next_a" => (next(a, b)?, b),
                    "next_b" => (a, next(b, a)?),
                    _ => return None,
                }
            };
            let pair = SourcePair::new(left, right, &report.source_set_sha256)?;
            let value = report.transitions.difference(&pair, &report.source_set_sha256)?;
            let bind = |i: usize, number: usize| {
                let source = value.get("operands")?.get(i)?;
                let context = source.get("contextSha256")?.as_str()?;
                let mut rows = layers.rows.iter().filter(|l| l.run.evidence.as_ref().is_some_and(|e| e.context_sha256() == context));
                let row = rows.next()?;
                let run = &row.run;
                // A repeated endpoint is common. An indistinguishable
                // second solve must never be guessed from its display index.
                if rows.next().is_some()
                    || layers.revision.as_ref() != Some(&run.revision)
                    || !run.evidence.as_ref()?.matches_source(scene, &run.overlay.from, &run.overlay.to)
                    || u64::from(scene.object(&run.overlay.from)?.id()) != source.get("fromId")?.as_u64()?
                    || u64::from(scene.object(&run.overlay.to)?.id()) != source.get("toId")?.as_u64()?
                {
                    return None;
                }
                Some(Binding { number, swatch: row.swatch, context: context.to_owned() })
            };
            // Resolve the original transition minutes once per selection.
            // Durations and totals always come from the integer result.
            let lane = |name: &str| {
                let data = value.get(name)?;
                let total_ns = data.get("totalNs")?.as_str()?.parse::<u128>().ok()?;
                let mut series = Series { total_ns, total_seconds: total_ns as f64 / 1e9, ..Default::default() };
                let mut longest = 0;
                for (index, w) in data.get("windows")?.as_array()?.iter().enumerate() {
                    let edge = |key: &str, tick: &str| {
                        let n = usize::try_from(w.get(key)?.as_u64()?).ok()?;
                        let change = report.transitions.change(n)?;
                        (change.offset_ns == w.get(tick)?.as_str()?.parse::<i128>().ok()?).then_some(change)
                    };
                    let start = edge("startChange", "startOffsetNs")?;
                    let end = edge("stopChange", "stopOffsetNs")?;
                    let duration_ns = w.get("durationNs")?.as_str()?.parse::<u128>().ok()?;
                    series.windows.push((start.minutes, end.minutes));
                    series.spans.push(Span { start_ns: start.offset_ns, end_ns: end.offset_ns, duration_ns });
                    if duration_ns > longest {
                        longest = duration_ns;
                        series.longest = Some(index);
                    }
                }
                Some(series)
            };
            Some(Self {
                a: bind(0, left)?,
                b: bind(1, right)?,
                source_set: report.source_set_sha256.clone(),
                digest: value.get("contextSha256")?.as_str()?.to_owned(),
                minus: lane("minus")?,
                reverse: lane("reverseMinus")?,
                xor: lane("xor")?,
            })
        })();
        function_result("ui::timeline::Pair::select", || {
            json!({
                "input":{"sources":count,"source_set_sha256":report.source_set_sha256,"previous":previous.map(|v|&v.digest),
                    "swap":action=="swap_sources","advance_a":action=="next_a","advance_b":action=="next_b","time_scale":"TAI"},
                "output":result.as_ref().map(|p|json!({"left":p.a.number,"right":p.b.number,"sha256":p.digest,
                    "ns":[p.minus.total_ns.to_string(),p.reverse.total_ns.to_string(),p.xor.total_ns.to_string()]})),"error":result.is_none()
            })
        });
        result
    }

    pub fn description(&self, kind: Operation, lang: Language) -> String {
        let data = match kind {
            Operation::Minus => Some(("Only A", self.minus.total_ns)),
            Operation::Reverse => Some(("Only B", self.reverse.total_ns)),
            Operation::Xor => Some(("Exclusive to either track", self.xor.total_ns)),
            _ => None,
        };
        let text = data.map_or_else(String::new, |(key, total)| {
            format!("{} · {}\n{total} ns · TAI\nSHA-256 {}", lang.t(key), lang.t("All intervals"), self.digest)
        });
        function_result("ui::timeline::Pair::description", || {
            json!({"input":{"sha256":self.digest,"lane":format!("{kind:?}")},
            "output":{"bytes":text.len(),"unit":"ns"},"error":data.is_none()})
        });
        text
    }

    pub fn controls(&self, ui: &mut egui::Ui, lang: Language, layers: &layers::Layers, enabled: bool) -> Option<&'static str> {
        let mut action = None;
        let width = ui.available_width();
        let tokens = Tokens::get();
        let can_cycle = enabled && layers.rows.len() > 2;
        theme::tool_row(ui, "pair-selection", |ui| {
            let label_width = ((width - 120.) * 0.5).clamp(55., 164.);
            for (side, binding, title, id, tint) in [
                ("A", &self.a, "Next source A", "ui.timeline.next_a", tokens.tracks[0]),
                ("B", &self.b, "Next source B", "ui.timeline.next_b", tokens.tracks[1]),
            ] {
                if side == "B" && tool(ui, Icon::Swap, &format!("{} · Shift+D", lang.t("Swap sources")), enabled, false).clicked() {
                    action = Some("ui.timeline.swap_sources");
                }
                let Some(row) = layers.rows.iter().find(|l| l.swatch == binding.swatch) else { continue };
                let run = &row.run;
                let name = format!("{} → {}", run.overlay.from, run.overlay.to);
                let key = format!("{side} · L{}", row.swatch.saturating_add(1));
                let compact = if width >= 480. { format!("{key}  {name}") } else { key };
                let help = format!("{} · Alt+{side}\n#{}  {name}", lang.t(title), binding.number);
                if tool(ui, Icon::Next, &help, can_cycle, false).clicked() {
                    action = Some(id);
                }
                ui.add_sized(vec2(label_width, 24.), egui::Label::new(RichText::new(compact).color(tint).strong()).truncate()).on_hover_ui(|ui| {
                    ui.strong(format!("{side} #{}  {name}", binding.number));
                    for filter in run.constraints.iter().take(7) {
                        ui.label(filter.to_string());
                    }
                    ui.monospace(format!("SHA-256 {}", binding.context));
                    ui.monospace(format!("Σ SHA-256 {}", self.source_set));
                });
            }
            if width >= 900. {
                for (kind, title, ns, tint) in [
                    (Operation::Minus, "A − B", self.minus.total_ns, tokens.tracks[0]),
                    (Operation::Reverse, "B − A", self.reverse.total_ns, tokens.tracks[1]),
                    (Operation::Xor, "A ⊕ B", self.xor.total_ns, tokens.tracks[2]),
                ] {
                    ui.separator();
                    let tip = self.description(kind, lang);
                    ui.colored_label(tint, title).on_hover_text(&tip);
                    ui.monospace(duration_label(ns as f64 / 60e9)).on_hover_text(tip);
                }
            }
        });
        function_result("ui::timeline::Pair::controls", || {
            json!({"input":{"sha256":self.digest,"width_pt":width,"enabled":enabled},
            "output":{"command":action,"can_cycle":can_cycle}})
        });
        action
    }
}

#[cfg(test)]
impl TimelineState {
    pub(crate) fn ordered_pair(&self) -> Option<(usize, usize)> {
        let p = self.layers.pair.as_ref()?;
        Some((p.a.number, p.b.number))
    }

    pub(crate) fn verify_pair_lane(&self, reference: &serde_json::Value, key: &str) -> Vec<(f64, f64)> {
        let layers = &self.layers;
        let report = layers.comparison.as_ref().unwrap();
        let p = layers.pair.as_deref().unwrap();
        let original = &reference["difference"];
        assert_eq!(original["contextSha256"], p.digest);
        assert_eq!(original["sourceSetSha256"], report.source_set_sha256);
        for (binding, s) in [&p.a, &p.b].into_iter().zip(original["operands"].as_array().unwrap()) {
            assert_eq!(s["contextSha256"], binding.context);
            assert_eq!(s, &reference["transitions"]["sources"][binding.number - 1]);
            let row = layers.rows.iter().find(|l| l.swatch == binding.swatch).unwrap();
            assert_eq!(row.run.evidence.as_ref().unwrap().context_sha256(), binding.context);
        }
        let lane = layers.detail.unwrap().series(report, Some(p)).unwrap();
        let index = &original[key];
        let windows = index["windows"].as_array().unwrap();
        assert_eq!(index["totalNs"], lane.total_ns.to_string());
        assert_eq!(windows.len(), lane.windows.len());
        assert_eq!(windows.len(), lane.spans.len());
        for (i, w) in windows.iter().enumerate() {
            let span = lane.spans[i];
            assert_eq!(w["startOffsetNs"], span.start_ns.to_string());
            assert_eq!(w["stopOffsetNs"], span.end_ns.to_string());
            assert_eq!(w["durationNs"], span.duration_ns.to_string());
            for (field, m) in [("startChange", lane.windows[i].0), ("stopChange", lane.windows[i].1)] {
                let k = w[field].as_u64().unwrap() as usize;
                let change = report.transitions.change(k).unwrap();
                let archived = &reference["transitions"]["changes"][k - 1];
                assert_eq!(change.minutes, m);
                assert_eq!(archived["offsetNs"], change.offset_ns.to_string());
                assert_eq!(archived["edges"].as_array().unwrap().len(), change.edges.len());
                for (i, e) in change.edges.iter().enumerate() {
                    let raw = &archived["edges"][i];
                    assert_eq!(raw["source"], e.source + 1);
                    assert_eq!(raw["window"], e.number);
                    assert_eq!(raw["side"], if e.start { "start" } else { "stop" });
                    assert_eq!(raw["clipped"], e.clipped);
                }
            }
        }
        lane.windows.clone()
    }

    pub(crate) fn check_pair_traces(&self, scene: &Scenario) {
        #[derive(Default)]
        struct Audit(std::sync::Mutex<Vec<serde_json::Value>>);
        impl stkcraft_trace::Sink for Audit {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, v: serde_json::Value) {
                self.0.lock().unwrap().push(v);
            }
        }
        let sink = Arc::new(Audit::default());
        let _guard = stkcraft_trace::install(sink.clone());
        let r = self.layers.comparison.as_ref().unwrap();
        assert!(Pair::select(scene, &self.layers, r, "unknown").is_none());
        assert!(r.transitions.change(0).is_none() && r.transitions.change(usize::MAX).is_none());
        assert!(r.transitions.change(1).is_some());
        let p = Pair::select(scene, &self.layers, r, "swap_sources").unwrap();
        assert!(p.description(Operation::Coincidence, Language::En).is_empty());
        assert!(p.description(Operation::Xor, Language::En).contains(&p.digest));
        assert!(Operation::Xor.series(r, None).is_none());
        assert!(Operation::Xor.series(r, Some(&p)).is_some());
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| assert!(p.controls(ui, Language::En, &self.layers, false).is_none()));
        })
        .textures_delta
        .clear();
        let data = sink.0.lock().unwrap();
        for name in [
            "ui::timeline::Pair::select",
            "compute_api::transitions::change",
            "ui::timeline::Pair::description",
            "ui::timeline::intervals::Operation::series",
        ] {
            for error in [true, false] {
                assert!(data.iter().any(|v| v["function"] == name && v["error"] == error), "{name}, error {error}");
            }
        }
        assert!(data.iter().any(|v| v["function"] == "ui::timeline::Pair::controls" && v["output"]["can_cycle"] == false));
    }
}
