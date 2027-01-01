//! The workspace has a single cursor. An asynchronous response may be
//! displayed only at that exact cursor, in the same project and view.
use super::{View, escape};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use stkcraft_compute_api::Snapshot;
use stkcraft_math::Vec3;
use stkcraft_render::universe::{Camera3d, CameraInput, EarthViewport};
use stkcraft_render::workspace::CAMERA_TOOLS;
use stkcraft_time::{Epoch, EpochParts, TimeSpan};
use stkcraft_trace::function_result;

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
pub(crate) struct CanvasDrag {
    pub id: i32,
    pub button: stkcraft_render::universe::CameraButton,
    pub x: i32,
    pub y: i32,
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub(crate) routes: Vec<(stkcraft_scenario::chain::Chain, Value)>,
    chains: BTreeSet<u64>,
    names: BTreeMap<u64, String>,
    groups: BTreeMap<u64, (String, Vec<u64>)>,
    satellites: BTreeSet<u64>,
    hidden: BTreeSet<u64>,
}

impl Catalog {
    /// Group IDs must never enter the point query queue. Resolve the full list before
    /// checking edges, since a physical object may come after its group.
    pub fn read(value: &Value) -> Option<Self> {
        let rows = value.get("objects").and_then(Value::as_array);
        let result = (|| {
            let mut out = Self::default();
            let id = |v: &Value| v.as_u64().filter(|x| *x != 0 && u32::try_from(*x).is_ok());
            for row in rows.filter(|v| v.len() <= 4096)? {
                let key = id(&row["objectId"])?;
                let name = row["name"].as_str().filter(|s| !s.is_empty() && s.len() <= 1024)?;
                if out.names.contains_key(&key) || out.groups.contains_key(&key) {
                    return None;
                }
                match row["kind"].as_str()? {
                    "chain" => {
                        if out.chains.len() >= stkcraft_scenario::chain::MAX_CHAINS || !row["definition"].is_object() {
                            return None;
                        }
                        let graph: stkcraft_scenario::chain::ChainDefinition = serde::Deserialize::deserialize(&row["definition"]).ok()?;
                        let mut ids = vec![u64::from(graph.start_id)];
                        for path in graph.strands().ok()? {
                            for i in path {
                                let target = u64::from(graph.connections.get(i)?.to_id);
                                if target != u64::from(graph.end_id) && !ids.contains(&target) {
                                    ids.push(target);
                                }
                            }
                        }
                        ids.push(u64::from(graph.end_id));
                        if let Some(color) = row.get("color") {
                            let chain = stkcraft_scenario::chain::Chain {
                                name: name.into(),
                                object_id: u32::try_from(key).ok()?,
                                color: serde::Deserialize::deserialize(color).ok()?,
                                definition: graph,
                            };
                            let view = serde_json::to_value(chain.timeline().ok()?).ok()?;
                            out.routes.push((chain, view));
                        }
                        out.groups.insert(key, (name.into(), ids));
                        out.chains.insert(key);
                        continue;
                    }
                    "constellation" => {
                        if out.groups.len().saturating_sub(out.chains.len()) >= stkcraft_scenario::constellation::MAX_GROUPS {
                            return None;
                        }
                        let items = row["memberIds"].as_array().filter(|v| v.len() <= stkcraft_scenario::constellation::MAX_MEMBERS)?;
                        let mut seen = BTreeSet::new();
                        let ids = items.iter().map(|v| id(v).filter(|i| seen.insert(*i))).collect::<Option<Vec<_>>>()?;
                        out.groups.insert(key, (name.into(), ids));
                        continue;
                    }
                    "satellite" => {
                        out.satellites.insert(key);
                    }
                    "sensor" | "facility" | "target" => {}
                    _ => return None,
                }
                if row["visible"] == false {
                    out.hidden.insert(key);
                }
                out.names.insert(key, name.into());
            }
            out.groups.values().all(|(_, members)| members.iter().all(|m| out.names.contains_key(m))).then_some(out)
        })();
        function_result(
            "web::Catalog::read",
            || json!({"input":{"rows":rows.map(Vec::len),"source":"object.list"},"output":{"groups":result.as_ref().map(|r|r.groups.len())},"error":result.is_none()}),
        );
        result
    }
    pub fn install(self, v: &mut View) {
        v.chains.clear();
        v.route_options = Default::default();
        for (chain, view) in self.routes {
            v.chains.insert(v.views.len(), chain);
            v.views.push(view);
        }
        v.space.aim = self.satellites.iter().chain(self.names.keys()).find(|id| !self.hidden.contains(id)).copied();
        v.space.selected = v.space.aim;
        v.space.satellites = self.satellites;
        v.space.hidden = self.hidden;
        v.names = self.names;
        v.space.groups = self.groups;
        v.space.chains = self.chains;
        v.space.group = None;
        function_result(
            "web::Catalog::install",
            || json!({"input":{"groups":v.space.groups.len(),"points":v.names.len()},"output":{"selected":v.space.selected,"chains":v.chains.len()}}),
        );
    }
}

