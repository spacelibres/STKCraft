use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use stkcraft_engine::Engine;
use stkcraft_render::{
    SceneOptions,
    universe::{self, Camera3d, WorldSnapshot},
};

#[derive(Parser, Debug)]
#[command(name = "stkcraft-cli", version, about = "STKCraft headless CLI (M0)")]
struct Args {
    /// Enable verbose diagnostic traces for testing.
    #[arg(long, global = true)]
    debug_log: bool,
    #[command(subcommand)]
    command: Command,
}

static DEBUG_LOG: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
enum KernelLoad {
    VerifiedSpk { path: String, sha256: String },
    VerifiedText { path: String, sha256: String },
    File { path: String },
}

impl std::str::FromStr for KernelLoad {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        const ERROR: &str = "invalid load specification; use spk:<SHA256>:<PATH>, text:<SHA256>:<PATH> or file:<PATH>";
        if let Some(path) = value.strip_prefix("file:") {
            return if path.is_empty() { Err(ERROR.into()) } else { Ok(Self::File { path: path.into() }) };
        }
        if let Some((is_spk, spec)) = value.strip_prefix("spk:").map(|s| (true, s)).or_else(|| value.strip_prefix("text:").map(|s| (false, s))) {
            let (sha256, path) = spec.split_once(':').ok_or_else(|| ERROR.to_string())?;
            if path.is_empty() || sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ERROR.into());
            }
            return if is_spk {
                Ok(Self::VerifiedSpk { path: path.into(), sha256: sha256.into() })
            } else {
                Ok(Self::VerifiedText { path: path.into(), sha256: sha256.into() })
            };
        }
        Err(ERROR.into())
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Print version, crates and registered commands.
    Info,
    /// Render the sample scenario to a PNG.
    Render {
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 800)]
        height: u32,
        /// Scenario time to draw, in minutes from the scenario epoch (set through `time.set`).
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        minutes: f64,
    },
    /// Run JSON command lines (one request per line) headlessly.
    Run {
        #[arg(long)]
        script: String,
    },
    /// Generate an orbit/access/object report, or export a chart.
    Report {
        /// Report kind: orbit, access or object.
        #[arg(long)]
        kind: String,
        /// Target object name (required for orbit reports).
        #[arg(long)]
        target: Option<String>,
        /// Access "from" object (access reports without explicit windows).
        #[arg(long = "from")]
        from_object: Option<String>,
        /// Access "to" object (access reports without explicit windows).
        #[arg(long = "to")]
        to_object: Option<String>,
        /// Start of the report time range, in minutes from the scenario epoch.
        #[arg(long = "start-minutes", default_value_t = 0.0, allow_hyphen_values = true)]
        start_minutes: f64,
        /// End of the report time range, in minutes from the scenario epoch.
        #[arg(long = "stop-minutes", allow_hyphen_values = true)]
        stop_minutes: Option<f64>,
        /// Text format: txt or csv (ignored when --chart is set).
        #[arg(long, default_value = "txt")]
        format: String,
        /// Write the report or chart to this file instead of printing it.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        /// Export a chart instead: svg or png (requires --out).
        #[arg(long)]
        chart: Option<String>,
        /// Chart width in pixels.
        #[arg(long, default_value_t = 800)]
        width: u32,
        /// Chart height in pixels.
        #[arg(long, default_value_t = 500)]
        height: u32,
        /// Scenario file to load (defaults to the sample scenario).
        #[arg(long)]
        scenario: Option<std::path::PathBuf>,
    },
    /// Load and query SPICE kernels (SPK/PCK/CK/LSK/FK/meta).
    Kernel {
        /// Load in order: spk:<SHA256>:<PATH>, text:<SHA256>:<PATH>, or file:<PATH>.
        /// The supplied SHA-256 checks content identity, not source authority.
        #[arg(long = "load", value_name = "SPEC")]
        load: Vec<KernelLoad>,
        /// Print the loaded kernel list.
        #[arg(long)]
        list: bool,
        /// List every loaded SPK segment with its state at --et (or the coverage midpoint).
        #[arg(long)]
        bodies: bool,
        /// Sample an SPK trajectory for --target/--center.
        #[arg(long)]
        trajectory: bool,
        /// Trajectory start time (seconds past J2000); defaults to the current et or coverage start.
        #[arg(long = "start-et", allow_hyphen_values = true)]
        start_et: Option<f64>,
        /// Trajectory stop time (seconds past J2000); defaults to the segment coverage stop.
        #[arg(long = "stop-et", allow_hyphen_values = true)]
        stop_et: Option<f64>,
        /// Trajectory sample step in seconds (default 60).
        #[arg(long = "step-seconds", allow_hyphen_values = true)]
        step_seconds: Option<f64>,
        /// Query an SPK state for this target (requires --et).
        #[arg(long)]
        target: Option<i32>,
        /// SPK center body (default 0 = solar system barycenter).
        #[arg(long, default_value_t = 0)]
        center: i32,
        /// Query time in seconds past J2000 (ET).
        #[arg(long, allow_hyphen_values = true)]
        et: Option<f64>,
        /// Query a binary PCK orientation for this body (requires --frame/--et).
        #[arg(long)]
        body: Option<i32>,
        /// Query a CK orientation for this instrument (requires --frame/--et).
        #[arg(long)]
        instrument: Option<i32>,
        /// Reference frame id for orientation queries.
        #[arg(long)]
        frame: Option<i32>,
    },
    /// Read-only standards library: mount, status, search or fetch a document.
    Standards {
        /// Standards directory to mount (repeatable, read-only).
        #[arg(long = "mount", value_name = "PATH")]
        mount: Vec<std::path::PathBuf>,
        /// Print the library status.
        #[arg(long)]
        status: bool,
        /// Search the mounted library.
        #[arg(long)]
        search: Option<String>,
        /// Fetch one document by library-relative path.
        #[arg(long = "get-path")]
        get_path: Option<String>,
        /// Fetch one document by SHA-256.
        #[arg(long)]
        sha256: Option<String>,
        /// Maximum number of search hits.
        #[arg(long, default_value_t = 8)]
        limit: usize,
        /// Optional page number for a citation.
        #[arg(long)]
        page: Option<u32>,
    },
    /// AI assistant status and explicit-consent questions (local mock, no network).
    Ai {
        /// Optional standards directory to mount before asking.
        #[arg(long = "standards", value_name = "PATH")]
        standards: Option<std::path::PathBuf>,
        /// Print the AI status.
        #[arg(long)]
        status: bool,
        /// Ask a question; requires --consent.
        #[arg(long)]
        ask: Option<String>,
        /// Explicitly consent to send the question (required for --ask).
        #[arg(long)]
        consent: bool,
        /// Enable the local mock provider for this invocation (no key, no network).
        #[arg(long = "enable-mock")]
        enable_mock: bool,
        /// Provider to use: mock or http.
        #[arg(long)]
        provider: Option<String>,
        /// Enable the HTTP provider for this invocation (requires an API key and --consent).
        #[arg(long = "enable-http")]
        enable_http: bool,
        /// Override the HTTP endpoint (OpenAI-compatible /chat/completions URL).
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Read-only knowledge pack: status, list, search, skill or system page; or write/check the pack.
    Knowledge {
        /// Knowledge output root (default: knowledge).
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Print the pack status.
        #[arg(long)]
        status: bool,
        /// List object skills.
        #[arg(long)]
        list: bool,
        /// Search commands, objects, skills, formulas and docs.
        #[arg(long)]
        search: Option<String>,
        /// Print one skill by object type or skill id.
        #[arg(long)]
        skill: Option<String>,
        /// Print the system knowledge page (markdown).
        #[arg(long)]
        system: bool,
        /// Generate and atomically write the knowledge/ pack.
        #[arg(long)]
        write: bool,
        /// Check the knowledge/ pack against its sources.
        #[arg(long)]
        check: bool,
        /// Maximum number of search hits.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// MCP server (not part of M0).
    Mcp,
}

fn main() -> Result<()> {
    let args = Args::parse();
    DEBUG_LOG.store(args.debug_log, Ordering::Relaxed);
    match args.command {
        Command::Info => info(),
        Command::Render { out, width, height, minutes } => render(&mut configured_engine(), &out, width, height, minutes),
        Command::Run { script } => run_script(&script),
        Command::Report { kind, target, from_object, to_object, start_minutes, stop_minutes, format, out, chart, width, height, scenario } => {
            run_report(
                &kind,
                target.as_deref(),
                from_object.as_deref(),
                to_object.as_deref(),
                start_minutes,
                stop_minutes,
                &format,
                out.as_deref(),
                chart.as_deref(),
                width,
                height,
                scenario.as_deref(),
            )
        }
        Command::Kernel { load, list, bodies, trajectory, start_et, stop_et, step_seconds, target, center, et, body, instrument, frame } => {
            run_kernel(&load, list, bodies, trajectory, start_et, stop_et, step_seconds, target, center, et, body, instrument, frame)
        }
        Command::Standards { mount, status, search, get_path, sha256, limit, page } => {
            run_standards(&mount, status, search.as_deref(), get_path.as_deref(), sha256.as_deref(), limit, page)
        }
        Command::Ai { standards, status, ask, consent, enable_mock, provider, enable_http, endpoint } => {
            run_ai(standards.as_deref(), status, ask.as_deref(), consent, enable_mock, provider.as_deref(), enable_http, endpoint.as_deref())
        }
        Command::Knowledge { root, status, list, search, skill, system, write, check, limit } => {
            run_knowledge(root.as_deref(), status, list, search.as_deref(), skill.as_deref(), system, write, check, limit)
        }
        Command::Mcp => mcp(),
    }
}

fn info() -> Result<()> {
    println!("STKCraft {}", env!("CARGO_PKG_VERSION"));
    println!("crates: math/time/frames/astro/scenario/engine/render/ui-egui/automation");
    let engine = configured_engine();
    let ids: Vec<&str> = engine.commands().iter().map(|command| command.id).collect();
    println!("commands: {}", ids.join(", "));
    println!("control channel: start the desktop app with --control PORT (token file lives in the settings directory)");
    println!("mcp: stdio JSON-RPC 2.0 server (run `stkcraft-cli mcp`)");
    Ok(())
}

/// Render the sample scenario at `minutes` from its epoch, as the app's `--screenshot` and the
/// control-channel `ui.screenshot` draw: the time goes through `time.set`
/// (`automation::set_headless_minutes`) and the image through the checks every headless image
/// shares (`automation::check_headless_world`). DEBUG contract `cli::render`: pixel size, the
/// requested minutes (null when not finite) and the TAI epoch drawn in; the outcome class
/// (`written`, `invalid_size`, `invalid_time`, `refused_spk`, `refused_notice`, `refused_elements`,
/// `scene_error`, `io_error` or `render_error`) and the EOP source out. The output path is never
/// recorded.
fn render(engine: &mut Engine, out: &Path, width: u32, height: u32, minutes: f64) -> Result<()> {
    let trace_scope = engine.debug_trace_scope();
    let result = render_untraced(engine, out, width, height, minutes);
    let epoch_tai = engine.current_epoch().ok().and_then(|epoch| epoch.parts().ok());
    stkcraft_trace::function_result("cli::render", || {
        let requested = if minutes.is_finite() { serde_json::json!(minutes) } else { Value::Null };
        let input = serde_json::json!({"width_px": width, "height_px": height, "minutes": requested, "epoch_tai": epoch_tai, "time_scale": "TAI"});
        match &result {
            Ok((_, eop_source)) => serde_json::json!({"input": input, "output": {"outcome": "written", "eop_source": eop_source}}),
            Err((class, _)) => serde_json::json!({"input": input, "output": {"outcome": class}}),
        }
    });
    drop(trace_scope);
    let (line, _) = result.map_err(|(_, error)| error)?;
    println!("{line}");
    Ok(())
}

/// The written line and EOP source, or the outcome class and the error.
type RenderOutcome = std::result::Result<(String, &'static str), (&'static str, anyhow::Error)>;

fn render_untraced(engine: &mut Engine, out: &Path, width: u32, height: u32, minutes: f64) -> RenderOutcome {
    if width == 0 || height == 0 {
        return Err(("invalid_size", anyhow::anyhow!("render width and height must be non-zero")));
    }
    let scene = |error: anyhow::Error| ("scene_error", error);
    engine.execute("scenario.sample", &Value::Null).map_err(|error| scene(error.into()))?;
    stkcraft_automation::set_headless_minutes(engine, minutes).map_err(|message| ("invalid_time", anyhow::anyhow!(message)))?;
    let engine: &Engine = engine;
    let scenario = engine.scenario.as_ref().context("no sample scenario").map_err(scene)?;
    stkcraft_automation::ensure_screenshot_mission_supported(scenario).map_err(|message| ("refused_spk", anyhow::anyhow!(message)))?;
    let mission = engine.mission_snapshot();
    // One source of scene inputs, including the kernel-unavailable list the GUI and screenshots use.
    // The default camera is an Earth globe: the same trajectory hosts as every globe about Earth.
    let host_ids = stkcraft_render::trajectory_hosts(stkcraft_render::TrajectoryView::Globe, "earth");
    let hosts: Vec<&str> = host_ids.iter().map(String::as_str).collect();
    let options = SceneOptions::from_inputs(engine.scene_inputs(Some(&mission), &hosts).map_err(|error| scene(error.into()))?);
    let world = WorldSnapshot::build_with_resolvers(
        scenario,
        engine.minutes,
        &options,
        &|name, frame, minutes| mission.mission_state(name, frame, minutes),
        &|body, minutes| engine.mission_host_position(body, minutes),
    )
    .map_err(|error| scene(error.into()))?;
    let analytic =
        stkcraft_automation::check_headless_world(engine, scenario, &world).map_err(|(class, message)| (class, anyhow::anyhow!(message)))?;
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display())).map_err(|error| ("io_error", error))?;
        }
    }
    universe::render_png(&world, &Camera3d::default(), width, height, None, out)
        .with_context(|| format!("cannot write {}", out.display()))
        .map_err(|error| ("render_error", error))?;
    let analytic_suffix = if analytic.is_empty() { String::new() } else { format!(", analyticBodies: {}", analytic.join(",")) };
    let line = format!("wrote {} (minutes: {}, eopSource: {}{analytic_suffix})", out.display(), engine.minutes, world.eop_source);
    Ok((line, world.eop_source))
}

