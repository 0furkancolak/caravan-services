use std::io::IsTerminal;
use std::path::Path;

use crate::cli::Screen;
use crate::signals::StopSignals;
use crate::supervisor::Supervisor;
use crate::{config, plain, tui};

pub fn run(config_path: &Path, screen: Screen) -> Result<(), String> {
    let config = config::load(config_path)?;
    let signals = StopSignals::register().map_err(|error| format!("cannot handle signals: {error}"))?;
    let mut supervisor = Supervisor::new(config.services);

    let result = match screen {
        Screen::Auto if has_terminal() => tui::run(&mut supervisor, &signals, config.source),
        _ => plain::run(&mut supervisor, &signals, &mut std::io::stdout().lock()),
    };
    supervisor.shut_down_and_wait();

    result.map_err(|error| format!("terminal or output error: {error}"))?;
    match supervisor.failures() {
        failures if failures.is_empty() => Ok(()),
        failures => Err(failures.join("\n                  ")),
    }
}

fn has_terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}
