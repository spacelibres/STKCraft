use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use stkcraft_engine::Engine;
use stkcraft_render::{build_scene, render_png};
use stkcraft_scenario::Scenario;

#[derive(Parser, Debug)]
#[command(name = "stkcraft-cli", version, about = "STKCraft headless CLI (M0)")]
struct Args {
    #[command(subcommand)]
    command: Command,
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
        /// Kernel files to load (repeatable).
        #[arg(long = "load", value_name = "PATH")]
        load: Vec<std::path::PathBuf>,
        /// Print the loaded kernel list.
        #[arg(long)]
        list: bool,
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
    /// MCP server (not part of M0).
    Mcp,
}

fn main() -> Result<()> {
    let args = Args::parse();
    match args.command {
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
        Command::Kernel { load, list, target, center, et, body, instrument, frame } => {
            run_kernel(&load, list, target, center, et, body, instrument, frame)
        }
        Command::Mcp => mcp(),
    }
}

fn info() -> Result<()> {
    println!("STKCraft {}", env!("CARGO_PKG_VERSION"));
    println!("crates: math/time/frames/astro/scenario/engine/render/ui-egui/automation");
    let engine = Engine::new();
    let ids: Vec<&str> = engine.commands().iter().map(|command| command.id).collect();
    println!("commands: {}", ids.join(", "));
    println!("control channel: start the desktop app with --control PORT (token file lives in the settings directory)");
    println!("mcp: not available in M0");
    Ok(())
}

fn render(out: &Path, width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 {
        bail!("render width and height must be non-zero");
    }
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).with_context(|| format!("cannot create {}", parent.display()))?;
        }
    }
    let scenario = Scenario::sample();
    let scene = build_scene(&scenario, 0.0, width, height);
    render_png(&scene, width, height, out).with_context(|| format!("cannot write {}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}

fn run_script(script: &str) -> Result<()> {
    let mut engine = Engine::new();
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
    let mut engine = Engine::new();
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
    load: &[std::path::PathBuf],
    list: bool,
    target: Option<i32>,
    center: i32,
    et: Option<f64>,
    body: Option<i32>,
    instrument: Option<i32>,
    frame: Option<i32>,
) -> Result<()> {
    let mut engine = Engine::new();
    for path in load {
        let params = serde_json::json!({"path": path.to_string_lossy().to_string()});
        let result = engine.execute("kernel.load", &params).with_context(|| format!("cannot load kernel {}", path.display()))?;
        println!("{result}");
    }
    let mut queried = false;
    if let Some(target) = target {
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
    if list || !queried {
        let result = engine.execute("kernel.list", &Value::Null).context("cannot list the loaded kernels")?;
        println!("{result}");
    }
    Ok(())
}
fn mcp() -> Result<()> {
    bail!("MCP server is not available in M0; use the control channel or `run --script`")
}
