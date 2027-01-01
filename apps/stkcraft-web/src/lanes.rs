//! Source masks and read-only result rows share a single ruler and playhead.
use super::{escape, function_result, json};
use crate::timeline::{Kind, Span, Timeline};
use std::fmt::Write;
use stkcraft_compute_api::timeline::groups::GroupedIntervals;
use stkcraft_scenario::timeline::TrackFilters;

/// Only static descriptions and typed numeric fields enter tooltip attributes.
pub(super) fn mask(filters: Option<&TrackFilters>) -> (String, String) {
    let mut parts = Vec::new();
    let mut symbol = glyph!("ui-properties");
    let mut hint = String::new();
    if let Some(f) = filters {
        if f.los {
            parts.push("地球视线无遮挡".to_owned());
            symbol = glyph!("ui-access");
        }
        if f.tracking {
            parts.push("跟踪".to_owned());
            symbol = glyph!("crosshair");
        }
        if let Some(v) = f.cone_half_angle_deg {
            parts.push(format!("圆锥半角 {v}°"));
            symbol = glyph!("radar");
        }
        if let Some([w, h]) = f.rect_half_angles_deg {
            parts.push(format!("矩形半角 {w}° × {h}°"));
            symbol = glyph!("ui-fit");
        }
        if let Some([a, b]) = f.range_km {
            parts.push(format!("距离 {a} 至 {b} km"));
            symbol = glyph!("ui-link");
        }
        if let Some(v) = f.min_range_rate_km_s {
            parts.push(format!("距离变化率 ≥ {v} km/s"));
            symbol = glyph!("ui-rates");
        }
        if let Some(v) = f.max_range_rate_km_s {
            parts.push(format!("距离变化率 ≤ {v} km/s"));
            symbol = glyph!("ui-rates");
        }
        if let Some(v) = f.min_elevation_deg {
            parts.push(format!("最低仰角 {v}°"));
            symbol = glyph!("ui-aer");
            hint = format!("{v}°");
        }
        for item in &f.temporal {
            parts.push(item.caption(["起点", "终点", "包含", "排除", "持续时间"]));
            symbol = glyph!("clock");
        }
        for filter in f.angles().into_iter().flatten() {
            parts.push(filter.caption(["起点", "终点", "方位角", "地面太阳高度角"]));
            symbol = glyph!("ui-aer");
        }
        if let Some(light) = f.lighting {
            for (end, selection) in [("起点", light.from), ("终点", light.to)] {
                if let Some(value) = selection {
                    parts.push(format!("{end} · {}", value.caption(["日照", "半影", "本影"])));
                }
            }
            parts.push(
                match light.sun_source {
                    stkcraft_scenario::timeline::SunSource::De440s => "DE440s + LSK",
                    stkcraft_scenario::timeline::SunSource::AnalyticPreview => "低精度光照预览",
                }
                .to_owned(),
            );
            symbol = glyph!("sun");
        }
        if parts.is_empty() {
            parts.push("无附加筛选条件".to_owned());
        }
    } else {
        parts.push("筛选条件不可用".to_owned());
    }
    let title = parts.join(" · ");
    let mark = format!(r#"<i class="mask" aria-hidden="true">{symbol}<em>{hint}</em></i>"#);
    function_result("web::lanes::mask", || json!({"input":{"filters":filters},"output":{"parts":parts.len()},"error":filters.is_none()}));
    (mark, title)
}

/// Name, glyph, display label and meaning. The membership denominator comes
/// from the checked response, never the number of visible lanes.
fn legend(kind: Kind) -> (&'static str, &'static str, String, String) {
    let info = match kind {
        Kind::Any => ("any", glyph!("ui-merge"), "可见并集".to_owned(), "至少一条轨道满足条件".to_owned()),
        Kind::All => ("all", glyph!("ui-stack"), "全轨交集".to_owned(), "所有轨道同时满足各自条件".to_owned()),
        Kind::Coincidence { minimum, members } => (
            "coincidence",
            glyph!("ui-stations"),
            format!("同时 ≥ {minimum}/{members}"),
            format!("{members} 个不同对象中至少 {minimum} 个同时可见，同一对象的多种筛选只计一次"),
        ),
        Kind::Minus => ("minus", glyph!("ui-difference"), "A − B".to_owned(), "仅来源 A 满足条件".to_owned()),
        Kind::Reverse => ("reverseMinus", glyph!("ui-difference"), "B − A".to_owned(), "仅来源 B 满足条件".to_owned()),
        Kind::Xor => ("xor", glyph!("ui-difference"), "A ⊕ B".to_owned(), "两来源中恰好一个满足条件".to_owned()),
        Kind::Gaps => ("gaps", glyph!("ui-clip"), "可见空档".to_owned(), "分析时段内没有轨道满足条件的区间".to_owned()),
    };
    function_result("web::lanes::legend", || json!({"input":{"kind":format!("{kind:?}")},"output":{"series":info.0}}));
    info
}

pub(super) fn heading(m: &Timeline) -> Option<(String, String)> {
    let result = (|| {
        if let Some(t) = m.tracks.get(m.selected) {
            let name = format!("{} → {}", escape(&t.from), escape(&t.to));
            return Some((name, mask(Some(&t.filters)).1));
        }
        let lane = m.derived.get(m.selected.checked_sub(m.tracks.len())?)?;
        let (_, _, name, hint) = legend(lane.kind);
        Some((name, format!("{hint}，含隐藏轨")))
    })();
    function_result(
        "web::lanes::heading",
        || json!({"input":{"selected":m.selected},"output":{"label_bytes":result.as_ref().map(|v|v.0.len())},"error":result.is_none()}),
    );
    result
}

pub(super) fn clips(out: &mut String, index: usize, windows: &[Span], original: usize, left: f64, width: f64, groups: Option<&GroupedIntervals>) {
    if windows.is_empty() && original > 0 {
        let icon = glyph!("ui-filter");
        let _ = write!(
            out,
            r#"<span class="filtered-out" role="img" aria-label="无符合时长的区间" title="原有 {original} 段，均未命中时长范围">{icon}</span>"#
        );
    }
    // Connector position comes from the adjacent original clips. Intersect
    // the gap with the viewport separately so zooming between clips works.
    let mut bridges = 0usize;
    if let Some(set) = groups {
        let mut first = 0usize;
        for (id, g) in set.groups.iter().enumerate() {
            for (offset, ns) in g.gaps_ns.iter().enumerate() {
                let rank = first + offset;
                let Some((before, after)) = windows.get(rank).zip(windows.get(rank + 1)) else {
                    continue;
                };
                let x = ((before.end_minutes - left) / width).max(0.) * 100.;
                let right = ((after.start_minutes - left) / width).min(1.) * 100.;
                if x >= right {
                    continue;
                }
                let _ = write!(
                    out,
                    r#"<span class="bridge" style="left:{x:.6}%;width:{:.6}%" title="G{} · 组内间隔 {ns} ns · TAI"></span>"#,
                    right - x,
                    id + 1
                );
                bridges += 1;
            }
            first += g.numbers.len();
        }
    }
    let first = windows.partition_point(|w| w.end_minutes <= left);
    let mut count = 0;
    for w in windows.iter().skip(first) {
        let j = w.index;
        let a = (w.start_minutes - left) / width;
        if a >= 1. {
            break;
        }
        let b = (w.end_minutes - left) / width;
        let x = 100. * a.max(0.);
        let size = 100. * (b.min(1.) - a.max(0.));
        let tip = format!("第 {} 段　{:.5} → {:.5} TAI min · {} ns", j + 1, w.start_minutes, w.end_minutes, w.duration_ns);
        let _ = write!(
            out,
            r#"<button class="clip" data-cmd="clip" data-track="{index}" data-index="{j}" style="left:{x:.6}%;width:{size:.6}%" title="{tip}" aria-label="{tip}"></button>"#
        );
        count += 1;
    }
    function_result(
        "web::lanes::clips",
        || json!({"input":{"row":index,"original":original,"windows":windows.len(),"left_tai_min":left,"width_min":width,"grouped":groups.is_some()},"output":{"visible":count,"connectors":bridges}}),
    );
}

pub(super) fn results(out: &mut String, m: &Timeline, width: f64) {
    let mut grouped_lanes = 0usize;
    for (offset, lane) in m.derived.iter().enumerate() {
        if m.pair.is_some() && !matches!(lane.kind, Kind::Minus | Kind::Reverse | Kind::Xor) {
            continue;
        }
        let i = m.tracks.len() + offset;
        let (series, icon, label, hint) = legend(lane.kind);
        let selected = if m.selected == i { "chosen" } else { "" };
        let Some((windows, original, total)) = m.series(i) else { continue };
        let count = windows.len();
        let title = format!("{hint}，含隐藏轨 · {count}/{original} 段 · {total} ns");
        let _ = write!(
            out,
            r#"<div class="row result {selected}" data-series="{series}">
        <div class="head"><button class="track" data-cmd="select" data-track="{i}" aria-pressed="{}" title="{title}" aria-label="{label} · {title}"><i aria-hidden="true">{icon}</i><span>{label}</span><b>{count}</b></button></div>
        <div class="lane" data-cmd="seek" data-track="{i}">"#,
            m.selected == i
        );
        let groups = m.groups(i);
        grouped_lanes += usize::from(groups.is_some());
        clips(out, i, windows, original, m.left, width, groups);
        out.push_str("</div></div>");
    }
    function_result(
        "web::lanes::results",
        || json!({"input":{"pair":m.pair.as_ref().map(|p|&p.digest),"series":m.derived.len(),"left_tai_min":m.left,"width_min":width,"selected":m.selected},"output":{"grouped_lanes":grouped_lanes,"board_bytes":out.len()}}),
    );
}
