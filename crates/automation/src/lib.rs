//! Local control channel: JSON lines over loopback with a per-session token.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use stkcraft_engine::{Engine, EngineError, ManualSpkLoad, PreparedManualSpk};
#[cfg(test)]
#[path = "../../engine/tests/support/time_fixture.rs"]
mod time_fixture;
use thiserror::Error;

/// Longest request line accepted by the control channel (1 MiB).
pub const MAX_LINE_BYTES: usize = 1_048_576;
/// Upper bound on concurrent control clients; extra connections are closed.
const MAX_CLIENTS: usize = 64;
/// Upper bound on bytes drained after an over-long line before closing the connection.
const MAX_DRAIN_BYTES: usize = 8 * 1_048_576;

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Error)]
pub enum AutomationError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("settings directory is not available")]
    NoSettings,
}

pub struct ControlServer {
    pub port: u16,
    pub token_path: PathBuf,
}

fn settings_dir() -> Option<PathBuf> {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return Some(PathBuf::from(appdata).join("STKCraft"));
    }
    if let Ok(home) = std::env::var("HOME") {
        return Some(PathBuf::from(home).join(".stkcraft"));
    }
    Some(std::env::temp_dir().join("STKCraft"))
}

// The control token only exists on native targets; wasm builds never start the server.
#[allow(clippy::disallowed_methods)]
fn make_token() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let counter = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:016x}{:016x}{:016x}{:016x}", nanos as u64, (nanos >> 64) as u64, u64::from(std::process::id()), counter)
}

pub fn token_path(port: u16) -> Result<PathBuf, AutomationError> {
    let dir = settings_dir().ok_or(AutomationError::NoSettings)?;
    Ok(dir.join(format!("control-token-{port}.txt")))
}

/// Start the loopback control channel on `port`; returns after the listener is bound.
///
/// Pass 0 to bind a random free port; `ControlServer::port` reports the actual port and
/// the token file is named after it.
pub fn start(engine: Arc<Mutex<Engine>>, port: u16) -> Result<ControlServer, AutomationError> {
    start_in(engine, port, None)
}

/// Like start(), but lets tests (and embedding apps) place the token file in `settings_dir`.
pub fn start_in(engine: Arc<Mutex<Engine>>, port: u16, directory: Option<PathBuf>) -> Result<ControlServer, AutomationError> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let port = listener.local_addr()?.port();
    let token = make_token();
    let dir = match directory {
        Some(dir) => dir,
        None => settings_dir().ok_or(AutomationError::NoSettings)?,
    };
    let path = dir.join(format!("control-token-{port}.txt"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(&path, &token)?;
    set_owner_only(&path)?;
    let token_path = path.clone();
    let token_for_thread = token.clone();
    let clients = Arc::new(AtomicUsize::new(0));
    // Limit independent large SPK verification jobs per control server.
    let spk_busy = Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let active = clients.fetch_add(1, Ordering::SeqCst);
            if active >= MAX_CLIENTS {
                clients.fetch_sub(1, Ordering::SeqCst);
                let _ = stream.shutdown(Shutdown::Both);
                continue;
            }
            let engine_for_connection = Arc::clone(&engine);
            let token_for_connection = token_for_thread.clone();
            let clients_for_connection = Arc::clone(&clients);
            let spk_busy_for_connection = Arc::clone(&spk_busy);
            let spawned = std::thread::Builder::new().name("stkcraft-control".to_string()).spawn(move || {
                let _guard = ClientGuard(clients_for_connection);
                let _ = handle(stream, &token_for_connection, &engine_for_connection, &spk_busy_for_connection);
            });
            if spawned.is_err() {
                clients.fetch_sub(1, Ordering::SeqCst);
            }
        }
    });
    Ok(ControlServer { port, token_path })
}

struct ClientGuard(Arc<AtomicUsize>);

impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

enum ReadOutcome {
    Line,
    TooLong,
    Eof,
}

fn handle(stream: TcpStream, token: &str, engine: &Arc<Mutex<Engine>>, spk_busy: &AtomicBool) -> std::io::Result<()> {
    let mut lines = 0usize;
    let result: std::io::Result<()> = (|| {
        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        loop {
            match read_line_limited(&mut reader, &mut buf)? {
                ReadOutcome::Eof => return Ok(()),
                ReadOutcome::TooLong => {
                    let response = json!({
                        "id": Value::Null,
                        "ok": false,
                        "error": {"code": "line_too_long", "message": format!("request line exceeds {MAX_LINE_BYTES} bytes")}
                    });
                    let _ = writeln!(writer, "{response}");
                    let _ = writer.flush();
                    if !drain_to_newline(&mut reader)? {
                        return Ok(());
                    }
                    continue;
                }
                ReadOutcome::Line => {}
            }
            match std::str::from_utf8(&buf) {
                Ok(text) if text.trim().is_empty() => continue,
                Ok(text) => match serde_json::from_str::<Value>(text) {
                    Ok(request) => {
                        lines = lines.saturating_add(1);
                        let response = dispatch_with_spk_prepare(&request, token, engine, spk_busy, Some(reader.get_ref()), ManualSpkLoad::prepare);
                        writeln!(writer, "{response}")?;
                        writer.flush()?;
                    }
                    Err(err) => {
                        let response = json!({
                            "id": Value::Null,
                            "ok": false,
                            "error": {"code": "bad_json", "message": err.to_string()}
                        });
                        let _ = writeln!(writer, "{response}");
                        let _ = writer.flush();
                    }
                },
                Err(err) => {
                    let response = json!({
                        "id": Value::Null,
                        "ok": false,
                        "error": {"code": "bad_json", "message": format!("request is not UTF-8: {err}")}
                    });
                    let _ = writeln!(writer, "{response}");
                    let _ = writer.flush();
                }
            }
        }
    })();
    let _scope = engine.try_lock().ok().and_then(|e| e.debug_trace_scope());
    stkcraft_trace::function_result("automation::handle", || {
        json!({
            "input":{"request_limit_bytes":MAX_LINE_BYTES},"output":{"parsed":lines},"error":result.is_err().then_some("io")
        })
    });
    result
}

fn read_line_limited<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> std::io::Result<ReadOutcome> {
    out.clear();
    loop {
        let (consumed, newline, overflow) = {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                return Ok(if out.is_empty() { ReadOutcome::Eof } else { ReadOutcome::Line });
            }
            match available.iter().position(|&b| b == b'\n') {
                Some(pos) => {
                    if out.len().saturating_add(pos) > MAX_LINE_BYTES {
                        (pos + 1, true, true)
                    } else {
                        out.extend_from_slice(&available[..pos]);
                        (pos + 1, true, false)
                    }
                }
                None => {
                    let len = available.len();
                    if out.len().saturating_add(len) > MAX_LINE_BYTES {
                        (len, false, true)
                    } else {
                        out.extend_from_slice(available);
                        (len, false, false)
                    }
                }
            }
        };
        reader.consume(consumed);
        if newline {
            if out.last() == Some(&b'\r') {
                out.pop();
            }
            return Ok(if overflow { ReadOutcome::TooLong } else { ReadOutcome::Line });
        }
        if overflow {
            return Ok(ReadOutcome::TooLong);
        }
    }
}

fn drain_to_newline<R: BufRead>(reader: &mut R) -> std::io::Result<bool> {
    let mut drained = 0usize;
    loop {
        let (len, found) = {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                return Ok(false);
            }
            (available.len(), available.contains(&b'\n'))
        };
        reader.consume(len);
        drained = drained.saturating_add(len);
        if found {
            return Ok(true);
        }
        if drained > MAX_DRAIN_BYTES {
            return Ok(false);
        }
    }
}

struct SpkPreparationPermit<'a>(&'a AtomicBool);

impl Drop for SpkPreparationPermit<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// TCP has no separate cancel message on this ordered request stream.
/// Peek without consuming a pipelined request. EOF (including a peer write
/// shutdown) means the client has closed its side of the request stream.
struct AnalysisWatch {
    peer: TcpStream,
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
}

impl AnalysisWatch {
    fn stop_reason(&self, check_peer: bool) -> Option<&'static str> {
        #[cfg(not(target_arch = "wasm32"))]
        let expired = self.started.elapsed() >= std::time::Duration::from_secs(60);
        #[cfg(target_arch = "wasm32")]
        let expired = false;
        let reason = if expired {
            Some("timeout")
        } else if !check_peer {
            None
        } else if self.peer.set_nonblocking(true).is_err() {
            Some("analysis_cancelled")
        } else {
            let read = self.peer.peek(&mut [0u8; 1]);
            let open = match read {
                Ok(n) => n > 0,
                Err(e) => matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted),
            };
            (self.peer.set_nonblocking(false).is_err() || !open).then_some("analysis_cancelled")
        };
        stkcraft_trace::function_result("automation::AnalysisWatch::stop_reason", || {
            json!({
               "input":{"timeout_s":60,"check_peer":check_peer},"output":{"continue":reason.is_none()},"error":reason
            })
        });
        reason
    }
}

