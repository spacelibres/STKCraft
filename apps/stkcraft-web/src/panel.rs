//! All dynamic project strings pass through escape. IDs, inline positions
//! and CSS classes use validated numeric values only.
use crate::timeline::{Kind, Timeline, common};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_compute_api::timeline::{
    durations::{checked_difference, checked_gap_extrema, checked_interval_extrema, checked_schedule, checked_time_offset},
    transitions::{
        difference::SourcePair,
        offset::{TimeOffset, source_queries},
    },
};
use stkcraft_compute_api::{MAX_RESPONSE_BYTES, PROTOCOL_VERSION, Request, Snapshot, remote};
use stkcraft_trace::function_result;

// Only repository-owned literals are inlined. Runtime project data never
// enters an SVG or an attribute controlling a resource URL.
macro_rules! glyph {
    ($name:literal) => {
        include_str!(concat!("../../../assets/icons/", $name, ".svg"))
    };
}

#[path = "chain.rs"]
pub(crate) mod chain;
#[path = "difference.rs"]
mod difference;
#[path = "duration.rs"]
mod duration;
#[path = "event.rs"]
mod event;
#[path = "lanes.rs"]
mod lanes;
#[path = "lighting.rs"]
pub(crate) mod lighting;
#[path = "schedule.rs"]
mod schedule;
#[path = "workspace.rs"]
pub(crate) mod workspace;

pub(super) const PLAY: &str = glyph!("play");

#[derive(Default)]
pub struct View {
    pub(crate) light: Option<lighting::Display>,
    pub(crate) lighting_supported: bool,
    // A saved timeline and a Chain can share a name. Only the catalog position
    // chooses the command. Never infer it from names or response fields.
    pub(crate) chains: std::collections::BTreeMap<usize, stkcraft_scenario::chain::Chain>,
    pub(crate) route_options: chain::Options,
    pub(crate) route: Option<chain::Display>,
    pub(crate) space: workspace::Workspace,
    pub brand: bool,
    pub scene: Value,
    pub names: std::collections::BTreeMap<u64, String>,
    pub views: Vec<Value>,
    pub pick: usize,
    pub minimum: u64,
    pub snapshot: Option<Snapshot>,
    pub version: String,
    pub model: Option<Timeline>,
    pub duration: duration::Editor,
    pub(crate) schedule: Option<schedule::Schedule>,
    pub data: Value,
    pub bytes: Vec<u8>,
    pub digest: String,
    /// The accepted download and the pending job may have different operands.
    pub accepted: Option<Request>,
    pub pending: Option<remote::Recovery>,
    pub busy: bool,
    pub cancel: bool,
    pub status: String,
    pub failed: bool,
    pub page: usize,
    pub sequence: u64,
    pub streamed: bool,
    pub resynced: bool,
    pub playing: bool,
    pub dark: bool,
}

/// Escape only text nodes. Never interpolate returned text into attributes.
pub fn escape(text: &str) -> String {
    let v = text
        .chars()
        .take(256)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    function_result("web::escape", || json!({"input":{"bytes":text.len()},"output":{"bytes":v.len()}}));
    v
}

fn label(v: &Value) -> String {
    let s = escape(v.as_str().unwrap_or("—"));
    function_result("web::label", || json!({"input":{"text":v.is_string()},"output":{"bytes":s.len()}}));
    s
}
fn utc(v: &Value) -> String {
    let raw = v.as_str().unwrap_or("—");
    let clean = raw.replace(".000000000Z", "Z").replace('T', " ");
    function_result("web::utc", || json!({"input":{"scale":"UTC","bytes":raw.len()},"output":{"bytes":clean.len()}}));
    escape(&clean)
}

impl View {
    pub fn start(&mut self, refresh: bool, resume: bool) -> bool {
        let started = !self.busy && self.pending.is_some() == resume && !(refresh && resume);
        if started {
            // Commit data and its provenance together, only after a checked reply.
            self.playing = false;
            self.busy = true;
            self.cancel = false;
            self.failed = false;
            self.status = if refresh {
                "正在读取场景…"
            } else if resume {
                "正在核对原任务…"
            } else {
                "正在核对输入并提交计算…"
            }
            .into();
        }
        function_result("web::View::start", || json!({"input":{"refresh":refresh,"resume":resume},"output":{"started":started},"error":!started}));
        started
    }

