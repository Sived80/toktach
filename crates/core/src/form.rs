//! Checks shared by the declarations of the catalog that have a closed form: unknown keys are
//! errors, names are plain, paths are exact and lists have a fixed size.

use crate::recipe::{MAX_NAME_LEN, MAX_POINTER_LEN};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// The key that cannot be used.
pub(crate) type Bad = String;

pub(crate) fn object<'a>(
    value: Option<&'a Value>,
    key: &str,
) -> Result<&'a Map<String, Value>, Bad> {
    value.and_then(Value::as_object).ok_or_else(|| key.into())
}

pub(crate) fn only_keys(
    object: &Map<String, Value>,
    allowed: &[&str],
    name: &str,
) -> Result<(), Bad> {
    if object.keys().all(|key| allowed.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(name.into())
    }
}

/// The text of a key when it passes the check.
pub(crate) fn text(
    object: &Map<String, Value>,
    key: &str,
    good: fn(&str) -> bool,
) -> Result<String, Bad> {
    object
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| good(text))
        .map(str::to_string)
        .ok_or_else(|| key.into())
}

pub(crate) fn is_name(text: &str) -> bool {
    (1..=MAX_NAME_LEN).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

pub(crate) fn is_pointer(text: &str) -> bool {
    text.starts_with('/')
        && text.chars().count() <= MAX_POINTER_LEN
        && !text.split('/').any(|segment| segment == "*")
}

/// The items of a list with at least one and at most `max` of them, all different.
pub(crate) fn list<T: std::hash::Hash + Eq + Clone>(
    object: &Map<String, Value>,
    key: &str,
    max: usize,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, Bad> {
    let items: Option<Vec<T>> = object
        .get(key)
        .and_then(Value::as_array)
        .and_then(|items| items.iter().map(read).collect());
    items
        .filter(|items| (1..=max).contains(&items.len()))
        .filter(|items| items.iter().cloned().collect::<HashSet<T>>().len() == items.len())
        .ok_or_else(|| key.into())
}

pub(crate) fn pointer(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| is_pointer(text))
        .map(str::to_string)
}