#[cfg(test)]
fn dispatch(request: &Value, token: &str, engine: &Arc<Mutex<Engine>>, spk_busy: &AtomicBool) -> Value {
    dispatch_with_spk_prepare(request, token, engine, spk_busy, None, ManualSpkLoad::prepare)
}

/// The connection already has a bounded server thread. Do not start another
/// one here. Release the guard before invoking either the solver or the writer.
fn dispatch_analysis(
    id: Value,
    method: &str,
    params: Value,
    engine: &Mutex<Engine>,
    connection: Option<&TcpStream>,
    run: impl FnOnce(stkcraft_engine::AnalysisJob) -> stkcraft_engine::CompletedAnalysis,
) -> Value {
    let mut trace = None;
    let mut class = None;
    let result = (|| {
        let watch = connection
            .map(|peer| {
                let peer = peer.try_clone().map_err(|_| ("analysis_worker", "cannot watch request stream".to_string()))?;
                #[cfg(not(target_arch = "wasm32"))]
                #[allow(clippy::disallowed_methods)]
                let started = std::time::Instant::now();
                Ok::<_, (&'static str, String)>(Arc::new(AnalysisWatch {
                    peer,
                    #[cfg(not(target_arch = "wasm32"))]
                    started,
                }))
            })
            .transpose()?;
        let mut job = {
            let session = engine.lock().map_err(|_| ("poisoned", "engine lock poisoned".to_string()))?;
            trace = session.debug_trace_scope();
            session.prepare_analysis(method, params).map_err(|err| {
                class = Some(stkcraft_engine::error_class(&err));
                let code = if matches!(err, EngineError::AnalysisBusy) { "analysis_busy" } else { "command_failed" };
                (code, err.to_string())
            })?
        };
        if let Some(monitor) = watch.clone() {
            job.set_cancel_probe(move |calls| monitor.stop_reason(calls % 256 == 0).is_some());
        }
        let done = run(job);
        let session = engine.lock().map_err(|_| ("poisoned", "engine lock poisoned".to_string()))?;
        if let Some(reason) = watch.as_ref().and_then(|w| w.stop_reason(true)) {
            return Err((reason, "analysis stopped before publication".into()));
        }
        done.publish(&session).map_err(|err| {
            class = Some(stkcraft_engine::error_class(&err));
            let code = match err {
                EngineError::StaleAnalysis => "stale_analysis",
                EngineError::AnalysisCancelled => "analysis_cancelled",
                EngineError::AnalysisWorker => "analysis_worker",
                _ => "command_failed",
            };
            (code, err.to_string())
        })
    })();
    stkcraft_trace::function_result("automation::dispatch_analysis", || {
        json!({
            "input":{"track":method=="propagate.track","access":method=="access.compute","chart":method=="report.chart","timeline":method=="timeline.compute","preview":method=="report.preview"},
            "output":{"published":result.is_ok()},"error":result.as_ref().err().map(|(code,_)|class.unwrap_or(code))
        })
    });
    match result {
        Ok(value) => json!({"id":id,"ok":true,"result":value}),
        Err((code, message)) => json!({"id":id,"ok":false,"error":{"code":code,"class":class.unwrap_or(code),"message":message}}),
    }
}

fn dispatch_with_spk_prepare(
    request: &Value,
    token: &str,
    engine: &Arc<Mutex<Engine>>,
    spk_busy: &AtomicBool,
    connection: Option<&TcpStream>,
    prepare: impl FnOnce(ManualSpkLoad) -> Result<PreparedManualSpk, EngineError>,
) -> Value {
    let authenticated = request.get("token").and_then(Value::as_str) == Some(token);
    let _trace = if authenticated { engine.try_lock().ok().and_then(|guard| guard.debug_trace_scope()) } else { None };
    let reply = (|| {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        if !authenticated {
            return json!({"id": id, "ok": false, "error": {"code": "unauthorized", "message": "bad token"}});
        }
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        if stkcraft_engine::AnalysisJob::supports(method) {
            return dispatch_analysis(id, method, params, engine, connection, stkcraft_engine::AnalysisJob::run);
        }
        match method {
            "ping" => return json!({"id": id, "ok": true, "result": {"pong": true}}),
            "version" => return json!({"id": id, "ok": true, "result": {"version": env!("CARGO_PKG_VERSION")}}),
            "ui.screenshot" => {
                let path = params.get("path").and_then(Value::as_str).unwrap_or("stkcraft-screenshot.png");
                let width = params.get("width").and_then(Value::as_u64).unwrap_or(1280).clamp(1, 8192) as u32;
                let height = params.get("height").and_then(Value::as_u64).unwrap_or(800).clamp(1, 8192) as u32;
                let result = screenshot(engine, path, width, height);
                return match result {
                    Ok((analytic, orientation)) => {
                        json!({"id": id, "ok": true, "result": {"path": path, "width": width, "height": height, "analyticBodies": analytic, "eopSource": orientation.eop_source,"orientation":orientation.record()}})
                    }
                    Err(message) => json!({"id": id, "ok": false, "error": {"code": "screenshot_failed", "message": message}}),
                };
            }
            _ => {}
        }
        // Only the valid SHA-bearing forms can hash a full SPK. Preserve all other
        // parameter validation in kernel.load, including the private-slot guard.
        let maybe_spk = if method == "kernel.load"
            && params.get("__preparedManualSpk").is_none()
            && matches!(params.get("expectedKind"), None | Some(Value::String(_)))
            && params.get("expectedKind").is_none_or(|value| value.as_str() == Some("spk"))
        {
            params.get("path").and_then(Value::as_str).filter(|value| !value.is_empty()).zip(
                params.get("sha256").and_then(Value::as_str).filter(|value| value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())),
            )
        } else {
            None
        };
        if let Some((path, sha256)) = maybe_spk {
            if spk_busy.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
                return json!({"id": id, "ok": false, "error": {"code": "kernel_busy", "message": "another SPK load is being prepared; retry"}});
            }
            let _permit = SpkPreparationPermit(spk_busy);
            let ticket = match engine.lock() {
                Ok(guard) => guard.begin_manual_spk_load(Path::new(path), sha256),
                Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
            };
            let result = ticket.and_then(prepare);
            let prepared = match result {
                Ok(prepared) => prepared,
                Err(err) => {
                    return json!({"id": id, "ok": false, "error": {"code": "command_failed", "class":stkcraft_engine::error_class(&err), "message": err.to_string()}});
                }
            };
            let mut guard = match engine.lock() {
                Ok(guard) => guard,
                Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
            };
            return match guard.finish_manual_spk_load(prepared) {
                Ok(value) => json!({"id": id, "ok": true, "result": value}),
                Err(err) => {
                    json!({"id": id, "ok": false, "error": {"code": "command_failed", "class":stkcraft_engine::error_class(&err), "message": err.to_string()}})
                }
            };
        }
        let mut guard = match engine.lock() {
            Ok(guard) => guard,
            Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
        };
        match guard.execute(method, &params) {
            Ok(value) => json!({"id": id, "ok": true, "result": value}),
            Err(err) => {
                json!({"id": id, "ok": false, "error": {"code": "command_failed", "class":stkcraft_engine::error_class(&err), "message": err.to_string()}})
            }
        }
    })();
    stkcraft_trace::function_result("automation::dispatch_with_spk_prepare", || {
        json!({
            "input":{"authenticated":authenticated,"has_params":request.get("params").is_some()},
            "output":{"success":reply.get("ok").and_then(Value::as_bool)},"error":reply.pointer("/error/code").and_then(Value::as_str),"class":reply.pointer("/error/class").and_then(Value::as_str)
        })
    });
    reply
}

/// SPK mission states and their attached sensors cannot yet be drawn with
/// coordinate-scale-aware provenance. Refuse export rather than omit them.
pub fn ensure_screenshot_mission_supported(scenario: &stkcraft_scenario::Scenario) -> Result<(), String> {
    if let Some(satellite) = scenario.satellites.iter().find(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_))) {
        return Err(format!(
            "screenshot unavailable: SPK satellite {} and its sensors require coordinate-scale-aware mission states",
            satellite.name
        ));
    }
    Ok(())
}

/// Headless renderers cannot draw structured notices, so incomplete scenes must not be exported silently.
pub fn ensure_screenshot_scene_supported(world: &stkcraft_render::universe::WorldSnapshot) -> Result<(), String> {
    match world.notices.first() {
        Some(stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id }) => {
            Err(format!("screenshot unavailable: {body_id} has no compatible state with kernel parent {kernel_parent_id}"))
        }
        Some(stkcraft_render::SceneNotice::KernelStateUnavailable { body_id, kernel_body_id }) => Err(format!(
            "screenshot unavailable: {body_id} has no state because a loaded SPK describes {kernel_body_id} without a chain to Earth at this epoch"
        )),
        None => Ok(()),
    }
}

