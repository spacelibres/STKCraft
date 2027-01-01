use crate::{panel::View, theme};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use stkcraft_compute_web::*;
use stkcraft_trace::function_result;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, Event, HtmlInputElement, HtmlSelectElement, KeyboardEvent, MouseEvent};

#[path = "floating.rs"]
mod floating;
#[path = "scene.rs"]
mod scene;

thread_local! {
    static UI:RefCell<View>=RefCell::new(View::default());
}
type Result<T> = std::result::Result<T, Error>;

fn edit<T>(f: impl FnOnce(&mut View) -> T) -> Option<T> {
    let result = UI.try_with(|cell| cell.try_borrow_mut().ok().map(|mut state| f(&mut state))).ok().flatten();
    function_result("web::edit", || json!({"input":{},"output":{"available":result.is_some()},"error":result.is_none()}));
    result
}

fn document() -> Option<Document> {
    let doc = web_sys::window().and_then(|w| w.document());
    function_result("web::document", || json!({"input":{},"output":{"available":doc.is_some()},"error":doc.is_none()}));
    doc
}

/// Rebuild focus from bounded command IDs only. Reordering a source must
/// follow its immutable ID, rather than the row's new position in the DOM.
fn focus_target(doc: &Document) -> Option<String> {
    let key = (|| {
        let el = doc.active_element()?;
        if !el.matches(":focus-visible").ok()? {
            return None;
        }
        match el.id().as_str() {
            "position" | "view" | "minimum" | "offset-ns" | "chain-step" | "duration-min" | "duration-max" | "duration-count" | "duration-gap" => {
                return Some(format!("#{}", el.id()));
            }
            _ => {}
        }
        let node = el.closest("[data-cmd]").ok()??;
        let cmd = node.get_attribute("data-cmd")?;
        if cmd.len() > 24 || !cmd.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            return None;
        }
        let row = node.tag_name() == "TR";
        let tag = if row { "tr" } else { "button" };
        let mut selector = format!("{tag}[data-cmd='{cmd}']");
        if let Some(mode) = node.get_attribute("data-mode").filter(|s| matches!(s.as_str(), "all" | "route" | "grid")) {
            selector.push_str(&format!("[data-mode='{mode}']"));
        }
        for attr in ["data-track", "data-index", "data-object"] {
            if let Some(v) = node.get_attribute(attr) {
                selector.push_str(&format!("[{attr}='{}']", v.parse::<u64>().ok()?));
            }
        }
        if row {
            selector.push_str(" button");
        }
        Some(selector)
    })();
    function_result(
        "web::focus_target",
        || json!({"input":{"active":doc.active_element().is_some()},"output":{"restore":key.is_some(),"field":key.as_deref().is_some_and(|v|v.starts_with("#duration-"))}}),
    );
    key
}

fn render() {
    let mut restored = false;
    let ok = (|| {
        let doc = document()?;
        let app = doc.get_element_by_id("app")?;
        let focus = focus_target(&doc);
        let previous = doc.get_element_by_id("earth");
        let scroll = doc.query_selector(".tracks-scroll").ok().flatten().map_or(0, |el| el.scroll_top());
        let tree = doc.query_selector(".objlist").ok().flatten().map_or(0, |el| el.scroll_top());
        edit(|v| {
            app.set_class_name(if v.dark { "dark" } else { "" });
            app.set_inner_html(&v.layout());
            // Keep drafts out of HTML, attributes, and diagnostics.
            if let Some(s) = &v.schedule
                && let Some(el) = doc.get_element_by_id("offset-ns").and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                el.set_value(&s.draft);
            }
            if v.duration.open {
                for (id, value) in ["duration-min", "duration-max", "duration-count", "duration-gap"].iter().zip(&v.duration.draft) {
                    if let Some(el) = doc.get_element_by_id(id).and_then(|el| el.dyn_into::<HtmlInputElement>().ok()) {
                        el.set_value(value);
                    }
                }
            }
        })?;
        if let Some(old) = previous
            && let Some(new) = doc.get_element_by_id("earth")
            && let Some(parent) = new.parent_node()
        {
            parent.replace_child(&old, &new).ok()?;
        }
        if let Some(el) = doc.query_selector(".tracks-scroll").ok()? {
            el.set_scroll_top(scroll);
        }
        if let Some(el) = doc.query_selector(".objlist").ok()? {
            el.set_scroll_top(tree);
        }
        floating::arrange();
        scene::sync(false);
        if let Some(key) = focus
            && let Some(target) = doc
                .query_selector(&key)
                .ok()
                .flatten()
                .filter(|el| !el.has_attribute("disabled"))
                .or_else(|| doc.query_selector(".chosen .track").ok().flatten())
            && let Some(button) = target.dyn_ref::<web_sys::HtmlElement>()
        {
            restored = button.focus().is_ok();
        }
        Some(())
    })()
    .is_some();
    function_result(
        "web::render",
        || json!({"input":{"duration_open":edit(|v|v.duration.open)},"output":{"drawn":ok,"focus_restored":restored},"error":!ok}),
    );
}

async fn wait_ms(ms: i32) -> Result<()> {
    let result = JsFuture::from(js_sys::Promise::new(&mut |resolve, reject| {
        let timer = web_sys::window().and_then(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms).ok());
        if timer.is_none() {
            let _ = reject.call0(&JsValue::NULL);
        }
    }))
    .await
    .map(|_| ())
    .map_err(|_| Error::Transport);
    function_result("web::wait_ms", || json!({"input":{"ms":ms},"output":{"elapsed":result.is_ok()},"error":result.is_err()}));
    result
}

