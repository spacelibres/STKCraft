//! Local, bounded diagnostic records. Parameters, paths and object names are never recorded.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use serde_json::{Value, json};

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const FILE_COUNT: u64 = 3;
const MAX_RECORD_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug)]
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
    file: File,
    slot: u64,
    bytes: u64,
    sequence: u64,
    last_scene: Option<String>,
    last_visualization: Option<String>,
}

impl Diagnostics {
    /// Create a separate session log to avoid concurrent processes overwriting each other.
    pub fn open(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let session = format!("{}-{}", Utc::now().format("%Y%m%dT%H%M%S%.9fZ"), std::process::id());
        let path = directory.join(format!("{session}-0.jsonl"));
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        let mut writer =
            Writer { directory: directory.to_path_buf(), session, file, slot: 0, bytes: 0, sequence: 0, last_scene: None, last_visualization: None };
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
            if let Err(error) = writer.write(
                if fields["notices"].as_array().is_some_and(|items| !items.is_empty()) { Level::Warn } else { Level::Debug },
                "visualization.snapshot",
                fields,
            ) {
                eprintln!("STKCraft diagnostic log write failed: {error}");
            } else {
                writer.last_visualization = Some(signature);
            }
        }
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
        if self.bytes.saturating_add(line.len() as u64) > MAX_FILE_BYTES {
            let slot = (self.slot + 1) % FILE_COUNT;
            let path = self.directory.join(format!("{}-{slot}.jsonl", self.session));
            self.file = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
            self.slot = slot;
            self.bytes = 0;
        }
        self.file.write_all(&line)?;
        self.file.flush()?;
        self.sequence = next;
        self.bytes += line.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn directory() -> PathBuf {
        std::env::temp_dir().join(format!("stkcraft-diagnostics-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
    }

    #[test]
    fn default_log_directory_is_next_to_executable() {
        let executable = std::env::current_exe().unwrap();
        assert_eq!(Diagnostics::default_directory().unwrap(), executable.parent().unwrap().join("logs"));
    }

    #[test]
    fn records_explicit_severity_levels() {
        let dir = directory();
        let log = Diagnostics::open(&dir).unwrap();
        for level in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
            log.record(level, "test.severity", json!({}));
        }
        let path = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let records: Vec<Value> = fs::read_to_string(path).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(records.iter().map(|item| item["level"].as_str().unwrap()).collect::<Vec<_>>(), ["INFO", "DEBUG", "INFO", "WARN", "ERROR"]);
    }

    #[test]
    fn command_records_do_not_include_parameters_or_unknown_command_text() {
        let dir = directory();
        let log = Diagnostics::open(&dir).unwrap();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(log);
        engine.execute("scenario.sample", &Value::Null).unwrap();
        assert!(engine.execute("secret-command-text", &json!({"token":"private-token"})).is_err());
        assert!(engine.execute("kernel.load", &json!({"path":"private-token"})).is_err());
        let path = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let content = fs::read_to_string(path).unwrap();
        assert!(!content.contains("private-token"));
        assert!(!content.contains("secret-command-text"));
        let records: Vec<Value> = content.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(records.len(), 4);
        assert_eq!(records[1]["fields"]["command"], "scenario.sample");
        assert_eq!(records[2]["fields"]["error_class"], "unknown_command");
        assert_eq!(records[3]["fields"]["command"], "kernel.load");
        for (index, record) in records.iter().enumerate() {
            assert_eq!(record["sequence"], index + 1);
        }
    }

    #[test]
    fn screenshot_refusal_records_structured_catalog_reason_without_paths() {
        let dir = directory();
        let log = Diagnostics::open(&dir).unwrap();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(log);
        engine.record_screenshot_refusal("mars", "sun");
        let path = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let content = fs::read_to_string(path).unwrap();
        let records: Vec<Value> = content.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(records[1]["event"], "screenshot.refused");
        assert_eq!(records[1]["fields"]["reason"], "incompatible_analytic_body");
        assert_eq!(records[1]["fields"]["body"], "mars");
        assert_eq!(records[1]["fields"]["kernel_parent"], "sun");
        assert!(records[1]["fields"].get("path").is_none());
    }

    #[test]
    fn rotation_is_bounded_and_records_remain_valid_json() {
        let dir = directory();
        let log = Diagnostics::open(&dir).unwrap();
        for index in 0..5 {
            log.0.lock().unwrap().bytes = MAX_FILE_BYTES;
            log.record(Level::Debug, "test", json!({"index":index}));
        }
        let files: Vec<_> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path()).collect();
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
        let epoch = crate::engine_tai(&engine).0;
        engine.execute("scenario.sample", &Value::Null).unwrap();
        assert_eq!(crate::engine_tai(&engine).0, epoch);
        assert_ne!(engine.scene_revision().unwrap(), before);
    }

    #[test]
    fn missing_kernel_trajectory_is_recorded_with_epoch_and_reason() {
        let dir = directory();
        let mut engine = crate::Engine::new();
        engine.set_diagnostics(Diagnostics::open(&dir).unwrap());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        crate::time_fixture::load(&mut engine);
        engine.scene_states().unwrap();
        engine.scene_body_trajectories("earth").unwrap();
        let path = fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
        let records: Vec<Value> = fs::read_to_string(path).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let scene = records.iter().find(|record| record["event"] == "scene.snapshot").unwrap();
        assert_eq!(scene["fields"]["origin"], "earth");
        assert!(scene["fields"]["no_kernel_state"].as_array().unwrap().iter().any(|value| value == "moon"));
        let track = records.iter().find(|record| record["event"] == "trajectory.sample").unwrap();
        assert_eq!(track["fields"]["host"], "earth");
        assert!(track["fields"]["epoch_et_tdb"].is_number());
        assert!(track["fields"]["unavailable"].as_array().unwrap().iter().any(|value| value["body"] == "moon" && value["reason"].is_string()));
    }
}
