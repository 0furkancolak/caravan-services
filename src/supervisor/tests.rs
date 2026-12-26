use std::collections::BTreeMap;
use std::net::{Ipv4Addr, TcpListener};

use super::*;
use crate::readiness::ReadyCheck;
use crate::test_support::{EXIT, closed_port};

const TEST_TIMEOUT: Duration = Duration::from_secs(20);

fn spec(name: &str, command: &str, depends_on: &[&str]) -> ServiceSpec {
    ServiceSpec {
        name: name.to_string(),
        command: command.to_string(),
        directory: std::env::temp_dir(),
        environment: BTreeMap::new(),
        depends_on: depends_on.iter().map(|name| name.to_string()).collect(),
        ready: ReadyWhen::Started,
        ready_timeout: Duration::from_secs(1),
        stop_timeout: Duration::from_secs(2),
        restart: RestartPolicy::Never,
        groups: Vec::new(),
        health_interval: None,
        watch: Vec::new(),
        url: None,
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
    let port = closed_port();
    let mut db = spec("db", "sleep 600", &[]);
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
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
    let port = closed_port();
    let mut db = spec("db", "sleep 600", &[]);
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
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
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
    let mut supervisor = Supervisor::new(vec![db]);
    supervisor.tick(Instant::now());
    let problem = supervisor.failures().remove(0);
    // The test itself holds the port.
    let owner = format!("(process {})", std::process::id());
    assert!(problem.contains(&format!("port {port} is already in use by ")), "{problem}");
    assert!(problem.ends_with(&owner), "{problem}");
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

    supervisor.restart(ServiceId(0), Instant::now());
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
    supervisor.restart(ServiceId(0), Instant::now());
    assert!(!supervisor.has_failed_service());
    tick_until(&mut supervisor, Supervisor::has_failed_service);
}

/// `tests/windows.rs` does it with programs that notice Ctrl+C.
#[cfg(unix)]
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
    supervisor.restart(ServiceId(0), Instant::now());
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
    let port = closed_port();
    let mut db = spec("db", "trap '' TERM; while :; do sleep 0.1; done", &[]);
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
    let mut supervisor = Supervisor::new(vec![db]);
    tick_until(&mut supervisor, |supervisor| {
        matches!(state(supervisor, 0), ServiceState::Stopping(AfterStop::Fail(_)))
    });
    supervisor.restart(ServiceId(0), Instant::now());
    tick_until(&mut supervisor, |supervisor| matches!(state(supervisor, 0), ServiceState::Starting { .. }));
    supervisor.kill_all(Instant::now());
    supervisor.shut_down_and_wait();
}

