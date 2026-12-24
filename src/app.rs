use std::io::{self, IsTerminal};
use std::path::Path;

use crate::cli::Screen;
use crate::config::{self, Config};
use crate::session::Session;
use crate::signals::StopSignals;
use crate::supervisor::Supervisor;
use crate::{plain, tui};

pub fn run(config_path: &Path, screen: Screen) -> Result<(), String> {
    let config = config::load(config_path)?;
    let signals = StopSignals::register().map_err(|error| format!("cannot handle signals: {error}"))?;
    match screen {
        Screen::Auto if has_terminal() => run_in_terminal(config, &signals),
        Screen::Auto | Screen::Plain => run_plain(config, &signals),
    }
}

fn run_in_terminal(config: Config, signals: &StopSignals) -> Result<(), String> {
    let mut session = Session::new(config);
    let result = tui::run(&mut session, signals);
    session.shut_down_and_wait();
    finish(result, &session.failures())
}

fn run_plain(config: Config, signals: &StopSignals) -> Result<(), String> {
    let mut supervisor = Supervisor::new(config.services);
    let result = plain::run(&mut supervisor, signals, &mut io::stdout().lock());
    supervisor.shut_down_and_wait();
    finish(result, &supervisor.failures())
}

fn finish(result: io::Result<()>, failures: &[String]) -> Result<(), String> {
    result.map_err(|error| format!("terminal or output error: {error}"))?;
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n                  ")) }
}

fn has_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