fn command(client: &BrowserClient, id: &str, params: Value) -> Result<Request> {
    let s = client.session();
    let result = if s.last_request_id < MAX_REMOTE_ID && s.capabilities.commands.iter().any(|v| v.id == id) {
        Ok(Request { protocol_version: PROTOCOL_VERSION, method: id.into(), request_id: s.last_request_id + 1, expected: s.snapshot.clone(), params })
    } else {
        Err(Error::Protocol)
    };
    function_result(
        "web::command",
        || json!({"input":{"method_bytes":id.len()},"output":{"request_id":result.as_ref().ok().map(|r|r.request_id)},"error":result.is_err()}),
    );
    result
}

async fn load(client: &mut BrowserClient) -> Result<()> {
    let result = async {
        let info = command(client, "scenario.info", json!({}))?;
        let Submission::Complete(scene) = client.submit(&info).await? else { return Err(Error::Protocol) };
        let list = command(client, "timeline.list", json!({}))?;
        let Submission::Complete(mut reply) = client.submit(&list).await? else { return Err(Error::Protocol) };
        let views = reply.result.get_mut("views").and_then(Value::as_array_mut).filter(|v| v.len() <= 16).ok_or(Error::Protocol)?;
        // Object browsing is independent of the presence of a saved timeline.
        let mut catalog = if scene.result["objectCount"].as_u64().is_some_and(|n| n <= 4096) {
            let objects = command(client, "object.list", json!({}))?;
            let Submission::Complete(objects) = client.submit(&objects).await? else { return Err(Error::Protocol) };
            crate::panel::workspace::Catalog::read(&objects.result).ok_or(Error::Protocol)?
        } else {
            Default::default()
        };
        let s = client.session();
        if !s.capabilities.commands.iter().any(|cmd| cmd.id == "chain.access" && cmd.task) {
            catalog.routes.clear();
        }
        edit(|v| {
            v.clear();
            v.lighting_supported = s
                .capabilities
                .commands
                .iter()
                .any(|cmd| cmd.id == "report.preview" && cmd.task && cmd.input_schema.pointer("/properties/sunSource").is_some());
            v.views = std::mem::take(views);
            catalog.install(v);
            v.scene = scene.result;
            v.snapshot = Some(s.snapshot.clone());
            v.version = s.capabilities.software_version.clone();
            v.pick = 0;
            v.minimum = 0;
            v.status = if v.views.is_empty() && v.lighting_supported && !v.space.satellites.is_empty() {
                "选择卫星，点击太阳图标计算光照时段。"
            } else if v.views.is_empty() {
                "工程中没有已保存的时间轴或可计算的链路。"
            } else {
                "选择时间轴或链路，计算当前场景的可见窗口。"
            }
            .into();
        })
        .ok_or(Error::Transport)
    }
    .await;
    function_result(
        "web::load",
        || json!({"input":{"revision":client.session().snapshot.scenario_revision},"output":{"loaded":result.is_ok()},"error":result.is_err()}),
    );
    result
}

fn progress_text(p: &Progress, sequence: Option<u64>, stopping: bool) {
    let via = sequence.map(|n| format!("WSS · 序号 {n}")).unwrap_or_else(|| "HTTPS 轮询".to_string());
    let state = if stopping || p.phase == Phase::CancelRequested { "正在取消计算" } else { "正在计算可见窗口" };
    let previous = if edit(|v| v.model.is_some()) == Some(true) { "　·　显示上次结果" } else { "" };
    let text = format!("{state}　·　已发起 {} 次状态求值　·　{via}{previous}", p.state_calls);
    let updated = edit(|v| v.status = text.clone()).is_some()
        && document().and_then(|d| d.query_selector("[role=status]").ok().flatten()).is_some_and(|el| {
            el.set_text_content(Some(&text));
            true
        });
    function_result(
        "web::progress_text",
        || json!({"input":{"sequence":sequence,"state_calls":p.state_calls,"stopping":stopping,"phase":p.phase},"output":{"updated":updated},"error":!updated}),
    );
}

async fn run(client: &mut BrowserClient, resume: bool, fields: Option<Map<String, Value>>, light: Option<Value>) -> Result<()> {
    let indexed = fields.is_some();
    let result = async {
        let mut recovery = edit(|v| {
            if v.snapshot.as_ref() != Some(&client.session().snapshot) {
                return Err(Error::Protocol);
            }
            if resume {
                return v.pending.clone().ok_or(Error::Protocol);
            }
            let method = if light.is_some() { "report.preview" } else { v.compute_method() };
            let schema = &client.session().capabilities.commands.iter().find(|c| c.id == method && c.task).ok_or(Error::Protocol)?.input_schema;
            let params = if let Some(p) = light {
                if v.lighting_request(p["sunSource"] == "analyticPreview").as_ref() != Some(&p) || fields.is_some() {
                    return Err(Error::Protocol);
                }
                p
            } else {
                v.compute_params(schema, fields).ok_or(Error::Protocol)?
            };
            let req = command(client, method, params)?;
            let recovery = remote::Recovery::new(client.session(), req).ok_or(Error::Protocol)?;
            v.pending = Some(recovery.clone());
            Ok(recovery)
        })
        .ok_or(Error::Transport)??;
        render();
        let result = follow(client, &mut recovery, resume).await;
        // Preserve the cursor and terminal evidence even when the result GET failed.
        edit(|v| v.pending = Some(recovery)).ok_or(Error::Transport)?;
        result
    }
    .await;
    function_result(
        "web::run",
        || json!({"input":{"resume":resume,"indexed":indexed,"revision":client.session().snapshot.scenario_revision},"output":{"finished":result.is_ok()},"error":result.is_err()}),
    );
    result
}

