//! Runs the real program without a terminal. `tests/windows.rs` does it on Windows.
#![cfg(unix)]

mod support;

use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::{Child, Command, Output, Stdio};

use nix::sys::signal::Signal;
use support::{Project, assert_all_gone, send, wait_for_exit, wait_until};

/// A main process, a child and a grandchild; all three record their ids.
const FAMILY: &str = "echo $$ >> ids; sh -c 'echo $$ >> ids; sleep 600 & echo $! >> ids; wait' & wait";
const FAMILY_SIZE: usize = 3;

fn program(project: &Project) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caravan-services"));
    command.current_dir(project.path()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

fn start(project: &Project) -> Child {
    program(project).spawn().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn position(text: &str, part: &str) -> usize {
    text.find(part).unwrap_or_else(|| panic!("{part:?} is missing in:\n{text}"))
}

#[test]
fn runs_services_in_order_with_their_settings() {
    let project = Project::new(
        r#"
        [services.api]
        command = 'echo "api in $(basename "$PWD") mode $MODE"'
        directory = "backend"
        environment = { MODE = "dev" }
        depends_on = ["zdb"]

        [services.zdb]
        command = "echo db"
        "#,
    );
    std::fs::create_dir(project.path().join("backend")).unwrap();
    let output = program(&project).output().unwrap();
    let text = stdout(&output);
    assert!(output.status.success(), "{text}");
    assert!(position(&text, "zdb | -- started") < position(&text, "api | -- started"));
    position(&text, "api | api in backend mode dev\n");
    position(&text, "zdb | db\n");
}

fn assert_leaves_no_process_behind(signal: Signal) {
    let project = Project::new(&format!("[services.family]\ncommand = \"{FAMILY}\"\n"));
    let mut child = start(&project);
    let ids = project.wait_for_ids("ids", FAMILY_SIZE);
    send(&child, signal);
    assert!(wait_for_exit(&mut child).success());
    assert_all_gone(&ids);
}

#[test]
fn control_c_leaves_no_process_behind() {
    assert_leaves_no_process_behind(Signal::SIGINT);
}

#[test]
fn terminate_leaves_no_process_behind() {
    assert_leaves_no_process_behind(Signal::SIGTERM);
}

#[test]
fn hangup_leaves_no_process_behind() {
    assert_leaves_no_process_behind(Signal::SIGHUP);
}

#[test]
fn quit_leaves_no_process_behind() {
    assert_leaves_no_process_behind(Signal::SIGQUIT);
}

#[test]
fn the_last_lines_of_a_chatty_service_are_kept() {
    const LINES: usize = 60_000;
    let project = Project::new(&format!(
        "services.a = {{ command = 'yes \"\" | head -n {LINES}; echo FINAL-ERROR; exit 1' }}"
    ));
    let output = program(&project).output().unwrap();
    let text = stdout(&output);
    assert_eq!(text.lines().filter(|line| *line == "a | ").count(), LINES);
    assert!(position(&text, "a | FINAL-ERROR") < position(&text, "a | -- failed"));
}

#[test]
fn a_failing_service_stops_the_others() {
    let project = Project::new(&format!(
        r#"
        [services.family]
        command = "{FAMILY}"

        [services.broken]
        command = "while [ $(wc -l < ids) -lt {FAMILY_SIZE} ]; do sleep 0.1; done; echo oops >&2; exit 7"
        depends_on = ["family"]
        "#
    ));
    std::fs::write(project.path().join("ids"), "").unwrap();
    let output = program(&project).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    position(&stdout(&output), "broken | oops");
    position(&stderr(&output), "broken: exit status: 7");
    assert_all_gone(&project.wait_for_ids("ids", FAMILY_SIZE));
}

#[test]
fn a_closed_output_is_a_normal_stop() {
    let project = Project::new(&format!(
        "[services.family]\ncommand = \"{FAMILY}\"\n[services.chatty]\ncommand = \"while :; do echo x; sleep 0.1; done\"\n"
    ));
    let mut child = start(&project);
    let ids = project.wait_for_ids("ids", FAMILY_SIZE);
    drop(child.stdout.take());
    assert_eq!(wait_for_exit(&mut child).code(), Some(0));
    let output = child.wait_with_output().unwrap();
    assert_eq!(stderr(&output), "");
    assert_all_gone(&ids);
}

#[test]
fn a_service_that_ends_before_its_port_opens_blocks_its_dependents() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let project = Project::new(&format!(
        r#"
        services.db = {{ command = "exit 0", ready_port = {port} }}
        services.api = {{ command = "echo never", depends_on = ["db"] }}
        "#
    ));
    let output = program(&project).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    position(&stderr(&output), "ended before port");
    assert!(!stdout(&output).contains("never"));
}

#[test]
fn a_cycle_is_shown_and_nothing_starts() {
    let project = Project::new(
        r#"
        services.a = { command = "touch started", depends_on = ["b"] }
        services.b = { command = "touch started", depends_on = ["a"] }
        "#,
    );
    let output = program(&project).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    position(&stderr(&output), "dependency cycle: a -> b -> a");
    assert!(!project.path().join("started").exists());
}

#[test]
fn a_missing_config_and_a_wrong_option_are_errors() {
    let project = Project::new("");
    let missing = program(&project).arg("missing.toml").output().unwrap();
    assert_eq!(missing.status.code(), Some(1));
    position(&stderr(&missing), "missing.toml");
    let wrong_option = program(&project).arg("--wrong").output().unwrap();
    assert_eq!(wrong_option.status.code(), Some(2));
}

#[test]
fn a_job_finishes_before_its_dependents_and_a_failed_service_is_tried_again() {
    let project = Project::new(
        r#"
        services.migrate = { command = "sleep 0.3; echo migrated >> steps", once = true }

        [services.flaky]
        command = "echo flaky >> steps; [ $(grep -c flaky steps) = 2 ] || exit 1"
        depends_on = ["migrate"]
        restart = "on-failure"
        "#,
    );
    let output = program(&project).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let steps = std::fs::read_to_string(project.path().join("steps")).unwrap();
    assert_eq!(steps, "migrated\nflaky\nflaky\n");
    position(&stdout(&output), "restart 1 of 10");
}

#[cfg(not(feature = "gui"))]
#[test]
fn asking_for_a_missing_window_says_how_to_install_it() {
    let project = Project::new("services.a = { command = \"echo $$ >> ids\" }");
    let output = program(&project).arg("--gui").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    position(&stderr(&output), "--features gui");
    assert!(!project.path().join("ids").exists());
}

#[test]
fn check_and_init_start_nothing() {
    let project = Project::new(&format!("[services.family]\ncommand = \"{FAMILY}\"\n"));
    let output = program(&project).arg("check").output().unwrap();
    assert!(output.status.success());
    assert!(stdout(&output).ends_with("  1. family\n"), "{}", stdout(&output));
    assert!(!project.path().join("ids").exists());

    let output = program(&project).arg("init").output().unwrap();
    assert!(!output.status.success() && stderr(&output).contains("already exists"));
    assert!(program(&project).args(["init", "new.toml"]).status().unwrap().success());
    assert!(program(&project).args(["check", "new.toml"]).status().unwrap().success());
}

#[test]
fn only_the_chosen_services_run_and_write_their_logs_to_files() {
    let project = Project::new(
        r#"
        services.db = { command = "echo db ran" }
        services.api = { command = "echo api ran", depends_on = ["db"], groups = ["back"] }
        services.web = { command = "echo web ran" }
        "#,
    );
    for option in [["--only", "api"], ["--group", "back"]] {
        let output = program(&project).args(option).args(["--log-dir", "logs"]).output().unwrap();
        let text = stdout(&output);
        assert!(output.status.success() && text.contains("db ran") && text.contains("api ran"), "{text}");
        assert!(!text.contains("web"), "{text}");
    }
    let log = std::fs::read_to_string(project.path().join("logs/api.log")).unwrap();
    assert_eq!(log.matches("api ran\n").count(), 2, "{log}");
    assert!(!project.path().join("logs/web.log").exists());
    let output = program(&project).args(["--only", "nothing"]).output().unwrap();
    assert!(!output.status.success() && stderr(&output).contains("no service \"nothing\""));
}

/// Waits for a second family after the first and checks that neither outlives the program.
fn assert_restart_leaves_no_process_behind(project: &Project, trigger: impl Fn(&Child, usize)) {
    let mut child = start(project);
    let first = project.wait_for_ids("ids", FAMILY_SIZE);
    let mut attempt = 0;
    support::wait_until("the restart", || {
        trigger(&child, attempt);
        attempt += 1;
        std::thread::sleep(std::time::Duration::from_millis(1200));
        std::fs::read_to_string(project.path().join("ids")).unwrap().lines().count() >= 2 * FAMILY_SIZE
    });
    assert_all_gone(&first);
    let all = project.wait_for_ids("ids", 2 * FAMILY_SIZE);
    send(&child, Signal::SIGINT);
    assert!(wait_for_exit(&mut child).success());
    assert_all_gone(&all);
}

#[test]
fn a_restart_after_a_file_change_leaves_no_process_behind() {
    let project = Project::new(&format!("[services.a]\ncommand = \"{FAMILY}\"\nwatch = [\"src\"]\n"));
    std::fs::create_dir(project.path().join("src")).unwrap();
    assert_restart_leaves_no_process_behind(&project, |_, attempt| {
        std::fs::write(project.path().join("src/main.py"), "x".repeat(attempt)).unwrap();
    });
}

#[test]
fn a_reload_by_signal_leaves_no_process_behind() {
    let config =
        |number| format!("[services.a]\ncommand = \"{FAMILY}\"\nenvironment = {{ NUMBER = \"{number}\" }}\n");
    let project = Project::new(&config(0));
    assert_restart_leaves_no_process_behind(&project, |child, _| {
        std::fs::write(project.path().join("caravan-services.toml"), config(1)).unwrap();
        send(child, Signal::SIGUSR1);
    });
}

#[test]
fn a_restart_after_a_failed_health_check_leaves_no_process_behind() {
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    // A process that another test starts holds a copy of the listener until its `exec`.
    wait_until("the port to close", || TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    // Closes its port after a second but keeps running.
    let server = "import socket, time; s = socket.create_server((\\\"127.0.0.1\\\", PORT)); \
                  time.sleep(1); s.close(); time.sleep(600)"
        .replace("PORT", &port.to_string());
    let project = Project::new(&format!(
        "[services.a]\ncommand = \"echo $$ >> ids; sh -c 'echo $$ >> ids; exec sleep 600' & \
         echo $! >> ids; exec python3 -c '{server}'\"\nready_port = {port}\n\
         health_interval_secs = 1\nrestart = \"on-failure\"\n"
    ));
    assert_restart_leaves_no_process_behind(&project, |_, _| {});
}
