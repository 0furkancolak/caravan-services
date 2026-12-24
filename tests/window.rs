//! Opens the real window on a virtual X server and ends it in every way there is.
//! Needs the programs `Xvfb` and `xdotool`.
#![cfg(all(feature = "gui", target_os = "linux"))]

mod support;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};

use nix::sys::signal::Signal;
use support::{Project, assert_all_gone, send, wait_for_exit, wait_until};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

const CONFIG: &str = r#"
[services.db]
command = "echo $$ >> db-ids; sleep 600 & echo $! >> db-ids; wait"

[services.web]
command = "echo $$ >> web-ids; exec sleep 600"
depends_on = ["db"]
"#;
const STUBBORN: &str = r#"
[services.db]
command = "trap '' TERM; echo $$ >> db-ids; while true; do sleep 1; done"
stop_timeout_secs = 600

[services.web]
command = "echo $$ >> web-ids; exec sleep 600"
"#;
const WINDOW_NAME: &str = "caravan-services";
const NO_DATA: u32 = 0;
const FORMAT_32_BIT: u8 = 32;

/// A virtual X server on a display number that it chooses itself.
struct Display {
    server: Child,
    name: String,
}

impl Display {
    fn start() -> Self {
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "1000x700x24"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the window tests need Xvfb");
        let mut number = String::new();
        BufReader::new(server.stdout.take().unwrap()).read_line(&mut number).unwrap();
        Self { server, name: format!(":{}", number.trim()) }
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.env("DISPLAY", &self.name).env_remove("WAYLAND_DISPLAY").stdin(Stdio::null());
        command
    }

    fn xdotool(&self, arguments: &[&str]) -> String {
        let output = self.command("xdotool").args(arguments).output().expect("the window tests need xdotool");
        String::from_utf8(output.stdout).unwrap()
    }

    fn stop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.stop();
    }
}

struct OpenWindow {
    display: Display,
    project: Project,
    program: Child,
    id: String,
}

impl OpenWindow {
    fn open(config: &str) -> Self {
        let display = Display::start();
        let project = Project::new(config);
        let mut program = display
            .command(env!("CARGO_BIN_EXE_caravan-services"))
            .arg("--gui")
            .current_dir(project.path())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut id = String::new();
        wait_until("the window", || {
            assert!(program.try_wait().unwrap().is_none(), "the program ended before it had a window");
            id = display.xdotool(&["search", "--onlyvisible", "--name", WINDOW_NAME]).trim().to_string();
            !id.is_empty()
        });
        Self { display, project, program, id }
    }

    /// Ends the window with `action` and checks that no process of a service is left.
    fn ends_cleanly_after(mut self, action: impl FnOnce(&mut Self)) -> String {
        let mut ids = self.project.wait_for_ids("db-ids", 1);
        ids.extend(self.project.wait_for_ids("web-ids", 1));
        action(&mut self);
        wait_for_exit(&mut self.program);
        ids.extend(self.project.wait_for_ids("db-ids", 1));
        assert_all_gone(&ids);
        let mut errors = String::new();
        self.program.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
        errors
    }

    fn press(&self, keys: &str) {
        self.display.xdotool(&["windowfocus", "--sync", &self.id, "key", keys]);
    }

    /// Sends what a window manager sends for its close button.
    fn click_close(&self) {
        let (connection, _) = x11rb::connect(Some(&self.display.name)).unwrap();
        let atom = |name: &[u8]| connection.intern_atom(false, name).unwrap().reply().unwrap().atom;
        let data = [atom(b"WM_DELETE_WINDOW"), x11rb::CURRENT_TIME, NO_DATA, NO_DATA, NO_DATA];
        let window = self.id.parse().unwrap();
        let event = ClientMessageEvent::new(FORMAT_32_BIT, window, atom(b"WM_PROTOCOLS"), data);
        connection.send_event(false, window, EventMask::NO_EVENT, event).unwrap().check().unwrap();
        connection.flush().unwrap();
    }
}

#[test]
fn close_button_stops_every_service() {
    let errors = OpenWindow::open(CONFIG).ends_cleanly_after(|window| window.click_close());
    assert_eq!(errors, "");
}

#[test]
fn quit_keys_stop_every_service() {
    for keys in ["ctrl+q", "ctrl+w"] {
        let errors = OpenWindow::open(CONFIG).ends_cleanly_after(|window| window.press(keys));
        assert_eq!(errors, "", "{keys}");
    }
}

#[test]
fn signals_stop_every_service() {
    for signal in [Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP] {
        let errors = OpenWindow::open(CONFIG).ends_cleanly_after(|window| send(&window.program, signal));
        assert_eq!(errors, "", "{signal}");
    }
}

#[test]
fn a_second_close_kills_a_stubborn_service() {
    OpenWindow::open(STUBBORN).ends_cleanly_after(|window| {
        window.click_close();
        let web = window.project.wait_for_ids("web-ids", 1);
        wait_until("web to stop", || nix::sys::signal::kill(web[0], None).is_err());
        assert!(window.program.try_wait().unwrap().is_none(), "db should still be stopping");
        window.click_close();
    });
}

#[test]
fn a_killed_window_leaves_no_service_behind() {
    OpenWindow::open(CONFIG).ends_cleanly_after(|window| {
        window.display.xdotool(&["windowkill", &window.id]);
    });
}

#[test]
fn a_lost_display_leaves_no_service_behind() {
    OpenWindow::open(CONFIG).ends_cleanly_after(|window| window.display.stop());
}

#[test]
fn keys_restart_the_selected_service() {
    OpenWindow::open(CONFIG).ends_cleanly_after(|window| {
        let first = window.project.wait_for_ids("web-ids", 1);
        for keys in ["Down", "Down", "ctrl+r"] {
            window.press(keys);
        }
        window.project.wait_for_ids("web-ids", 2);
        assert_all_gone(&first);
        window.press("ctrl+q");
    });
}

#[test]
fn a_missing_display_is_an_error_and_starts_nothing() {
    let project = Project::new(CONFIG);
    let mut program = Command::new(env!("CARGO_BIN_EXE_caravan-services"))
        .arg("--gui")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .current_dir(project.path())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(!wait_for_exit(&mut program).success());
    let mut errors = String::new();
    program.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert!(errors.contains("there is no display"), "{errors}");
    assert!(!project.path().join("db-ids").exists());
}
