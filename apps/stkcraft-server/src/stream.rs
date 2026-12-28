//! Authenticated WSS subscriber. One small text subscription per socket.
//! Bounded writes and a finite lease keep backpressure out of the solver.
use crate::*;
use std::time::Duration;
use stkcraft_compute_api::events::{self, Event, Subscription};
use stkcraft_compute_https::transport::event_config;
use tungstenite::{Message, WebSocket, protocol::Role};

type Stream = WebSocket<StreamOwned<ServerConnection, transport::Deadline>>;

fn receive(socket: &mut Stream) -> Result<Option<Message>> {
    let result = match socket.read() {
        Ok(msg) => Ok(Some(msg)),
        Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(_) => Err(anyhow::anyhow!("event channel closed")),
    };
    function_result(
        "server::events::receive",
        || json!({"input":{"nonblocking":true},"output":{"frame":matches!(result,Ok(Some(_)))},"error":result.is_err()}),
    );
    result
}

fn subscribe(socket: &mut Stream) -> Result<Subscription> {
    let result = (|| {
        for _ in 0..100 {
            match receive(socket)? {
                Some(Message::Text(s)) => {
                    let sub: Subscription = serde_json::from_str(&s).context("invalid subscription")?;
                    ensure!(
                        (1..=MAX_REMOTE_ID).contains(&sub.ticket.session_id)
                            && (1..=MAX_REMOTE_ID).contains(&sub.ticket.request_id)
                            && sub.after <= MAX_REMOTE_ID,
                        "invalid cursor"
                    );
                    return Ok(sub);
                }
                None | Some(Message::Ping(_) | Message::Pong(_)) => std::thread::sleep(Duration::from_millis(25)),
                _ => anyhow::bail!("expected subscription"),
            }
        }
        anyhow::bail!("subscription timeout")
    })();
    function_result(
        "server::events::subscribe",
        || json!({"input":{"limit_bytes":events::MAX_EVENT_BYTES},"output":result.as_ref().ok().map(|s|json!({"id":s.ticket.request_id,"after":s.after})),"error":result.is_err()}),
    );
    result
}

pub(super) fn serve(mut tls: StreamOwned<ServerConnection, transport::Deadline>, key: &str, session: &Mutex<Service<'_>>) -> Result<()> {
    let mut sent = 0usize;
    let result = (|| {
        write!(
            tls,
            "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {key}\r\nSec-WebSocket-Protocol: {}\r\n\r\n",
            events::SUBPROTOCOL
        )?;
        tls.flush()?;
        tls.sock.stream.set_nonblocking(true)?;
        let mut ws = WebSocket::from_raw_socket(tls, Role::Server, Some(event_config()));
        let mut subscription = subscribe(&mut ws)?;
        // Never hold the service lock during socket I/O, waiting or replay.
        // Close slow subscribers. A cursor can recover from bounded history.
        'watch: for _ in 0..320 {
            if ws.get_ref().sock.started.elapsed() >= Duration::from_secs(25) {
                break;
            }
            match receive(&mut ws)? {
                Some(Message::Close(_)) => {
                    let _ = ws.flush();
                    return Ok(());
                }
                None | Some(Message::Ping(_) | Message::Pong(_)) => {}
                _ => anyhow::bail!("one subscription per connection"),
            }
            // Drain an existing suffix faster than new observations can arrive.
            // At most one solver poll per tick per subscriber.
            for i in 0..8 {
                let Some(event) = session.try_lock().ok().and_then(|mut s| s.event(subscription, i == 0)) else { break };
                let bytes = remote::encode(&event, events::MAX_EVENT_BYTES).map_err(|_| anyhow::anyhow!("event too large"))?;
                ws.send(Message::Text(String::from_utf8(bytes)?.into()))?;
                sent += 1;
                if event.ends_stream() {
                    break 'watch;
                }
                if let Event::Progress(notice) = event {
                    subscription.after = notice.sequence;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        ws.close(None)?;
        // Allow the peer to acknowledge the normal close before TLS teardown.
        for _ in 0..10 {
            if !matches!(receive(&mut ws), Ok(None)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        ws.get_mut().conn.send_close_notify();
        let _ = ws.get_mut().flush();
        Ok(())
    })();
    function_result("server::events::serve", || json!({"input":{"lease_s":25},"output":{"sent":sent},"error":result.is_err()}));
    result
}
