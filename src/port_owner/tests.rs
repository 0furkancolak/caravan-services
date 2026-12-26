use std::net::{Ipv4Addr, TcpListener};

use super::*;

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
    // The question itself is asked too, which fails quietly where lsof does not exist. Port 0 never has an owner.
    assert_eq!(lsof::find(0), None);
}

#[test]
fn reads_the_answer_of_netstat() {
    let answer = "\r\nAktive Verbindungen\r\n\r\n  Proto  Lokale Adresse         Remoteadresse          Status           PID\r\n  \
        TCP    127.0.0.1:5432         127.0.0.1:50100        HERGESTELLT     700\r\n  \
        TCP    127.0.0.1:15432        0.0.0.0:0              ABHÖREN         11\r\n  \
        TCP    [::1]:5432             [::]:0                 ABHÖREN         812\r\n";
    assert_eq!(netstat::listener(answer, 5432), Some(812));
    assert_eq!(netstat::listener(answer, 432), None);
    assert_eq!(
        netstat::program_name("\"postgres.exe\",\"812\",\"Console\",\"1\",\"9,000 K\"\r\n"),
        Some("postgres.exe".into())
    );
    assert_eq!(netstat::program_name("INFO: No tasks are running which match the criteria.\r\n"), None);
    assert_eq!(netstat::find(0), None);
}