async fn follow(client: &mut BrowserClient, recovery: &mut remote::Recovery, resume: bool) -> Result<()> {
    let result = async {
        let ticket = if resume {
            client.verify_retained(recovery).await?
        } else {
            let Submission::Accepted(ticket) = client.submit(recovery.request()).await? else { return Err(Error::Protocol) };
            ticket
        };
        let mut stopping = false;
        let mut idle = 0u8;
        let mut renewals = 0u8;
        let mut notice = recovery.terminal_notice();
        let mut resynced = false;
        let mut channel = recovery.stream_after().and_then(|after| client.subscribe(ticket, after).ok());
        for _ in 0..3600 {
            if notice.is_none() && !stopping && edit(|v| v.cancel) == Some(true) {
                match client.cancel(ticket).await {
                    Err(Error::Remote(class)) if class == "task_terminal" => {}
                    other => {
                        if !recovery.observe(client.session(), &other?, None) {
                            return Err(Error::Protocol);
                        }
                        // Buffered notices may predate the cancellation acknowledgement.
                        channel = None;
                    }
                }
                stopping = true;
            }
            if let Some(socket) = &mut channel {
                let mut latest = None;
                let mut lost = false;
                let mut gap = false;
                for _ in 0..64 {
                    match socket.try_recv() {
                        Ok(Some(events::Event::Progress(n))) => {
                            if !recovery.observe(client.session(), &n.progress, Some(n.sequence)) {
                                return Err(Error::Protocol);
                            }
                            if matches!(n.progress.phase, Phase::Running | Phase::CancelRequested) {
                                latest = Some(n.progress);
                            } else {
                                notice = Some(n.sequence);
                                break;
                            }
                        }
                        Ok(Some(events::Event::ResyncRequired(_))) => {
                            gap = true;
                            break;
                        }
                        Ok(None) => break,
                        Err(Error::Transport) => {
                            lost = true;
                            break;
                        }
                        Err(_) => {
                            gap = true;
                            break;
                        }
                    }
                }
                if notice.is_none() {
                    let after = recovery.stream_after().ok_or(Error::Protocol)?;
                    if let Some(p) = latest {
                        progress_text(&p, Some(after), stopping);
                        idle = 0;
                    } else {
                        idle = idle.saturating_add(1);
                    }
                    if !lost && !gap && idle < 12 {
                        wait_ms(200).await?;
                        continue;
                    }
                    // Recheck identity before renewing or falling back. Neither
                    // recovery path can submit a replacement computation.
                    channel = None;
                    let fresh = BrowserClient::connect().await?;
                    if fresh.verify_retained(recovery).await? != ticket {
                        return Err(Error::Protocol);
                    }
                    *client = fresh;
                    if lost && !gap && after > 0 && renewals < 2 {
                        renewals += 1;
                        idle = 0;
                        channel = client.subscribe(ticket, after).ok();
                        if channel.is_some() {
                            continue;
                        }
                    }
                    resynced = gap;
                }
            }
            let update = client.poll(ticket).await?;
            if !recovery.observe(client.session(), &update.progress, None) {
                return Err(Error::Protocol);
            }
            match update.progress.phase {
                Phase::Completed => {
                    let data = update.result.ok_or(Error::Protocol)?;
                    return edit(|v| v.publish(recovery.request(), data, notice, resynced)).ok_or(Error::Transport)?.map_err(|err| match err {
                        remote::EncodeError::Protocol => Error::Protocol,
                        remote::EncodeError::Limit => Error::Limit,
                    });
                }
                Phase::Running | Phase::CancelRequested => {
                    progress_text(&update.progress, None, stopping);
                    wait_ms(200).await?;
                }
                Phase::Cancelled => {
                    edit(|v| v.status = "计算已取消，未发布结果。".into());
                    return Ok(());
                }
                _ => return Err(Error::Remote(update.progress.error_class.unwrap_or_else(|| "analysis_failed".into()))),
            }
        }
        Err(Error::Transport)
    }
    .await;
    function_result(
        "web::follow",
        || json!({"input":{"resume":resume,"revision":client.session().snapshot.scenario_revision},"output":{"finished":result.is_ok()},"error":result.is_err()}),
    );
    result
}