fn run_script(script: &str) -> Result<()> {
    let mut engine = configured_engine();
    let mut executed = 0usize;
    for (index, raw) in script.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let request: Value = serde_json::from_str(line).with_context(|| format!("line {} is not valid JSON: {line}", index + 1))?;
        let method = request.get("method").and_then(Value::as_str).with_context(|| format!("line {} has no string \"method\"", index + 1))?;
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let result = engine.execute(method, &params).with_context(|| format!("line {} command {method} failed", index + 1))?;
        println!("{result}");
        executed += 1;
    }
    if executed == 0 {
        bail!("script has no commands");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_report(
    kind: &str,
    target: Option<&str>,
    from_object: Option<&str>,
    to_object: Option<&str>,
    start_minutes: f64,
    stop_minutes: Option<f64>,
    format: &str,
    out: Option<&Path>,
    chart: Option<&str>,
    width: u32,
    height: u32,
    scenario: Option<&Path>,
) -> Result<()> {
    let mut engine = configured_engine();
    match scenario {
        Some(path) => {
            let params = serde_json::json!({"path": path.to_string_lossy().to_string()});
            engine.execute("scenario.load", &params).with_context(|| format!("cannot load {}", path.display()))?;
        }
        None => {
            engine.execute("scenario.sample", &Value::Null).context("cannot load the sample scenario")?;
        }
    }
    let mut params = serde_json::Map::new();
    params.insert("kind".to_string(), serde_json::json!(kind));
    if let Some(target) = target {
        params.insert("target".to_string(), serde_json::json!(target));
    }
    if let Some(from_object) = from_object {
        params.insert("from".to_string(), serde_json::json!(from_object));
    }
    if let Some(to_object) = to_object {
        params.insert("to".to_string(), serde_json::json!(to_object));
    }
    params.insert("fromMinutes".to_string(), serde_json::json!(start_minutes));
    if let Some(stop_minutes) = stop_minutes {
        params.insert("toMinutes".to_string(), serde_json::json!(stop_minutes));
    }
    if let Some(chart_format) = chart {
        let path = out.context("--chart requires --out to name the output file")?;
        params.insert("format".to_string(), serde_json::json!(chart_format));
        params.insert("path".to_string(), serde_json::json!(path.to_string_lossy().to_string()));
        params.insert("width".to_string(), serde_json::json!(width));
        params.insert("height".to_string(), serde_json::json!(height));
        let result = engine.execute("report.chart", &Value::Object(params)).with_context(|| format!("cannot export chart to {}", path.display()))?;
        println!(
            "wrote {} ({} bytes)",
            result.get("path").and_then(Value::as_str).unwrap_or_default(),
            result.get("bytes").and_then(Value::as_u64).unwrap_or_default()
        );
        return Ok(());
    }
    params.insert("format".to_string(), serde_json::json!(format));
    if let Some(path) = out {
        params.insert("path".to_string(), serde_json::json!(path.to_string_lossy().to_string()));
    }
    let result = engine.execute("report.generate", &Value::Object(params)).context("cannot generate the report")?;
    match out {
        Some(path) => println!("wrote {} ({} bytes)", path.display(), result.get("bytes").and_then(Value::as_u64).unwrap_or_default()),
        None => print!("{}", result.get("content").and_then(Value::as_str).unwrap_or_default()),
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
fn run_kernel(
    load: &[KernelLoad],
    list: bool,
    bodies: bool,
    trajectory: bool,
    start_et: Option<f64>,
    stop_et: Option<f64>,
    step_seconds: Option<f64>,
    target: Option<i32>,
    center: i32,
    et: Option<f64>,
    body: Option<i32>,
    instrument: Option<i32>,
    frame: Option<i32>,
) -> Result<()> {
    let mut engine = configured_engine();
    for request in load {
        let (path, params) = match request {
            KernelLoad::VerifiedSpk { path, sha256 } => (path, serde_json::json!({"path": path, "sha256": sha256, "expectedKind": "spk"})),
            KernelLoad::VerifiedText { path, sha256 } => (path, serde_json::json!({"path": path, "sha256": sha256, "expectedKind": "non-spk"})),
            KernelLoad::File { path } => (path, serde_json::json!({"path": path, "expectedKind": "non-spk"})),
        };
        let result = engine.execute("kernel.load", &params).with_context(|| format!("cannot load kernel {path}"))?;
        println!("{result}");
    }
    let mut queried = false;
    if !trajectory {
        if let Some(target) = target {
            let et = et.context("--target requires --et")?;
            let params = serde_json::json!({"target": target, "center": center, "et": et});
            let result = engine.execute("kernel.state", &params).context("cannot query the SPK state")?;
            println!("{result}");
            queried = true;
        }
    }
    if body.is_some() || instrument.is_some() {
        let frame = frame.context("orientation queries require --frame")?;
        let et = et.context("orientation queries require --et")?;
        let mut params = serde_json::Map::new();
        params.insert("frame".to_string(), serde_json::json!(frame));
        params.insert("et".to_string(), serde_json::json!(et));
        if let Some(instrument) = instrument {
            params.insert("instrument".to_string(), serde_json::json!(instrument));
        } else if let Some(body) = body {
            params.insert("body".to_string(), serde_json::json!(body));
        }
        let result = engine.execute("kernel.orientation", &Value::Object(params)).context("cannot query the kernel orientation")?;
        println!("{result}");
        queried = true;
    }
    if trajectory {
        let target = target.context("--trajectory requires --target")?;
        let mut params = serde_json::Map::new();
        params.insert("target".to_string(), serde_json::json!(target));
        params.insert("center".to_string(), serde_json::json!(center));
        let start = start_et.or(et);
        if let Some(start) = start {
            params.insert("startEt".to_string(), serde_json::json!(start));
        }
        if let Some(stop) = stop_et {
            params.insert("stopEt".to_string(), serde_json::json!(stop));
        }
        if let Some(step) = step_seconds {
            params.insert("stepSeconds".to_string(), serde_json::json!(step));
        }
        let result = engine.execute("kernel.trajectory", &Value::Object(params)).context("cannot sample the SPK trajectory")?;
        println!("{result}");
        queried = true;
    }
    if bodies {
        let mut params = serde_json::Map::new();
        if let Some(et) = et {
            params.insert("et".to_string(), serde_json::json!(et));
        }
        let result = engine.execute("kernel.bodies", &Value::Object(params)).context("cannot list the SPK bodies")?;
        println!("{result}");
        queried = true;
    }
    if list || !queried {
        let result = engine.execute("kernel.list", &Value::Null).context("cannot list the loaded kernels")?;
        println!("{result}");
    }
    Ok(())
}
const MAX_MCP_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

const MCP_TOOLS: [&str; 14] = [
    "scenario.sample",
    "scenario.new",
    "object.list",
    "object.create.satellite",
    "object.create.facility",
    "access.compute",
    "report.generate",
    "kernel.list",
    "kernel.state",
    "knowledge.status",
    "knowledge.list",
    "knowledge.search",
    "knowledge.skill",
    "knowledge.system",
];

fn mcp_tools() -> Value {
    serde_json::json!([
        {
            "name": "scenario.sample",
            "description": "Load the built-in sample scenario.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "scenario.new",
            "description": "Create a new empty scenario.",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}}
        },
        {
            "name": "object.list",
            "description": "List the objects in the current scenario.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "object.create.satellite",
            "description": "Create a satellite from a two-line element set. The dynamical owner body is required and must be earth for a TLE.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "body": {"type": "string", "description": "Dynamical owner body, for example earth."},
                    "line1": {"type": "string"},
                    "line2": {"type": "string"},
                    "tle": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["name", "body"]
            }
        },
        {
            "name": "object.create.facility",
            "description": "Create a ground facility on an explicit owner body.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": {"type": "string"},
                    "body": {"type": "string", "description": "Dynamical owner body, for example earth."},
                    "lat": {"type": "number"},
                    "lon": {"type": "number"},
                    "height": {"type": "number"}
                },
                "required": ["name", "body", "lat", "lon", "height"]
            }
        },
        {
            "name": "access.compute",
            "description": "Compute access windows between two objects.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": {"type": "string"},
                    "to": {"type": "string"},
                    "startMinutes": {"type": "number"},
                    "stopMinutes": {"type": "number"},
                    "constraints": {"type": "array", "items": {"type": "object"}}
                },
                "required": ["from", "to"]
            }
        },
        {
            "name": "report.generate",
            "description": "Generate an orbit/access/object report as text, CSV or a file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": {"type": "string"},
                    "target": {"type": "string"},
                    "fromMinutes": {"type": "number"},
                    "toMinutes": {"type": "number"},
                    "format": {"type": "string"},
                    "path": {"type": "string"}
                },
                "required": ["kind"]
            }
        },
        {
            "name": "kernel.list",
            "description": "List the loaded SPICE kernels and their segments.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "kernel.state",
            "description": "Query an SPK state (position/velocity) at an ET time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": {"type": "integer"},
                    "center": {"type": "integer"},
                    "et": {"type": "number"}
                },
                "required": ["target", "et"]
            }
        },
        {
            "name": "knowledge.status",
            "description": "Read the versioned knowledge pack status and counts.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "knowledge.list",
            "description": "List the 12 object skills in the knowledge pack.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "knowledge.search",
            "description": "Search commands, objects, skills, formulas and docs.",
            "inputSchema": {
                "type": "object",
                "properties": {"query": {"type": "string"}, "limit": {"type": "integer"}},
                "required": ["query"]
            }
        },
        {
            "name": "knowledge.skill",
            "description": "Read one object skill by object type or skill id.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            }
        },
        {
            "name": "knowledge.system",
            "description": "Read the system knowledge markdown page.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ])
}

