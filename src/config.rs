use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use toml::de::DeTable;

use crate::start_order::{Dependencies, start_order};
use document::{Field, Fields, error_at_line, parse_document};

mod document;
#[cfg(test)]
mod tests;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_SERVICES: usize = 64;
const MAX_NAME_CHARS: usize = 32;
const TIMEOUT_SECS: RangeInclusive<u64> = 1..=3600;
const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(5);

const SERVICES: &str = "services";
const COMMAND: &str = "command";
const DIRECTORY: &str = "directory";
const ENVIRONMENT: &str = "environment";
const DEPENDS_ON: &str = "depends_on";
const READY_PORT: &str = "ready_port";
const READY_TIMEOUT: &str = "ready_timeout_secs";
const STOP_TIMEOUT: &str = "stop_timeout_secs";
const SERVICE_FIELDS: &[&str] =
    &[COMMAND, DIRECTORY, ENVIRONMENT, DEPENDS_ON, READY_PORT, READY_TIMEOUT, STOP_TIMEOUT];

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

pub struct Config {
    /// In start order.
    pub services: Vec<ServiceSpec>,
    pub source: ConfigSource,
}

/// The file as it was read at startup. Not `Debug`, because it may hold secrets.
pub struct ConfigSource {
    path: PathBuf,
    text: String,
}

impl ConfigSource {
    pub fn has_changed(&self) -> bool {
        read_limited(&self.path).as_ref() != Ok(&self.text)
    }
}

/// Reads and validates the file.
pub fn load(path: &Path) -> Result<Config, String> {
    let in_file = |problem: String| format!("{}: {problem}", path.display());
    let text = read_limited(path).map_err(in_file)?;
    let absolute = std::path::absolute(path).map_err(|error| in_file(error.to_string()))?;
    let base_directory = absolute.parent().unwrap_or(Path::new("/"));
    let services = parse(&text, base_directory).map_err(in_file)?;
    Ok(Config { services, source: ConfigSource { path: path.to_path_buf(), text } })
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
    let document = parse_document(text)?;
    let top = Fields::read(text, document.get_ref(), &[SERVICES])?;
    let services = top.get(SERVICES).ok_or("no services are defined")?.table()?;
    if services.is_empty() {
        return Err("no services are defined".to_string());
    }
    if services.len() > MAX_SERVICES {
        return Err(format!("more than {MAX_SERVICES} services are defined"));
    }
    let mut specs = BTreeMap::new();
    for (key, value) in services {
        let name = key.get_ref().as_ref();
        validate_name(name).map_err(|problem| error_at_line(text, key.span(), &problem))?;
        let Some(table) = value.get_ref().as_table() else {
            return Err(error_at_line(text, value.span(), "a service must be a table"));
        };
        let in_service = |problem: String| format!("service {name:?}: {problem}");
        let fields = Fields::read(text, table, SERVICE_FIELDS).map_err(in_service)?;
        let spec = read_service(name, &fields, base_directory).map_err(in_service)?;
        check_dependencies_exist(&fields, services).map_err(in_service)?;
        specs.insert(name.to_string(), spec);
    }
    check_ports_differ(&specs)?;
    into_start_order(specs)
}

fn validate_name(name: &str) -> Result<(), String> {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.len() > MAX_NAME_CHARS || !name.chars().all(is_allowed) {
        return Err(format!("a service name must be 1 to {MAX_NAME_CHARS} letters, digits, '-', '_' or '.'"));
    }
    Ok(())
}

fn read_service(name: &str, fields: &Fields, base_directory: &Path) -> Result<ServiceSpec, String> {
    let ready_port = fields.get(READY_PORT).map(read_port).transpose()?;
    Ok(ServiceSpec {
        name: name.to_string(),
        command: read_command(fields)?,
        directory: read_directory(fields, base_directory)?,
        environment: fields.get(ENVIRONMENT).map(read_environment).transpose()?.unwrap_or_default(),
        depends_on: read_dependencies(fields)?.into_iter().map(str::to_string).collect(),
        ready_port,
        ready_timeout: read_timeout(fields, READY_TIMEOUT, DEFAULT_READY_TIMEOUT)?,
        stop_timeout: read_timeout(fields, STOP_TIMEOUT, DEFAULT_STOP_TIMEOUT)?,
    })
}

