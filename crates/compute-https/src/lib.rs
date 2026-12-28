#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg(not(target_arch = "wasm32"))]
//! Blocking, single-principal HTTPS adapter. Construct on an I/O worker.
//! Each call uses a fresh, mutually authenticated connection. No ambient
//! credentials, proxies, redirects, alternative roots or plaintext fallback.
mod stream;
#[cfg(test)]
mod tests;
pub use stream::EventStream;
pub mod transport;
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject},
};
use serde_json::json;
use std::{
    io::Write,
    net::{SocketAddr, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};
pub use stkcraft_compute_api::*;
use stkcraft_trace::function_result;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("connection failed")]
    Io(#[from] std::io::Error),
    #[error("invalid TLS configuration")]
    Tls,
    #[error("invalid HTTP framing")]
    Framing,
    #[error("compute payload limit")]
    Limit,
    #[error("unexpected response or session")]
    Protocol,
    #[error("backend rejected the request")]
    Remote(String),
}
type Result<T> = std::result::Result<T, Error>;

pub struct HttpsClient {
    addr: SocketAddr,
    config: Arc<ClientConfig>,
    hello: Handshake,
    events_supported: bool,
}

fn exchange(addr: SocketAddr, config: &Arc<ClientConfig>, path: &str, payload: Option<&[u8]>) -> Result<(Response, bool)> {
    let result = (|| {
        let conn = ClientConnection::new(Arc::clone(config), ServerName::IpAddress(addr.ip().into())).map_err(|_| Error::Tls)?;
        // This native socket adapter is excluded from browser builds.
        #[allow(clippy::disallowed_methods)]
        let started = Instant::now();
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        let mut tls = StreamOwned::new(conn, transport::Deadline { stream, started });
        let method = if payload.is_some() { "POST" } else { "GET" };
        let host = transport::authority(addr);
        write!(tls, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-STKCraft-Protocol: 1\r\nConnection: close\r\n")?;
        if let Some(data) = payload {
            write!(tls, "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n", data.len())?;
            tls.write_all(data)?;
        } else {
            tls.write_all(b"\r\n")?;
        }
        tls.flush()?;
        let (status, data, events) = transport::response(&mut tls)?;
        remote::decode(status, &data).map(|v| (v, events)).map_err(|e| match e {
            remote::Fault::Protocol => Error::Protocol,
            remote::Fault::Rejected(class) => Error::Remote(class),
        })
    })();
    function_result(
        "https::exchange",
        || json!({"input":{"post_bytes":payload.map(<[u8]>::len)},"output":{"received":result.is_ok()},"error":result.is_err()}),
    );
    result
}

impl HttpsClient {
    /// True only when the authenticated HTTPS response advertised our
    /// notification protocol. Older hosts remain usable through poll.
    pub fn supports_events(&self) -> bool {
        function_result(
            "https::HttpsClient::supports_events",
            || json!({"input":{"protocol":self.hello.capabilities.protocol_version},"output":{"supported":self.events_supported}}),
        );
        self.events_supported
    }

    /// Each PEM is a single certificate or unencrypted private key.
    /// The server certificate must contain the endpoint IP in its SAN.
    pub fn connect(addr: SocketAddr, ca: &[u8], cert: &[u8], key: &[u8]) -> Result<Self> {
        let result = (|| {
            if [ca, cert, key].iter().any(|v| v.len() > 64 * 1024) {
                return Err(Error::Limit);
            }
            let mut roots = RootCertStore::empty();
            roots.add(CertificateDer::from_pem_slice(ca).map_err(|_| Error::Tls)?).map_err(|_| Error::Tls)?;
            let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|_| Error::Tls)?
                .with_root_certificates(roots)
                .with_client_auth_cert(
                    vec![CertificateDer::from_pem_slice(cert).map_err(|_| Error::Tls)?],
                    PrivateKeyDer::from_pem_slice(key).map_err(|_| Error::Tls)?,
                )
                .map_err(|_| Error::Tls)?;
            let config = Arc::new(config);
            let (Response::Session(hello), events_supported) = exchange(addr, &config, "/api/v1/session", None)? else { return Err(Error::Protocol) };
            if !hello.compatible() {
                return Err(Error::Protocol);
            }
            Ok(Self { addr, config, hello, events_supported })
        })();
        function_result(
            "https::HttpsClient::connect",
            || json!({"input":{"ipv6":addr.is_ipv6()},"output":{"protocol":result.as_ref().ok().map(|c|c.hello.capabilities.protocol_version)},"error":result.is_err()}),
        );
        result
    }
    /// Highest attempted ID on this client or last server handshake. Reconnect
    /// for authoritative IDs after a lost reply or rejected request.
    pub fn session(&self) -> &Handshake {
        function_result(
            "https::HttpsClient::session",
            || json!({"input":{},"output":{"last_request":self.hello.last_request_id,"task":self.hello.retained_task.is_some()}}),
        );
        &self.hello
    }
    /// Check the exact retained request without invoking the command endpoint.
    /// Failure must not trigger automatic resubmission.
    pub fn verify_retained(&self, recovery: &remote::Recovery) -> Result<Ticket> {
        let result = (|| {
            let (ticket, bytes) = recovery.verification(&self.hello).ok_or(Error::Protocol)?;
            let path = format!("/api/v1/tasks/{}/{}/verify", ticket.session_id, ticket.request_id);
            let (reply, _) = exchange(self.addr, &self.config, &path, Some(&bytes))?;
            match reply {
                Response::Accepted(actual) if actual == ticket => Ok(ticket),
                _ => Err(Error::Protocol),
            }
        })();
        function_result("https::HttpsClient::verify_retained", || {
            json!({
                "input":{"revision":self.hello.snapshot.scenario_revision,"retained":self.hello.retained_task.is_some()},
                "output":{"verified":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    fn status(&self, key: Ticket, cancel: bool) -> Result<Update> {
        let result = (|| {
            if self.hello.retained_task != Some(key) || key.session_id != self.hello.snapshot.session_id {
                return Err(Error::Protocol);
            }
            let suffix = if cancel { "/cancel" } else { "" };
            let path = format!("/api/v1/tasks/{}/{}{suffix}", key.session_id, key.request_id);
            let (reply, _) = exchange(self.addr, &self.config, &path, cancel.then_some(b"{}"))?;
            self.hello.update(key, cancel, reply).ok_or(Error::Protocol)
        })();
        function_result(
            "https::HttpsClient::status",
            || json!({"input":{"request_id":key.request_id,"cancel":cancel,"retained":self.hello.retained_task==Some(key)},"output":{"phase":result.as_ref().ok().map(|u|u.progress.phase)},"error":result.is_err()}),
        );
        result
    }
}
impl ComputeClient for HttpsClient {
    type Task = Ticket;
    type Error = Error;
    fn capabilities(&self) -> Capabilities {
        function_result("https::HttpsClient::capabilities", || json!({"input":{},"output":{"commands":self.hello.capabilities.commands.len()}}));
        self.hello.capabilities.clone()
    }
    fn snapshot(&self) -> Snapshot {
        let s = &self.hello.snapshot;
        function_result(
            "https::HttpsClient::snapshot",
            || json!({"input":{},"output":{"revision":s.revision,"scenario_revision":s.scenario_revision,"kernel_sha256":s.kernel_set_sha256,"eop_sha256":s.eop_sha256}}),
        );
        s.clone()
    }
    fn submit(&mut self, request: Request) -> Result<Submission<Ticket>> {
        let id = request.request_id;
        let result = (|| {
            let bytes = self.hello.reserve(&request).map_err(|e| match e {
                remote::EncodeError::Limit => Error::Limit,
                remote::EncodeError::Protocol => Error::Protocol,
            })?;
            let (reply, _) = exchange(self.addr, &self.config, "/api/v1/commands", Some(&bytes))?;
            self.hello.submission(&request, reply).ok_or(Error::Protocol)
        })();
        function_result(
            "https::HttpsClient::submit",
            || json!({"input":{"request_id":id},"output":{"accepted":matches!(result,Ok(Submission::Accepted(_)))},"error":result.is_err()}),
        );
        result
    }
    fn poll(&mut self, key: &mut Ticket) -> Result<Update> {
        let result = self.status(*key, false);
        function_result(
            "https::HttpsClient::poll",
            || json!({"input":{"request_id":key.request_id},"output":{"phase":result.as_ref().ok().map(|u|u.progress.phase)},"error":result.is_err()}),
        );
        result
    }
    fn cancel(&mut self, key: &mut Ticket) -> Result<Progress> {
        let result = self.status(*key, true).map(|u| u.progress);
        function_result(
            "https::HttpsClient::cancel",
            || json!({"input":{"request_id":key.request_id},"output":{"requested":result.is_ok()},"error":result.is_err()}),
        );
        result
    }
}