#[derive(Default)]
pub(crate) struct Workspace {
    chains: BTreeSet<u64>,
    pub groups: BTreeMap<u64, (String, Vec<u64>)>,
    pub group: Option<u64>,
    pub camera: Camera3d,
    pub frame: Option<Frame>,
    pub paused_minutes: Option<f64>,
    pub selected: Option<u64>,
    pub satellites: BTreeSet<u64>,
    pub hidden: BTreeSet<u64>,
    #[cfg(target_arch = "wasm32")]
    pub inflight: bool,
    pub windows: stkcraft_render::workspace::Layout,
    pub aim: Option<u64>,
    #[cfg(target_arch = "wasm32")]
    pub drag: Option<CanvasDrag>,
}

/// Measure the actual CSS viewport. Scale both axes together and leave
/// headroom for rounding under EarthViewport's one-megapixel limit.
pub(crate) fn raster_size(width: f64, height: f64, dpr: f64) -> Option<(u32, u32)> {
    let size = (|| {
        if !(1.0..=65536.).contains(&width) || !(1.0..=65536.).contains(&height) || !(0.01..=64.).contains(&dpr) {
            return None;
        }
        let scale = dpr.min(2048. / width.max(height)).min((786432. / (width * height)).sqrt());
        let w = (width * scale).round() as u32;
        let h = (height * scale).round() as u32;
        (w.min(h) >= 16).then_some((w, h))
    })();
    function_result("web::workspace::raster_size", || {
        json!({
            "input":{"css_px":[width,height],"device_pixel_ratio":dpr},"output":{"pixels":size},"error":size.is_none()
        })
    });
    size
}

#[derive(PartialEq, Clone)]
pub(crate) struct Moment {
    pub snapshot: Snapshot,
    pub pick: usize,
    pub minutes: f64,
    pub tai: Epoch,
    pub ids: Vec<u64>,
}

pub(crate) struct Frame {
    pub moment: Moment,
    pub points: BTreeMap<u64, Vec3>,
}

impl Moment {
    /// The envelope is verified by BrowserClient. Reject a mixed epoch,
    /// unit, object identity, frame or source even inside a valid envelope.
    pub fn point(&self, id: u64, name: &str, value: &Value) -> Option<Vec3> {
        let result = (|| {
            let c = value.get("stateContext")?;
            let tai = serde_json::to_value(self.tai.parts().ok()?).ok()?;
            if !self.ids.contains(&id)
                || value.get("objectId")?.as_u64()? != id
                || value.get("name")?.as_str()? != name
                || value.get("minutes")?.as_f64()? != self.minutes
                || value.get("epochTai")? != &tai
                || value.get("parentBody")? != "earth"
                || value.get("body")? != "earth"
                || value.get("centralBody")? != "earth"
                || value.get("frame")? != "bodyfixed"
                || value.get("originNaifId")? != 399
                || value.get("origin")? != "geocentric"
                || c.get("frame")? != "bodyfixed"
                || c.get("timeScale")? != "TAI"
                || c.get("originNaifId")? != 399
                || c.get("origin")? != "geocentric"
                || c.get("startTai")? != &tai
                || c.get("stopTai")? != &tai
                || c.get("loadedKernelSetSha256")?.as_str()? != self.snapshot.kernel_set_sha256
                || c.get("eopSha256")? != &json!(self.snapshot.eop_sha256)
            {
                return None;
            }
            let unit: stkcraft_scenario::LengthUnit = serde_json::from_value(value.get("unit")?.clone()).ok()?;
            let km = |key: &str| Some(value.get(key)?.as_f64()? / unit.from_km(1.));
            let p = Vec3::new(km("x")?, km("y")?, km("z")?);
            (p.norm().is_finite() && p.norm() > 0.).then_some(p)
        })();
        function_result(
            "web::Moment::point",
            || json!({"input":{"object_id":id,"frame":"ECEF","tai_min":self.minutes,"eop_sha256":self.snapshot.eop_sha256},"output":{"km":result.map(|p|[p.x,p.y,p.z])},"error":result.is_none()}),
        );
        result
    }
}