#[test]
fn a_service_whose_main_process_ended_never_becomes_ready() {
    let port = closed_port();
    // The child ignores the stop request, so the group outlives the main process for a while.
    let mut db = spec("db", "(trap '' TERM; echo up; while :; do sleep 0.1; done) & sleep 0.5; exit 0", &[]);
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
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
    let (db_port, cache_port) = (closed_port(), closed_port());
    let waiting_on_port = |name, port| {
        let mut service = spec(name, "sleep 600", &[]);
        service.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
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

fn failing_service_with_retries() -> Supervisor {
    let mut service = spec("a", "exit 3", &[]);
    service.restart = RestartPolicy::OnFailure;
    Supervisor::new(vec![service])
}

fn retry_at(supervisor: &Supervisor) -> Option<Instant> {
    match state(supervisor, 0) {
        ServiceState::Retrying { at, .. } => Some(*at),
        _ => None,
    }
}

/// Moves a pretended clock to the next retry, so that the test does not wait for it.
fn run_until_it_gives_up(supervisor: &mut Supervisor) -> Vec<u64> {
    let mut now = Instant::now();
    let mut delays = Vec::new();
    let give_up_at = Instant::now() + TEST_TIMEOUT;
    while !supervisor.has_failed_service() {
        assert!(Instant::now() < give_up_at);
        supervisor.tick(now);
        if let Some(at) = retry_at(supervisor) {
            delays.push((at - now).as_secs());
            now = at;
        }
        thread::sleep(Duration::from_millis(5));
    }
    delays
}

#[test]
fn automatic_restarts_slow_down_and_end() {
    let mut supervisor = failing_service_with_retries();
    let delays = run_until_it_gives_up(&mut supervisor);
    assert_eq!(delays, [1, 2, 4, 8, 16, 30, 30, 30, 30, 30]);
    assert!(supervisor.failures()[0].contains("gave up after 10 restarts"));
}

#[test]
fn a_long_healthy_run_starts_a_new_series_of_restarts() {
    let mut backoff = Backoff::default();
    backoff.next_delay(None);
    backoff.next_delay(Some(Duration::from_secs(59)));
    assert_eq!(backoff.attempts(), 2);
    assert_eq!(backoff.next_delay(Some(Duration::from_secs(60))), Some(Duration::from_secs(1)));
}

#[test]
fn a_service_waiting_for_its_restart_is_not_idle_and_can_be_stopped() {
    let mut supervisor = failing_service_with_retries();
    tick_until(&mut supervisor, |supervisor| retry_at(supervisor).is_some());
    assert!(!supervisor.is_idle());
    supervisor.stop(ServiceId(0), Instant::now());
    supervisor.tick(Instant::now() + Duration::from_secs(3600));
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);
    assert!(supervisor.is_idle());
}

#[test]
fn a_service_stopped_by_hand_is_not_restarted() {
    let mut service = spec("a", "trap 'exit 9' TERM; echo up; while :; do sleep 0.1; done", &[]);
    service.restart = RestartPolicy::OnFailure;
    let mut supervisor = Supervisor::new(vec![service]);
    while !supervisor.tick(Instant::now()).iter().any(|entry| entry.text == "up") {
        thread::sleep(Duration::from_millis(10));
    }
    supervisor.stop(ServiceId(0), Instant::now());
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Stopped);
    supervisor.tick(Instant::now() + Duration::from_secs(3600));
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);

    supervisor.start(ServiceId(0), Instant::now());
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Running);
    supervisor.shut_down_and_wait();
}

#[test]
fn a_missing_program_is_named_as_the_reason() {
    let mut supervisor = Supervisor::new(vec![spec("a", "surely-not-installed --token s3cret", &[])]);
    tick_until(&mut supervisor, Supervisor::has_failed_service);
    let expected = format!("a: {EXIT}: 127, a program in the command was not found");
    assert_eq!(supervisor.failures(), [expected]);
}

#[test]
fn a_shutdown_ends_the_wait_for_a_restart() {
    let mut supervisor = failing_service_with_retries();
    tick_until(&mut supervisor, |supervisor| retry_at(supervisor).is_some());
    supervisor.shut_down_and_wait();
    assert_eq!(supervisor.failures(), [format!("a: {EXIT}: 3")]);
}

#[test]
fn dependents_wait_for_the_successful_end_of_a_task() {
    let mut migration = spec("migrate", "echo working; sleep 0.3; echo migrated", &[]);
    migration.ready = ReadyWhen::Finished;
    let mut supervisor = Supervisor::new(vec![migration, spec("api", "echo up; sleep 600", &["migrate"])]);
    let is_up = |supervisor: &Supervisor| state(supervisor, 1) == &ServiceState::Running;
    let texts = tick_until(&mut supervisor, is_up);
    let position = |text: &str| texts.iter().position(|entry| entry.starts_with(text)).unwrap();
    assert!(position("waiting for migrate") < position("migrated"));
    assert_eq!(state(&supervisor, 0), &ServiceState::Exited);
    supervisor.shut_down_and_wait();
}

#[test]
fn a_failed_task_holds_its_dependents_back() {
    let mut migration = spec("migrate", "exit 1", &[]);
    migration.ready = ReadyWhen::Finished;
    let mut supervisor = Supervisor::new(vec![migration, spec("api", "sleep 600", &["migrate"])]);
    tick_until(&mut supervisor, Supervisor::has_failed_service);
    assert_eq!(state(&supervisor, 1), &ServiceState::Waiting);
    assert!(supervisor.is_idle());
}

