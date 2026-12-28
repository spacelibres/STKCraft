//! Progress notifications never contain scientific output.
pub const SUBPROTOCOL: &str = "stkcraft.events.v1";
pub const PATH: &str = "/api/v1/events";
pub const MAX_EVENT_BYTES: usize = 4096;

use super::{Handshake, MAX_REMOTE_ID, Phase, Progress, Snapshot, Ticket};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use stkcraft_trace::function_result;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subscription {
    pub ticket: Ticket,
    pub after: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Notice {
    pub backend_id: String,
    pub session_id: u64,
    pub task_id: u64,
    pub request_id: u64,
    pub scenario_revision: u64,
    pub data_snapshot_id: String,
    pub sequence: u64,
    pub progress: Progress,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "camelCase", deny_unknown_fields)]
pub enum Event {
    Progress(Box<Notice>),
    ResyncRequired(Ticket),
}

impl Event {
    /// When this returns true, retrieve the exact task by HTTPS or resynchronize.
    pub fn ends_stream(&self) -> bool {
        let done = !matches!(self,Self::Progress(n) if matches!(n.progress.phase,Phase::Running|Phase::CancelRequested));
        function_result(
            "compute_api::Event::ends_stream",
            || json!({"input":{"resync":matches!(self,Self::ResyncRequired(_))},"output":{"done":done}}),
        );
        done
    }
}

/// Session-scoped identity of the pinned compute snapshot. This cannot
/// replace the file, endpoint or access-context digests of a result.
pub fn snapshot_id(backend: &str, snapshot: &Snapshot) -> Option<String> {
    let id = if backend.is_empty()
        || backend.len() > 128
        || snapshot.kernel_set_sha256.len() > 64
        || snapshot.eop_sha256.as_ref().is_some_and(|s| s.len() > 64)
    {
        None
    } else {
        crate::remote::encode(&("stkcraft.events.snapshot.v1", backend, snapshot), MAX_EVENT_BYTES)
            .ok()
            .map(|bytes| format!("{:x}", Sha256::digest(bytes)))
    };
    function_result(
        "compute_api::events::snapshot_id",
        || json!({"input":{"revision":snapshot.scenario_revision,"kernel_sha256":snapshot.kernel_set_sha256.get(..64),"eop_sha256":snapshot.eop_sha256.as_deref().and_then(|s|s.get(..64))},"output":{"identified":id.is_some()},"error":id.is_none()}),
    );
    id
}

pub struct Cursor {
    backend: String,
    ticket: Ticket,
    snapshot: Snapshot,
    identity: String,
    sequence: u64,
    calls: u64,
    stopping: bool,
    closed: bool,
}

impl Cursor {
    pub fn new(hello: &Handshake, subscription: Subscription) -> Option<Self> {
        let Subscription { ticket, after } = subscription;
        let result = (|| {
            if !hello.compatible() || hello.retained_task != Some(ticket) || after > MAX_REMOTE_ID {
                return None;
            }
            let backend = &hello.capabilities.backend_id;
            let identity = snapshot_id(backend, &hello.snapshot)?;
            Some(Self {
                backend: backend.clone(),
                ticket,
                snapshot: hello.snapshot.clone(),
                identity,
                sequence: after,
                calls: 0,
                stopping: false,
                closed: false,
            })
        })();
        function_result(
            "compute_api::Cursor::new",
            || json!({"input":{"id":ticket.request_id,"after":after,"revision":hello.snapshot.scenario_revision},"output":{"valid":result.is_some()},"error":result.is_none()}),
        );
        result
    }

    /// A gap or malformed data poisons this subscription. Never skip a bad
    /// message and continue using subsequent events as if they were complete.
    pub fn decode(&mut self, bytes: &[u8]) -> Option<Event> {
        let before = self.sequence;
        let result = (|| {
            if self.closed || bytes.len() > MAX_EVENT_BYTES {
                return None;
            }
            let event: Event = serde_json::from_slice(bytes).ok()?;
            match &event {
                Event::ResyncRequired(ticket) if *ticket == self.ticket => {}
                Event::Progress(n) => {
                    let p = &n.progress;
                    if n.backend_id != self.backend
                        || n.session_id != self.ticket.session_id
                        || n.request_id != self.ticket.request_id
                        || n.task_id != n.request_id
                        || p.request_id != n.request_id
                        || n.scenario_revision != self.snapshot.scenario_revision
                        || n.data_snapshot_id != self.identity
                        || p.snapshot != self.snapshot
                        || n.sequence != self.sequence.checked_add(1)?
                        || n.sequence > MAX_REMOTE_ID
                        || p.state_calls < self.calls
                        || self.stopping && p.phase == Phase::Running
                        || !p.valid_phase()
                    {
                        return None;
                    }
                    self.calls = p.state_calls;
                    self.stopping = p.phase == Phase::CancelRequested;
                    self.sequence = n.sequence;
                }
                _ => return None,
            }
            Some(event)
        })();
        self.closed = result.as_ref().is_none_or(Event::ends_stream);
        function_result(
            "compute_api::Cursor::decode",
            || json!({"input":{"id":self.ticket.request_id,"after":before,"bytes":bytes.len()},"output":{"sequence":self.sequence,"closed":self.closed},"error":result.is_none()}),
        );
        result
    }
}
