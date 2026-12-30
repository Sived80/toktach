//! A recipe describes how to read one source: what to call and which fields to pull out.
//!
//! The format is deliberately poor: a fixed list of transforms, exact paths (a whole segment `*`
//! stands for every element of a list, to count or add them), no conditions, no
//! loops, no expressions. Unknown keys and unknown transforms are errors, so a recipe can never
//! grow into a small programming language.

use crate::cost::Cost;
use crate::extract::{number_of, parse_instant, text_of};
use crate::quota::{
    percent_used, percent_used_from_fraction_left, percent_used_from_percent_left, Limit,
};
use crate::ratelimit::header_value;
use crate::window::{classify_window, WindowKind};
use serde_json::{Map, Value};
use std::fmt;

const RECIPE_KEYS: [&str; 2] = ["id", "fields"];
const FIELD_KEYS: [&str; 4] = ["name", "json", "header", "transform"];

/// The cap on what a recipe can be: a closed list of
/// transforms and fixed sizes. Going beyond it needs the user's yes, never a quiet addition.
pub const MAX_FIELDS: usize = 32;
pub const MAX_POINTER_LEN: usize = 200;
pub const MAX_NAME_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeError {
    NotAnObject,
    MissingKey(String),
    UnknownKey(String),
    UnknownTransform(String),
    UnknownSource(String),
    BadValue(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A value in the JSON body, by exact JSON Pointer.
    Json(String),
    /// A response header, by name.
    Header(String),
}

/// The fixed list of things a recipe may do with a raw value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    Number,
    PercentUsed,
    PercentFromFractionLeft,
    PercentFromPercentLeft,
    InstantUnix,
    Text,
    WindowFromSeconds,
    /// How many elements a path with * matched (needs a * in the path).
    Count,
    /// Sum of the numbers a path with * matched (needs a * in the path).
    Sum,
    /// Each text, number or instant that a path with * matched, in order.
    Texts,
    Numbers,
    Instants,
}

/// The names a recipe may use, one per transform: the only place that maps text to a transform.
pub const TRANSFORM_NAMES: [(&str, Transform); 12] = [
    ("number", Transform::Number),
    ("percent_used", Transform::PercentUsed),
    (
        "percent_from_fraction_left",
        Transform::PercentFromFractionLeft,
    ),
    (
        "percent_from_percent_left",
        Transform::PercentFromPercentLeft,
    ),
    ("instant_unix", Transform::InstantUnix),
    ("text", Transform::Text),
    ("window_from_seconds", Transform::WindowFromSeconds),
    ("count", Transform::Count),
    ("sum", Transform::Sum),
    ("texts", Transform::Texts),
    ("numbers", Transform::Numbers),
    ("instants", Transform::Instants),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub source: Source,
    pub transform: Transform,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub id: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, PartialEq)]
pub enum Reading {
    Number(f64),
    /// A number worked out here from partial sources, never given by the service.
    Estimate(f64),
    Percent(f64),
    Instant(i64),
    Text(String),
    Texts(Vec<String>),
    Numbers(Vec<f64>),
    Instants(Vec<i64>),
    Window(WindowKind),
    Limit(Limit),
    /// What the tokens would cost at public prices.
    Cost(Cost),
}

impl fmt::Debug for Reading {
    /// Text comes from the answer as it is, so diagnostics show only its length.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => f.debug_tuple("Number").field(number).finish(),
            Self::Estimate(number) => f.debug_tuple("Estimate").field(number).finish(),
            Self::Percent(percent) => f.debug_tuple("Percent").field(percent).finish(),
            Self::Instant(seconds) => f.debug_tuple("Instant").field(seconds).finish(),
            Self::Text(text) => write!(f, "Text(<{} characters>)", text.chars().count()),
            Self::Texts(texts) => write!(f, "Texts(<{}>)", texts.len()),
            Self::Numbers(numbers) => f.debug_tuple("Numbers").field(numbers).finish(),
            Self::Instants(instants) => f.debug_tuple("Instants").field(instants).finish(),
            Self::Window(kind) => f.debug_tuple("Window").field(kind).finish(),
            Self::Limit(limit) => f.debug_tuple("Limit").field(limit).finish(),
            Self::Cost(cost) => f.debug_tuple("Cost").field(cost).finish(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    pub readings: Vec<(String, Reading)>,
    /// Fields that could not be read: shown as absent, never invented.
    pub missing: Vec<String>,
    /// Limits among the missing ones whose reset has passed: their percentage is no longer true.
    pub expired: Vec<Limit>,
}

// ---------------------------------------------------------------- parsing

fn reject_unknown_keys(object: &Map<String, Value>, allowed: &[&str]) -> Result<(), RecipeError> {
    match object.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(RecipeError::UnknownKey(key.clone())),
        None => Ok(()),
    }
}

