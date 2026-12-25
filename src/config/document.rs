//! Reads typed values from TOML. Errors give the line and the field but never quote
//! the file, because any misplaced text in it may be a secret.

use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

use toml::Spanned;
use toml::de::{DeTable, DeValue};

pub fn parse_document(text: &str) -> Result<Spanned<DeTable<'_>>, String> {
    DeTable::parse(text).map_err(|error| match error.span() {
        Some(span) => error_at_line(text, span, error.message()),
        None => error.message().to_string(),
    })
}

pub fn error_at_line(text: &str, span: Range<usize>, problem: &str) -> String {
    let before = &text.as_bytes()[..span.start.min(text.len())];
    let line = before.iter().filter(|byte| **byte == b'\n').count() + 1;
    format!("line {line}: {problem}")
}

/// The fields of a table that allows only known names.
pub struct Fields<'a> {
    by_name: BTreeMap<&'static str, Field<'a>>,
}

impl<'a> Fields<'a> {
    pub fn read(
        text: &'a str,
        table: &'a DeTable<'a>,
        known_names: &'static [&'static str],
    ) -> Result<Self, String> {
        let mut by_name = BTreeMap::new();
        for (key, value) in table {
            let Some(name) = known_names.iter().find(|name| **name == key.get_ref()) else {
                let problem = format!("unknown field, expected one of: {}", known_names.join(", "));
                return Err(error_at_line(text, key.span(), &problem));
            };
            by_name.insert(*name, Field { text, name, value });
        }
        Ok(Self { by_name })
    }

    pub fn get(&self, name: &str) -> Option<&Field<'a>> {
        self.by_name.get(name)
    }
}

pub struct Field<'a> {
    text: &'a str,
    name: &'static str,
    value: &'a Spanned<DeValue<'a>>,
}

impl<'a> Field<'a> {
    pub fn error(&self, problem: &str) -> String {
        error_at_line(self.text, self.value.span(), &format!("{} {problem}", self.name))
    }

    pub fn string(&self) -> Result<&'a str, String> {
        self.value.get_ref().as_str().ok_or_else(|| self.error("must be a string in quotes"))
    }

    pub fn boolean(&self) -> Result<bool, String> {
        self.value.get_ref().as_bool().ok_or_else(|| self.error("must be true or false"))
    }

    pub fn strings(&self) -> Result<Vec<&'a str>, String> {
        let values = self.value.get_ref().as_array();
        values
            .and_then(|values| values.iter().map(|value| value.get_ref().as_str()).collect())
            .ok_or_else(|| self.error("must be a list of strings in quotes"))
    }

    pub fn integer(&self, allowed: RangeInclusive<u64>) -> Result<u64, String> {
        let integer = self.value.get_ref().as_integer();
        integer
            .and_then(|integer| u64::from_str_radix(integer.as_str(), integer.radix()).ok())
            .filter(|number| allowed.contains(number))
            .ok_or_else(|| {
                self.error(&format!("must be a number between {} and {}", allowed.start(), allowed.end()))
            })
    }

    pub fn table(&self) -> Result<&'a DeTable<'a>, String> {
        self.value.get_ref().as_table().ok_or_else(|| self.error("must be a table"))
    }
}
