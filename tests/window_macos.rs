//! Opens the real window on macOS and ends it with a signal. AppKit then ends the program itself,
//! so nothing after its event loop runs.
#![cfg(all(feature = "gui", target_os = "macos"))]

mod support;

use std::io::Read;
use std::process::{Child, Command, Stdio};

use nix::sys::signal::Signal;
use support::{Project, assert_all_gone, send, wait_for_exit};

fn open_window(project: &Project) -> Child {
    Command::new(env!("CARGO_BIN_EXE_caravan-services"))
        .arg("--gui")
        .current_dir(project.path())
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn signals_stop_every_service() {
    let config = r#"
        [services.db]
        command = "echo $$ >> ids; sleep 600 & echo $! >> ids; wait"

        [services.web]
        command = "echo $$ >> ids; exec sleep 600"
        depends_on = ["db"]
    "#;
    for signal in [Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP] {
        let project = Project::new(config);
        let mut program = open_window(&project);
        let ids = project.wait_for_ids("ids", 3);
        send(&program, signal);
        assert!(wait_for_exit(&mut program).success(), "{signal}");
        assert_all_gone(&ids);
    }
}

#[test]
fn a_failed_service_is_reported_at_the_end() {
    let project = Project::new(
        r#"
        services.broken = { command = "exit 9" }
        services.watcher = { command = "sleep 1; echo $$ >> ids; exec sleep 600" }
        "#,
    );
    let mut program = open_window(&project);
    // By then the other service has ended.
    project.wait_for_ids("ids", 1);
    send(&program, Signal::SIGTERM);
    assert_eq!(wait_for_exit(&mut program).code(), Some(1));
    let mut errors = String::new();
    program.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert!(errors.contains("broken: exit status: 9"), "{errors}");
}