#[test]
fn a_reloaded_service_may_take_over_the_port_of_another() {
    let port = closed_port();
    // The listener belongs to the test, but it stands for the service that is still stopping.
    let slow = spec("old", "trap 'sleep 0.5; exit 0' TERM; echo up; while :; do sleep 0.1; done", &[]);
    let mut supervisor = Supervisor::new(vec![slow]);
    while !supervisor.tick(Instant::now()).iter().any(|entry| entry.text == "up") {
        thread::sleep(Duration::from_millis(10));
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    let mut new = spec("new", "sleep 600", &[]);
    new.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
    supervisor.reload(vec![new], Instant::now());
    supervisor.tick(Instant::now());
    drop(listener);
    let is_starting = |supervisor: &Supervisor| {
        let mut services = supervisor.services().iter();
        services.any(|service| service.name() == "new" && service.process.is_some())
    };
    let texts = tick_until(&mut supervisor, is_starting);
    assert!(!texts.iter().any(|text| text.contains("already in use")), "{texts:?}");
    supervisor.shut_down_and_wait();
}

#[cfg(feature = "gui")]
#[test]
fn stop_all_keeps_the_order_and_start_all_brings_the_services_back() {
    let mut job = spec("job", "true", &[]);
    job.ready = ReadyWhen::Finished;
    let mut supervisor = Supervisor::new(vec![
        job,
        spec("db", "sleep 600", &["job"]),
        spec("api", "sleep 600", &["db"]),
        spec("late", "sleep 600", &["missing"]),
    ]);
    tick_until(&mut supervisor, |supervisor| state(supervisor, 2) == &ServiceState::Running);
    let first_id = process_id(&supervisor, 1);

    supervisor.stop_all();
    let api = supervisor.services()[2].id();
    supervisor.restart(api, Instant::now());
    let texts = tick_until(&mut supervisor, |supervisor| supervisor.takes_orders());
    assert_eq!(texts, ["stopped", "stopped"]);
    assert!(!supervisor.is_shutting_down());
    assert_eq!(state(&supervisor, 0), &ServiceState::Exited);
    for index in 1..4 {
        assert_eq!(state(&supervisor, index), &ServiceState::Stopped);
    }

    supervisor.start_all(Instant::now());
    tick_until(&mut supervisor, |supervisor| state(supervisor, 2) == &ServiceState::Running);
    assert_eq!(state(&supervisor, 0), &ServiceState::Exited);
    assert_ne!(process_id(&supervisor, 1), first_id);
    assert_eq!(supervisor.services()[1].restart_count(), 1);
    assert_eq!(supervisor.services()[0].restart_count(), 0);
    supervisor.shut_down_and_wait();
}

#[cfg(feature = "gui")]
#[test]
fn stop_all_waits_for_dependents_before_their_dependency() {
    let mut supervisor = Supervisor::new(vec![
        spec("db", "sleep 600", &[]),
        spec("api", "trap 'sleep 0.3; exit' TERM; echo up; while true; do sleep 0.05; done", &["db"]),
    ]);
    let mut texts = Vec::new();
    while !texts.contains(&"up".to_string()) {
        texts.extend(tick_until(&mut supervisor, |_| true));
    }
    supervisor.stop_all();
    tick_until(&mut supervisor, |supervisor| matches!(state(supervisor, 1), ServiceState::Stopping(_)));
    assert_eq!(state(&supervisor, 0), &ServiceState::Running);
    tick_until(&mut supervisor, |supervisor| supervisor.takes_orders());
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);
}

/// Runs `db`, whose port the test itself opens, and returns it with the listener.
fn service_with_health_check(restart: RestartPolicy) -> (Supervisor, TcpListener) {
    let port = closed_port();
    let mut db = spec("db", "sleep 600", &[]);
    db.ready = ReadyWhen::Passes(ReadyCheck::Port(port));
    db.ready_timeout = TEST_TIMEOUT;
    db.health_interval = Some(Duration::from_millis(50));
    db.restart = restart;
    let mut supervisor = Supervisor::new(vec![db]);
    supervisor.tick(Instant::now());
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Running);
    (supervisor, listener)
}

