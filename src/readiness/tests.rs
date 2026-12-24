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