pub(super) fn begin(refresh: bool, resume: bool, fields: Option<Map<String, Value>>, light: Option<Value>) {
    let indexed = fields.is_some();
    let is_light = light.is_some();
    let started =
        !(is_light && (refresh || resume || indexed)) && !(indexed && (refresh || resume)) && edit(|v| v.start(refresh, resume)) == Some(true);
    if started {
        render();
        spawn_local(async move {
            // An in-flight state read owns the last request ID. Drain it
            // before reserving an analysis ID from a fresh handshake.
            let mut remaining = 600;
            while edit(|v| v.space.inflight) == Some(true) && remaining > 0 {
                if wait_ms(25).await.is_err() {
                    break;
                }
                remaining -= 1;
            }
            let result = match if edit(|v| v.space.inflight) == Some(false) { BrowserClient::connect().await } else { Err(Error::Transport) } {
                Ok(mut c) if refresh => load(&mut c).await,
                Ok(mut c) => run(&mut c, resume, fields, light).await,
                Err(e) => Err(e),
            };
            edit(|v| {
                v.busy = false;
                v.failed = result.is_err();
                let resumable = matches!(&result, Err(Error::Transport)) || matches!(&result,Err(Error::Remote(s)) if s=="session_unavailable");
                if !resumable && matches!(result, Err(Error::Protocol)) {
                    v.light = None;
                    v.space.frame = None;
                }
                if !resumable {
                    v.pending = None
                }
                if let Err(e) = &result {
                    v.status = match e {
                        Error::Protocol => "会话或结果与当前请求不一致。请核对后台版本，刷新会话并重新计算。",
                        Error::Transport => "连接中断。请检查证书与服务状态，重连时只取回原任务。",
                        Error::Limit => "结果超过传输限制。请缩短场景区间。",
                        Error::Remote(s) if s == "analysis_busy" => "后台已有分析任务。请在原客户端读取终态后再计算。",
                        Error::Remote(s) if s == "request_conflict" => "请求编号冲突。请刷新会话后核对场景。",
                        Error::Remote(s) if s == "session_unavailable" => "会话暂时繁忙，请重连。",
                        Error::Remote(_) if is_light => "光照计算未完成。请核对地球卫星、轨道时段与太阳星历，DE440s 需要配套的 LSK。",
                        Error::Remote(_) => "后台未返回有效结果。请核对场景、数据绑定和分析区间。",
                    }
                    .into();
                }
                if v.model.is_some() && !v.status.is_empty() {
                    v.status.push_str("　·　显示上次结果");
                }
            });
            function_result(
                "web::begin::complete",
                || json!({"input":{"refresh":refresh,"resume":resume,"indexed":indexed},"output":{"completed":result.is_ok()},"error":result.is_err(),"protocol_error":matches!(result,Err(Error::Protocol))}),
            );
            render();
        });
    }
    function_result(
        "web::begin",
        || json!({"input":{"refresh":refresh,"resume":resume,"indexed":indexed},"output":{"started":started},"error":!started}),
    );
}

fn download(intervals: bool) -> Option<()> {
    let result = (|| {
        let doc = document()?;
        let a = doc.create_element("a").ok()?.dyn_into::<web_sys::HtmlAnchorElement>().ok()?;
        let (name, blob) = edit(|v| {
            let encoded;
            let (name, bytes) = if intervals {
                let (name, text) = v.interval_download()?;
                encoded = text;
                (name, encoded.as_bytes())
            } else {
                (v.download_name()?, v.bytes.as_slice())
            };
            let data = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
            Some((name, web_sys::Blob::new_with_u8_array_sequence(&data).ok()?))
        })??;
        let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
        a.set_href(&url);
        a.set_download(&name);
        a.click();
        web_sys::Url::revoke_object_url(&url).ok()
    })();
    function_result(
        "web::download",
        || json!({"input":{"format":if intervals {"utcg.int"} else {"json"}},"output":{"requested":result.is_some()},"error":result.is_none()}),
    );
    result
}

