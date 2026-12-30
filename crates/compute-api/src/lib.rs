//! In-process and transport-neutral compute values. Scientific payloads retain
//! the registered command's schema, time scales, units and source metadata.
//! A request is scoped to one open connection, never a persistent credential.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod events;
pub mod remote;
pub mod timeline;

/// Upper bound for queries on one authorized project revision. Hosts still
/// intersect this list with read-only engine capabilities and enforce grants.
/// Adding a command changes the contract for every host and requires review.
pub const PROJECT_QUERIES: [&str; 13] = [
    "scenario.info",
    "object.list",
    "object.state",
    "eop.at",
    "sensor.pointing",
    "kernel.list",
    "kernel.state",
    "timeline.list",
    "timeline.compute",
    "chain.access",
    "propagate.track",
    "access.compute",
    "report.preview",
];

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DEPTH: usize = 64;
pub const MAX_NODES: usize = 262_144;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub session_id: u64,
    /// Successful non-read-only client commands, including timeline edits.
    pub revision: u64,
    /// Engine analysis revision. Changes to playback alone do not advance it.
    pub scenario_revision: u64,
    pub has_scenario: bool,
    pub kernel_set_sha256: String,
    /// Model and policy digest. The original daily file hash lives in dailyEop.sha256.
    pub eop_sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub protocol_version: u16,
    /// Strictly increasing within the connection. Zero is reserved.
    pub request_id: u64,
    pub expected: Snapshot,
    pub method: String,
    pub params: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Command {
    pub id: String,
    pub effect: String,
    pub task: bool,
    pub input_schema: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Capabilities {
    pub protocol_version: u16,
    pub backend_id: String,
    pub software_version: String,
    pub read_only: bool,
    pub max_in_flight: u32,
    pub max_request_bytes: usize,
    pub max_depth: usize,
    pub max_nodes: usize,
    pub persistent_tasks: bool,
    pub commands: Vec<Command>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reply {
    pub request_id: u64,
    /// Post-command revision for immediate commands, input revision for tasks.
    pub snapshot: Snapshot,
    pub result: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Running,
    CancelRequested,
    Completed,
    Cancelled,
    Stale,
    Failed,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Progress {
    pub request_id: u64,
    pub snapshot: Snapshot,
    pub phase: Phase,
    pub state_calls: u64,
    pub error_class: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Update {
    pub progress: Progress,
    /// Only present on completion. A terminal result is consumed once.
    pub result: Option<Value>,
}

pub enum Submission<T> {
    Complete(Reply),
    Accepted(T),
}

/// Capabilities come from the backend's own command table. The associated
/// handle stays opaque so transports can manage lifetime and ownership.
pub trait ComputeClient {
    type Task;
    type Error;
    fn capabilities(&self) -> Capabilities;
    fn snapshot(&self) -> Snapshot;
    fn submit(&mut self, request: Request) -> Result<Submission<Self::Task>, Self::Error>;
    fn poll(&mut self, task: &mut Self::Task) -> Result<Update, Self::Error>;
    fn cancel(&mut self, task: &mut Self::Task) -> Result<Progress, Self::Error>;
}

/// Bound JSON tree traversal before encoding, cloning or snapshotting it.
/// The byte limit here is the sum of decoded UTF-8 strings (including keys)
/// and a conservative fixed charge for each scalar and container.
pub fn validate_params(params: &Value) -> Result<(), &'static str> {
    let mut seen = 0usize;
    let mut bytes = 0usize;
    let result = (|| {
        let mut todo = vec![(params, 1usize)];
        while let Some((node, depth)) = todo.pop() {
            seen += 1;
            if depth > MAX_DEPTH || seen > MAX_NODES {
                return Err("compute parameter tree exceeds limit");
            }
            let room = MAX_NODES.saturating_sub(seen).saturating_sub(todo.len());
            bytes = bytes.saturating_add(16);
            match node {
                Value::Array(items) => {
                    if items.len() > room {
                        return Err("too many parameter values");
                    }
                    todo.extend(items.iter().map(|v| (v, depth + 1)));
                }
                Value::Object(items) => {
                    if items.len() > room {
                        return Err("too many parameter values");
                    }
                    for (k, v) in items {
                        bytes = bytes.saturating_add(k.len());
                        todo.push((v, depth + 1));
                    }
                }
                Value::String(s) => bytes = bytes.saturating_add(s.len()),
                _ => {}
            }
            if bytes > MAX_REQUEST_BYTES {
                return Err("compute parameter budget exceeded");
            }
        }
        Ok(())
    })();
    stkcraft_trace::function_result(
        "compute_api::validate_params",
        || serde_json::json!({"input":{"visited":seen,"charged_bytes":bytes},"output":{"accepted":result.is_ok()},"error":result.as_ref().err()}),
    );
    result
}

/// Remote request identifiers must round-trip through browser JSON numbers.
pub const MAX_REMOTE_ID: u64 = (1 << 53) - 1;
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum TaskRetention {
    UntilNextAcceptedTaskOrExit,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Handshake {
    pub capabilities: Capabilities,
    pub snapshot: Snapshot,
    pub last_request_id: u64,
    pub retained_task: Option<Ticket>,
    pub task_retention: TaskRetention,
    pub max_response_bytes: usize,
    pub max_request_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ticket {
    pub session_id: u64,
    pub request_id: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Session(Handshake),
    Complete(Reply),
    Accepted(Ticket),
    Task(Update),
    Error { class: String },
}
