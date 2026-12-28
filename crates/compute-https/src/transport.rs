//! Small HTTP/1.1 profile for one request per authenticated TLS connection.
//! No connection reuse, compression, request pipelining or chunked transfer.
use super::{Error, Result};
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use stkcraft_compute_api::{MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES};
use stkcraft_trace::function_result;

/// Recompute the remaining time on every system call. A peer sending one
/// byte per socket timeout must not monopolize a connection slot.
pub struct Deadline {
    pub stream: TcpStream,
    pub started: Instant,
}
impl Deadline {
    fn remaining(&self) -> std::io::Result<Duration> {
        let elapsed = self.started.elapsed();
        let remaining = Duration::from_secs(30).checked_sub(elapsed).filter(|d| !d.is_zero()).ok_or(std::io::ErrorKind::TimedOut.into());
        function_result(
            "https::Deadline::remaining",
            || json!({"input":{"elapsed_ms":elapsed.as_millis()},"output":{"open":remaining.is_ok()},"error":remaining.is_err()}),
        );
        remaining
    }
}
impl Read for Deadline {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let result = self.remaining().and_then(|d| self.stream.set_read_timeout(Some(d))).and_then(|()| self.stream.read(b));
        function_result(
            "https::Deadline::read",
            || json!({"input":{"capacity":b.len()},"output":{"bytes":result.as_ref().ok()},"error":result.is_err()}),
        );
        result
    }
}
impl Write for Deadline {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let result = self.remaining().and_then(|d| self.stream.set_write_timeout(Some(d))).and_then(|()| self.stream.write(b));
        function_result(
            "https::Deadline::write",
            || json!({"input":{"bytes":b.len()},"output":{"written":result.as_ref().ok()},"error":result.is_err()}),
        );
        result
    }
    fn flush(&mut self) -> std::io::Result<()> {
        let result = self.stream.flush();
        function_result("https::Deadline::flush", || json!({"input":{},"output":{"flushed":result.is_ok()},"error":result.is_err()}));
        result
    }
}

fn head(reader: &mut impl BufRead) -> Result<Vec<u8>> {
    let mut block = Vec::new();
    let result = (|| {
        let mut input = reader.take(16 * 1024);
        for _ in 0..=41 {
            let line = input.read_until(b'\n', &mut block)?;
            if line < 2 || !block.ends_with(b"\r\n") {
                return Err(Error::Framing);
            }
            if line == 2 {
                return Ok(());
            }
        }
        Err(Error::Framing)
    })();
    function_result("https::head", || json!({"input":{"limit_bytes":16384},"output":{"bytes":block.len()},"error":result.is_err()}));
    result.map(|()| block)
}

struct Browser {
    authority: String,
    asset: bool,
}