fn controls(node: &Element, cmd: &str, event: &Event) -> Option<()> {
    let result = edit(|v| {
        match cmd {
            "tree" | "timeline" | "inspector" | "dock" | "maximize" => {
                let id = match cmd {
                    "tree" => "ui.window.tree",
                    "timeline" => "ui.window.time",
                    "inspector" => "ui.window.tools",
                    "dock" => "ui.window.height",
                    _ => "ui.window.focus",
                };
                return v.space.windows.command(id).then_some(());
            }
            "object" | "locate" => {
                let id = node.get_attribute("data-object")?.parse::<u64>().ok()?;
                if !v.space.groups.contains_key(&id) && node.closest(".work").ok()??.client_width() <= 820 {
                    v.space.windows.tree = false;
                }
                return v.choose_object(id).then_some(());
            }
            _ => {}
        }
        if cmd == "theme" {
            v.dark = !v.dark;
            return Some(());
        }
        if cmd == "cancel" && v.busy {
            v.cancel = true;
            v.status = "正在请求取消…".into();
            return Some(());
        }
        if cmd == "light-close" {
            if v.busy || v.pending.is_some() {
                return None;
            }
            v.close_lighting();

            return Some(());
        }
        if cmd == "light-clip" {
            if !node.is_connected() || v.busy || v.pending.is_some() {
                return None;
            }
            return v.light_seek(node.get_attribute("data-index")?.parse().ok()?).then_some(());
        }
        if v.model.is_none() && v.light_display().is_some() {
            let clock = v.light.as_mut()?.solo.as_mut()?;
            v.playing = cmd == "play" && !v.playing;
            match cmd {
                "play" if clock.cursor >= clock.stop => clock.seek(clock.start, clock.zoom),
                "play" => {}
                "home" => clock.seek(clock.start, clock.zoom),
                "in" => clock.seek(clock.cursor, (clock.zoom + 1).min(12)),
                "out" => clock.seek(clock.cursor, clock.zoom.saturating_sub(1)),
                "fit" => clock.seek(clock.cursor, 0),
                "seek" => {
                    let rect = node.get_bounding_client_rect();
                    if rect.width() <= 0. {
                        return None;
                    }
                    let at = f64::from(event.dyn_ref::<MouseEvent>()?.client_x());
                    clock.seek(clock.left + clock.span() * ((at - rect.left()) / rect.width()).clamp(0., 1.), clock.zoom)
                }
                _ => return None,
            }
            return Some(());
        }
        if cmd.starts_with("chain-") {
            return v
                .chain_action(cmd, node.get_attribute("data-mode").as_deref(), node.get_attribute("data-index").and_then(|s| s.parse().ok()))
                .then_some(());
        }
        let m = v.model.as_mut()?;
        let index = node.get_attribute("data-track").and_then(|id| id.parse::<usize>().ok()).filter(|i| *i < m.tracks.len() + m.derived.len());
        v.playing = cmd == "play" && !v.playing;
        match cmd {
            "play" => {
                if m.cursor >= m.stop {
                    m.seek(m.start, m.zoom)
                }
            }
            "home" => m.seek(m.start, m.zoom),
            "compact" => m.compact = !m.compact,
            "up" | "down" => {
                if !m.move_selected(cmd == "up") {
                    return None;
                }
            }
            "previous" | "next" => m.jump(cmd == "next"),
            "in" => m.seek(m.cursor, (m.zoom + 1).min(12)),
            "out" => m.seek(m.cursor, m.zoom.saturating_sub(1)),
            "fit" => m.seek(m.cursor, 0),
            "select" => m.select(index?, None).then_some(())?,
            "show" => {
                let slot = m.visible.get_mut(index?)?;
                *slot = !*slot;
                m.solo = None;
            }
            "solo" => {
                let i = index.filter(|i| *i < m.tracks.len())?;
                m.solo = if m.solo == Some(i) { None } else { Some(i) };
            }
            "group" => {
                let id = node.get_attribute("data-group")?.parse::<usize>().ok()?;
                let member = node.get_attribute("data-index")?.parse::<usize>().ok()?;
                m.select_group(index?, id, member).then_some(())?;
            }
            "clip" => {
                let n = node.get_attribute("data-index")?.parse::<usize>().ok()?;
                m.select(index?, Some(n)).then_some(())?;
            }
            "seek" => {
                let rect = node.get_bounding_client_rect();
                let x = f64::from(event.dyn_ref::<MouseEvent>()?.client_x());
                if rect.width() <= 0. {
                    return None;
                }
                m.seek(m.left + m.span() * ((x - rect.left()) / rect.width()).clamp(0., 1.), m.zoom);
                if let Some(i) = index {
                    m.selected = i;
                }
            }
            "back" => v.page = v.page.saturating_sub(1),
            "forward" => v.page = v.page.saturating_add(1),
            _ => return None,
        }
        if matches!(cmd, "group" | "clip" | "next" | "previous" | "seek" | "home" | "select" | "play") {
            v.page = m.cursor_row()?.0;
            if matches!(cmd, "select" | "clip" | "group" | "seek") {
                let pair = v.endpoints();
                v.space.selected = pair.map(|ids| ids[0]);
                if cmd != "seek" {
                    v.space.aim = v.space.selected;
                }
                if node.closest(".work").ok()??.client_width() <= 820 {
                    v.space.windows.inspector = false;
                    v.space.windows.tree = false;
                }
            }
        }
        Some(())
    })
    .flatten();
    function_result(
        "web::controls",
        || json!({"input":{"command_bytes":cmd.len(),"maximize":cmd=="maximize","clip":cmd=="clip","group":cmd=="group","row":node.get_attribute("data-track").and_then(|s|s.parse::<usize>().ok())},"output":{"handled":result.is_some()},"error":result.is_none()}),
    );
    result
}

fn duration(command: &str) -> Option<()> {
    let mut accepted = false;
    let result = (|| {
        let open = edit(|v| {
            v.model.as_ref()?;
            v.space.windows.maximized = false;
            v.space.windows.timeline = true;
            v.space.windows.front = Some(stkcraft_render::workspace::Panel::Timeline);
            accepted = v.duration_action(command);
            Some(v.duration.open)
        })??;
        let doc = document()?;
        let field = doc.active_element().map(|el| el.id());
        render();
        let selector = if !open {
            "button[data-cmd=duration]"
        } else if matches!(command, "keeplarge" | "keepsmall") {
            "#duration-gap"
        } else if matches!(command, "firstintervals" | "lastintervals") {
            "#duration-count"
        } else if !accepted && doc.query_selector(".duration-fields input[aria-invalid=true]").ok()?.is_some() {
            ".duration-fields input[aria-invalid=true]"
        } else if field.as_deref() == Some("duration-gap") {
            "#duration-gap"
        } else if field.as_deref() == Some("duration-count") {
            "#duration-count"
        } else if field.as_deref() == Some("duration-max") {
            "#duration-max"
        } else {
            "#duration-min"
        };
        let target = doc.query_selector(selector).ok()??;
        target.dyn_ref::<web_sys::HtmlElement>()?.focus().ok()
    })();
    function_result("web::duration", || {
        json!({
            "input":{"apply":command=="applyduration","clear":command=="clearduration","first":command=="firstintervals","last":command=="lastintervals","gap_min":command=="keeplarge","gap_max":command=="keepsmall","unit":"s"},
            "output":{"focused":result.is_some(),"accepted":accepted},"error":!accepted||result.is_none()
        })
    });
    result
}

