use super::*;
use js_sys::{Reflect, Uint8Array};
use serde_json::json;
use stkcraft_trace::function_result;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, ReadableStreamDefaultReader, RequestCache, RequestCredentials, RequestInit, RequestMode, RequestRedirect};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("browser transport unavailable")]
    Transport,
    #[error("compute payload limit")]
    Limit,
    #[error("unexpected compute response")]
    Protocol,
    #[error("backend rejected the request")]
    Remote(String),
}

type Result<T> = std::result::Result<T, Error>;

/// Validate headers before allocating. A compressed or mis-sized message
/// must not expand beyond the shared response budget, even with a valid CA.
async fn receive(response: &web_sys::Response) -> Result<Vec<u8>> {
    let result = async {
        let headers = response.headers();
        let get = |name: &str| headers.get(name).map_err(|_| Error::Transport);
        if get("x-stkcraft-protocol")?.as_deref() != Some("1")
            || get("content-type")?.as_deref() != Some("application/json")
            || get("content-encoding")?.is_some()
        {
            return Err(Error::Protocol);
        }
        let size =
            get("content-length")?.and_then(|s| s.parse::<usize>().ok()).filter(|s| (1..=MAX_RESPONSE_BYTES).contains(s)).ok_or(Error::Limit)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::Limit)?;
        let reader = response.body().ok_or(Error::Protocol)?.get_reader().dyn_into::<ReadableStreamDefaultReader>().map_err(|_| Error::Protocol)?;
        for _ in 0..=65536 {
            let chunk = JsFuture::from(reader.read()).await.map_err(|_| Error::Transport)?;
            let field = |name: &str| Reflect::get(&chunk, &JsValue::from_str(name)).map_err(|_| Error::Protocol);
            if field("done")?.as_bool().ok_or(Error::Protocol)? {
                return if bytes.len() == size { Ok(bytes) } else { Err(Error::Protocol) };
            }
            let data = field("value")?.dyn_into::<Uint8Array>().map_err(|_| Error::Protocol)?;
            let n = data.length() as usize;
            if n == 0 || n > size.saturating_sub(bytes.len()) {
                break;
            }
            let start = bytes.len();
            bytes.resize(start + n, 0);
            data.copy_to(bytes.get_mut(start..).ok_or(Error::Limit)?);
        }
        let _ = JsFuture::from(reader.cancel()).await;
        Err(Error::Limit)
    }
    .await;
    function_result(
        "web::receive",
        || json!({"input":{"status":response.status()},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

async fn exchange(path: &str, body: Option<&[u8]>) -> Result<(Response, bool)> {
    let result = async {
        let window = web_sys::window().ok_or(Error::Transport)?;
        let origin = window.location().origin().map_err(|_| Error::Transport)?;
        if !origin.starts_with("https://") {
            return Err(Error::Protocol);
        }
        let options = RequestInit::new();
        options.set_mode(RequestMode::SameOrigin);
        options.set_credentials(RequestCredentials::SameOrigin);
        options.set_redirect(RequestRedirect::Error);
        options.set_cache(RequestCache::NoStore);
        options.set_signal(Some(&AbortSignal::timeout_with_u32(30000)));
        if let Some(bytes) = body {
            if bytes.len() > MAX_REQUEST_BYTES {
                return Err(Error::Limit);
            }
            options.set_method("POST");
            options.set_body_opt_u8_array(Some(&Uint8Array::from(bytes)));
        }
        let request = web_sys::Request::new_with_str_and_init(&format!("{origin}{path}"), &options).map_err(|_| Error::Transport)?;
        request.headers().set("X-STKCraft-Protocol", "1").map_err(|_| Error::Transport)?;
        if body.is_some() {
            request.headers().set("Content-Type", "application/json").map_err(|_| Error::Transport)?;
        }
        let response = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|_| Error::Transport)?
            .dyn_into::<web_sys::Response>()
            .map_err(|_| Error::Protocol)?;
        let bytes = receive(&response).await?;
        let events = response.headers().get("x-stkcraft-events").map_err(|_| Error::Transport)?.as_deref() == Some(events::SUBPROTOCOL);
        remote::decode(response.status(), &bytes).map(|v| (v, events)).map_err(|e| match e {
            remote::Fault::Protocol => Error::Protocol,
            remote::Fault::Rejected(class) => Error::Remote(class),
        })
    }
    .await;
    function_result(
        "web::exchange",
        || json!({"input":{"post_bytes":body.map(<[u8]>::len)},"output":{"received":result.is_ok()},"error":result.is_err()}),
    );
    result
}

pub struct BrowserClient {
    hello: Handshake,
    events_supported: bool,
}

impl BrowserClient {
    /// True only when the authenticated HTTPS response advertised our
    /// notification protocol. Older hosts remain usable through poll.
    pub fn supports_events(&self) -> bool {
        function_result(
            "web::BrowserClient::supports_events",
            || json!({"input":{"protocol":self.hello.capabilities.protocol_version},"output":{"supported":self.events_supported}}),
        );
        self.events_supported
    }

    pub async fn connect() -> Result<Self> {
        let result = match exchange("/api/v1/session", None).await {
            Ok((Response::Session(hello), events_supported)) if hello.compatible() => Ok(Self { hello, events_supported }),
            Ok(_) => Err(Error::Protocol),
            Err(e) => Err(e),
        };
        function_result(
            "web::BrowserClient::connect",
            || json!({"input":{"same_origin":true},"output":{"connected":result.is_ok()},"error":result.is_err()}),
        );
        result
    }

    pub fn session(&self) -> &Handshake {
        function_result(
            "web::BrowserClient::session",
            || json!({"input":{},"output":{"last_id":self.hello.last_request_id,"revision":self.hello.snapshot.scenario_revision,"eop_sha256":self.hello.snapshot.eop_sha256,"kernel_set_sha256":self.hello.snapshot.kernel_set_sha256}}),
        );
        &self.hello
    }

    pub async fn submit(&mut self, request: &Request) -> Result<Submission<Ticket>> {
        let result = async {
            let bytes = self.hello.reserve(request).map_err(|e| match e {
                remote::EncodeError::Limit => Error::Limit,
                remote::EncodeError::Protocol => Error::Protocol,
            })?;
            let (reply, _) = exchange("/api/v1/commands", Some(&bytes)).await?;
            self.hello.submission(request, reply).ok_or(Error::Protocol)
        }
        .await;
        function_result(
            "web::BrowserClient::submit",
            || json!({"input":{"id":request.request_id},"output":{"accepted":matches!(result,Ok(Submission::Accepted(_)))},"error":result.is_err()}),
        );
        result
    }

    /// Rebind the exact original request without starting another calculation.
    pub async fn verify_retained(&self, recovery: &remote::Recovery) -> Result<Ticket> {
        let result = async {
            let (ticket, bytes) = recovery.verification(&self.hello).ok_or(Error::Protocol)?;
            let path = format!("/api/v1/tasks/{}/{}/verify", ticket.session_id, ticket.request_id);
            let (reply, _) = exchange(&path, Some(&bytes)).await?;
            match reply {
                Response::Accepted(actual) if actual == ticket => Ok(ticket),
                _ => Err(Error::Protocol),
            }
        }
        .await;
        function_result("web::BrowserClient::verify_retained", || {
            json!({
                "input":{"revision":self.hello.snapshot.scenario_revision,"retained":self.hello.retained_task.is_some()},
                "output":{"verified":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    async fn status(&self, ticket: Ticket, cancel: bool) -> Result<Update> {
        let result = async {
            if self.hello.retained_task != Some(ticket) || ticket.session_id != self.hello.snapshot.session_id {
                return Err(Error::Protocol);
            }
            let path = format!("/api/v1/tasks/{}/{}{}", ticket.session_id, ticket.request_id, if cancel { "/cancel" } else { "" });
            let (reply, _) = exchange(&path, cancel.then_some(b"{}")).await?;
            self.hello.update(ticket, cancel, reply).ok_or(Error::Protocol)
        }
        .await;
        function_result(
            "web::BrowserClient::status",
            || json!({"input":{"id":ticket.request_id,"cancel":cancel,"retained":self.hello.retained_task==Some(ticket)},"output":{"phase":result.as_ref().ok().map(|u|u.progress.phase)},"error":result.is_err()}),
        );
        result
    }

    pub async fn poll(&self, ticket: Ticket) -> Result<Update> {
        let result = self.status(ticket, false).await;
        function_result(
            "web::BrowserClient::poll",
            || json!({"input":{"id":ticket.request_id},"output":{"phase":result.as_ref().ok().map(|u|u.progress.phase)},"error":result.is_err()}),
        );
        result
    }

    pub async fn cancel(&self, ticket: Ticket) -> Result<Progress> {
        let result = self.status(ticket, true).await.map(|u| u.progress);
        function_result(
            "web::BrowserClient::cancel",
            || json!({"input":{"id":ticket.request_id},"output":{"requested":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}