fn mcp_success(id: Value, result: Value) -> Value {
    serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn mcp_error(id: Value, code: i64, message: String) -> Value {
    serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn mcp_tools_call(id: Value, params: Option<&Value>, engine: &mut Engine) -> Value {
    let Some(params) = params.and_then(Value::as_object) else {
        return mcp_error(id, -32602, "invalid params: expected an object with name and arguments".to_string());
    };
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return mcp_error(id, -32602, "invalid params: tool name is missing".to_string());
    };
    if !MCP_TOOLS.contains(&name) {
        return mcp_error(id, -32602, format!("unknown tool {name}"));
    }
    let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
    match engine.execute(name, &arguments) {
        Ok(result) => mcp_success(
            id,
            serde_json::json!({
                "content": [{"type": "text", "text": result.to_string()}],
                "isError": false
            }),
        ),
        Err(error) => mcp_error(id, -32603, error.to_string()),
    }
}

fn mcp_resources_list() -> Value {
    serde_json::json!({
        "resources": [{
            "uri": "stkcraft://knowledge/system",
            "name": "STKCraft system knowledge",
            "description": "Versioned knowledge pack summary, read-only.",
            "mimeType": "text/markdown"
        }]
    })
}

fn mcp_resource_read(id: Value, params: Option<&Value>, engine: &mut Engine) -> Value {
    let uri = params.and_then(|params| params.get("uri")).and_then(Value::as_str).unwrap_or_default();
    if uri != "stkcraft://knowledge/system" {
        return mcp_error(id, -32602, format!("unknown resource uri {uri}"));
    }
    match engine.execute("knowledge.system", &Value::Null) {
        Ok(result) => {
            let text = result.get("markdown").and_then(Value::as_str).unwrap_or_default().to_string();
            mcp_success(
                id,
                serde_json::json!({
                    "contents": [{
                        "uri": "stkcraft://knowledge/system",
                        "mimeType": "text/markdown",
                        "text": text
                    }]
                }),
            )
        }
        Err(error) => mcp_error(id, -32603, error.to_string()),
    }
}

fn mcp_handle(line: &str, engine: &mut Engine) -> Option<Value> {
    let request: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => return Some(mcp_error(Value::Null, -32700, format!("parse error: {error}"))),
    };
    let Some(object) = request.as_object() else {
        return Some(mcp_error(Value::Null, -32600, "invalid request: expected a JSON object".to_string()));
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(mcp_error(Value::Null, -32600, "invalid request: jsonrpc must be 2.0".to_string()));
    }
    let notification = !object.contains_key("id");
    if notification {
        return None;
    }
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let method = object.get("method").and_then(Value::as_str).unwrap_or_default();
    let response = match method {
        "initialize" => mcp_success(
            id,
            serde_json::json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}, "resources": {}},
                "serverInfo": {"name": "stkcraft-cli", "version": env!("CARGO_PKG_VERSION")}
            }),
        ),
        "ping" => mcp_success(id, serde_json::json!({})),
        "tools/list" => mcp_success(id, serde_json::json!({"tools": mcp_tools()})),
        "tools/call" => mcp_tools_call(id, object.get("params"), engine),
        "resources/list" => mcp_success(id, mcp_resources_list()),
        "resources/read" => mcp_resource_read(id, object.get("params"), engine),
        other => mcp_error(id, -32601, format!("method not found: {other}")),
    };
    Some(response)
}