fn schedule(cmd: &str, index: Option<usize>) -> Option<()> {
    let accepted = edit(|v| {
        if v.schedule_action(cmd, index) {
            v.space.windows.maximized = false;
            v.space.windows.timeline = true;
            v.space.windows.front = Some(stkcraft_render::workspace::Panel::Timeline);
            true
        } else {
            false
        }
    }) == Some(true);
    let redraw = accepted || cmd == "applyoffset";
    if redraw {
        render();
        if let Some(doc) = document() {
            if accepted
                && matches!(cmd, "schedule" | "applyoffset" | "offsetsource" | "offsetseek" | "offsetprev" | "offsetnext")
                && let Some(scroll) = doc.query_selector(".tracks-scroll").ok().flatten()
                && let Some(lane) = doc.query_selector(".row.schedule").ok().flatten()
            {
                // Reveal the projection inside the dock. Never scroll the globe off screen.
                let delta = lane.get_bounding_client_rect().bottom() - scroll.get_bounding_client_rect().bottom();
                if delta > 0. {
                    scroll.set_scroll_top(scroll.scroll_top().saturating_add(delta.ceil() as i32));
                }
            }
            if (cmd == "applyoffset" || cmd == "schedule")
                && let Some(el) = doc.get_element_by_id("offset-ns").and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                if accepted && cmd == "applyoffset" {
                    if let Ok(Some(button)) = doc.query_selector("button[data-cmd=applyoffset]")
                        && let Some(button) = button.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let _ = button.focus();
                    }
                } else {
                    let _ = el.focus();
                    el.select();
                }
            }
        }
    }
    function_result(
        "web::schedule",
        || json!({"input":{"toggle":cmd=="schedule","apply":cmd=="applyoffset","index":index},"output":{"render":redraw,"accepted":accepted},"error":!accepted}),
    );
    redraw.then_some(())
}

fn compare(cmd: &str) -> Option<()> {
    let ok = edit(|v| v.pair_action(cmd)) == Some(true);
    if ok {
        render();
    }
    function_result(
        "web::compare",
        || json!({"input":{"toggle":cmd=="pair","a":cmd=="paira","b":cmd=="pairb","swap":cmd=="pairswap"},"output":{"render":ok},"error":!ok}),
    );
    ok.then_some(())
}

fn toggle_evidence() -> Option<()> {
    // The current page may have no active window. Never consume B in that case.
    let summary = document().and_then(|doc| doc.query_selector("details.event").ok().flatten());
    if summary.is_some() {
        edit(|v| {
            v.space.windows.maximized = false;
            v.space.windows.inspector = true;
            v.space.windows.front = Some(stkcraft_render::workspace::Panel::Inspector);
        });
        if let Some(el) = document().and_then(|d| d.query_selector(".work").ok().flatten()) {
            el.set_class_name(&format!("{} inspecting", el.class_name().replace(" inspecting", "").replace(" maximized", "")));
            floating::arrange();
        }
    }
    let was_open = summary.as_ref().is_some_and(|el| el.has_attribute("open"));
    let result = summary.as_ref().and_then(|el| if was_open { el.remove_attribute("open").ok() } else { el.set_attribute("open", "").ok() });
    function_result("web::toggle_evidence", || {
        json!({
            "input":{"active":summary.is_some(),"open":was_open},
            "output":{"open":result.map(|()|!was_open)},"error":result.is_none()
        })
    });
    result
}

fn keyboard(event: KeyboardEvent) {
    let action = (|| {
        if event.ctrl_key() || event.meta_key() || event.is_composing() || event.repeat() || event.default_prevented() {
            return None;
        }
        let target = event.target()?.dyn_into::<Element>().ok()?;
        if target.matches(".grip").ok()? && floating::key(&target, &event.key()) {
            event.prevent_default();
            return None;
        }
        if event.key() == "Escape" && edit(|v| v.space.windows.maximized)? {
            return Some("restore");
        }
        let field = matches!(target.id().as_str(), "duration-min" | "duration-max" | "duration-count" | "duration-gap");
        let open = edit(|v| v.model.as_ref().map(|_| v.duration.open))??;
        let typing = target.closest("select,textarea,[contenteditable],input").ok()?.is_some();
        if event.key() == "Home" && !typing && !event.alt_key() && !event.shift_key() && target.closest("[data-float]").ok()?.is_none() {
            return Some("ui.camera.home");
        }
        // Pair, offset and duration shortcuts operate only on a saved timeline.
        if edit(|v| v.route.is_some())? {
            return None;
        }
        if target.id() == "offset-ns" && !event.alt_key() && !event.shift_key() {
            return match event.key().as_str() {
                "Enter" => Some("applyoffset"),
                "Escape" => Some("schedule"),
                _ => None,
            };
        }
        if !typing && !event.alt_key() && matches!(event.key().as_str(), "t" | "T") {
            return Some(if event.shift_key() { "offsetseek" } else { "schedule" });
        }
        if (!typing || target.id() == "offset-ns") && event.alt_key() && !event.shift_key() && edit(|v| v.schedule.is_some())? {
            match event.key().as_str() {
                "t" | "T" => return Some("offsetsource"),
                "j" | "J" => return Some("offsetprev"),
                "k" | "K" => return Some("offsetnext"),
                "i" | "I" => return Some("offsetstart"),
                "o" | "O" => return Some("offsetstop"),
                _ => {}
            }
        }
        if !typing && !event.alt_key() && matches!(event.key().as_str(), "d" | "D") {
            return Some(if event.shift_key() { "pairswap" } else { "pair" });
        }
        if event.alt_key() {
            // Leave browser navigation shortcuts alone outside this editor.
            return match event.key().as_str() {
                "a" | "A" if !typing && !event.shift_key() => Some("paira"),
                "b" | "B" if !typing && !event.shift_key() => Some("pairb"),
                "PageUp" if open && field && !event.shift_key() => Some("keeplarge"),
                "PageDown" if open && field && !event.shift_key() => Some("keepsmall"),
                "Home" if open && field && !event.shift_key() => Some("firstintervals"),
                "End" if open && field && !event.shift_key() => Some("lastintervals"),
                _ => None,
            };
        }
        match event.key().as_str() {
            "b" | "B" if !typing && !event.shift_key() => Some("evidence"),
            "Escape" if open => Some("duration"),
            "Enter" if open && field => Some("applyduration"),
            "f" | "F" if !target.matches("select,textarea,[contenteditable=true],input:not([type=range])").ok()? || (field && event.shift_key()) => {
                Some(if event.shift_key() { "clearduration" } else { "duration" })
            }
            _ => None,
        }
    })();
    let handled = action.is_some_and(|cmd| {
        let ok = match cmd {
            "ui.camera.home" => edit(|v| v.camera_action("ui.camera.home")).filter(|done| *done).map(|_| scene::paint(true)),
            "restore" => edit(|v| v.space.windows.maximized = false).map(|()| render()),
            "schedule" | "applyoffset" | "offsetsource" | "offsetprev" | "offsetnext" | "offsetstart" | "offsetstop" | "offsetseek" => {
                schedule(cmd, None)
            }
            "evidence" => toggle_evidence(),
            "pair" | "pairswap" | "paira" | "pairb" => compare(cmd),
            _ => duration(cmd),
        }
        .is_some();
        if ok {
            event.prevent_default();
        }
        ok
    });
    function_result("web::keyboard", || json!({"input":{"action":action},"output":{"handled":handled},"error":action.is_some()&&!handled}));
}

