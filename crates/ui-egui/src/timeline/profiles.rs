//! Shared sample-accurate tracks. Break curves at missing values and angular branch cuts.
use super::*;
use stkcraft_engine::{AerRateSample, AerSample, OrbitSample};
use stkcraft_trace::function_result;

#[derive(Clone, Copy)]
pub(super) enum Profile<'a> {
    Lighting(&'a stkcraft_engine::LightingPlayback, Language, f64),
    Aer(&'a [AerSample]),
    Rates(&'a [AerRateSample]),
    Summary(&'a [stkcraft_engine::AerPassSummary]),
    Lla(&'a crate::analysis::LlaPlot),
    Orbit(&'a [OrbitSample], bool),
}

pub(super) fn draw(
    p: &egui::Painter,
    area: Rect,
    left: f32,
    axis: &Timeline,
    view: (f64, f64),
    data: Profile<'_>,
    pointer: Option<egui::Pos2>,
) -> Option<(f64, String)> {
    let t = Tokens::get();
    let h = area.height() / 3.;
    let span = axis.range.1 - axis.range.0;
    let x = |f: f64| left + (area.right() - left) * ((f - view.0) / (view.1 - view.0)) as f32;
    let mut hovered = None;
    let mut closest = 8.0;
    let (count, axes, labels, bounds, unit) = match data {
        Profile::Lighting(play, lang, minutes) => {
            let hit = super::lighting::draw(p, area, left, axis, view, (play, lang, minutes), pointer);
            function_result(
                "ui::timeline::profiles::draw",
                || json!({"input":{"lighting":play.digest,"viewport":view,"tai_min":minutes},"output":{"hovered_min":hit.as_ref().map(|s|s.0)}}),
            );
            return hit;
        }
        Profile::Summary(rows) => {
            let hit = super::summary::markers(p, area, left, axis, view, rows, pointer);
            function_result(
                "ui::timeline::profiles::draw",
                || json!({"input":{"windows":rows.len(),"span_min":axis.range,"time_scale":"TAI","viewport":view,"axes":"geodetic_enu","units":["deg","km"]},"output":{"summary":true,"hovered_min":hit.as_ref().map(|p|p.0)}}),
            );
            return hit;
        }
        Profile::Lla(plot) => (plot.rows.len(), "itrf_wgs84", plot.labels, Some(plot.bounds.map(|b| b.unwrap_or_default())), plot.units),
        Profile::Aer(rows) => (rows.len(), "geodetic_enu", ["Az °", "El °", "R km"], AerSample::profile_bounds(rows), "deg,deg,km"),
        Profile::Rates(rows) => {
            (rows.len(), "geodetic_enu", ["Az °/s", "El °/s", "R km/s"], AerRateSample::peaks(rows).map(|v| v.map(|m| (-m, m))), "deg/s,deg/s,km/s")
        }
        Profile::Orbit(rows, velocity) => {
            let extent = OrbitSample::extent(rows, velocity);
            (
                rows.len(),
                "geocentric_icrf",
                if velocity { ["VX km/s", "VY km/s", "VZ km/s"] } else { ["X km", "Y km", "Z km"] },
                extent.map(|m| [(-m, m); 3]),
                if velocity { "km/s" } else { "km" },
            )
        }
    };
    let Some(bounds) = bounds else {
        function_result("ui::timeline::profiles::draw", || json!({"input":{"samples":count,"axes":axes},"error":"invalid_samples"}));
        return None;
    };
    let colors = [t.tracks[2], t.tracks[0], t.tracks[1]];
    for (k, ((label, color), (lo, hi))) in labels.into_iter().zip(colors).zip(bounds).enumerate() {
        let top = area.top() + k as f32 * h;
        let plot = Rect::from_min_max(pos2(left, top + 3.), pos2(area.right(), top + h - 3.));
        let fg = p.with_clip_rect(plot.expand(2.));
        p.hline(area.x_range(), top, Stroke::new(1., t.track_text.gamma_multiply(0.18)));
        p.text(pos2(area.left() + 10., top + h / 2.), Align2::LEFT_CENTER, label, FontId::monospace(12.), color);
        let signed = !matches!(data, Profile::Aer(..) | Profile::Lla(_));
        let wraps = match data {
            Profile::Aer(_) => k == 0,
            Profile::Lla(s) => s.cyclic == Some(k),
            _ => false,
        };
        if matches!(data, Profile::Rates(_)) {
            fg.hline(plot.x_range(), plot.center().y, Stroke::new(1., t.track_text.gamma_multiply(0.32)));
        }
        if left - area.left() > if signed { 174. } else { 150. } {
            let scale = if let Profile::Lla(s) = data {
                let fmt = |x: f64| if x != 0. && !(0.01..1e4).contains(&x.abs()) { format!("{x:.1e}") } else { format!("{x:.2}") };
                if s.bounds.get(k).is_none_or(Option::is_none) {
                    "—".to_owned()
                } else if lo == hi {
                    fmt(lo)
                } else {
                    format!("{} … {}", fmt(lo), fmt(hi))
                }
            } else if matches!(data,Profile::Rates(rows) if k<2 && rows.iter().all(|r|r.azimuth_rate_deg_s.is_none())) {
                "—".into()
            } else if !signed {
                format!("{lo:.0} … {hi:.1}")
            } else if hi != 0. && !(0.001..1e5).contains(&hi) {
                format!("±{hi:.3e}")
            } else {
                format!("±{hi:.3}")
            };
            p.text(pos2(left - 12., top + h / 2.), Align2::RIGHT_CENTER, scale, FontId::monospace(10.), t.track_text);
        }
        let mut prior: Option<(usize, f64, egui::Pos2)> = None;
        for i in 0..count {
            let (minutes, window, value) = match data {
                Profile::Summary(_) | Profile::Lighting(..) => return None,
                Profile::Aer(rows) => {
                    let row = rows.get(i)?;
                    (
                        row.minutes,
                        row.window,
                        match k {
                            0 => row.azimuth_deg,
                            1 => Some(row.elevation_deg),
                            _ => Some(row.range_km),
                        },
                    )
                }
                Profile::Rates(rows) => {
                    let row = rows.get(i)?;
                    (
                        row.minutes,
                        row.window,
                        match k {
                            0 => row.azimuth_rate_deg_s,
                            1 => row.elevation_rate_deg_s,
                            _ => Some(row.range_rate_km_s),
                        },
                    )
                }
                Profile::Lla(s) => {
                    let (minutes, values) = s.rows.get(i)?;
                    (*minutes, 0, values.get(k).copied().flatten())
                }
                Profile::Orbit(rows, velocity) => {
                    let row = rows.get(i)?;
                    let vector = if velocity { row.velocity_km_s } else { row.position_km };
                    (row.minutes, 0, vector.get(k).copied())
                }
            };
            let Some(value) = value else {
                prior = None;
                continue;
            };
            let f = (minutes - axis.range.0) / span;
            let y = if signed {
                if hi == 0. { 0.5 } else { 0.5 + 0.5 * (value / hi) }
            } else if lo == hi {
                0.5
            } else {
                (value - lo) / (hi - lo)
            };
            let point = pos2(x(f), plot.bottom() - plot.height() * y as f32);
            if let Some((n, v, prev)) = prior
                && n == window
                && (!wraps || (value - v).abs() <= 180.)
                && prev.x <= plot.right()
                && point.x >= left
            {
                fg.line_segment([prev, point], Stroke::new(1.35, color));
            }
            prior = Some((window, value, point));
            if !(view.0..=view.1).contains(&f) {
                continue;
            }
            let mut radius = 1.55;
            if let Some(pt) = pointer.filter(|pt| pt.y >= top && pt.y < top + h) {
                let d = pt.distance(point);
                if d < closest {
                    closest = d;
                    hovered = Some(i);
                    radius = 2.6;
                }
            }
            fg.circle_filled(point, radius, color);
        }
    }
    let sample = hovered.and_then(|i| match data {
        Profile::Summary(_) | Profile::Lighting(..) => None,
        Profile::Aer(rows) => {
            let s = rows.get(i)?;
            let az = s.azimuth_deg.map(|a| format!("{a:.4}°")).unwrap_or_else(|| "—".into());
            Some((s.minutes, format!("#{}   Az {}   El {:.4}°   R {:.3} km", s.window, az, s.elevation_deg, s.range_km)))
        }
        Profile::Rates(rows) => {
            let r = rows.get(i)?;
            let angle = |v: Option<f64>| v.map(|v| format!("{v:.6}°/s")).unwrap_or_else(|| "—".into());
            Some((
                r.minutes,
                format!(
                    "#{}   Az {}   El {}   R {:.6} km/s",
                    r.window,
                    angle(r.azimuth_rate_deg_s),
                    angle(r.elevation_rate_deg_s),
                    r.range_rate_km_s
                ),
            ))
        }
        Profile::Lla(s) => {
            let (minutes, values) = s.rows.get(i)?;
            let [x, y, z] = values.map(|v| v.map_or_else(|| "—".into(), |n| n.to_string()));
            let [a, b, c] = s.labels;
            Some((*minutes, format!("ITRF · WGS84\n{a} {x}   {b} {y}   {c} {z}")))
        }
        Profile::Orbit(rows, velocity) => {
            let s = rows.get(i)?;
            let [x, y, z] = if velocity { s.velocity_km_s } else { s.position_km };
            Some((s.minutes, format!("ICRF  {unit}\nX {x}   Y {y}   Z {z}")))
        }
    });
    function_result(
        "ui::timeline::profiles::draw",
        || json!({"input":{"samples":count,"span_min":axis.range,"time_scale":"TAI","viewport":view,"axes":axes,"units":unit},"output":{"hovered_min":sample.as_ref().map(|s|s.0),"bounds":bounds}}),
    );
    sample
}

impl StkApp {
    /// Keep a spacecraft sensor as the requested object. A selected
    /// station may still identify one orbital endpoint through its lane.
    pub(crate) fn orbit_target<'a>(&self, engine: &'a Engine) -> Option<&'a str> {
        use stkcraft_scenario::ObjectRef;
        let target = engine.scenario.as_ref().and_then(|scene| {
            let orbital = |name: &str| {
                let object = scene.object(name)?;
                let mount = match object {
                    ObjectRef::Sensor(s) => scene.bound_sensor_links(s).ok()?.parent,
                    terminal => terminal,
                };
                Some(matches!(mount, ObjectRef::Satellite(_)).then_some((object, mount.id())))
            };
            if let Some(name) = self.selection_name(scene)
                && let Some(selected) = orbital(name)?
            {
                return Some(selected);
            }
            if let Some(run) = self.displayed_access(engine, false) {
                return match (orbital(&run.overlay.from)?, orbital(&run.overlay.to)?) {
                    (Some(one), None) | (None, Some(one)) => Some(one),
                    _ => None,
                };
            }
            if scene.satellites.len() != 1 {
                return None;
            }
            let sat = ObjectRef::Satellite(scene.satellites.first()?);
            Some((sat, sat.id()))
        });
        function_result("ui::orbit_target", || {
            json!({
                "input":{"selection":self.selected.is_some(),"scenario":engine.scenario.is_some()},
                "output":{"satellite":target.is_some(),"object_id":target.map(|p|p.0.id()),"position_source_id":target.map(|p|p.1)},
                "error":target.is_none()
            })
        });
        target.map(|p| p.0.name())
    }

    pub(crate) fn draw_state_rows(&mut self, ui: &mut egui::Ui) {
        let mut at = None;
        let mut count = None;
        let mut applied = false;
        let velocity = self.orbit_velocity;
        let mode = self.lla_view;
        let mut context = None;
        if let Some((revision, draft)) = &self.report_preview {
            let lla = draft.lla.as_ref().and_then(|p| p.plots.get(mode));
            context = draft.lla.as_ref().map(|p| p.digest.as_str());
            let orbit = draft.orbit.as_ref();
            let len = lla.map_or_else(|| orbit.map_or(0, |v| v.len()), |p| p.rows.len());
            count = Some(len);
            let current = self.engine.lock().ok().map(|e| e.minutes);
            let font = FontId::monospace(10.5);
            let [a, b, c] = lla.map_or(if velocity { ["VX", "VY", "VZ"] } else { ["X", "Y", "Z"] }, |p| p.labels);
            let id = orbit.map(|rows| Arc::as_ptr(rows) as usize).or_else(|| draft.lla.as_ref().map(|v| Arc::as_ptr(v) as usize));
            let height = ui.spacing().interact_size.y;
            let gap = ui.spacing().item_spacing.y;
            let pitch = (height + gap).max(1.);
            // Reserve a whole number of rows, including inter-row spacing,
            // so the first viewport never starts with a clipped sample.
            let limit = if lla.is_some() {
                let header = ui.fonts_mut(|fonts| fonts.row_height(&font));
                let room = (ui.clip_rect().bottom() - ui.cursor().top() - header - gap).min(240.);
                ((room / pitch).floor().max(1.) * pitch - gap).max(height)
            } else {
                170.
            };
            let gutter = if len as f32 * pitch - gap > limit { ui.spacing().scroll.allocated_width() } else { 0. };
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() - gutter).max(1.));
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(format!("{:>9} {a:>10} {b:>10} {c:>10}", "TAI min")).font(font.clone()));
                });
            });
            egui::ScrollArea::vertical().id_salt(("state_samples", id, velocity)).max_height(limit).show_rows(ui, height, len, |ui, range| {
                for i in range {
                    let (minutes, values, frame) = if let Some((t, v)) = lla.and_then(|p| p.rows.get(i)) {
                        (*t, *v, "ITRF · WGS84")
                    } else if let Some(r) = orbit.and_then(|v| v.get(i)) {
                        let values = if velocity { r.velocity_km_s } else { r.position_km };
                        (r.minutes, values.map(Some), if velocity { "ICRF · km/s" } else { "ICRF · km" })
                    } else {
                        continue;
                    };
                    let cell = |v: f64| {
                        if v.abs() >= 1e5 || (v != 0. && v.abs() < 0.001) {
                            format!("{v:.3e}")
                        } else if lla.is_some() {
                            format!("{v:.5}")
                        } else {
                            format!("{v:.3}")
                        }
                    };
                    let [x, y, z] = values.map(|v| v.map_or_else(|| "—".to_owned(), cell));
                    let t = if lla.is_some() && minutes.abs() < 1e5 { format!("{minutes:.3}") } else { cell(minutes) };
                    let text = format!("{t:>9} {x:>10} {y:>10} {z:>10}");
                    let button = egui::Button::selectable(current == Some(minutes), RichText::new(text).font(font.clone()));
                    if ui
                        .add_sized([ui.available_width(), height], button)
                        .on_hover_text({
                            let [x, y, z] = values.map(|v| v.map_or_else(|| "—".to_owned(), |n| n.to_string()));
                            format!("{minutes} min · TAI\n{frame}\n{a} {x}\n{b} {y}\n{c} {z}")
                        })
                        .clicked()
                    {
                        at = Some(minutes);
                    }
                }
            });
            if let Some(minutes) = at {
                applied = self
                    .engine
                    .lock()
                    .ok()
                    .filter(|e| draft.matches(self, e))
                    .is_some_and(|mut e| crate::seek::seek(&mut e, Some(revision), minutes, &mut self.playing).is_ok());
                if !applied {
                    self.report_status = self.language.t("Inputs changed. Run again.").to_string();
                }
                ui.ctx().request_repaint();
            }
        }
        function_result(
            "ui::draw_state_rows",
            || json!({"input":{"rows":count,"lla_view":context.map(|_|mode),"context_sha256":context,"units":if context.is_some(){"deg,deg/s,km,km/s"}else if velocity{"km/s"}else{"km"},"time_scale":"TAI","frame":if context.is_some(){"ITRF"}else{"ICRF"}},"output":{"seek_min":at,"applied":applied},"error":at.is_some()&&!applied}),
        );
    }
}
