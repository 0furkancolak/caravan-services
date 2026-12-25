use std::io::{self, IsTerminal};

use crate::cli::{RunOptions, Screen};
use crate::config;
use crate::plain::{self, Colors};
use crate::session::Session;
use crate::signals::Signals;
use crate::tui;

#[cfg(not(feature = "gui"))]
const WINDOW_MISSING: &str = "this build has no window, install it with \
     `cargo install --path . --locked --features gui` or leave out --gui";
/// See https://no-color.org.
const NO_COLOR: &str = "NO_COLOR";

pub fn run(options: RunOptions) -> Result<(), String> {
    let config = config::load(&options.config_path, options.selection)?;
    let mut session = Session::new(config);
    if let Some(directory) = options.log_directory {
        let name = directory.display().to_string();
        session.write_logs_to(directory).map_err(|error| format!("--log-dir {name}: {error}"))?;
    }
    let signals = Signals::register().map_err(|error| format!("cannot handle signals: {error}"))?;
    match options.screen {
        Screen::Window => run_in_window(session, signals),
        Screen::Auto if has_terminal() => run_in_terminal(session, &signals),
        Screen::Auto | Screen::Plain => run_plain(session, &signals),
    }
}

#[cfg(feature = "gui")]
fn run_in_window(mut session: Session, signals: Signals) -> Result<(), String> {
    session.measure_usage();
    let failures = crate::gui::run(session, signals)?;
    finish(Ok(()), &failures)
}

#[cfg(not(feature = "gui"))]
fn run_in_window(_: Session, _: Signals) -> Result<(), String> {
    Err(WINDOW_MISSING.to_string())
}

fn run_in_terminal(mut session: Session, signals: &Signals) -> Result<(), String> {
    session.measure_usage();
    let result = tui::run(&mut session, signals);
    session.shut_down_and_wait();
    finish(result, &session.failures())
}

fn run_plain(mut session: Session, signals: &Signals) -> Result<(), String> {
    let has_colors =
        io::stdout().is_terminal() && std::env::var_os(NO_COLOR).is_none_or(|value| value.is_empty());
    let colors = if has_colors { Colors::On } else { Colors::Off };
    let result = plain::run(&mut session, signals, colors, &mut io::stdout().lock());
    session.shut_down_and_wait();
    finish(result, &session.failures())
}

fn finish(result: io::Result<()>, failures: &[String]) -> Result<(), String> {
    result.map_err(|error| format!("terminal or output error: {error}"))?;
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n                  ")) }
}

fn has_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