impl View {
    pub fn moment(&self) -> Option<Moment> {
        let out = self.at_cursor(None);
        function_result(
            "web::View::moment",
            || json!({"input":{"view":self.pick,"revision":self.snapshot.as_ref().map(|s|s.scenario_revision)},"output":{"tai_min":out.as_ref().map(|m|m.minutes)},"error":out.is_none()}),
        );
        out
    }

    pub fn at_cursor(&self, preview: Option<f64>) -> Option<Moment> {
        let result = (|| {
            let snapshot = self.snapshot.as_ref()?;
            if !snapshot.has_scenario || self.scene.get("centralBody")? != "earth" {
                return None;
            }
            let start = self.scene.get("startMinutes")?.as_f64()?;
            let stop = self.scene.get("stopMinutes")?.as_f64()?;
            let minutes = preview
                .or_else(|| self.model.as_ref().map(|m| m.cursor))
                .or_else(|| self.light_display().and_then(|d| d.solo).map(|m| m.cursor))
                .or(self.space.paused_minutes)
                .or_else(|| self.scene.get("minutes")?.as_f64().filter(|x| (start..=stop).contains(x)))
                .unwrap_or(start);
            if !(start..=stop).contains(&minutes) || !minutes.is_finite() {
                return None;
            }
            let epoch: EpochParts = serde_json::from_value(self.scene.get("epochTai")?.clone()).ok()?;
            let tai = Epoch::from_parts(epoch).ok()?.checked_add(TimeSpan::from_seconds_f64(minutes * 60.).ok()?).ok()?;
            let mut ids = BTreeSet::new();
            // Include every distinct endpoint of the eight saved lanes.
            // One extra slot lets a user inspect an object outside the view.
            if let Some(rows) = self.views.get(self.pick).and_then(|v| v.get("tracks")).and_then(Value::as_array) {
                for row in rows.iter().take(8) {
                    for key in ["fromId", "toId"] {
                        ids.insert(row.get(key)?.as_u64()?);
                    }
                }
            }
            if let Some(id) = self.space.selected {
                ids.insert(id);
            }
            if ids.is_empty() {
                ids.extend(self.names.keys().copied().take(16));
            }
            ids.retain(|id| self.names.contains_key(id) && !self.space.hidden.contains(id));
            Some(Moment { snapshot: snapshot.clone(), pick: self.pick, minutes, tai, ids: ids.into_iter().collect() })
        })();
        function_result(
            "web::View::at_cursor",
            || json!({"input":{"pick":self.pick,"preview_tai_min":preview,"revision":self.snapshot.as_ref().map(|s|s.scenario_revision),"cursor_tai_min":self.model.as_ref().map(|m|m.cursor)},"output":result.as_ref().map(|m|json!({"tai_min":m.minutes,"ids":m.ids})),"error":result.is_none()}),
        );
        result
    }

    pub fn endpoints(&self) -> Option<[u64; 2]> {
        let ids = (|| {
            let i = self.model.as_ref().map_or(0, |m| m.selected);
            let t = self.views.get(self.pick)?.get("tracks")?.get(i)?;
            Some([t.get("fromId")?.as_u64()?, t.get("toId")?.as_u64()?])
        })();
        function_result(
            "web::View::endpoints",
            || json!({"input":{"view":self.pick,"track":self.model.as_ref().map(|m|m.selected)},"output":{"object_ids":ids},"error":false}),
        );
        ids
    }