#[test]
fn a_service_that_stops_answering_is_marked_until_it_answers_again() {
    let (mut supervisor, listener) = service_with_health_check(RestartPolicy::Never);
    let address = listener.local_addr().unwrap();
    let first = process_id(&supervisor, 0);
    drop(listener);
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Degraded);
    let _listener = TcpListener::bind(address).unwrap();
    let texts = tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Running);
    assert!(texts.contains(&"healthy again".to_string()), "{texts:?}");
    assert_eq!(process_id(&supervisor, 0), first);
    supervisor.shut_down_and_wait();
}

#[test]
fn a_service_that_stops_answering_restarts_if_it_may() {
    let (mut supervisor, listener) = service_with_health_check(RestartPolicy::OnFailure);
    drop(listener);
    let is_retrying = |supervisor: &Supervisor| matches!(state(supervisor, 0), ServiceState::Retrying { .. });
    let texts = tick_until(&mut supervisor, is_retrying);
    assert!(texts.iter().any(|text| text.contains("no longer answers")), "{texts:?}");
    assert_eq!(process_id(&supervisor, 0), None);
    supervisor.shut_down_and_wait();
}

#[test]
fn a_changed_file_restarts_the_service_but_not_when_it_was_stopped() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("main.py");
    std::fs::write(&file, "one").unwrap();
    let mut service = spec("a", "sleep 600", &[]);
    service.watch = vec![directory.path().to_path_buf()];
    let mut supervisor = Supervisor::new(vec![service]);
    supervisor.tick(Instant::now());
    let first = process_id(&supervisor, 0);
    // The watcher may still be taking its first look, so the file changes until it is noticed.
    let mut size = 1;
    while process_id(&supervisor, 0) == first {
        size += 1;
        std::fs::write(&file, "x".repeat(size)).unwrap();
        let until = Instant::now() + Duration::from_millis(1300);
        tick_until(&mut supervisor, |_| Instant::now() > until);
        assert!(size < 10, "no change was noticed");
    }

    supervisor.stop(ServiceId(0), Instant::now());
    tick_until(&mut supervisor, |supervisor| state(supervisor, 0) == &ServiceState::Stopped);
    std::fs::write(&file, "a last change").unwrap();
    let until = Instant::now() + Duration::from_millis(1500);
    tick_until(&mut supervisor, |_| Instant::now() > until);
    assert_eq!(state(&supervisor, 0), &ServiceState::Stopped);
}

#[test]
fn a_restart_with_dependents_goes_through_the_order_of_a_shutdown() {
    let slow_to_stop = "trap 'sleep 0.3; exit 0' TERM; sleep 600 & wait";
    let mut supervisor = Supervisor::new(vec![
        spec("other", "sleep 600", &[]),
        spec("db", "sleep 600", &[]),
        spec("api", "sleep 600", &["db"]),
        spec("jobs", slow_to_stop, &["db"]),
        spec("web", "sleep 600", &["api"]),
    ]);
    supervisor.tick(Instant::now());
    supervisor.tick(Instant::now());
    supervisor.tick(Instant::now());
    let first: Vec<_> = (0..5).map(|index| process_id(&supervisor, index)).collect();
    assert!(first.iter().all(Option::is_some));

    supervisor.restart_with_dependents(ServiceId(1), Instant::now());
    assert_eq!(state(&supervisor, 1), &ServiceState::Running, "db waits for its dependents");
    assert_eq!(state(&supervisor, 4), &ServiceState::Stopping(AfterStop::Restart));
    let entries = {
        let started = Instant::now();
        let mut entries: Vec<(String, String)> = Vec::new();
        while entries.iter().filter(|(_, text)| text.starts_with("started")).count() < 4 {
            assert!(started.elapsed() < TEST_TIMEOUT, "{entries:?}");
            let new = supervisor.tick(Instant::now());
            entries.extend(new.into_iter().map(|entry| (entry.name.to_string(), entry.text)));
            thread::sleep(Duration::from_millis(5));
        }
        entries
    };
    let position = |name: &str, text: &str| {
        entries.iter().position(|(entry, note)| entry == name && note.starts_with(text)).unwrap()
    };
    assert!(position("db", "restarting") > position("jobs", "restarting"));
    for dependent in ["api", "jobs", "web"] {
        assert!(position("db", "started") < position(dependent, "started"), "{entries:?}");
    }
    let second: Vec<_> = (0..5).map(|index| process_id(&supervisor, index)).collect();
    assert_eq!(second[0], first[0], "other does not depend on db");
    assert!((1..5).all(|index| second[index] != first[index] && second[index].is_some()));
    supervisor.shut_down_and_wait();
    assert!(supervisor.is_idle());
}

