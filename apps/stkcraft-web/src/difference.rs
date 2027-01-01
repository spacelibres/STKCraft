//! The displayed operands can change without rewriting the job, receipt or file.
use super::*;
use std::fmt::Write;
use stkcraft_compute_api::timeline::durations::selected_difference;

impl View {
    /// Freeze the active selectors before connecting. A retry only uses Recovery.
    pub fn index_fields(&self) -> Option<serde_json::Map<String, Value>> {
        let result = (|| {
            if self.duration.open || self.pending.is_some() || self.busy {
                return None;
            }
            let mut fields = self.duration.indexed_fields().unwrap_or_default();
            if let Some(p) = self.model.as_ref()?.pair.as_ref() {
                fields.insert("leftSource".into(), json!(p.left));
                fields.insert("rightSource".into(), json!(p.right));
                fields.insert("expectedSourceSetSha256".into(), json!(p.source_set));
            }
            if let Some(s) = &self.schedule {
                if fields.get("expectedSourceSetSha256").is_some_and(|digest| digest != &s.data.source_set) {
                    return None;
                }
                fields.insert("offsetSource".into(), json!(s.data.source));
                fields.insert("timeOffsetNs".into(), json!(s.data.offset.to_string()));
                fields.insert("expectedSourceSetSha256".into(), json!(s.data.source_set));
            }
            (!fields.is_empty()).then_some(fields)
        })();
        function_result("web::View::index_fields", || {
            json!({
                "input":{"pending":self.pending.is_some(),"busy":self.busy,"draft":self.duration.open},
                "output":{"fields":result},"error":result.is_none()
            })
        });
        result
    }

    pub fn pair_action(&mut self, cmd: &str) -> bool {
        let result = (|| {
            let original = self.accepted.as_ref()?;
            if original.params.get("includeTransitions")? != true || self.busy || self.pending.is_some() {
                return None;
            }
            let m = self.model.as_mut()?;
            let n = m.tracks.len();
            if n < 2 {
                return None;
            }
            let current = m.pair.as_ref();
            let choice = match (current, cmd) {
                (None, "pair") => Some((1, 2)),
                (Some(_), "pair") => None,
                (Some(p), command) => {
                    let (a, b) = (p.left, p.right);
                    let next = |x: usize, y: usize| (1..n).map(|step| (x - 1 + step) % n + 1).find(|i| *i != y);
                    Some(match command {
                        "paira" => (next(a, b)?, b),
                        "pairb" => (a, next(b, a)?),
                        "pairswap" => (b, a),
                        _ => return None,
                    })
                }
                _ => return None,
            };
            let index = if let Some((left, right)) = choice {
                let hash = self.data.pointer("/intervalReport/sourceSetSha256")?.as_str()?;
                let pair = SourcePair::new(left, right, hash)?;
                if source_queries(&original.params).ok()?.0.is_some() {
                    // Verify the original pair on its own terms. Project other
                    // operands from its complete checked sweep, never by
                    // dropping the existing index or fabricating new bytes.
                    let accepted = checked_difference(&self.bytes, &self.digest, &original.params)?;
                    if accepted.get("sourceSetSha256")? != hash {
                        return None;
                    }
                    Some(m.transitions.difference(&pair, hash)?)
                } else {
                    Some(selected_difference(&self.bytes, &self.digest, &pair)?)
                }
            } else {
                None
            };
            let f = &self.duration.applied;
            m.set_pair(index.as_ref(), f.duration, f.limit, f.gap).then_some(())?;
            self.page = m.cursor_row()?.0;
            self.playing = false;
            Some(())
        })();
        function_result("web::View::pair_action", || {
            json!({
                "input":{"toggle":cmd=="pair","swap":cmd=="pairswap","a":cmd=="paira","b":cmd=="pairb","time_scale":"TAI","bytes":self.bytes.len()},
                "output":{"pair":self.model.as_ref().and_then(|m|m.pair.as_ref()).map(|p|&p.digest),"page":self.page},"error":result.is_none()
            })
        });
        result.is_some()
    }

    pub(super) fn pair_controls(&self, m: &Timeline) -> (String, String) {
        let ready = m.tracks.len() >= 2 && self.data.pointer("/intervalReport/transitions").is_some();
        let locked = self.busy || self.pending.is_some();
        let disabled = if locked { "disabled" } else { "" };
        let icon = glyph!("ui-difference");
        let toggle = if ready {
            format!(
                r#"<button data-cmd="pair" aria-pressed="{}" title="双轨对比 · D" aria-label="双轨对比" aria-keyshortcuts="D" {disabled}>{icon}</button>"#,
                m.pair.is_some()
            )
        } else {
            String::new()
        };
        let mut strip = String::new();
        if let Some(p) = &m.pair {
            let cycle = if locked || m.tracks.len() == 2 { "disabled" } else { "" };
            let swap = glyph!("ui-swap");
            let next = glyph!("ui-next");
            strip.push_str(r#"<div class="pairbar" role="group" aria-label="双轨对比">"#);
            for (side, cmd, number, track) in [("A", "paira", p.left, p.tracks[0]), ("B", "pairb", p.right, p.tracks[1])] {
                if side == "B" {
                    let _ = write!(
                        strip,
                        r#"<button data-cmd="pairswap" title="交换来源 · Shift+D" aria-label="交换来源" aria-keyshortcuts="Shift+D" {disabled}>{swap}</button>"#
                    );
                }
                let Some(row) = m.tracks.get(track) else { continue };
                let name = format!("{} → {}", escape(&row.from), escape(&row.to));
                let (_, filters) = lanes::mask(Some(&row.filters));
                let tip = format!("来源 #{number} · 第 {:02} 轨 · {name} · {filters} · SHA-256 {}", track + 1, row.context_sha256);
                let _ = write!(
                    strip,
                    r#"<button class="operand" data-cmd="{cmd}" title="{tip} · Alt+{side}" aria-label="切换来源 {side}，{tip}" aria-keyshortcuts="Alt+{side}" {cycle}><b>{side} #{number}</b><span>{name}</span><i>{next}</i></button>"#
                );
            }
            strip.push_str(r#"<div class="pairtotals" aria-label="完整区间时长">"#);
            for lane in &m.derived {
                let symbol = match lane.kind {
                    Kind::Minus => "A − B",
                    Kind::Reverse => "B − A",
                    Kind::Xor => "A ⊕ B",
                    _ => continue,
                };
                let ns = lane.total_ns;
                let _ = write!(strip, r#"<span title="全部区间 · {ns} ns · TAI"><b>{symbol}</b> {:.3} s</span>"#, ns as f64 / 1e9);
            }
            let status = if self.data.pointer("/intervalReport/difference/contextSha256").and_then(Value::as_str) == Some(&p.digest) {
                "归档"
            } else {
                "本地"
            };
            let _ = write!(strip, r#"</div><small title="当前差集 SHA-256 {} · 来源集合 SHA-256 {}">{status}</small></div>"#, p.digest, p.source_set);
        }
        function_result("web::View::pair_controls", || {
            json!({"input":{"ready":ready,"locked":locked,"pair":m.pair.as_ref().map(|p|&p.digest)},
            "output":{"toggle":!toggle.is_empty(),"bytes":strip.len()}})
        });
        (toggle, strip)
    }
}
