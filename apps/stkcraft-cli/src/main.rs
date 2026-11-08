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
    /// MCP server (not part of M0).
    Mcp,
}

fn main() -> Result<()> {
    let args = Args::parse();
    match args.command {
        Command::Info => info(),
        Command::Render { out, width, height } => render(&out, width, height),
        Command::Run { script } => run_script(&script),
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

fn mcp() -> Result<()> {
    bail!("MCP server is not available in M0; use the control channel or `run --script`")
}