/// Element satellites are drawn only from a verified mission state; one without a world object or
/// without its orbit track must refuse the screenshot instead of vanishing from it. The reason is the
/// satellite's own world note (`"{name}: ..."`), or a generic one. Shared by the control-channel and
/// headless screenshots. DEBUG contract `automation::ensure_screenshot_elements_drawn`: element
/// satellite count in; the class (drawn, missing_object or missing_track) and whether a note gave
/// the reason out. Names and note texts are never recorded.
pub fn ensure_screenshot_elements_drawn(
    scenario: &stkcraft_scenario::Scenario,
    world: &stkcraft_render::universe::WorldSnapshot,
) -> Result<(), String> {
    let elements = scenario.satellites.iter().filter(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_)));
    let count = elements.clone().count();
    let missing = elements.clone().find_map(|satellite| {
        if !world.objects.iter().any(|object| object.id == satellite.name) {
            Some((satellite.name.as_str(), "missing_object"))
        } else if !world.paths.iter().any(|path| path.object_id.as_deref() == Some(satellite.name.as_str())) {
            Some((satellite.name.as_str(), "missing_track"))
        } else {
            None
        }
    });
    let note = missing.and_then(|(name, _)| {
        let prefix = format!("{name}: ");
        world.notes.iter().find(|note| note.starts_with(&prefix))
    });
    let class = missing.map_or("drawn", |(_, class)| class);
    stkcraft_trace::function_result(
        "automation::ensure_screenshot_elements_drawn",
        || json!({"input": {"element_satellites": count}, "output": {"class": class, "reason_from_note": note.is_some()}}),
    );
    match missing {
        None => Ok(()),
        Some(_) => Err(format!("screenshot unavailable: {}", note.cloned().unwrap_or_else(|| "element orbit track unavailable".to_string()))),
    }
}

/// Set the scenario time of a headless image through `time.set`, the one engine rule for it (a
/// finite number of minutes from the scenario epoch), so the app's `--minutes` and the CLI
/// `render --minutes` refuse what the control channel refuses. DEBUG contract
/// `automation::set_headless_minutes`: the requested minutes (null when not finite) and whether they
/// are finite in; the class (`set` or `invalid_time`) and the minutes the engine now holds out.
pub fn set_headless_minutes(engine: &mut Engine, minutes: f64) -> Result<(), String> {
    let trace_scope = engine.debug_trace_scope();
    let result = engine.execute("time.set", &json!({"minutes": minutes})).map(|_| ()).map_err(|err| err.to_string());
    stkcraft_trace::function_result("automation::set_headless_minutes", || {
        let requested = if minutes.is_finite() { json!(minutes) } else { Value::Null };
        let class = if result.is_ok() { "set" } else { "invalid_time" };
        json!({"input": {"minutes": requested, "finite": minutes.is_finite()}, "output": {"class": class, "engine_minutes": engine.minutes}})
    });
    drop(trace_scope);
    result
}

/// The checks every headless image runs once its world is built (control-channel `ui.screenshot`,
/// the app's `--screenshot` and the CLI `render`), in one order: record the first world notice with
/// the engine, refuse a scene with a notice (`refused_notice`), then refuse an undrawn element
/// satellite (`refused_elements`). On success it returns the catalog ids of bodies drawn from the
/// analytic ephemeris beside kernel bodies (`WorldSnapshot::analytic_body_ids`). DEBUG contract
/// `automation::check_headless_world`: object, path and notice counts in; the class (`ok`,
/// `refused_notice` or `refused_elements`) and the analytic catalog ids out. Names, note texts and
/// error texts are never recorded.
pub fn check_headless_world(
    engine: &Engine,
    scenario: &stkcraft_scenario::Scenario,
    world: &stkcraft_render::universe::WorldSnapshot,
) -> Result<Vec<&'static str>, (&'static str, String)> {
    let trace_scope = engine.debug_trace_scope();
    let result = (|| {
        if let Some(notice) = world.notices.first() {
            let (body, kernel_body) = notice.bodies();
            engine.record_screenshot_refusal(notice.reason(), body, kernel_body);
        }
        ensure_screenshot_scene_supported(world).map_err(|message| ("refused_notice", message))?;
        ensure_screenshot_elements_drawn(scenario, world).map_err(|message| ("refused_elements", message))?;
        // The PNG cannot explain individual state failures through interactive notes.
        if world.unresolved_objects != 0 {
            return Err(("refused_object", "screenshot unavailable: a mission object has no state at the requested time".to_string()));
        }
        Ok(world.analytic_body_ids())
    })();
    stkcraft_trace::function_result("automation::check_headless_world", || {
        let input = json!({"objects": world.objects.len(), "paths": world.paths.len(), "notices": world.notices.len(),"epoch_tai":world.orientation.epoch_tai,"unresolved_objects":world.unresolved_objects});
        match &result {
            Ok(analytic) => json!({"input": input, "output": {"class": "ok", "analytic_bodies": analytic}}),
            Err((class, _)) => json!({"input": input, "output": {"class": class, "analytic_bodies": []}}),
        }
    });
    drop(trace_scope);
    result
}

/// Engine inputs a screenshot depends on. Trajectories are sampled without the engine lock, so
/// they are read before and after sampling and must agree.
#[derive(Clone, Debug, PartialEq)]
struct ScreenshotInputs {
    epoch: stkcraft_time::Epoch,
    kernel_generation: usize,
    scene_revision: Option<stkcraft_engine::SceneRevision>,
}

impl ScreenshotInputs {
    fn of(engine: &Engine) -> Result<Self, String> {
        Ok(Self {
            epoch: engine.current_epoch().map_err(|err| err.to_string())?,
            kernel_generation: engine.kernel_generation(),
            scene_revision: engine.scene_revision(),
        })
    }
}

/// Refuse a screenshot whose scenario, time or loaded kernels changed while it sampled
/// trajectories, so the PNG never mixes states from two engine revisions.
fn ensure_screenshot_inputs_unchanged(before: &ScreenshotInputs, after: &ScreenshotInputs) -> Result<(), String> {
    let epoch_changed = before.epoch != after.epoch;
    let kernels_changed = before.kernel_generation != after.kernel_generation;
    let scene_changed = before.scene_revision != after.scene_revision;
    if epoch_changed || kernels_changed || scene_changed {
        return Err("scenario, time or loaded kernels changed while sampling; retry screenshot".into());
    }
    Ok(())
}

/// Control-channel screenshot. On success returns the catalog ids of bodies drawn from the analytic
/// ephemeris beside kernel bodies (`WorldSnapshot::analytic_body_ids`), the same list the GUI export
/// labels; the 3D raster itself carries no text. DEBUG contract `automation::screenshot`: pixel
/// size, scenario epoch (TAI) and kernel generation in; an outcome class and the analytic catalog
/// ids out. The output path, object names and error texts are never recorded.
fn screenshot(
    engine: &Arc<Mutex<Engine>>,
    path: &str,
    width: u32,
    height: u32,
) -> Result<(Vec<&'static str>, stkcraft_scenario::OrientationAt), String> {
    let (trace_scope, epoch_tai, kernel_generation) = match engine.lock() {
        Ok(guard) => (guard.debug_trace_scope(), guard.current_epoch().ok().and_then(|epoch| epoch.parts().ok()), Some(guard.kernel_generation())),
        Err(_) => (None, None, None),
    };
    let result: Result<_, (&'static str, String)> = (|| {
        let scene = |message: String| ("scene_error", message);
        let guard = engine.lock().map_err(|_| scene("engine lock poisoned".to_string()))?;
        let scenario = guard.scenario.as_ref().ok_or_else(|| ("no_scenario", "no scenario loaded".to_string()))?;
        ensure_screenshot_mission_supported(scenario).map_err(|message| ("refused_spk", message))?;
        let has_kernel_bodies = !guard.scene_states().map_err(|err| scene(err.to_string()))?.body_positions.is_empty();
        let before = ScreenshotInputs::of(&guard).map_err(scene)?;
        let queries = if !has_kernel_bodies {
            Vec::new()
        } else {
            // The screenshot camera (`Camera3d::default()`) is an Earth globe, so it asks for the hosts
            // every globe about Earth asks for.
            stkcraft_render::trajectory_hosts(stkcraft_render::TrajectoryView::Globe, "earth")
                .into_iter()
                .map(|host| guard.prepare_body_trajectories(&host).map_err(|err| scene(err.to_string())))
                .collect::<Result<Vec<_>, _>>()?
        };
        drop(guard);
        let trajectories = queries.iter().map(|query| query.sample().map_err(|err| scene(err.to_string()))).collect::<Result<Vec<_>, _>>()?;
        let guard = engine.lock().map_err(|_| scene("engine lock poisoned".to_string()))?;
        let after = ScreenshotInputs::of(&guard).map_err(|message| ("inputs_changed", message))?;
        ensure_screenshot_inputs_unchanged(&before, &after).map_err(|message| ("inputs_changed", message))?;
        let mission = guard.mission_snapshot();
        // The same scene inputs as every other entry; the trajectories were sampled above without the lock.
        let mut inputs = guard.scene_inputs(Some(&mission), &[]).map_err(|err| scene(err.to_string()))?;
        inputs.body_trajectories = trajectories;
        let options = stkcraft_render::SceneOptions::from_inputs(inputs);
        let scenario = guard.scenario.as_ref().ok_or_else(|| ("no_scenario", "no scenario loaded".to_string()))?;
        // Scenario objects can change while the lock is released for sampling.
        ensure_screenshot_mission_supported(scenario).map_err(|message| ("refused_spk", message))?;
        guard.check_source_output(Path::new(path)).map_err(|err| ("refused_source", err.to_string()))?;
        let world = stkcraft_render::universe::WorldSnapshot::build_with_resolvers(
            scenario,
            guard.minutes,
            &options,
            &|name, frame, minutes| mission.mission_state(name, frame, minutes),
            &|body, minutes| guard.mission_host_position(body, minutes),
        )
        .map_err(|err| scene(err.to_string()))?;
        // The checks every headless image shares; on success the bodies drawn from the analytic
        // ephemeris beside kernel bodies, as the GUI export labels them.
        let analytic = check_headless_world(&guard, scenario, &world)?;
        drop(mission);
        drop(guard);
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| ("io_error", format!("cannot create screenshot directory: {err}")))?;
            }
        }
        stkcraft_render::universe::render_png(&world, &stkcraft_render::universe::Camera3d::default(), width, height, None, Path::new(path))
            .map_err(|err| ("render_error", err.to_string()))?;
        Ok((analytic, world.orientation))
    })();
    stkcraft_trace::function_result("automation::screenshot", || {
        let input =
            json!({"width_px": width, "height_px": height, "epoch_tai": epoch_tai, "time_scale": "TAI", "kernel_generation": kernel_generation});
        match &result {
            Ok((analytic, eop)) => {
                json!({"input": input, "output": {"outcome": "written", "analytic_bodies": analytic, "eop_source": eop.eop_source,"orientation":eop.record()}})
            }
            Err((class, _)) => json!({"input": input, "output": {"outcome": class, "analytic_bodies": []}}),
        }
    });
    drop(trace_scope);
    result.map_err(|(_, message)| message)
}