fn click(event: Event) {
    let result = (|| {
        let node = event.target()?.dyn_into::<Element>().ok()?.closest("[data-cmd]").ok()??;
        let action = node.get_attribute("data-cmd")?;
        match action.as_str() {
            "lighting" | "lighting-preview" => {
                if !node.is_connected() || node.has_attribute("disabled") {
                    return None;
                }
                let p = edit(|v| v.lighting_request(action == "lighting-preview"))??;
                begin(false, false, None, Some(p));
            }
            "refresh" => begin(true, false, None, None),
            "resume" => begin(false, true, None, None),
            "compute" => {
                edit(|v| {
                    v.space.windows.timeline = true;
                    v.space.windows.front = Some(stkcraft_render::workspace::Panel::Timeline);
                });
                begin(false, false, None, None);
            }
            "indexed" => {
                // Freeze the selection before the asynchronous handshake.
                let fields = edit(|v| v.index_fields())??;
                begin(false, false, Some(fields), None)
            }
            "download" => download(false)?,
            "intervals" => {
                if !node.is_connected() || node.has_attribute("disabled") {
                    return None;
                }
                download(true)?
            }
            cmd if cmd.starts_with("ui.camera.") => {
                edit(|v| v.camera_action(cmd))?.then_some(())?;
                scene::paint(true);
            }
            cmd @ ("schedule" | "applyoffset" | "offsetsource" | "offsetprev" | "offsetnext" | "offsetstart" | "offsetstop" | "offsetseek"
            | "offsetclip") => {
                if !node.is_connected() || node.has_attribute("disabled") {
                    return None;
                }
                schedule(cmd, node.get_attribute("data-index").and_then(|i| i.parse().ok()))?;
            }
            cmd @ ("pair" | "pairswap" | "paira" | "pairb") => compare(cmd)?,
            cmd @ ("duration" | "applyduration" | "clearduration" | "firstintervals" | "lastintervals" | "keeplarge" | "keepsmall") => duration(cmd)?,
            cmd => {
                controls(&node, cmd, &event)?;
                render();
            }
        }
        Some(())
    })();
    function_result(
        "web::click",
        || json!({"input":{"target":event.target().is_some()},"output":{"handled":result.is_some()},"error":result.is_none()}),
    );
}

fn select(event: Event) {
    let result = (|| {
        if let Ok(input) = event.target()?.dyn_into::<HtmlInputElement>()
            && input.id() == "chain-step"
        {
            let value = input.value().parse::<usize>().ok();
            edit(|v| v.chain_action("chain-step", None, value))?;
            render();
            return Some(());
        }
        let node = event.target()?.dyn_into::<HtmlSelectElement>().ok()?;
        let n = node.value().parse::<usize>().ok()?;
        edit(|v| {
            if v.busy || v.pending.is_some() {
                return None;
            }
            match node.id().as_str() {
                "minimum" => v.minimum = n as u64,
                "view" if n < v.views.len() => {
                    v.pick = n;
                    v.route_options = Default::default();
                    v.minimum = 0
                }
                _ => return None,
            }
            v.clear();
            v.status = "计算条件已选择，点击计算窗口获取结果。".into();
            v.failed = false;
            Some(())
        })??;
        render();
        Some(())
    })();
    function_result("web::select", || json!({"input":{},"output":{"handled":result.is_some()}}));
}

