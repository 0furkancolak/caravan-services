use std::net::TcpListener;

use super::*;

#[test]
fn follows_the_listener() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(accepts_connections(port));
    drop(listener);
    assert!(!accepts_connections(port));
}

fn endpoint(url: &str) -> HttpEndpoint {
    HttpEndpoint::parse(url).unwrap_or_else(|| panic!("{url} should be accepted"))
}

/// Answers one connection with the given bytes and returns the request line it got.
fn check_against(response: &'static [u8]) -> (bool, String) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let count = stream.read(&mut request).unwrap();
        stream.write_all(response).unwrap();
        String::from_utf8_lossy(&request[..count]).lines().next().unwrap_or_default().to_string()
    });
    let passes = answers_with_success(&endpoint(&format!("http://localhost:{port}/health?full=1")));
    (passes, server.join().unwrap())
}

#[test]
fn reads_local_http_addresses() {
    let root = endpoint("http://localhost");
    assert_eq!((root.port, root.path.as_str()), (80, "/"));
    let health = endpoint("http://127.0.0.1:8080/health");
    assert_eq!((health.port, health.path.as_str()), (8080, "/health"));
    assert_eq!(endpoint("http://[::1]:9?a=b").path, "/?a=b");
}

#[test]
fn rejects_other_addresses() {
    for url in [
        "https://localhost/",
        "localhost:80",
        "http://example.com/",
        "http://localhost.example.com/",
        "http://user@localhost/",
        "http://localhost:0/",
        "http://localhost:99999/",
        "http://localhost/a b",
        "http://localhost/\r\nX: y",
    ] {
        assert_eq!(HttpEndpoint::parse(url), None, "{url}");
    }
}

#[test]
fn accepts_only_successful_http_answers() {
    let (passes, request) = check_against(b"HTTP/1.1 204 No Content\r\n\r\n");
    assert!(passes);
    assert_eq!(request, "GET /health?full=1 HTTP/1.1");
    assert!(check_against(b"HTTP/1.0 302 Found\r\n\r\n").0);
    assert!(!check_against(b"HTTP/1.1 503 Service Unavailable\r\n\r\n").0);
    assert!(!check_against(b"SSH-2.0-OpenSSH_9.6\r\n").0);
    assert!(!check_against(b"").0);
}

#[test]
fn a_probe_becomes_ready_when_the_listener_appears() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let probe = ReadinessProbe::start(ReadyCheck::Port(port)).unwrap();
    assert!(!probe.is_ready());
    let _listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    let give_up_at = std::time::Instant::now() + Duration::from_secs(10);
    while !probe.is_ready() {
        assert!(std::time::Instant::now() < give_up_at);
        thread::sleep(Duration::from_millis(10));
    }
}
