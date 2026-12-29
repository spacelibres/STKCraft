use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use stkcraft_engine::Engine;
mod pointing;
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

#[derive(clap::Args, Debug)]
struct ReportAccess {
    /// Access constraints as a JSON array, as in access.compute.
    #[arg(long)]
    constraints_json: Option<String>,
    /// Access solver search step, in seconds (independent of report samples).
    #[arg(long)]
    step_seconds: Option<f64>,
    /// Access boundary tolerance, in seconds.
    #[arg(long)]
    tolerance_seconds: Option<f64>,
    /// Access search strategy, default adaptive.
    #[arg(long,value_parser=["fixed","adaptive"])]
    search_mode: Option<String>,
    /// Require the access or Earth-fixed LLA context digest before exporting.
    #[arg(long)]
    expected_context_sha256: Option<String>,
}

/// Local files are selected by the process owner, never by an MCP client.
#[derive(clap::Args, Debug)]
struct KernelSelection {
    /// Host-supplied IERS 2010 tables for model selection or comparison.
    #[arg(long)]
    iers_cio_dir: Option<std::path::PathBuf>,
    /// Trusted local directory of externally pinned NAIF files.
    #[arg(long, requires = "kernel_focus")]
    kernels: Option<std::path::PathBuf>,
    /// Catalog body id, for example earth, mars, jupiter or titan.
    #[arg(long, requires = "kernels")]
    kernel_focus: Option<String>,
    /// Host-selected binary PCK. File selection is never exposed as an MCP tool.
    #[arg(long, requires = "binary_pck_sha256")]
    binary_pck: Option<std::path::PathBuf>,
    /// SHA-256 of the selected original binary PCK from a trusted manifest.
    #[arg(long, requires = "binary_pck")]
    binary_pck_sha256: Option<String>,
    /// Host-selected text PCKs in increasing priority order. Repeat for multiple files.
    #[arg(long, requires = "text_pck_sha256")]
    text_pck: Vec<std::path::PathBuf>,
    /// Independent SHA-256 values in the same order as --text-pck.
    #[arg(long, requires = "text_pck")]
    text_pck_sha256: Vec<String>,
}