    /// The default run remains a full calculation. Only an explicit
    /// indexed run may add the frozen fields accepted by the server.
    pub fn compute_params(&self, schema: &Value, indexed: Option<serde_json::Map<String, Value>>) -> Option<Value> {
        let requested = indexed.is_some();
        let result = (|| {
            let view = self.views.get(self.pick)?;
            if let Some(c) = self.chains.get(&self.pick) {
                if requested || self.minimum != 0 {
                    return None;
                }
                let params = self.route_options.request(&c.name)?;
                let properties = schema.get("properties")?;
                for (key, value) in params.as_object()? {
                    if properties.get(key)?.get("type")? != if value.is_boolean() { "boolean" } else { "string" } {
                        return None;
                    }
                }
                return Some(params);
            }
            let mut params = json!({"name":view.get("name")?.as_str()?});
            if self.minimum > 0 {
                let (anchor, n) = common(view)?;
                if self.minimum < 2 || self.minimum > n as u64 {
                    return None;
                }
                params["anchorId"] = json!(anchor);
                params["minimumObjects"] = json!(self.minimum);
            }
            let properties = schema.get("properties");
            if properties.and_then(|p| p.pointer("/includeTransitions/type")).is_some_and(|v| v == "boolean") {
                params["includeTransitions"] = json!(true);
                if properties.and_then(|p| p.pointer("/includeGapExtrema/type")).is_some_and(|v| v == "boolean") {
                    params["includeGapExtrema"] = json!(true);
                }
                if properties.and_then(|p| p.pointer("/includeIntervalExtrema/type")).is_some_and(|v| v == "boolean") {
                    params["includeIntervalExtrema"] = json!(true);
                }
            }
            if let Some(fields) = indexed {
                if fields.is_empty() {
                    return None;
                }
                for (key, value) in fields {
                    let ty = match key.as_str() {
                        "firstIntervals" | "lastIntervals" | "leftSource" | "rightSource" | "offsetSource" => "integer",
                        "expectedSourceSetSha256" | "timeOffsetNs" => "string",
                        "minimumDurationNs" | "maximumDurationNs" | "keepGapsAtLeastNs" | "keepGapsAtMostNs" => "string",
                        _ => return None,
                    };
                    if properties?.get(&key)?.get("type")? != ty {
                        return None;
                    }
                    params[key] = value;
                }
                duration::Choice::checked(&params)?;
                let (pair, offset) = source_queries(&params).ok()?;
                // Frozen jobs must not silently omit an active schedule.
                if offset.is_some() != self.schedule.is_some() {
                    return None;
                }
                if let Some(query) = offset {
                    let s = &self.schedule.as_ref()?.data;
                    if params.get("includeTransitions")? != true
                        || query != TimeOffset::new(s.source, s.offset, &s.source_set)?
                        || self.accepted.as_ref().map(|r| &r.expected) != self.snapshot.as_ref()
                    {
                        return None;
                    }
                }
                if pair.is_some() {
                    let pair = self.model.as_ref()?.pair.as_ref()?;
                    if params.get("includeTransitions")? != true
                        || params.get("leftSource")? != pair.left
                        || params.get("rightSource")? != pair.right
                        || params.get("expectedSourceSetSha256")? != &pair.source_set
                        || self.accepted.as_ref().map(|r| &r.expected) != self.snapshot.as_ref()
                    {
                        return None;
                    }
                }
            }
            Some(params)
        })();
        function_result("web::View::compute_params", || {
            json!({
                "input":{"view_index":self.pick,"minimum":self.minimum,"indexed":requested,"pair":self.model.as_ref().and_then(|m|m.pair.as_ref()).map(|p|&p.digest)},
                "output":{"gap_extrema":result.as_ref().and_then(|p|p.get("includeGapExtrema")),"extrema":result.as_ref().and_then(|p|p.get("includeIntervalExtrema")),"transitions":result.as_ref().and_then(|p|p.get("includeTransitions")),"ready":result.is_some(),"grouped":result.as_ref().is_some_and(|p|p.get("keepGapsAtLeastNs").is_some()||p.get("keepGapsAtMostNs").is_some())},"error":result.is_none()
            })
        });
        result
    }

