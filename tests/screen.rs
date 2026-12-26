//! Runs the real program inside a pseudo terminal. `tests/windows.rs` does it on Windows.
#![cfg(unix)]

mod support;

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use nix::fcntl::{FcntlArg, FdFlag, fcntl};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::pty::{Winsize, openpty};
use nix::sys::signal::{Signal, kill};
use support::{Project, assert_all_gone, send, wait_for_exit, wait_until};

const CONFIG: &str = r#"
[services.db]
command = "echo $$ >> db-ids; echo db-is-up; sleep 600 & wait"

[services.web]
command = "echo $$ >> web-ids; echo web-is-up; sleep 600 & wait"
depends_on = ["db"]
"#;
/// By then the program has been waiting for a key for a while.
const WAITING_FOR_KEYS: Duration = Duration::from_secs(2);
const CONTROL_C: &[u8] = b"\x03";

/// A program started by another test between `openpty` and `fcntl` would inherit
/// the terminal and keep its window open.
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

struct Screen {
    child: Child,
    terminal: File,
    output: Arc<Mutex<Vec<u8>>>,
    closing: Arc<AtomicBool>,
    reader: JoinHandle<()>,
}

impl Screen {
    fn open(project: &Project) -> Self {
        Self::run(project, Command::new(env!("CARGO_BIN_EXE_caravan-services")))
    }

    fn run(project: &Project, mut command: Command) -> Self {
        let _guard = SPAWN_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let size = Winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 };
        let pty = openpty(&size, None).unwrap();
        fcntl(&pty.master, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).unwrap();
        let child = command
            .current_dir(project.path())
            .stdin(pty.slave.try_clone().unwrap())
            .stdout(pty.slave.try_clone().unwrap())
            .stderr(pty.slave)
            .spawn()
            .unwrap();
        let terminal = File::from(pty.master);
        let output = Arc::new(Mutex::new(Vec::new()));
        let closing = Arc::new(AtomicBool::new(false));
        let reader = collect_output(terminal.try_clone().unwrap(), Arc::clone(&output), Arc::clone(&closing));
        Self { child, terminal, output, closing, reader }
    }

    /// Closes every handle of the terminal side, as closing the window does.
    fn close_window(self) -> Child {
        self.closing.store(true, Ordering::Relaxed);
        self.reader.join().unwrap();
        self.child
    }

    fn press(&mut self, keys: &[u8]) {
        self.terminal.write_all(keys).unwrap();
    }

    fn wait_for_text(&self, text: &str) {
        wait_until(text, || String::from_utf8_lossy(&self.output.lock().unwrap()).contains(text));
    }
}

fn collect_output(
    mut terminal: File,
    output: Arc<Mutex<Vec<u8>>>,
    closing: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while !closing.load(Ordering::Relaxed) {
            if !has_input(&terminal) {
                continue;
            }
            match terminal.read(&mut buffer) {
                Ok(count @ 1..) => output.lock().unwrap().extend_from_slice(&buffer[..count]),
                _ => return,
            }
        }
    })
}

/// Waits only briefly, so that the reader notices when the window should close.
fn has_input(terminal: &File) -> bool {
    let mut descriptors = [PollFd::new(terminal.as_fd(), PollFlags::POLLIN)];
    poll(&mut descriptors, PollTimeout::from(50_u8)).unwrap() > 0
}

#[test]
fn restarts_the_selected_service_and_quits_cleanly() {
    let project = Project::new(CONFIG);
    let mut screen = Screen::open(&project);
    screen.wait_for_text("db-is-up");
    let first_web = project.wait_for_ids("web-ids", 1);

    screen.press(b"j");
    screen.wait_for_text("web-is-up");
    screen.press(b"r");
    let web_ids = project.wait_for_ids("web-ids", 2);
    assert_all_gone(&first_web);

    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
    let db_ids = project.wait_for_ids("db-ids", 1);
    assert_eq!(db_ids.len(), 1, "db must not restart");
    assert_all_gone(&web_ids);
    assert_all_gone(&db_ids);
}

#[test]
fn a_restart_with_dependents_leaves_no_process_behind() {
    let project = Project::new(CONFIG);
    let mut screen = Screen::open(&project);
    let mut first = project.wait_for_ids("db-ids", 1);
    first.extend(project.wait_for_ids("web-ids", 1));

    screen.press(b"D");
    let mut all = project.wait_for_ids("db-ids", 2);
    all.extend(project.wait_for_ids("web-ids", 2));
    assert_all_gone(&first);
    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
    assert_all_gone(&all);
}

#[test]
fn a_restart_through_a_finished_task_leaves_no_process_behind() {
    let project = Project::new(
        r#"
        [services.db]
        command = "echo $$ >> db-ids; sleep 600 & echo $! >> db-ids; wait"

        [services.migrate]
        command = "echo $$ >> migrate-ids"
        once = true
        depends_on = ["db"]

        [services.api]
        command = "echo $$ >> api-ids; sleep 600 & echo $! >> api-ids; wait"
        depends_on = ["migrate"]
        "#,
    );
    let mut screen = Screen::open(&project);
    let mut first = project.wait_for_ids("api-ids", 2);
    first.extend(project.wait_for_ids("db-ids", 2));

    screen.press(b"D");
    let mut all = project.wait_for_ids("api-ids", 4);
    all.extend(project.wait_for_ids("db-ids", 4));
    all.extend(project.wait_for_ids("migrate-ids", 2));
    assert_all_gone(&first);
    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
    assert_all_gone(&all);
}

