//! Reading single values out of a JSON response by exact path (JSON Pointer).
//!
//! The paths are plain pointers such as `/five_hour/utilization`: no wildcards and no filters,
//! on purpose, so a recipe can never grow into a small programming language.

use crate::instant;
use serde_json::{Number, Value};

fn finite(number: f64) -> Option<f64> {
    number.is_finite().then_some(number)
}

/// A finite number: a JSON number or a numeric string.
pub fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().and_then(finite),
        Value::String(text) => text.trim().parse::<f64>().ok().and_then(finite),
        _ => None,
    }
}

/// A non-empty string.
pub fn text_of(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.trim().is_empty())
}

/// A finite number at `pointer`.
pub fn number_at(root: &Value, pointer: &str) -> Option<f64> {
    number_of(root.pointer(pointer)?)
}

/// A non-empty string at `pointer`.
pub fn text_at<'a>(root: &'a Value, pointer: &str) -> Option<&'a str> {
    text_of(root.pointer(pointer)?)
}

/// What a row says about a count of things.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Count {
    /// Nothing at the pointer, or null.
    Missing,
    /// Something that cannot be a count: negative, with a fraction, or not a number.
    Invalid,
    Whole(f64),
}

/// The count at `pointer`.
pub fn count_at(root: &Value, pointer: &str) -> Count {
    match root.pointer(pointer) {
        None | Some(Value::Null) => Count::Missing,
        Some(value) => number_of(value)
            .filter(|number| *number >= 0.0 && number.fract() == 0.0)
            .map_or(Count::Invalid, Count::Whole),
    }
}

/// Preserve integer seconds exactly; fractional numeric seconds must fit the signed range.
fn unix_seconds(number: &Number) -> Option<i64> {
    if let Some(seconds) = number.as_i64() {
        return (seconds >= 0).then_some(seconds);
    }
    number
        .as_f64()
        .filter(|seconds| {
            seconds.is_finite() && *seconds >= 0.0 && *seconds < 9_223_372_036_854_775_808.0
        })
        .map(|seconds| seconds.floor() as i64)
}

/// Whole Unix seconds: RFC 3339 or a non-negative numeric value fitting i64.
/// Fractions are floored; timezone offsets are normalized.
pub fn parse_instant(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => instant::unix_seconds(text.trim()),
        Value::Number(number) => unix_seconds(number),
        _ => None,
    }
}

/// The instant at `pointer`.
pub fn instant_at(root: &Value, pointer: &str) -> Option<i64> {
    parse_instant(root.pointer(pointer)?)
}