    pub fn choose_object(&mut self, id: u64) -> bool {
        let ok = (|| {
            if self.space.groups.contains_key(&id) {
                self.space.group = (self.space.group != Some(id)).then_some(id);
                return Some(());
            }
            self.names.get(&id)?;
            if let Some(m) = self.model.as_mut() {
                let rows = self.views.get(self.pick)?.get("tracks")?.as_array()?;
                let matches = |i: &usize| rows.get(*i).is_some_and(|r| r["fromId"] == id || r["toId"] == id);
                let mut linked = m.order.iter().copied().filter(matches);
                let first = linked.next();
                let pick = if self.space.selected == Some(id) {
                    m.order.iter().copied().skip_while(|&i| i != m.selected).skip(1).find(matches).or(first)
                } else if matches(&m.selected) {
                    Some(m.selected)
                } else {
                    first
                };
                if let Some(i) = pick {
                    m.select(i, None).then_some(())?;
                    self.page = m.cursor_row()?.0;
                }
            }
            self.space.selected = Some(id);
            self.space.aim = Some(id);
            self.playing = false;
            Some(())
        })()
        .is_some();
        function_result(
            "web::View::choose_object",
            || json!({"input":{"object_id":id,"view":self.pick},"output":{"track":self.model.as_ref().map(|m|m.selected),"cursor_tai_min":self.model.as_ref().map(|m|m.cursor)},"error":!ok}),
        );
        ok
    }

    pub fn scene_frame(&self) -> Option<&Frame> {
        let frame = self.space.frame.as_ref().filter(|f| self.moment().as_ref() == Some(&f.moment));
        function_result(
            "web::View::scene_frame",
            || json!({"input":{"revision":self.snapshot.as_ref().map(|s|s.scenario_revision),"frame":"ECEF"},"output":{"matched":frame.is_some(),"positions":frame.map(|f|f.points.len())},"error":false}),
        );
        frame
    }
}