/// `db` <- `migrate`, a finished task <- `api`, and `site`, which only needs `db`.
fn chain_through_a_task() -> Supervisor {
    let mut migrate = spec("migrate", "true", &["db"]);
    migrate.ready = ReadyWhen::Finished;
    let slow_to_stop = "trap 'sleep 0.3; exit 0' TERM; sleep 600 & wait";
    let mut supervisor = Supervisor::new(vec![
        spec("db", "sleep 600", &[]),
        migrate,
        spec("api", slow_to_stop, &["migrate"]),
        spec("site", "sleep 600", &["db"]),
    ]);
    tick_until(&mut supervisor, |supervisor| {
        [2, 3].iter().all(|index| state(supervisor, *index) == &ServiceState::Running)
    });
    supervisor
}

#[test]
fn a_restart_with_dependents_goes_through_a_finished_task() {
    let mut supervisor = chain_through_a_task();
    let first: Vec<_> = (0..4).map(|index| process_id(&supervisor, index)).collect();
    supervisor.restart_with_dependents(ServiceId(0), Instant::now());
    let mut log = Vec::new();
    let started = Instant::now();
    while log.iter().filter(|(_, text): &&(String, String)| text.starts_with("started")).count() < 4 {
        assert!(started.elapsed() < TEST_TIMEOUT, "{log:?}");
        let entries = supervisor.tick(Instant::now());
        log.extend(entries.into_iter().map(|entry| (entry.name.to_string(), entry.text)));
        let api_is_old = process_id(&supervisor, 2) == first[2];
        assert!(!api_is_old || process_id(&supervisor, 0) == first[0], "api must stop before db");
        thread::sleep(Duration::from_millis(5));
    }
    let starts: Vec<&str> =
        log.iter().filter(|(_, text)| text.starts_with("started")).map(|(name, _)| name.as_str()).collect();
    let position = |name| starts.iter().position(|started| *started == name).unwrap();
    assert!(position("db") < position("migrate") && position("migrate") < position("api"), "{log:?}");
    assert!([0, 2, 3].iter().all(|index| process_id(&supervisor, *index) != first[*index]));
    supervisor.shut_down_and_wait();
    assert!(supervisor.is_idle());
}

#[test]
fn a_restart_with_dependents_leaves_services_alone_that_the_user_has_stopped() {
    let mut supervisor = chain_through_a_task();
    supervisor.stop(ServiceId(2), Instant::now());
    let first_db = process_id(&supervisor, 0);
    supervisor.restart_with_dependents(ServiceId(0), Instant::now());
    tick_until(&mut supervisor, |supervisor| {
        process_id(supervisor, 0) != first_db
            && state(supervisor, 1) == &ServiceState::Exited
            && state(supervisor, 2) == &ServiceState::Stopped
            && state(supervisor, 3) == &ServiceState::Running
    });
    for _ in 0..20 {
        supervisor.tick(Instant::now());
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&supervisor, 2), &ServiceState::Stopped);
    supervisor.shut_down_and_wait();
}