fn read_command(fields: &Fields) -> Result<String, String> {
    let field = fields.get(COMMAND).ok_or("command is missing")?;
    let command = field.string()?;
    if command.trim().is_empty() {
        return Err(field.error("is empty"));
    }
    if command.contains('\0') {
        return Err(field.error("contains a NUL character"));
    }
    Ok(command.to_string())
}

fn read_directory(fields: &Fields, base_directory: &Path) -> Result<PathBuf, String> {
    let Some(field) = fields.get(DIRECTORY) else {
        return Ok(base_directory.to_path_buf());
    };
    let directory = base_directory.join(field.string()?);
    if !directory.is_dir() {
        return Err(field.error("does not exist"));
    }
    Ok(directory)
}

fn read_port(field: &Field) -> Result<u16, String> {
    let port = field.integer(1..=u16::MAX.into())?;
    u16::try_from(port).map_err(|_| field.error("is too large"))
}

fn read_timeout(fields: &Fields, name: &str, default: Duration) -> Result<Duration, String> {
    match fields.get(name) {
        Some(field) => field.integer(TIMEOUT_SECS).map(Duration::from_secs),
        None => Ok(default),
    }
}

fn read_environment(field: &Field) -> Result<BTreeMap<String, String>, String> {
    let mut environment = BTreeMap::new();
    for (key, value) in field.table()? {
        let name = key.get_ref();
        if name.is_empty() || name.contains(['=', '\0']) {
            return Err(field.error("has a name that is not valid"));
        }
        let Some(value) = value.get_ref().as_str() else {
            return Err(field.error("has a value that is not a string in quotes"));
        };
        if value.contains('\0') {
            return Err(field.error("has a value with a NUL character"));
        }
        environment.insert(name.to_string(), value.to_string());
    }
    Ok(environment)
}

fn read_dependencies<'a>(fields: &Fields<'a>) -> Result<Vec<&'a str>, String> {
    fields.get(DEPENDS_ON).map_or(Ok(Vec::new()), Field::strings)
}

fn check_dependencies_exist(fields: &Fields, services: &DeTable) -> Result<(), String> {
    let Some(field) = fields.get(DEPENDS_ON) else { return Ok(()) };
    let is_defined = |name: &str| services.keys().any(|key| key.get_ref() == name);
    if !field.strings()?.into_iter().all(is_defined) {
        return Err(field.error("names a service that is not defined"));
    }
    Ok(())
}

/// With a shared port, one service would look ready because of the other.
fn check_ports_differ(specs: &BTreeMap<String, ServiceSpec>) -> Result<(), String> {
    let mut owners = BTreeMap::new();
    for (name, spec) in specs {
        let Some(port) = spec.ready_port else { continue };
        if let Some(owner) = owners.insert(port, name) {
            return Err(format!("services {owner:?} and {name:?} have the same ready_port {port}"));
        }
    }
    Ok(())
}

fn into_start_order(mut specs: BTreeMap<String, ServiceSpec>) -> Result<Vec<ServiceSpec>, String> {
    let order: Vec<String> = {
        let order = start_order(&dependencies_by_name(&specs))
            .map_err(|cycle| format!("dependency cycle: {}", cycle.join(" -> ")))?;
        order.into_iter().map(str::to_string).collect()
    };
    Ok(order.iter().filter_map(|name| specs.remove(name)).collect())
}

fn dependencies_by_name(specs: &BTreeMap<String, ServiceSpec>) -> Dependencies<'_> {
    let mut dependencies = Dependencies::new();
    for (name, spec) in specs {
        dependencies.insert(name, spec.depends_on.iter().map(String::as_str).collect());
    }
    dependencies
}
