//! Reads `NAME=value` files. Errors give the line but never quote it, because it may be a secret.

use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const COMMENT: char = '#';
const EXPORT: &str = "export ";
const QUOTES: [char; 2] = ['"', '\''];

pub fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut environment = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(COMMENT) {
            continue;
        }
        let (name, value) = read_line(line).ok_or_else(|| format!("line {} is not NAME=value", index + 1))?;
        environment.insert(name.to_string(), value.to_string());
    }
    Ok(environment)
}

fn read_line(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.strip_prefix(EXPORT).unwrap_or(line).split_once('=')?;
    let name = name.trim();
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if name.is_empty() || !name.chars().all(is_allowed) || value.contains('\0') {
        return None;
    }
    Some((name, read_value(value.trim())?))
}

/// A quoted value is taken as it is. Without quotes, a comment may follow after a space.
fn read_value(value: &str) -> Option<&str> {
    if let Some(quote) = value.chars().next().filter(|first| QUOTES.contains(first)) {
        let (quoted, rest) = value[1..].split_once(quote)?;
        let rest = rest.trim();
        return (rest.is_empty() || rest.starts_with(COMMENT)).then_some(quoted);
    }
    let end = value.find(" #").unwrap_or(value.len());
    Some(value[..end].trim_end())
}
