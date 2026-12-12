use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::OnceLock;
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
static CLI_DIAGNOSTICS: OnceLock<stkcraft_engine::diagnostics::Diagnostics> = OnceLock::new();

#[derive(Clone, Debug)]
enum KernelLoad {
    VerifiedSpk { path: String, sha256: String },
    VerifiedText { path: String, sha256: String },
    File { path: String },
}

impl std::str::FromStr for KernelLoad {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        let trace = stkcraft_trace::begin("cli::KernelLoad::from_str", || serde_json::json!({"spec_redacted":true,"input_bytes":value.len()}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let result = (|| {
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
        })();
        stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"},"spec_redacted":true}));
        result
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
    let log = stkcraft_engine::diagnostics::Diagnostics::default_directory()
        .and_then(|dir| stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&dir, args.debug_log));
    match log {
        Ok(diagnostics) => {
            let _ = CLI_DIAGNOSTICS.set(diagnostics.clone());
            diagnostics.with_function_traces(|| {
                let trace = stkcraft_trace::begin("cli::main", || serde_json::json!({"debug_log":args.debug_log,"command_redacted":true}));
                let result = dispatch(args);
                stkcraft_trace::finish(trace, || serde_json::json!({"status":if result.is_ok(){"ok"}else{"error"},"details_redacted":true}));
                result
            })
        }
        Err(error) => {
            eprintln!("STKCraft diagnostic log unavailable: {error}");
            dispatch(args)
        }
    }
}

fn dispatch(args: Args) -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::dispatch", || serde_json::json!({"debug_enabled":args.debug_log,"command_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| match args.command {
        Command::Info => info(),
        Command::Render { out, width, height } => render(&out, width, height),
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn info() -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::info", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        println!("STKCraft {}", env!("CARGO_PKG_VERSION"));
        println!("crates: math/time/frames/astro/scenario/engine/render/ui-egui/automation");
        let engine = configured_engine();
        let ids: Vec<&str> = engine.commands().iter().map(|command| command.id).collect();
        println!("commands: {}", ids.join(", "));
        println!("control channel: start the desktop app with --control PORT (token file lives in the settings directory)");
        println!("mcp: stdio JSON-RPC 2.0 server (run `stkcraft-cli mcp`)");
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn render(out: &Path, width: u32, height: u32) -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::render", || serde_json::json!({"path_redacted":true,"width":width,"height":height}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if width == 0 || height == 0 {
            bail!("render width and height must be non-zero");
        }
        if let Some(parent) = out.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let mut engine = configured_engine();
        engine.execute("scenario.sample", &serde_json::Value::Null)?;
        let states = engine.scene_states()?;
        let mission = engine.mission_snapshot();
        let options = SceneOptions {
            body_positions: states.body_positions,
            epoch_et: states.epoch_et,
            orbit_periods_minutes: mission.orbit_periods(),
            orbit_gm_sources: mission.orbit_gm_bindings(),
            ..SceneOptions::new()
        };
        let scenario = engine.scenario.as_ref().context("no sample scenario")?;
        let world = WorldSnapshot::build_with_resolvers(
            scenario,
            0.0,
            &options,
            &|name, frame, minutes| mission.mission_state(name, frame, minutes),
            &|body, minutes| engine.mission_host_position(body, minutes),
        )?;
        universe::render_png(&world, &Camera3d::default(), width, height, None, out).with_context(|| format!("cannot write {}", out.display()))?;
        println!("wrote {}", out.display());
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn run_script(script: &str) -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::run_script", || serde_json::json!({"script_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "cli::run_report",
        || serde_json::json!({"target_redacted":true,"from_minutes":stkcraft_trace::number(start_minutes),"to_minutes":stop_minutes.map(stkcraft_trace::number),"width":width,"height":height,"path_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
            let result =
                engine.execute("report.chart", &Value::Object(params)).with_context(|| format!("cannot export chart to {}", path.display()))?;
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "cli::run_kernel",
        || serde_json::json!({"load_count":load.len(),"list":list,"bodies":bodies,"trajectory":trajectory,"start_et":start_et.map(stkcraft_trace::number),"stop_et":stop_et.map(stkcraft_trace::number),"step_seconds":step_seconds.map(stkcraft_trace::number),"target":target,"center":center,"et":et.map(stkcraft_trace::number),"body":body,"instrument":instrument,"frame":frame}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
        if !trajectory && let Some(target) = target {
            let et = et.context("--target requires --et")?;
            let params = serde_json::json!({"target": target, "center": center, "et": et});
            let result = engine.execute("kernel.state", &params).context("cannot query the SPK state")?;
            println!("{result}");
            queried = true;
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin("cli::mcp_tools", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
                "description": "Create a satellite from a two-line element set.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "line1": {"type": "string"},
                        "line2": {"type": "string"},
                        "tle": {"type": "array", "items": {"type": "string"}}
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "object.create.facility",
                "description": "Create a ground facility.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string"},
                        "lat": {"type": "number"},
                        "lon": {"type": "number"},
                        "height": {"type": "number"}
                    },
                    "required": ["name", "lat", "lon", "height"]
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"tools_count":value.as_array().map(Vec::len)})
    });
    __result
}

