//! Read-only data coverage, independent of pinned windows and visibility.
use super::*;

pub(super) fn draw(
    painter: &egui::Painter,
    lane: Rect,
    scene: &Scenario,
    span: (f64, f64),
    lang: Language,
    pointer: Option<egui::Pos2>,
    cuts: [f32; 5],
) -> Option<String> {
    let t = Tokens::get();
    let mut blocks = 0usize;
    let mut tip = None;
    let source = scene.daily_eop();
    let mut refused = false;
    if let Some((policy, table)) = source {
        let (a, b) = span;
        let x = |m: f64| lane.left() + lane.width() * ((m - a) / (b - a)).clamp(0., 1.) as f32;
        let y = lane.center().y;
        let mut paint = |lo: f64, hi: f64, label: &'static str, color: Color32| {
            let (l, r) = (x(lo), x(hi));
            if l >= r {
                return;
            }
            blocks += 1;
            let band = Rect::from_min_max(pos2(l, lane.top() + 3.), pos2(r, lane.bottom() - 3.));
            painter.rect_filled(band, 2., color.gamma_multiply(0.16));
            painter.hline(l..=r, band.bottom(), Stroke::new(2., color));
            let text = lang.t(label);
            let galley = painter.layout_no_wrap(text.into(), FontId::proportional(11.), t.track_text);
            // A cut may be a playhead or selection boundary. Keep text wholly within one gap.
            let gap = cuts
                .windows(2)
                .filter_map(|w| match w {
                    [u, v] => Some((l.max(*u), r.min(*v))),
                    _ => None,
                })
                .max_by(|(u, v), (s, e)| (v - u).total_cmp(&(e - s)));
            if let Some((u, v)) = gap
                && v - u > galley.size().x + 12.
            {
                painter.galley(pos2((u + v - galley.size().x) * 0.5, y - galley.size().y * 0.5), galley, t.track_text);
            }
            if pointer.is_some_and(|p| lane.contains(p) && p.x >= l && p.x <= r) {
                tip = Some(format!("{text}\n{} → {}\nSHA-256 {}", clock(scene, lo), clock(scene, hi), policy.sha256));
            }
        };
        if let Some(table) = table {
            let minute = |epoch: stkcraft_time::Epoch| epoch.duration_since(scene.epoch).ok().map(|dt| dt.seconds_f64() / 60.);
            let spans = table.spans();
            let begin = spans.partition_point(|s| minute(s.stop).is_some_and(|m| m <= a));
            let end = spans.partition_point(|s| minute(s.start).is_some_and(|m| m < b));
            let visible = spans.get(begin..end).unwrap_or_default();
            // Malformed alternating quality flags must not create thousands of text layouts per frame.
            if visible.len() > 512 {
                refused = true;
                paint(a, b, "EOP · Zoom in", t.warn);
            } else {
                let mut through = a;
                for s in visible {
                    if let (Some(start), Some(stop)) = (minute(s.start), minute(s.stop)) {
                        let (lo, hi) = (start.max(a), stop.min(b));
                        if through < lo {
                            paint(through, lo, "EOP · No coverage", t.warn);
                        }
                        let (label, color) = if !(s.polar_predicted || s.ut1_predicted) {
                            ("I · Bulletin A", t.interval)
                        } else if policy.allow_predicted {
                            ("P · Predicted", t.warn)
                        } else {
                            ("P · Blocked", t.playhead)
                        };
                        paint(lo, hi, label, color);
                        through = hi;
                    }
                }
                if through < b {
                    paint(through, b, "EOP · No coverage", t.warn);
                }
            }
        } else {
            paint(a, b, "EOP · Rebind file", t.warn);
        }
    }
    stkcraft_trace::function_result("ui::timeline::orientation::draw", || {
        json!({
            "input":{"span_min":span,"time_scale":"TAI","sha256":source.map(|(p,_)|&p.sha256),"width_pt":lane.width()},
            "output":{"blocks":blocks,"tip":tip.is_some(),"limited":refused},"error":source.is_none()
        })
    });
    tip
}
