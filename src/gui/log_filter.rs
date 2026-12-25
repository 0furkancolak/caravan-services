//! Decides which lines of a log are shown, and which of them look like errors.

use regex::{Regex, RegexBuilder};

#[cfg(test)]
mod tests;

const MAX_PATTERN_BYTES: usize = 1024 * 1024;
/// In lowercase.
const ERROR_WORDS: [&str; 6] = ["error", "fatal", "panic", "exception", "traceback", "failed"];

/// Text between two slashes is a regular expression, everything else is taken literally.
/// Upper and lower case count as the same.
#[derive(Default)]
pub struct LogFilter {
    query: String,
    pattern: Option<Regex>,
}

impl LogFilter {
    /// The error is short enough to stand next to the search field.
    pub fn parse(query: &str) -> Result<Self, &'static str> {
        if query.is_empty() {
            return Ok(Self::default());
        }
        let expression = query.strip_prefix('/').and_then(|rest| rest.strip_suffix('/'));
        let source = expression.map_or_else(|| regex::escape(query), str::to_string);
        let pattern = RegexBuilder::new(&source).case_insensitive(true).size_limit(MAX_PATTERN_BYTES).build();
        let pattern = pattern.map_err(|_| "not a valid pattern")?;
        Ok(Self { query: query.to_string(), pattern: Some(pattern) })
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn is_active(&self) -> bool {
        self.pattern.is_some()
    }

    pub fn matches(&self, text: &str) -> bool {
        self.pattern.as_ref().is_none_or(|pattern| pattern.is_match(text))
    }
}

pub fn looks_like_error(text: &str) -> bool {
    let text = text.to_lowercase();
    ERROR_WORDS.iter().any(|word| text.contains(word))
}
