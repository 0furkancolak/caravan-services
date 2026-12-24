use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

pub const USAGE: &str = "\
Usage: caravan-services [--plain] [CONFIG]

Starts every service in CONFIG (default: caravan-services.toml).

Options:
  --plain        Print logs as lines instead of opening the screen
  -h, --help     Show this help
  -V, --version  Show the version";

const DEFAULT_CONFIG: &str = "caravan-services.toml";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Run { config_path: PathBuf, screen: Screen },
    Help,
    Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Interactive when attached to a terminal, plain lines otherwise.
    Auto,
    Plain,
}

pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut screen = Screen::Auto;
    let mut config_path = None;
    for arg in args {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("-V" | "--version") => return Ok(Command::Version),
            Some("--plain") => screen = Screen::Plain,
            Some(option) if option.starts_with('-') => return Err(format!("unknown option {option}")),
            _ if config_path.is_some() => return Err("only one config file can be given".to_string()),
            _ => config_path = Some(PathBuf::from(arg)),
        }
    }
    let config_path = config_path.unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG));
    Ok(Command::Run { config_path, screen })
}
