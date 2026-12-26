//! Runs the real program on Windows, whose services are commands for `cmd`.
#![cfg(windows)]

use std::fs::File;
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use windows_sys::Win32::System::Console::{
    AllocConsole, CONSOLE_SCREEN_BUFFER_INFO, COORD, CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent,
    GetConsoleScreenBufferInfo, INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD,
    KEY_EVENT_RECORD_0, ReadConsoleOutputCharacterW, WriteConsoleInputW,
};
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

const TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// A main process and a child in the background. Each holds a file open as long as it lives.
const FAMILY: &str = r#"start "" /b ping -n 600 127.0.0.1 > child.txt & ping -n 600 127.0.0.1 > parent.txt"#;
const FAMILY_FILES: [&str; 2] = ["child.txt", "parent.txt"];

struct Project(TempDir);

impl Project {
    fn new(config: &str) -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        project.write("caravan-services.toml", config);
        project
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path().join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path().join(name)).unwrap_or_default()
    }

    fn program(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_caravan-services"));
        command.current_dir(self.path()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// In a process group of its own, so that Ctrl+Break does not reach the tests.
    fn start(&self) -> Child {
        self.program().creation_flags(CREATE_NEW_PROCESS_GROUP).spawn().unwrap()
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.program().args(arguments).output().unwrap()
    }

    fn wait_for_family(&self) {
        wait_until("the family", || FAMILY_FILES.iter().all(|file| !self.read(file).is_empty()));
    }

    /// Windows refuses to delete a file that a process still writes to.
    fn assert_family_is_gone(&self) {
        for file in FAMILY_FILES {
            std::fs::remove_file(self.path().join(file)).unwrap_or_else(|error| panic!("{file}: {error}"));
        }
    }

    fn is_held(&self, file: &str) -> bool {
        let result = File::options().write(true).share_mode(0).open(self.path().join(file));
        result.is_err_and(|error| error.kind() != ErrorKind::NotFound)
    }
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < TIMEOUT, "timed out waiting for {what}");
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_for_exit(child: &mut Child) -> ExitStatus {
    let mut status = None;
    wait_until("the program to exit", || {
        status = child.try_wait().unwrap();
        status.is_some()
    });
    status.unwrap()
}

fn press_ctrl_break(child: &Child) {
    // SAFETY: the function takes no pointers, and the child leads a process group of its own.
    assert_ne!(unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) }, 0);
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn position(text: &str, part: &str) -> usize {
    text.find(part).unwrap_or_else(|| panic!("{part:?} is missing in:\n{text}"))
}

fn family(more: &str) -> String {
    format!("[services.family]\ncommand = '{FAMILY}'\n{more}\n")
}

#[test]
fn runs_services_in_order_with_their_settings() {
    let project = Project::new(
        r#"
        [services.api]
        command = 'echo "api" mode %MODE%& cd'
        directory = "backend"
        environment = { MODE = "a b" }
        depends_on = ["zdb"]

        [services.zdb]
        command = "echo db"
        "#,
    );
    std::fs::create_dir(project.path().join("backend")).unwrap();
    let output = project.run(&[]);
    let lines = text(&output.stdout);
    assert!(output.status.success(), "{lines}");
    assert!(position(&lines, "zdb | -- started") < position(&lines, "api | -- started"));
    position(&lines, "api | \"api\" mode a b\n");
    position(&lines, "\\backend\n");
    position(&lines, "zdb | db\n");
}

/// `start /b` makes the child ignore Ctrl+C, so only the job object ends it.
#[test]
fn ctrl_break_leaves_no_process_behind() {
    let project = Project::new(&family("stop_timeout_secs = 1"));
    let mut child = project.start();
    project.wait_for_family();
    press_ctrl_break(&child);
    assert!(wait_for_exit(&mut child).success());
    project.assert_family_is_gone();
}

/// The stop timeout is longer than the test waits, so Ctrl+C must have reached the services.
#[test]
fn services_say_goodbye_with_dependents_first() {
    let command = |name| {
        format!(
            "powershell -NoProfile -Command \"try {{ [Console]::WriteLine('up'); \
             while ($true) {{ Start-Sleep 1 }} }} finally {{ [Console]::WriteLine('{name} ends') }}\""
        )
    };
    let project = Project::new(&format!(
        "[services.db]\ncommand = \"\"\"{}\"\"\"\nstop_timeout_secs = 60\n\
         [services.api]\ncommand = \"\"\"{}\"\"\"\nstop_timeout_secs = 60\ndepends_on = [\"db\"]\n",
        command("db").replace('"', "\\\""),
        command("api").replace('"', "\\\""),
    ));
    let mut program = project.program();
    let mut child =
        program.args(["--log-dir", "logs"]).creation_flags(CREATE_NEW_PROCESS_GROUP).spawn().unwrap();
    wait_until("both services", || {
        ["db", "api"].iter().all(|name| project.read(&format!("logs/{name}.log")).contains("up"))
    });
    press_ctrl_break(&child);
    assert!(wait_for_exit(&mut child).success());
    let output = child.wait_with_output().unwrap();
    let lines = text(&output.stdout);
    let order = ["api | api ends", "api | -- stopped", "db  | db ends", "db  | -- stopped"];
    let positions = order.map(|line| position(&lines, line));
    assert!(positions.is_sorted(), "{lines}");
}

