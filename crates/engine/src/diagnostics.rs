//! Local, bounded diagnostic records. Parameters, paths and object names are never recorded.
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde_json::{Value, json};

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const FILE_COUNT: u64 = 3;
const MAX_RECORD_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}
impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostics(Arc<Mutex<Writer>>);

#[derive(Debug)]
struct Writer {
    directory: PathBuf,
    session: String,
    streams: BTreeMap<(Level, TraceGroup), Stream>,
    sequence: u64,
    debug_enabled: bool,
    last_scene: Option<String>,
    last_visualization: Option<String>,
}

#[derive(Debug)]
struct Stream {
    file: File,
    slot: u64,
    bytes: u64,
}

// High-volume rendering and math calls must not evict mission diagnostics.
// The fixed groups also bound the number of open files and disk usage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TraceGroup {
    Core,
    Math,
    Render,
}

impl TraceGroup {
    fn for_record(level: Level, event: &str, fields: &Value) -> Self {
        if level != Level::Debug || !matches!(event, "function.enter" | "function.trace") {
            return Self::Core;
        }
        let function = fields.get("function").and_then(Value::as_str).unwrap_or_default();
        if function.starts_with("render::") {
            Self::Render
        } else if ["Vec3::", "Mat3::", "Quat::", "Quaternion::", "math::"].iter().any(|prefix| function.starts_with(prefix)) {
            Self::Math
        } else {
            Self::Core
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Math => "math",
            Self::Render => "render",
        }
    }
}

impl Diagnostics {
    /// Create a separate session log to avoid concurrent processes overwriting each other.
    pub fn open(directory: &Path) -> io::Result<Self> {
        Self::open_with_debug(directory, false)
    }

    pub fn open_with_debug(directory: &Path, debug_enabled: bool) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let session = format!("{}-{}", Utc::now().format("%Y%m%dT%H%M%S%.9fZ"), std::process::id());
        for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
            fs::create_dir_all(directory.join(level.as_str().to_ascii_lowercase()))?;
        }
        let mut writer = Writer {
            directory: directory.to_path_buf(),
            session,
            streams: BTreeMap::new(),
            sequence: 0,
            debug_enabled,
            last_scene: None,
            last_visualization: None,
        };
        writer.write(Level::Info, "session.start", json!({"version": env!("CARGO_PKG_VERSION"), "schema": 1}))?;
        Ok(Self(Arc::new(Mutex::new(writer))))
    }

    pub fn default_directory() -> io::Result<PathBuf> {
        let executable = std::env::current_exe()?;
        let parent = executable.parent().ok_or_else(|| io::Error::other("executable has no parent directory"))?;
        Ok(parent.join("logs"))
    }

    /// Install a thread-scoped sink only for explicitly enabled test traces.
    pub fn with_function_traces<R>(&self, operation: impl FnOnce() -> R) -> R {
        let enabled = self.0.lock().map(|writer| writer.debug_enabled).unwrap_or(false);
        if enabled { stkcraft_trace::with_sink(Arc::new(self.clone()), operation) } else { operation() }
    }

    /// Only call with explicitly selected, non-sensitive fields, never raw command parameters or errors.
    pub fn record(&self, level: Level, event: &'static str, fields: Value) {
        if let Ok(mut writer) = self.0.lock() {
            if level == Level::Debug && !writer.debug_enabled {
                return;
            }
            if let Err(error) = writer.write(level, event, fields) {
                eprintln!("STKCraft diagnostic log write failed: {error}");
            }
        } else {
            eprintln!("STKCraft diagnostic log unavailable: lock poisoned");
        }
    }

    /// Avoid emitting one identical scene record on every UI frame.
    pub fn scene(&self, signature: String, fields: Value) {
        if let Ok(mut writer) = self.0.lock() {
            if !writer.debug_enabled {
                return;
            }
            if writer.last_scene.as_ref() == Some(&signature) {
                return;
            }
            if let Err(error) = writer.write(Level::Debug, "scene.snapshot", fields) {
                eprintln!("STKCraft diagnostic log write failed: {error}");
            } else {
                writer.last_scene = Some(signature);
            }
        }
    }

    pub fn visualization(&self, signature: String, fields: Value) {
        if let Ok(mut writer) = self.0.lock() {
            if writer.last_visualization.as_ref() == Some(&signature) {
                return;
            }
            let level = if fields["notices"].as_array().is_some_and(|items| !items.is_empty()) { Level::Warn } else { Level::Debug };
            if level == Level::Debug && !writer.debug_enabled {
                return;
            }
            if let Err(error) = writer.write(level, "visualization.snapshot", fields) {
                eprintln!("STKCraft diagnostic log write failed: {error}");
            } else {
                writer.last_visualization = Some(signature);
            }
        }
    }
}

