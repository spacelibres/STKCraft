//! A blocking notification stream for an I/O worker. Commands and results
//! stay on the original HTTPS client, even when re-subscribing.
use crate::*;
use events::{Cursor, Event, Subscription};
use tungstenite::{
    Message, WebSocket,
    client::{IntoClientRequest, client_with_config},
    http::HeaderValue,
};

pub struct EventStream {
    socket: WebSocket<StreamOwned<ClientConnection, transport::Deadline>>,
    cursor: Cursor,
    ended: bool,
}

impl HttpsClient {
    /// Start after the last validated sequence, or zero for the first notice.
    /// Reconnect the HTTPS client before resuming a lost session.
    pub fn subscribe(&self, ticket: Ticket, after: u64) -> Result<EventStream> {
        let result = (|| {
            let sub = Subscription { ticket, after };
            if !self.supports_events() {
                return Err(Error::Remote("events_unavailable".into()));
            }
            let cursor = Cursor::new(&self.hello, sub).ok_or(Error::Protocol)?;
            let addr = self.addr;
            let host = transport::authority(addr);
            let mut request = format!("wss://{host}{}", events::PATH).into_client_request().map_err(|_| Error::Protocol)?;
            request.headers_mut().insert("X-STKCraft-Protocol", HeaderValue::from_static("1"));
            request.headers_mut().insert("Sec-WebSocket-Protocol", HeaderValue::from_static(events::SUBPROTOCOL));
            let conn = ClientConnection::new(Arc::clone(&self.config), ServerName::IpAddress(addr.ip().into())).map_err(|_| Error::Tls)?;
            // Only the native client can open authenticated sockets.
            #[allow(clippy::disallowed_methods)]
            let started = Instant::now();
            let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
            let tls = StreamOwned::new(conn, transport::Deadline { stream, started });
            let (mut socket, response) = client_with_config(request, tls, Some(transport::event_config())).map_err(|e| match e {
                tungstenite::HandshakeError::Failure(tungstenite::Error::Http(response)) if response.status().as_u16() == 503 => {
                    Error::Remote("event_limit".into())
                }
                _ => Error::Protocol,
            })?;
            if response.headers().contains_key("sec-websocket-extensions")
                || response.headers().get_all("sec-websocket-protocol").iter().count() != 1
                || !response.headers().get("sec-websocket-protocol").is_some_and(|v| v == events::SUBPROTOCOL)
            {
                return Err(Error::Protocol);
            }
            let msg = serde_json::to_string(&sub).map_err(|_| Error::Protocol)?;
            socket.send(Message::Text(msg.into())).map_err(|_| Error::Protocol)?;
            Ok(EventStream { socket, cursor, ended: false })
        })();
        function_result(
            "https::HttpsClient::subscribe",
            || json!({"input":{"id":ticket.request_id,"after":after,"revision":self.hello.snapshot.scenario_revision},"output":{"subscribed":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}

impl EventStream {
    /// None denotes a clean end of the observation lease. Never infer a
    /// terminal task phase from lease expiry or a transport error.
    pub fn recv(&mut self) -> Result<Option<Event>> {
        let result = (|| {
            if self.ended {
                return Ok(None);
            }
            for _ in 0..8 {
                match self.socket.read().map_err(|e| match e {
                    tungstenite::Error::Io(io) => Error::Io(io),
                    _ => Error::Protocol,
                })? {
                    Message::Text(msg) => return self.cursor.decode(msg.as_bytes()).map(Some).ok_or(Error::Protocol),
                    Message::Ping(_) | Message::Pong(_) => continue,
                    Message::Close(_) => {
                        let _ = self.socket.flush();
                        return Ok(None);
                    }
                    _ => return Err(Error::Protocol),
                }
            }
            Err(Error::Limit)
        })();
        self.ended = !matches!(&result,Ok(Some(event)) if !event.ends_stream());
        if self.ended {
            let _ = self.socket.close(None);
        }
        function_result(
            "https::EventStream::recv",
            || json!({"input":{"limit_bytes":events::MAX_EVENT_BYTES},"output":{"received":matches!(result,Ok(Some(_))),"ended":self.ended},"error":result.is_err()}),
        );
        result
    }
}
