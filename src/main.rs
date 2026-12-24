mod app;
mod cli;
mod config;
#[cfg(feature = "gui")]
mod gui;
mod log_buffer;
mod output;
mod plain;
mod process;
mod readiness;
mod session;
mod signals;
mod start_order;
mod supervisor;
mod tui;

use std::io::Write;
use std::process::ExitCode;

use cli::Command;

const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("caravan-services {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run { config_path, screen }) => match app::run(&config_path, screen) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                report(&message);
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            report(&format!("{message}\n\n{}", cli::USAGE));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// Unlike `eprintln!` this does not panic when the terminal is already closed.
fn report(message: &str) {
    let _ = writeln!(std::io::stderr(), "caravan-services: {message}");
}
