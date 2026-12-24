use std::collections::BTreeMap;
use std::net::{Ipv4Addr, TcpListener};

use super::*;

const TEST_TIMEOUT: Duration = Duration::from_secs(20);

fn spec(name: &str, command: &str, depends_on: &[&str]) -> ServiceSpec {
    ServiceSpec {
        name: name.to_string(),
        command: command.to_string(),
        directory: std::env::temp_dir(),
        environment: BTreeMap::new(),
        depends_on: depends_on.iter().map(|name| name.to_string()).collect(),
        ready_port: None,
        ready_timeout: Duration::from_secs(1),
        stop_timeout: Duration::from_secs(2),
    }
}

fn listener_on_free_port() -> (TcpListener, u16) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// Ticks until the condition holds and returns the text of every entry on the way.
fn tick_until(supervisor: &mut Supervisor, condition: impl Fn(&Supervisor) -> bool) -> Vec<String> {
    let started = Instant::now();
    let mut texts = Vec::new();
    while started.elapsed() < TEST_TIMEOUT {
        texts.extend(supervisor.tick(Instant::now()).into_iter().map(|entry| entry.text));
        if condition(supervisor) {
            return texts;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("condition not reached, log: {texts:?}");
}

fn state(supervisor: &Supervisor, index: usize) -> &ServiceState {
    supervisor.services()[index].state()
}

fn process_id(supervisor: &Supervisor, index: usize) -> Option<u32> {
    supervisor.services[index].process.as_ref().map(ServiceProcess::id)
}

#[test]
fn waits_for_the_port_before_starting_dependents() {
    let (listener, port) = listener_on_free_port();
    drop(listener);
    let mut db = spec("db", "sleep 600", &[]);
    db.ready_port = Some(port);
    db.ready_timeout = TEST_TIMEOUT;
    let mut supervisor = Supervisor::new(vec![db, spec("api", "sleep 600", &["db"])]);

    supervisor.tick(Instant::now());
    supervisor.tick(Instant::now());
    assert!(matches!(state(&supervisor, 0), ServiceState::Starting { .. }));
    assert_eq!(state(&supervisor, 1), &ServiceState::Waiting);

    let _listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    tick_until(&mut supervisor, |supervisor| state(supervisor, 1) == &ServiceState::Running);
    supervisor.shut_down_and_wait();
}

#[test]
fn a_service_that_never_opens_its_port_fails_and_is_stopped() {
    let (listener, port) = listener_on_free_port();
    drop(listener);
    let mut db = spec("db", "sleep 600", &[]);
    db.ready_port = Some(port);
    let mut supervisor = Supervisor::new(vec![db, spec("api", "sleep 600", &["db"])]);

    tick_until(&mut supervisor, Supervisor::has_failed_service);
    assert!(supervisor.is_idle());
    assert!(supervisor.failures()[0].contains("was not ready within 1 s"));
    assert_eq!(state(&supervisor, 1), &ServiceState::Waiting);
}

#[test]
fn a_port_used_by_another_program_is_a_failure() {
    let (_listener, port) = listener_on_free_port();
    let mut db = spec("db", "sleep 600", &[]);
    db.ready_port = Some(port);
    let mut supervisor = Supervisor::new(vec![db]);
    supervisor.tick(Instant::now());
    assert_eq!(state(&supervisor, 0), &ServiceState::Failed(format!("port {port} is already in use")));
    assert!(supervisor.is_idle());
}

#[test]
fn a_missing_directory_is_a_failure() {
    let mut service = spec("a", "true", &[]);
    service.directory = "/no/such/directory".into();
    let mut supervisor = Supervisor::new(vec![service]);
    supervisor.tick(Instant::now());
    assert!(supervisor.failures()[0].contains("could not start"));
}

#[test]
fn restart_replaces_only_the_chosen_process() {
    let mut supervisor =
        Supervisor::new(vec![spec("db", "sleep 600", &[]), spec("api", "sleep 600", &["db"])]);
    supervisor.tick(Instant::now());
    let (first_db, first_api) = (process_id(&supervisor, 0), process_id(&supervisor, 1));

    supervisor.restart(0, Instant::now());
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopping(AfterStop::Restart));
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Running);

    assert_ne!(process_id(&supervisor, 0), first_db);
    assert_eq!(process_id(&supervisor, 1), first_api);
    supervisor.shut_down_and_wait();
    assert!(supervisor.failures().is_empty());
}

#[test]
fn a_failed_service_can_be_restarted() {
    let mut supervisor = Supervisor::new(vec![spec("a", "exit 4", &[])]);
    tick_until(&mut supervisor, Supervisor::has_failed_service);
    supervisor.restart(0, Instant::now());
    assert!(!supervisor.has_failed_service());
    tick_until(&mut supervisor, Supervisor::has_failed_service);
}