impl KernelSelection {
    fn engine(&self) -> Result<Engine> {
        let mut engine = configured_engine();
        let _scope = engine.debug_trace_scope();
        let result = match (&self.kernels, &self.kernel_focus) {
            (Some(root), Some(focus)) => {
                stkcraft_engine::managed::load_focused_kernels(&mut engine, root, focus).context("cannot prepare managed kernel set")
            }
            (None, None) => Ok(()),
            _ => Err(anyhow::anyhow!("pass --kernels and --kernel-focus together")),
        }
        .and_then(|()| {
            match (&self.binary_pck, &self.binary_pck_sha256) {
                (Some(path), Some(digest)) => {
                    let path = path.to_str().context("binary PCK path must be UTF-8")?;
                    engine
                        .execute("kernel.load", &serde_json::json!({"path":path,"expectedKind":"binary-pck","sha256":digest}))
                        .context("cannot prepare verified binary PCK")?;
                }
                (None, None) => {}
                _ => bail!("pass --binary-pck and --binary-pck-sha256 together"),
            }
            if self.text_pck.len() != self.text_pck_sha256.len() {
                bail!("provide exactly one --text-pck-sha256 per --text-pck");
            }
            for (path, digest) in self.text_pck.iter().zip(&self.text_pck_sha256) {
                let path = path.to_str().context("text PCK path must be UTF-8")?;
                engine
                    .execute("kernel.load", &serde_json::json!({"path":path,"expectedKind":"text-pck","sha256":digest}))
                    .context("cannot prepare verified text PCK")?;
            }
            if let Some(dir) = &self.iers_cio_dir {
                engine.bind_cio_directory(dir)?;
            }
            Ok(())
        });
        stkcraft_trace::function_result("cli::KernelSelection::engine", || {
            serde_json::json!({
                "input":{"has_cio_dir":self.iers_cio_dir.is_some(),"configured":self.kernels.is_some(),"focus_bytes":self.kernel_focus.as_ref().map(String::len),"binary_pck":self.binary_pck.is_some(),"text_pck_count":self.text_pck.len(),"text_pck_pins":self.text_pck_sha256.len()},
                "output":{"loaded":engine.kernel_generation()},"error":result.is_err()
            })
        });
        result.map(|_| engine)
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Print version, crates and registered commands.
    Info {
        /// Emit the local compute protocol, limits and command schemas as JSON.
        #[arg(long)]
        compute: bool,
    },
    /// Render a project or the built-in sample to a PNG.
    Render {
        #[command(flatten)]
        selection: KernelSelection,
        /// Load a saved project. This mode requires a new output file.
        #[arg(long)]
        project: Option<std::path::PathBuf>,
        /// Explicitly bind the project's pinned daily file with its saved prediction policy.
        #[arg(long, requires = "project")]
        eop_file: Option<std::path::PathBuf>,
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
        #[command(flatten)]
        selection: KernelSelection,
        #[arg(long)]
        script: String,
    },
    /// Generate an orbit/LLA/access/AER/object report, or export a chart.
    Report {
        #[command(flatten)]
        selection: Box<KernelSelection>,
        /// Report kind: orbit, lla, access, aer or object.
        #[arg(long)]
        kind: String,
        /// Target object name (required for orbit and lla reports).
        #[arg(long)]
        target: Option<String>,
        /// Access "from" object (access reports without explicit windows).
        #[arg(long = "from")]
        from_object: Option<String>,
        /// Access "to" object (access reports without explicit windows).
        #[arg(long = "to")]
        to_object: Option<String>,
        /// Minutes from epoch. If omitted, use the scenario analysis start.
        #[arg(long = "start-minutes", allow_hyphen_values = true)]
        start_minutes: Option<f64>,
        /// End of the report time range, in minutes from the scenario epoch.
        #[arg(long = "stop-minutes", allow_hyphen_values = true)]
        stop_minutes: Option<f64>,
        /// Sample interval in seconds for orbit, lla or aer. Always include the exact end.
        #[arg(long)]
        sample_seconds: Option<f64>,
        #[command(flatten)]
        access: Box<ReportAccess>,
        /// Orbit chart components in geocentric ICRF.
        #[arg(long,requires="chart",value_parser=["position","velocity"])]
        series: Option<String>,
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
        /// Restore the project's daily EOP with its original rotation and prediction policy.
        #[arg(long, requires = "scenario")]
        eop_file: Option<std::path::PathBuf>,
    },
    /// Load and query SPICE kernels (SPK/PCK/CK/LSK/FK/meta).
    Kernel {
        #[command(flatten)]
        selection: KernelSelection,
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
    /// AI status and explicit-consent questions, local by default.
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
        /// Declare this document redistributable and authorize one matching excerpt for this HTTP question. Repeat up to five times.
        #[arg(long = "send-redistributable", value_name = "SHA256")]
        send_redistributable: Vec<String>,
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
    /// Query a host-selected native CK at continuous encoded ticks or a TDB epoch.
    Pointing {
        #[command(flatten)]
        source: Box<pointing::Selection>,
        #[command(flatten)]
        query: pointing::Query,
    },
    /// Serve engine tools over stdio JSON-RPC.
    Mcp {
        #[command(flatten)]
        selection: KernelSelection,
        #[command(flatten)]
        source: Box<pointing::Selection>,
        /// Load this project before accepting any request.
        #[arg(long)]
        project: Option<std::path::PathBuf>,
        /// Rebind the project's pinned finals2000A table, preserving its prediction policy.
        #[arg(long, requires = "project")]
        eop_file: Option<std::path::PathBuf>,
        /// Only expose tools with read-only engine effects.
        #[arg(long)]
        read_only: bool,
    },
}

fn main() -> Result<()> {
    let args = Args::parse();
    DEBUG_LOG.store(args.debug_log, Ordering::Relaxed);
    let _scope = args.debug_log.then(|| configured_engine().debug_trace_scope()).flatten();
    let is_mcp = matches!(&args.command, Command::Mcp { .. });
    let result = (|| match args.command {
        Command::Info { compute } => info(compute),
        Command::Render { selection, out, width, height, minutes, project, eop_file } => {
            render(&mut selection.engine()?, &out, width, height, minutes, project.as_deref(), eop_file.as_deref())
        }
        Command::Run { selection, script } => run_script(selection.engine()?, &script),
        Command::Report {
            selection,
            kind,
            target,
            from_object,
            to_object,
            start_minutes,
            stop_minutes,
            sample_seconds,
            access,
            series,
            format,
            out,
            chart,
            width,
            height,
            scenario,
            eop_file,
        } => run_report(
            selection.engine()?,
            &kind,
            target.as_deref(),
            from_object.as_deref(),
            to_object.as_deref(),
            start_minutes,
            stop_minutes,
            sample_seconds,
            &access,
            series.as_deref(),
            &format,
            out.as_deref(),
            chart.as_deref(),
            width,
            height,
            scenario.as_deref(),
            eop_file.as_deref(),
        ),
        Command::Kernel {
            selection,
            load,
            list,
            bodies,
            trajectory,
            start_et,
            stop_et,
            step_seconds,
            target,
            center,
            et,
            body,
            instrument,
            frame,
        } => run_kernel(
            selection.engine()?,
            &load,
            list,
            bodies,
            trajectory,
            start_et,
            stop_et,
            step_seconds,
            target,
            center,
            et,
            body,
            instrument,
            frame,
        ),
        Command::Standards { mount, status, search, get_path, sha256, limit, page } => {
            run_standards(&mount, status, search.as_deref(), get_path.as_deref(), sha256.as_deref(), limit, page)
        }
        Command::Ai { standards, status, ask, consent, enable_mock, provider, enable_http, endpoint, send_redistributable } => run_ai(
            standards.as_deref(),
            status,
            ask.as_deref(),
            consent,
            enable_mock,
            provider.as_deref(),
            enable_http,
            endpoint.as_deref(),
            &send_redistributable,
        ),
        Command::Knowledge { root, status, list, search, skill, system, write, check, limit } => {
            run_knowledge(root.as_deref(), status, list, search.as_deref(), skill.as_deref(), system, write, check, limit)
        }
        Command::Pointing { source, query } => source.query(configured_engine(), query),
        Command::Mcp { selection, source, project, eop_file, read_only } => {
            let mut engine = selection.engine()?;
            source.bind(&mut engine)?;
            mcp(engine, project.as_deref(), eop_file.as_deref(), read_only)
        }
    })();
    stkcraft_trace::function_result("cli::main", || {
        serde_json::json!({
            "input":{"mcp":is_mcp},"output":{"success":result.is_ok()},"error":result.is_err().then_some("command_failed")
        })
    });
    result
}

fn info(compute: bool) -> Result<()> {
    use std::io::Write;
    use stkcraft_engine::compute::{Access, ComputeClient, LocalClient};
    let mut engine = configured_engine();
    let _scope = engine.debug_trace_scope();
    let result = (|| {
        let mut out = std::io::stdout().lock();
        if compute {
            let client = LocalClient::new(&mut engine, Access::Trusted)?;
            writeln!(out, "{}", serde_json::to_string(&client.capabilities())?)?;
        } else {
            writeln!(out, "STKCraft {}", env!("CARGO_PKG_VERSION"))?;
            writeln!(out, "crates: math/time/frames/astro/scenario/compute-api/engine/render/ui-egui/automation")?;
            let ids: Vec<&str> = engine.commands().iter().map(|command| command.id).collect();
            writeln!(out, "commands: {}", ids.join(", "))?;
            writeln!(out, "control channel: start the desktop app with --control PORT (token file lives in the settings directory)")?;
            writeln!(out, "mcp: stdio JSON-RPC 2.0 server (run `stkcraft-cli mcp`)")?;
        }
        out.flush()?;
        Ok(())
    })();
    stkcraft_trace::function_result(
        "cli::info",
        || serde_json::json!({"input":{"compute":compute},"output":{"commands":engine.commands().len()},"error":result.is_err()}),
    );
    result
}

/// Share the engine's atomic load and its path-free failure classes across CLI surfaces.
fn open_project(engine: &mut Engine, path: &Path, daily: Option<&Path>) -> std::result::Result<(), (&'static str, anyhow::Error)> {
    let result = engine.open_native_project(path, daily).map(|_| ()).map_err(|e| {
        let class = match e {
            stkcraft_engine::NativeProjectError::Project(_) => "project",
            _ => "daily_eop",
        };
        (class, e.into())
    });
    stkcraft_trace::function_result("cli::open_project", || {
        serde_json::json!({"input":{"path_bytes":path.as_os_str().len(),"daily_requested":daily.is_some()},
          "output":{"loaded":result.is_ok()},"error":result.as_ref().err().map(|(class,_)|class)})
    });
    result
}

/// Render the selected scenario at `minutes` from its epoch, as the app's `--screenshot` and the
/// control-channel `ui.screenshot` draw: the time goes through `time.set`
/// (`automation::set_headless_minutes`) and the image through the checks every headless image
/// shares (`automation::check_headless_world`). DEBUG contract `cli::render`: pixel size, the
/// requested minutes (null when not finite) and the TAI epoch drawn in; the outcome class
/// and EOP source out. Project and output paths are never recorded.
fn render(engine: &mut Engine, out: &Path, width: u32, height: u32, minutes: f64, project: Option<&Path>, eop_file: Option<&Path>) -> Result<()> {
    let trace_scope = engine.debug_trace_scope();
    let result = render_scene(engine, out, width, height, minutes, project, eop_file);
    let epoch_tai = engine.current_epoch().ok().and_then(|epoch| epoch.parts().ok());
    stkcraft_trace::function_result("cli::render", || {
        let requested = if minutes.is_finite() { serde_json::json!(minutes) } else { Value::Null };
        let input = serde_json::json!({"width_px": width, "height_px": height, "minutes": requested, "project":project.is_some(),"daily_file":eop_file.is_some(),"epoch_tai": epoch_tai, "time_scale": "TAI"});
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

fn render_scene(
    engine: &mut Engine,
    out: &Path,
    width: u32,
    height: u32,
    minutes: f64,
    project: Option<&Path>,
    eop_file: Option<&Path>,
) -> RenderOutcome {
    let result: RenderOutcome = (|| {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            return Err(("invalid_size", anyhow::anyhow!("render width and height must be non-zero and at most 8192")));
        }
        let scene = |error: anyhow::Error| ("scene_error", error);
        if let Some(path) = project {
            open_project(engine, path, eop_file)?;
            engine.check_source_output(out).map_err(|e| ("refused_source", e.into()))?;
            if out.try_exists().map_err(|e| ("io_error", e.into()))? {
                return Err(("refused_existing", anyhow::anyhow!("project rendering requires a new output file")));
            }
        } else {
            engine.execute("scenario.sample", &Value::Null).map_err(|error| scene(error.into()))?;
        }
        stkcraft_automation::set_headless_minutes(engine, minutes).map_err(|message| ("invalid_time", anyhow::anyhow!(message)))?;
        let engine: &Engine = engine;
        let scenario = engine.scenario.as_ref().context("no scenario").map_err(scene)?;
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
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))
                    .map_err(|error| ("io_error", error))?;
            }
        }
        universe::render_png_with_policy(&world, &Camera3d::default(), width, height, None, out, project.is_some())
            .with_context(|| format!("cannot write {}", out.display()))
            .map_err(|error| ("render_error", error))?;
        let analytic_suffix = if analytic.is_empty() { String::new() } else { format!(", analyticBodies: {}", analytic.join(",")) };
        let mut line = format!("wrote {} (minutes: {}, eopSource: {}{analytic_suffix})", out.display(), engine.minutes, world.eop_source);
        if project.is_some() {
            line.push('\n');
            line.push_str(&world.orientation.record().to_string());
        }
        Ok((line, world.eop_source))
    })();
    stkcraft_trace::function_result("cli::render_scene", || {
        serde_json::json!({
            "input":{"width_px":width,"height_px":height,"minutes_tai":minutes,"project":project.is_some(),"daily_file":eop_file.is_some()},
            "output":{"written":result.is_ok(),"source":result.as_ref().ok().map(|(_,source)|source)},"error":result.as_ref().err().map(|(class,_)|class)
        })
    });
    result
}

