use std::ffi::OsString;
use std::path::PathBuf;

use crate::config::Selection;

#[cfg(test)]
mod tests;

pub const USAGE: &str = "\
Usage: caravan-services [OPTIONS] [CONFIG]
       caravan-services check [--only NAMES] [--group NAMES] [CONFIG]
       caravan-services init [CONFIG]

Starts every service in CONFIG (default: caravan-services.toml).

Commands:
  check          Check CONFIG and show the order of the start, without starting anything
  init           Write a sample CONFIG, never over an existing file

Options:
  --only NAMES   Start only these services and what they depend on, for example api,web
  --group NAMES  Start only the services of these groups and what they depend on
  --log-dir DIR  Also write the output of each service to DIR/NAME.log
  --plain        Print logs as lines instead of opening the screen
  --gui          Open a window (needs a build with the gui feature)
  --choose       Open a window that asks for CONFIG and shows its services before it starts them
  -h, --help     Show this help
  -V, --version  Show the version";

const DEFAULT_CONFIG: &str = "caravan-services.toml";
const CHECK: &str = "check";
const INIT: &str = "init";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Run(RunOptions),
    Check { config_path: PathBuf, selection: Selection },
    Init { config_path: PathBuf },
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RunOptions {
    pub config_path: PathBuf,
    pub screen: Screen,
    pub selection: Selection,
    pub log_directory: Option<PathBuf>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            config_path: PathBuf::from(DEFAULT_CONFIG),
            screen: Screen::Auto,
            selection: Selection::default(),
            log_directory: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Interactive when attached to a terminal, plain lines otherwise.
    Auto,
    Plain,
    Window,
    /// A window that asks for the config file first.
    Chooser,
}

/// How the program was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    CommandLine,
    /// A double click gives no arguments and no useful directory.
    DoubleClick,
}

pub fn parse(args: impl Iterator<Item = OsString>, origin: Origin) -> Result<Command, String> {
    let mut args = args.peekable();
    if origin == Origin::DoubleClick && args.peek().is_none() {
        return Ok(Command::Run(RunOptions { screen: Screen::Chooser, ..RunOptions::default() }));
    }
    let subcommand = args.next_if(|arg| arg == CHECK || arg == INIT);
    let mut options = RunOptions::default();
    let mut has_config_path = false;
    while let Some(arg) = args.next() {
        let (option, attached_value) = split_option(&arg);
        let mut value = || {
            let value = attached_value.clone().or_else(|| args.next());
            value.filter(|value| !value.is_empty()).ok_or_else(|| format!("{option} needs a value"))
        };
        match option.as_str() {
            "--only" => options.selection.services.extend(names(&value()?)?),
            "--group" => options.selection.groups.extend(names(&value()?)?),
            "--log-dir" => options.log_directory = Some(PathBuf::from(value()?)),
            _ if attached_value.is_some() => return Err(format!("unknown option {option}")),
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--plain" => options.screen = choose_screen(options.screen, Screen::Plain)?,
            "--gui" => options.screen = choose_screen(options.screen, Screen::Window)?,
            "--choose" => options.screen = choose_screen(options.screen, Screen::Chooser)?,
            _ if option.starts_with('-') => return Err(format!("unknown option {option}")),
            _ if has_config_path => return Err("only one config file can be given".to_string()),
            _ => {
                options.config_path = PathBuf::from(arg);
                has_config_path = true;
            }
        }
    }
    if options.screen == Screen::Chooser && has_config_path {
        return Err("--choose asks for the config file, so none can be given".to_string());
    }
    match subcommand {
        Some(name) if name == CHECK => check_command(options),
        Some(_) => init_command(options),
        None => Ok(Command::Run(options)),
    }
}

/// Splits `--option=value`. Everything else, also a path with `=` in it, stays whole.
fn split_option(arg: &OsString) -> (String, Option<OsString>) {
    match arg.to_str().and_then(|text| text.split_once('=')) {
        Some((option, value)) if option.starts_with("--") => (option.to_string(), Some(value.into())),
        _ => (arg.to_string_lossy().into_owned(), None),
    }
}

fn names(list: &OsString) -> Result<Vec<String>, String> {
    let list = list.to_str().ok_or("names must be valid UTF-8")?;
    let names: Vec<String> = list.split(',').map(|name| name.trim().to_string()).collect();
    if names.iter().any(String::is_empty) {
        return Err("names must be separated by single commas".to_string());
    }
    Ok(names)
}

fn choose_screen(current: Screen, wanted: Screen) -> Result<Screen, String> {
    if current != Screen::Auto && current != wanted {
        return Err("--plain, --gui and --choose cannot be used together".to_string());
    }
    Ok(wanted)
}

fn check_command(options: RunOptions) -> Result<Command, String> {
    let RunOptions { config_path, screen, selection, log_directory } = options;
    if screen != Screen::Auto || log_directory.is_some() {
        return Err("check starts nothing, so it takes only --only, --group and a config file".to_string());
    }
    Ok(Command::Check { config_path, selection })
}

fn init_command(options: RunOptions) -> Result<Command, String> {
    let RunOptions { config_path, screen, selection, log_directory } = options;
    if screen != Screen::Auto || selection != Selection::default() || log_directory.is_some() {
        return Err("init takes only the name of the new file".to_string());
    }
    Ok(Command::Init { config_path })
}
