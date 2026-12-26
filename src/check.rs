//! The commands that only look at a config file or write a new one.

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::Path;

use crate::config::{self, ReadyWhen, RestartPolicy, Selection, ServiceSpec};

#[cfg(test)]
mod tests;

#[cfg(unix)]
const SAMPLE: &str = include_str!("../example/caravan-services.toml");
/// The commands are written for `cmd`.
#[cfg(windows)]
const SAMPLE: &str = include_str!("../example/caravan-services-windows.toml");

/// Lists the services in start order. Commands and environment values are left out,
/// because they may hold secrets.
pub fn check(config_path: &Path, selection: Selection) -> Result<String, String> {
    let services = config::load(config_path, selection)?.services;
    let width = services.iter().map(|spec| spec.name.len()).max().unwrap_or_default();
    let mut text = format!("{} is valid. Order of the start:", config_path.display());
    for (index, spec) in services.iter().enumerate() {
        let line = format!("{:>3}. {:width$}  {}", index + 1, spec.name, describe(spec));
        let _ = write!(text, "\n{}", line.trim_end());
    }
    Ok(text)
}

/// What `check` and the window tell about a service before it is started.
pub fn describe(spec: &ServiceSpec) -> String {
    let mut facts = Vec::new();
    if !spec.depends_on.is_empty() {
        facts.push(format!("after {}", spec.depends_on.join(", ")));
    }
    match &spec.ready {
        ReadyWhen::Started => {}
        ReadyWhen::Passes(check) => facts.push(format!("ready on {}", check.describe())),
        ReadyWhen::Finished => facts.push("runs once".to_string()),
    }
    if let Some(interval) = spec.health_interval {
        facts.push(format!("checked every {} s", interval.as_secs()));
    }
    if spec.restart == RestartPolicy::OnFailure {
        facts.push("restarts on failure".to_string());
    }
    if !spec.watch.is_empty() {
        facts.push("restarts on file changes".to_string());
    }
    if !spec.groups.is_empty() {
        facts.push(format!("groups {}", spec.groups.join(", ")));
    }
    facts.join("; ")
}

pub fn init(config_path: &Path) -> Result<String, String> {
    let name = config_path.display();
    let file = OpenOptions::new().write(true).create_new(true).open(config_path);
    let mut file = file.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => format!("{name} already exists and was left as it is"),
        _ => format!("{name}: {error}"),
    })?;
    file.write_all(SAMPLE.as_bytes()).map_err(|error| format!("{name}: {error}"))?;
    Ok(format!("Wrote {name}. Try it with: caravan-services {name}"))
}
