//! What the commands share: reading flags, and why a command stops.

use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgsError {
    /// Built with `unknown_flag`, so that it never repeats a value typed by mistake.
    UnknownFlag(String),
    MissingValue(String),
    MissingFlag(String),
    BadNumber(String),
    /// The flag is known but its value is not in the form it needs.
    BadValue(String),
    Conflict(String),
}

#[derive(Debug)]
pub enum RunError {
    Args(ArgsError),
    Io(io::ErrorKind),
}

/// The name of an unknown flag without any `=value`; text that does not look like a flag can be a
/// key or a path, so it is replaced by a fixed text.
pub(crate) fn unknown_flag(text: &str) -> ArgsError {
    let name = text.split('=').next().unwrap_or_default();
    let looks_like_a_flag = name.strip_prefix("--").is_some_and(|rest| {
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    });
    ArgsError::UnknownFlag(if looks_like_a_flag {
        name.into()
    } else {
        "<not a flag>".into()
    })
}

pub(crate) fn parse_number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, ArgsError> {
    text.parse().map_err(|_| ArgsError::BadNumber(flag.into()))
}

pub(crate) fn require<T>(value: Option<T>, flag: &str) -> Result<T, ArgsError> {
    value.ok_or_else(|| ArgsError::MissingFlag(flag.into()))
}

pub(crate) fn next_value<'a>(
    items: &mut impl Iterator<Item = &'a String>,
    flag: &str,
) -> Result<String, ArgsError> {
    items
        .next()
        .cloned()
        .ok_or_else(|| ArgsError::MissingValue(flag.into()))
}
