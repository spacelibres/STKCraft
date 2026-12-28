//! Common response checks for the blocking and browser transports.
use super::*;
use serde_json::json;
use stkcraft_trace::function_result;

mod recovery;
pub use recovery::Recovery;

#[derive(Debug, PartialEq, Eq)]
pub enum EncodeError {
    Protocol,
    Limit,
}

/// Bounded even when strings expand during escaping.
pub fn encode(value: &impl serde::Serialize, limit: usize) -> Result<Vec<u8>, EncodeError> {
    let limit = limit.min(MAX_RESPONSE_BYTES);
    let mut buf = Vec::new();
    let mut size = limit.min(4096);
    let result = loop {
        if buf.try_reserve_exact(size.saturating_sub(buf.len())).is_err() {
            break Err(EncodeError::Limit);
        }
        buf.resize(size, 0);
        let mut w = buf.as_mut_slice();
        match serde_json::to_writer(&mut w, value) {
            Ok(()) => {
                let n = size.saturating_sub(w.len());
                buf.truncate(n);
                break Ok(buf);
            }
            Err(e) if e.is_io() && size < limit => size = size.saturating_mul(2).min(limit),
            Err(_) => break Err(EncodeError::Limit),
        }
    };
    function_result(
        "compute_api::remote::encode",
        || json!({"input":{"limit":limit},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

impl Handshake {
    pub fn compatible(&self) -> bool {
        let c = &self.capabilities;
        let ok = c.protocol_version == PROTOCOL_VERSION
            && c.read_only
            && !c.persistent_tasks
            && c.max_in_flight == 1
            && c.max_request_bytes == MAX_REQUEST_BYTES
            && c.max_depth == MAX_DEPTH
            && c.max_nodes == MAX_NODES
            && self.max_response_bytes == MAX_RESPONSE_BYTES
            && self.max_request_id == MAX_REMOTE_ID
            && (1..=MAX_REMOTE_ID).contains(&self.snapshot.session_id)
            && self.last_request_id <= MAX_REMOTE_ID
            && self.retained_task.is_none_or(|t| t.session_id == self.snapshot.session_id && (1..=self.last_request_id).contains(&t.request_id));
        function_result(
            "compute_api::Handshake::compatible",
            || json!({"input":{"protocol":c.protocol_version,"read_only":c.read_only,"commands":c.commands.len()},"output":{"accepted":ok},"error":!ok}),
        );
        ok
    }

    /// A failed exchange may have reserved an ID. Replaying the exact body
    /// is still allowed. Never automatically resubmit with a new ID.
    pub fn reserve(&mut self, request: &Request) -> Result<Vec<u8>, EncodeError> {
        let id = request.request_id;
        let result = (|| {
            if request.expected != self.snapshot
                || request.protocol_version != PROTOCOL_VERSION
                || !(1..=MAX_REMOTE_ID).contains(&id)
                || request.method.len() > 128
                || !request.params.is_object()
            {
                return Err(EncodeError::Protocol);
            }
            validate_params(&request.params).map_err(|_| EncodeError::Limit)?;
            // Keep the local sequence usable if escaping exceeds the wire budget.
            let bytes = encode(request, MAX_REQUEST_BYTES)?;
            self.last_request_id = self.last_request_id.max(id);
            Ok(bytes)
        })();
        function_result(
            "compute_api::Handshake::reserve",
            || json!({"input":{"id":id,"protocol":request.protocol_version,"revision":request.expected.revision},"output":{"reserved":result.is_ok(),"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
        );
        result
    }

    pub fn submission(&mut self, request: &Request, reply: Response) -> Option<Submission<Ticket>> {
        let id = request.request_id;
        let method = self.capabilities.commands.iter().find(|c| c.id == request.method);
        let task = method.map(|v| v.task);
        // An older ticket can be replayed while lightweight commands advance
        // the request counter. Never roll back a newly retained task on a late ACK.
        let current = id == self.last_request_id || self.retained_task.is_some_and(|t| t.request_id == id);
        let result = match reply {
            Response::Accepted(t)
                if current
                    && (1..=MAX_REMOTE_ID).contains(&id)
                    && task == Some(true)
                    && request.expected == self.snapshot
                    && t.request_id == id
                    && t.session_id == self.snapshot.session_id =>
            {
                self.retained_task = Some(t);
                Some(Submission::Accepted(t))
            }
            Response::Complete(r)
                if task == Some(false) && r.request_id == id && r.snapshot == self.snapshot && request.expected == self.snapshot =>
            {
                Some(Submission::Complete(r))
            }
            _ => None,
        };
        function_result(
            "compute_api::Handshake::submission",
            || json!({"input":{"id":id,"task":task,"current":current},"output":{"received":result.is_some()},"error":result.is_none()}),
        );
        result
    }

    pub fn update(&self, ticket: Ticket, cancel: bool, reply: Response) -> Option<Update> {
        let retained = self.retained_task == Some(ticket);
        let result = match reply {
            Response::Task(u)
                if retained
                    && ticket.session_id == self.snapshot.session_id
                    && (1..=self.last_request_id).contains(&ticket.request_id)
                    && ticket.request_id == u.progress.request_id
                    && u.progress.snapshot == self.snapshot
                    && u.progress.valid_phase()
                    && (u.progress.phase == Phase::Completed) == u.result.is_some()
                    && (!cancel || u.progress.phase == Phase::CancelRequested) =>
            {
                Some(u)
            }
            _ => None,
        };
        function_result(
            "compute_api::Handshake::update",
            || json!({"input":{"id":ticket.request_id,"cancel":cancel,"retained":retained},"output":{"phase":result.as_ref().map(|v|v.progress.phase)},"error":result.is_none()}),
        );
        result
    }
}

#[derive(Debug, PartialEq)]
pub enum Fault {
    Protocol,
    Rejected(String),
}

/// Never return untrusted messages, paths or malformed classes as error text.
pub fn decode(status: u16, data: &[u8]) -> Result<Response, Fault> {
    let result = if data.len() > MAX_RESPONSE_BYTES {
        Err(Fault::Protocol)
    } else {
        match (status, serde_json::from_slice(data)) {
            (400..=599, Ok(Response::Error { class }))
                if !class.is_empty() && class.len() <= 64 && class.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') =>
            {
                Err(Fault::Rejected(class))
            }
            (200, Ok(r @ (Response::Session(_) | Response::Complete(_) | Response::Task(_)))) | (202, Ok(r @ Response::Accepted(_))) => Ok(r),
            _ => Err(Fault::Protocol),
        }
    };
    function_result(
        "compute_api::remote::decode",
        || json!({"input":{"status":status,"bytes":data.len()},"output":{"accepted":result.is_ok()},"error":result.is_err()}),
    );
    result
}
