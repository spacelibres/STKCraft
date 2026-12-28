//! One authenticated principal, one immutable scenario, one analysis slot.
use crate::*;
use sha2::{Digest, Sha256};
type Output = (u16, Arc<[u8]>);

/// Never expose an engine message, a host path or an unbounded result.
pub(super) fn reply(status: u16, value: Response) -> Output {
    let output = bounded_reply(status, &value, MAX_RESPONSE_BYTES);
    function_result("server::reply", || json!({"input":{"status":status},"output":{"status":output.0,"bytes":output.1.len()},"error":output.0>=400}));
    output
}

fn bounded_reply(status: u16, value: &Response, limit: usize) -> Output {
    let output: Output = match transport::encode(value, limit) {
        Ok(body) => (status, Arc::from(body)),
        Err(_) => (413, Arc::from(br#"{"kind":"error","data":{"class":"response_limit"}}"#.as_slice())),
    };
    function_result(
        "server::bounded_reply",
        || json!({"input":{"status":status,"limit_bytes":limit},"output":{"status":output.0,"bytes":output.1.len()},"error":output.0>=400}),
    );
    output
}
pub fn error(code: u16, class: &'static str) -> Output {
    let out = reply(code, Response::Error { class: class.into() });
    function_result("server::error", || json!({"input":{"code":code},"output":{"status":out.0},"error":class}));
    out
}

struct Retained {
    ticket: Ticket,
    digest: [u8; 32],
    key: TaskKey,
    terminal: Option<Output>,
    feed: feed::Feed,
}

pub struct Service<'a> {
    local: LocalClient<'a>,
    remote: Snapshot,
    capabilities: Capabilities,
    pub(super) last: u64,
    previous: Option<([u8; 32], Output)>,
    task: Option<Retained>,
    // Exercise the wire boundary with unmodified real results. No runtime override.
    #[cfg(test)]
    pub(super) task_response_limit: usize,
}

impl<'a> Service<'a> {
    pub fn new(engine: &'a mut Engine) -> anyhow::Result<Self> {
        let result = (|engine: &'a mut Engine| {
            let local = LocalClient::new(engine, Access::ReadOnly)?;
            let mut capabilities = local.capabilities();
            capabilities.commands.retain(|c| {
                matches!(
                    c.id.as_str(),
                    "scenario.info"
                        | "object.list"
                        | "object.state"
                        | "eop.at"
                        | "sensor.pointing"
                        | "kernel.list"
                        | "kernel.state"
                        | "timeline.list"
                        | "timeline.compute"
                        | "propagate.track"
                        | "access.compute"
                        | "report.preview"
                )
            });
            capabilities.backend_id = "stkcraft-server".into();
            let mut remote = local.snapshot();
            // The native counter restarts at one on process restart. Never
            // accept a stale ticket just because a new process used that ID.
            let mut bytes = [0u8; 8];
            rustls::crypto::ring::default_provider().secure_random.fill(&mut bytes).map_err(|_| anyhow::anyhow!("session creation failed"))?;
            remote.session_id = u64::from_be_bytes(bytes) & MAX_REMOTE_ID;
            anyhow::ensure!(remote.session_id != 0, "session creation failed");
            Ok(Self {
                local,
                remote,
                capabilities,
                last: 0,
                previous: None,
                task: None,
                #[cfg(test)]
                task_response_limit: MAX_RESPONSE_BYTES,
            })
        })(engine);
        function_result(
            "server::Service::new",
            || json!({"input":{"access":"read_only"},"output":{"commands":result.as_ref().ok().map(|s|s.capabilities.commands.len())},"error":result.is_err()}),
        );
        result
    }
    pub fn snapshot(&self) -> Snapshot {
        function_result(
            "server::Service::snapshot",
            || json!({"input":{},"output":{"revision":self.remote.scenario_revision,"kernel_sha256":self.remote.kernel_set_sha256,"eop_sha256":self.remote.eop_sha256}}),
        );
        self.remote.clone()
    }

    fn submit(&mut self, bytes: &[u8]) -> Output {
        let out = (|| {
            if bytes.len() > MAX_REQUEST_BYTES {
                return error(413, "request_limit");
            }
            let Ok(mut req) = serde_json::from_slice::<Request>(bytes) else { return error(400, "invalid_request") };
            let id = req.request_id;
            if req.protocol_version != PROTOCOL_VERSION || !(1..=MAX_REMOTE_ID).contains(&id) || !req.params.is_object() {
                return error(400, "invalid_request");
            }
            if req.expected != self.remote {
                return error(409, "stale_analysis");
            }
            let digest: [u8; 32] = Sha256::digest(bytes).into();
            if let Some(active) = &self.task
                && id == active.ticket.request_id
            {
                return if digest == active.digest { reply(202, Response::Accepted(active.ticket)) } else { error(409, "request_conflict") };
            }
            if id <= self.last {
                if let Some((prev, answer)) = &self.previous
                    && id == self.last
                    && *prev == digest
                {
                    return answer.clone();
                }
                return error(409, "request_conflict");
            }
            if req.params.get("path").is_some() || !self.capabilities.commands.iter().any(|c| c.id == req.method) {
                return error(403, "command_forbidden");
            }
            // Reserve the ID before invoking the engine. A lost response can
            // be retrieved without repeating work, including on rejection.
            self.last = id;
            self.previous = None;
            req.expected = self.local.snapshot();
            let response = match self.local.submit(req) {
                Ok(Submission::Complete(mut result)) => {
                    result.snapshot = self.snapshot();
                    stkcraft_engine::compute::project_sources(&mut result.result);
                    reply(200, Response::Complete(result))
                }
                Ok(Submission::Accepted(key)) => {
                    let ticket = Ticket { session_id: self.remote.session_id, request_id: id };
                    self.task = Some(Retained { ticket, digest, key, terminal: None, feed: feed::Feed::default() });
                    reply(202, Response::Accepted(ticket))
                }
                Err(e) => error(
                    if matches!(e, stkcraft_engine::EngineError::AnalysisBusy | stkcraft_engine::EngineError::StaleAnalysis) { 409 } else { 422 },
                    stkcraft_engine::error_class(&e),
                ),
            };
            self.previous = Some((digest, response.clone()));
            response
        })();
        function_result(
            "server::Service::submit",
            || json!({"input":{"bytes":bytes.len()},"output":{"last_request":self.last,"status":out.0},"error":out.0>=400}),
        );
        out
    }

    fn task(&mut self, cancel: bool) -> Output {
        let out = (|| {
            let Some(active) = self.task.as_mut() else { return error(404, "task_unknown") };
            if let Some(terminal) = &active.terminal {
                return if cancel { error(409, "task_terminal") } else { terminal.clone() };
            }
            let result = if cancel {
                self.local.cancel(&mut active.key).map(|progress| Update { progress, result: None })
            } else {
                self.local.poll(&mut active.key)
            };
            let mut update = match result {
                Ok(u) => u,
                Err(e) => return error(409, stkcraft_engine::error_class(&e)),
            };
            update.progress.snapshot = self.remote.clone();
            let terminal = !matches!(update.progress.phase, Phase::Running | Phase::CancelRequested);

            let limit = MAX_RESPONSE_BYTES;
            #[cfg(test)]
            let limit = self.task_response_limit.min(limit);
            // A worker can finish even when its response cannot be delivered.
            // Publish progress only after the corresponding GET body fits.
            let response = Response::Task(update);
            let answer = bounded_reply(200, &response, limit);
            if answer.0 == 200
                && let Response::Task(deliverable) = &response
            {
                active.feed.observe(&self.capabilities.backend_id, &deliverable.progress);
            }
            if terminal {
                active.terminal = Some(answer.clone());
            }
            answer
        })();
        function_result(
            "server::Service::task",
            || json!({"input":{"cancel":cancel},"output":{"status":out.0,"terminal":self.task.as_ref().is_some_and(|a|a.terminal.is_some())},"error":out.0>=400}),
        );
        out
    }

    /// Capture state under the same lock as HTTP poll and cancel. A completed
    /// output remains available by GET, even if the subscriber disconnects.
    pub fn event(&mut self, sub: events::Subscription, sample: bool) -> Option<events::Event> {
        let reset = || Some(events::Event::ResyncRequired(sub.ticket));
        let result = (|| {
            let Some(active) = self.task.as_ref().filter(|a| a.ticket == sub.ticket) else { return reset() };
            // A retained HTTP failure supersedes all earlier running notices.
            // Reconnecting subscribers must fetch the same error immediately.
            if active.terminal.as_ref().is_some_and(|(status, _)| *status != 200) {
                return reset();
            }
            let event = active.feed.next(sub, active.terminal.is_some());
            if event.is_some() || !sample {
                return event;
            }
            if self.task(false).0 != 200 {
                return reset();
            }
            let Some(active) = &self.task else { return reset() };
            active.feed.next(sub, active.terminal.is_some())
        })();
        function_result("server::Service::event", || {
            let status = self.task.as_ref().filter(|a| a.ticket == sub.ticket).and_then(|a| a.terminal.as_ref()).map(|r| r.0);
            json!({
                "input":{"id":sub.ticket.request_id,"after":sub.after,"sample":sample},
                "output":{"ready":result.is_some(),"resync":matches!(result,Some(events::Event::ResyncRequired(_))),"terminal_http_status":status},
                "error":status.is_some_and(|code|code>=400)
            })
        });
        result
    }

    pub fn route(&mut self, method: &str, path: &str, body: &[u8]) -> Output {
        let session = self.remote.session_id;
        let mut verifying = false;
        let output = match (method, path) {
            ("GET", _) if path == "/api/v1/session" || path == format!("/api/v1/sessions/{session}/snapshot") => reply(
                200,
                Response::Session(Handshake {
                    capabilities: self.capabilities.clone(),
                    snapshot: self.snapshot(),
                    last_request_id: self.last,
                    retained_task: self.task.as_ref().map(|a| a.ticket),
                    task_retention: TaskRetention::UntilNextAcceptedTaskOrExit,
                    max_response_bytes: MAX_RESPONSE_BYTES,
                    max_request_id: MAX_REMOTE_ID,
                }),
            ),
            ("POST", "/api/v1/commands") => self.submit(body),
            _ => {
                if let Some(task) = &self.task {
                    let route = format!("/api/v1/tasks/{session}/{}", task.ticket.request_id);
                    if method == "GET" && path == route {
                        self.task(false)
                    } else if method == "POST" && path == format!("{route}/verify") {
                        // A lost acceptance and a different client's job can share a
                        // request number. Compare bytes without polling or submitting.
                        verifying = true;
                        if body.len() > MAX_REQUEST_BYTES {
                            error(413, "request_limit")
                        } else if task.digest == <[u8; 32]>::from(Sha256::digest(body)) {
                            reply(202, Response::Accepted(task.ticket))
                        } else {
                            error(409, "request_conflict")
                        }
                    } else if method == "POST" && path == format!("{route}/cancel") && body == b"{}" {
                        self.task(true)
                    } else {
                        error(404, "task_unknown")
                    }
                } else {
                    error(404, "task_unknown")
                }
            }
        };
        function_result(
            "server::Service::route",
            || json!({"input":{"post":method=="POST","verify":verifying,"body_bytes":body.len()},"output":{"status":output.0,"response_bytes":output.1.len()},"error":output.0>=400}),
        );
        output
    }
}
