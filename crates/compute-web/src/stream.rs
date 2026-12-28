//! The browser manages mutual TLS. A short bounded inbox separates DOM
//! callbacks from the Rust caller. Loss or overflow requires resynchronization.
use crate::{
    BrowserClient, Error, Ticket,
    events::{self, Cursor, Event, Subscription},
};
use serde_json::json;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
use stkcraft_trace::function_result;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{MessageEvent, WebSocket};

#[derive(Default)]
struct Inbox {
    messages: VecDeque<String>,
    fault: Option<Error>,
}

pub struct BrowserEvents {
    socket: WebSocket,
    inbox: Rc<RefCell<Inbox>>,
    cursor: Cursor,
    _open: Closure<dyn FnMut(web_sys::Event)>,
    _receive: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(web_sys::Event)>,
    ended: bool,
}

impl BrowserClient {
    /// Start a same-origin subscription. A successful return means the
    /// browser has begun the handshake. Drive try_recv from the event loop.
    pub fn subscribe(&self, ticket: Ticket, after: u64) -> Result<BrowserEvents, Error> {
        let sub = Subscription { ticket, after };
        let result = (|| {
            if !self.supports_events() {
                return Err(Error::Remote("events_unavailable".into()));
            }
            let cursor = Cursor::new(self.session(), sub).ok_or(Error::Protocol)?;
            let origin = web_sys::window().ok_or(Error::Transport)?.location().origin().map_err(|_| Error::Transport)?;
            let host = origin.strip_prefix("https://").ok_or(Error::Protocol)?;
            let url = format!("wss://{host}{}", events::PATH);
            let data = serde_json::to_string(&sub).map_err(|_| Error::Protocol)?;
            let socket = WebSocket::new_with_str(&url, events::SUBPROTOCOL).map_err(|_| Error::Transport)?;
            let inbox = Rc::new(RefCell::new(Inbox::default()));
            let target = socket.clone();
            let output = inbox.clone();
            let open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                let ok = target.protocol() == events::SUBPROTOCOL && target.send_with_str(&data).is_ok();
                if !ok && let Ok(mut v) = output.try_borrow_mut() {
                    v.fault = Some(Error::Transport)
                }
                function_result(
                    "web::BrowserEvents::on_open",
                    || json!({"input":{"id":ticket.request_id,"after":after},"output":{"sent":ok},"error":!ok}),
                );
            });
            let output = inbox.clone();
            let receive = Closure::<dyn FnMut(MessageEvent)>::new(move |message: MessageEvent| {
                let raw = message.data();
                let text = raw
                    .dyn_ref::<js_sys::JsString>()
                    .filter(|s| s.length() <= events::MAX_EVENT_BYTES as u32)
                    .and_then(|s| s.as_string())
                    .filter(|s| s.len() <= events::MAX_EVENT_BYTES);
                let len = text.as_ref().map(String::len);
                let mut queued = false;
                if let Ok(mut v) = output.try_borrow_mut()
                    && v.fault.is_none()
                {
                    if v.messages.len() >= 64 {
                        v.fault = Some(Error::Limit)
                    } else if let Some(s) = text {
                        v.messages.push_back(s);
                        queued = true;
                    } else {
                        v.fault = Some(Error::Protocol)
                    }
                }
                function_result("web::BrowserEvents::on_message", || json!({"input":{"bytes":len},"output":{"queued":queued},"error":!queued}));
            });
            let output = inbox.clone();
            let error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                if let Ok(mut v) = output.try_borrow_mut()
                    && v.fault.is_none()
                {
                    v.fault = Some(Error::Transport);
                }
                function_result(
                    "web::BrowserEvents::on_error",
                    || json!({"input":{"id":ticket.request_id},"output":{"connected":false},"error":true}),
                );
            });
            socket.set_onopen(Some(open.as_ref().unchecked_ref()));
            socket.set_onmessage(Some(receive.as_ref().unchecked_ref()));
            socket.set_onerror(Some(error.as_ref().unchecked_ref()));
            Ok(BrowserEvents { socket, inbox, cursor, _open: open, _receive: receive, _error: error, ended: false })
        })();
        function_result(
            "web::BrowserClient::subscribe",
            || json!({"input":{"id":ticket.request_id,"after":after},"output":{"started":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}

impl BrowserEvents {
    /// None means no buffered notification. On an error, drop this handle.
    /// A terminal notice must still be confirmed via the HTTPS task resource.
    pub fn try_recv(&mut self) -> Result<Option<Event>, Error> {
        let result = (|| {
            if self.ended {
                return Err(Error::Protocol);
            }
            let mut inbox = self.inbox.try_borrow_mut().map_err(|_| Error::Transport)?;
            if let Some(e) = inbox.fault.take() {
                return Err(e);
            }
            if let Some(raw) = inbox.messages.pop_front() {
                return self.cursor.decode(raw.as_bytes()).map(Some).ok_or(Error::Protocol);
            }
            if self.socket.ready_state() >= WebSocket::CLOSING {
                return Err(Error::Transport);
            }
            Ok(None)
        })();
        self.ended = result.is_err() || matches!(&result,Ok(Some(e)) if e.ends_stream());
        function_result(
            "web::BrowserEvents::try_recv",
            || json!({"input":{"state":self.socket.ready_state()},"output":{"event":matches!(result,Ok(Some(_))),"ended":self.ended},"error":result.is_err()}),
        );
        result
    }
}
impl Drop for BrowserEvents {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        let closed = self.socket.close().is_ok();
        function_result("web::BrowserEvents::drop", || json!({"input":{"ended":self.ended},"output":{"closed":closed},"error":!closed}));
    }
}