impl View {
    pub fn layout(&self) -> String {
        let tree = if !self.space.windows.tree { "shut" } else { "" };
        let panel = if self.space.windows.inspector && self.model.is_some() { "inspecting" } else { "" };
        let expanded = if self.space.windows.expanded { "tall" } else { "" };
        let mut objects = String::new();
        let linked = self.endpoints();
        for (&id, (name, members)) in &self.space.groups {
            let active = self.space.group == Some(id);
            let title = escape(name);
            let (icon, tip) =
                if self.space.chains.contains(&id) { (glyph!("ui-link"), "筛选链路节点") } else { (glyph!("ui-stack"), "筛选星座成员") };
            let count = members.len();
            objects.push_str(&format!(r#"<button data-cmd="object" data-object="{id}" aria-pressed="{active}" title="{title} · {tip}，再次选择显示全部">{icon}<span>{title}</span><small>{count}</small></button>"#));
        }
        let group = self.space.group.and_then(|id| self.space.groups.get(&id));
        let list = match group {
            Some((_, members)) => members.iter().filter_map(|id| self.names.get_key_value(id)).collect::<Vec<_>>(),
            None => self.names.iter().take(4096).collect::<Vec<_>>(),
        };
        for (&id, name) in list {
            let mark = if self.space.satellites.contains(&id) { glyph!("satellite") } else { glyph!("ui-pin") };
            let active = self.space.selected == Some(id);
            let tied = linked.is_some_and(|pair| pair.contains(&id));
            let label = escape(name);
            let hidden = if self.space.hidden.contains(&id) { glyph!("eye-off") } else { "" };
            objects.push_str(&format!(r#"<button data-cmd="object" data-object="{id}" aria-pressed="{active}" data-linked="{tied}" title="{label} · 定位对象，再次选择切换关联轨">{mark}<span>{label}</span>{hidden}</button>"#));
        }
        let control = |cmd: &str, label: &str, icon: &str, pressed: bool| {
            format!(r#"<button data-cmd="{cmd}" aria-label="{label}" title="{label}" aria-pressed="{pressed}">{icon}</button>"#)
        };
        let tree_btn = control("tree", "工程对象", glyph!("ui-tree"), self.space.windows.tree);
        let report = if self.model.is_some() {
            control("inspector", "窗口与计算依据", glyph!("ui-report"), self.space.windows.inspector)
        } else {
            String::new()
        };
        let resize = control(
            "dock",
            if self.space.windows.expanded { "还原时间轴高度" } else { "展开时间轴" },
            glyph!("ui-height"),
            self.space.windows.expanded,
        );
        let maximized = if self.space.windows.maximized { "maximized" } else { "" };
        let maximize = control(
            "maximize",
            if self.space.windows.maximized { "还原工作区 (Esc)" } else { "最大化三维视图" },
            glyph!("maximize-2"),
            self.space.windows.maximized,
        );
        let mut camera_tools = String::new();
        for (id, _, action) in CAMERA_TOOLS {
            let (title, svg) = match action {
                CameraInput::Closer => ("拉近视点", glyph!("zoom-in")),
                CameraInput::Further => ("拉远视点", glyph!("zoom-out")),
                CameraInput::Home => ("重置视角 (Home)", glyph!("ui-fit")),
                _ => continue,
            };
            camera_tools.push_str(&format!(r#"<button data-cmd="{id}" title="{title}" aria-label="{title}">{svg}</button>"#));
        }
        let (header, board, detail) = (self.header(), self.board(), self.detail());
        let timeline =
            if board.is_empty() { String::new() } else { control("timeline", "时间轴", glyph!("ui-timeline"), self.space.windows.timeline) };
        let timeline_open = if self.space.windows.timeline && !board.is_empty() { "tracking" } else { "" };
        let close = glyph!("ui-close");
        let grip = |name: &str, cmd: &str, extra: &str| {
            format!(
                r#"<div class="titlebar"><div class="grip" tabindex="0" role="group" aria-label="移动{name}" title="拖动或按方向键移动，Home 复位">{name}</div>{extra}<button data-cmd="{cmd}" title="关闭{name}" aria-label="关闭{name}">{close}</button></div>"#
            )
        };
        let tree_title = grip("工程对象", "tree", &format!("<small>{}</small>", self.names.len() + self.space.groups.len()));
        let inspector_title = grip("窗口与计算依据", "inspector", "");
        let light_tools = self.light_tools();
        let timeline_title = grip("时间轴", "timeline", &resize);
        let count = self.names.len();
        let mut status = "";
        if group.is_some_and(|(_, ids)| ids.is_empty()) {
            status = "星座暂无成员";
        } else if count == 0 && self.space.groups.is_empty() {
            status = if self.scene["objectCount"].as_u64().is_some_and(|n| n > 4096) { "工程超过对象浏览上限" } else { "暂无对象" };
        }
        let html = format!(
            r#"<div class="work {tree} {panel} {expanded} {maximized} {timeline_open}">{header}
        <div class="world">
        <section id="stage" aria-label="三维地固视图">
        <div class="scene-tools">{tree_btn}{timeline}{report}{light_tools}<span>3D</span><span id="reference"></span><div class="readout"><code id="instant"></code><span id="frame-status"></span></div><div class="fill"></div>{maximize}</div>
        <div class="viewport"><canvas id="earth" tabindex="0" aria-label="地球三维视图，左键旋转，中键平移，右键上下拖动或滚轮缩放，Home 重置"></canvas><div id="anchors"></div></div>
        <div class="camera">{camera_tools}</div>
        </section>
        </div>
        <aside class="objects" data-float="tree">{tree_title}<div class="objlist">{objects}{status}</div><div id="coordinates"></div></aside>
        <aside class="inspector" data-float="inspector">{inspector_title}{detail}</aside>
        <div class="dock" data-float="timeline">{timeline_title}<div class="dock-body">{board}</div></div></div>"#
        );
        function_result(
            "web::View::layout",
            || json!({"input":{"objects":count,"maximized":self.space.windows.maximized,"expanded":self.space.windows.expanded,"inspector":self.space.windows.inspector,"timeline":self.model.is_some()},"output":{"bytes":html.len()}}),
        );
        html
    }

    pub fn navigate(&mut self, input: CameraInput) -> bool {
        let result = self.space.camera.navigate(input);
        let changed = result.as_ref().is_ok_and(|changed| *changed);
        if changed || (result.is_ok() && matches!(input, CameraInput::Aim { .. })) {
            self.space.aim = None;
        }
        function_result("web::View::navigate", || {
            json!({
                "input":{"action":format!("{input:?}"),"frame":"ECEF"},
                "output":{"changed":changed,"distance_km":self.space.camera.distance_km},"error":result.is_err()
            })
        });
        changed
    }

    pub fn camera_action(&mut self, cmd: &str) -> bool {
        let result = (|| {
            let action = match cmd {
                "focus" => {
                    let id = self.space.aim?;
                    CameraInput::Aim { relative_km: *self.scene_frame()?.points.get(&id)? }
                }
                _ => CAMERA_TOOLS.into_iter().find(|(key, ..)| *key == cmd)?.2,
            };
            Some(self.navigate(action))
        })();
        function_result("web::View::camera_action", || {
            json!({
                "input":{"focus":cmd=="focus","home":cmd=="ui.camera.home","frame":"ECEF"},
                "output":{"changed":result},"error":result.is_none()
            })
        });
        result.unwrap_or(false)
    }

    /// Map only exact positions. A line requires a reported full-source
    /// window at this cursor, with both endpoints visible to the camera.
    pub fn overlay(&self, globe: &EarthViewport) -> (String, String, usize) {
        let mut pins = String::new();
        let mut line = String::new();
        let mut info = String::new();
        let mut count = 0;
        let endpoints = self.endpoints();
        let id = self.space.selected.or_else(|| endpoints.map(|v| v[0]));
        let frame = self.scene_frame();
        if let Some(f) = frame {
            let chain = self.chains.contains_key(&self.pick);
            let links = if chain { self.chain_links() } else { Vec::new() };
            let mut positions = BTreeMap::new();
            for (&key, &p) in &f.points {
                let Some(name) = self.names.get(&key).map(|s| escape(s)) else { continue };
                if Some(key) == id {
                    info = format!(r#"<strong>{name}</strong><small>ECEF · km</small><code>X  {:.3}<br>Y  {:.3}<br>Z  {:.3}</code>"#, p.x, p.y, p.z);
                }
                let Some((x, y)) = globe.anchor(p) else { continue };
                positions.insert(key, (x * 100., y * 100.));
                let hot = Some(key) == id;
                let linked =
                    if chain { links.iter().any(|&(a, b, _)| a == key || b == key) } else { endpoints.is_some_and(|pair| pair.contains(&key)) };
                let sat = self.space.satellites.contains(&key);
                let icon = if sat { glyph!("satellite") } else { glyph!("ui-pin") };
                let phase = self
                    .light_display()
                    .filter(|d| u64::from(d.play.object_id) == key)
                    .and_then(|d| d.phase_label(f.moment.minutes))
                    .unwrap_or_default();
                let caption = if phase.is_empty() { name.clone() } else { format!("<b>{name}</b>{}", phase.trim_start_matches(" · ")) };
                // Keep projection anchors fixed. Only the label flips at the right edge.
                let inward = x > 0.7;
                pins.push_str(&format!(r#"<button class="pin" data-cmd="locate" data-object="{key}" aria-pressed="{hot}" data-linked="{linked}" data-orbit="{sat}" data-inward="{inward}" title="{name}{phase}" aria-label="{name}{phase}" style="left:{:.5}%;top:{:.5}%">{icon}<span>{caption}</span></button>"#,x*100.,y*100.));
                count += 1;
            }
            if chain {
                for (a, b, color) in links {
                    if let (Some((x, y)), Some((u, v))) = (positions.get(&a), positions.get(&b)) {
                        line.push_str(&format!(r#"<svg class="beam chain color{color}" preserveAspectRatio="none" viewBox="0 0 100 100"><line x1="{x}" y1="{y}" x2="{u}" y2="{v}" vector-effect="non-scaling-stroke"/></svg>"#));
                    }
                }
            } else if let (Some([a, b]), Some(m)) = (endpoints, self.model.as_ref())
                && m.shown(m.selected)
                && m.tracks.get(m.selected).is_some_and(|t| t.windows.iter().any(|w| w.start_minutes <= m.cursor && m.cursor < w.end_minutes))
                && let (Some((x, y)), Some((u, v))) = (positions.get(&a), positions.get(&b))
            {
                line = format!(
                    r#"<svg class="beam" preserveAspectRatio="none" viewBox="0 0 100 100"><line x1="{x}" y1="{y}" x2="{u}" y2="{v}" vector-effect="non-scaling-stroke"/></svg>"#
                );
            }
        }
        function_result(
            "web::View::overlay",
            || json!({"input":{"frame":"ECEF","object_id":id,"tai_min":frame.map(|f|f.moment.minutes)},"output":{"anchors":count,"link":!line.is_empty()},"error":false}),
        );
        (line + &pins, info, count)
    }
}
