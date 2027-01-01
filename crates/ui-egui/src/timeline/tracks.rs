//! Editor-style synchronized lanes. One ruler, one playhead and one
//! viewport serve every row, including the immutable scenario span.
use super::layers::Layers;
use super::*;

const RULER: f32 = 28.0;
const PAN: f32 = 16.0;
// Controls occupy the first 44 points. Reordering starts beyond the controls.
const EYE_END: f32 = 23.;
const SOLO_END: f32 = 44.;

struct Row<'a> {
    pin: Option<usize>,
    name: String,
    filters: stkcraft_scenario::timeline::TrackFilters,
    view: duration::Projection<'a>,
    spans: &'a [stkcraft_engine::intervals::Span],
    constraints: &'a [serde_json::Value],
    derived: Option<Operation>,
    visible: bool,
    color: Color32,
}

pub(super) struct Edit {
    pub overlay: Option<&'static str>,
    pub picked: bool,
    pub schedule_index: Option<usize>,
    pub detail: Option<Operation>,
    pub jump: Option<f64>,
    pub mark: Option<(f64, f64)>,
    pub toggle: bool,
    pub solo: bool,
    pub reorder: Option<(usize, usize)>,
}

pub(super) fn tracks(
    ui: &mut egui::Ui,
    scene: &Scenario,
    minutes: f64,
    live: Option<&AccessRun>,
    lang: Language,
    layers: &mut Layers,
    profiles: Option<profiles::Profile<'_>>,
) -> Edit {
    let Some(axis) = Timeline::project(scene, minutes, &[]) else {
        ui.colored_label(Tokens::get().warn, lang.t("No time span"));
        stkcraft_trace::function_result("ui::timeline::tracks", || json!({"input":{"minutes":minutes,"time_scale":"TAI"},"error":"invalid_span"}));
        return Edit {
            overlay: None,
            schedule_index: None,
            jump: None,
            mark: None,
            toggle: false,
            solo: false,
            reorder: None,
            picked: false,
            detail: None,
        };
    };
    let t = Tokens::get();
    let duplicate = layers.duplicate(live);
    if !layers.detached && layers.selected.is_none() && duplicate.is_some() {
        layers.selected = duplicate;
    }
    let extra_run = live.filter(|_| duplicate.is_none());
    // Compare endpoint names separately. The displayed arrow can also
    // occur inside a name. At most eight pins and one live result exist.
    let repeated = |run: &AccessRun| {
        layers
            .rows
            .iter()
            .map(|l| l.run.as_ref())
            .chain(extra_run)
            .filter(|r| r.overlay.from == run.overlay.from && r.overlay.to == run.overlay.to)
            .nth(1)
            .is_some()
    };
    let mut repeated_count = 0;
    let numbered = layers.pair.is_some() || layers.schedule.applied.is_some();
    let narrow_pair = numbered && ui.available_width() < 520.;
    let mut title = |run: &AccessRun, number: usize| {
        let endpoints = format!("{} → {}", run.overlay.from, run.overlay.to);
        let duplicate = repeated(run);
        repeated_count += usize::from(duplicate);
        if narrow_pair && number != 0 {
            format!("L{number}")
        } else if duplicate || numbered && number != 0 {
            format!("L{number}  {endpoints}")
        } else {
            endpoints
        }
    };
    let mut rows: Vec<_> = layers
        .rows
        .iter()
        .enumerate()
        .map(|(i, l)| Row {
            pin: Some(i),
            name: title(&l.run, l.swatch.saturating_add(1)),
            filters: l.run.filters.clone(),
            view: duration::Projection::new(layers.duration.applied, &l.run.overlay.windows, &l.run.spans),
            spans: &l.run.spans,
            constraints: &l.run.constraints,
            derived: None,
            visible: layers.source_visible(Some(i)),
            color: t.tracks.get(l.swatch % t.tracks.len()).copied().unwrap_or(t.interval),
        })
        .collect();
    if let Some(run) = extra_run {
        rows.push(Row {
            pin: None,
            name: title(run, 0),
            filters: run.filters.clone(),
            view: duration::Projection::new(layers.duration.applied, &run.overlay.windows, &run.spans),
            spans: &run.spans,
            constraints: &run.constraints,
            derived: None,
            visible: layers.source_visible(None),
            color: t.interval,
        });
    }
    let schedule = layers.schedule.applied.as_deref().filter(|_| !layers.solo);
    let after_sources = rows.len();
    let schedule_rows = usize::from(schedule.is_some());
    let chain_index = layers.chain.as_ref().map(|summary| {
        let name = &summary.name;
        let series = &summary.playback.route().coverage.any;
        let i = rows.len();
        rows.push(Row {
            pin: None,
            name: format!("{} · {name}", lang.t("Chain")),
            filters: Default::default(),
            view: duration::Projection::new(None, &series.windows, &series.spans),
            spans: &series.spans,
            constraints: &[],
            derived: None,
            visible: !layers.solo,
            color: t.interval,
        });
        let service = &summary.playback.route().service;
        let longest = summary.playback.route().order == stkcraft_engine::intervals::DurationOrder::Longest;
        rows.push(Row {
            pin: None,
            name: lang.t(if longest { "Longest remaining path" } else { "Shortest remaining path" }).into(),
            filters: Default::default(),
            view: duration::Projection::new(None, &service.windows, &service.spans),
            spans: &service.spans,
            constraints: &[],
            derived: None,
            visible: !layers.solo,
            color: t.interval_active,
        });
        if let Some(view) = &summary.playback.route().sampling {
            rows.push(Row {
                pin: None,
                name: format!("{} · {} s", lang.t("Sampled path"), view.grid.step_ns / 1_000_000_000),
                filters: Default::default(),
                view: duration::Projection::new(None, &view.windows, &view.spans),
                spans: &view.spans,
                constraints: &[],
                derived: None,
                visible: !layers.solo,
                color: t.interval_active,
            });
        }
        i
    });
    if let Some(report) = &layers.comparison {
        use stkcraft_engine::intervals::Operation as Set;
        let aggregate = [
            (Operation::Set(Set::Any), t.tracks[0]),
            (Operation::Set(Set::All), t.tracks[2]),
            (Operation::Coincidence, t.tracks[3]),
            (Operation::Set(Set::Gaps), t.tracks[1]),
        ];
        let pair = layers.pair.as_deref();
        let pairs = [(Operation::Minus, t.tracks[0]), (Operation::Reverse, t.tracks[1]), (Operation::Xor, t.tracks[2])];
        for &(kind, color) in if pair.is_some() { pairs.as_slice() } else { aggregate.as_slice() } {
            let Some(series) = kind.series(report, pair) else { continue };
            rows.push(Row {
                pin: None,
                name: intervals::label(kind, lang, report),
                filters: Default::default(),
                view: duration::Projection::new(layers.duration.applied, &series.windows, &series.spans),
                spans: &series.spans,
                constraints: &[],
                derived: Some(kind),
                visible: !layers.solo,
                color,
            });
        }
    }
    let h = if layers.compact { 24.0 } else { 34.0 };
    let extra = match profiles {
        // Keep four discrete events within the three-curve footprint,
        // including the horizontal scrollbar on a wrapped toolbar.
        Some(profiles::Profile::Summary(_)) => {
            if layers.compact {
                4. * 19.
            } else {
                4. * 22.
            }
        }
        // Leave room for all three phases and the pan handle above a floating window's lower edge.
        Some(profiles::Profile::Lighting(..)) => 3. * if layers.compact { 19. } else { 22. },
        Some(_) => 3. * h,
        None => 0.,
    };
    let daily = scene.daily_eop().is_some();
    let reference_height = if daily { h } else { 0. };
    let height = RULER + (rows.len() + 1 + schedule_rows) as f32 * h + reference_height + PAN + extra;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width().max(80.0), height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, t.track);
    // Allow for the eye, solo, swatch, L number and directed endpoints.
    // On narrow screens the L number alone leaves room for the time axis.
    let min_header = if numbered && !narrow_pair { 188. } else { 110. };
    let header = (rect.width() * 0.22).clamp(min_header, 245.0).min(rect.width() * 0.5);
    let left = rect.left() + header + 8.0;
    let right = rect.right() - 8.0;
    let width = right - left;
    let px = |f: f64| left + width * f as f32;
    let tint = |a: f32| t.track_text.gamma_multiply(a);
    let top = rect.top();
    let bottom = rect.bottom() - PAN;
    let pos = response.interact_pointer_pos().or_else(|| response.hover_pos());
    let pointer = pos.filter(|p| p.x >= left && p.x <= right);
    let pan = rect.bottom() - PAN * 0.5;
    let scale = f64::from(1u32 << layers.zoom);
    let span = scale.recip();
    let action = response.clicked() || response.dragged() || response.drag_stopped();
    // A drag belongs to the ruler/lanes or to the overview from its start.
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    if pressed {
        layers.drag_origin = if ui.is_enabled() { pos.filter(|p| rect.contains(*p)) } else { None };
        layers.drag_mark = None;
    }
    let origin = layers.drag_origin;
    let from_pan = origin.is_some_and(|p| p.y >= bottom);
    let from_header = origin.is_some_and(|p| p.x < left);
    let norm = |p: egui::Pos2| f64::from(((p.x - left) / width).clamp(0.0, 1.0));
    if action
        && from_pan
        && !from_header
        && let Some(p) = pos
    {
        layers.left = (norm(p) - 0.5 * span).clamp(0.0, 1.0 - span);
    } else if axis.cursor != layers.last_cursor
        && origin.is_none()
        && let Some(f) = axis.cursor.filter(|f| !(layers.left..=layers.left + span).contains(f))
    {
        // Follow a seek beyond the viewport, but don't undo manual panning.
        layers.left = (f - 0.5 * span).clamp(0.0, 1.0 - span);
    }
    layers.last_cursor = axis.cursor;
    let start = layers.left;
    let stop = start + span;
    let x = |f: f64| px(((f - start) * scale).clamp(0.0, 1.0));
    let hit_x = pointer.filter(|p| p.y < bottom);
    let fraction = |m: f64| (m - axis.range.0) / (axis.range.1 - axis.range.0);
    // Drag an existing cap by anchoring the opposite mark. Resolve both
    // handles before choosing the nearest for narrow passes.
    let handle = |p: egui::Pos2| {
        let (a, b) = layers.marks.enter.zip(layers.marks.exit)?;
        if !(top + 16.0..top + RULER).contains(&p.y) || !(left..=right).contains(&p.x) {
            return None;
        }
        [(a, b), (b, a)]
            .into_iter()
            .filter(|(m, _)| (start..=stop).contains(&fraction(*m)))
            .map(|(m, opposite)| ((p.x - x(fraction(m))).abs(), opposite))
            .filter(|(delta, _)| *delta <= 5.)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at)| at)
    };
    let over_edge = pos.and_then(handle);
    // Remember the down modifier. Shift always starts a fresh range.
    let fresh = pressed
        && origin.is_some_and(|p| p.x >= left && p.x <= right && p.y < top + RULER)
        && ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e,egui::Event::PointerButton{button:egui::PointerButton::Primary,pressed:true,modifiers,..} if modifiers.shift))
        });
    let snap = |point: egui::Pos2| -> Option<f64> {
        let fraction = start + norm(point) * span;
        let minute = axis.minute_at(fraction)?;
        let mut best = 5.0_f32;
        let mut target = minute;
        // Each row is ordered and non-overlapping. Inspect the enclosing
        // interval and its neighbours in source units, before pixel widening.
        for row in rows.iter().filter(|r| r.visible) {
            let i = row.view.windows.partition_point(|&(_, b)| b < minute);
            for &(a, b) in row.view.windows.iter().skip(i.saturating_sub(1)).take(3) {
                for m in [a, b] {
                    let f = (m - axis.range.0) / (axis.range.1 - axis.range.0);
                    let distance = (x(f) - point.x).abs();
                    if (start..=stop).contains(&f) && distance < best {
                        best = distance;
                        target = m;
                    }
                }
            }
        }
        Some(target)
    };
    if pressed {
        layers.drag_mark = if fresh { origin.and_then(snap) } else { origin.and_then(handle) };
    }
    let marking = layers.drag_mark.is_some();
    let preview = if marking && (response.dragged() || response.drag_stopped()) {
        layers.drag_mark.zip(pos.and_then(snap)).map(|(a, b)| (a.min(b), a.max(b)))
    } else {
        None
    };
    let (enter, exit) = preview.map(|(a, b)| (Some(a), Some(b))).unwrap_or((layers.marks.enter, layers.marks.exit));
    let mark = preview.filter(|_| response.drag_stopped() && ui.is_enabled());
    let mut jump = if !marking && action && origin.is_some() && !from_pan && !from_header {
        pos.and_then(|p| axis.minute_at(start + norm(p) * span))
    } else {
        None
    };
    let mut toggle = false;
    let mut overlay = None;
    let mut solo = false;
    let mut tip = None;
    let mut nearest = f32::INFINITY;
    let mut direct = false;
    painter.text(pos2(rect.left() + 10.0, top + RULER * 0.5), Align2::LEFT_CENTER, "TAI  ·  min", FontId::monospace(12.0), t.track_text);
    let ticks = if width >= 750.0 {
        8
    } else if width >= 385.0 {
        4
    } else if width >= 170.0 {
        2
    } else {
        1
    };
    let mut last_edge = left - 6.0;
    for i in 0..=ticks * 5 {
        let f = f64::from(i) / f64::from(ticks * 5);
        let at = px(f);
        let major = i % 5 == 0;
        painter.line_segment(
            [pos2(at, top + if major { 19.0 } else { 23.0 }), pos2(at, if major { bottom } else { top + RULER })],
            Stroke::new(1.0, tint(if major { 0.27 } else { 0.19 })),
        );
        if major && let Some(m) = axis.minute_at(start + f * span) {
            let align = if i == 0 {
                Align2::LEFT_CENTER
            } else if i == ticks * 5 {
                Align2::RIGHT_CENTER
            } else {
                Align2::CENTER_CENTER
            };
            let step = (axis.range.1 - axis.range.0) * span / f64::from(ticks);
            let label = if step >= 1.0 {
                format!("{m:.1}")
            } else if step >= 0.001 {
                format!("{m:.4}")
            } else {
                format!("{m:.8}")
            };
            let galley = painter.layout_no_wrap(label, FontId::monospace(11.0), t.track_text);
            let bounds = align.anchor_size(pos2(at, top + 11.0), galley.size());
            if bounds.left() >= last_edge + 5.0 && bounds.right() <= right + 0.5 {
                last_edge = bounds.right();
                painter.galley(bounds.min, galley, t.track_text);
            }
        }
    }
    painter.line_segment([pos2(left - 5.0, top), pos2(left - 5.0, bottom)], Stroke::new(1.0, tint(0.45)));
    // The first lane is the complete scenario. It is independent of access.
    let center = top + RULER + h * 0.5;
    let access_base = center + reference_height;
    let row_at = |p: egui::Pos2| (0..layers.rows.len()).find(|&i| (p.y - (access_base + (i + 1) as f32 * h)).abs() < h * 0.5);
    let grip = |p: egui::Pos2| p.x >= rect.left() + SOLO_END && p.x < left;
    let dragging = origin.filter(|p| grip(*p) && (response.dragged() || response.drag_stopped())).and_then(row_at);
    let destination = pos.and_then(row_at);
    let reorder = dragging.zip(destination).filter(|(a, b)| response.drag_stopped() && a != b);
    let mut picked = reorder.is_some();
    let mut detail = None;
    if let Some((from, _)) = reorder {
        layers.selected = Some(from);
        layers.detached = false;
    }
    let title = painter.text(pos2(rect.left() + 10.0, center), Align2::LEFT_CENTER, lang.t("Scenario"), FontId::proportional(12.0), t.track_text);
    if !daily && left - title.right() > 82. {
        let label = if scene.eop.is_some() { "EOP SET" } else { "EOP 0" };
        painter.text(pos2(left - 13., center), Align2::RIGHT_CENTER, label, FontId::monospace(11.), t.track_text);
    }
    painter.rect_filled(Rect::from_min_max(pos2(left, center - h * 0.29), pos2(right, center + h * 0.29)), 3.0, tint(0.14));
    let caption = format!(
        "{}   →   {}",
        clock(scene, axis.minute_at(start).unwrap_or(axis.range.0)),
        clock(scene, axis.minute_at(stop).unwrap_or(axis.range.1))
    );
    // Captions share a bounded set of gaps between the playhead and range handles.
    let mut cuts = [left, right, x(enter.map(fraction).unwrap_or(0.)), x(exit.map(fraction).unwrap_or(1.)), x(axis.cursor.unwrap_or(1.))];
    cuts.sort_by(f32::total_cmp);
    let label_left = |w: f32| {
        cuts.windows(2).find_map(|pair| match pair {
            [a, b] if b - a >= w + 18. => Some(a + 9.),
            _ => None,
        })
    };
    if width >= 495.0 && !layers.compact {
        // Keep the UTC caption clear of both marks and the moving playhead.
        // The full text remains available on hover when no gap is wide enough.
        let galley = painter.layout_no_wrap(caption.clone(), FontId::monospace(11.), t.track_text);
        if let Some(x) = label_left(galley.size().x) {
            painter.galley(pos2(x, center - galley.size().y * 0.5), galley, t.track_text);
        }
    }
    if pos.is_some_and(|p| (p.y - center).abs() < h * 0.5) {
        tip = Some(caption);
    }
    // The reference row shares the ruler but never becomes an access input or snap target.
    if daily {
        let y = access_base;
        let lane = Rect::from_min_max(pos2(left, y - h * 0.5), pos2(right, y + h * 0.5));
        let head = Rect::from_min_max(pos2(rect.left(), lane.top()), pos2(left - 5., lane.bottom()));
        let model = if scene.earth_rotation().model() == stkcraft_scenario::CIO_MODEL { "IERS A  ·  CIO" } else { "IERS A  ·  EOP" };
        painter.with_clip_rect(head).text(pos2(rect.left() + 10., y), Align2::LEFT_CENTER, model, FontId::monospace(11.), t.track_text);
        let span = (axis.minute_at(start).unwrap_or(axis.range.0), axis.minute_at(stop).unwrap_or(axis.range.1));
        if let Some(label) = orientation::draw(&painter, lane, scene, span, lang, pos, cuts) {
            tip = Some(label);
        }
    }
    let mut threshold_labels = 0;
    let mut rate_labels = 0;
    let mut connectors = 0usize;
    let (mut active_clips, mut duration_labels) = (0usize, 0usize);
    for (i, row) in rows.iter().enumerate() {
        let sampled =
            layers.chain.as_ref().and_then(|s| s.playback.route().sampling.as_ref()).filter(|_| chain_index.is_some_and(|first| i == first + 2));
        let routing = chain_index.is_some_and(|first| i == first + 1) || sampled.is_some();
        let chain = chain_index == Some(i) || routing;
        let derived = chain || row.derived.is_some();
        let gap = if i >= after_sources { schedule_rows } else { 0 };
        let y = access_base + (i + 1 + gap) as f32 * h;
        let name = &row.name;
        let row_rect = Rect::from_min_max(pos2(rect.left(), y - h * 0.5), pos2(rect.right(), y + h * 0.5));
        let hovered = pos.filter(|p| row_rect.contains(*p));
        if !chain
            && response.clicked()
            && let Some(p) = hovered
        {
            if let Some(kind) = row.derived {
                detail = Some(kind);
            } else {
                layers.selected = row.pin;
                layers.detached = false;
                picked = true;
                toggle = p.x < rect.left() + EYE_END;
                solo = !toggle && p.x < rect.left() + SOLO_END;
            }
        }
        use stkcraft_engine::intervals::ChainMode;
        let (mode, id, hint) = if sampled.is_some() {
            (ChainMode::Sampled, "ui.timeline.chain_sampled", "Toggle sampled path")
        } else if routing {
            (ChainMode::Continuous, "ui.timeline.chain_live", "Toggle continuous path")
        } else {
            (ChainMode::All, "ui.timeline.chain_all", "Toggle all active paths")
        };
        let focused = if chain {
            if response.clicked() && hovered.is_some_and(|p| p.x < left) {
                overlay = Some(id);
                jump = None;
            }
            layers.chain.as_ref().is_some_and(|s| s.mode == Some(mode))
        } else if let Some(kind) = row.derived {
            layers.detail == Some(kind)
        } else {
            layers.detail.is_none() && !layers.detached && row.pin == layers.selected
        };
        if focused {
            painter.rect_filled(row_rect, 0.0, t.interval.gamma_multiply(0.15));
            if chain {
                painter.vline(rect.left() + 2., row_rect.y_range(), Stroke::new(3., t.interval));
            }
        }
        if let (Some(source), Some(dest)) = (dragging, destination)
            && dest == i
            && source != dest
        {
            painter.hline(rect.x_range(), if source < dest { row_rect.bottom() } else { row_rect.top() }, Stroke::new(2.0, t.interval));
        }
        painter.hline(rect.x_range(), row_rect.top(), Stroke::new(1.0, tint(0.18)));
        if sampled.is_some() {
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 15., y), vec2(16., 16.)), Icon::Time, t.track_text);
        } else if routing {
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 15., y), vec2(16., 16.)), Icon::Schedule, t.track_text);
        } else if chain {
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 15., y), vec2(16., 16.)), Icon::Link, t.track_text);
        } else if row.derived.is_some() && layers.pair.is_some() {
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 15., y), vec2(16., 16.)), Icon::Difference, t.track_text);
        } else if row.derived.is_some() {
            painter.text(pos2(rect.left() + 15.0, y), Align2::CENTER_CENTER, "Σ", FontId::proportional(13.0), t.track_text);
        } else {
            // Keep the stored eye readable during solo, independent of the temporary mask.
            let stored = row.pin.and_then(|pin| layers.rows.get(pin)).map_or(!layers.live_hidden, |l| l.visible);
            let eye = if stored { icons::Icon::Visible } else { icons::Icon::Hidden };
            icons::paint(&painter, Rect::from_center_size(pos2(rect.left() + 12., y), vec2(15., 15.)), eye, t.track_text);
            let badge = Rect::from_center_size(pos2(rect.left() + 33.5, y), vec2(18., 18.));
            let isolated = layers.solo && row.visible;
            painter.rect_filled(badge, 3., if isolated { t.interval_active } else { tint(0.12) });
            icons::paint(&painter, badge.shrink(1.), Icon::Solo, if isolated { t.active_ink } else { t.track_text });
        }
        let offset = if derived { 33. } else { 48. };
        painter.rect_filled(Rect::from_center_size(pos2(rect.left() + offset, y), vec2(3.0, h - 10.0)), 1.0, row.color);
        let label = Rect::from_min_max(pos2(rect.left() + offset + 7.0, row_rect.top()), pos2(left - 31.0, row_rect.bottom()));
        // Never round or clip a threshold into a different one. The
        // complete filters remain on hover in compact and narrow layouts.
        let head = painter.with_clip_rect(label);
        let mut title_y = y;
        if !layers.compact {
            let f = &row.filters;
            let rate = match (f.min_range_rate_km_s, f.max_range_rate_km_s) {
                (Some(lo), Some(hi)) => Some(format!("{lo} ≤ dR/dt ≤ {hi} km/s")),
                (Some(lo), None) => Some(format!("dR/dt ≥ {lo} km/s")),
                (None, Some(hi)) => Some(format!("dR/dt ≤ {hi} km/s")),
                _ => None,
            };
            let elevation = f.min_elevation_deg.map(|deg| format!("El ≥ {deg}°"));
            let both = rate.as_ref().zip(elevation.as_ref()).map(|(r, e)| format!("{e} · {r}"));
            let has_rate = rate.is_some();
            let has_el = elevation.is_some();
            // Try both filters, then an entire rate or elevation label. Never
            // truncate a value to make it fit in the lane header.
            for (caption, el, r) in [(both, true, true), (rate, false, has_rate), (elevation, has_el, false)] {
                let Some(caption) = caption else { continue };
                let sub = head.layout_no_wrap(caption, FontId::proportional(11.), t.track_text);
                if sub.size().x <= label.width() && sub.size().y <= h * 0.5 {
                    head.galley(pos2(label.left(), y + h * 0.25 - sub.size().y * 0.5), sub, t.track_text);
                    title_y -= h * 0.23;
                    threshold_labels += usize::from(el);
                    rate_labels += usize::from(r);
                    break;
                }
            }
        }
        if layers.pair.is_some() && !derived {
            let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), FontId::proportional(12.), t.track_text);
            job.wrap = egui::text::TextWrapping::truncate_at_width(label.width().max(0.));
            let text = head.layout_job(job);
            head.galley(pos2(label.left(), title_y - text.size().y * 0.5), text, t.track_text);
        } else {
            head.text(pos2(label.left(), title_y), Align2::LEFT_CENTER, name, FontId::proportional(12.0), t.track_text);
        }
        painter.text(
            pos2(left - 10.0, y),
            Align2::RIGHT_CENTER,
            if row.view.invalid { "!".to_owned() } else { row.view.windows.len().to_string() },
            FontId::monospace(11.0),
            t.track_text,
        );
        if let Some(p) = hovered
            && p.x < left
        {
            tip = Some(if chain {
                format!("{name}\n{}", lang.t(hint))
            } else if let (Some(kind), Some(pair)) = (row.derived, layers.pair.as_ref()) {
                pair.description(kind, lang)
            } else if derived {
                lang.t("Includes hidden pins").to_owned()
            } else if p.x < rect.left() + EYE_END {
                lang.t("Toggle track").to_string()
            } else if p.x < rect.left() + SOLO_END {
                lang.t(if layers.solo && row.visible { "End solo" } else { "Solo track" }).to_string()
            } else {
                let mut text = format!("{name}\n{}", lang.t(if row.pin.is_some() { "Pinned track" } else { "Current result" }));
                if narrow_pair && let Some(layer) = row.pin.and_then(|i| layers.rows.get(i)) {
                    text.push_str(&format!("\n{} → {}", layer.run.overlay.from, layer.run.overlay.to));
                }
                if let Some(light) = row.filters.lighting {
                    for (key, condition) in [("From", light.from), ("To", light.to)] {
                        if let Some(value) = condition {
                            let phases = value.caption([lang.t("Sunlight"), lang.t("Penumbra"), lang.t("Umbra")]);
                            text.push_str(&format!("\n{} · {phases}", lang.t(key)));
                        }
                    }
                    text.push('\n');
                    text.push_str(match light.sun_source {
                        stkcraft_engine::SunSource::De440s => "DE440s + LSK",
                        stkcraft_engine::SunSource::AnalyticPreview => lang.t("Low precision lighting preview"),
                    });
                }
                for filter in row.constraints.iter().take(64).filter(|f| f.get("type").and_then(serde_json::Value::as_str) != Some("lighting")) {
                    text.push('\n');
                    if let Some(f) = stkcraft_scenario::timeline::TemporalFilter::parse(filter) {
                        text.push_str(&f.caption([lang.t("From"), lang.t("To"), lang.t("Include"), lang.t("Exclude"), lang.t("Duration")]));
                    } else if let Some(angle) = stkcraft_scenario::timeline::AngleFilter::parse(filter) {
                        text.push_str(&angle.caption([lang.t("From"), lang.t("To"), lang.t("Azimuth"), lang.t("Sun ground elevation")]));
                    } else {
                        text.push_str(&filter.to_string());
                    }
                }
                text
            });
        }
        if !row.visible {
            // A suppressed row may still have passes. Do not present it like an empty result.
            if layers.solo {
                let text = lang.t("Hidden by solo");
                let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.), tint(0.74));
                if let Some(x) = label_left(galley.size().x) {
                    painter.galley(pos2(x, y - galley.size().y * 0.5), galley, tint(0.74));
                }
                if hovered.is_some_and(|p| p.x >= left) {
                    tip = Some(text.to_owned());
                }
            }
            continue;
        }
        let windows = &row.view.windows;
        if windows.is_empty() && !row.spans.is_empty() && !row.view.invalid {
            // Excluded windows are distinct from a physically empty source.
            let marker = Rect::from_center_size(pos2(left + 14., y), vec2(14., 14.));
            icons::paint(&painter.with_clip_rect(row_rect), marker, Icon::Filter, t.track_text);
            if hovered.is_some_and(|p| p.x >= left) {
                tip = Some(format!("{} · 0/{}", lang.t("No duration match"), row.spans.len()));
            }
        } else if windows.is_empty() {
            painter.with_clip_rect(row_rect).text(
                pos2(left + 8.0, y),
                Align2::LEFT_CENTER,
                lang.t(if row.view.invalid {
                    "Invalid duration range"
                } else if derived {
                    "No matching intervals"
                } else {
                    "No access intervals"
                }),
                FontId::proportional(12.0),
                t.track_text,
            );
        }
        // Draw only the separations. They have no clip hit box or edge.
        // Use full-lane ranks so zooming into a gap or crossing a projection
        // chunk boundary cannot turn a connector into a solved interval.
        if let Some(set) = &row.view.grouped {
            let mut first = 0usize;
            let rail = y - h * 0.35;
            for (id, group) in set.groups.iter().enumerate() {
                for (offset, &ns) in group.gaps_ns.iter().enumerate() {
                    let rank = first + offset;
                    let Some((a, b)) = windows.get(rank).zip(windows.get(rank + 1)) else { continue };
                    let (l, r) = (x(fraction(a.1)), x(fraction(b.0)));
                    if !(4. ..=f32::MAX).contains(&(r - l)) {
                        continue;
                    }
                    let stroke = Stroke::new(1.5, row.color);
                    // Bound tessellation even on a malformed viewport.
                    let segments = (((r - l) / 7.).ceil() as usize).clamp(1, 512);
                    let step = (r - l) / segments as f32;
                    for i in 0..segments {
                        let at = l + i as f32 * step;
                        painter.hline(at..=at + step * 0.58, rail, stroke);
                    }
                    connectors += 1;
                    if hovered.is_some_and(|p| (l..r).contains(&p.x) && (p.y - rail).abs() <= 4.) {
                        tip = Some(format!("G{} · {}\n{ns} ns · TAI", id + 1, lang.t("Gaps within groups")));
                    }
                }
                first += group.numbers.len();
            }
        }
        if let Some(view) = sampled {
            // Thin out only the decorative tick marks at overview zoom.
            // Samples in the report and the held segments remain untouched.
            let mut last = f32::NEG_INFINITY;
            for sample in &view.samples {
                let f = fraction(sample.offset_ns as f64 / 60e9);
                if !(start..stop).contains(&f) {
                    continue;
                }
                let at = x(f);
                if at - last >= 4. {
                    painter.vline(at, y + h * 0.34..=y + h * 0.46, Stroke::new(1., if sample.edge { t.track_text } else { tint(0.5) }));
                    last = at;
                }
            }
        }
        // A union or its complement may exceed the per-solve 10,000-bar
        // renderer budget. Project bounded slices on the same full axis.
        for (chunk, part) in windows.chunks(10_000).enumerate() {
            let Some(projection) = Timeline::project(scene, minutes, part) else {
                continue;
            };
            for bar in projection.bars {
                let rank = chunk * 10_000 + bar.index;
                if bar.right <= start || bar.left >= stop {
                    continue;
                }
                let Some(index) = row.view.original(rank) else {
                    continue;
                };
                let Some((&(a, b), span)) = windows.get(rank).zip(row.spans.get(index)) else {
                    continue;
                };
                let seconds = span.duration_ns as f64 / 1e9;
                let l = x(bar.left).min(right - 2.0);
                let r = x(bar.right).max(l + 2.0);
                let clip = Rect::from_min_max(pos2(l, y - h * 0.32), pos2(r, y + h * 0.32));
                let active = if derived { (a..b).contains(&minutes) } else { (a..=b).contains(&minutes) };
                // Overlapping active windows must keep their own layer color.
                // Keep the outline inside the true interval and omit it when
                // both strokes would cover a narrow clip entirely.
                let outline = if active {
                    active_clips += 1;
                    Stroke::new(if clip.width() >= 6. { 1.25 } else { 0. }, t.track_text)
                } else {
                    Stroke::NONE
                };
                let step = match sampled {
                    Some(view) => view.steps.get(index),
                    None => layers.chain.as_ref().filter(|_| routing).and_then(|summary| summary.playback.route().steps.get(index)),
                };
                let color = step.and_then(|s| t.tracks.get(s.strand)).copied().unwrap_or(row.color);
                painter.rect(clip, 2., color, outline, egui::StrokeKind::Inside);
                let expires = sampled.and_then(|s| s.valid_until_ns.get(index)).copied().filter(|end| *end < span.end_ns);
                if let Some(end) = expires {
                    let expiry = fraction(end as f64 / 60e9);
                    if expiry < stop {
                        let tail = Rect::from_min_max(pos2(x(expiry).max(l).min(r), clip.top()), clip.right_bottom());
                        painter.rect_filled(tail, 0., t.danger);
                        // Diagonal stripes distinguish expired selections even
                        // when the selected path itself uses the warning hue.
                        let stripes = painter.with_clip_rect(tail);
                        for n in 0..2048 {
                            let at = tail.left() + 6. * n as f32;
                            if at > tail.right() + tail.height() {
                                break;
                            }
                            stripes.line_segment(
                                [pos2(at, tail.top()), pos2(at - tail.height(), tail.bottom())],
                                Stroke::new(1., t.track.gamma_multiply(0.7)),
                            );
                        }
                    }
                }
                if step.is_some_and(|s| s.handover) && bar.left >= start {
                    painter.vline(l, clip.y_range(), Stroke::new(1.5, t.track));
                }
                // Never put a path label or a duration on the expired hatch.
                let caption_width = expires.map_or(clip.width(), |end| x(fraction(end as f64 / 60e9)) - l);
                if caption_width > 38. || routing && caption_width > 23. {
                    let text = painter.with_clip_rect(clip);
                    let number = step.map_or_else(|| format!("#{}", index + 1), |s| format!("P{}", s.strand + 1));
                    let label = text.text(pos2(l + 5., y), Align2::LEFT_CENTER, number, FontId::monospace(11.), t.clip_ink);
                    // Duration is based on the solved endpoints, even when a
                    // zoomed viewport shows only part of the clip.
                    if expires.is_none() && r - label.right() > 53. {
                        let caption = if seconds >= 1. {
                            format!("{seconds:.1} s")
                        } else if seconds >= 0.001 {
                            format!("{:.1} ms", seconds * 1e3)
                        } else if span.duration_ns >= 1000 {
                            format!("{:.1} µs", seconds * 1e6)
                        } else {
                            format!("{} ns", span.duration_ns)
                        };
                        let galley = text.layout_no_wrap(caption, FontId::monospace(11.), t.clip_ink);
                        let width = galley.size().x;
                        let head = axis.cursor.filter(|f| (start..=stop).contains(f)).map(x);
                        let slots = [r - 6. - width, label.right() + 8.];
                        if let Some(at) = slots.into_iter().find(|&at| {
                            at >= label.right() + 6. && at + width <= r - 5. && head.is_none_or(|line| !(at - 4. ..=at + width + 4.).contains(&line))
                        }) {
                            text.galley(pos2(at, y - galley.size().y * 0.5), galley, t.clip_ink);
                            duration_labels += 1;
                        }
                    }
                }
                if let Some(p) = hit_x
                    && clip.expand2(vec2(3.0, 1.0)).contains(p)
                {
                    // Enlarge narrow hit targets only in empty space. Otherwise
                    // a nearby short pass could steal a click inside a long one.
                    let actual = if routing { (x(bar.left)..x(bar.right)).contains(&p.x) } else { (x(bar.left)..=x(bar.right)).contains(&p.x) };
                    let distance = (p.x - (x(bar.left) + x(bar.right)) * 0.5).abs();
                    if (actual && !direct) || (actual == direct && distance < nearest) {
                        direct = actual;
                        nearest = distance;
                        tip = Some(format!(
                            "{}  #{}\n{}\n{}\n{} ns · TAI · {}",
                            name,
                            index + 1,
                            clock(scene, a),
                            clock(scene, b),
                            span.duration_ns,
                            lang.t("Go to midpoint")
                        ));
                        if let Some((step, summary)) = step.zip(layers.chain.as_ref())
                            && let Some(text) = &mut tip
                        {
                            if let Some(end) = expires {
                                text.push_str(&format!("\n{} · {} ns", lang.t("Expired selection"), span.end_ns.abs_diff(end)));
                            }
                            let mut ranked = &step.ranked;
                            if let Some(view) = sampled
                                && let Some(minute) = axis.minute_at(start + norm(p) * (stop - start))
                            {
                                let count = view.samples.partition_point(|s| s.offset_ns as f64 / 60e9 <= minute);
                                if let Some(s) = count.checked_sub(1).and_then(|n| view.samples.get(n)).filter(|s| s.step == Some(index)) {
                                    text.push_str(&format!("\nP{} · {} ns · TAI", step.strand + 1, s.offset_ns));
                                    ranked = &s.ranked;
                                }
                            }
                            for (position, &id) in ranked.iter().enumerate() {
                                if let Some(path) = summary.paths.get(id) {
                                    let selected = position + 1;
                                    text.push_str(&format!("\n{selected}. P{}  {path}", id + 1));
                                }
                            }
                        }
                        if row.view.grouped.is_some()
                            && let Some((id, _, group)) = row.view.member(rank)
                            && let Some(text) = &mut tip
                        {
                            text.push_str(&format!(
                                "\nG{} · {} {} ns · {} {} ns",
                                id + 1,
                                lang.t("Selected duration"),
                                group.selected_ns,
                                lang.t("Gaps within groups"),
                                group.bridged_ns
                            ));
                        }
                        if response.clicked() {
                            jump = Some(a + (b - a) * 0.5);
                        }
                    }
                }
            }
        }
    }
    let mut schedule_index = None;
    if let Some(s) = schedule {
        let y = access_base + (after_sources + 1) as f32 * h;
        let lane = Rect::from_min_max(pos2(rect.left(), y - h * 0.5), pos2(right, y + h * 0.5));
        if let Some(view) = axis.minute_at(start).zip(axis.minute_at(stop)) {
            let (description, hit) = s.paint(&painter, lane, left, view, lang, (pos, layers.schedule.cursor));
            if description.is_some() {
                tip = description;
            }
            if response.clicked()
                && let Some((index, at)) = hit
            {
                schedule_index = Some(index);
                jump = Some(at);
            }
        }
    }
    if let Some(samples) = profiles {
        let area = Rect::from_min_max(pos2(rect.left(), bottom - extra), pos2(right, bottom));
        if let Some((at, description)) = profiles::draw(&painter, area, left, &axis, (start, stop), samples, hit_x) {
            tip = Some(format!("{}\n{}", clock(scene, at), description));
            if response.clicked() {
                jump = Some(at);
            }
        } else if response.clicked() && hit_x.is_some_and(|p| area.contains(p)) {
            jump = None;
        }
    }
    if let Some((a, b)) = enter.zip(exit) {
        let (l, r) = (x(fraction(a)), x(fraction(b)));
        if l < r {
            painter.rect_filled(Rect::from_min_max(pos2(l, top + 22.), pos2(r, bottom)), 0., t.interval.gamma_multiply(0.13));
            painter.hline(l..=r, top + 23., Stroke::new(3., t.interval_active));
        }
    }
    for (at, dir) in [(enter, 1.), (exit, -1.)] {
        if let Some(f) = at.map(fraction).filter(|f| (start..=stop).contains(f)) {
            painter.vline(x(f), top + 19.0..=bottom, Stroke::new(1., t.interval_active));
            painter.hline(x(f).min(x(f) + dir * 6.)..=x(f).max(x(f) + dir * 6.), top + 20., Stroke::new(2., t.interval_active));
        }
    }
    if let Some(f) = axis.cursor.filter(|f| (start..=stop).contains(f)) {
        let at = x(f);
        painter.vline(at, top + 22.0..=bottom, Stroke::new(1.75, t.playhead));
        painter.add(egui::Shape::convex_polygon(
            vec![pos2(at - 5.0, top + 18.0), pos2(at + 5.0, top + 18.0), pos2(at, top + 27.0)],
            t.playhead,
            Stroke::NONE,
        ));
    }
    painter.text(pos2(rect.left() + 10.0, pan), Align2::LEFT_CENTER, format!("{scale:.0}×"), FontId::monospace(11.0), t.track_text);
    painter.hline(left..=right, pan, Stroke::new(4.0, tint(0.16)));
    painter.rect_filled(Rect::from_min_max(pos2(px(start), pan - 3.0), pos2(px(stop).max(px(start) + 1.0), pan + 3.0)), 3.0, tint(0.55));
    if let Some(f) = axis.cursor {
        painter.vline(px(f), pan - 5.0..=pan + 5.0, Stroke::new(2.0, t.playhead));
    }
    if let Some((a, b)) = enter.zip(exit) {
        painter.hline(px(fraction(a))..=px(fraction(b)), pan + 4., Stroke::new(2., t.interval_active));
    }
    if marking {
        jump = None;
    }
    let cursor = if marking || over_edge.is_some() {
        egui::CursorIcon::ResizeHorizontal
    } else if dragging.is_some() {
        egui::CursorIcon::Grabbing
    } else if destination.is_some() && pos.is_some_and(grip) {
        egui::CursorIcon::Grab
    } else {
        egui::CursorIcon::PointingHand
    };
    let hint = if pos.is_some_and(|p| p.y >= bottom) {
        "Pan timeline"
    } else if pos.is_some_and(|p| p.y < top + RULER) {
        "Shift-drag the ruler to mark a range"
    } else {
        "Drag to change time"
    };
    if let Some((a, b)) = preview {
        tip = Some(format!("{a:.6} … {b:.6} min · TAI\nΔt {} s", (b - a) * 60.));
    }
    response.on_hover_cursor(cursor).on_hover_text(tip.unwrap_or_else(|| lang.t(hint).to_owned()));
    if !ui.input(|i| i.pointer.primary_down()) {
        layers.drag_origin = None;
    }
    stkcraft_trace::function_result("ui::timeline::tracks", || {
        json!({"input":{"range_minutes":axis.range,"minutes":minutes,"time_scale":"TAI","tracks":rows.len(),"duration_filter":layers.duration.applied.is_some(),"daily_eop":daily,"rotation":scene.earth_rotation().model(),"width_pt":rect.width()},
            "output":{"samples":layers.chain.as_ref().and_then(|s|s.playback.route().sampling.as_ref()).map(|s|s.samples.len()),"route_steps":layers.chain.as_ref().map(|s|s.playback.route().steps.len()),"invalid_lanes":rows.iter().filter(|r|r.view.invalid).count(),"pair":layers.pair.as_ref().map(|p|&p.digest),"schedule_index":schedule_index,"derived_pick":detail.map(|v|format!("{v:?}")),"active_clips":active_clips,"duration_labels":duration_labels,"group_connectors":connectors,"duration_unit":"ns","repeated_pair_lanes":repeated_count,"min_elevation_labels_deg":threshold_labels,"range_rate_labels_km_s":rate_labels,"seek_minutes":jump,"mark_min":mark,"preview_min":preview,"handle":over_edge.is_some(),"toggle":toggle,"overlay":overlay,"solo_click":solo,"solo":layers.solo,"selected":layers.selected,"viewport":[start,stop],"reorder":reorder,"profiles":profiles.is_some(),"summary":matches!(profiles,Some(profiles::Profile::Summary(_))),"orbit":matches!(profiles,Some(profiles::Profile::Orbit(..)))}})
    });
    Edit { jump, mark, toggle, solo, reorder, picked, detail, schedule_index, overlay }
}