fn set_owner_only(path: &Path) -> std::io::Result<()> {
    let _ = path;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

#[cfg(test)]
mod background_spk_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use sha2::Digest;
    use std::sync::mpsc;

    const HASH: &str = "2989b5bc64ad91b37a7fe6759c0690b316d06d927ffb17717cd3560d2360385b";

    #[test]
    fn screenshot_rejects_mixed_scale_notice_before_writing() {
        let path = fixture();
        let output = path.parent().unwrap().join("existing.png");
        std::fs::write(&output, b"unchanged").unwrap();
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        crate::time_fixture::load(&mut engine);
        engine.execute("kernel.load", &json!({"path":path,"sha256":HASH})).unwrap();
        let result = screenshot(&Arc::new(Mutex::new(engine)), output.to_str().unwrap(), 64, 64);
        let error = result.expect_err("a screenshot with a missing mixed-scale child must be rejected");
        assert!(error.contains("moon") && error.contains("earth"), "{error}");
        assert_eq!(std::fs::read(&output).unwrap(), b"unchanged");
    }

    /// With kernel body positions, the control-channel screenshot (an Earth globe) asks the shared
    /// host rule for its trajectory hosts, the same Earth and Sun every Earth globe asks for.
    #[test]
    fn screenshot_asks_the_shared_rule_for_earth_globe_trajectory_hosts() {
        #[derive(Default)]
        struct HostCapture(Mutex<Vec<Value>>);
        impl stkcraft_trace::Sink for HostCapture {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _event: &'static str, fields: Value) {
                self.0.lock().unwrap().push(fields);
            }
        }
        let path = fixture();
        let output = path.parent().unwrap().join("hosts.png");
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        crate::time_fixture::load(&mut engine);
        engine.execute("kernel.load", &json!({"path":path,"sha256":HASH})).unwrap();
        assert!(!engine.scene_states().unwrap().body_positions.is_empty(), "the fixture gives kernel body positions");
        let sink = Arc::new(HostCapture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let _ = screenshot(&Arc::new(Mutex::new(engine)), output.to_str().unwrap(), 64, 64);
        drop(guard);
        let records = sink.0.lock().unwrap();
        let hosts: Vec<&Value> = records.iter().filter(|record| record["function"] == "render::trajectory_hosts").collect();
        assert_eq!(hosts.len(), 1, "{hosts:?}");
        assert_eq!(hosts[0]["input"]["view"], "globe");
        assert_eq!(hosts[0]["output"]["hosts"], json!(["earth", "sun"]));
        assert_eq!(
            hosts[0]["output"]["hosts"],
            json!(stkcraft_render::trajectory_hosts(stkcraft_render::TrajectoryView::Globe, "earth")),
            "the same hosts as the GUI globe and the app screenshot about Earth"
        );
    }

    fn fixture() -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("stkcraft-automation-spk-{}-{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("verified.kernel");
        let mut bytes = vec![0u8; 9216];
        bytes[..8].copy_from_slice(b"DAF/SPK ");
        for (offset, value) in [(8, 2i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1040)] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (offset, value) in [(1024, 0.0f64), (1032, 0.0), (1040, 1.0), (1048, -60.0), (1056, 60.0)] {
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in [7000.0f64, 0.0, 0.0, 0.0, 7.5, 0.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0, -60.0, 60.0, 1.0, 2.0].iter().enumerate() {
            let offset = 8192 + index * 8;
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn control_shares_engine_error_classes_on_direct_and_worker_paths() {
        let session = Arc::new(Mutex::new(Engine::new()));
        let busy = AtomicBool::new(false);
        for (method, params, class) in [
            ("timeline.list", json!({}), "no_scenario"),
            ("timeline.compute", json!({"name":"absent"}), "no_scenario"),
            ("report.preview", json!({"kind":"object","path":null}), "invalid_params"),
        ] {
            let request = json!({"id":9,"token":"t","method":method,"params":params});
            let reply = dispatch(&request, "t", &session, &busy);
            assert_eq!(reply["error"]["code"], "command_failed");
            assert_eq!(reply["error"]["class"], class);
            assert!(reply.get("result").is_none());
        }
    }

    #[test]
    fn track_control_requests_share_the_background_permit_and_fail_on_stale_inputs() {
        let mut engine = Engine::new();
        engine.execute("scenario.new", &json!({"name":"YARL"})).unwrap();
        engine.execute("object.create.facility", &json!({"name":"YARL","body":"earth","lat":-29.0464,"lon":115.3467,"height":0.244})).unwrap();
        let shared = Arc::new(Mutex::new(engine));
        let busy = AtomicBool::new(false);
        let args = json!({"name":"YARL","frame":"ecef","fromMinutes":-1.,"toMinutes":1.,"sampleSeconds":37.});
        let run = json!({"id":2,"token":"t","method":"propagate.track","params":args});
        let reply = dispatch_analysis(json!(1), "propagate.track", args, &shared, None, |job| {
            assert!(shared.try_lock().is_ok());
            assert_eq!(dispatch(&run, "t", &shared, &busy)["error"]["code"], "analysis_busy");
            assert_eq!(dispatch(&json!({"id":3,"token":"t","method":"scenario.info"}), "t", &shared, &busy)["ok"], true);
            let done = job.run();
            let edit = json!({"id":4,"token":"t","method":"scenario.set","params":{"startMinutes":0.,"stopMinutes":1.}});
            assert_eq!(dispatch(&edit, "t", &shared, &busy)["ok"], true);
            done
        });
        assert_eq!(reply["error"]["code"], "stale_analysis");
        let retry = dispatch(&run, "t", &shared, &busy);
        assert_eq!(retry["result"]["points"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn analysis_unlocks_before_work_and_rejects_replaced_scene() {
        let mut session = Engine::new();
        session.execute("scenario.demo", &Value::Null).unwrap();
        let shared = Arc::new(Mutex::new(session));
        let busy = AtomicBool::new(false);
        let params = json!({"from":"Goldstone","to":"ISS (ZARYA)","startMinutes":0,"stopMinutes":10});
        let request = json!({"id":8,"token":"t","method":"access.compute","params":params});
        let reply = dispatch_analysis(json!(7), "access.compute", params, &shared, None, |job| {
            assert!(shared.try_lock().is_ok());
            assert_eq!(dispatch(&request, "bad", &shared, &busy)["error"]["code"], "unauthorized");
            assert_eq!(dispatch(&request, "t", &shared, &busy)["error"]["code"], "analysis_busy");
            let other = json!({"id":9,"token":"t","method":"scenario.new","params":{"name":"next"}});
            assert_eq!(dispatch(&other, "t", &shared, &busy)["ok"], true);
            job.run()
        });
        assert_eq!(reply["id"], 7);
        assert_eq!(reply["error"]["code"], "stale_analysis");
        assert!(reply.get("result").is_none());
        assert_eq!(dispatch(&request, "t", &shared, &busy)["error"]["code"], "command_failed");
    }

    #[test]
    fn closing_request_stream_before_publication_does_not_replace_an_export() {
        let dir = std::env::temp_dir().join(format!("stkcraft-disconnect-{}-{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)));
        let shared = Arc::new(Mutex::new(Engine::new()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("out.csv");
        std::fs::write(&path, b"previous").unwrap();
        shared.lock().unwrap().execute("scenario.demo", &Value::Null).unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        let request = json!({"id":1,"token":"t","method":"report.generate","params":{
            "kind":"access","from":"Goldstone","to":"ISS (ZARYA)","fromMinutes":0,"toMinutes":60,
            "stepSeconds":1.0,"toleranceSeconds":0.1,"format":"csv","path":path
        }});
        client.shutdown(Shutdown::Write).unwrap();
        server.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        assert_eq!(server.peek(&mut [0; 1]).unwrap(), 0);
        // Assert the dispatch result on the server. A disconnected client
        // cannot be assumed to receive even the cancellation acknowledgement.
        let response = dispatch_with_spk_prepare(&request, "t", &shared, &AtomicBool::new(false), Some(&server), ManualSpkLoad::prepare);
        assert_eq!(response["error"]["code"], "analysis_cancelled");
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::disallowed_methods)]
    fn analysis_budget_and_eof_after_staging_are_checked_before_publish() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        let watch = AnalysisWatch {
            peer: server.try_clone().unwrap(),
            started: std::time::Instant::now().checked_sub(std::time::Duration::from_secs(61)).unwrap(),
        };
        assert_eq!(watch.stop_reason(false), Some("timeout"));
        let mut engine = Engine::new();
        engine.execute("scenario.demo", &Value::Null).unwrap();
        let path = std::env::temp_dir().join(format!(
            "stkcraft-late-disconnect-{}-{}.csv",
            std::process::id(),
            TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, b"preserved").unwrap();
        let params = json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":60,"path":path});
        let mut job = engine.prepare_analysis("report.generate", params.clone()).unwrap();
        job.set_cancel_probe(move |_| watch.stop_reason(false).is_some());
        assert!(matches!(job.run().publish(&engine), Err(EngineError::AnalysisCancelled)));
        let shared = Mutex::new(engine);
        let reply = dispatch_analysis(json!(1), "report.generate", params, &shared, Some(&server), |job| {
            let done = job.run();
            client.shutdown(Shutdown::Write).unwrap();
            server.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            assert_eq!(server.peek(&mut [0; 1]).unwrap(), 0);
            done
        });
        assert_eq!(reply["error"]["code"], "analysis_cancelled");
        assert_eq!(std::fs::read(&path).unwrap(), b"preserved");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn analysis_reconnect_returns_new_scenario_only() {
        let dir =
            std::env::temp_dir().join(format!("stkcraft-analysis-session-{}-{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)));
        let engine = Arc::new(Mutex::new(Engine::new()));
        let server = start_in(engine.clone(), 0, Some(dir.clone())).unwrap();
        let token = std::fs::read_to_string(&server.token_path).unwrap();
        let request = |id: u32, method: &str, params: Value| {
            let socket = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
            socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(socket);
            writeln!(reader.get_mut(), "{}", json!({"id":id,"token":token,"method":method,"params":params})).unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let response: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(response["id"], id);
            response
        };
        assert_eq!(request(1, "scenario.demo", Value::Null)["ok"], true);
        let params = json!({"kind":"orbit","target":"ISS (ZARYA)","fromMinutes":0,"toMinutes":10});
        let direct = engine.lock().unwrap().execute("report.generate", &params).unwrap();
        assert_eq!(request(2, "report.generate", params.clone())["result"], direct);
        assert_eq!(request(3, "scenario.new", json!({"name":"next"}))["ok"], true);
        let reply = request(2, "report.generate", params);
        assert_eq!(reply["error"]["code"], "command_failed");
        assert!(reply.get("result").is_none());
        std::fs::remove_file(server.token_path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn spk_preparation_releases_engine_lock_and_rejects_stale() {
        let path = fixture();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let engine_worker = Arc::clone(&engine);
        let busy = Arc::new(AtomicBool::new(false));
        let worker_busy = Arc::clone(&busy);
        let request = json!({"id":7,"token":"t","method":"kernel.load","params":{"path":path,"sha256":HASH}});
        let (started_tx, started_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            dispatch_with_spk_prepare(&request, "t", &engine_worker, &worker_busy, None, |ticket| {
                started_tx.send(()).unwrap();
                resume_rx.recv().unwrap();
                ticket.prepare()
            })
        });
        started_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let text_path = path.parent().unwrap().join("other.tls");
        std::fs::write(&text_path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
        {
            let mut guard = engine.try_lock().expect("SPK preparation must not hold the engine lock");
            let digest = format!("{:x}", sha2::Sha256::digest(std::fs::read(&text_path).unwrap()));
            guard.execute("kernel.load", &json!({"path":text_path,"expectedKind":"non-spk","sha256":digest})).unwrap();
        }
        resume_tx.send(()).unwrap();
        let result = worker.join().unwrap();
        assert_eq!(result["id"], 7);
        assert_eq!(result["ok"], false);
        assert!(result["error"]["message"].as_str().unwrap().contains("kernel set changed"));
        assert_eq!(engine.lock().unwrap().kernel_generation(), 1);
        assert!(!busy.load(Ordering::Acquire), "stale failure must release the permit");
    }

    #[test]
    fn spk_response_and_invalid_requests_keep_command_semantics() {
        let path = fixture();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let busy = AtomicBool::new(false);
        let request = |params: Value| json!({"id":42,"token":"t","method":"kernel.load","params":params});
        for params in [
            json!({"path":path}),
            json!({"path":path,"sha256":HASH,"expectedKind":"non-spk"}),
            json!({"path":path,"sha256":"invalid"}),
            json!({"path":path,"sha256":HASH,"expectedKind":null}),
            json!({"path":path,"sha256":HASH,"__preparedManualSpk":true}),
        ] {
            assert_eq!(dispatch(&request(params), "t", &engine, &busy)["ok"], false);
            assert_eq!(engine.lock().unwrap().kernel_generation(), 0);
        }
        let response = dispatch(&request(json!({"path":path,"sha256":HASH,"expectedKind":"spk"})), "t", &engine, &busy);
        assert_eq!(response["id"], 42);
        assert_eq!(response["ok"], true);
        assert_eq!(response["result"]["kind"], "spk");
        assert_eq!(response["result"]["sourceKind"], "user-supplied");
        assert_eq!(engine.lock().unwrap().kernel_generation(), 1);
    }

    #[test]
    fn mission_identity_control_socket_preserves_vallado_state_and_report_source() {
        // Vallado et al. AIAA 2006-6753 Rev. 3, case 00005 at +360 min.
        let dir =
            std::env::temp_dir().join(format!("stkcraft-state-channel-{}-{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let server = start_in(engine, 0, Some(dir.clone())).unwrap();
        let token = std::fs::read_to_string(&server.token_path).unwrap();
        let socket = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(socket);
        let mut request = |id: u32, method: &str, params: Value| {
            let message = json!({"id":id,"token":token,"method":method,"params":params});
            writeln!(reader.get_mut(), "{message}").unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["id"], id);
            assert_eq!(reply["ok"], true, "{method}");
            reply["result"].clone()
        };
        request(1, "scenario.new", json!({"name":"Vallado"}));
        request(2, "scenario.set", json!({"epoch":"2000-06-27T18:50:19.733568Z","durationMinutes":720}));
        request(
            3,
            "object.create.satellite",
            json!({
                "name":"Vanguard","body":"earth",
                "line1":"1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
                "line2":"2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667"
            }),
        );
        let state = request(4, "object.state", json!({"name":"Vanguard","frame":"teme","minutes":360}));
        assert_eq!(state["frame"], "teme");
        assert_eq!(state["velocityUnit"], "km/s");
        assert!((state["vx"].as_f64().unwrap() - 4.741887409).abs() <= 1e-7);
        assert_eq!(state["stateContext"]["sources"][0]["contentSha256"], "fc7914d7338116083b25bef90b3c0a6b20345bbb2c76993b84891857fc653419");
        let orbit = request(5, "report.generate", json!({"kind":"orbit","target":"Vanguard","fromMinutes":360,"toMinutes":361}));
        assert_eq!(orbit["stateContext"]["sources"], state["stateContext"]["sources"]);
        assert_eq!(orbit["stateContext"]["sampleTai"][0], state["epochTai"]);
        drop(reader);
        std::fs::remove_file(server.token_path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn control_socket_returns_ordered_load_and_list_responses() {
        let path = fixture();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let server = start_in(Arc::clone(&engine), 0, Some(path.parent().unwrap().to_path_buf())).unwrap();
        let token = std::fs::read_to_string(&server.token_path).unwrap();
        let mut socket = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        socket.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let first = json!({"id": 1, "token": token, "method":"kernel.load", "params":{"path":path,"sha256":HASH}});
        let second = json!({"id": 2, "token": token, "method":"kernel.list"});
        writeln!(socket, "{first}\n{second}").unwrap();
        let mut reader = BufReader::new(socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let loaded: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(loaded["id"], 1);
        assert_eq!(loaded["ok"], true);
        line.clear();
        reader.read_line(&mut line).unwrap();
        let listed: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(listed["id"], 2);
        assert_eq!(listed["result"]["count"], 1);
    }

    #[test]
    fn concurrent_spk_preparations_are_bounded_and_permit_is_released() {
        let first = fixture();
        let second = fixture();
        let engine = Arc::new(Mutex::new(Engine::new()));
        let busy = Arc::new(AtomicBool::new(false));
        let worker_busy = Arc::clone(&busy);
        let request = |path: &Path, sha: &str| json!({"id":1,"token":"t","method":"kernel.load","params":{"path":path,"sha256":sha}});
        let worker_engine = Arc::clone(&engine);
        let worker_request = request(&first, HASH);
        let (start_tx, start_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            dispatch_with_spk_prepare(&worker_request, "t", &worker_engine, &worker_busy, None, |ticket| {
                start_tx.send(()).unwrap();
                resume_rx.recv().unwrap();
                ticket.prepare()
            })
        });
        start_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let competing_engine = Arc::clone(&engine);
        let competing_busy = Arc::clone(&busy);
        let competing_request = request(&second, HASH);
        let (response_tx, response_rx) = mpsc::channel();
        let competitor = std::thread::spawn(move || {
            let _ = response_tx.send(dispatch(&competing_request, "t", &competing_engine, &competing_busy));
        });
        let immediate = response_rx.recv_timeout(std::time::Duration::from_secs(2));
        resume_tx.send(()).unwrap();
        assert_eq!(worker.join().unwrap()["ok"], true);
        competitor.join().unwrap();
        let busy_response = immediate.expect("busy response must not wait for preparation or the engine lock");
        assert_eq!(busy_response["error"]["code"], "kernel_busy");
        let invalid = dispatch(&request(&second, &"0".repeat(64)), "t", &engine, &busy);
        assert_eq!(invalid["ok"], false);
        let loaded = dispatch(&request(&second, HASH), "t", &engine, &busy);
        assert_eq!(loaded["ok"], true);
        assert_eq!(engine.lock().unwrap().kernel_generation(), 2);
        let panic_engine = Arc::clone(&engine);
        let panic_busy = Arc::clone(&busy);
        let panic_request = request(&fixture(), HASH);
        let panic_thread = std::thread::spawn(move || {
            dispatch_with_spk_prepare(&panic_request, "t", &panic_engine, &panic_busy, None, |_| panic!("test unwinding releases the permit"))
        });
        assert!(panic_thread.join().is_err());
        assert!(!busy.load(Ordering::Acquire));
    }
}

#[cfg(test)]
mod scene_notice_tests {
    #[test]
    fn screenshot_refuses_a_kernel_described_body_without_state() {
        let scenario = stkcraft_scenario::Scenario::sample();
        let options = stkcraft_render::SceneOptions::new()
            .with_body_position("earth", scenario.body_origin_icrf(stkcraft_scenario::BodyId::Earth, 0.0).unwrap())
            .with_body_position("moon", scenario.body_origin_icrf(stkcraft_scenario::BodyId::Moon, 0.0).unwrap())
            .with_kernel_unavailable_body("mars");
        let world = stkcraft_render::universe::WorldSnapshot::build_with_resolvers(
            &scenario,
            0.0,
            &options,
            &|name, frame, minutes| scenario.object_state(name, frame, minutes),
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap();
        let error = super::ensure_screenshot_scene_supported(&world).unwrap_err();
        assert!(error.contains("describes mars without a chain to Earth"), "{error}");
        let labelled = stkcraft_render::universe::WorldSnapshot::build_with_resolvers(
            &scenario,
            0.0,
            &stkcraft_render::SceneOptions::new()
                .with_body_position("earth", scenario.body_origin_icrf(stkcraft_scenario::BodyId::Earth, 0.0).unwrap())
                .with_body_position("moon", scenario.body_origin_icrf(stkcraft_scenario::BodyId::Moon, 0.0).unwrap()),
            &|name, frame, minutes| scenario.object_state(name, frame, minutes),
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap();
        assert!(super::ensure_screenshot_scene_supported(&labelled).is_ok(), "labelled analytic bodies do not block the screenshot");
    }
}

#[cfg(test)]
mod screenshot_reply_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use sha2::Digest;

    #[derive(Default)]
    struct TraceCapture(Mutex<Vec<Value>>);

    impl stkcraft_trace::Sink for TraceCapture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    const ET_SPAN: f64 = 1.0e9;
    /// Earth-Moon barycentre about the SSB, Earth and Moon about the barycentre (km, km/s at ET 0).
    const EMB_SSB: (i32, i32, [f64; 3], [f64; 3]) = (3, 0, [-26_543_210.0, 132_876_540.0, 57_612_300.0], [-29.71, -5.03, -2.18]);
    const EARTH_EMB: (i32, i32, [f64; 3], [f64; 3]) = (399, 3, [-4_671.2, 1_203.8, 520.6], [-0.0121, -0.0105, -0.0040]);
    const MOON_EMB: (i32, i32, [f64; 3], [f64; 3]) = (301, 3, [379_560.4, -97_830.1, -42_310.7], [0.985, 0.851, 0.325]);

    /// One SPK type 9 segment (two records on the line p + v * ET) of `target` about `center`, J2000.
    fn spk_bytes((target, center, position, velocity): (i32, i32, [f64; 3], [f64; 3])) -> Vec<u8> {
        fn i32_at(bytes: &mut [u8], offset: usize, value: i32) {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        fn f64_at(bytes: &mut [u8], offset: usize, value: f64) {
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        let mut bytes = vec![0u8; 1024 * 9];
        bytes[..8].copy_from_slice(b"DAF/SPK ");
        i32_at(&mut bytes, 8, 2);
        i32_at(&mut bytes, 12, 6);
        i32_at(&mut bytes, 76, 2);
        f64_at(&mut bytes, 1024, 0.0);
        f64_at(&mut bytes, 1032, 0.0);
        f64_at(&mut bytes, 1040, 1.0);
        let summary = 1048;
        f64_at(&mut bytes, summary, -ET_SPAN);
        f64_at(&mut bytes, summary + 8, ET_SPAN);
        for (offset, value) in [(16, target), (20, center), (24, 1), (28, 9), (32, 1025), (36, 1040)] {
            i32_at(&mut bytes, summary + offset, value);
        }
        let data = 8192;
        let mut word = data;
        for time in [-ET_SPAN, ET_SPAN] {
            let at = |axis: usize| position[axis] + velocity[axis] * time;
            for value in [at(0), at(1), at(2), velocity[0], velocity[1], velocity[2]] {
                f64_at(&mut bytes, word, value);
                word += 8;
            }
        }
        // NAIF type 9 layout after the states: the epochs, the degree (1) and N (2).
        for value in [-ET_SPAN, ET_SPAN, 1.0, 2.0] {
            f64_at(&mut bytes, word, value);
            word += 8;
        }
        bytes
    }

    /// Sample scenario with the LSK fixture and the given synthetic SPK segments loaded.
    fn engine_with(tag: &str, edges: &[(i32, i32, [f64; 3], [f64; 3])]) -> (Engine, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("stkcraft-screenshot-{tag}-{}-{}", std::process::id(), TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        crate::time_fixture::load(&mut engine);
        for edge in edges {
            let bytes = spk_bytes(*edge);
            let path = dir.join(format!("edge_{}_{}.bsp", edge.0, edge.1));
            std::fs::write(&path, &bytes).unwrap();
            engine.execute("kernel.load", &json!({"path": path, "sha256": format!("{:x}", sha2::Sha256::digest(&bytes))})).unwrap();
        }
        (engine, dir)
    }

    fn screenshot_records(sink: &TraceCapture) -> Vec<Value> {
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == "automation::screenshot").cloned().collect()
    }

    #[test]
    fn screenshot_reports_analytic_bodies_beside_kernel_bodies() {
        let (engine, dir) = engine_with("labelled", &[EMB_SSB, EARTH_EMB, MOON_EMB]);
        let generation = engine.kernel_generation();
        let shared = Arc::new(Mutex::new(engine));
        let output = dir.join("labelled.png");
        let sink = Arc::new(TraceCapture::default());
        let trace = stkcraft_trace::install(sink.clone());
        let (analytic, eop) = screenshot(&shared, output.to_str().unwrap(), 64, 64).unwrap();
        assert_eq!(eop.eop_source, "zero_default", "the sample scenario has no EOP");
        drop(trace);
        assert!(analytic.contains(&"sun") && analytic.contains(&"mars"), "analytic bodies beside the kernel Earth and Moon: {analytic:?}");
        assert!(!analytic.contains(&"earth") && !analytic.contains(&"moon"), "kernel bodies are not analytic: {analytic:?}");
        assert_eq!(&std::fs::read(&output).unwrap()[..4], b"\x89PNG");
        let records = screenshot_records(&sink);
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0]["output"]["outcome"], "written");
        assert_eq!(records[0]["output"]["analytic_bodies"], json!(analytic));
        assert_eq!(records[0]["output"]["eop_source"], "zero_default");
        assert_eq!(records[0]["input"]["kernel_generation"], generation);
        assert_eq!(records[0]["input"]["time_scale"], "TAI");
        assert!(records[0]["input"]["epoch_tai"].is_object() || records[0]["input"]["epoch_tai"].is_array(), "{}", records[0]);
        let text = records[0].to_string();
        assert!(
            !text.contains(&dir.display().to_string()) && !text.contains("labelled.png") && !text.contains("ISS"),
            "path or name in trace: {text}"
        );
        // The control-channel reply carries the same list.
        let request = json!({"id": 9, "token": "t", "method": "ui.screenshot", "params": {"path": output, "width": 64, "height": 64}});
        let reply = dispatch(&request, "t", &shared, &AtomicBool::new(false));
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(reply["result"]["analyticBodies"], json!(analytic));
        assert_eq!(reply["result"]["eopSource"], "zero_default");
        assert_eq!(reply["result"]["orientation"], eop.record());
        shared.lock().unwrap().execute("eop.set", &json!({"ut1MinusUtcS": -0.2, "xpArcsec": 0.1, "ypArcsec": 0.3})).unwrap();
        let provided = dispatch(&request, "t", &shared, &AtomicBool::new(false));
        assert_eq!(provided["ok"], true, "{provided}");
        assert_eq!(provided["result"]["eopSource"], "provided", "the reply follows eop.set");
        assert_eq!(provided["result"]["orientation"]["ut1MinusUtcS"], -0.2);
        assert!(provided["result"]["orientation"]["quality"].is_null());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refused_screenshots_are_traced_by_class_and_write_nothing() {
        // A kernel Earth without the Moon leaves an analytic child under a kernel parent.
        let (engine, dir) = engine_with("refused", &[EMB_SSB, EARTH_EMB]);
        let shared = Arc::new(Mutex::new(engine));
        let output = dir.join("refused.png");
        let sink = Arc::new(TraceCapture::default());
        let trace = stkcraft_trace::install(sink.clone());
        let refused = screenshot(&shared, output.to_str().unwrap(), 64, 64).unwrap_err();
        let empty = screenshot(&Arc::new(Mutex::new(Engine::new())), output.to_str().unwrap(), 64, 64).unwrap_err();
        drop(trace);
        assert!(refused.contains("moon"), "{refused}");
        assert!(empty.contains("no scenario"), "{empty}");
        assert!(!output.exists(), "a refused screenshot wrote a file");
        let records = screenshot_records(&sink);
        assert_eq!(records.len(), 2, "{records:?}");
        assert_eq!(records[0]["output"]["outcome"], "refused_notice");
        assert_eq!(records[0]["output"]["analytic_bodies"], json!([]));
        assert_eq!(records[1]["output"]["outcome"], "no_scenario");
        assert!(records[1]["input"]["epoch_tai"].is_null());
        for record in &records {
            let text = record.to_string();
            assert!(!text.contains("refused.png") && !text.contains("moon"), "path or error text in trace: {text}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn inputs_guard_refuses_each_changed_field() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let before = ScreenshotInputs::of(&engine).unwrap();
        assert!(ensure_screenshot_inputs_unchanged(&before, &before.clone()).is_ok());
        engine.minutes += 1.0;
        let mut epoch = before.clone();
        epoch.epoch = ScreenshotInputs::of(&engine).unwrap().epoch;
        assert_ne!(epoch.epoch, before.epoch);
        engine.minutes -= 1.0;
        let mut generation = before.clone();
        generation.kernel_generation += 1;
        engine.execute("object.create.facility", &json!({"name": "GUARD", "body": "earth", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        let edited = ScreenshotInputs::of(&engine).unwrap();
        assert_ne!(edited.scene_revision, before.scene_revision, "an edit changes the scene revision");
        let mut revision = before.clone();
        revision.scene_revision = edited.scene_revision;
        for (what, changed) in [("epoch", epoch), ("kernel generation", generation), ("scene revision", revision)] {
            for (first, second) in [(&before, &changed), (&changed, &before)] {
                let error = ensure_screenshot_inputs_unchanged(first, second).unwrap_err();
                assert!(error.contains("changed while sampling"), "{what}: {error}");
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod scene_input_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn screenshot_takes_its_scene_inputs_from_the_engine() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let periods = engine.mission_snapshot().orbit_periods().len();
        let dir = std::env::temp_dir().join(format!("stkcraft-automation-scene-inputs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let output = dir.join("shot.png");
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let result = screenshot(&Arc::new(Mutex::new(engine)), output.to_str().unwrap(), 64, 64);
        drop(guard);
        result.unwrap();
        let records = sink.0.lock().unwrap();
        let scene: Vec<_> = records.iter().filter(|record| record["function"] == "engine::scene_inputs").collect();
        assert_eq!(scene.len(), 1, "one scene-input snapshot per screenshot: {scene:?}");
        assert_eq!(scene[0]["input"]["gm_source"], "snapshot");
        assert_eq!(scene[0]["input"]["hosts"], 0, "the screenshot samples its trajectories itself, outside the lock");
        assert_eq!(scene[0]["output"]["periods"], periods);
        assert!(records.iter().any(|record| record["function"] == "render::scene_options_from_inputs"));
        drop(records);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod element_track_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use sha2::Digest;
    use stkcraft_render::universe::WorldSnapshot;
    use stkcraft_scenario::{BodyId, DynamicalConvention, ElementFrame, OrbitElements, Scenario, ScenarioError};

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    fn records(sink: &Capture, function: &str) -> Vec<Value> {
        sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
    }

    struct ElementScene {
        engine: Engine,
        pck: std::path::PathBuf,
    }
    impl Drop for ElementScene {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.pck);
        }
    }

    // An element satellite needs its own state, even in a test of screenshot
    // refusal. Use the same binding and verification path as a control request.
    fn scenario_with_element(rename_first: Option<&str>) -> ElementScene {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut scenario = Scenario::sample();
        if let Some(name) = rename_first {
            let first = scenario.satellites.first().unwrap().name.clone();
            scenario.rename_object(&first, name).unwrap();
        }
        let elements = OrbitElements {
            dynamical_convention: DynamicalConvention::GeocentricTtScaled,
            epoch_tai: scenario.epoch,
            frame: ElementFrame::Icrf,
            semi_major_axis_km: 7000.0,
            eccentricity: 0.001,
            inclination_deg: 51.6,
            raan_deg: 10.0,
            arg_perigee_deg: 20.0,
            true_anomaly_deg: 30.0,
        };
        scenario.add_satellite_orbit("SAT", BodyId::Earth, Some(elements), None, None).unwrap();

        let mut engine = Engine::new();
        engine.scenario = Some(scenario);
        let index = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let pck = std::env::temp_dir().join(format!("stkcraft-automation-element-{}-{index}.tpc", std::process::id()));
        let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
        std::fs::write(&pck, bytes).unwrap();
        engine
            .execute(
                "kernel.bind_gm",
                &json!({"body":399,"path":pck,"sha256":format!("{:x}",sha2::Sha256::digest(bytes)),"dynamicalConvention":"geocentricTtScaled"}),
            )
            .unwrap();
        ElementScene { engine, pck }
    }

    fn world(engine: &Engine, fail: &[&str], period: bool) -> WorldSnapshot {
        let scenario = engine.require_scenario().unwrap();
        let mission = engine.mission_snapshot();
        let mut options = stkcraft_render::SceneOptions::new();
        if period {
            options.orbit_periods_minutes = mission.orbit_periods();
        }
        WorldSnapshot::build_with_resolvers(
            scenario,
            0.0,
            &options,
            &|name, frame, minutes| {
                if fail.contains(&name) {
                    return Err(ScenarioError::InvalidValue(if name == "SAT" { "own failure".into() } else { "other failure".into() }));
                }
                mission.mission_state(name, frame, minutes)
            },
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap()
    }

    #[test]
    fn element_satellites_must_be_drawn_with_their_own_reason() {
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        // Drawn: the element satellite resolves and has a period.
        let sample = scenario_with_element(None);
        let scenario = sample.engine.require_scenario().unwrap();
        assert_eq!(ensure_screenshot_elements_drawn(scenario, &world(&sample.engine, &[], true)), Ok(()));
        // Missing object: its own note is the reason, not the note of SAT-2, whose name contains SAT.
        let sample = scenario_with_element(Some("SAT-2"));
        let scenario = sample.engine.require_scenario().unwrap();
        let error = ensure_screenshot_elements_drawn(scenario, &world(&sample.engine, &["SAT", "SAT-2"], true)).unwrap_err();
        assert!(error.starts_with("screenshot unavailable: SAT: ") && error.contains("own failure"), "{error}");
        assert!(!error.contains("other failure"), "another object's reason: {error}");
        // Missing track: resolved, but without a period there is no track.
        let sample = scenario_with_element(None);
        let scenario = sample.engine.require_scenario().unwrap();
        let error = ensure_screenshot_elements_drawn(scenario, &world(&sample.engine, &[], false)).unwrap_err();
        assert_eq!(error, "screenshot unavailable: SAT: track unavailable without verified host GM");
        // Missing with no note of its own: the generic reason.
        let mut base = Engine::new();
        base.execute("scenario.sample", &Value::Null).unwrap();
        let plain = base.require_scenario().unwrap();
        let error = ensure_screenshot_elements_drawn(scenario, &world(&base, &[], true)).unwrap_err();
        assert_eq!(error, "screenshot unavailable: element orbit track unavailable");
        // No element satellites at all.
        assert_eq!(ensure_screenshot_elements_drawn(plain, &world(&base, &[], true)), Ok(()));
        drop(guard);
        let traced = records(&sink, "automation::ensure_screenshot_elements_drawn");
        let classes: Vec<&str> = traced.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
        assert_eq!(classes, ["drawn", "missing_object", "missing_track", "missing_object", "drawn"]);
        let from_note: Vec<bool> = traced.iter().map(|record| record["output"]["reason_from_note"].as_bool().unwrap()).collect();
        assert_eq!(from_note, [false, true, true, false, false]);
        let counts: Vec<u64> = traced.iter().map(|record| record["input"]["element_satellites"].as_u64().unwrap()).collect();
        assert_eq!(counts, [1, 1, 1, 1, 0]);
        for record in &traced {
            let text = record.to_string();
            assert!(!text.contains("SAT") && !text.contains("failure") && !text.contains("ISS"), "name or note in trace: {text}");
        }
    }

    #[test]
    fn control_channel_screenshot_refuses_an_undrawn_element_satellite() {
        const PCK: &[u8] = b"KPL/PCK\n\\begindata\nBODY399_GM = 398600.4418\n";
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let orbit = json!({"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf", "dynamicalConvention":"geocentricTtScaled",
            "semiMajorAxisKm":7000.0, "eccentricity":0.001, "inclinationDeg":51.6, "raanDeg":10.0, "argPerigeeDeg":20.0, "trueAnomalyDeg":30.0});
        engine.execute("object.create.satellite", &json!({"name":"ELEMENTS", "body":"earth", "orbit": orbit})).unwrap();
        let dir = std::env::temp_dir().join(format!("stkcraft-automation-elements-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shot = dir.join("shot.png");
        std::fs::write(&shot, b"unchanged").unwrap();
        let shared = Arc::new(Mutex::new(engine));
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let refused = screenshot(&shared, shot.to_str().unwrap(), 64, 64);
        let pck = dir.join("earth-gm.tpc");
        std::fs::write(&pck, PCK).unwrap();
        shared
            .lock()
            .unwrap()
            .execute(
                "kernel.bind_gm",
                &json!({"body":399, "path":pck, "sha256":format!("{:x}", sha2::Sha256::digest(PCK)), "dynamicalConvention":"geocentricTtScaled"}),
            )
            .unwrap();
        let written = screenshot(&shared, shot.to_str().unwrap(), 64, 64);
        drop(guard);
        let error = refused.expect_err("an element satellite without verified GM must refuse the screenshot");
        assert!(error.starts_with("screenshot unavailable: ELEMENTS: "), "{error}");
        assert!(written.is_ok(), "{written:?}");
        assert_ne!(std::fs::read(&shot).unwrap(), b"unchanged", "the verified screenshot is written");
        let outcomes: Vec<String> =
            records(&sink, "automation::screenshot").iter().map(|record| record["output"]["outcome"].as_str().unwrap().to_string()).collect();
        assert_eq!(outcomes, ["refused_elements", "written"]);
        let classes: Vec<String> = records(&sink, "automation::ensure_screenshot_elements_drawn")
            .iter()
            .map(|record| record["output"]["class"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(classes, ["missing_object", "drawn"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// World of `scenario` with a kernel Earth and a kernel-unavailable Mars (a scene notice), where
    /// `SAT` resolves from its own verified inputs but has no orbit period, so it also has no track.
    fn world_with_notice(engine: &Engine) -> WorldSnapshot {
        let scenario = engine.require_scenario().unwrap();
        let mission = engine.mission_snapshot();
        let options = stkcraft_render::SceneOptions::new()
            .with_body_position("earth", scenario.body_origin_icrf(BodyId::Earth, 0.0).unwrap())
            .with_kernel_unavailable_body("mars");
        WorldSnapshot::build_with_resolvers(
            scenario,
            0.0,
            &options,
            &|name, frame, minutes| mission.mission_state(name, frame, minutes),
            &|body, minutes| scenario.body_origin_icrf(body, minutes),
        )
        .unwrap()
    }

    fn count_in_files(dir: &std::path::Path, needle: &str) -> usize {
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            count += if path.is_dir() {
                count_in_files(&path, needle)
            } else {
                std::fs::read_to_string(&path).unwrap_or_default().matches(needle).count()
            };
        }
        count
    }

    #[test]
    fn headless_world_checks_run_in_one_order_and_trace_their_class() {
        let sample = scenario_with_element(None);
        let engine = &sample.engine;
        let scenario = engine.require_scenario().unwrap();
        let drawn = world(engine, &[], true);
        let undrawn = world(engine, &[], false);
        let both = world_with_notice(engine);
        assert!(!both.notices.is_empty(), "the fixture has a scene notice");
        assert!(ensure_screenshot_elements_drawn(scenario, &both).is_err(), "the fixture also has an undrawn element satellite");
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let ok = check_headless_world(engine, scenario, &drawn);
        let elements = check_headless_world(engine, scenario, &undrawn);
        let notice = check_headless_world(engine, scenario, &both);
        drop(guard);
        let analytic = ok.unwrap();
        assert_eq!(analytic, drawn.analytic_body_ids());
        let (class, message) = elements.unwrap_err();
        assert_eq!(class, "refused_elements");
        assert!(message.starts_with("screenshot unavailable: SAT: "), "{message}");
        // The scene notice is checked before the element satellites, as in every headless entry.
        let (class, message) = notice.unwrap_err();
        assert_eq!(class, "refused_notice");
        assert!(message.contains("mars"), "{message}");
        let traced = records(&sink, "automation::check_headless_world");
        let classes: Vec<&str> = traced.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
        assert_eq!(classes, ["ok", "refused_elements", "refused_notice"]);
        assert_eq!(traced[0]["output"]["analytic_bodies"], json!(analytic));
        let notices: Vec<u64> = traced.iter().map(|record| record["input"]["notices"].as_u64().unwrap()).collect();
        assert_eq!(notices, [0, 0, both.notices.len() as u64]);
        assert_eq!(traced[0]["input"]["objects"], drawn.objects.len());
        assert_eq!(traced[0]["input"]["paths"], drawn.paths.len());
        for record in &traced {
            let text = record.to_string();
            assert!(!text.contains("SAT") && !text.contains("ISS") && !text.contains("unavailable"), "name or text in trace: {text}");
        }
    }

    #[test]
    fn headless_world_check_records_the_notice_with_the_engine() {
        let dir = std::env::temp_dir().join(format!("stkcraft-automation-headless-refusal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut sample = scenario_with_element(None);
        let engine = &mut sample.engine;
        engine.set_diagnostics(stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&dir, false).unwrap());
        let scenario = engine.require_scenario().unwrap();
        assert!(check_headless_world(engine, scenario, &world(engine, &[], true)).is_ok());
        assert_eq!(count_in_files(&dir, "screenshot.refused"), 0, "a clean world records no refusal");
        let refused = check_headless_world(engine, scenario, &world_with_notice(engine));
        assert_eq!(refused.unwrap_err().0, "refused_notice");
        assert_eq!(count_in_files(&dir, "screenshot.refused"), 1, "the first notice is recorded once");
        drop(sample);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn headless_minutes_go_through_time_set_and_are_traced() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let later = set_headless_minutes(&mut engine, 30.0);
        let at_thirty = engine.minutes;
        let earlier = set_headless_minutes(&mut engine, -15.0);
        let nan = set_headless_minutes(&mut engine, f64::NAN);
        let inf = set_headless_minutes(&mut engine, f64::INFINITY);
        drop(guard);
        assert_eq!(later, Ok(()));
        assert!((at_thirty - 30.0).abs() < f64::EPSILON, "{at_thirty}");
        assert_eq!(earlier, Ok(()), "the engine allows a time before the scenario epoch");
        for refused in [&nan, &inf] {
            let error = refused.as_ref().unwrap_err();
            assert!(error.contains("minutes"), "{error}");
        }
        assert!((engine.minutes + 15.0).abs() < f64::EPSILON, "a refused time leaves the engine time unchanged: {}", engine.minutes);
        let traced = records(&sink, "automation::set_headless_minutes");
        let classes: Vec<&str> = traced.iter().map(|record| record["output"]["class"].as_str().unwrap()).collect();
        assert_eq!(classes, ["set", "set", "invalid_time", "invalid_time"]);
        let requested: Vec<Value> = traced.iter().map(|record| record["input"]["minutes"].clone()).collect();
        assert_eq!(requested, [json!(30.0), json!(-15.0), Value::Null, Value::Null]);
        let finite: Vec<bool> = traced.iter().map(|record| record["input"]["finite"].as_bool().unwrap()).collect();
        assert_eq!(finite, [true, true, false, false]);
        let held: Vec<f64> = traced.iter().map(|record| record["output"]["engine_minutes"].as_f64().unwrap()).collect();
        assert_eq!(held, [30.0, -15.0, -15.0, -15.0]);
    }
}