fn required<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a Value, RecipeError> {
    object
        .get(key)
        .ok_or_else(|| RecipeError::MissingKey(key.into()))
}

fn required_text(object: &Map<String, Value>, key: &str) -> Result<String, RecipeError> {
    match required(object, key)?.as_str().map(str::trim) {
        Some(text) if !text.is_empty() => Ok(text.to_string()),
        _ => Err(RecipeError::BadValue(key.into())),
    }
}

fn parse_transform(text: &str) -> Result<Transform, RecipeError> {
    TRANSFORM_NAMES
        .iter()
        .find(|(name, _)| *name == text)
        .map(|(_, transform)| *transform)
        .ok_or_else(|| RecipeError::UnknownTransform(text.into()))
}

/// Text of a key, refused when longer than `max` characters.
fn bounded_text(object: &Map<String, Value>, key: &str, max: usize) -> Result<String, RecipeError> {
    let text = required_text(object, key)?;
    if text.chars().count() > max {
        return Err(RecipeError::BadValue(key.into()));
    }
    Ok(text)
}

fn parse_source(name: &str, object: &Map<String, Value>) -> Result<Source, RecipeError> {
    match (object.contains_key("json"), object.contains_key("header")) {
        (true, false) => {
            let pointer = bounded_text(object, "json", MAX_POINTER_LEN)?;
            if pointer.starts_with('/') {
                Ok(Source::Json(pointer))
            } else {
                Err(RecipeError::BadValue("json".into()))
            }
        }
        (false, true) => Ok(Source::Header(bounded_text(
            object,
            "header",
            MAX_POINTER_LEN,
        )?)),
        _ => Err(RecipeError::UnknownSource(name.into())),
    }
}

/// The segments of a JSON Pointer, with the escapes (~1 and ~0) already undone.
fn segments(pointer: &str) -> Vec<String> {
    pointer
        .strip_prefix('/')
        .unwrap_or_default()
        .split('/')
        .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
        .collect()
}

fn has_wildcard(pointer: &str) -> bool {
    segments(pointer).iter().any(|segment| segment == "*")
}

fn is_aggregate(kind: Transform) -> bool {
    matches!(
        kind,
        Transform::Count
            | Transform::Sum
            | Transform::Texts
            | Transform::Numbers
            | Transform::Instants
    )
}

/// A path with * and an aggregate transform go together, or not at all.
fn check_shape(source: &Source, kind: Transform) -> Result<(), RecipeError> {
    let wildcard = matches!(source, Source::Json(pointer) if has_wildcard(pointer));
    if wildcard == is_aggregate(kind) {
        Ok(())
    } else {
        Err(RecipeError::BadValue("transform".into()))
    }
}

fn parse_field(value: &Value) -> Result<Field, RecipeError> {
    let object = value.as_object().ok_or(RecipeError::NotAnObject)?;
    reject_unknown_keys(object, &FIELD_KEYS)?;
    let name = bounded_text(object, "name", MAX_NAME_LEN)?;
    let source = parse_source(&name, object)?;
    let transform = parse_transform(&required_text(object, "transform")?)?;
    check_shape(&source, transform)?;
    Ok(Field {
        name,
        source,
        transform,
    })
}

