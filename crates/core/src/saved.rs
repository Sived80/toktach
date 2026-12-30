//! What was read of a log as JSON, to be written and read again: instants, counts, names of models
//! and marks of the identities. Nothing the user or an AI wrote is in it.
//!
//! What comes back is checked: anything out of place gives `None`, and the log is read again.

use crate::conversation::LogState;
use crate::cost::is_model;
use crate::extract::Count;
use crate::jsonl::{Digest, Event, Identity};
use crate::limits::{Newest, NewestLimits};
use crate::quota::Limit;
use serde_json::{json, Value};

/// Parts of a saved row before its numbers.
const ROW_HEAD: usize = 5;

pub fn mark_to_saved(mark: u128) -> Value {
    format!("{mark:032x}").into()
}

pub fn mark_from_saved(value: &Value) -> Option<u128> {
    u128::from_str_radix(value.as_str().filter(|text| text.len() == 32)?, 16).ok()
}

/// A part that may be absent, which is written as null.
fn optional<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
    match value {
        Value::Null => Some(None),
        value => read(value).map(Some),
    }
}

fn name(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|name| is_model(name))
        .map(String::from)
}

fn list<const N: usize>(value: &Value) -> Option<&[Value; N]> {
    value.as_array()?.as_slice().try_into().ok()
}

fn count_to_saved(count: &Count) -> Value {
    match count {
        Count::Missing => Value::Null,
        Count::Invalid => false.into(),
        Count::Whole(number) => json!(number),
    }
}

fn count_from_saved(value: &Value) -> Option<Count> {
    match value {
        Value::Null => Some(Count::Missing),
        Value::Bool(false) => Some(Count::Invalid),
        value => value
            .as_f64()
            .filter(|n| *n >= 0.0 && n.fract() == 0.0)
            .map(Count::Whole),
    }
}

fn identity_to_saved(identity: &Identity) -> (Value, usize) {
    match identity {
        Identity::NotAsked => (false.into(), 0),
        Identity::Incomplete => (Value::Null, 0),
        Identity::Key { mark, bytes } => (mark_to_saved(*mark), *bytes),
    }
}

fn identity_from_saved(value: &Value, bytes: &Value) -> Option<Identity> {
    match value {
        Value::Bool(false) => Some(Identity::NotAsked),
        Value::Null => Some(Identity::Incomplete),
        value => Some(Identity::Key {
            mark: mark_from_saved(value)?,
            bytes: usize::try_from(bytes.as_u64()?).ok()?,
        }),
    }
}

fn event_to_saved(event: &Event, models: &mut Vec<String>) -> Value {
    let model = event.model.as_ref().map(|model| {
        models
            .iter()
            .position(|known| known == model)
            .unwrap_or_else(|| {
                models.push(model.clone());
                models.len() - 1
            })
    });
    let (mark, bytes) = identity_to_saved(&event.identity);
    let mut row = vec![
        json!(event.instant),
        mark,
        json!(bytes),
        json!(model),
        json!(event.listed),
    ];
    row.extend(event.numbers.iter().map(count_to_saved));
    row.into()
}

fn event_from_saved(value: &Value, models: &[String], columns: usize) -> Option<Event> {
    let row = value.as_array()?;
    if row.len() != ROW_HEAD + columns {
        return None;
    }
    let model = |index: &Value| models.get(usize::try_from(index.as_u64()?).ok()?).cloned();
    Some(Event {
        instant: row[0].as_i64()?,
        identity: identity_from_saved(&row[1], &row[2])?,
        model: optional(&row[3], model)?,
        listed: row[4].as_bool()?,
        numbers: row[ROW_HEAD..]
            .iter()
            .map(count_from_saved)
            .collect::<Option<_>>()?,
    })
}

impl Digest {
    pub fn to_saved(&self) -> Value {
        let mut models = Vec::new();
        let rows = self.events.iter();
        let rows: Vec<Value> = rows.map(|e| event_to_saved(e, &mut models)).collect();
        let lines = [
            self.lines,
            self.unreadable,
            self.too_long,
            self.no_usage,
            self.no_time,
        ];
        json!({ "lines": lines, "models": models, "rows": rows })
    }

    /// `columns` is how many numbers each row has.
    pub fn from_saved(value: &Value, columns: usize) -> Option<Self> {
        let [lines, unreadable, too_long, no_usage, no_time] = list(&value["lines"])?;
        let models = value["models"].as_array()?.iter().map(name);
        let models: Vec<String> = models.collect::<Option<_>>()?;
        let rows = value["rows"].as_array()?.iter();
        Some(Self {
            lines: lines.as_u64()?,
            unreadable: unreadable.as_u64()?,
            too_long: too_long.as_u64()?,
            no_usage: no_usage.as_u64()?,
            no_time: no_time.as_u64()?,
            read_error: false,
            events: rows
                .map(|row| event_from_saved(row, &models, columns))
                .collect::<Option<_>>()?,
        })
    }
}

impl LogState {
    pub fn to_saved(&self) -> Value {
        json!({ "used": self.used, "model": self.model, "effort": self.effort,
            "plan": self.plan, "own_use": self.own_use, "left_out": self.left_out })
    }

    pub fn from_saved(value: &Value) -> Option<Self> {
        let used = |value: &Value| {
            let [instant, tokens, size] = list(value)?;
            Some((
                instant.as_i64()?,
                tokens.as_f64()?,
                optional(size, Value::as_f64)?,
            ))
        };
        let plan = |value: &Value| {
            let [instant, plan] = list(value)?;
            Some((instant.as_i64()?, name(plan)?))
        };
        Some(Self {
            used: optional(&value["used"], used)?,
            model: optional(&value["model"], name)?,
            effort: optional(&value["effort"], name)?,
            plan: optional(&value["plan"], plan)?,
            own_use: optional(&value["own_use"], Value::as_i64)?,
            left_out: value["left_out"].as_bool()?,
            future: false,
        })
    }
}

fn limit_from_saved(value: &Value) -> Option<Limit> {
    let [used_percent, window_minutes, resets_at, read_at] = list(value)?;
    Some(Limit {
        used_percent: used_percent
            .as_f64()
            .filter(|used| (0.0..=100.0).contains(used))?,
        window_minutes: optional(window_minutes, Value::as_u64)?,
        resets_at: optional(resets_at, Value::as_i64)?,
        read_at: read_at.as_i64()?,
    })
}

fn newest_from_saved(value: &Value) -> Option<Newest> {
    let [instant, limit] = list(value)?;
    Some(Newest {
        instant: instant.as_i64()?,
        limit: optional(limit, limit_from_saved)?,
    })
}

impl NewestLimits {
    pub fn to_saved(&self) -> Value {
        let limit = |l: Limit| json!([l.used_percent, l.window_minutes, l.resets_at, l.read_at]);
        let newest = self.newest.iter();
        let newest = newest.map(|n| n.map(|n| json!([n.instant, n.limit.map(limit)])));
        json!({ "newest": newest.collect::<Vec<_>>(), "no_time": self.no_time })
    }

    pub fn from_saved(value: &Value) -> Option<Self> {
        let newest = value["newest"].as_array()?.iter();
        Some(Self {
            newest: newest
                .map(|one| optional(one, newest_from_saved))
                .collect::<Option<_>>()?,
            future: 0,
            no_time: value["no_time"].as_u64()?,
        })
    }
}