fn run_script(mut engine: Engine, script: &str) -> Result<()> {
    let _scope = engine.debug_trace_scope();
    let mut executed = 0usize;
    let mut class = None;
    let result: Result<()> = (|| {
        use std::io::Write;
        let mut client = stkcraft_engine::LocalClient::new(&mut engine, stkcraft_engine::compute::Access::Trusted)?;
        for (index, raw) in script.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let request: Value = serde_json::from_str(line).with_context(|| format!("line {} is not valid JSON", index + 1))?;
            let method = request.get("method").and_then(Value::as_str).with_context(|| format!("line {} has no string \"method\"", index + 1))?;
            let params = request.get("params").cloned().unwrap_or(Value::Null);
            let result = client.execute(method, params).map_err(|error| {
                let reason = stkcraft_engine::error_class(&error);
                class = Some(reason);
                anyhow::anyhow!("line {} command {method} failed [{reason}]: {error}", index + 1)
            })?;
            writeln!(std::io::stdout().lock(), "{result}")?;
            executed += 1;
        }
        if executed == 0 {
            bail!("script has no commands");
        }
        Ok(())
    })();
    stkcraft_trace::function_result(
        "cli::run_script",
        || serde_json::json!({"input":{"bytes":script.len(),"kernels":engine.kernel_generation()},"output":{"executed":executed},"error":result.is_err().then_some(class.unwrap_or("script"))}),
    );
    result
}