pub fn parse_recipe(value: &Value) -> Result<Recipe, RecipeError> {
    let object = value.as_object().ok_or(RecipeError::NotAnObject)?;
    reject_unknown_keys(object, &RECIPE_KEYS)?;
    let id = required_text(object, "id")?;
    let items = required(object, "fields")?
        .as_array()
        .filter(|items| items.len() <= MAX_FIELDS)
        .ok_or_else(|| RecipeError::BadValue("fields".into()))?;
    let fields = items.iter().map(parse_field).collect::<Result<_, _>>()?;
    Ok(Recipe { id, fields })
}

// ---------------------------------------------------------------- applying

fn raw_value(source: &Source, body: Option<&Value>, headers: &[(&str, &str)]) -> Option<Value> {
    match source {
        Source::Json(pointer) => body?.pointer(pointer).cloned(),
        Source::Header(name) => header_value(headers, name).map(|text| Value::String(text.into())),
    }
}

fn transform(kind: Transform, value: &Value) -> Option<Reading> {
    match kind {
        Transform::Number => number_of(value).map(Reading::Number),
        Transform::PercentUsed => number_of(value)
            .and_then(|used| percent_used(used, 100.0))
            .map(Reading::Percent),
        Transform::PercentFromFractionLeft => number_of(value)
            .and_then(percent_used_from_fraction_left)
            .map(Reading::Percent),
        Transform::PercentFromPercentLeft => number_of(value)
            .and_then(percent_used_from_percent_left)
            .map(Reading::Percent),
        Transform::InstantUnix => parse_instant(value).map(Reading::Instant),
        Transform::Text => text_of(value).map(|text| Reading::Text(text.into())),
        Transform::WindowFromSeconds => number_of(value)
            .filter(|seconds| *seconds >= 0.0)
            .map(|seconds| Reading::Window(classify_window(seconds as u64))),
        Transform::Count
        | Transform::Sum
        | Transform::Texts
        | Transform::Numbers
        | Transform::Instants => None,
    }
}

fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key),
        Value::Array(items) => key.parse::<usize>().ok().and_then(|index| items.get(index)),
        _ => None,
    }
}

/// Every value a path with * matches. Strict: a list that is missing, or an element that lacks
/// the rest of the path, makes the whole answer absent instead of a smaller number.
fn expand<'a>(value: &'a Value, path: &[String]) -> Option<Vec<&'a Value>> {
    let Some((first, rest)) = path.split_first() else {
        return Some(vec![value]);
    };
    if first != "*" {
        return expand(child(value, first)?, rest);
    }
    let mut all = Vec::new();
    for item in value.as_array()? {
        all.extend(expand(item, rest)?);
    }
    Some(all)
}

/// Every item as a value, or nothing when one is not.
fn all<T>(items: &[&Value], read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    items.iter().map(|item| read(item)).collect()
}

fn aggregate(kind: Transform, items: &[&Value]) -> Option<Reading> {
    match kind {
        Transform::Count => Some(Reading::Number(items.len() as f64)),
        // Starts from a plain 0.0: the sum of nothing in std starts from -0.0, which prints "-0".
        Transform::Sum => items
            .iter()
            .try_fold(0.0, |total, item| {
                number_of(item).map(|number| total + number)
            })
            .map(Reading::Number),
        Transform::Texts => all(items, |item| text_of(item).map(String::from)).map(Reading::Texts),
        Transform::Numbers => all(items, number_of).map(Reading::Numbers),
        Transform::Instants => all(items, parse_instant).map(Reading::Instants),
        _ => None,
    }
}

fn read_field(field: &Field, body: Option<&Value>, headers: &[(&str, &str)]) -> Option<Reading> {
    if let Source::Json(pointer) = &field.source {
        if has_wildcard(pointer) {
            let items = expand(body?, &segments(pointer))?;
            return aggregate(field.transform, &items);
        }
    }
    raw_value(&field.source, body, headers).and_then(|value| transform(field.transform, &value))
}

/// Apply a recipe to a response: the JSON body (if any) and the headers.
pub fn apply(recipe: &Recipe, body: Option<&Value>, headers: &[(&str, &str)]) -> Outcome {
    let mut outcome = Outcome::default();
    for field in &recipe.fields {
        match read_field(field, body, headers) {
            Some(reading) => outcome.readings.push((field.name.clone(), reading)),
            None => outcome.missing.push(field.name.clone()),
        }
    }
    outcome
}