fn drain_to_newline(reader: &mut impl BufRead) -> Result<()> {
    loop {
        let chunk = reader.fill_buf().context("cannot read stdin")?;
        if chunk.is_empty() {
            return Ok(());
        }
        let position = chunk.iter().position(|byte| *byte == b'\n');
        if let Some(position) = position {
            reader.consume(position + 1);
            return Ok(());
        }
        let length = chunk.len();
        reader.consume(length);
    }
}

fn read_mcp_message(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    loop {
        let available = reader.fill_buf().context("cannot read stdin")?;
        if available.is_empty() {
            if bytes.is_empty() {
                return Ok(None);
            }
            return Ok(Some(bytes));
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.unwrap_or(available.len());
        if bytes.len().saturating_add(take) > MAX_MCP_MESSAGE_BYTES {
            drain_to_newline(reader)?;
            return Ok(Some(b"__MCP_OVERSIZED__".to_vec()));
        }
        bytes.extend_from_slice(&available[..take]);
        let consumed = newline.map_or(take, |position| position + 1);
        reader.consume(consumed);
        if newline.is_some() {
            return Ok(Some(bytes));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_standards(
    mount: &[std::path::PathBuf],
    status: bool,
    search: Option<&str>,
    get_path: Option<&str>,
    sha256: Option<&str>,
    limit: usize,
    page: Option<u32>,
) -> Result<()> {
    let mut engine = configured_engine();
    for path in mount {
        let params = serde_json::json!({"path": path.to_string_lossy().to_string()});
        let result = engine.execute("standards.mount", &params).with_context(|| format!("cannot mount standards library {}", path.display()))?;
        println!("{result}");
    }
    if let Some(query) = search {
        let params = serde_json::json!({"query": query, "limit": limit});
        let result = engine.execute("standards.search", &params).context("cannot search the standards library")?;
        println!("{result}");
        return Ok(());
    }
    if get_path.is_some() || sha256.is_some() {
        let mut params = serde_json::Map::new();
        if let Some(path) = get_path {
            params.insert("path".to_string(), serde_json::json!(path));
        }
        if let Some(sha256) = sha256 {
            params.insert("sha256".to_string(), serde_json::json!(sha256));
        }
        if let Some(page) = page {
            params.insert("page".to_string(), serde_json::json!(page));
        }
        let result = engine.execute("standards.get", &Value::Object(params)).context("cannot fetch the standards document")?;
        println!("{result}");
        return Ok(());
    }
    if status || mount.is_empty() {
        let result = engine.execute("standards.status", &Value::Null).context("cannot read the standards status")?;
        println!("{result}");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_ai(
    standards: Option<&Path>,
    status: bool,
    ask: Option<&str>,
    consent: bool,
    enable_mock: bool,
    provider: Option<&str>,
    enable_http: bool,
    endpoint: Option<&str>,
) -> Result<()> {
    let mut engine = configured_engine();
    if let Some(path) = standards {
        let params = serde_json::json!({"path": path.to_string_lossy().to_string()});
        engine.execute("standards.mount", &params).with_context(|| format!("cannot mount standards library {}", path.display()))?;
    }
    if let Some(provider) = provider {
        match provider.to_ascii_lowercase().as_str() {
            "mock" => engine.set_ai_provider(stkcraft_engine::AiProvider::Mock),
            "http" => engine.set_ai_provider(stkcraft_engine::AiProvider::Http),
            other => bail!("--provider expects mock or http, got {other}"),
        }
    }
    if enable_mock {
        engine.set_ai_provider(stkcraft_engine::AiProvider::Mock);
        engine.set_ai_enabled(true);
    }
    if enable_http {
        engine.set_ai_provider(stkcraft_engine::AiProvider::Http);
        engine.set_ai_enabled(true);
    }
    if let Some(endpoint) = endpoint {
        engine.ai_config_mut().endpoint = endpoint.to_string();
    }
    if let Some(question) = ask {
        if !consent {
            bail!("--ask requires --consent; nothing is sent without explicit consent");
        }
        let params = serde_json::json!({"question": question, "consent": true});
        let result = engine.execute("ai.ask", &params).context("cannot ask the AI")?;
        println!("{result}");
        return Ok(());
    }
    if status || ask.is_none() {
        let result = engine.execute("ai.status", &Value::Null).context("cannot read the AI status")?;
        println!("{result}");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_knowledge(
    root: Option<&Path>,
    status: bool,
    list: bool,
    search: Option<&str>,
    skill: Option<&str>,
    system: bool,
    write: bool,
    check: bool,
    limit: usize,
) -> Result<()> {
    let mut engine = configured_engine();
    let root = root.unwrap_or_else(|| Path::new("knowledge"));
    if write {
        let report = stkcraft_engine::write_knowledge_files(root).context("cannot write the knowledge pack")?;
        println!(
            "{}",
            serde_json::json!({
                "root": report.root,
                "files": report.files,
                "bytes": report.bytes,
                "knowledgeVersion": report.knowledge_version,
            })
        );
        return Ok(());
    }
    if check {
        let report = stkcraft_engine::check_knowledge_files(root).context("cannot check the knowledge pack")?;
        let value = serde_json::json!({
            "root": report.root,
            "upToDate": report.up_to_date,
            "knowledgeVersion": report.knowledge_version,
            "missing": report.missing,
            "changed": report.changed,
        });
        println!("{}", value);
        if !report.up_to_date {
            bail!("knowledge pack is out of date; run `stkcraft-cli knowledge --write`");
        }
        return Ok(());
    }
    if let Some(query) = search {
        let params = serde_json::json!({"query": query, "limit": limit});
        let result = engine.execute("knowledge.search", &params).context("cannot search the knowledge pack")?;
        println!("{result}");
        return Ok(());
    }
    if let Some(id) = skill {
        let params = serde_json::json!({"id": id});
        let result = engine.execute("knowledge.skill", &params).context("cannot read the knowledge skill")?;
        println!("{result}");
        return Ok(());
    }
    if system {
        let result = engine.execute("knowledge.system", &Value::Null).context("cannot read the knowledge system page")?;
        println!("{}", result.get("markdown").and_then(Value::as_str).unwrap_or_default());
        return Ok(());
    }
    if list {
        let result = engine.execute("knowledge.list", &Value::Null).context("cannot list the knowledge pack")?;
        println!("{result}");
        return Ok(());
    }
    if status || !list {
        let result = engine.execute("knowledge.status", &Value::Null).context("cannot read the knowledge status")?;
        println!("{result}");
    }
    Ok(())
}
fn mcp() -> Result<()> {
    eprintln!("stkcraft-cli mcp: stdio JSON-RPC 2.0, {} tools", MCP_TOOLS.len());
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut writer = stdout.lock();
    let mut engine = configured_engine();
    while let Some(bytes) = read_mcp_message(&mut reader)? {
        if bytes == b"__MCP_OVERSIZED__" {
            let response = mcp_error(Value::Null, -32600, format!("request exceeds {MAX_MCP_MESSAGE_BYTES} bytes"));
            writeln!(writer, "{}", serde_json::to_string(&response).context("cannot encode a JSON-RPC response")?)
                .context("cannot write to stdout")?;
            writer.flush().context("cannot flush stdout")?;
            continue;
        }
        if bytes.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let line = match String::from_utf8(bytes) {
            Ok(line) => line,
            Err(_) => {
                let response = mcp_error(Value::Null, -32700, "parse error: request is not UTF-8".to_string());
                writeln!(writer, "{}", serde_json::to_string(&response).context("cannot encode a JSON-RPC response")?)
                    .context("cannot write to stdout")?;
                writer.flush().context("cannot flush stdout")?;
                continue;
            }
        };
        if let Some(response) = mcp_handle(&line, &mut engine) {
            writeln!(writer, "{}", serde_json::to_string(&response).context("cannot encode a JSON-RPC response")?)
                .context("cannot write to stdout")?;
            writer.flush().context("cannot flush stdout")?;
        }
    }
    Ok(())
}

fn configured_engine() -> Engine {
    let mut engine = Engine::new();
    let log = stkcraft_engine::diagnostics::Diagnostics::default_directory()
        .and_then(|dir| stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&dir, DEBUG_LOG.load(Ordering::Relaxed)));
    match log {
        Ok(diagnostics) => engine.set_diagnostics(diagnostics),
        Err(error) => eprintln!("STKCraft diagnostic log unavailable: {error}"),
    }
    engine.set_ai_http_factory(stkcraft_ai::http_provider);
    engine
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use std::sync::{Arc, Mutex};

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

    #[test]
    fn render_draws_the_requested_time_and_traces_its_outcome() {
        let dir = std::env::temp_dir().join(format!("stkcraft-cli-render-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at_zero = dir.join("zero.png");
        let at_thirty = dir.join("thirty.png");
        let refused = dir.join("refused.png");
        std::fs::write(&refused, b"unchanged").unwrap();
        let sink = Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let mut first = Engine::new();
        render(&mut first, &at_zero, 64, 64, 0.0).unwrap();
        let mut later = Engine::new();
        render(&mut later, &at_thirty, 64, 64, 30.0).unwrap();
        let time = render(&mut Engine::new(), &refused, 64, 64, f64::NAN).unwrap_err().to_string();
        let size = render(&mut Engine::new(), &refused, 0, 64, 0.0).unwrap_err().to_string();
        drop(guard);
        assert!((later.minutes - 30.0).abs() < f64::EPSILON, "the engine draws the requested time: {}", later.minutes);
        assert!(time.contains("minutes"), "{time}");
        assert!(size.contains("non-zero"), "{size}");
        assert_eq!(std::fs::read(&refused).unwrap(), b"unchanged", "a refused render writes nothing");
        assert_ne!(std::fs::read(&at_zero).unwrap(), std::fs::read(&at_thirty).unwrap(), "minute 30 draws a different scene than minute 0");
        let traced = records(&sink, "cli::render");
        let outcomes: Vec<&str> = traced.iter().map(|record| record["output"]["outcome"].as_str().unwrap()).collect();
        assert_eq!(outcomes, ["written", "written", "invalid_time", "invalid_size"]);
        let minutes: Vec<Value> = traced.iter().map(|record| record["input"]["minutes"].clone()).collect();
        assert_eq!(minutes, [serde_json::json!(0.0), serde_json::json!(30.0), Value::Null, serde_json::json!(0.0)]);
        assert_eq!(traced[0]["output"]["eop_source"], "zero_default");
        assert_eq!(traced[0]["input"]["time_scale"], "TAI");
        assert_ne!(traced[0]["input"]["epoch_tai"], traced[1]["input"]["epoch_tai"], "the traced epoch is the time drawn");
        // Every written image went through the shared headless checks.
        let checks: Vec<&str> = records(&sink, "automation::check_headless_world")
            .iter()
            .map(|record| record["output"]["class"].as_str().unwrap().to_string())
            .map(|class| if class == "ok" { "ok" } else { "other" })
            .collect();
        assert_eq!(checks, ["ok", "ok"]);
        for record in &traced {
            let text = record.to_string();
            assert!(!text.contains(".png") && !text.contains(&dir.display().to_string()) && !text.contains("ISS"), "path or name in trace: {text}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
