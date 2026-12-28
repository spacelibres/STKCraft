//! Per-request state kept by the caller across connection loss. It contains
//! no credentials. Never serialize it into a project or log its request.
use super::*;

impl Progress {
    pub(crate) fn valid_phase(&self) -> bool {
        let class = self.error_class.as_deref();
        let valid = match self.phase {
            Phase::Running | Phase::CancelRequested | Phase::Completed => class.is_none(),
            Phase::Cancelled => class == Some("analysis_cancelled"),
            Phase::Stale => class == Some("stale_analysis"),
            Phase::Interrupted => class == Some("analysis_worker"),
            Phase::Failed => class.is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 64
                    && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
                    && !matches!(s, "analysis_cancelled" | "stale_analysis" | "analysis_worker")
            }),
        };
        function_result("compute_api::Progress::valid_phase", || {
            json!({
                "input":{"phase":self.phase,"has_class":class.is_some()},"output":{"valid":valid},"error":!valid
            })
        });
        valid
    }
}

/// Create this before submission, even when the acceptance may be lost.
/// Keep it across reconnects. Only a verified retained ticket may be resumed.
#[derive(Clone)]
pub struct Recovery {
    request: Request,
    backend: String,
    sequence: u64,
    last: Option<Progress>,
    polling: bool,
}

impl Recovery {
    pub fn new(hello: &Handshake, request: Request) -> Option<Self> {
        let revision = request.expected.scenario_revision;
        let id = request.request_id;
        let backend = &hello.capabilities.backend_id;
        let result = (|| {
            if !hello.compatible()
                || backend.is_empty()
                || backend.len() > 128
                || request.expected != hello.snapshot
                || request.protocol_version != PROTOCOL_VERSION
                || !(1..=MAX_REMOTE_ID).contains(&id)
                || id <= hello.last_request_id
                || request.method.len() > 128
                || !request.params.is_object()
                || !hello.capabilities.commands.iter().any(|c| c.task && c.id == request.method)
            {
                return None;
            }
            validate_params(&request.params).ok()?;
            encode(&request, MAX_REQUEST_BYTES).ok()?;
            Some(Self { request, backend: backend.clone(), sequence: 0, last: None, polling: false })
        })();
        function_result("compute_api::Recovery::new", || {
            json!({
                "input":{"id":id,"revision":revision},"output":{"bound":result.is_some()},"error":result.is_none()
            })
        });
        result
    }

    pub fn request(&self) -> &Request {
        function_result("compute_api::Recovery::request", || {
            json!({
                "input":{"revision":self.request.expected.scenario_revision},"output":{"id":self.request.request_id}
            })
        });
        &self.request
    }

    fn retained(&self, hello: &Handshake) -> Option<Ticket> {
        let ticket = hello.retained_task.filter(|t| {
            t.request_id == self.request.request_id
                && self.request.expected == hello.snapshot
                && self.backend == hello.capabilities.backend_id
                && hello.compatible()
                && hello.capabilities.commands.iter().any(|c| c.task && c.id == self.request.method)
        });
        function_result("compute_api::Recovery::retained", || {
            json!({
                "input":{"id":self.request.request_id,"revision":hello.snapshot.scenario_revision},
                "output":{"retained":ticket.is_some()},"error":ticket.is_none()
            })
        });
        ticket
    }

    /// For a read-only POST to the retained ticket's /verify resource only.
    /// Require a 202 Accepted reply with this exact ticket before continuing.
    pub fn verification(&self, hello: &Handshake) -> Option<(Ticket, Vec<u8>)> {
        let result = self.retained(hello).and_then(|ticket| Some((ticket, encode(&self.request, MAX_REQUEST_BYTES).ok()?)));
        function_result("compute_api::Recovery::verification", || {
            json!({
                "input":{"id":self.request.request_id,"revision":hello.snapshot.scenario_revision},
                "output":{"bytes":result.as_ref().map(|(_,v)|v.len())},"error":result.is_none()
            })
        });
        result
    }

    /// Use the last checked WSS sequence for renewal. Once polling has
    /// advanced past the stream, never apply older buffered notifications.
    pub fn stream_after(&self) -> Option<u64> {
        let after =
            (!self.polling && self.last.as_ref().is_none_or(|p| matches!(p.phase, Phase::Running | Phase::CancelRequested))).then_some(self.sequence);
        function_result("compute_api::Recovery::stream_after", || {
            json!({
                "input":{"polling":self.polling,"sequence":self.sequence},"output":{"after":after}
            })
        });
        after
    }

    /// A terminal event may precede a failed HTTP result transfer.
    pub fn terminal_notice(&self) -> Option<u64> {
        let notice = (!self.polling && self.last.as_ref().is_some_and(|p| !matches!(p.phase, Phase::Running | Phase::CancelRequested)))
            .then_some(self.sequence);
        function_result("compute_api::Recovery::terminal_notice", || {
            json!({
                "input":{"polling":self.polling,"sequence":self.sequence},"output":{"terminal_sequence":notice}
            })
        });
        notice
    }

    /// Pass Cursor-validated WSS progress with its sequence, or HTTP progress
    /// with None. A terminal notice must survive even a failed result GET.
    /// Stop on false. Never use a notification as a scientific result.
    pub fn observe(&mut self, hello: &Handshake, p: &Progress, sequence: Option<u64>) -> bool {
        let accepted = self.retained(hello).is_some()
            && p.request_id == self.request.request_id
            && p.snapshot == self.request.expected
            && p.valid_phase()
            && sequence.is_none_or(|n| !self.polling && n <= MAX_REMOTE_ID && self.sequence.checked_add(1) == Some(n))
            && self.last.as_ref().is_none_or(|prev| {
                p.state_calls >= prev.state_calls
                    && match prev.phase {
                        Phase::Running => true,
                        Phase::CancelRequested => matches!(p.phase, Phase::CancelRequested | Phase::Cancelled | Phase::Interrupted),
                        _ => sequence.is_none() && prev == p,
                    }
            });
        if accepted {
            if let Some(n) = sequence {
                self.sequence = n;
            } else {
                self.polling = true;
            }
            self.last = Some(p.clone());
        }
        function_result("compute_api::Recovery::observe", || {
            json!({
                "input":{"id":p.request_id,"revision":p.snapshot.scenario_revision,"phase":p.phase,"sequence":sequence,"state_calls":p.state_calls},
                "output":{"accepted":accepted,"last_sequence":self.sequence},"error":!accepted
            })
        });
        accepted
    }
}