/// Windows closes the job objects of a killed program, which ends everything in them.
#[test]
fn no_process_outlives_a_killed_program() {
    let project = Project::new(&family(""));
    let mut child = project.start();
    project.wait_for_family();
    child.kill().unwrap();
    child.wait().unwrap();
    wait_until("the end of the family", || !FAMILY_FILES.iter().any(|file| project.is_held(file)));
}

#[test]
fn a_failing_service_stops_the_others() {
    let project = Project::new(&family(
        r#"
        [services.broken]
        command = "ping -n 3 127.0.0.1 >nul & echo oops >&2 & exit 7"
        depends_on = ["family"]"#,
    ));
    let output = project.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    position(&text(&output.stdout), "broken | oops");
    position(&text(&output.stderr), "broken: exit code: 7");
    project.assert_family_is_gone();
}

#[test]
fn a_changed_config_file_is_read_again() {
    let config = |number| family(&format!("environment = {{ NUMBER = \"{number}\" }}"));
    let project = Project::new(&config(1));
    let mut child = project.start();
    project.wait_for_family();
    // The watcher may still be taking its first look, so the change is repeated.
    let first_start = project.path().join("child.txt").metadata().unwrap().modified().unwrap();
    let mut number = 1;
    wait_until("the reload", || {
        number += 1;
        project.write("caravan-services.toml", &config(number));
        thread::sleep(Duration::from_secs(2));
        let metadata = project.path().join("child.txt").metadata().unwrap();
        metadata.created().unwrap() > first_start || metadata.modified().unwrap() > first_start
    });
    press_ctrl_break(&child);
    let status = wait_for_exit(&mut child);
    let output = child.wait_with_output().unwrap();
    assert!(status.success());
    position(&text(&output.stdout), "config reloaded: 0 added, 1 changed, 0 removed");
    project.assert_family_is_gone();
}

#[test]
fn a_command_of_several_lines_is_refused() {
    let project = Project::new("[services.a]\ncommand = '''\necho one\necho two\n'''\n");
    let output = project.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    position(&text(&output.stderr), "a command must be a single line");
}

#[test]
fn check_init_and_log_files_work() {
    let project = Project::new(&family(""));
    let output = project.run(&["check"]);
    assert!(output.status.success() && text(&output.stdout).ends_with("  1. family\n"));
    assert!(!project.path().join("child.txt").exists());
    assert!(project.run(&["init", "new.toml"]).status.success());
    assert!(project.run(&["check", "new.toml"]).status.success());

    project.write("logs.toml", "services.api = { command = \"echo api ran\" }");
    assert!(project.run(&["logs.toml", "--log-dir", "logs"]).status.success());
    position(&project.read("logs/api.log"), "api ran\n");
}

fn open_console(name: &str) -> File {
    File::options().read(true).write(true).open(name).unwrap()
}

fn press(keyboard: &File, character: char) {
    let key = KEY_EVENT_RECORD {
        bKeyDown: 1,
        wRepeatCount: 1,
        wVirtualKeyCode: 0,
        wVirtualScanCode: 0,
        uChar: KEY_EVENT_RECORD_0 { UnicodeChar: character.encode_utf16(&mut [0; 2])[0] },
        dwControlKeyState: 0,
    };
    let record = INPUT_RECORD { EventType: KEY_EVENT as u16, Event: INPUT_RECORD_0 { KeyEvent: key } };
    let mut written = 0;
    // SAFETY: the pointers are valid during the call, and the handle belongs to an open file.
    assert_ne!(unsafe { WriteConsoleInputW(keyboard.as_raw_handle(), &record, 1, &mut written) }, 0);
}

fn screen_text() -> String {
    // Opened every time, because the program draws on a second screen of the console.
    let screen = open_console("CONOUT$");
    let mut size = CONSOLE_SCREEN_BUFFER_INFO::default();
    let mut read = 0;
    // SAFETY: the pointers are valid during the calls, and the length is that of the buffer.
    unsafe {
        assert_ne!(GetConsoleScreenBufferInfo(screen.as_raw_handle(), &mut size), 0);
        let mut text = vec![0; size.dwSize.X as usize * size.dwSize.Y as usize];
        let start = COORD { X: 0, Y: 0 };
        let length = text.len() as u32;
        ReadConsoleOutputCharacterW(screen.as_raw_handle(), text.as_mut_ptr(), length, start, &mut read);
        String::from_utf16_lossy(&text[..read as usize])
    }
}

#[test]
fn the_screen_shows_the_services_and_q_stops_them() {
    // SAFETY: the function takes no arguments. It fails when there is a console already.
    unsafe { AllocConsole() };
    let keyboard = open_console("CONIN$");
    let project = Project::new(&family(""));
    let mut child = project
        .program()
        .stdin(keyboard.try_clone().unwrap())
        .stdout(open_console("CONOUT$"))
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .unwrap();
    project.wait_for_family();
    wait_until("the running service", || {
        let screen = screen_text();
        screen.contains("running") && screen.contains("family")
    });
    press(&keyboard, 'q');
    assert!(wait_for_exit(&mut child).success());
    project.assert_family_is_gone();
}
