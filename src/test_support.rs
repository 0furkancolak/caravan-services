use std::net::{Ipv4Addr, TcpListener};
use std::thread;
use std::time::{Duration, Instant};

use crate::readiness::accepts_connections;

/// How the standard library begins the text of an exit status.
pub const EXIT: &str = if cfg!(windows) { "exit code" } else { "exit status" };
const CLOSING_LIMIT: Duration = Duration::from_secs(10);

/// A port that was free a moment ago.
pub fn closed_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    wait_until_closed(port);
    port
}

/// While another test starts a process, that process holds a copy of the listener until its
/// `exec`, so a port may stay open a little longer than its listener.
pub fn wait_until_closed(port: u16) {
    let deadline = Instant::now() + CLOSING_LIMIT;
    while accepts_connections(port) {
        assert!(Instant::now() < deadline, "port {port} is still open");
        thread::sleep(Duration::from_millis(1));
    }
}

/// The shell of Git for Windows sees the request to stop as Ctrl+C.
pub fn with_stop_signal(command: &str) -> String {
    if cfg!(windows) { command.replace("TERM", "INT") } else { command.to_string() }
}
