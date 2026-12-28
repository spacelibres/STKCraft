//! Native, session-local tasks for MCP 2025-11-25. Only read-only analysis
//! tools may enter this registry. No global handles or task directory.
use super::*;
use chrono::{SecondsFormat, Utc};
use serde_json::json;
use std::time::{Duration, Instant};
use stkcraft_engine::{EngineError, PendingAnalysis};

const MAX_TASKS: usize = 32;
const MAX_TTL_MS: u64 = 300_000;
const DEFAULT_TTL_MS: u64 = 60_000;

#[derive(Default)]
pub(super) struct Registry(Vec<Task>);

struct Task {
    key: String,
    created: String,
    updated: String,
    start: Instant,
    ttl: Duration,
    state: State,
}

enum State {
    Working(Box<PendingAnalysis>),
    // Retain bounded encoded replies, not a potentially much larger JSON tree.
    Terminal { status: &'static str, reply: Box<[u8]> },
}

impl Registry {
    pub(super) fn expire(&mut self) {
        let before = self.0.len();
        // Dropping a pending handle signals cancellation and closes its mailbox.
        self.0.retain(|t| t.start.elapsed() < t.ttl);
        stkcraft_trace::function_result("mcp::tasks::Registry::expire", || {
            json!({
                "input":{"tasks":before},"output":{"retained":self.0.len()}
            })
        });
    }

    #[allow(clippy::disallowed_methods)] // This entire module is native-only.
    pub(super) fn submit(&mut self, engine: &Engine, id: Value, name: &str, arguments: &Value, options: &Value) -> Value {
        let mut ttl_ms = None;
        let mut bytes = 0_usize;
        let mut outstanding = false;
        let mut class = None;
        let response = (|| {
            if !options.is_object() {
                return mcp_error(id, -32602, "task must be an object".into());
            }
            let ms = match options.get("ttl") {
                None => DEFAULT_TTL_MS,
                Some(v) => match v.as_u64() {
                    Some(n) => n.clamp(1000, MAX_TTL_MS),
                    None => return mcp_error(id, -32602, "task ttl must be nonnegative integer milliseconds".into()),
                },
            };
            ttl_ms = Some(ms);
            let ttl = Duration::from_millis(ms);
            // Admission must not consume a queued result. Otherwise even a rejected
            // submission can publish another task before its owner cancels or edits.
            for item in &self.0 {
                match &item.state {
                    State::Working(_) => {
                        outstanding = true;
                        return mcp_error(id, -32001, "analysis outstanding, poll or cancel the original task".into());
                    }
                    State::Terminal { reply, .. } => bytes = bytes.saturating_add(reply.len()),
                }
            }
            // Reserve one full reply for the only possible in-flight job.
            // Never evict an unexpired result to admit the next one.
            if self.0.len() >= MAX_TASKS || bytes > MAX_MCP_RESPONSE_BYTES {
                return mcp_error(id, -32001, "task retention limit reached, retry after expiry".into());
            }
            let mut random = [0u8; 16];
            if getrandom::fill(&mut random).is_err() {
                return mcp_error(id, -32603, "cannot allocate task ID".into());
            }
            let key = format!("{:032x}", u128::from_le_bytes(random));
            if self.0.iter().any(|task| task.key == key) {
                return mcp_error(id, -32603, "cannot allocate unique task ID".into());
            }
            let start = Instant::now();
            let created = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
            let job = engine.prepare_analysis(name, arguments.clone()).and_then(|mut job| {
                // Also bound a detached solver while the stdio reader is idle.
                job.set_cancel_probe(move |_| start.elapsed() >= ttl);
                job.start()
            });
            let pending = match job {
                Ok(p) => p,
                Err(err) => {
                    class = Some(stkcraft_engine::error_class(&err));
                    let code = match err {
                        EngineError::AnalysisBusy => -32001,
                        EngineError::InvalidParams(_) => -32602,
                        _ => -32603,
                    };
                    let mut reply = mcp_error(id, code, err.to_string());
                    reply["error"]["data"] = json!({"class":class});
                    return reply;
                }
            };
            let task = Task { key, updated: created.clone(), created, start, ttl, state: State::Working(Box::new(pending)) };
            let result = task.describe();
            let related = json!({"io.modelcontextprotocol/related-task":{"taskId":task.key}});
            self.0.push(task);
            mcp_success(id, json!({"task":result,"_meta":related}))
        })();
        stkcraft_trace::function_result("mcp::tasks::Registry::submit", || {
            json!({
                "input":{"ttl_ms":ttl_ms,"retained_bytes":bytes,"outstanding":outstanding,"track":name=="propagate.track","timeline":name=="timeline.compute",
                    "access":name=="access.compute","preview":name=="report.preview"},
                "output":{"retained":self.0.len(),"accepted":response.get("result").is_some()},
                "error":response.pointer("/error/code"),"error_class":class
            })
        });
        response
    }

