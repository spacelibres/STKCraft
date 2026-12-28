#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use std::io::Read;

#[test]
fn response_framing_and_decoding_are_bounded() {
    let prefix = "HTTP/1.1 200 OK\r\nX-STKCraft-Protocol: 1\r\nContent-Type: application/json\r\n";
    let ok = format!("{prefix}Content-Length: 2\r\n\r\n{{}}");
    assert_eq!(transport::response(ok.as_bytes()).unwrap(), (200, b"{}".to_vec(), false));
    let advertised = ok.replace("Content-Length", "X-STKCraft-Events: stkcraft.events.v1\r\nContent-Length");
    assert!(transport::response(advertised.as_bytes()).unwrap().2);
    assert!(!transport::response(advertised.replace("events.v1", "events.v2").as_bytes()).unwrap().2);
    let duplicate = advertised.replace("Content-Length", "X-STKCraft-Events: stkcraft.events.v1\r\nContent-Length");
    assert!(!transport::response(duplicate.as_bytes()).unwrap().2);
    for invalid in [
        ok.replace("application/json", "text/html"),
        ok.replace("HTTP/1.1", "HTTP/1.0"),
        ok.replace("Protocol: 1", "Protocol: 2"),
        ok.replace("Length: 2", "Length: 33554433"),
        ok.replace("Length: 2", "Length: 3"),
        ok.replace("Length: 2", "Length: 2\r\nContent-Length: 2"),
    ] {
        assert!(transport::response(invalid.as_bytes()).is_err());
    }
    let text = "\n".repeat(3000);
    assert!(matches!(transport::encode(&text, 6001), Err(Error::Limit)));
    assert_eq!(transport::encode(&text, 6002).unwrap().len(), 6002);
    assert!(matches!(transport::encode(&text, 0), Err(Error::Limit)));
}

#[test]
#[allow(clippy::disallowed_methods)]
fn connection_deadline_applies_to_both_directions() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    let mut stream = transport::Deadline { stream, started: Instant::now() };
    peer.write_all(b"x").unwrap();
    stream.read_exact(&mut [0; 1]).unwrap();
    stream.write_all(b"y").unwrap();
    stream.flush().unwrap();
    stream.started = stream.started.checked_sub(Duration::from_secs(31)).unwrap();
    assert_eq!(stream.read(&mut [0; 1]).unwrap_err().kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(stream.write(b"z").unwrap_err().kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn invalid_credentials_fail_locally_and_debug_records_are_bounded() {
    use std::sync::Mutex;
    #[derive(Default)]
    struct Capture(Mutex<Vec<(&'static str, serde_json::Value)>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, name: &'static str, data: serde_json::Value) {
            self.0.lock().unwrap().push((name, data))
        }
    }
    let sink = Arc::new(Capture::default());
    let _scope = stkcraft_trace::install(sink.clone());
    let addr = "127.0.0.1:1".parse().unwrap();
    assert!(matches!(HttpsClient::connect(addr, b"invalid-private-material", &[], &[]), Err(Error::Tls)));
    assert!(matches!(HttpsClient::connect(addr, &[], &[], &vec![0; 65537]), Err(Error::Limit)));
    let data = json!({"private":"invalid-private-material"});
    assert!(validate_params(&data).is_ok());
    assert!(transport::encode(&data, 200).is_ok());
    assert!(transport::encode(&data, 10).is_err());
    let entries = sink.0.lock().unwrap();
    assert!(entries.iter().any(|(_, v)| v["function"] == "https::HttpsClient::connect" && v["error"] == true));
    assert!(entries.iter().any(|(_, v)| v["function"] == "https::encode" && v["error"] == false));
    assert!(entries.iter().any(|(_, v)| v["function"] == "https::encode" && v["error"] == true));
    assert!(!format!("{entries:?}").contains("invalid-private-material"));
}