    pub fn publish(&mut self, request: &Request, data: Value, notice: Option<u64>, resynced: bool) -> Result<(), remote::EncodeError> {
        use remote::EncodeError::Protocol;
        let has_gaps = data.pointer("/intervalReport/gapExtrema").is_some();
        let has_extrema = data.pointer("/intervalReport/intervalExtrema").is_some();
        let has_pair = data.pointer("/intervalReport/difference").is_some();
        let has_offset = data.pointer("/intervalReport/fixedTimeOffset").is_some();
        let offset_requested = request.params.get("offsetSource").is_some() || request.params.get("timeOffsetNs").is_some();
        let has_ordinal = data.pointer("/intervalReport/ordinalSelection").is_some();
        let has_grouping = data.pointer("/intervalReport/gapGrouping").is_some();
        let result = (|| {
            if request.method == "report.preview" {
                return self.accept_lighting(request, &data).then_some(()).ok_or(Protocol);
            }
            let view = self.views.get(self.pick).ok_or(Protocol)?;
            let params = &request.params;
            let minimum = (self.minimum > 0).then_some(self.minimum);
            let include = params.get("includeTransitions").map_or(Some(false), Value::as_bool).ok_or(Protocol)?;
            if self.pending.as_ref().is_some_and(|job| {
                let current = job.request();
                current.request_id != request.request_id
                    || current.params != request.params
                    || current.expected != request.expected
                    || current.method != request.method
                    || current.protocol_version != request.protocol_version
            }) || request.method != self.compute_method()
                || request.protocol_version != PROTOCOL_VERSION
                || Some(&request.expected) != self.snapshot.as_ref()
                || params.get("name") != view.get("name")
                || include != data.pointer("/intervalReport/transitions").is_some()
                || match minimum {
                    Some(n) => {
                        params.get("minimumObjects").and_then(Value::as_u64) != Some(n)
                            || params.get("anchorId").and_then(Value::as_u64) != Some(common(view).ok_or(Protocol)?.0)
                    }
                    None => params.get("anchorId").is_some() || params.get("minimumObjects").is_some(),
                }
            {
                return Err(Protocol);
            }
            // Both projections share one canonical source set. Reject missing or
            // unsolicited indexes before touching the displayed view or download.
            let (pair, offset) = source_queries(params).map_err(|_| Protocol)?;
            if offset.is_some() != has_offset
                || pair.is_some() != has_pair
                || params.get("includeIntervalExtrema").map_or(Some(false), Value::as_bool) != Some(has_extrema)
                || params.get("includeGapExtrema").map_or(Some(false), Value::as_bool) != Some(has_gaps)
                || (has_offset || has_pair || has_extrema || has_gaps) && !include
            {
                return Err(Protocol);
            }
            let mut model = Timeline::parse(&data, view, &self.scene, &request.expected, minimum).ok_or(Protocol)?;
            let route = match self.chains.get(&self.pick) {
                Some(c) => Some(self.route_options.checked(c, params, &data, self.route.as_ref()).ok_or(Protocol)?),
                None if data.get("chain").is_some() => return Err(Protocol),
                None => None,
            };
            // The parent lanes remain complete. Never accept a selection
            // from another query, even if both requests share the same view.
            let applied = duration::Choice::checked(params).ok_or(Protocol)?;
            let report = data.get("intervalReport").ok_or(Protocol)?;
            let digest = report.get("sourceSetSha256").and_then(Value::as_str).ok_or(Protocol)?;
            let co = report.pointer("/coincidence/contextSha256").and_then(Value::as_str);
            let selected = report.get("durationSelection");
            if let Some(filter) = applied.duration {
                let expected = model.transitions.duration_selection(filter, digest, co).ok_or(Protocol)?;
                if selected != Some(&expected) {
                    return Err(Protocol);
                }
            } else if selected.is_some() {
                return Err(Protocol);
            }
            if let Some(limit) = applied.limit {
                let expected = model.transitions.ordinal_selection(limit, applied.duration, digest, co).ok_or(Protocol)?;
                if report.get("ordinalSelection") != Some(&expected) {
                    return Err(Protocol);
                }
            } else if has_ordinal {
                return Err(Protocol);
            }
            if let Some(rule) = applied.gap {
                // Reconstruct from validated full lanes, binding even filters
                // which happen to leave all members and boundaries unchanged.
                let expected = model.transitions.gap_grouping(rule, applied.duration, applied.limit, digest, co).ok_or(Protocol)?;
                if report.get("gapGrouping") != Some(&expected) {
                    return Err(Protocol);
                }
            } else if has_grouping {
                return Err(Protocol);
            }
            let bytes = remote::encode(&data, MAX_RESPONSE_BYTES)?;
            let digest = format!("{:x}", Sha256::digest(&bytes));
            // Replay the requested order and full index before committing any
            // UI or download state. A matching self-reported hash cannot do this.
            // Pair and schedule replay also check every declared complete lane.
            if has_extrema && !has_pair && !has_offset {
                checked_interval_extrema(&bytes, &digest, params).ok_or(Protocol)?;
            } else if has_gaps && !has_pair && !has_offset {
                checked_gap_extrema(&bytes, &digest, params).ok_or(Protocol)?;
            }
            let ready = if has_pair {
                let index = checked_difference(&bytes, &digest, params).ok_or(Protocol)?;
                model.set_pair(Some(&index), applied.duration, applied.limit, applied.gap)
            } else {
                model.project_duration(applied.duration, applied.limit, applied.gap)
            };
            if !ready {
                return Err(Protocol);
            }
            let schedule = if has_offset {
                let index = checked_schedule(&bytes, &digest, params).ok_or(Protocol)?;
                Some(schedule::Schedule::bind(&model, index).ok_or(Protocol)?)
            } else {
                None
            };
            // Recalculating a filter must not rewind the shared scene clock.
            if let Some(old) = &self.model {
                model.seek(old.cursor, old.zoom);
                if old.selected < model.tracks.len() {
                    model.selected = old.selected;
                }
            }
            if let Some(solo) = self.light_display().and_then(|d| d.solo) {
                model.seek(solo.cursor, solo.zoom);
            }
            let page = model.cursor_row().ok_or(Protocol)?.0;
            let mut light = self.light.take();
            if let Some(d) = light.as_mut() {
                d.solo = None;
            }
            self.clear();
            self.light = light;
            self.route = route;
            self.schedule = schedule;
            self.duration.applied = applied;
            self.page = page;
            self.digest = digest;
            self.accepted = Some(request.clone());
            self.data = data;
            self.model = Some(model);
            self.space.selected = self.endpoints().map(|ids| ids[0]);
            self.bytes = bytes;
            self.sequence = notice.unwrap_or_default();
            self.streamed = notice.is_some();
            self.resynced = resynced;
            self.status.clear();
            Ok(())
        })();
        function_result("web::View::publish", || {
            json!({
                "input":{"request_id":request.request_id,"revision":request.expected.scenario_revision,"minimum":self.minimum,"notice":notice,"resynced":resynced,
                    "gap_extrema":has_gaps,"extrema_index":has_extrema,"offset_index":has_offset,"offset_request":offset_requested,"difference":has_pair,"group_index":has_grouping,"group_request":request.params.get("keepGapsAtLeastNs").is_some()||request.params.get("keepGapsAtMostNs").is_some(),"ordinal_index":has_ordinal,"duration_filter":request.params.get("minimumDurationNs").is_some()||request.params.get("maximumDurationNs").is_some()},
                "output":{"published":result.is_ok(),"display_bytes":self.bytes.len()},"error":result.is_err()
            })
        });
        result
    }

