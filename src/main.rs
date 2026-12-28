mod app;
mod browser;
mod check;
mod cli;
mod config;
#[cfg(windows)]
mod console;
#[cfg(feature = "gui")]
mod gui;
mod launch;
mod log_buffer;
mod log_files;
mod output;
mod plain;
mod port_owner;
mod process;
mod readiness;
mod session;
mod signals;
mod start_order;
mod supervisor;
#[cfg(test)]
mod test_support;
mod tui;
#[cfg(feature = "gui")]
mod update;
mod usage;
mod watcher;

use std::io::Write;
use std::process::ExitCode;

use cli::{Command, Origin};

const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    #[cfg(windows)]
    if let Some(processes) = console::processes_to_stop(std::env::args().skip(1)) {
        return console::press_ctrl_c(&processes);
    }

    let origin = if launch::is_double_click() { Origin::DoubleClick } else { Origin::CommandLine };
    match cli::parse(std::env::args_os().skip(1), origin) {
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("caravan-services {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run(options)) => exit_code(app::run(options)),
        Ok(Command::Check { config_path, selection }) => print(check::check(&config_path, selection)),
        Ok(Command::Init { config_path }) => print(check::init(&config_path)),
        Err(message) => {
            report(&format!("{message}\n\n{}", cli::USAGE));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn print(result: Result<String, String>) -> ExitCode {
    // Unlike `println!` this does not panic when nobody reads the output any more.
    exit_code(result.map(|text| {
        let _ = writeln!(std::io::stdout(), "{text}");
    }))
}

fn exit_code(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            report(&message);
            ExitCode::FAILURE
        }
    }
}

/// Unlike `eprintln!` this does not panic when the terminal is already closed.
fn report(message: &str) {
    let _ = writeln!(std::io::stderr(), "caravan-services: {message}");
}
