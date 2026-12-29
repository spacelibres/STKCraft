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
    streams: BTreeMap<Level, Stream>,
    sequence: u64,
    debug_enabled: bool,
    last_scene: Option<String>,
    last_visualization: Option<String>,
    last_revision: Option<String>,
}

#[derive(Debug)]
struct Stream {
    file: File,
    slot: u64,
    bytes: u64,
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
            last_revision: None,
        };
        writer.write(Level::Info, "session.start", json!({"version": env!("CARGO_PKG_VERSION"), "schema": 1}))?;
        Ok(Self(Arc::new(Mutex::new(writer))))
    }

    pub fn default_directory() -> io::Result<PathBuf> {
        let executable = std::env::current_exe()?;
        let parent = executable.parent().ok_or_else(|| io::Error::other("executable has no parent directory"))?;
        Ok(parent.join("logs"))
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

    /// One DEBUG record per distinct scene revision; the UI asks for the revision every frame.
    pub fn revision(&self, signature: String, fields: Value) {
        if let Ok(mut writer) = self.0.lock() {
            if !writer.debug_enabled || writer.last_revision.as_ref() == Some(&signature) {
                return;
            }
            if let Err(error) = writer.write(Level::Debug, "scene.revision", fields) {
                eprintln!("STKCraft diagnostic log write failed: {error}");
            } else {
                writer.last_revision = Some(signature);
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

/// Lets lower-layer crates write DEBUG function traces through this session log.
impl stkcraft_trace::Sink for Diagnostics {
    fn debug_enabled(&self) -> bool {
        self.0.lock().is_ok_and(|writer| writer.debug_enabled)
    }

    fn record_debug(&self, event: &'static str, fields: Value) {
        self.record(Level::Debug, event, fields);
    }
}

impl Writer {
    fn write(&mut self, level: Level, event: &'static str, fields: Value) -> io::Result<()> {
        let next = self.sequence.saturating_add(1);
        let record = json!({"schema":1,"version":env!("CARGO_PKG_VERSION"),"session":self.session,"sequence":next,"utc":Utc::now().to_rfc3339(),"event":event,"level":level.as_str(),"fields":fields});
        let mut line = serde_json::to_vec(&record).map_err(io::Error::other)?;
        line.push(b'\n');
        if line.len() > MAX_RECORD_BYTES {
            return Err(io::Error::other("diagnostic record exceeds size limit"));
        }
        let directory = self.directory.join(level.as_str().to_ascii_lowercase());
        let session = &self.session;
        if let std::collections::btree_map::Entry::Vacant(entry) = self.streams.entry(level) {
            let path = directory.join(format!("{session}-0.jsonl"));
            let file = OpenOptions::new().write(true).create_new(true).open(path)?;
            entry.insert(Stream { file, slot: 0, bytes: 0 });
        }
        let stream = self.streams.get_mut(&level).ok_or_else(|| io::Error::other("log stream unavailable"))?;
        if stream.bytes.saturating_add(line.len() as u64) > MAX_FILE_BYTES {
            let slot = (stream.slot + 1) % FILE_COUNT;
            let path = directory.join(format!("{session}-{slot}.jsonl"));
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
        // Windows can recycle a PID while an older test session still has
        // logs on disk. Reserve the directory before inspecting any records.
        let stamp = Utc::now().timestamp_micros();
        for _ in 0..64 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("stkcraft-diagnostics-{}-{stamp}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return path,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create test log directory: {e}"),
            }
        }
        panic!("cannot reserve a fresh test log directory");
    }

    fn read_records(dir: &Path) -> Vec<Value> {
        let mut records = Vec::new();
        for level in ["debug", "info", "warn", "error"] {
            for entry in fs::read_dir(dir.join(level)).unwrap() {
                let text = fs::read_to_string(entry.unwrap().path()).unwrap();
                records.extend(text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()));
            }
        }
        records.sort_by_key(|item| item["sequence"].as_u64().unwrap());
        records
    }

    #[test]
    fn default_log_directory_is_next_to_executable() {
        let executable = std::env::current_exe().unwrap();
        assert_eq!(Diagnostics::default_directory().unwrap(), executable.parent().unwrap().join("logs"));
    }

    #[test]
    fn debug_records_are_enabled_only_in_explicit_test_mode() {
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
    }

    #[test]
    fn text_pck_diagnostics_follow_each_query_and_exclude_private_data() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        let file = dir.join("private-marker.tpc");
        let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM=2\nBODY301_GM='private-marker'\n";
        fs::write(&file, bytes).unwrap();
        let _scope = engine.debug_trace_scope();
        assert!(crate::parse_kernel_bytes(b"private-marker".to_vec()).is_err());
        let loaded = crate::read_gm_pck(&file).unwrap();
        assert!(crate::gm_from_pck(&loaded, 301).is_err());
        assert_eq!(crate::gm_from_pck(&loaded, 399).unwrap(), 2.);
        engine.execute("kernel.load", &json!({"path":file})).unwrap();
        engine.execute("kernel.constants", &json!({"body":399})).unwrap();
        assert!(engine.execute("kernel.constants", &json!({"body":301})).is_err());
        let records = read_records(&dir);
        for name in ["parse_kernel_bytes", "Engine::body_constants", "cmd_kernel_constants", "gm_from_pck"] {
            let function = format!("engine::{name}");
            let fields: Vec<_> = records.iter().map(|r| &r["fields"]).filter(|v| v["function"] == function).collect();
            assert!(fields.iter().any(|v| v["error"] == false || v["error"].is_null()), "success {function}");
            assert!(fields.iter().any(|v| v["error"] == true || v["error"].is_string()), "failure {function}");
            assert!(!format!("{fields:?}").contains("private-marker"));
        }
    }

    #[test]
    fn kernel_state_trace_records_safe_numeric_inputs_and_failure() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        assert!(engine.execute("kernel.state", &json!({"target":399,"center":10,"et":42.5})).is_err());
        let records = read_records(&dir);
        let trace = records.iter().find(|record| record["event"] == "function.result" && record["fields"]["function"] == "cmd_kernel_state").unwrap();
        assert_eq!(trace["fields"]["input"]["target"], 399);
        assert_eq!(trace["fields"]["input"]["et_tdb_s"], 42.5);
        assert_eq!(trace["fields"]["result"], "error");
    }

    /// A key `kernel.state` does not declare is refused before the command runs; the log names the
    /// error class only and never the key's value.
    #[test]
    fn kernel_state_refuses_unknown_keys_without_logging_values() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        let error = engine.execute("kernel.state", &json!({"target":399,"center":10,"et":42.5,"token":"secret"})).unwrap_err();
        assert!(matches!(error, crate::EngineError::InvalidParams(_)), "{error}");
        let records = read_records(&dir);
        let content = serde_json::to_string(&records).unwrap();
        assert!(!content.contains("secret"));
        assert!(!records.iter().any(|record| record["fields"]["function"] == "cmd_kernel_state"), "the command must not run");
        let check = records.iter().find(|record| record["fields"]["function"] == "engine::validate_params").unwrap();
        assert_eq!(check["fields"]["error_class"], "unknown_parameter");
        assert_eq!(check["fields"]["input"]["keys"], 4);
        let finish = records.iter().find(|record| record["event"] == "command.finish").unwrap();
        assert_eq!(finish["fields"]["error_class"], "invalid_params");
    }

    #[test]
    fn spice_time_trace_records_exact_input_and_numeric_output() {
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
    }

    #[test]
    fn spice_time_trace_records_missing_lsk_without_inventing_output() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        assert!(engine.spice_et(stkcraft_time::Epoch::default()).is_err());
        let records = read_records(&dir);
        let trace = records.iter().find(|record| record["event"] == "function.spice_et").unwrap();
        assert!(trace["fields"]["input"]["lsk_sha256"].is_null());
        assert!(trace["fields"]["output"]["et_tdb_s"].is_null());
        assert!(trace["fields"]["output"]["error_class"].is_string());
    }

    fn time_at_traces(dir: &Path) -> Vec<Value> {
        read_records(dir).into_iter().filter(|record| record["fields"]["function"] == "Scenario::time_at").collect()
    }

    #[test]
    fn lower_layer_traces_are_recorded_only_inside_commands() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let name = engine.require_scenario().unwrap().satellites[0].name.clone();
        engine.mission_state(&name, stkcraft_frames::Frame::Icrf, 0.0).unwrap();
        assert!(time_at_traces(&dir).is_empty(), "no sink is installed outside a command");
        engine.execute("object.state", &json!({"name": name})).unwrap();
        let traces = time_at_traces(&dir);
        assert!(!traces.is_empty());
        assert!(traces.len() <= stkcraft_trace::MAX_RECORDS_PER_FUNCTION as usize);
        assert_eq!(traces[0]["level"], "DEBUG");
        assert_eq!(traces[0]["event"], "function.result");
        assert_eq!(traces[0]["fields"]["input"]["time_scale"], "TAI");
        assert!(traces[0]["fields"]["output"]["epoch_tai"]["seconds"].is_i64());
        assert!(!serde_json::to_string(&traces).unwrap().contains(&name), "object names are not traced");
    }

    #[test]
    fn lower_layer_traces_respect_disabled_debug() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open(&dir).unwrap());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let name = engine.require_scenario().unwrap().satellites[0].name.clone();
        engine.execute("object.state", &json!({"name": name})).unwrap();
        assert!(time_at_traces(&dir).is_empty());
    }

    #[test]
    fn severities_are_written_to_separate_directories() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
            log.record(level, "test.directory", json!({"function":"test", "output":42}));
            let files: Vec<_> = fs::read_dir(dir.join(level.as_str().to_ascii_lowercase())).unwrap().map(|item| item.unwrap().path()).collect();
            assert_eq!(files.len(), 1);
            let records: Vec<Value> = fs::read_to_string(&files[0]).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
            assert!(records.iter().any(|item| item["level"] == level.as_str() && item["fields"]["output"] == 42));
        }
    }

    #[test]
    fn records_explicit_severity_levels() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
            log.record(level, "test.severity", json!({}));
        }
        let records = read_records(&dir);
        assert_eq!(records.iter().map(|item| item["level"].as_str().unwrap()).collect::<Vec<_>>(), ["INFO", "DEBUG", "INFO", "WARN", "ERROR"]);
    }

    #[test]
    fn command_records_do_not_include_parameters_or_unknown_command_text() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(log);
        engine.execute("scenario.sample", &Value::Null).unwrap();
        assert!(engine.execute("secret-command-text", &json!({"token":"private-token"})).is_err());
        assert!(engine.execute("kernel.load", &json!({"path":"private-token"})).is_err());
        let all = read_records(&dir);
        let content = serde_json::to_string(&all).unwrap();
        assert!(!content.contains("private-token"));
        assert!(!content.contains("secret-command-text"));
        // The DEBUG parameter-check traces sit between the command records; they carry counts only.
        let checks: Vec<&Value> = all.iter().filter(|record| record["fields"]["function"] == "engine::validate_params").collect();
        assert_eq!(checks.len(), 2);
        assert!(checks.iter().all(|record| record["fields"]["input"].as_object().is_some_and(|input| input.len() == 4)));
        let records: Vec<&Value> = all.iter().filter(|record| record["event"] != "function.result").collect();
        assert_eq!(records.len(), 4);
        assert_eq!(records[1]["fields"]["command"], "scenario.sample");
        assert_eq!(records[2]["fields"]["error_class"], "unknown_command");
        assert_eq!(records[3]["fields"]["command"], "kernel.load");
        for (index, record) in all.iter().enumerate() {
            assert_eq!(record["sequence"], index + 1);
        }
    }

    #[test]
    fn screenshot_refusal_records_structured_catalog_reason_without_paths() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(log);
        engine.record_screenshot_refusal("incompatible_analytic_body", "mars", "sun");
        let records = read_records(&dir);
        assert_eq!(records[1]["event"], "screenshot.refused");
        assert_eq!(records[1]["fields"]["reason"], "incompatible_analytic_body");
        assert_eq!(records[1]["fields"]["body"], "mars");
        assert_eq!(records[1]["fields"]["kernel_parent"], "sun");
        assert!(records[1]["fields"].get("path").is_none());
    }

    #[test]
    fn rotation_is_bounded_and_records_remain_valid_json() {
        let dir = directory();
        let log = Diagnostics::open_with_debug(&dir, true).unwrap();
        log.record(Level::Debug, "test", json!({"index":-1}));
        for index in 0..5 {
            log.0.lock().unwrap().streams.get_mut(&Level::Debug).unwrap().bytes = MAX_FILE_BYTES;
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
    }

    #[test]
    fn snapshot_identity_changes_even_when_replacement_has_same_epoch() {
        let mut engine = crate::Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let before = engine.scene_revision().unwrap();
        let epoch = engine.require_scenario().unwrap().epoch;
        engine.execute("scenario.sample", &Value::Null).unwrap();
        assert_eq!(engine.require_scenario().unwrap().epoch, epoch);
        assert_ne!(engine.scene_revision().unwrap(), before);
    }

    #[test]
    fn scene_revision_is_recorded_once_per_revision_without_paths_or_eop_text() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open_with_debug(&dir, true).unwrap());
        assert!(engine.scene_revision().is_none());
        assert!(engine.scene_revision().is_none());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine.kernels.push(
            crate::LoadedKernel {
                origin: crate::KernelLoadOrigin::Manual,
                path: dir.join("sentinel-kernel-path.tls"),
                bytes: 1,
                text_sha256: None,
                content_sha256: "00".repeat(32),
                data: crate::KernelData::Lsk(stkcraft_ephem::spice::Lsk::default()),
            }
            .into(),
        );
        engine.require_scenario_mut().unwrap().eop = Some(crate::Eop {
            ut1_minus_utc_s: 0.1,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            source: "sentinel-eop-source".to_string(),
            version: "1".to_string(),
        });
        let first = engine.scene_revision().unwrap();
        engine.scene_revision().unwrap();
        engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.3})).unwrap();
        engine.scene_revision().unwrap();
        let records: Vec<_> = read_records(&dir).into_iter().filter(|record| record["event"] == "scene.revision").collect();
        assert_eq!(records.len(), 3, "no scenario, first revision, EOP change; repeats are deduplicated");
        assert_eq!(records[0]["level"], "DEBUG");
        assert_eq!(records[0]["fields"]["outcome"], "no_scenario");
        assert_eq!(records[1]["fields"]["function"], "Engine::scene_revision");
        assert_eq!(records[1]["fields"]["outcome"], "revision");
        assert_eq!(records[1]["fields"]["kernel_count"], 1);
        assert_eq!(records[1]["fields"]["kernel_set_sha256"], first.kernel_set_sha256());
        assert_eq!(records[1]["fields"]["eop_present"], true);
        assert_eq!(records[1]["fields"]["eop_sha256"], first.eop_sha256().unwrap());
        assert_ne!(records[2]["fields"]["eop_sha256"], records[1]["fields"]["eop_sha256"]);
        let text = serde_json::to_string(&records).unwrap();
        assert!(!text.contains("sentinel"), "no kernel path or EOP source text is recorded");
    }

    #[test]
    fn scene_revision_is_not_recorded_without_debug() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open(&dir).unwrap());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine.scene_revision().unwrap();
        assert!(read_records(&dir).iter().all(|record| record["event"] != "scene.revision"));
    }

    #[test]
    fn missing_kernel_trajectory_is_recorded_with_epoch_and_reason() {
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
    }
}
