use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::start_order::{Dependencies, start_order};

#[cfg(test)]
mod tests;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_SERVICES: usize = 64;
const MAX_NAME_CHARS: usize = 32;
const TIMEOUT_SECS: RangeInclusive<u64> = 1..=3600;
const DEFAULT_READY_TIMEOUT_SECS: u64 = 30;
const DEFAULT_STOP_TIMEOUT_SECS: u64 = 5;

/// A validated service. Not `Debug`, because the environment may hold secrets.
#[derive(Clone)]
pub struct ServiceSpec {
    pub name: String,
    pub command: String,
    pub directory: PathBuf,
    pub environment: BTreeMap<String, String>,
    pub depends_on: Vec<String>,
    pub ready_port: Option<u16>,
    pub ready_timeout: Duration,
    pub stop_timeout: Duration,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    services: BTreeMap<String, RawService>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawService {
    command: String,
    directory: Option<PathBuf>,
    /// Kept as raw values so that a wrong type is reported without echoing the value.
    #[serde(default)]
    environment: BTreeMap<String, toml::Value>,
    #[serde(default)]
    depends_on: Vec<String>,
    ready_port: Option<u16>,
    #[serde(default = "default_ready_timeout")]
    ready_timeout_secs: u64,
    #[serde(default = "default_stop_timeout")]
    stop_timeout_secs: u64,
}

fn default_ready_timeout() -> u64 {
    DEFAULT_READY_TIMEOUT_SECS
}

fn default_stop_timeout() -> u64 {
    DEFAULT_STOP_TIMEOUT_SECS
}

/// Reads and validates the file. The services are returned in start order.
pub fn load(path: &Path) -> Result<Vec<ServiceSpec>, String> {
    let in_file = |problem: String| format!("{}: {problem}", path.display());
    let text = read_limited(path).map_err(in_file)?;
    let absolute = std::path::absolute(path).map_err(|error| in_file(error.to_string()))?;
    let base_directory = absolute.parent().unwrap_or(Path::new("/"));
    parse(&text, base_directory).map_err(in_file)
}

fn read_limited(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut text = String::new();
    file.take(MAX_CONFIG_BYTES + 1).read_to_string(&mut text).map_err(|error| error.to_string())?;
    if text.len() as u64 > MAX_CONFIG_BYTES {
        return Err(format!("the file is larger than {MAX_CONFIG_BYTES} bytes"));
    }
    Ok(text)
}

fn parse(text: &str, base_directory: &Path) -> Result<Vec<ServiceSpec>, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|error| describe_toml_error(text, &error))?;
    if raw.services.is_empty() {
        return Err("no services are defined".to_string());
    }
    if raw.services.len() > MAX_SERVICES {
        return Err(format!("more than {MAX_SERVICES} services are defined"));
    }
    let mut specs = BTreeMap::new();
    for (name, service) in raw.services {
        let spec = validate(&name, service, base_directory)
            .map_err(|problem| format!("service {name:?}: {problem}"))?;
        specs.insert(name, spec);
    }
    into_start_order(specs)
}

/// The full error text quotes the source line, which may hold a secret.
fn describe_toml_error(text: &str, error: &toml::de::Error) -> String {
    let Some(before_error) = error.span().and_then(|span| text.get(..span.start)) else {
        return error.message().to_string();
    };
    let line = before_error.matches('\n').count() + 1;
    format!("line {line}: {}", error.message())
}

fn validate(name: &str, raw: RawService, base_directory: &Path) -> Result<ServiceSpec, String> {
    validate_name(name)?;
    if raw.command.trim().is_empty() {
        return Err("command is empty".to_string());
    }
    if raw.command.contains('\0') {
        return Err("command contains a NUL character".to_string());
    }
    if raw.ready_port == Some(0) {
        return Err("ready_port cannot be 0".to_string());
    }
    let directory = match raw.directory {
        Some(directory) => base_directory.join(directory),
        None => base_directory.to_path_buf(),
    };
    if !directory.is_dir() {
        return Err(format!("directory {} does not exist", directory.display()));
    }
    Ok(ServiceSpec {
        name: name.to_string(),
        command: raw.command,
        directory,
        environment: validate_environment(raw.environment)?,
        depends_on: raw.depends_on,
        ready_port: raw.ready_port,
        ready_timeout: validate_timeout("ready_timeout_secs", raw.ready_timeout_secs)?,
        stop_timeout: validate_timeout("stop_timeout_secs", raw.stop_timeout_secs)?,
    })
}

fn validate_name(name: &str) -> Result<(), String> {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.len() > MAX_NAME_CHARS || !name.chars().all(is_allowed) {
        return Err(format!("the name must be 1 to {MAX_NAME_CHARS} letters, digits, '-', '_' or '.'"));
    }
    Ok(())
}

fn validate_timeout(field: &str, seconds: u64) -> Result<Duration, String> {
    if !TIMEOUT_SECS.contains(&seconds) {
        return Err(format!("{field} must be between {} and {}", TIMEOUT_SECS.start(), TIMEOUT_SECS.end()));
    }
    Ok(Duration::from_secs(seconds))
}

fn validate_environment(raw: BTreeMap<String, toml::Value>) -> Result<BTreeMap<String, String>, String> {
    let mut environment = BTreeMap::new();
    for (key, value) in raw {
        if key.is_empty() || key.contains(['=', '\0']) {
            return Err(format!("environment name {key:?} is not valid"));
        }
        let toml::Value::String(value) = value else {
            return Err(format!("environment value of {key} must be a string in quotes"));
        };
        if value.contains('\0') {
            return Err(format!("environment value of {key} contains a NUL character"));
        }
        environment.insert(key, value);
    }
    Ok(environment)
}

fn into_start_order(mut specs: BTreeMap<String, ServiceSpec>) -> Result<Vec<ServiceSpec>, String> {
    let order: Vec<String> = {
        let dependencies = known_dependencies(&specs)?;
        let order = start_order(&dependencies)
            .map_err(|cycle| format!("dependency cycle: {}", cycle.join(" -> ")))?;
        order.into_iter().map(str::to_string).collect()
    };
    Ok(order.iter().filter_map(|name| specs.remove(name)).collect())
}

fn known_dependencies(specs: &BTreeMap<String, ServiceSpec>) -> Result<Dependencies<'_>, String> {
    let mut dependencies = Dependencies::new();
    for (name, spec) in specs {
        if let Some(unknown) = spec.depends_on.iter().find(|dependency| !specs.contains_key(*dependency)) {
            return Err(format!("service {name:?}: depends on unknown service {unknown:?}"));
        }
        dependencies.insert(name, spec.depends_on.iter().map(String::as_str).collect());
    }
    Ok(dependencies)
}