    pub(super) fn request(&mut self, engine: &Engine, id: Value, method: &str, params: Option<&Value>) -> Value {
        // A related-task hint never overrides the explicit taskId.
        let key = params.and_then(|v| v.get("taskId")).and_then(Value::as_str);
        let cancel = method == "tasks/cancel";
        let wait = method == "tasks/result";
        let response = (|| {
            let Some(task) = self.0.iter_mut().find(|t| Some(t.key.as_str()) == key) else {
                return mcp_error(id, -32602, "unknown or expired task".into());
            };
            if cancel && matches!(task.state, State::Terminal { .. }) {
                return mcp_error(id, -32602, "cannot cancel a terminal task".into());
            }
            task.advance(engine, wait, cancel);
            if task.start.elapsed() >= task.ttl {
                self.expire();
                return mcp_error(id, -32602, "unknown or expired task".into());
            }
            if !wait {
                return mcp_success(id, task.describe());
            }
            if let State::Terminal { reply, .. } = &task.state
                && let Ok(mut value) = serde_json::from_slice::<Value>(reply)
                && value.is_object()
            {
                value["id"] = id;
                return value;
            }
            mcp_error(id, -32603, "task result unavailable".into())
        })();
        stkcraft_trace::function_result("mcp::tasks::Registry::request", || {
            json!({
                "input":{"has_key":key.is_some(),"wait":wait,"cancel":cancel},
                "output":{"retained":self.0.len(),"status":response.pointer("/result/status"),"tool_error":response.pointer("/result/isError")},
                "error":response.pointer("/error/code")
            })
        });
        response
    }
}

impl Task {
    fn describe(&self) -> Value {
        let status = match &self.state {
            State::Working(_) => "working",
            State::Terminal { status, .. } => *status,
        };
        let mut value = json!({"taskId":self.key,"status":status,"createdAt":self.created,
            "lastUpdatedAt":self.updated,"ttl":self.ttl.as_millis()});
        match &self.state {
            State::Working(pending) => {
                value["pollInterval"] = json!(250);
                value["statusMessage"] = json!(format!("State evaluations started: {}", pending.state_calls()));
            }
            State::Terminal { status: "failed", .. } => value["statusMessage"] = json!("Analysis failed. Retrieve tasks/result for the error."),
            _ => {}
        }
        stkcraft_trace::function_result("mcp::tasks::Task::describe", || {
            json!({
                "input":{"ttl_ms":self.ttl.as_millis()},"output":{"status":status}
            })
        });
        value
    }

    fn advance(&mut self, engine: &Engine, wait: bool, cancel: bool) {
        let mut error = None;
        let mut size = None;
        let transition = (|| {
            let State::Working(pending) = &mut self.state else { return None };
            let remaining = self.ttl.saturating_sub(self.start.elapsed());
            // Only publication commits a result. A queued but unpublished reply
            // can still be cancelled or invalidated by a scenario edit.
            let result = if cancel {
                pending.cancel();
                Err(EngineError::AnalysisCancelled)
            } else if wait {
                pending.wait_for(engine, remaining)?
            } else {
                pending.try_finish(engine)?
            };
            error = result.as_ref().err().map(stkcraft_engine::error_class);
            let mut response = tool_reply(Value::Null, MCP_TASKS, result);
            let mut status = if cancel {
                "cancelled"
            } else if response.get("error").is_some() || response.pointer("/result/isError") == Some(&Value::Bool(true)) {
                "failed"
            } else {
                "completed"
            };
            let related = json!({"io.modelcontextprotocol/related-task":{"taskId":self.key}});
            if response.get("error").is_some() {
                response["error"]["data"]["_meta"] = related.clone();
            } else {
                response["result"]["_meta"] = related.clone();
            }
            let bytes = mcp_encode(&response, MAX_MCP_RESPONSE_BYTES)
                .or_else(|| {
                    status = "failed";
                    let mut fallback = mcp_error(Value::Null, -32603, "task response exceeds the encoding limit".into());
                    fallback["error"]["data"] = json!({"_meta":related});
                    mcp_encode(&fallback, MAX_MCP_RESPONSE_BYTES)
                })
                .unwrap_or_default();
            size = Some(bytes.len());
            self.state = State::Terminal { status, reply: bytes.into_boxed_slice() };
            self.updated = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
            Some(status)
        })();
        stkcraft_trace::function_result("mcp::tasks::Task::advance", || {
            json!({
                "input":{"wait":wait,"cancel":cancel,"ttl_ms":self.ttl.as_millis()},
                "output":{"transition":transition,"response_bytes":size},"error":error
            })
        });
    }
}

#[cfg(test)]
mod tests;
