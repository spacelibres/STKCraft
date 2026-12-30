//! Lighting is a report layer. Never include its intervals in the access union.
use super::*;
use stkcraft_engine::{LightingPhase, LightingPlayback, SunSource};
use stkcraft_trace::function_result;

impl StkApp {
    /// Submit a read-only lighting task on the current project. Only an
    /// explicit preview choice may use the approximate solar ephemeris.
    pub fn open_lighting(&mut self, target: &str, source: SunSource) -> bool {
        let result = (|| {
            if self.panel_analysis.is_some() || self.startup_analysis.is_some() {
                return None;
            }
            let id = {
                let engine = self.engine.lock().ok()?;
                let scene = engine.scenario.as_ref()?;
                let stkcraft_scenario::ObjectRef::Satellite(sat) = scene.object(target)? else { return None };
                if sat.body != stkcraft_scenario::BodyId::Earth {
                    return None;
                }
                stkcraft_scenario::ObjectRef::Satellite(sat).id()
            };
            self.report_target = target.into();
            self.report_kind = "lighting".into();
            self.lighting_analytic = matches!(source, SunSource::AnalyticPreview);
            self.windows.timeline = true;
            self.active_tab = RightTab::Report;
            self.generate_report();
            self.panel_analysis.is_some().then_some(id)
        })();
        function_result(
            "ui::StkApp::open_lighting",
            || json!({"input":{"target_bytes":target.len(),"source":source},"output":{"object_id":result},"error":result.is_none()}),
        );
        result.is_some()
    }
}

pub(super) fn draw(
    p: &egui::Painter,
    area: Rect,
    left: f32,
    axis: &Timeline,
    view: (f64, f64),
    (data, lang, minutes): (&LightingPlayback, Language, f64),
    pointer: Option<egui::Pos2>,
) -> Option<(f64, String)> {
    let t = Tokens::get();
    let height = area.height() / 3.;
    let width = area.right() - left;
    let span = axis.range.1 - axis.range.0;
    let active = data.active(minutes);
    let fraction = |ns: i128| ((ns as f64 / 60e9 - axis.range.0) / span - view.0) / (view.1 - view.0);
    let mut selected = None;
    let mut nearest = f32::INFINITY;
    let mut visible = 0;
    for (k, (state, key, color)) in [
        (LightingPhase::Sunlight, "Sunlight", t.tracks[1]),
        (LightingPhase::Penumbra, "Penumbra", t.tracks[0]),
        (LightingPhase::Umbra, "Umbra", t.tracks[2]),
    ]
    .into_iter()
    .enumerate()
    {
        let top = area.top() + k as f32 * height;
        let y = top + height / 2.;
        let label = lang.t(key);
        let lit = active.and_then(|i| data.clips.get(i)).is_some_and(|c| c.state == state);
        p.hline(area.x_range(), top, Stroke::new(1., t.track_text.gamma_multiply(0.18)));
        let header = Rect::from_min_max(pos2(area.left(), top), pos2(left - 3., top + height));
        if lit {
            p.rect_filled(header, 2., color.gamma_multiply(0.18));
        }
        p.with_clip_rect(header.intersect(p.clip_rect())).text(
            pos2(area.left() + 10., y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.),
            color,
        );
        let track = Rect::from_min_max(pos2(left, top), pos2(area.right(), top + height));
        let ink = p.with_clip_rect(track.intersect(p.clip_rect()));
        for (index, c) in data.clips.iter().enumerate().filter(|(_, c)| c.state == state) {
            let a = fraction(c.start_ns);
            let b = fraction(c.stop_ns);
            if b <= 0. || a >= 1. {
                continue;
            }
            visible += 1;
            let x = left + width * a.max(0.) as f32;
            let end = left + width * b.min(1.) as f32;
            let r = Rect::from_min_max(pos2(x, top + 5.), pos2(end.max(x + 2.), top + height - 5.));
            ink.rect_filled(r, 2., if active == Some(index) { color } else { color.gamma_multiply(0.72) });
            if let Some(pt) = pointer.filter(|pt| track.contains(*pt) && r.expand(3.).contains(*pt)) {
                let distance = (pt.x - r.center().x).abs();
                if distance < nearest {
                    nearest = distance;
                    selected = Some((c.center(), format!("{} · {label}\n{}\n{}", data.target, c.info, lang.t("Unverified"))));
                }
            }
        }
    }
    function_result(
        "ui::timeline::lighting::draw",
        || json!({"input":{"digest":data.digest,"cursor_tai_min":minutes,"viewport":view},"output":{"visible":visible,"active":active,"seek_tai_min":selected.as_ref().map(|s|s.0)}}),
    );
    selected
}
