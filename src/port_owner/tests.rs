use std::net::{Ipv4Addr, TcpListener};

use super::*;

#[path = "lsof.rs"]
mod lsof;

#[test]
fn names_this_process_as_the_owner_of_its_port() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let owner = find(listener.local_addr().unwrap().port()).unwrap();
    assert_eq!(owner.process_id, std::process::id());
    assert!(!owner.name.is_empty());
}

#[test]
fn reads_the_answer_of_lsof() {
    let owner = lsof::parse("p812\ncpostgres\nf7\n").unwrap();
    assert_eq!(owner.to_string(), "postgres (process 812)");
    assert_eq!(lsof::parse(""), None);
    // The question itself is asked too, where lsof exists. Port 0 never has an owner.
    assert_eq!(lsof::find(0), None);
}
