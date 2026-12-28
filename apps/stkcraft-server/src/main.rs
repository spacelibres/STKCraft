#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
use anyhow::{Context, Result, ensure};
use clap::Parser;
use rustls::{
    RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    server::WebPkiClientVerifier,
};
use serde_json::json;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use stkcraft_compute_api::*;
use stkcraft_compute_https::transport;
use stkcraft_engine::{Engine, diagnostics::Diagnostics};
use stkcraft_trace::function_result;
// Unit tests exercise internal delivery limits that are never configurable
// in a host or over the wire.
#[cfg(test)]
use stkcraft_engine::{
    LocalClient,
    compute::{Access, TaskKey},
};
#[cfg(test)]
mod feed;
#[cfg(test)]
mod service;
#[cfg(not(test))]
use stkcraft_server::service;
use stkcraft_server::web;
mod stream;
use service::Service;
#[cfg(test)]
mod tests;

#[derive(Parser)]
#[command(version, about = "Read-only STKCraft HTTPS service for one project and one authenticated client identity")]
struct Args {
    /// Loopback or a specifically chosen private interface. Port zero chooses a free port.
    #[arg(long, default_value = "127.0.0.1:0")]
    bind: SocketAddr,
    #[arg(long)]
    project: PathBuf,
    /// Bind the exact table referenced by the project. Preserve prediction policy.
    #[arg(long)]
    eop_file: Option<PathBuf>,
    /// Host-supplied IERS 2010 CIO series for selected missions or comparison.
    #[arg(long)]
    iers_cio_dir: Option<PathBuf>,
    #[arg(long, requires = "kernel_focus")]
    kernels: Option<PathBuf>,
    #[arg(long, requires = "kernels")]
    kernel_focus: Option<String>,
    /// Server leaf certificate, signed directly by the private CA, in PEM.
    #[arg(long)]
    cert: PathBuf,
    /// Server private key file. Never pass the key itself on the command line.
    #[arg(long)]
    key: PathBuf,
    /// Trust anchor for client authentication (PEM).
    #[arg(long)]
    client_ca: PathBuf,
    /// The only authorized client leaf certificate (PEM).
    #[arg(long)]
    client_cert: PathBuf,
    #[arg(long)]
    debug_log: bool,
    /// Explicit trusted wasm-bindgen module build. Omit for native clients only.
    #[arg(long)]
    web_dir: Option<PathBuf>,
}

struct Identity {
    config: Arc<ServerConfig>,
    client: CertificateDer<'static>,
}

fn pem(path: &Path) -> Result<Vec<u8>> {
    let result = (|| {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?.take(65537).read_to_end(&mut bytes)?;
        ensure!(!bytes.is_empty() && bytes.len() <= 65536, "invalid PEM size");
        Ok(bytes)
    })();
    function_result("server::pem", || json!({"input":{"limit_bytes":65536},"output":{"loaded":result.is_ok()},"error":result.is_err()}));
    result
}

fn identity(args: &Args) -> Result<Identity> {
    let result = (|| {
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from_pem_slice(&pem(&args.client_ca)?)?)?;
        let client = CertificateDer::from_pem_slice(&pem(&args.client_cert)?)?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), Arc::clone(&provider)).build()?;
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(verifier)
            .with_single_cert(vec![CertificateDer::from_pem_slice(&pem(&args.cert)?)?], PrivateKeyDer::from_pem_slice(&pem(&args.key)?)?)?;
        config.send_tls13_tickets = 0;
        Ok(Identity { config: Arc::new(config), client })
    })();
    function_result("server::identity", || json!({"input":{"tls":"1.3"},"output":{"configured":result.is_ok()},"error":result.is_err()}));
    result
}

fn prepare(engine: &mut Engine, args: &Args) -> Result<()> {
    let result = (|| {
        if let (Some(root), Some(focus)) = (&args.kernels, &args.kernel_focus) {
            stkcraft_engine::managed::load_focused_kernels(engine, root, focus).map_err(|_| anyhow::anyhow!("cannot verify kernel set"))?;
        }
        if let Some(dir) = &args.iers_cio_dir {
            engine.bind_cio_directory(dir)?;
        }
        engine.open_native_project(&args.project, args.eop_file.as_deref())?;
        Ok(())
    })();
    function_result(
        "server::prepare",
        || json!({"input":{"bind_cio":args.iers_cio_dir.is_some(),"bind_eop":args.eop_file.is_some(),"kernels":args.kernels.is_some()},"output":{"opened":result.is_ok(),"kernel_generation":engine.kernel_generation(),"eop_sha256":engine.scenario.as_ref().and_then(|s|s.daily_eop()).map(|(d,_)|&d.sha256)},"error":result.is_err()}),
    );
    result
}

