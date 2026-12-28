//! Derived tracks are a projection of the complete pinned set. The eye
//! controls drawing only. A live draft must never join the set implicitly.
use super::*;
use stkcraft_engine::intervals::{Operation as Set, Series, Track, common_anchor, compare, compare_members};
use stkcraft_trace::function_result;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Operation {
    Set(Set),
    Coincidence,
    Minus,
    Reverse,
    Xor,
}

impl Operation {
    pub(super) fn series<'a>(self, report: &'a Comparison, pair: Option<&'a difference::Pair>) -> Option<&'a Series> {
        let series = match self {
            Self::Set(kind) => Some(report.series(kind)),
            Self::Coincidence => report.coincidence.as_ref().map(|c| &c.series),
            _ => pair.filter(|p| p.source_set == report.source_set_sha256).and_then(|p| match self {
                Self::Minus => Some(&p.minus),
                Self::Reverse => Some(&p.reverse),
                Self::Xor => Some(&p.xor),
                _ => None,
            }),
        };
        function_result("ui::timeline::intervals::Operation::series", || {
            json!({
                "input":{"operation":format!("{self:?}"),"pair":pair.map(|v|&v.digest),"source_set_sha256":report.source_set_sha256,"time_scale":"TAI"},
                "output":{"count":series.map(|s|s.windows.len()),"seconds":series.map(|s|s.total_seconds)},"error":series.is_none()
            })
        });
        series
    }
}

pub(super) fn label(kind: Operation, lang: Language, report: &Comparison) -> String {
    let key = match kind {
        Operation::Set(Set::Any) => "Any track",
        Operation::Set(Set::All) => "All tracks",
        Operation::Set(Set::Gaps) => "Access gaps",
        Operation::Coincidence => "Concurrent",
        Operation::Minus => "A − B",
        Operation::Reverse => "B − A",
        Operation::Xor => "A ⊕ B",
    };
    let mut text = lang.t(key).to_owned();
    if kind == Operation::Coincidence
        && let Some(c) = &report.coincidence
    {
        text = format!("{text} ≥ {}/{}", c.minimum_objects, c.member_ids.len());
    }
    function_result(
        "ui::timeline::intervals::label",
        || json!({"input":{"operation":format!("{kind:?}"),"minimum_objects":report.coincidence.as_ref().map(|c|c.minimum_objects)},"output":{"key":key,"bytes":text.len()}}),
    );
    text
}

impl StkApp {
    pub(crate) fn interval_command(&mut self, action: &str) -> bool {
        let shared = self.engine.clone();
        let accepted = (|| {
            let engine = shared.lock().ok()?;
            let _scope = engine.debug_trace_scope();
            let layers = &mut self.timeline.layers;
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() || layers.revision.as_ref() != engine.scene_revision().as_ref() {
                return None;
            }
            if action == "copy_intervals" {
                if !self.windows.timeline {
                    return None;
                }
                self.timeline.copy_requested = Some((Arc::downgrade(layers.comparison.as_ref()?), layers.detail));
                return Some(());
            }
            self.windows.timeline = true;
            let paired = layers.pair.is_some();
            if action == "difference" && paired || action == "intervals" && !paired && layers.comparison.is_some() {
                layers.pair = None;
                layers.comparison = None;
                layers.detail = None;
            } else {
                let op = match action {
                    "difference" => Operation::Minus,
                    "next_a" | "next_b" | "swap_sources" if paired => match layers.detail {
                        Some(op @ (Operation::Minus | Operation::Reverse | Operation::Xor)) => op,
                        _ => Operation::Minus,
                    },
                    "minus" if paired => Operation::Minus,
                    "reverse_minus" if paired => Operation::Reverse,
                    "xor" if paired => Operation::Xor,
                    "any" => Operation::Set(Set::Any),
                    "all" => Operation::Set(Set::All),
                    "intervals" | "gaps" => Operation::Set(Set::Gaps),
                    "coincidence" | "fewer" | "more" => Operation::Coincidence,
                    _ => return None,
                };
                let adjust = matches!(action, "fewer" | "more");
                let mut minimum = 2;
                if adjust {
                    let current = layers.comparison.as_ref()?.coincidence.as_ref()?;
                    minimum = if action == "more" { current.minimum_objects.checked_add(1)? } else { current.minimum_objects.checked_sub(1)? };
                    if !(1..=current.member_ids.len()).contains(&minimum) {
                        return None;
                    }
                }
                let mut next = layers.comparison.clone();
                if next.is_none() || adjust {
                    self.timeline.notice = Some("Pin computed tracks first");
                    let inputs = layers
                        .rows
                        .iter()
                        .map(|layer| {
                            let r = &layer.run;
                            Some(Track { proof: r.evidence.as_ref()?, from: &r.overlay.from, to: &r.overlay.to, windows: &r.overlay.windows })
                        })
                        .collect::<Option<Vec<_>>>()?;
                    let report = match common_anchor(&inputs) {
                        Some(anchor) => compare_members(&engine, &inputs, anchor, minimum),
                        None => compare(&engine, &inputs),
                    }
                    .ok()?;
                    if op == Operation::Coincidence && report.coincidence.is_none() {
                        self.timeline.notice = Some("Pin tracks with one common endpoint");
                        return None;
                    }
                    next = Some(Arc::new(report));
                } else if op == Operation::Coincidence && layers.comparison.as_ref()?.coincidence.is_none() {
                    self.timeline.notice = Some("Pin tracks with one common endpoint");
                    return None;
                }
                let report = next.as_ref()?;
                let pair = match action {
                    "difference" | "next_a" | "next_b" | "swap_sources" => {
                        self.timeline.notice = Some("Select two distinct tracks");
                        let result = difference::Pair::select(engine.scenario.as_ref()?, layers, report, action)?;
                        Some(Arc::new(result))
                    }
                    "minus" | "reverse_minus" | "xor" => layers.pair.clone(),
                    _ => None,
                };
                layers.comparison = next;
                layers.pair = pair;
                layers.solo = false;
                layers.detail = Some(op);
            }
            if paired || layers.pair.is_some() {
                self.timeline.bounds_open = false;
                self.timeline.reveal_bounds = false;
            }
            self.timeline.notice = None;
            self.timeline.page = 0;
            self.timeline.active = None;
            Some(())
        })()
        .is_some();
        function_result("ui::interval_command", || {
            json!({
                "input":{"pins":self.timeline.layers.rows.len(),"adjust":matches!(action,"fewer"|"more"),"copy":action=="copy_intervals","time_scale":"TAI"},
                "output":{"operation":self.timeline.layers.detail.map(|v|format!("{v:?}")),"minimum_objects":self.timeline.layers.comparison.as_ref().and_then(|r|r.coincidence.as_ref()).map(|c|c.minimum_objects),"open":self.timeline.layers.comparison.is_some(),"solo":self.timeline.layers.solo,"accepted":accepted,
                  "difference_sha256":self.timeline.layers.pair.as_ref().map(|p|&p.digest),"source_set_sha256":self.timeline.layers.comparison.as_ref().map(|v|&v.source_set_sha256)},
                "error":!accepted
            })
        });
        accepted
    }
}