#[test]
fn shutdown_stops_dependents_first() {
    let command =
        |name: &str| format!("trap 'echo {name} ends; exit 0' TERM; echo up; while :; do sleep 0.1; done");
    let mut supervisor =
        Supervisor::new(vec![spec("db", &command("db"), &[]), spec("api", &command("api"), &["db"])]);
    let mut up_count = 0;
    while up_count < 2 {
        up_count += supervisor.tick(Instant::now()).iter().filter(|entry| entry.text == "up").count();
        thread::sleep(Duration::from_millis(10));
    }

    supervisor.begin_shutdown();
    let mut texts = tick_until(&mut supervisor, Supervisor::is_idle);
    // Some shells add a line of their own about the killed `sleep`.
    texts.retain(|text| text.ends_with("ends") || text == "stopped");
    assert_eq!(texts, ["api ends", "stopped", "db ends", "stopped"]);
}

#[test]
fn shutdown_during_a_restart_does_not_start_the_service_again() {
    let mut supervisor = Supervisor::new(vec![spec("a", "sleep 600", &[])]);
    supervisor.tick(Instant::now());
    supervisor.restart(0, Instant::now());
    supervisor.shut_down_and_wait();
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);
}

#[test]
fn a_second_stop_request_kills_at_once() {
    let mut service = spec("a", "trap '' TERM; echo up; while :; do sleep 0.1; done", &[]);
    service.stop_timeout = Duration::from_secs(3600);
    let mut supervisor = Supervisor::new(vec![service]);
    while !supervisor.tick(Instant::now()).iter().any(|entry| entry.text == "up") {
        thread::sleep(Duration::from_millis(10));
    }
    supervisor.stop_or_kill(Instant::now());
    supervisor.tick(Instant::now());
    supervisor.stop_or_kill(Instant::now());
    tick_until(&mut supervisor, Supervisor::is_idle);
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);
}

#[test]
fn a_restart_during_a_failure_stop_starts_the_service_again() {
    let (listener, port) = listener_on_free_port();
    drop(listener);
    let mut db = spec("db", "trap '' TERM; while :; do sleep 0.1; done", &[]);
    db.ready_port = Some(port);
    let mut supervisor = Supervisor::new(vec![db]);
    tick_until(&mut supervisor, |supervisor| {
        matches!(state(supervisor, 0), ServiceState::Stopping(AfterStop::Fail(_)))
    });
    supervisor.restart(0, Instant::now());
    tick_until(&mut supervisor, |supervisor| matches!(state(supervisor, 0), ServiceState::Starting { .. }));
    supervisor.kill_all(Instant::now());
    supervisor.shut_down_and_wait();
}

#[test]
fn a_service_whose_main_process_ended_never_becomes_ready() {
    let (listener, port) = listener_on_free_port();
    drop(listener);
    // The child ignores the stop request, so the group outlives the main process for a while.
    let mut db = spec("db", "(trap '' TERM; echo up; while :; do sleep 0.1; done) & sleep 0.5; exit 0", &[]);
    db.ready_port = Some(port);
    db.ready_timeout = TEST_TIMEOUT;
    let mut supervisor = Supervisor::new(vec![db, spec("api", "sleep 600", &["db"])]);
    tick_until(&mut supervisor, |supervisor| supervisor.services[0].is_ending());

    let _listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    tick_until(&mut supervisor, Supervisor::has_failed_service);
    assert!(supervisor.failures()[0].contains("ended before port"));
    assert_eq!(state(&supervisor, 1), &ServiceState::Waiting);
}

#[test]
fn a_waiting_service_names_the_missing_dependencies() {
    let (listener, db_port) = listener_on_free_port();
    let (cache_listener, cache_port) = listener_on_free_port();
    drop((listener, cache_listener));
    let waiting_on_port = |name, port| {
        let mut service = spec(name, "sleep 600", &[]);
        service.ready_port = Some(port);
        service.ready_timeout = TEST_TIMEOUT;
        service
    };
    let mut supervisor = Supervisor::new(vec![
        waiting_on_port("cache", cache_port),
        waiting_on_port("db", db_port),
        spec("api", "sleep 600", &["db", "cache"]),
    ]);
    let waits = |texts: Vec<String>| -> Vec<String> {
        texts.into_iter().filter(|text| text.starts_with("waiting")).collect()
    };
    let first = tick_until(&mut supervisor, |_| true);
    assert_eq!(waits(first), ["waiting for db, cache"]);

    let _db = TcpListener::bind((Ipv4Addr::LOCALHOST, db_port)).unwrap();
    let second = tick_until(&mut supervisor, |supervisor| state(supervisor, 1) == &ServiceState::Running);
    assert_eq!(waits(second), ["waiting for cache"]);
    supervisor.shut_down_and_wait();
}