fn body(input: &mut impl Read, fields: &[httparse::Header<'_>], request: bool, has_body: bool, browser: Option<&Browser>) -> Result<Vec<u8>> {
    let limit = if request { MAX_REQUEST_BYTES } else { MAX_RESPONSE_BYTES };
    let result = (|| {
        let mut length = None;
        let mut host = false;
        let mut protocol = false;
        let mut json_type = false;
        let mut origin = false;
        let mut site = false;
        let asset = browser.is_some_and(|profile| profile.asset);
        for h in fields {
            match h.name.to_ascii_lowercase().as_str() {
                "host" if request && !host && !h.value.is_empty() && browser.is_none_or(|b| b.authority.as_bytes() == h.value) => host = true,
                "origin" if !origin && browser.is_some_and(|b| h.value.strip_prefix(b"https://") == Some(b.authority.as_bytes())) => origin = true,
                "sec-fetch-site" if !site && (h.value == b"same-origin" || asset && h.value == b"none") => site = true,
                "sec-fetch-site" => return Err(Error::Framing),
                "x-stkcraft-protocol" if !protocol && h.value == b"1" => protocol = true,
                "content-type" if !json_type && h.value.eq_ignore_ascii_case(b"application/json") => json_type = true,
                "content-length" if length.is_none() && h.value.iter().all(u8::is_ascii_digit) => {
                    length = Some(std::str::from_utf8(h.value).ok().and_then(|n| n.parse::<usize>().ok()).ok_or(Error::Framing)?);
                }
                "content-length"
                | "host"
                | "x-stkcraft-protocol"
                | "content-type"
                | "transfer-encoding"
                | "content-encoding"
                | "expect"
                | "origin"
                | "upgrade" => return Err(Error::Framing),
                _ => {}
            }
        }
        let size = length.unwrap_or(0);
        // Only the fixed static GETs can omit the application header.
        // Never accept a browser POST with stripped Origin metadata.
        if site && has_body && !origin {
            return Err(Error::Framing);
        }
        if (!protocol && !asset) || request && !host || has_body != (size > 0) || has_body && !json_type {
            return Err(Error::Framing);
        }
        if size > limit {
            return Err(Error::Limit);
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::Limit)?;
        bytes.resize(size, 0);
        input.read_exact(&mut bytes)?;
        Ok(bytes)
    })();
    function_result(
        "https::body",
        || json!({"input":{"request":request,"fields":fields.len(),"limit":limit},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

/// Both endpoints use the same small, uncompressed event profile.
pub fn event_config() -> tungstenite::protocol::WebSocketConfig {
    let limit = stkcraft_compute_api::events::MAX_EVENT_BYTES;
    let config = tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(limit))
        .max_frame_size(Some(limit))
        .read_buffer_size(limit)
        .write_buffer_size(0)
        .max_write_buffer_size(limit * 2);
    function_result(
        "https::event_config",
        || json!({"input":{"limit_bytes":limit},"output":{"max_frame_bytes":config.max_frame_size,"max_write_bytes":config.max_write_buffer_size}}),
    );
    config
}

pub fn request(stream: impl Read) -> Result<(String, String, Vec<u8>)> {
    let result = http_only(stream, None);
    function_result("https::request", || json!({"input":{"browser":false},"output":{"accepted":result.is_ok()},"error":result.is_err()}));
    result
}

/// Canonical HTTPS authority, including brackets for IPv6 literals.
/// Browsers omit the default port in both Origin and Host.
pub fn authority(addr: std::net::SocketAddr) -> String {
    let text = addr.to_string();
    let value = text.strip_suffix(":443").unwrap_or(&text).to_owned();
    function_result("https::authority", || json!({"input":{"ipv6":addr.is_ipv6(),"default_port":addr.port()==443},"output":{"bytes":value.len()}}));
    value
}

/// Only an explicitly enabled browser host may serve the fixed application
/// assets. The authority comes from the listener, never the supplied Host.
pub fn web_request(stream: impl Read, addr: std::net::SocketAddr) -> Result<(String, String, Vec<u8>)> {
    let result = http_only(stream, Some(authority(addr)));
    function_result(
        "https::web_request",
        || json!({"input":{"loopback":addr.ip().is_loopback()},"output":{"accepted":result.is_ok()},"error":result.is_err()}),
    );
    result
}

/// Only the authenticated service entry point may opt into an upgrade.
pub enum Incoming {
    Http((String, String, Vec<u8>)),
    Events(String),
}

pub fn incoming(stream: impl Read, addr: std::net::SocketAddr, web: bool) -> Result<Incoming> {
    let host = authority(addr);
    let result = parse_request(stream, web.then(|| host.clone()), Some(&host));
    function_result(
        "https::incoming",
        || json!({"input":{"browser_enabled":web},"output":{"events":matches!(result,Ok(Incoming::Events(_)))},"error":result.is_err()}),
    );
    result
}

/// Only accept the single events subprotocol. Do not negotiate compression,
/// arbitrary routes, cross-origin browser access, or HTTP bodies on upgrades.
fn accept_events(fields: &[httparse::Header<'_>], authority: &str, web: bool) -> Result<String> {
    let result = (|| {
        let mut headers = std::collections::BTreeMap::new();
        for h in fields {
            let key = h.name.to_ascii_lowercase();
            if matches!(key.as_str(), "content-length" | "transfer-encoding" | "content-encoding" | "expect")
                || headers.insert(key, h.value).is_some()
            {
                return Err(Error::Framing);
            }
        }
        let header = |name: &str| headers.get(name).copied().ok_or(Error::Framing);
        let key = header("sec-websocket-key")?;
        if header("host")? != authority.as_bytes()
            || !header("upgrade")?.eq_ignore_ascii_case(b"websocket")
            || !header("connection")?.eq_ignore_ascii_case(b"upgrade")
            || header("sec-websocket-version")? != b"13"
            || header("sec-websocket-protocol")? != stkcraft_compute_api::events::SUBPROTOCOL.as_bytes()
            || key.len() != 24
            || !data_encoding::BASE64.decode(key).is_ok_and(|bytes| bytes.len() == 16)
        {
            return Err(Error::Framing);
        }
        if let Some(origin) = headers.get("origin") {
            if !web
                || origin.strip_prefix(b"https://") != Some(authority.as_bytes())
                || headers.get("sec-fetch-site").is_some_and(|v| *v != b"same-origin")
                || headers.contains_key("x-stkcraft-protocol")
            {
                return Err(Error::Framing);
            }
        } else if header("x-stkcraft-protocol")? != b"1" || headers.contains_key("sec-fetch-site") || headers.contains_key("sec-fetch-mode") {
            return Err(Error::Framing);
        }
        Ok(tungstenite::handshake::derive_accept_key(key))
    })();
    function_result(
        "https::accept_events",
        || json!({"input":{"fields":fields.len(),"browser_enabled":web},"output":{"accepted":result.is_ok()},"error":result.is_err()}),
    );
    result
}

fn http_only(stream: impl Read, web: Option<String>) -> Result<(String, String, Vec<u8>)> {
    let browser = web.is_some();
    let result = match parse_request(stream, web, None) {
        Ok(Incoming::Http(req)) => Ok(req),
        Ok(Incoming::Events(_)) => Err(Error::Framing),
        Err(e) => Err(e),
    };
    function_result("https::http_only", || json!({"input":{"browser":browser},"output":{"received":result.is_ok()},"error":result.is_err()}));
    result
}

fn parse_request(stream: impl Read, authority: Option<String>, upgrade_host: Option<&str>) -> Result<Incoming> {
    let result = (|| {
        let mut input = BufReader::new(stream);
        let head = head(&mut input)?;
        let mut headers = [httparse::EMPTY_HEADER; 40];
        let mut req = httparse::Request::new(&mut headers);
        if req.parse(&head).map_err(|_| Error::Framing)? != httparse::Status::Complete(head.len()) || req.version != Some(1) {
            return Err(Error::Framing);
        }
        let verb = req.method.filter(|v| matches!(*v, "GET" | "POST")).ok_or(Error::Framing)?;
        let path = req.path.filter(|p| p.len() <= 160).ok_or(Error::Framing)?;
        if path == stkcraft_compute_api::events::PATH {
            if verb != "GET" || !input.buffer().is_empty() {
                return Err(Error::Framing);
            }
            return accept_events(req.headers, upgrade_host.ok_or(Error::Framing)?, authority.is_some()).map(Incoming::Events);
        }
        let asset = authority.is_some() && verb == "GET" && matches!(path, "/" | "/stkcraft.js" | "/stkcraft_bg.wasm" | "/icon-white.svg");
        if !asset && !path.starts_with("/api/v1/") {
            return Err(Error::Framing);
        }
        let browser = authority.map(|authority| Browser { authority, asset });
        let bytes = body(&mut input, req.headers, true, verb == "POST", browser.as_ref())?;
        Ok(Incoming::Http((verb.to_owned(), path.to_owned(), bytes)))
    })();
    function_result(
        "https::parse_request",
        || json!({"input":{"http":"1.1"},"output":{"bytes":result.as_ref().ok().and_then(|v|match v{Incoming::Http((_,_,b))=>Some(b.len()),Incoming::Events(_)=>None})},"error":result.is_err()}),
    );
    result
}

pub(super) fn response(stream: impl Read) -> Result<(u16, Vec<u8>, bool)> {
    let result = (|| {
        let mut input = BufReader::new(stream);
        let head = head(&mut input)?;
        let mut headers = [httparse::EMPTY_HEADER; 40];
        let mut reply = httparse::Response::new(&mut headers);
        if reply.parse(&head).map_err(|_| Error::Framing)? != httparse::Status::Complete(head.len()) || reply.version != Some(1) {
            return Err(Error::Framing);
        }
        let mut advertised = reply.headers.iter().filter(|h| h.name.eq_ignore_ascii_case("x-stkcraft-events"));
        let events =
            advertised.next().is_some_and(|h| h.value == stkcraft_compute_api::events::SUBPROTOCOL.as_bytes()) && advertised.next().is_none();
        Ok((reply.code.ok_or(Error::Framing)?, body(&mut input, reply.headers, false, true, None)?, events))
    })();
    function_result(
        "https::response",
        || json!({"input":{"http":"1.1"},"output":{"status":result.as_ref().ok().map(|v|v.0),"events":result.as_ref().ok().map(|v|v.2)},"error":result.is_err()}),
    );
    result
}

/// Bounded even when strings expand during escaping.
pub fn encode(value: &impl serde::Serialize, limit: usize) -> Result<Vec<u8>> {
    let result = stkcraft_compute_api::remote::encode(value, limit).map_err(|_| Error::Limit);
    function_result(
        "https::encode",
        || json!({"input":{"limit":limit},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}
