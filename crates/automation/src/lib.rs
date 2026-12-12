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
    let __trace = stkcraft_trace::begin("automation::settings_dir", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return Some(PathBuf::from(appdata).join("STKCraft"));
        }
        if let Ok(home) = std::env::var("HOME") {
            return Some(PathBuf::from(home).join(".stkcraft"));
        }
        Some(std::env::temp_dir().join("STKCraft"))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"available":value.is_some(),"path_redacted":true})
    });
    __result
}

// The control token only exists on native targets; wasm builds never start the server.
#[allow(clippy::disallowed_methods)]
fn make_token() -> String {
    let __trace = stkcraft_trace::begin("automation::make_token", || json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let counter = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("{:016x}{:016x}{:016x}{:016x}", nanos as u64, (nanos >> 64) as u64, u64::from(std::process::id()), counter)
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        json!({"credential_redacted":true})
    });
    __result
}

pub fn token_path(port: u16) -> Result<PathBuf, AutomationError> {
    let __trace = stkcraft_trace::begin("automation::token_path", || json!({"port":port}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let dir = settings_dir().ok_or(AutomationError::NoSettings)?;
        Ok(dir.join(format!("control-token-{port}.txt")))
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"status":if value.is_ok(){"ok"}else{"error"},"path_redacted":true})
    });
    __result
}

/// Start the loopback control channel on `port`; returns after the listener is bound.
///
/// Pass 0 to bind a random free port; `ControlServer::port` reports the actual port and
/// the token file is named after it.
pub fn start(engine: Arc<Mutex<Engine>>, port: u16) -> Result<ControlServer, AutomationError> {
    let __trace = stkcraft_trace::begin("automation::start", || json!({"port":port}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| start_in(engine, port, None))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","port":v.port,"token_redacted":true}),
            Err(e) => json!({"status":"error","kind":match e { AutomationError::Io(_)=>"io", AutomationError::NoSettings=>"no_settings" }}),
        }
    });
    __result
}

/// Like start(), but lets tests (and embedding apps) place the token file in `settings_dir`.
pub fn start_in(engine: Arc<Mutex<Engine>>, port: u16, directory: Option<PathBuf>) -> Result<ControlServer, AutomationError> {
    let __trace =
        stkcraft_trace::begin("automation::start_in", || json!({"port":port,"directory_provided":directory.is_some(),"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        let trace_sink = stkcraft_trace::current_sink();
        std::thread::spawn(move || {
            stkcraft_trace::with_inherited_sink(trace_sink, || {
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
                    let trace_sink = stkcraft_trace::current_sink();
                    let spawned = std::thread::Builder::new().name("stkcraft-control".to_string()).spawn(move || {
                        stkcraft_trace::with_inherited_sink(trace_sink, || {
                            let _guard = ClientGuard(clients_for_connection);
                            let _ = handle(stream, &token_for_connection, &engine_for_connection, &spk_busy_for_connection);
                        });
                    });
                    if spawned.is_err() {
                        clients.fetch_sub(1, Ordering::SeqCst);
                    }
                }
            });
        });
        Ok(ControlServer { port, token_path })
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","port":v.port,"token_redacted":true}),
            Err(e) => json!({"status":"error","kind":match e { AutomationError::Io(_)=>"io", AutomationError::NoSettings=>"no_settings" }}),
        }
    });
    __result
}

struct ClientGuard(Arc<AtomicUsize>);

impl Drop for ClientGuard {
    fn drop(&mut self) {
        let __trace = stkcraft_trace::begin("automation::ClientGuard::drop", || json!({"count":self.0.load(Ordering::Relaxed)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.0.fetch_sub(1, Ordering::SeqCst);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            json!({"count":self.0.load(Ordering::Relaxed)})
        });
        __result
    }
}

enum ReadOutcome {
    Line,
    TooLong,
    Eof,
}

fn handle(stream: TcpStream, token: &str, engine: &Arc<Mutex<Engine>>, spk_busy: &AtomicBool) -> std::io::Result<()> {
    let __trace = stkcraft_trace::begin("automation::handle", || json!({"token_redacted":true,"peer_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: std::io::Result<()> = (|| {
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
                        let response = dispatch(&request, token, engine, spk_busy);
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
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(_) => json!({"status":"ok"}),
            Err(e) => json!({"status":"error","kind":format!("{:?}",e.kind())}),
        }
    });
    __result
}

fn read_line_limited<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> std::io::Result<ReadOutcome> {
    let __trace = stkcraft_trace::begin("automation::read_line_limited", || json!({"buffer_length_before":out.len(),"request_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: std::io::Result<ReadOutcome> = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => {
                json!({"status":"ok","outcome":match v { ReadOutcome::Line=>"line",ReadOutcome::TooLong=>"too_long",ReadOutcome::Eof=>"eof" },"buffer_length":out.len()})
            }
            Err(e) => json!({"status":"error","kind":format!("{:?}",e.kind())}),
        }
    });
    __result
}

