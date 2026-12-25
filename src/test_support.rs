use std::net::{Ipv4Addr, TcpListener};
use std::thread;
use std::time::Duration;

use crate::readiness::accepts_connections;

/// A port that was free a moment ago. While another test starts a process, that process holds
/// a copy of the listener until its `exec`, so the port may stay open a little longer.
pub fn closed_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    while accepts_connections(port) {
        thread::sleep(Duration::from_millis(1));
    }
    port
}