#[allow(clippy::too_many_arguments)]
fn run_report(
    mut engine: Engine,
    kind: &str,
    target: Option<&str>,
    from_object: Option<&str>,
    to_object: Option<&str>,
    start_minutes: Option<f64>,
    stop_minutes: Option<f64>,
    sample_seconds: Option<f64>,
    access: &ReportAccess,
    series: Option<&str>,
    format: &str,
    out: Option<&Path>,
    chart: Option<&str>,
    width: u32,
    height: u32,
    scenario: Option<&Path>,
    eop_file: Option<&Path>,
) -> Result<()> {
    let _trace = engine.debug_trace_scope();
    let result: Result<()> = (|| {
        match scenario {
            Some(path) => {
                open_project(&mut engine, path, eop_file).map_err(|(_, e)| e)?;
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
        if let Some(start_minutes) = start_minutes {
            params.insert("fromMinutes".to_string(), serde_json::json!(start_minutes));
        }
        if let Some(stop_minutes) = stop_minutes {
            params.insert("toMinutes".to_string(), serde_json::json!(stop_minutes));
        }
        let constrained = access.constraints_json.is_some()
            || (access.expected_context_sha256.is_some() && !kind.eq_ignore_ascii_case("lla"))
            || access.search_mode.is_some()
            || access.step_seconds.is_some()
            || access.tolerance_seconds.is_some();
        if constrained && !(kind.eq_ignore_ascii_case("access") || kind.eq_ignore_ascii_case("aer")) {
            bail!("access options require --kind access or aer");
        }
        if let Some(s) = &access.constraints_json {
            // Cap the JSON allocation before delegating constraint semantics
            // and the per-request item limit to the engine.
            if s.len() > 65536 {
                bail!("--constraints-json exceeds 64 KiB");
            }
            let constraints: Value = serde_json::from_str(s).context("invalid --constraints-json")?;
            if !constraints.is_array() {
                bail!("--constraints-json requires an array");
            }
            params.insert("constraints".into(), constraints);
        }
        for (key, n) in [("stepSeconds", access.step_seconds), ("toleranceSeconds", access.tolerance_seconds)] {
            if let Some(s) = n {
                if !s.is_finite() || s <= 0. {
                    bail!("{key} must be finite and positive");
                }
                params.insert(key.into(), serde_json::json!(s));
            }
        }
        if let Some(mode) = &access.search_mode {
            params.insert("searchMode".into(), serde_json::json!(mode));
        }
        if let Some(pin) = &access.expected_context_sha256 {
            params.insert("expectedContextSha256".into(), serde_json::json!(pin));
        }
        if let Some(step) = sample_seconds {
            if !step.is_finite() || step < 1e-9 {
                bail!("--sample-seconds must be finite and at least 1 ns");
            }
            params.insert("sampleSeconds".into(), serde_json::json!(step));
        }
        if let Some(series) = series {
            params.insert("series".into(), serde_json::json!(series));
        }
        use std::io::Write;
        if let Some(chart_format) = chart {
            let path = out.context("--chart requires --out to name the output file")?;
            params.insert("format".to_string(), serde_json::json!(chart_format));
            params.insert("path".to_string(), serde_json::json!(path.to_string_lossy().to_string()));
            params.insert("width".to_string(), serde_json::json!(width));
            params.insert("height".to_string(), serde_json::json!(height));
            let result = stkcraft_engine::compute::run_to_completion(&mut engine, "report.chart", Value::Object(params))
                .with_context(|| format!("cannot export chart to {}", path.display()))?;
            writeln!(
                std::io::stdout().lock(),
                "wrote {} ({} bytes)",
                result.get("path").and_then(Value::as_str).unwrap_or_default(),
                result.get("bytes").and_then(Value::as_u64).unwrap_or_default()
            )?;
            return Ok(());
        }
        params.insert("format".to_string(), serde_json::json!(format));
        if let Some(path) = out {
            params.insert("path".to_string(), serde_json::json!(path.to_string_lossy().to_string()));
        }
        let command = if out.is_some() { "report.generate" } else { "report.preview" };
        let result = stkcraft_engine::compute::run_to_completion(&mut engine, command, Value::Object(params))
            .map_err(|error| anyhow::anyhow!("cannot generate the report [{}]: {error}", stkcraft_engine::error_class(&error)))?;
        let mut writer = std::io::stdout().lock();
        match out {
            Some(path) => writeln!(writer, "wrote {} ({} bytes)", path.display(), result.get("bytes").and_then(Value::as_u64).unwrap_or_default())?,
            None => write!(writer, "{}", result.get("content").and_then(Value::as_str).unwrap_or_default())?,
        }
        writer.flush()?;
        Ok(())
    })();
    stkcraft_trace::function_result("cli::run_report", || {
        serde_json::json!({
            "input": {"kernels":engine.kernel_generation(),"from_minutes": start_minutes, "to_minutes": stop_minutes,"sample_s":sample_seconds,"step_s":access.step_seconds,"tolerance_s":access.tolerance_seconds,"mode":access.search_mode,"expected":access.expected_context_sha256.is_some(),"constraints":access.constraints_json.is_some(),"velocity":series==Some("velocity"), "time_scale":"TAI", "chart":chart.is_some(), "saved":out.is_some()},
            "output":{"ok":result.is_ok()}, "error":result.is_err()
        })
    });
    result
}
#[allow(clippy::too_many_arguments)]
fn run_kernel(
    mut engine: Engine,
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
    let _scope = engine.debug_trace_scope();
    let result: Result<()> = (|| {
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
    })();
    stkcraft_trace::function_result("cli::run_kernel", || {
        serde_json::json!({
            "input":{"loads":load.len(),"list":list,"target":target,"center":center,"et_tdb_s":et,"trajectory":trajectory,"step_s":step_seconds,
                "start_et_tdb_s":start_et,"stop_et_tdb_s":stop_et,"bodies":bodies,"body":body,"instrument":instrument,"frame":frame},
            "output":{"loaded":engine.kernel_generation(),"success":result.is_ok()},"error":result.is_err()
        })
    });
    result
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
    send: &[String],
) -> Result<()> {
    let mut engine = configured_engine();
    let _trace = engine.debug_trace_scope();
    let result = (|| {
        if ask.is_some() && !consent {
            bail!("--ask requires --consent");
        }
        if !send.is_empty() && (!enable_http || ask.is_none() || standards.is_none() || send.len() > 5) {
            bail!("--send-redistributable requires --standards, --enable-http, --ask and 1 to 5 SHA-256 digests");
        }
        if let Some(provider) = provider {
            match provider.to_ascii_lowercase().as_str() {
                "mock" => engine.set_ai_provider(stkcraft_engine::AiProvider::Mock),
                "http" => engine.set_ai_provider(stkcraft_engine::AiProvider::Http),
                _ => bail!("--provider expects mock or http"),
            }
        }
        if enable_mock && (enable_http || provider.is_some_and(|p| p.eq_ignore_ascii_case("http")))
            || enable_http && provider.is_some_and(|p| p.eq_ignore_ascii_case("mock"))
        {
            bail!("select only one AI provider");
        }
        if enable_http || enable_mock {
            engine.set_ai_provider(if enable_http { stkcraft_engine::AiProvider::Http } else { stkcraft_engine::AiProvider::Mock });
            engine.set_ai_enabled(true);
        }
        if let Some(endpoint) = endpoint {
            engine.ai_config_mut().endpoint = endpoint.to_string();
        }
        if ask.is_some() && !enable_http && !enable_mock {
            bail!("AI is disabled");
        }
        if enable_http && ask.is_some() && engine.execute("ai.status", &Value::Null)?.get("keyAvailable") != Some(&Value::Bool(true)) {
            bail!("API key is missing (set DEEPSEEK_API_KEY)");
        }
        if let Some(path) = standards {
            let mut params = serde_json::json!({"path":path.to_str().context("expected a UTF-8 standards path")?});
            if !send.is_empty() {
                params["redistributableSha256"] = serde_json::json!(send);
            }
            engine.execute("standards.mount", &params).context("cannot mount standards library")?;
        }
        if let Some(question) = ask {
            let mut params = serde_json::json!({"question":question,"consent":consent});
            if !send.is_empty() {
                engine.ai_config_mut().send_standards_text = true;
                params["standardsSha256"] = serde_json::json!(send);
            }
            let answer = engine.execute("ai.ask", &params).context("cannot ask the AI")?;
            println!("{answer}");
        } else {
            let result = engine.execute("ai.status", &Value::Null).context("cannot read the AI status")?;
            println!("{result}");
        }
        Ok(())
    })();
    stkcraft_trace::function_result("cli::run_ai", || {
        serde_json::json!({
            "input":{"question":ask.is_some(),"status":status,"library":standards.is_some(),"consent":consent,"http":enable_http,"sources":send.len()},
            "output":{"success":result.is_ok()},"error":result.is_err().then_some("ai_request")
        })
    });
    result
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

fn mcp(mut engine: Engine, project: Option<&Path>, eop_file: Option<&Path>, read_only: bool) -> Result<()> {
    use stkcraft_mcp::{Access, serve};

    let _scope = engine.debug_trace_scope();
    let mut served = 0usize;
    let mut failure = "transport";
    let mut loaded = false;
    let result: Result<()> = (|| {
        if let Some(path) = project {
            open_project(&mut engine, path, eop_file).map_err(|(class, e)| {
                failure = class;
                e
            })?;
            loaded = true;
        } else if eop_file.is_some() {
            failure = "daily_eop";
            bail!("daily EOP requires a project");
        }
        let access = if read_only { Access::ReadOnly } else { Access::ReadWrite };
        eprintln!("stkcraft-cli mcp: stdio JSON-RPC 2.0");
        served = serve(&mut engine, access, std::io::stdin().lock(), std::io::stdout().lock()).context("MCP transport failed")?;
        Ok(())
    })();
    stkcraft_trace::function_result("cli::mcp", || {
        serde_json::json!({
            "input":{"has_project":project.is_some(),"has_daily_file":eop_file.is_some(),"read_only":read_only,"kernels":engine.kernel_generation()},
            "output":{"project_loaded":loaded,"daily_bound":loaded && eop_file.is_some(),"responses":served},
            "error":result.is_err().then_some(failure)
        })
    });
    result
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
        render(&mut first, &at_zero, 64, 64, 0.0, None, None).unwrap();
        let mut later = Engine::new();
        render(&mut later, &at_thirty, 64, 64, 30.0, None, None).unwrap();
        let time = render(&mut Engine::new(), &refused, 64, 64, f64::NAN, None, None).unwrap_err().to_string();
        let size = render(&mut Engine::new(), &refused, 0, 64, 0.0, None, None).unwrap_err().to_string();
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