fn serve_one(
    tcp: TcpStream,
    identity: &Identity,
    session: &Mutex<Service<'_>>,
    web: Option<&web::Bundle>,
    subscriptions: &[Mutex<()>; 2],
) -> Result<()> {
    let result = (|| {
        let conn = ServerConnection::new(Arc::clone(&identity.config))?;
        // The HTTPS listener only runs in a native process.
        #[allow(clippy::disallowed_methods)]
        let mut tls = StreamOwned::new(conn, transport::Deadline { stream: tcp, started: Instant::now() });
        while tls.conn.is_handshaking() {
            tls.conn.complete_io(&mut tls.sock)?;
        }
        // Chain validation alone would admit other users of this CA.
        ensure!(tls.conn.peer_certificates().and_then(|s| s.first()) == Some(&identity.client), "unrecognized client");
        let local = tls.sock.stream.local_addr()?;
        let incoming = transport::incoming(&mut tls, local, web.is_some());
        let host = transport::authority(local);
        let mut content_type = "application/json";
        let (status, data) = match incoming {
            Ok(transport::Incoming::Events(key)) => {
                // Reserve capacity for cancellation, polling and reconnection.
                // A reconnect can beat the old connection's next read of FIN.
                // Wait briefly outside the session lock for a lease to drain.
                for _ in 0..16 {
                    if let Some(_lease) = subscriptions.iter().find_map(|s| s.try_lock().ok()) {
                        return stream::serve(tls, &key, session);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                service::error(503, "event_limit")
            }
            Ok(transport::Incoming::Http((method, path, _))) if method == "GET" && !path.starts_with("/api/") => {
                if let Some((mime, asset)) = web.and_then(|bundle| bundle.get(&path)) {
                    content_type = mime;
                    (200, asset)
                } else {
                    service::error(404, "asset_unknown")
                }
            }
            Ok(transport::Incoming::Http((method, path, body))) => match session.try_lock() {
                Ok(mut s) => s.route(&method, &path, &body),
                Err(_) => service::error(503, "session_unavailable"),
            },
            Err(stkcraft_compute_https::Error::Limit) => service::error(413, "request_limit"),
            Err(_) => service::error(400, "invalid_request"),
        };
        // Advertise the opt-in channel separately from the strict v1 JSON.
        let protocol = events::SUBPROTOCOL;
        // Release the engine before writing to a possibly slow reader.
        write!(
            tls,
            "HTTP/1.1 {status} STKCraft\r\nConnection: close\r\nX-STKCraft-Protocol: 1\r\nX-STKCraft-Events: {protocol}\r\nContent-Type: {content_type}\r\nContent-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; connect-src 'self' wss://{host}; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\n\r\n",
            data.len()
        )?;
        tls.write_all(&data)?;
        tls.flush()?;
        tls.conn.send_close_notify();
        tls.flush()?;
        Ok(())
    })();
    function_result(
        "server::serve_one",
        || json!({"input":{"mutual_tls":true,"web_enabled":web.is_some()},"output":{"sent":result.is_ok()},"error":result.is_err()}),
    );
    result
}

fn listen(args: &Args, engine: &mut Engine, log: Option<Diagnostics>) -> Result<()> {
    let result = (|| {
        let addr = args.bind.ip();
        ensure!(
            addr.is_loopback()
                || match addr {
                    IpAddr::V4(v) => v.is_private(),
                    IpAddr::V6(v) => v.is_unique_local(),
                },
            "bind a loopback or private address"
        );
        let web = args.web_dir.as_deref().map(web::Bundle::load).transpose()?;
        let identity = identity(args).map_err(|_| anyhow::anyhow!("invalid TLS configuration"))?;
        prepare(engine, args)?;
        let session = Mutex::new(Service::new(engine)?);
        let subscriptions = [Mutex::new(()), Mutex::new(())];
        let socket = TcpListener::bind(args.bind)?;
        function_result(
            "server::listen",
            || json!({"input":{"loopback":addr.is_loopback(),"web_enabled":web.is_some(),"max_connections":8,"max_subscriptions":2},"output":{"bound":true}}),
        );
        writeln!(std::io::stdout().lock(), "https://{}", socket.local_addr()?)?;
        std::thread::scope(|scope| {
            let mut workers: Vec<std::thread::ScopedJoinHandle<'_, ()>> = Vec::new();
            for stream in socket.incoming() {
                let Ok(stream) = stream else { continue };
                while let Some(pos) = workers.iter().position(|w| w.is_finished()) {
                    let _ = workers.swap_remove(pos).join();
                }
                if workers.len() >= 8 {
                    continue;
                }
                let leases = &subscriptions;
                let (server, service, log, bundle) = (&identity, &session, log.clone(), web.as_ref());
                if let Ok(worker) = std::thread::Builder::new().name("compute-https".into()).spawn_scoped(scope, move || {
                    let _scope = log.map(|d| stkcraft_trace::install(Arc::new(d)));
                    let _ = serve_one(stream, server, service, bundle, leases);
                }) {
                    workers.push(worker)
                }
            }
            for worker in workers {
                let _ = worker.join();
            }
        });
        Ok(())
    })();
    function_result(
        "server::listen",
        || json!({"input":{"loopback":args.bind.ip().is_loopback(),"max_connections":8,"max_subscriptions":2},"output":{"stopped":true},"error":result.is_err()}),
    );
    result
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut engine = Engine::new();
    let log = Diagnostics::default_directory().and_then(|p| Diagnostics::open_with_debug(&p, args.debug_log)).ok();
    if let Some(d) = &log {
        engine.set_diagnostics(d.clone());
    }
    let _scope = engine.debug_trace_scope();
    function_result("server::main", || json!({"input":{"debug":args.debug_log},"output":{"log_available":log.is_some()}}));
    let result = listen(&args, &mut engine, log);
    function_result("server::main", || json!({"input":{"debug":args.debug_log},"output":{"finished":true},"error":result.is_err()}));
    result
}