/// Stands in for the program that opens the browser, which has another name on macOS.
fn add_false_opener(project: &Project) {
    for name in ["xdg-open", "open"] {
        let path = project.path().join(name);
        std::fs::write(&path, "#!/bin/sh\necho \"$1\" >> opened\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn opens_the_page_of_the_selected_service() {
    let project = Project::new(
        r#"
        [services.site]
        command = "echo site-is-up; sleep 600"
        url = "http://127.0.0.1:3000/start"
        "#,
    );
    add_false_opener(&project);
    let mut command = Command::new(env!("CARGO_BIN_EXE_caravan-services"));
    command.env("PATH", format!("{}:/usr/bin:/bin", project.path().display()));
    let mut screen = Screen::run(&project, command);
    screen.wait_for_text("site-is-up");
    screen.press(b"o");
    let opened = project.path().join("opened");
    wait_until("the page", || {
        std::fs::read_to_string(&opened).is_ok_and(|text| text == "http://127.0.0.1:3000/start\n")
    });
    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
}

#[test]
fn names_the_missing_program_that_would_open_the_browser() {
    let project = Project::new(
        r#"
        [services.site]
        command = "echo site-is-up; /bin/sleep 600"
        url = "http://127.0.0.1:3000/"
        "#,
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_caravan-services"));
    command.env("PATH", project.path());
    let mut screen = Screen::run(&project, command);
    screen.wait_for_text("site-is-up");
    screen.press(b"o");
    screen.wait_for_text("open: No such file");
    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
}

fn assert_stops_everything(stop: impl FnOnce(&mut Screen)) {
    let project = Project::new(CONFIG);
    let mut screen = Screen::open(&project);
    screen.wait_for_text("db-is-up");
    let mut ids = project.wait_for_ids("db-ids", 1);
    ids.extend(project.wait_for_ids("web-ids", 1));
    stop(&mut screen);
    assert!(wait_for_exit(&mut screen.child).success());
    assert_all_gone(&ids);
}

#[test]
fn control_c_stops_everything() {
    assert_stops_everything(|screen| screen.press(CONTROL_C));
}

#[test]
fn terminate_signal_stops_everything() {
    assert_stops_everything(|screen| send(&screen.child, Signal::SIGTERM));
}

#[test]
fn hangup_signal_stops_everything() {
    assert_stops_everything(|screen| send(&screen.child, Signal::SIGHUP));
}

#[test]
fn closing_the_window_stops_everything() {
    let project = Project::new(
        "[services.ticker]\ncommand = \"echo $$ >> ids; while :; do echo tick $((i+=1)); sleep 0.1; done\"\n",
    );
    let screen = Screen::open(&project);
    screen.wait_for_text("tick");
    let ids = project.wait_for_ids("ids", 1);
    let mut child = screen.close_window();
    assert_eq!(wait_for_exit(&mut child).code(), Some(1));
    assert_all_gone(&ids);
}

/// Nothing is printed and no signal arrives here, so only the terminal itself tells that it is gone.
#[test]
fn a_quiet_screen_notices_that_its_window_is_gone() {
    let project = Project::new(
        "[services.db]\ncommand = \"echo db-is-up; sleep 600 & echo $! >> ids; echo $$ >> ids; wait\"\n",
    );
    let screen = Screen::open(&project);
    screen.wait_for_text("db-is-up");
    let ids = project.wait_for_ids("ids", 2);
    thread::sleep(WAITING_FOR_KEYS);
    let mut child = screen.close_window();
    assert_eq!(wait_for_exit(&mut child).code(), Some(1));
    assert_all_gone(&ids);
}

#[test]
fn a_failed_service_keeps_the_screen_open() {
    let project = Project::new("services.broken = { command = \"echo $$ >> ids; exit 9\" }");
    let mut screen = Screen::open(&project);
    screen.wait_for_text("failed");
    screen.press(b"r");
    project.wait_for_ids("ids", 2);
    screen.press(b"q");
    assert_eq!(wait_for_exit(&mut screen.child).code(), Some(1));
}

#[test]
fn stops_and_starts_one_service_and_reads_the_config_again() {
    let project = Project::new(CONFIG);
    let mut screen = Screen::open(&project);
    let first_db = project.wait_for_ids("db-ids", 1);
    let mut ids = project.wait_for_ids("web-ids", 1);
    screen.press(b"s");
    wait_until("db to stop", || kill(first_db[0], None).is_err());
    screen.press(b"s");
    ids.extend(project.wait_for_ids("db-ids", 2));

    let config_path = project.path().join("caravan-services.toml");
    std::fs::write(&config_path, "services.db = 5").unwrap();
    screen.press(b"R");
    screen.wait_for_text("config not reloaded");
    let extended =
        format!("{CONFIG}\n[services.extra]\ncommand = \"echo $$ >> extra-ids; exec sleep 600\"\n");
    std::fs::write(&config_path, extended).unwrap();
    screen.press(b"R");
    ids.extend(project.wait_for_ids("extra-ids", 1));

    screen.press(b"q");
    assert!(wait_for_exit(&mut screen.child).success());
    assert_eq!(project.wait_for_ids("web-ids", 1).len(), 1, "web must not restart");
    assert_all_gone(&ids);
}
