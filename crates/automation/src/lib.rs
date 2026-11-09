//! Local control channel: JSON lines over loopback with a per-session token.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use stkcraft_engine::Engine;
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
            let spawned = std::thread::Builder::new().name("stkcraft-control".to_string()).spawn(move || {
                let _guard = ClientGuard(clients_for_connection);
                let _ = handle(stream, &token_for_connection, &engine_for_connection);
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

fn handle(stream: TcpStream, token: &str, engine: &Arc<Mutex<Engine>>) -> std::io::Result<()> {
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
                    let response = dispatch(&request, token, engine);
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

fn dispatch(request: &Value, token: &str, engine: &Arc<Mutex<Engine>>) -> Value {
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
    let mut guard = match engine.lock() {
        Ok(guard) => guard,
        Err(_) => return json!({"id": id, "ok": false, "error": {"code": "poisoned", "message": "engine lock poisoned"}}),
    };
    match guard.execute(method, &params) {
        Ok(value) => json!({"id": id, "ok": true, "result": value}),
        Err(err) => json!({"id": id, "ok": false, "error": {"code": "command_failed", "message": err.to_string()}}),
    }
}

fn screenshot(engine: &Arc<Mutex<Engine>>, path: &str, width: u32, height: u32) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| format!("cannot create screenshot directory: {err}"))?;
        }
    }
    let guard = engine.lock().map_err(|_| "engine lock poisoned".to_string())?;
    let states = guard.scene_states().map_err(|err| err.to_string())?;
    let epoch = stkcraft_engine::engine_tai(&guard).0;
    let generation = guard.kernel_generation();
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
    if stkcraft_engine::engine_tai(&guard).0 != epoch || guard.kernel_generation() != generation {
        return Err("scenario time or loaded kernels changed while sampling; retry screenshot".into());
    }
    let mission = guard.mission_snapshot();
    let options = stkcraft_render::SceneOptions {
        body_positions: states.body_positions,
        body_trajectories: trajectories,
        orbit_periods_minutes: mission.orbit_periods(),
        orbit_gm_sources: mission.orbit_gm_bindings(),
        ..stkcraft_render::SceneOptions::new()
    };
    let scenario = guard.scenario.as_ref().ok_or_else(|| "no scenario loaded".to_string())?;
    let world = stkcraft_render::universe::WorldSnapshot::build_with_resolvers(
        scenario,
        guard.minutes,
        &options,
        &|name, frame, minutes| mission.mission_state(name, frame, minutes),
        &|body, minutes| guard.mission_host_position(body, minutes),
    )
    .map_err(|err| err.to_string())?;
    for satellite in &scenario.satellites {
        if matches!(satellite.orbit_source, stkcraft_scenario::OrbitSource::Elements(_))
            && (!world.objects.iter().any(|object| object.id == satellite.name)
                || !world.paths.iter().any(|path| path.object_id.as_deref() == Some(satellite.name.as_str())))
        {
            let reason =
                world.notes.iter().find(|note| note.contains(&satellite.name)).cloned().unwrap_or_else(|| "element orbit track unavailable".into());
            return Err(format!("screenshot unavailable: {reason}"));
        }
    }
    drop(guard);
    stkcraft_render::universe::render_png(&world, &stkcraft_render::universe::Camera3d::default(), width, height, None, Path::new(path))
        .map_err(|err| err.to_string())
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