    /// Name the immutable response, independently of local edits and project strings.
    pub fn download_name(&self) -> Option<String> {
        let valid = !self.bytes.is_empty()
            && self.bytes.len() <= MAX_RESPONSE_BYTES
            && self.digest.len() == 64
            && self.accepted.as_ref().is_some_and(|r| {
                if self.snapshot.as_ref() != Some(&r.expected)
                    || r.method != self.compute_method()
                    || self.views.get(self.pick) != self.data.get("view")
                {
                    return false;
                }
                let Ok((pair, offset)) = source_queries(&r.params) else { return false };
                let gaps = self.data.pointer("/intervalReport/gapExtrema").is_some();
                let extrema = self.data.pointer("/intervalReport/intervalExtrema").is_some();
                if r.params.get("includeIntervalExtrema").map_or(Some(false), Value::as_bool) != Some(extrema)
                    || r.params.get("includeGapExtrema").map_or(Some(false), Value::as_bool) != Some(gaps)
                    || offset.is_some() != self.data.pointer("/intervalReport/fixedTimeOffset").is_some()
                    || pair.is_some() != self.data.pointer("/intervalReport/difference").is_some()
                {
                    return false;
                }
                // checked_time_offset verifies both projections in a combined response.
                if offset.is_some() {
                    checked_time_offset(&self.bytes, &self.digest, &r.params).is_some()
                } else if pair.is_some() {
                    checked_difference(&self.bytes, &self.digest, &r.params).is_some()
                } else if extrema {
                    checked_interval_extrema(&self.bytes, &self.digest, &r.params).is_some()
                } else if gaps {
                    checked_gap_extrema(&self.bytes, &self.digest, &r.params).is_some()
                } else {
                    format!("{:x}", Sha256::digest(&self.bytes)) == self.digest
                }
            });
        let name = valid.then(|| format!("timeline-{}.json", self.digest));
        function_result("web::View::download_name", || {
            json!({
                "input":{"bytes":self.bytes.len(),"request":self.accepted.as_ref().map(|r|r.request_id),"sha256":valid.then_some(&self.digest)},
                "output":{"name":name},"error":!valid
            })
        });
        name
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub fn interval_download(&self) -> Option<(String, String)> {
        let result = (|| {
            // Reject an old solution after a session, scenario or view change.
            self.download_name()?;
            let model = self.model.as_ref()?;
            let text = model.selected_intervals()?;
            let name = format!("intervals-{:x}.int", Sha256::digest(text.as_bytes()));
            Some((name, text))
        })();
        function_result("web::View::interval_download", || {
            json!({
                "input":{"model":self.model.is_some(),"source":"timeline","unit":"UTCG"},
                "output":{"bytes":result.as_ref().map(|(_,s)|s.len())},"error":result.is_none()
            })
        });
        result
    }

    pub fn clear(&mut self) {
        self.route = None;
        self.light = None;
        self.space.paused_minutes = None;
        self.model = None;
        self.space.selected = None;
        self.space.frame = None;
        self.space.aim = None;
        self.space.windows.inspector = false;
        self.duration = duration::Editor::default();
        self.schedule = None;
        self.bytes = Vec::new();
        self.data = Value::Null;
        self.playing = false;
        self.page = 0;
        self.digest.clear();
        self.accepted = None;
        self.sequence = 0;
        self.streamed = false;
        self.resynced = false;
        function_result(
            "web::View::clear",
            || json!({"input":{"pick":self.pick},"output":{"has_timeline":self.model.is_some(),"retained":self.accepted.is_some(),"filtered":!self.duration.applied.fields.is_empty()}}),
        );
    }

    pub fn header(&self) -> String {
        let lock = if self.busy || self.pending.is_some() { "disabled" } else { "" };
        let mode = if self.dark { "浅色" } else { "深色" };
        let mark = if self.brand { r#"<img src="/icon-white.svg" width="38" height="38" alt="spacelibre">"# } else { "" };
        let mut options = String::new();
        for (i, v) in self.views.iter().enumerate() {
            let selected = if i == self.pick { "selected" } else { "" };
            let prefix = if self.chains.contains_key(&i) { "链路 · " } else { "" };
            options.push_str(&format!(r#"<option value="{i}" {selected}>{prefix}{}</option>"#, label(&v["name"])));
        }
        let connected = if self.snapshot.is_some() && !self.failed { "connected" } else { "" };
        let state = if self.snapshot.is_some() { "只读会话" } else { "未连接" };
        let (command, tip, icon, disabled) = if self.pending.is_some() && !self.busy {
            ("resume", "重连并取回", glyph!("ui-link"), "")
        } else if self.busy && self.pending.is_some() {
            ("cancel", "取消计算", glyph!("ui-stop"), "")
        } else if self.views.is_empty() || self.busy {
            ("compute", "计算窗口", glyph!("ui-compute"), "disabled")
        } else if self.model.is_some() {
            ("compute", "重新计算", glyph!("ui-compute"), "")
        } else {
            ("compute", "计算窗口", glyph!("ui-compute"), "")
        };
        let action = format!(r#"<button class="primary" data-cmd="{command}" title="{tip}" aria-label="{tip}" {disabled}>{icon}</button>"#);
        let theme = if self.dark { glyph!("sun") } else { glyph!("moon") };
        let reload = glyph!("ui-refresh");
        let mut compare = String::new();
        if !self.chains.contains_key(&self.pick)
            && let Some((_, n)) = self.views.get(self.pick).and_then(common)
        {
            compare = format!(r#"<select id="minimum" aria-label="同时可见条件" {lock}><option value="0">仅按轨道</option>"#);
            for count in 2..=n {
                let sel = if self.minimum == count as u64 { "selected" } else { "" };
                compare.push_str(&format!(r#"<option value="{count}" {sel}>至少 {count} 个对象同时可见</option>"#));
            }
            compare.push_str("</select>");
        }
        let name = label(&self.scene["name"]);
        let dates = if self.snapshot.is_some() {
            format!("{} &nbsp; → &nbsp; {} &nbsp; UTC", utc(&self.scene["startUtc"]), utc(&self.scene["stopUtc"]))
        } else {
            String::new()
        };
        let refresh = lock;
        let status = escape(&self.status);
        let error = if self.failed { "error" } else { "" };
        let controls = if self.views.is_empty() {
            if self.pending.is_some() { action } else { String::new() }
        } else {
            format!(r#"<div class="controls"><select aria-label="已保存时间轴与链路" id="view" {lock}>{options}</select>{compare}{action}</div>"#)
        };
        let output = format!(
            r#"<header><div class="wrap nav">{mark}<strong>STKCraft</strong><span class="crumb" title="{dates}">{name}</span>
        <div class="orbit"></div>{controls}<div class="connection {connected}">{state}</div><button data-cmd="theme" aria-label="切换至{mode}" title="切换至{mode}">{theme}</button>
        <button data-cmd="refresh" {refresh} aria-label="刷新会话" title="刷新会话">{reload}</button></div></header>
        <div role="status" class="wrap notice {error}">{status}</div>"#
        );
        function_result("web::View::header", || json!({"input":{"views":self.views.len(),"busy":self.busy},"output":{"bytes":output.len()}}));
        output
    }

    pub fn board(&self) -> String {
        if let Some(clock) = self.light_display().and_then(|d| d.solo) {
            let out = self.solo_board(clock);
            function_result("web::View::board", || json!({"input":{"has_model":false,"lighting":true},"output":{"bytes":out.len()}}));
            return out;
        }
        let Some(m) = &self.model else {
            let mut out = String::new();
            if let Some(rows) = self.views.get(self.pick).and_then(|v| v["tracks"].as_array()).filter(|a| !a.is_empty() && a.len() <= 8) {
                let name = |value: &Value| {
                    value.as_u64().map(|id| self.names.get(&id).map(|v| escape(v)).unwrap_or_else(|| format!("#{id}"))).unwrap_or_default()
                };
                out.push_str(r#"<section class="wrap board preview"><div class="bar">已保存的轨道<small>尚无计算结果</small></div>"#);
                out.push_str(&self.chain_controls());
                for (i, t) in rows.iter().enumerate() {
                    let color = t["swatch"].as_u64().filter(|v| *v < 8).unwrap_or(0);
                    let (from, to) = (name(&t["fromId"]), name(&t["toId"]));
                    let (mark, tip) = lanes::mask(
                        t.get("filters")
                            .filter(|v| v.is_object())
                            .and_then(|v| <stkcraft_scenario::timeline::TrackFilters as serde::Deserialize>::deserialize(v).ok())
                            .as_ref(),
                    );
                    let mode = if t["visible"] == false { "隐藏" } else { "显示" };
                    out.push_str(&format!(r#"<div class="row color{color}"><div class="head" tabindex="0" title="{tip}" aria-label="第 {} 轨 · {tip}"><b>{:02}</b><span>{from} → {to}</span>{mark}<small>{mode}</small></div><div class="lane"></div></div>"#,i+1,i+1));
                }
                out.push_str("</section>");
            }
            function_result("web::View::board", || json!({"input":{"has_model":false},"output":{"empty":out.is_empty()}}));
            return out;
        };
        let width = m.span();
        let total = (0..m.tracks.len()).filter_map(|i| m.windows(i)).map(<[_]>::len).sum::<usize>();
        let selected = !self.duration.applied.fields.is_empty();
        let caption = if selected { "逐轨筛选 · 含隐藏轨" } else { "统计含隐藏轨" };
        let mut compare = String::new();
        let mut duration = String::new();
        for (offset, lane) in m.derived.iter().enumerate() {
            let Some((windows, _, ns)) = m.series(m.tracks.len() + offset) else { continue };
            let n = windows.len();
            match lane.kind {
                Kind::Any => duration = format!("{:.2}", ns as f64 / 60e9),
                Kind::All if self.minimum == 0 => compare = format!("所有轨道同时可见　{n} 段"),
                Kind::Coincidence { minimum, .. } => compare = format!("至少 {minimum} 个对象同时可见　{n} 段"),
                _ => {}
            }
        }
        let chain = self.route.is_some();
        let (filter, editor) = if chain { Default::default() } else { self.duration.controls() };
        let routing = self.chain_controls();
        let (toggle, comparison) = if chain { Default::default() } else { self.pair_controls(m) };
        let (schedule_button, schedule_bar) = if chain { Default::default() } else { self.schedule_controls(m) };
        let zoom = 1u32.checked_shl(m.zoom.into()).unwrap_or(1);
        let derived = m.selected >= m.tracks.len();
        let up = if derived || m.order.first() == Some(&m.selected) { "disabled" } else { "" };
        let down = if derived || m.order.last() == Some(&m.selected) { "disabled" } else { "" };
        let layout = if m.compact { "compact" } else { "" };
        let density = if m.compact { "展开" } else { "紧凑" };
        let (play, play_tip) = if self.playing { (glyph!("pause"), "暂停预览") } else { (PLAY, "播放预览") };
        let (home, previous, next) = (glyph!("ui-reset"), glyph!("ui-prev-edge"), glyph!("ui-next-edge"));
        let (up_icon, down_icon, density_icon) = (glyph!("ui-up"), glyph!("ui-down"), glyph!("ui-height"));
        let (zoom_out, zoom_in, fit) = (glyph!("zoom-out"), glyph!("zoom-in"), glyph!("ui-fit"));
        let solo_icon = glyph!("ui-solo");
        let mut out = format!(
            r#"<section class="wrap board {layout}">
        <div class="bar"><div class="player">
        <button data-cmd="home" aria-label="回到起点" title="回到起点">{home}</button><button data-cmd="previous" aria-label="上一窗口" title="上一窗口">{previous}</button>
        <button id="play" data-cmd="play" class="play" aria-label="{play_tip}" title="{play_tip} · 同步三维视图">{play}</button>
        <button data-cmd="next" aria-label="下一窗口" title="下一窗口">{next}</button>
        <strong id="time">{:.4}</strong><small>TAI min</small></div>
        {routing}<div class="tools">{filter}{toggle}{schedule_button}
        <button data-cmd="up" aria-label="上移所选轨道" title="上移所选轨道" {up}>{up_icon}</button>
        <button data-cmd="down" aria-label="下移所选轨道" title="下移所选轨道" {down}>{down_icon}</button>
        <button data-cmd="compact" title="{density}轨道" aria-label="{density}轨道">{density_icon}</button>
        <button data-cmd="out" title="缩小" aria-label="缩小">{zoom_out}</button><code>{zoom}×</code><button data-cmd="in" title="放大" aria-label="放大">{zoom_in}</button>
        <button data-cmd="fit" aria-label="全览" title="全览">{fit}</button></div></div>{editor}{comparison}{schedule_bar}
        <div class="ruler"><div class="head">轨道<span>距历元 / min</span></div><div class="scale" data-cmd="seek">"#,
            m.cursor
        );
        for k in 0..=8 {
            let t = m.left + width * f64::from(k) / 8.;
            let number = if width > 8. && (t - t.round()).abs() < 1e-7 { format!("{t:.0}") } else { format!("{t:.3}") };
            out.push_str(&format!(r#"<span style="left:{}%">{number}</span>"#, f64::from(k) * 12.5));
        }
        out.push_str("</div></div><div class=\"tracks-scroll\"><div class=\"lanes\">");
        self.light_rows(&mut out, m.left, width, m.cursor);
        // The dock can initially show only a few rows. Put the requested
        // end-to-end result above its individual connections.
        if let Some(route) = &self.route {
            route.lanes(&mut out, m);
        }
        for &i in &m.order {
            let Some(t) = m.tracks.get(i) else { continue };
            let selected = if i == m.selected { "chosen" } else { "" };
            let on = m.shown(i);
            let hidden = if on { "" } else { "hidden" };
            let solo = if m.solo == Some(i) { "active" } else { "" };
            let number = i + 1;
            let swatch = m.colors.get(i).copied().unwrap_or(0);
            let visible = m.visible.get(i) == Some(&true);
            let isolated = m.solo == Some(i);
            let eye = if visible { glyph!("eye") } else { glyph!("eye-off") };
            let text = format!("{} → {}", escape(&t.from), escape(&t.to));
            let (mark, tip) = lanes::mask(Some(&t.filters));
            let Some((windows, original, ns)) = m.series(i) else { continue };
            let count = windows.len();
            let pressed = i == m.selected;
            out.push_str(&format!(
                r#"<div class="row {selected} {hidden} color{swatch}">
            <div class="head"><button class="track" data-cmd="select" data-track="{i}" aria-pressed="{pressed}" title="第 {number} 轨 · {tip} · {count}/{original} 段 · {ns} ns"><b>{number:02}</b><span>{text}</span>{mark}<span class="sr">{tip}</span></button>
            <button data-cmd="show" aria-pressed="{visible}" aria-label="显示或隐藏第 {number} 轨" data-track="{i}" title="显示或隐藏第 {number} 轨">{eye}</button>
            <button data-cmd="solo" aria-pressed="{isolated}" aria-label="独显第 {number} 轨" data-track="{i}" title="独显第 {number} 轨" class="{solo}">{solo_icon}</button></div>
            <div class="lane" data-cmd="seek" data-track="{i}">"#
            ));
            if on {
                lanes::clips(&mut out, i, windows, original, m.left, width, m.groups(i));
            }
            out.push_str("</div></div>");
        }
        if let Some(s) = &self.schedule
            && m.solo.is_none()
        {
            s.lane(&mut out, m, width, self.busy || self.pending.is_some());
        }
        if let Some(route) = &self.route {
            let r = route.playback.route();
            duration = format!("{:.2}", r.coverage.any.total_seconds / 60.);
            compare = format!("{} 次连续切换", r.handovers);
        } else {
            lanes::results(&mut out, m, width);
        }
        let coverage = if chain { "完整链路" } else { "可见并集" };
        let ratio = (m.cursor - m.left) / width;
        out.push_str(&format!(
            r#"<div class="guide"><i id="line" style="left:{:.7}%"></i></div></div></div>
        <div class="scrub"><span>浏览时段</span><input id="position" type="range" min="0" max="1000000" value="{:.0}" aria-label="移动时间游标"></div>
        <div class="totals"><span>{} 条轨道　<b>{total}</b> 个窗口</span><span>{coverage}　<b>{duration}</b> min</span><span>{compare}</span>
        <span class="caption">{caption}</span></div></section>"#,
            ratio * 100.,
            (m.cursor - m.start) / (m.stop - m.start) * 1e6,
            m.tracks.len()
        ));
        function_result(
            "web::View::board",
            || json!({"input":{"tracks":m.tracks.len(),"windows":total,"filtered":selected,"grouped":self.duration.applied.gap.is_some(),"paired":m.pair.is_some(),"result_rows":m.derived.len(),"time_scale":"TAI"},"output":{"bytes":out.len()}}),
        );
        out
    }

    pub fn detail(&self) -> String {
        let Some(m) = &self.model else {
            function_result("web::View::detail", || json!({"input":{"has_model":false},"output":{"empty":true}}));
            return String::new();
        };
        let r = &self.data["intervalReport"];
        let (prev, next, download) = (glyph!("ui-previous"), glyph!("ui-next"), glyph!("download"));
        let mut out = String::from("<section class=\"wrap detail\">");
        if let (Some((windows, original, total)), Some((name, hint))) = (m.series(m.selected), lanes::heading(m)) {
            let n = windows.len();
            let int_disabled = if (1..=stkcraft_formats::stk_int::MAX_ROWS).contains(&n) { "" } else { "disabled" };
            let count = if !self.duration.applied.fields.is_empty() { format!("{n}/{original}") } else { n.to_string() };
            let page = self.page.min(n.saturating_sub(1) / 6);
            let back = if page > 0 { "" } else { "disabled" };
            let forward = if (page + 1) * 6 < n { "" } else { "disabled" };
            let seconds = total as f64 / 1e9;
            let mut tip = format!("当前列表 · {total} ns");
            if let Some(s) = m.interval_summary(m.selected) {
                tip.push_str(&format!("&#10;完整列表 · {} 段 · TAI / ns", s.count));
                if let Some(e) = s.extrema {
                    tip.push_str(&format!(
                        "&#10;区间跨度 · {}&#10;起点相对历元 · {}&#10;终点相对历元 · {}&#10;时长 · {}&#10;内部间隙合计 · {}&#10;最长 #{} · {}&#10;最短 #{} · {}",
                        e.span.width_ns,
                        e.span.start_ns,
                        e.span.stop_ns,
                        s.total_ns,
                        e.interior_gap_ns,
                        e.longest.number,
                        e.longest.span.width_ns,
                        e.shortest.number,
                        e.shortest.span.width_ns
                    ));
                }
            }
            if let Some(e) = m.gap_summary(m.selected).and_then(|s| s.extrema) {
                for (key, gap) in [("最长间隙", e.longest), ("最短间隙", e.shortest)] {
                    tip.push_str(&format!("&#10;{key} #{}–{} · {}", gap.before, gap.after, gap.span.width_ns));
                }
            }
            let grouped = m.groups(m.selected);
            let summary=grouped.map(|set|{
                let icon=glyph!("ui-gap-large");
                let ns=set.bridged_ns;
                format!(r#"<div class="group-summary"><strong title="分组数">G × {}</strong><span title="组内间隔合计 · {ns} ns · TAI" aria-label="组内间隔合计 {ns} 纳秒">{icon}{:.3} s</span></div>"#,set.groups.len(),ns as f64 / 1e9)
            }).unwrap_or_default();
            out.push_str(&format!(
                r#"<article class="windows"><div class="subhead"><h2 title="{hint}">{name}</h2><small title="{tip}" aria-label="{tip}">{count} 段 · {seconds:.3} s</small>
            <button data-cmd="intervals" {int_disabled} title="下载当前图层筛选后的全部 {n} 段 · UTCG .int" aria-label="下载当前图层时段文件">{download}</button><button data-cmd="back" {back} title="上一页" aria-label="上一页">{prev}</button><button data-cmd="forward" {forward} title="下一页" aria-label="下一页">{next}</button></div>
            {summary}<table><thead><tr><th>窗口</th><th>开始 / min</th><th>结束 / min</th><th>时长 / s</th></tr></thead><tbody>"#
            ));
            if n == 0 {
                let why = if original > 0 { "无符合时长的区间" } else { "此时段内无匹配区间" };
                out.push_str(&format!(r#"<tr><td class="empty" colspan="4">{why}</td></tr>"#));
            }
            let current = m.cursor_row().and_then(|(_, n)| n);
            for w in windows.iter().skip(page * 6).take(6) {
                let j = w.index;
                let active = if current == Some(j) { "current" } else { "" };
                let tag=grouped.and_then(|set| {
                    let number=j+1;
                    let id=set.groups.partition_point(|g|g.numbers.last().is_some_and(|n|*n<number));
                    let g=set.groups.get(id)?;
                    let (lo,hi)=g.numbers.first().zip(g.numbers.last())?;
                    let title=format!("G{} · #{lo} – #{hi} · 所选 {} ns · 组内间隔 {} ns · 跳至首段中点",id+1,g.selected_ns,g.bridged_ns);
                    Some(format!(r#"<button class="group-badge" data-cmd="group" data-track="{}" data-index="{j}" data-group="{id}" title="{title}" aria-label="{title}">G{}</button>"#,m.selected,id+1))
                }).unwrap_or_default();
                out.push_str(&format!(r#"<tr class="{active}" data-cmd="clip" data-track="{}" data-index="{j}"><td><button title="定位窗口" aria-label="定位第 {} 段">{:02}</button>{tag}</td><td>{:.5}</td><td>{:.5}</td><td>{:.3}</td></tr>"#,
                m.selected,j+1,j+1,w.start_minutes,w.end_minutes,w.duration_ns as f64/1e9));
            }
            out.push_str("</tbody></table>");
            out.push_str(&event::detail(m, page));
            out.push_str("</article>");
        }
        let mut predicted = false;
        let mut used = false;
        if let Some(rows) = self.data["tracks"].as_array() {
            for row in rows {
                let daily = &row["stateContext"]["dailyEop"];
                used |= daily["used"] == true;
                predicted |= daily["ut1Predicted"] == true || daily["polarPredicted"] == true;
            }
        }
        let eop = if predicted {
            "日表 · 含预测值"
        } else if used {
            "日表 · 已使用"
        } else {
            "详见逐轨来源"
        };
        let status = if predicted { "warn" } else { "" };
        let revision = self.snapshot.as_ref().map(|s| format!("　/　修订 {}", s.scenario_revision)).unwrap_or_default();
        let version = escape(&self.version);
        let transport = if self.snapshot.is_none() {
            "离线重放".to_string()
        } else if self.streamed {
            format!("WSS · 序号 {}", self.sequence)
        } else if self.resynced {
            "HTTPS 重同步".to_string()
        } else {
            "HTTPS 轮询".to_string()
        };
        let indexed = if (!self.duration.applied.fields.is_empty() || m.pair.is_some() || self.schedule.is_some())
            && !self.duration.open
            && self.snapshot.is_some()
        {
            let tip = if self.schedule.is_some() {
                "按已应用的偏移、来源与筛选重新计算排程索引"
            } else if m.pair.is_some() {
                "按当前 A、B 来源和筛选条件重新计算并生成索引"
            } else {
                "按当前筛选重新计算并生成索引"
            };
            let disabled = if self.busy || self.pending.is_some() { "disabled" } else { "" };
            let icon = glyph!("ui-compute");
            format!(r#"<button data-cmd="indexed" {disabled} aria-label="{tip}" title="{tip}，保留完整轨道">{icon}</button>"#)
        } else {
            String::new()
        };
        let scope = if r.get("gapGrouping").is_some() {
            "含后台分组索引"
        } else if r.get("ordinalSelection").is_some() {
            "含后台首尾索引"
        } else if r.get("durationSelection").is_some() {
            "含后台时长索引"
        } else {
            "无筛选索引"
        };
        let scope = if let Some(s) = r.get("fixedTimeOffset") {
            format!("{scope} · 原始排程 #{} · {} ns", s["offsetSource"], s["timeOffsetNs"].as_str().unwrap_or_default())
        } else {
            scope.to_string()
        };
        let scope = if r.get("intervalExtrema").is_some() { format!("{scope} · 完整列表极值") } else { scope };
        let stored = r.get("difference");
        let scope = if let Some(pair) = stored {
            format!("{scope} · 原始差集 A #{} B #{}", pair["leftSource"], pair["rightSource"])
        } else {
            scope.to_owned()
        };
        out.push_str(&format!(
            r#"<article class="sources"><div class="subhead"><h2>计算依据</h2>{indexed}<button data-cmd="download" aria-label="下载完整 JSON，{scope}" title="下载完整 JSON，{scope}。本地筛选不改变此文件">{download}</button></div>
        <dl><dt>后台版本</dt><dd>{version}{revision}</dd>
        <dt>步长 / 容差</dt><dd>{} s　/　{} s</dd><dt>地球定向</dt><dd class="{status}">{eop}</dd>
        <dt>进度通知</dt><dd>{transport}</dd>
        <dt>STK 数值对照</dt><dd>未验证</dd></dl>
        <div class="hash">结果 SHA-256<code id="digest">{}</code></div>
        <details><summary>输入与来源摘要</summary>轨道来源集 SHA-256<code>{}</code>地球定向日表 SHA-256<code>{}</code></details>
        </article></section>"#,
            r["stepSeconds"].as_f64().map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
            r["toleranceSeconds"].as_f64().map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
            escape(&self.digest),
            label(&r["sourceSetSha256"]),
            label(&self.scene["eop"]["sha256"])
        ));
        function_result(
            "web::View::detail",
            || json!({"input":{"online":self.snapshot.is_some(),"difference":stored.is_some(),"track":m.selected,"result_row":m.selected>=m.tracks.len(),"page":self.page,"filtered":!self.duration.applied.fields.is_empty(),"grouped":self.duration.applied.gap.is_some(),"duration_input_unit":"ns"},"output":{"predicted":predicted,"bytes":out.len()}}),
        );
        out
    }
}