fn mcp_success(id: Value, result: Value) -> Value {
    let __trace = stkcraft_trace::begin("cli::mcp_success", || serde_json::json!({"id_redacted":true,"result_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}))();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"response_redacted":true})
    });
    __result
}

fn mcp_error(id: Value, code: i64, message: String) -> Value {
    let __trace = stkcraft_trace::begin("cli::mcp_error", || serde_json::json!({"id_redacted":true,"code":code,"message_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"response_redacted":true})
    });
    __result
}

fn mcp_tools_call(id: Value, params: Option<&Value>, engine: &mut Engine) -> Value {
    let __trace = stkcraft_trace::begin("cli::mcp_tools_call", || serde_json::json!({"id_redacted":true,"params_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"response_redacted":true,"error_present":value.get("error").is_some()})
    });
    __result
}

fn mcp_resources_list() -> Value {
    let __trace = stkcraft_trace::begin("cli::mcp_resources_list", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        serde_json::json!({
            "resources": [{
                "uri": "stkcraft://knowledge/system",
                "name": "STKCraft system knowledge",
                "description": "Versioned knowledge pack summary, read-only.",
                "mimeType": "text/markdown"
            }]
        })
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"response_redacted":true})
    });
    __result
}

fn mcp_resource_read(id: Value, params: Option<&Value>, engine: &mut Engine) -> Value {
    let __trace = stkcraft_trace::begin("cli::mcp_resource_read", || serde_json::json!({"id_redacted":true,"params_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"response_redacted":true,"error_present":value.get("error").is_some()})
    });
    __result
}

fn mcp_handle(line: &str, engine: &mut Engine) -> Option<Value> {
    let __trace = stkcraft_trace::begin("cli::mcp_handle", || serde_json::json!({"request_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"response_present":value.is_some(),"response_redacted":true})
    });
    __result
}

fn drain_to_newline(reader: &mut impl BufRead) -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::drain_to_newline", || serde_json::json!({"input_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn read_mcp_message(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let __trace = stkcraft_trace::begin("cli::read_mcp_message", || serde_json::json!({"input_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(v) => serde_json::json!({"status":"ok","message_present":v.is_some(),"contents_redacted":true}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "cli::run_standards",
        || serde_json::json!({"mount_count":mount.len(),"status":status,"search_present":search.is_some(),"path_redacted":true,"hash_present":sha256.is_some(),"limit":limit,"page":page}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "cli::run_ai",
        || serde_json::json!({"standards_present":standards.is_some(),"status":status,"question_present":ask.is_some(),"consent":consent,"enable_mock":enable_mock,"enable_http":enable_http,"credentials_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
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
    let __trace = stkcraft_trace::begin(
        "app::run_knowledge",
        || serde_json::json!({"root_present":root.is_some(),"status":status,"list":list,"search_present":search.is_some(),"skill_present":skill.is_some(),"system":system,"write":write,"check":check,"limit":limit,"contents_redacted":true}),
    );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"status":if value.is_ok(){"ok"}else{"error"},"details_redacted":true})
    });
    __result
}
fn mcp() -> Result<()> {
    let __trace = stkcraft_trace::begin("cli::mcp", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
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
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        match value {
            Ok(()) => serde_json::json!({"status":"ok"}),
            Err(_) => serde_json::json!({"status":"error","details_redacted":true}),
        }
    });
    __result
}

fn configured_engine() -> Engine {
    let __trace = stkcraft_trace::begin("cli::configured_engine", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let mut engine = Engine::new();
        if let Some(diagnostics) = CLI_DIAGNOSTICS.get() {
            engine.set_diagnostics(diagnostics.clone());
        } else {
            let log = stkcraft_engine::diagnostics::Diagnostics::default_directory()
                .and_then(|dir| stkcraft_engine::diagnostics::Diagnostics::open_with_debug(&dir, DEBUG_LOG.load(Ordering::Relaxed)));
            match log {
                Ok(diagnostics) => engine.set_diagnostics(diagnostics),
                Err(error) => eprintln!("STKCraft diagnostic log unavailable: {error}"),
            }
        }
        engine.set_ai_http_factory(stkcraft_ai::http_provider);
        engine
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"configured":true})
    });
    __result
}
