//! Opens the real window on a virtual X server and ends it in every way there is.
//! Needs the programs `Xvfb` and `xdotool`.
#![cfg(all(feature = "gui", target_os = "linux"))]

mod support;

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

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
/// Without dependencies on the map, the only node stands in the middle of it.
const ONE_SERVICE: &str = r#"
[services.db]
command = "echo $$ >> db-ids; echo $$ >> web-ids; exec sleep 600"
"#;
const PROGRAM: &str = env!("CARGO_BIN_EXE_caravan-services");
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
        // Without `-noreset` the server resets whenever its last client leaves, and drops a
        // program that connects at that moment.
        let mut server = Command::new("Xvfb")
            .args(["-displayfd", "1", "-screen", "0", "1000x700x24", "-noreset"])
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

fn read_errors(program: &mut Child) -> String {
    let mut errors = String::new();
    program.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    errors
}

impl OpenWindow {
    fn open(config: &str) -> Self {
        let display = Display::start();
        let project = Project::new(config);
        let mut command = display.command(PROGRAM);
        command.arg("--gui").current_dir(project.path());
        Self::run(display, project, command)
    }

    fn run(display: Display, project: Project, mut command: Command) -> Self {
        let mut program = command.stderr(Stdio::piped()).spawn().unwrap();
        let mut id = String::new();
        wait_until("the window", || {
            if let Some(status) = program.try_wait().unwrap() {
                let errors = read_errors(&mut program);
                panic!("the program ended before it had a window, {status}: {errors}");
            }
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
        read_errors(&mut self.program)
    }

    /// Confirms the chosen file after `choose`, quits, and checks that no process is left.
    fn ends_cleanly_after_choosing(self, choose: impl FnOnce(&Self)) {
        choose(&self);
        self.press("ctrl+Return");
        self.ends_cleanly_after(|window| window.press("ctrl+q"));
    }

    fn type_config_path(&self) {
        let path = self.project.path().join("caravan-services.toml");
        self.display.xdotool(&["windowfocus", "--sync", &self.id, "type", path.to_str().unwrap()]);
    }

    fn press(&self, keys: &str) {
        self.display.xdotool(&["windowfocus", "--sync", &self.id, "key", keys]);
    }

    /// The map is what the header and the drawer leave of the window.
    fn click_restart_of_the_only_node(&self) {
        let geometry = self.display.xdotool(&["getwindowgeometry", "--shell", &self.id]);
        let value = |name: &str| -> i32 {
            let line = geometry.lines().find_map(|line| line.strip_prefix(name)).unwrap();
            line.trim_start_matches('=').parse().unwrap()
        };
        let drawer = value("HEIGHT") * 42 / 100;
        let node_middle = (52 + value("HEIGHT") - drawer) / 2;
        // The second button in the last line of the node.
        let position = [(value("WIDTH") / 2 - 6).to_string(), (node_middle + 20).to_string()];
        self.display.xdotool(&["mousemove", "--window", &self.id, &position[0], &position[1]]);
        std::thread::sleep(Duration::from_millis(500));
        self.display.xdotool(&["click", "1"]);
        std::thread::sleep(Duration::from_millis(500));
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
fn a_restart_with_dependents_leaves_no_process_behind() {
    OpenWindow::open(CONFIG).ends_cleanly_after(|window| {
        let mut first = window.project.wait_for_ids("db-ids", 2);
        first.extend(window.project.wait_for_ids("web-ids", 1));
        for keys in ["Down", "ctrl+d"] {
            window.press(keys);
        }
        window.project.wait_for_ids("db-ids", 4);
        window.project.wait_for_ids("web-ids", 2);
        assert_all_gone(&first);
        window.press("ctrl+q");
    });
}

#[test]
fn a_node_shows_its_buttons_under_the_mouse() {
    OpenWindow::open(ONE_SERVICE).ends_cleanly_after(|window| {
        let first = window.project.wait_for_ids("db-ids", 1);
        window.project.wait_for_ids("web-ids", 1);
        // The program may still be drawing its first frame, so the click is repeated.
        wait_until("the restart", || {
            window.click_restart_of_the_only_node();
            std::fs::read_to_string(window.project.path().join("db-ids")).unwrap().lines().count() > 1
        });
        assert_all_gone(&first);
        window.press("ctrl+q");
    });
}

#[test]
fn a_missing_display_is_an_error_and_starts_nothing() {
    let project = Project::new(CONFIG);
    let mut program = Command::new(PROGRAM)
        .arg("--gui")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .current_dir(project.path())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(!wait_for_exit(&mut program).success());
    let errors = read_errors(&mut program);
    assert!(errors.contains("there is no display"), "{errors}");
    assert!(!project.path().join("db-ids").exists());
}

/// The folders of `caravan-services.app`, started as Finder does it: without arguments, in `/`
/// and with a short `PATH`.
struct AppBundle {
    folder: tempfile::TempDir,
}

impl AppBundle {
    fn new() -> Self {
        // Beside the program, because a hard link cannot lead to another disk.
        let folder = tempfile::tempdir_in(Path::new(PROGRAM).parent().unwrap()).unwrap();
        let bundle = Self { folder };
        std::fs::create_dir_all(bundle.program().parent().unwrap()).unwrap();
        std::fs::hard_link(PROGRAM, bundle.program()).unwrap();
        bundle
    }

    fn program(&self) -> PathBuf {
        self.folder.path().join("caravan-services.app/Contents/MacOS/caravan-services")
    }

    fn open(&self, config: &str) -> OpenWindow {
        let display = Display::start();
        let mut command = display.command(self.program().to_str().unwrap());
        command.current_dir("/").env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        OpenWindow::run(display, Project::new(config), command)
    }
}

#[test]
fn an_application_runs_nothing_before_its_config_file_is_confirmed() {
    let bundle = AppBundle::new();
    bundle.open(CONFIG).ends_cleanly_after_choosing(|window| {
        window.type_config_path();
        window.press("Return");
        std::thread::sleep(Duration::from_secs(2));
        assert!(!window.project.path().join("db-ids").exists(), "started without a confirmation");
    });
}

#[test]
fn an_application_closes_without_a_choice() {
    let bundle = AppBundle::new();
    for keys in ["ctrl+q", "ctrl+w"] {
        let mut window = bundle.open(CONFIG);
        window.press(keys);
        assert!(wait_for_exit(&mut window.program).success(), "{keys}");
        assert_eq!(read_errors(&mut window.program), "", "{keys}");
        assert!(!window.project.path().join("db-ids").exists());
    }
}

#[test]
fn an_application_explains_a_program_that_is_not_in_its_short_path() {
    let bundle = AppBundle::new();
    let mut window = bundle.open("services.web.command = \"surely-not-installed\"");
    window.type_config_path();
    window.press("Return");
    std::thread::sleep(Duration::from_secs(1));
    window.press("ctrl+Return");
    std::thread::sleep(Duration::from_secs(1));
    window.press("ctrl+q");
    assert!(!wait_for_exit(&mut window.program).success());
    let errors = read_errors(&mut window.program);
    assert!(errors.contains("opened from Finder does not know the PATH"), "{errors}");
}