impl stkcraft_trace::Sink for Diagnostics {
    fn function_start(&self, call_id: u64, function: &'static str, input: &Value) {
        self.record(Level::Debug, "function.enter", json!({"call_id":call_id,"function":function,"input":input}));
    }

    fn function_result(&self, call_id: u64, function: &'static str, input: Value, output: Value) {
        self.record(Level::Debug, "function.trace", json!({"call_id":call_id,"function":function,"input":input,"output":output}));
    }
}

impl Writer {
    fn write(&mut self, level: Level, event: &'static str, fields: Value) -> io::Result<()> {
        let next = self.sequence.saturating_add(1);
        let group = TraceGroup::for_record(level, event, &fields);
        let record = json!({"schema":1,"version":env!("CARGO_PKG_VERSION"),"session":self.session,"sequence":next,"utc":Utc::now().to_rfc3339(),"event":event,"level":level.as_str(),"fields":fields});
        let mut line = serde_json::to_vec(&record).map_err(io::Error::other)?;
        line.push(b'\n');
        if line.len() > MAX_RECORD_BYTES {
            return Err(io::Error::other("diagnostic record exceeds size limit"));
        }
        let directory = self.directory.join(level.as_str().to_ascii_lowercase());
        let session = &self.session;
        let key = (level, group);
        let prefix = if level == Level::Debug { format!("{session}-{}", group.name()) } else { session.to_string() };
        if let std::collections::btree_map::Entry::Vacant(entry) = self.streams.entry(key) {
            let path = directory.join(format!("{prefix}-0.jsonl"));
            let file = OpenOptions::new().write(true).create_new(true).open(path)?;
            entry.insert(Stream { file, slot: 0, bytes: 0 });
        }
        let stream = self.streams.get_mut(&key).ok_or_else(|| io::Error::other("log stream unavailable"))?;
        if stream.bytes.saturating_add(line.len() as u64) > MAX_FILE_BYTES {
            let slot = (stream.slot + 1) % FILE_COUNT;
            let path = directory.join(format!("{prefix}-{slot}.jsonl"));
            stream.file = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
            stream.slot = slot;
            stream.bytes = 0;
        }
        stream.file.write_all(&line)?;
        stream.file.flush()?;
        self.sequence = next;
        stream.bytes += line.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn directory() -> PathBuf {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::directory", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result =
            (move || std::env::temp_dir().join(format!("stkcraft-diagnostics-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    fn read_records(dir: &Path) -> Vec<Value> {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::read_records", || stkcraft_trace::json!({"dir":"redacted"}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut records = Vec::new();
            for level in ["debug", "info", "warn", "error"] {
                for entry in fs::read_dir(dir.join(level)).unwrap() {
                    let text = fs::read_to_string(entry.unwrap().path()).unwrap();
                    records.extend(text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()));
                }
            }
            records.sort_by_key(|item| item["sequence"].as_u64().unwrap());
            records
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"count":__result.len()}));
        __result
    }

    #[test]
    fn default_log_directory_is_next_to_executable() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::default_log_directory_is_next_to_executable", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let executable = std::env::current_exe().unwrap();
            assert_eq!(Diagnostics::default_directory().unwrap(), executable.parent().unwrap().join("logs"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn debug_records_are_enabled_only_in_explicit_test_mode() {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::debug_records_are_enabled_only_in_explicit_test_mode", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let normal_dir = directory();
            let normal = Diagnostics::open(&normal_dir).unwrap();
            normal.record(Level::Debug, "function.result", json!({"function":"test", "result":1}));
            normal.record(Level::Warn, "test.warning", json!({}));
            assert!(fs::read_dir(normal_dir.join("debug")).unwrap().next().is_none());
            assert_eq!(read_records(&normal_dir).iter().filter(|v| v["event"] == "test.warning").count(), 1);
            let debug_dir = directory();
            let debug = Diagnostics::open_with_debug(&debug_dir, true).unwrap();
            debug.record(Level::Debug, "function.result", json!({"function":"test", "result":1}));
            assert_eq!(read_records(&debug_dir).iter().filter(|v| v["event"] == "function.result").count(), 1);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn kernel_state_trace_records_safe_numeric_inputs_and_failure() {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::kernel_state_trace_records_safe_numeric_inputs_and_failure", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
            assert!(engine.execute("kernel.state", &json!({"target":399,"center":10,"et":42.5,"token":"secret"})).is_err());
            let records = read_records(&dir);
            let trace = records.iter().find(|record| record["event"] == "function.result").unwrap();
            assert_eq!(trace["fields"]["function"], "cmd_kernel_state");
            assert_eq!(trace["fields"]["input"]["target"], 399);
            assert_eq!(trace["fields"]["input"]["et_tdb_s"], 42.5);
            assert_eq!(trace["fields"]["result"], "error");
            assert!(!serde_json::to_string(&records).unwrap().contains("secret"));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spice_time_trace_records_exact_input_and_numeric_output() {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::spice_time_trace_records_exact_input_and_numeric_output", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
            crate::time_fixture::load(&mut engine);
            let epoch = stkcraft_time::Epoch::from_tai_nanoseconds(37);
            let et = engine.spice_et(epoch).unwrap();
            let records = read_records(&dir);
            let trace = records.iter().find(|record| record["event"] == "function.spice_et").unwrap();
            assert_eq!(trace["fields"]["function"], "Engine::spice_et");
            assert_eq!(trace["fields"]["input"]["epoch_tai"]["nanoseconds"], 37);
            assert_eq!(trace["fields"]["output"]["et_tdb_s"].as_f64(), Some(et));
            assert!(trace["fields"]["input"]["lsk_sha256"].is_string());
            let nested = records
                .iter()
                .find(|record| record["event"] == "function.trace" && record["fields"]["function"] == "SpiceTimeModel::et_from_epoch")
                .unwrap();
            assert_eq!(nested["fields"]["input"]["tai_nanoseconds"], "37");
            assert_eq!(nested["fields"]["output"]["et_tdb_s"].as_f64(), Some(et));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn spice_time_trace_records_missing_lsk_without_inventing_output() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::spice_time_trace_records_missing_lsk_without_inventing_output", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
            assert!(engine.spice_et(stkcraft_time::Epoch::default()).is_err());
            let records = read_records(&dir);
            let trace = records.iter().find(|record| record["event"] == "function.spice_et").unwrap();
            assert!(trace["fields"]["input"]["lsk_sha256"].is_null());
            assert!(trace["fields"]["output"]["et_tdb_s"].is_null());
            assert!(trace["fields"]["output"]["error_class"].is_string());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn shared_trace_records_nested_time_and_frame_values() {
        let __trace =
            stkcraft_trace::begin(
                "crates::engine::src::diagnostics::shared_trace_records_nested_time_and_frame_values",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            let (epoch, vector) = log.with_function_traces(|| {
                let epoch = stkcraft_time::Epoch::from_tai_seconds_decimal("1.000000037").unwrap();
                let vector = stkcraft_frames::transform(
                    stkcraft_frames::Frame::Icrf,
                    stkcraft_frames::Frame::J2000,
                    stkcraft_math::Vec3::new(1.0, 2.0, 3.0),
                    stkcraft_time::TaiSeconds(1.0),
                    &stkcraft_frames::Eop::default(),
                )
                .unwrap();
                (epoch, vector)
            });
            let records = read_records(&dir);
            let time =
                records.iter().find(|r| r["event"] == "function.trace" && r["fields"]["function"] == "Epoch::from_tai_seconds_decimal").unwrap();
            assert_eq!(time["fields"]["output"]["tai_nanoseconds"], epoch.tai_nanoseconds().to_string());
            let frame = records.iter().find(|r| r["event"] == "function.trace" && r["fields"]["function"] == "frames::transform").unwrap();
            assert_eq!(frame["fields"]["input"]["from"], "icrf");
            assert_eq!(frame["fields"]["output"]["vector"][0].as_f64(), Some(vector.x));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn host_state_trace_records_epoch_vectors_and_source() {
        let trace = stkcraft_trace::begin("diagnostics::tests::host_state_trace_records_epoch_vectors_and_source", || json!({}));
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        let epoch = stkcraft_time::Epoch::from_tai_seconds_decimal("1.000000037").unwrap();
        let state = log.with_function_traces(|| crate::Engine::new().resolved_host_state(stkcraft_ephem::BodyId::Earth, epoch, 0)).unwrap();
        let records = read_records(&dir);
        let record =
            records.iter().find(|r| r["event"] == "function.trace" && r["fields"]["function"] == "engine::Engine::resolved_host_state").unwrap();
        assert_eq!(record["fields"]["input"]["tai_nanoseconds"], epoch.tai_nanoseconds().to_string());
        assert_eq!(record["fields"]["output"]["source"], "identity");
        assert_eq!(record["fields"]["output"]["state"]["position_km"][0].as_f64(), Some(state.0.position_km.x));
        assert_eq!(record["fields"]["output"]["state"]["velocity_km_per_s"][1].as_f64(), Some(state.0.velocity_km_s.y));
        stkcraft_trace::finish(trace, || json!({"completed":true}));
    }

    #[test]
    fn spk_log_preserves_nonfinite_values_and_axes() {
        let trace = stkcraft_trace::begin("diagnostics::tests::spk_log_preserves_nonfinite_values_and_axes", || json!({}));
        let state = stkcraft_ephem::spice::SpkState {
            position_km: stkcraft_math::Vec3::new(1.25, -2.5, f64::NAN),
            velocity_km_s: stkcraft_math::Vec3::new(0.125, -0.25, f64::INFINITY),
            frame: stkcraft_ephem::spice::SPK_STATE_FRAME_ICRF,
        };
        let output = crate::trace_spk_values(&state);
        assert_eq!(output["position_km"], json!([1.25, -2.5, "NaN"]));
        assert_eq!(output["velocity_km_per_s"], json!([0.125, -0.25, "+Infinity"]));
        stkcraft_trace::finish(trace, || json!({"completed":true}));
    }

    #[test]
    fn entry_is_written_before_operation_and_matches_completion() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        log.with_function_traces(|| {
            stkcraft_trace::function(
                "long_operation",
                || json!({"input":42}),
                || {
                    let records = read_records(&dir);
                    assert!(records.iter().any(|r| r["event"] == "function.enter" && r["fields"]["function"] == "long_operation"));
                    assert!(!records.iter().any(|r| r["event"] == "function.trace" && r["fields"]["function"] == "long_operation"));
                    7
                },
                |value| json!({"result":value}),
            )
        });
        let records = read_records(&dir);
        let entry = records.iter().find(|r| r["event"] == "function.enter" && r["fields"]["function"] == "long_operation").unwrap();
        let exit = records.iter().find(|r| r["event"] == "function.trace" && r["fields"]["function"] == "long_operation").unwrap();
        assert_eq!(entry["fields"]["call_id"], exit["fields"]["call_id"]);
        assert_eq!(exit["fields"]["output"]["result"], 7);
    }

    #[test]
    fn shared_trace_records_propagator_inputs_and_outputs_without_tle_name() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::shared_trace_records_propagator_inputs_and_outputs_without_tle_name", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            let scenario = stkcraft_scenario::Scenario::sample();
            let tle = scenario.satellites[0].orbit_source.tle().unwrap();
            let state = log.with_function_traces(|| stkcraft_astro::propagate(tle, &stkcraft_astro::Propagator::Sgp4, 2.0)).unwrap();
            let records = read_records(&dir);
            let trace = records.iter().find(|r| r["event"] == "function.trace" && r["fields"]["function"] == "astro::propagate").unwrap();
            assert_eq!(trace["fields"]["input"]["minutes"], 2.0);
            assert_eq!(trace["fields"]["output"]["position_km"][0].as_f64(), Some(state.position_km.x));
            assert!(!serde_json::to_string(trace).unwrap().contains(&tle.name));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn severities_are_written_to_separate_directories() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::severities_are_written_to_separate_directories", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
                log.record(level, "test.directory", json!({"function":"test", "output":42}));
                let files: Vec<_> = fs::read_dir(dir.join(level.as_str().to_ascii_lowercase())).unwrap().map(|item| item.unwrap().path()).collect();
                assert_eq!(files.len(), 1);
                let records: Vec<Value> = fs::read_to_string(&files[0]).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
                assert!(records.iter().any(|item| item["level"] == level.as_str() && item["fields"]["output"] == 42));
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn records_explicit_severity_levels() {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::records_explicit_severity_levels", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
                log.record(level, "test.severity", json!({}));
            }
            let records = read_records(&dir);
            assert_eq!(records.iter().map(|item| item["level"].as_str().unwrap()).collect::<Vec<_>>(), ["INFO", "DEBUG", "INFO", "WARN", "ERROR"]);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn command_records_do_not_include_parameters_or_unknown_command_text() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::command_records_do_not_include_parameters_or_unknown_command_text", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(log);
            engine.execute("scenario.sample", &Value::Null).unwrap();
            assert!(engine.execute("secret-command-text", &json!({"token":"private-token"})).is_err());
            assert!(engine.execute("kernel.load", &json!({"path":"private-token"})).is_err());
            let records = read_records(&dir);
            let content = serde_json::to_string(&records).unwrap();
            assert!(!content.contains("private-token"));
            assert!(!content.contains("secret-command-text"));
            let commands: Vec<_> = records.iter().filter(|record| record["event"] == "command.finish").collect();
            assert_eq!(commands.len(), 3);
            assert_eq!(commands[0]["fields"]["command"], "scenario.sample");
            assert_eq!(commands[1]["fields"]["error_class"], "unknown_command");
            assert_eq!(commands[2]["fields"]["command"], "kernel.load");
            for (index, record) in records.iter().enumerate() {
                assert_eq!(record["sequence"], index + 1);
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn screenshot_refusal_records_structured_catalog_reason_without_paths() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::screenshot_refusal_records_structured_catalog_reason_without_paths", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(log);
            engine.record_screenshot_refusal("mars", "sun");
            let records = read_records(&dir);
            assert_eq!(records[1]["event"], "screenshot.refused");
            assert_eq!(records[1]["fields"]["reason"], "incompatible_analytic_body");
            assert_eq!(records[1]["fields"]["body"], "mars");
            assert_eq!(records[1]["fields"]["kernel_parent"], "sun");
            assert!(records[1]["fields"].get("path").is_none());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rotation_is_bounded_and_records_remain_valid_json() {
        let __trace =
            stkcraft_trace::begin(
                "crates::engine::src::diagnostics::rotation_is_bounded_and_records_remain_valid_json",
                || stkcraft_trace::json!({}),
            );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let log = Diagnostics::open_with_debug(&dir, true).unwrap();
            log.record(Level::Debug, "test", json!({"index":-1}));
            for index in 0..5 {
                log.0.lock().unwrap().streams.get_mut(&(Level::Debug, TraceGroup::Core)).unwrap().bytes = MAX_FILE_BYTES;
                log.record(Level::Debug, "test", json!({"index":index}));
            }
            let files: Vec<_> = fs::read_dir(dir.join("debug")).unwrap().map(|entry| entry.unwrap().path()).collect();
            assert_eq!(files.len(), FILE_COUNT as usize);
            for path in files {
                for line in fs::read_to_string(path).unwrap().lines() {
                    let record: Value = serde_json::from_str(line).unwrap();
                    assert_eq!(record["event"], "test");
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rendering_rotation_does_not_evict_core_calculation() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        log.record(Level::Debug, "function.trace", json!({"function":"Engine::spice_et", "output":{"et_tdb_s":42.5}}));
        log.record(Level::Debug, "function.trace", json!({"function":"render::raster::blend_pixel", "output":{"x":1}}));
        for x in 0..5 {
            log.0.lock().unwrap().streams.get_mut(&(Level::Debug, TraceGroup::Render)).unwrap().bytes = MAX_FILE_BYTES;
            log.record(Level::Debug, "function.trace", json!({"function":"render::raster::blend_pixel", "output":{"x":x}}));
        }
        let records = read_records(&dir);
        assert!(records.iter().any(|record| record["fields"]["function"] == "Engine::spice_et" && record["fields"]["output"]["et_tdb_s"] == 42.5));
        assert_eq!(fs::read_dir(dir.join("debug")).unwrap().count(), FILE_COUNT as usize + 1);
    }

    #[test]
    fn snapshot_identity_changes_even_when_replacement_has_same_epoch() {
        let __trace =
            stkcraft_trace::begin("crates::engine::src::diagnostics::snapshot_identity_changes_even_when_replacement_has_same_epoch", || {
                stkcraft_trace::json!({})
            });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let mut engine = crate::Engine::new();
            engine.execute("scenario.sample", &Value::Null).unwrap();
            let before = engine.scene_revision().unwrap();
            let epoch = crate::engine_tai(&engine).0;
            engine.execute("scenario.sample", &Value::Null).unwrap();
            assert_eq!(crate::engine_tai(&engine).0, epoch);
            assert_ne!(engine.scene_revision().unwrap(), before);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn missing_kernel_trajectory_is_recorded_with_epoch_and_reason() {
        let __trace = stkcraft_trace::begin("crates::engine::src::diagnostics::missing_kernel_trajectory_is_recorded_with_epoch_and_reason", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let dir = directory();
            let mut engine = crate::Engine::new();
            engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
            engine.execute("scenario.sample", &Value::Null).unwrap();
            crate::time_fixture::load(&mut engine);
            engine.scene_states().unwrap();
            engine.scene_body_trajectories("earth").unwrap();
            let records = read_records(&dir);
            let scene = records.iter().find(|record| record["event"] == "scene.snapshot").unwrap();
            assert_eq!(scene["fields"]["origin"], "earth");
            assert_eq!(scene["fields"]["function"], "Engine::scene_states_inner");
            assert!(scene["fields"]["body_positions"].is_array());
            assert!(scene["fields"]["no_kernel_state"].as_array().unwrap().iter().any(|value| value == "moon"));
            let track = records.iter().find(|record| record["event"] == "trajectory.sample").unwrap();
            assert_eq!(track["level"], "DEBUG");
            assert_eq!(track["fields"]["function"], "BodyTrajectoryQuery::sample_inner");
            assert_eq!(track["fields"]["host"], "earth");
            assert!(track["fields"]["epoch_et_tdb"].is_number());
            assert!(track["fields"]["unavailable"].as_array().unwrap().iter().any(|value| value["body"] == "moon" && value["reason"].is_string()));
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
