//! A single source has search bounds. Combined rows have grouped source
//! changes instead, including analysis limits with no source edge.
use super::{escape, function_result, json};
use crate::timeline::Timeline;
use serde_json::Value;
use stkcraft_compute_api::timeline::evidence::BoundaryEvidence;
use stkcraft_compute_api::timeline::transitions::{Change, Coverage};
use stkcraft_time::Epoch;

fn edge(b: &BoundaryEvidence, start: bool, epoch: Epoch, filters: &[Value]) -> Option<(String, String)> {
    let result = (|| {
        let label = if start { "开始" } else { "结束" };
        let [lower, estimate, upper] = b.tai;
        let offset = |t: Epoch| t.tai_nanoseconds().checked_sub(epoch.tai_nanoseconds());
        let t = offset(estimate)?;
        let (tag, body) = if let Some(radius) = b.radius_ns {
            let mut reasons = Vec::new();
            for name in &b.failed_conditions {
                reasons.push(
                    match *name {
                        "fromMask" => "起端仰角遮罩",
                        "toMask" => "末端仰角遮罩",
                        "fromFov" => "起端视场",
                        "toFov" => "末端视场",
                        "degenerate" => "几何退化",
                        _ => return None,
                    }
                    .to_owned(),
                );
            }
            for &i in &b.constraint_indices {
                let spec = filters.get(i)?;
                let name = match spec.as_str().or_else(|| spec.get("type")?.as_str())? {
                    "minElevation" => "最低仰角",
                    "range" => "距离",
                    "rangeRate" => "距离变化率",
                    "intervals" => {
                        let f = stkcraft_scenario::timeline::TemporalFilter::parse(spec)?;
                        reasons.push(format!("{} #{i}", f.caption(["起点", "终点", "包含", "排除", "持续时间"])));
                        continue;
                    }
                    "azimuth" | "sunGroundElevation" => {
                        let angle = stkcraft_scenario::timeline::AngleFilter::parse(spec)?;
                        reasons.push(format!("{} #{i}", angle.caption(["起点", "终点", "方位角", "地面太阳高度角"])));
                        continue;
                    }
                    "lighting" => {
                        let end = match spec.get("endpoint")?.as_str()? {
                            "from" => "起点",
                            "to" => "终点",
                            _ => return None,
                        };
                        let phase =
                            <stkcraft_scenario::timeline::LightingCondition as serde::Deserialize>::deserialize(spec.get("condition")?).ok()?;
                        reasons.push(format!("{end} · {} #{i}", phase.caption(["日照", "半影", "本影"])));
                        continue;
                    }
                    "los" => "地球视线",
                    "cone" => "圆锥视场",
                    "rect" => "矩形视场",
                    "tracking" => "跟踪",
                    _ => return None,
                };
                if name == "最低仰角" {
                    let angle = spec.get("minElevationDeg")?.as_f64()?;
                    reasons.push(format!("{name} {angle}° #{i}"));
                } else {
                    reasons.push(format!("{name} #{i}"));
                }
            }
            let reasons = reasons.join(" · ");
            let kind = if radius == 0 { "时段边界" } else { "交越" };
            let lo = offset(lower)?;
            let hi = offset(upper)?;
            let width = b.width_ns;
            (
                if radius == 0 { kind.to_owned() } else { format!("搜索半径 {radius} ns") },
                format!(
                    r#"<strong>{label} · {kind}</strong><span title="不可见侧未满足的条件，编号从 0 开始">{reasons}</span>
            <div>估计 <code>{t}</code></div><div>下界 <code>{lo}</code></div><div>上界 <code>{hi}</code></div><div>宽度 <code>{width}</code></div>"#
                ),
            )
        } else {
            let limit = if start { "分析起点" } else { "分析终点" };
            ("裁剪".to_owned(), format!(r#"<strong>{label} · 裁剪</strong><span>{limit}</span><div>固定 <code>{t}</code></div>"#))
        };
        Some((tag, format!("<section>{body}</section>")))
    })();
    function_result("web::event::edge", || {
        json!({"input":{"start":start,"epoch_tai":epoch.parts().ok(),"minutes":b.estimate_minutes,
        "width_ns":b.width_ns.to_string(),"filters":filters.len()},"output":{"clip":b.radius_ns.is_none(),"rendered":result.is_some()},"error":result.is_none()})
    });
    result
}

fn combined(m: &Timeline, index: usize) -> Option<String> {
    let result = (|| {
        let w = m.derived.get(m.selected.checked_sub(m.tracks.len())?)?.windows.get(index)?;
        let focus = m.transitions.focus(w.start_minutes, w.end_minutes, m.cursor)?;
        let count = |c: Option<&Coverage>| {
            c.map_or_else(
                || "—".to_owned(),
                |c| c.members.as_ref().map_or_else(|| format!("{} 轨", c.tracks), |ids| format!("{} 轨 · {} 对象", c.tracks, ids.len())),
            )
        };
        let section = |p: &Change, label: &str| -> Option<String> {
            let limit = if p.before.is_none() {
                " · 分析起点"
            } else if p.after.is_none() {
                " · 分析终点"
            } else {
                ""
            };
            let mut body = format!(
                "<section><strong>{label}{limit}</strong><span>{} → {}</span><code>{} ns</code>",
                count(p.before.as_ref()),
                count(p.after.as_ref()),
                p.offset_ns
            );
            for edge in &p.edges {
                let src = m.transitions.source(edge)?;
                let (i, track) = m.tracks.iter().enumerate().find(|(_, t)| t.context_sha256 == src.context_sha256)?;
                let number = i + 1;
                let operand = match &m.pair {
                    Some(p) if p.tracks[0] == i => "A · ",
                    Some(p) if p.tracks[1] == i => "B · ",
                    _ => "",
                };
                let (_, filters) = super::lanes::mask(Some(&track.filters));
                let mark = if edge.start { "+" } else { "−" };
                let clip = if edge.clipped { " · 裁剪" } else { "" };
                let digest = &src.context_sha256;
                let brief = digest.get(..10)?;
                body.push_str(&format!(
                    r#"<div title="{} → {} · {filters} · SHA-256 {digest}"><code>{mark} {operand}{number:02} {} → {} #{}{clip}</code><code>{brief}</code></div>"#,
                    src.from_id,
                    src.to_id,
                    escape(&track.from),
                    escape(&track.to),
                    edge.number
                ));
            }
            body.push_str("</section>");
            Some(body)
        };
        let mut parts = section(focus.first, "开始")?;
        if let Some((point, i, n)) = focus.interior {
            parts.push_str(&section(point, &format!("段内变化 {i}/{n}"))?);
        }
        parts.push_str(&section(focus.last, "结束")?);
        let clock = glyph!("clock");
        Some(format!(
            r#"<details class="event"><summary aria-keyshortcuts="B" title="按游标查看集合窗口的来源变化 · B"><span>{clock} 窗口来源 #{}</span><span>时长 {} ns</span></summary><div class="event-grid">{parts}</div><p>距场景历元 · TAI 纳秒 · 含隐藏轨。仅追溯已检出的窗口，集合边界精度未验证。</p></details>"#,
            index + 1,
            w.duration_ns
        ))
    })();
    function_result("web::event::combined", || {
        json!({"input":{"pair":m.pair.as_ref().map(|p|&p.digest),"row":m.selected,"original_window":index,"cursor_tai_min":m.cursor},
        "output":{"bytes":result.as_ref().map(String::len)},"error":result.is_none()})
    });
    result
}

pub(super) fn detail(m: &Timeline, page: usize) -> String {
    let active = m.cursor_row().filter(|(p, _)| *p == page).and_then(|(_, n)| n);
    let source = m.tracks.get(m.selected);
    let result = (|| {
        let index = active?;
        let Some(track) = source else {
            return combined(m, index);
        };
        let event = track.events.get(index)?;
        let filters = track.filters.constraints();
        let (a, first) = edge(&event.start, true, m.epoch, &filters)?;
        let (b, last) = edge(&event.stop, false, m.epoch, &filters)?;
        let note = match (event.start.radius_ns, event.stop.radius_ns) {
            (None, None) => "两端均为分析时段边界。时长只计入该时段，实际交越时刻未知。",
            (Some(_), Some(_)) => "时长范围以两次交越均落在各自搜索区间内为前提。漏检和物理误差未验证。",
            _ => "时长范围以交越落入搜索区间为前提。裁剪端固定。漏检和物理误差未验证。",
        };
        let clock = glyph!("clock");
        let number = index + 1;
        let (min, estimate, max) = (event.min_ns, event.estimate_ns, event.max_ns);
        let digest = escape(&track.context_sha256);
        Some(format!(
            r#"<details class="event"><summary aria-keyshortcuts="B" title="查看本轨窗口边界、时长和求解来源 · B"><span>{clock} 第 {number} 段</span><span>起 {a}</span><span>止 {b}</span></summary>
        <div class="event-grid">{first}{last}</div><p>距场景历元 · TAI 纳秒</p>
        <div class="duration">时长 / ns <code>{estimate}</code> <span>范围 <code>{min} – {max}</code></span></div>
        <p>{note}</p><p>本轨求解 SHA-256</p><code class="solve">{digest}</code></details>"#
        ))
    })();
    function_result("web::event::detail", || {
        json!({"input":{"row":m.selected,"page":page,"active":active,"tai_min":m.cursor,
        "context_sha256":source.map(|v|&v.context_sha256)},"output":{"visible":result.is_some()},"error":active.is_some()&&result.is_none()})
    });
    result.unwrap_or_default()
}
