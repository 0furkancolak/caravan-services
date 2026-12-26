use std::io::{self, IsTerminal};

use std::path::PathBuf;

use crate::cli::{RunOptions, Screen};
use crate::config::{self, Config};
use crate::plain::{self, Colors};
use crate::session::Session;
use crate::signals::Signals;
use crate::tui;

#[cfg(not(feature = "gui"))]
const WINDOW_MISSING: &str = "this build has no window, install it with \
     `cargo install --path . --locked --features gui` or leave out --gui and --choose";
/// See https://no-color.org.
const NO_COLOR: &str = "NO_COLOR";

pub fn run(options: RunOptions) -> Result<(), String> {
    if options.screen == Screen::Chooser {
        return run_chooser(options);
    }
    let config = config::load(&options.config_path, options.selection)?;
    let session = open_session(config, options.log_directory)?;
    let signals = register_signals()?;
    match options.screen {
        Screen::Window | Screen::Chooser => run_in_window(session, signals),
        Screen::Auto if has_terminal() => run_in_terminal(session, &signals),
        Screen::Auto | Screen::Plain => {
            // The other screens have a key for it.
            #[cfg(windows)]
            let signals = signals
                .reload_after_change_of(options.config_path)
                .map_err(|error| format!("cannot watch the config file: {error}"))?;
            run_plain(session, &signals)
        }
    }
}

/// Prepares the services of a config file. The first tick starts them.
pub fn open_session(config: Config, log_directory: Option<PathBuf>) -> Result<Session, String> {
    let mut session = Session::new(config);
    if let Some(directory) = log_directory {
        let name = directory.display().to_string();
        session.write_logs_to(directory).map_err(|error| format!("--log-dir {name}: {error}"))?;
    }
    Ok(session)
}

fn register_signals() -> Result<Signals, String> {
    Signals::register().map_err(|error| format!("cannot handle signals: {error}"))
}

#[cfg(feature = "gui")]
fn run_in_window(mut session: Session, signals: Signals) -> Result<(), String> {
    session.measure_usage();
    crate::gui::run(crate::gui::FirstView::Services(Box::new(session)), signals)
}

#[cfg(feature = "gui")]
fn run_chooser(options: RunOptions) -> Result<(), String> {
    let first_view = crate::gui::FirstView::Chooser(options);
    crate::gui::run(first_view, register_signals()?)
}

#[cfg(not(feature = "gui"))]
fn run_chooser(_: RunOptions) -> Result<(), String> {
    Err(WINDOW_MISSING.to_string())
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
    describe_failures(failures)
}

pub fn describe_failures(failures: &[String]) -> Result<(), String> {
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n                  ")) }
}

fn has_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