/// Display time only. The server's TAI values, intervals and exported bytes
/// are immutable. The 3D view reads the same cursor via object.state.
fn position(fraction: Option<f64>) {
    let result = (|| {
        let doc = document()?;
        let (t, ratio, overall, redraw, current, repage) = edit(|v| {
            if fraction.is_none() && !v.playing {
                return None;
            }
            if v.model.is_none() {
                let m = v.light.as_mut()?.solo.as_mut()?;
                let left = m.left;
                let at = fraction.map_or(m.cursor + m.span() / 600., |x| m.start + (m.stop - m.start) * x);
                m.seek(at, m.zoom);
                if fraction.is_some() || m.cursor >= m.stop {
                    v.playing = false
                }
                return Some((
                    m.cursor,
                    (m.cursor - m.left) / m.span(),
                    (m.cursor - m.start) / (m.stop - m.start),
                    m.left != left || !v.playing && fraction.is_none(),
                    None,
                    false,
                ));
            }
            let m = v.model.as_mut()?;
            let left = m.left;
            let previous = m.cursor_row()?.1;
            let change = m.interior(previous);
            let at = match fraction {
                Some(x) => {
                    v.playing = false;
                    m.start + (m.stop - m.start) * x
                }
                None => m.cursor + m.span() / 600.,
            };
            m.seek(at, m.zoom);
            if m.cursor >= m.stop {
                v.playing = false;
            }
            let (page, active) = m.cursor_row()?;
            // A different event on the same page must replace its evidence too.
            let repage = page != v.page || previous != active || change != m.interior(active);
            v.page = page;
            Some((
                m.cursor,
                (m.cursor - m.left) / m.span(),
                (m.cursor - m.start) / (m.stop - m.start),
                m.left != left || !v.playing && fraction.is_none(),
                active,
                repage,
            ))
        })??;
        scene::sync(false);
        if redraw && fraction.is_none() {
            render();
            return Some(());
        }
        if redraw {
            // Preserve the live range input while it owns pointer capture.
            let rows = doc.query_selector(".board").ok()??;
            let html = edit(|v| v.board())?;
            let tmp = doc.create_element("div").ok()?;
            tmp.set_inner_html(&html);
            for name in [".ruler", ".lanes"] {
                let fresh = tmp.query_selector(name).ok()??;
                rows.query_selector(name).ok()??.set_inner_html(&fresh.inner_html());
            }
        }
        if repage {
            // Updating the table must not break pointer capture on the ruler.
            let detail = doc.query_selector(".detail").ok()??;
            let tmp = doc.create_element("div").ok()?;
            tmp.set_inner_html(&edit(|v| v.detail())?);
            // Keep independently expanded source metadata intact.
            let windows = detail.query_selector(".windows").ok()??;
            let expanded = windows.query_selector(".event[open]").ok()?.is_some();
            windows.set_inner_html(&tmp.query_selector(".windows").ok()??.inner_html());
            if expanded && let Some(event) = windows.query_selector(".event").ok()? {
                event.set_attribute("open", "").ok()?;
            }
        }
        if let Some(old) = doc.query_selector(".light-clip[aria-current=true]").ok()? {
            old.set_attribute("aria-current", "false").ok()?
        }
        if let Some(i) = edit(|v| v.light_display()?.play.active(t)).flatten()
            && let Some(el) = doc.query_selector(&format!(".light-clip[data-index='{i}']")).ok()?
        {
            el.set_attribute("aria-current", "true").ok()?
        }
        if let Some(el) = doc.query_selector("tr.current").ok()? {
            el.set_class_name("");
        }
        if let Some(i) = current
            && let Some(el) = doc.query_selector(&format!("tr[data-index='{i}']")).ok()?
        {
            el.set_class_name("current");
        }
        if fraction.is_some() {
            let play = doc.get_element_by_id("play")?;
            play.set_inner_html(crate::panel::PLAY);
            play.set_attribute("aria-label", "播放预览").ok()?;
            play.set_attribute("title", "播放预览 · 同步三维视图").ok()?;
        }
        doc.get_element_by_id("line")?.set_attribute("style", &format!("left:{:.7}%", ratio * 100.)).ok()?;
        doc.get_element_by_id("time")?.set_text_content(Some(&format!("{t:.4}")));
        if fraction.is_none() {
            doc.get_element_by_id("position")?.dyn_into::<HtmlInputElement>().ok()?.set_value_as_number(overall * 1e6);
        }
        Some(())
    })();
    function_result(
        "web::position",
        || json!({"input":{"fraction":fraction,"time_scale":"TAI"},"output":{"changed":result.is_some()},"error":result.is_none()}),
    );
}

pub(super) fn install() -> bool {
    let result = (|| {
        let window = web_sys::window()?;
        let doc = window.document()?;
        let root = doc.get_element_by_id("app")?.dyn_into::<web_sys::HtmlElement>().ok()?;
        let sheet = doc.create_element("style").ok()?;
        sheet.set_text_content(Some(theme::STYLE));
        doc.body()?.append_child(&sheet).ok()?;
        edit(|v| {
            v.brand = doc.get_element_by_id("brand").is_some();
        })?;
        scene::install_camera(&root)?;
        floating::install(&root)?;
        // One delegated listener per event for the lifetime of this page.
        let onclick = Closure::<dyn FnMut(Event)>::new(click);
        root.set_onclick(Some(onclick.as_ref().unchecked_ref()));
        onclick.forget();
        let onchange = Closure::<dyn FnMut(Event)>::new(select);
        root.set_onchange(Some(onchange.as_ref().unchecked_ref()));
        onchange.forget();
        let input = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            if let Some(n) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
                if n.id() == "position" {
                    position(Some(n.value_as_number() / 1e6));
                } else {
                    if n.id() == "offset-ns" {
                        edit(|v| v.schedule_input(&n.value()));
                    } else {
                        edit(|v| v.duration.input(&n.id(), &n.value()));
                    }
                }
            }
        });
        root.set_oninput(Some(input.as_ref().unchecked_ref()));
        input.forget();
        let keys = Closure::<dyn FnMut(KeyboardEvent)>::new(keyboard);
        doc.add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref()).ok()?;
        keys.forget();
        let tick = Closure::<dyn FnMut()>::new(|| {
            if edit(|v| v.playing && !v.space.inflight && !v.busy) == Some(true) {
                scene::sync(true)
            }
        });
        window.set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), 100).ok()?;
        tick.forget();
        Some(())
    })();
    function_result(
        "web::install",
        || json!({"input":{"target":"browser"},"output":{"mounted":result.is_some(),"keyboard":result.is_some()},"error":result.is_none()}),
    );
    result.is_some()
}