fn drain_to_newline<R: BufRead>(reader: &mut R) -> std::io::Result<bool> {
    let __trace = stkcraft_trace::begin("automation::drain_to_newline", || json!({"reader":"provided"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: std::io::Result<bool> = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => json!({"status":"ok","newline_found":v}),
            Err(e) => json!({"status":"error","kind":format!("{:?}",e.kind())}),
        }
    });
    __result
}

struct SpkPreparationPermit<'a>(&'a AtomicBool);

impl Drop for SpkPreparationPermit<'_> {
    fn drop(&mut self) {
        let __trace = stkcraft_trace::begin("automation::SpkPreparationPermit<'_>::drop", || json!({"busy":self.0.load(Ordering::Relaxed)}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            self.0.store(false, Ordering::Release);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            json!({"busy":self.0.load(Ordering::Relaxed)})
        });
        __result
    }
}

fn dispatch(request: &Value, token: &str, engine: &Arc<Mutex<Engine>>, spk_busy: &AtomicBool) -> Value {
    let __trace = stkcraft_trace::begin("automation::dispatch", || json!({"request_redacted":true,"token_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| dispatch_with_spk_prepare(request, token, engine, spk_busy, ManualSpkLoad::prepare))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"response_redacted":true,"error_present":value.get("error").is_some()})
    });
    __result
}

fn dispatch_with_spk_prepare(
    request: &Value,
    token: &str,
    engine: &Arc<Mutex<Engine>>,
    spk_busy: &AtomicBool,
    prepare: impl FnOnce(ManualSpkLoad) -> Result<PreparedManualSpk, EngineError>,
) -> Value {
    let __trace = stkcraft_trace::begin(
        "automation::dispatch_with_spk_prepare",
        || json!({"request_redacted":true,"token_redacted":true,"busy":spk_busy.load(Ordering::Relaxed)}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let given = request.get("token").and_then(Value::as_str).unwrap_or("");
        if given != token {
            return json!({"id": id, "ok": false, "error": {"code": "unauthorized", "message": "bad token"}});
        }
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "ping" => return json!({"id": id, "ok": true, "result": {"pong": true}}),
            "version" => return json!({"id": id, "ok": true, "result": {"version": env!("CARGO_PKG_VERSION")}}),
            "ui.screenshot" => {
                let path = params.get("path").and_then(Value::as_str).unwrap_or("stkcraft-screenshot.png");
                let width = params.get("width").and_then(Value::as_u64).unwrap_or(1280).clamp(1, 8192) as u32;
                let height = params.get("height").and_then(Value::as_u64).unwrap_or(800).clamp(1, 8192) as u32;
                let result = screenshot(engine, path, width, height);
                return match result {
                    Ok(()) => json!({"id": id, "ok": true, "result": {"path": path, "width": width, "height": height}}),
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
                Err(err) => return json!({"id": id, "ok": false, "error": {"code": "command_failed", "message": err.to_string()}}),
            };
            let mut guard = match engine.lock() {
                Ok(guard) => guard,
                Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
            };
            return match guard.finish_manual_spk_load(prepared) {
                Ok(value) => json!({"id": id, "ok": true, "result": value}),
                Err(err) => json!({"id": id, "ok": false, "error": {"code": "command_failed", "message": err.to_string()}}),
            };
        }
        let mut guard = match engine.lock() {
            Ok(guard) => guard,
            Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
        };
        match guard.execute(method, &params) {
            Ok(value) => json!({"id": id, "ok": true, "result": value}),
            Err(err) => json!({"id": id, "ok": false, "error": {"code": "command_failed", "message": err.to_string()}}),
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        json!({"ok":value.get("ok").and_then(Value::as_bool),"response_redacted":true})
    });
    __result
}

/// SPK mission states and their attached sensors cannot yet be drawn with
/// coordinate-scale-aware provenance. Refuse export rather than omit them.
pub fn ensure_screenshot_mission_supported(scenario: &stkcraft_scenario::Scenario) -> Result<(), String> {
    let __trace = stkcraft_trace::begin(
        "automation::ensure_screenshot_mission_supported",
        || json!({"satellites":scenario.satellites.len(),"sensors":scenario.sensors.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if let Some(satellite) = scenario.satellites.iter().find(|satellite| matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Spk(_)))
        {
            return Err(format!(
                "screenshot unavailable: SPK satellite {} and its sensors require coordinate-scale-aware mission states",
                satellite.name
            ));
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => json!({"status":"ok"}),
            Err(_) => json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

/// Headless renderers cannot draw structured notices, so incomplete scenes must not be exported silently.
pub fn ensure_screenshot_scene_supported(world: &stkcraft_render::universe::WorldSnapshot) -> Result<(), String> {
    let __trace = stkcraft_trace::begin(
        "automation::ensure_screenshot_scene_supported",
        || json!({"bodies":world.bodies.len(),"objects":world.objects.len(),"notices":world.notices.len()}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match world.notices.first() {
        Some(stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id }) => {
            Err(format!("screenshot unavailable: {body_id} has no compatible state with kernel parent {kernel_parent_id}"))
        }
        None => Ok(()),
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => json!({"status":"ok"}),
            Err(_) => json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn screenshot(engine: &Arc<Mutex<Engine>>, path: &str, width: u32, height: u32) -> Result<(), String> {
    let __trace = stkcraft_trace::begin("automation::screenshot", || json!({"path_redacted":true,"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let guard = engine.lock().map_err(|_| "engine lock poisoned".to_string())?;
        ensure_screenshot_mission_supported(guard.scenario.as_ref().ok_or_else(|| "no scenario loaded".to_string())?)?;
        let states = guard.scene_states().map_err(|err| err.to_string())?;
        let epoch = guard.current_epoch().map_err(|err| err.to_string())?;
        let generation = guard.kernel_generation();
        let revision = guard.scene_revision();
        let queries = if states.body_positions.is_empty() {
            Vec::new()
        } else {
            ["earth", "sun"]
                .into_iter()
                .map(|host| guard.prepare_body_trajectories(host).map_err(|err| err.to_string()))
                .collect::<Result<Vec<_>, _>>()?
        };
        drop(guard);
        let trajectories = queries.iter().map(|query| query.sample().map_err(|err| err.to_string())).collect::<Result<Vec<_>, _>>()?;
        let guard = engine.lock().map_err(|_| "engine lock poisoned".to_string())?;
        if guard.current_epoch().map_err(|err| err.to_string())? != epoch
            || guard.kernel_generation() != generation
            || guard.scene_revision() != revision
        {
            return Err("scenario, time or loaded kernels changed while sampling; retry screenshot".into());
        }
        let mission = guard.mission_snapshot();
        let options = stkcraft_render::SceneOptions {
            body_positions: states.body_positions,
            epoch_et: states.epoch_et,
            body_trajectories: trajectories,
            orbit_periods_minutes: mission.orbit_periods(),
            orbit_gm_sources: mission.orbit_gm_bindings(),
            ..stkcraft_render::SceneOptions::new()
        };
        let scenario = guard.scenario.as_ref().ok_or_else(|| "no scenario loaded".to_string())?;
        // Scenario objects can change while the lock is released for sampling.
        ensure_screenshot_mission_supported(scenario)?;
        let world = stkcraft_render::universe::WorldSnapshot::build_with_resolvers(
            scenario,
            guard.minutes,
            &options,
            &|name, frame, minutes| mission.mission_state(name, frame, minutes),
            &|body, minutes| guard.mission_host_position(body, minutes),
        )
        .map_err(|err| err.to_string())?;
        if let Some(stkcraft_render::SceneNotice::IncompatibleAnalyticBody { body_id, kernel_parent_id }) = world.notices.first() {
            guard.record_screenshot_refusal(body_id, kernel_parent_id);
        }
        ensure_screenshot_scene_supported(&world)?;
        for satellite in &scenario.satellites {
            if matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))
                && (!world.objects.iter().any(|object| object.id == satellite.name)
                    || !world.paths.iter().any(|path| path.object_id.as_deref() == Some(satellite.name.as_str())))
            {
                let reason = world
                    .notes
                    .iter()
                    .find(|note| note.contains(&satellite.name))
                    .cloned()
                    .unwrap_or_else(|| "element orbit track unavailable".into());
                return Err(format!("screenshot unavailable: {reason}"));
            }
        }
        drop(guard);
        if let Some(parent) = Path::new(path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|err| format!("cannot create screenshot directory: {err}"))?;
        }
        stkcraft_render::universe::render_png(&world, &stkcraft_render::universe::Camera3d::default(), width, height, None, Path::new(path))
            .map_err(|err| err.to_string())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => json!({"status":"ok"}),
            Err(_) => json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn set_owner_only(path: &Path) -> std::io::Result<()> {
    let __trace = stkcraft_trace::begin("automation::set_owner_only", || json!({"path_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result: std::io::Result<()> = (|| {
        let _ = path;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(path)?.permissions();
            perms.set_mode(0o600);
            std::fs::set_permissions(path, perms)?;
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(_) => json!({"status":"ok"}),
            Err(e) => json!({"status":"error","kind":format!("{:?}",e.kind())}),
        }
    });
    __result
}

#[cfg(test)]
mod background_spk_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use sha2::Digest;
    use std::sync::mpsc;

    const HASH: &str = "a3f1fc4785ac43668274e4f1e7a3bc002c7003c57d427bcc9dec44f7e895af22";

    #[test]
    fn screenshot_rejects_mixed_scale_notice_before_writing() {
        let __trace =
            stkcraft_trace::begin("crates::automation::src::lib::screenshot_rejects_mixed_scale_notice_before_writing", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn fixture() -> PathBuf {
        let __trace = stkcraft_trace::begin("crates::automation::src::lib::fixture", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = std::env::temp_dir().join(format!(
                "stkcraft-automation-spk-{}-{}",
                std::process::id(),
                TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("verified.kernel");
            let mut bytes = vec![0u8; 9216];
            bytes[..8].copy_from_slice(b"DAF/SPK ");
            for (offset, value) in [(8, 2i32), (12, 6), (76, 2), (1064, 42), (1068, 0), (1072, 1), (1076, 9), (1080, 1025), (1084, 1041)] {
                bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            for (offset, value) in [(1024, 0.0f64), (1032, 0.0), (1040, 1.0), (1048, -60.0), (1056, 60.0)] {
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            for (index, value) in [0.0f64, 1.0, 2.0, -60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0, 60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0].iter().enumerate()
            {
                let offset = 8192 + index * 8;
                bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            std::fs::write(&path, bytes).unwrap();
            path
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spk_preparation_releases_engine_lock_and_rejects_stale() {
        let __trace = stkcraft_trace::begin("crates::automation::src::lib::spk_preparation_releases_engine_lock_and_rejects_stale", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let path = fixture();
            let engine = Arc::new(Mutex::new(Engine::new()));
            let engine_worker = Arc::clone(&engine);
            let busy = Arc::new(AtomicBool::new(false));
            let worker_busy = Arc::clone(&busy);
            let request = json!({"id":7,"token":"t","method":"kernel.load","params":{"path":path,"sha256":HASH}});
            let (started_tx, started_rx) = mpsc::channel();
            let (resume_tx, resume_rx) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                dispatch_with_spk_prepare(&request, "t", &engine_worker, &worker_busy, |ticket| {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spk_response_and_invalid_requests_keep_command_semantics() {
        let __trace = stkcraft_trace::begin("crates::automation::src::lib::spk_response_and_invalid_requests_keep_command_semantics", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn control_socket_returns_ordered_load_and_list_responses() {
        let __trace = stkcraft_trace::begin("crates::automation::src::lib::control_socket_returns_ordered_load_and_list_responses", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn concurrent_spk_preparations_are_bounded_and_permit_is_released() {
        let __trace = stkcraft_trace::begin("crates::automation::src::lib::concurrent_spk_preparations_are_bounded_and_permit_is_released", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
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
                dispatch_with_spk_prepare(&worker_request, "t", &worker_engine, &worker_busy, |ticket| {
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
                dispatch_with_spk_prepare(&panic_request, "t", &panic_engine, &panic_busy, |_| panic!("test unwinding releases the permit"))
            });
            assert!(panic_thread.join().is_err());
            assert!(!busy.load(Ordering::Acquire));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
