//! A local log as the catalog declares it: where it is, how its rows are told apart, which
//! numbers to add and which limits to take. This module only checks the declaration and gives a
//! meaning to the totals; the files are opened elsewhere.
//!
//! The form is closed like a recipe: unknown keys are errors, sizes are fixed, and there are no
//! patterns beyond "every .jsonl file".

use crate::conversation::StateSpec;
use crate::cost::{parse_rule, Category, CostRule, Prices, Pricing, WindowCost};
use crate::daily::{Kind, Share};
use crate::form::{is_name, is_pointer, list, object, only_keys, pointer, text, Bad};
use crate::jsonl::JsonlTotals;
use crate::limits::{parse_limits, LimitSpec};
use crate::recipe::{Outcome, Reading, MAX_FIELDS, MAX_POINTER_LEN};
use serde_json::Value;
use std::collections::HashSet;

const READ_KEYS: [&str; 5] = ["jsonl", "sums", "limits", "context", "plan"];
const LOG_KEYS: [&str; 6] = ["id", "dir", "file", "time", "identity", "identity_scope"];
const SUMS_KEYS: [&str; 3] = ["windows", "fields", "cost"];
const FIELD_KEYS: [&str; 4] = ["name", "json", "inside", "counts_as"];
/// The name of the cost among the sums.
const COST: &str = "cost";
const MAX_IDENTITY: usize = 4;
const MAX_WINDOWS: usize = 4;
const MAX_WINDOW_SECONDS: u64 = 31 * 86_400;
const ANY_JSONL: &str = "*.jsonl";
const JSONL_ENDING: &str = ".jsonl";

/// Which files of the folder belong to the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileName {
    AnyJsonl,
    Exact(String),
}

impl FileName {
    pub fn matches(&self, name: &str) -> bool {
        match self {
            Self::AnyJsonl => name.to_ascii_lowercase().ends_with(JSONL_ENDING),
            Self::Exact(wanted) => wanted == name,
        }
    }
}

/// Where the identity of a row is unique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// In one file only, like a step number.
    File,
    /// In every file of the log, like a request id.
    All,
}

/// Numbers to add over rolling windows, each category on its own: whether one is already inside
/// another depends on the source, so they are never added together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sums {
    pub windows: Vec<u64>,
    pub fields: Vec<SumField>,
    pub cost: Option<CostRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SumField {
    pub name: String,
    /// JSON Pointer.
    pub json: String,
    /// The category this one is already part of, for the cost.
    pub inside: Option<String>,
    /// Which amount of a day it belongs to.
    pub counts_as: Option<Kind>,
}

fn kind_of(text: &str) -> Option<Kind> {
    match text {
        "input" => Some(Kind::Input),
        "output" => Some(Kind::Output),
        "cached" => Some(Kind::Cached),
        _ => None,
    }
}

impl Sums {
    /// How the numbers of a row make the amounts of a day, in field order; `None` when the log
    /// does not say it.
    pub fn shares(&self) -> Option<Vec<Option<Share>>> {
        let whole = |name: &String| self.fields.iter().find(|field| &field.name == name);
        let share = |field: &SumField| {
            let from = field.inside.as_ref().and_then(whole);
            field.counts_as.map(|kind| Share {
                kind,
                taken_from: from.and_then(|field| field.counts_as),
            })
        };
        let any = self.fields.iter().any(|field| field.counts_as.is_some());
        any.then(|| self.fields.iter().map(share).collect())
    }

    /// Leaving a field out would make the amounts too low, and use is told apart by model.
    fn has_whole_amounts(&self) -> bool {
        let said = |field: &SumField| field.counts_as.is_some();
        let whole = |field: &&SumField| field.inside.is_none();
        !self.fields.iter().any(said)
            || (self.cost.is_some() && self.fields.iter().filter(whole).all(said))
    }

    /// The prices for this log, or the name that does not fit; `None` when no cost is wanted.
    pub fn pricing(&self, prices: Option<&Prices>) -> Result<Option<(CostRule, Pricing)>, String> {
        let Some(rule) = &self.cost else {
            return Ok(None);
        };
        let prices = prices.ok_or("prices")?;
        let categories = self.fields.iter().map(|field| Category {
            name: field.name.clone(),
            inside: field.inside.clone(),
        });
        let pricing = Pricing::new(prices, rule, &categories.collect::<Vec<_>>())?;
        Ok(Some((rule.clone(), pricing)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLog {
    /// The name shown in place of the folder.
    pub id: String,
    /// Always `~/` and plain folder names.
    pub dir: String,
    pub file: FileName,
    pub time: String,
    pub identity: Vec<String>,
    pub scope: Scope,
    /// At least one of `sums` and `limits` is there.
    pub sums: Option<Sums>,
    pub limits: Vec<LimitSpec>,
    pub state: StateSpec,
}

pub(crate) fn is_plain_part(part: &str) -> bool {
    !matches!(part, "" | "." | "..")
        && part
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
}

/// `~/` and plain names: no parent, wildcard, variable, drive or other separator.
pub(crate) fn is_home_folder(text: &str) -> bool {
    text.chars().count() <= MAX_POINTER_LEN
        && text
            .strip_prefix("~/")
            .is_some_and(|rest| rest.split('/').all(is_plain_part))
}

fn is_file(text: &str) -> bool {
    text == ANY_JSONL
        || (is_plain_part(text) && text.len() > JSONL_ENDING.len() && text.ends_with(JSONL_ENDING))
}

fn is_scope(text: &str) -> bool {
    matches!(text, "file" | "all")
}

fn window(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .filter(|seconds| (1..=MAX_WINDOW_SECONDS).contains(seconds))
}

fn sum_field(value: &Value) -> Option<SumField> {
    let object = value.as_object()?;
    only_keys(object, &FIELD_KEYS, "fields").ok()?;
    let inside = object.contains_key("inside");
    let inside = inside.then(|| text(object, "inside", is_name));
    Some(SumField {
        name: text(object, "name", is_name).ok()?,
        json: text(object, "json", is_pointer).ok()?,
        inside: inside.transpose().ok()?,
        counts_as: match object.get("counts_as") {
            None => None,
            Some(kind) => Some(kind.as_str().and_then(kind_of)?),
        },
    })
}

fn parse_sums(value: &Value) -> Result<Sums, Bad> {
    let object = object(Some(value), "sums")?;
    only_keys(object, &SUMS_KEYS, "sums")?;
    let fields = list(object, "fields", MAX_FIELDS, sum_field)?;
    let sums = Sums {
        windows: list(object, "windows", MAX_WINDOWS, window)?,
        fields,
        cost: object.get("cost").map(parse_rule).transpose()?,
    };
    sums.has_whole_amounts()
        .then_some(sums)
        .ok_or_else(|| "counts_as".into())
}

fn sum_name(name: &str, seconds: u64) -> String {
    format!("{name}_{seconds}s")
}

/// Every name the log can print is different, so that a value is never taken for another.
fn check_names(log: LocalLog) -> Result<LocalLog, Bad> {
    let mut names = Vec::new();
    if let Some(sums) = &log.sums {
        for seconds in &sums.windows {
            let fields = sums.fields.iter().map(|field| field.name.as_str());
            let cost = sums.cost.iter().map(|_| COST);
            names.extend(fields.chain(cost).map(|name| sum_name(name, *seconds)));
        }
    }
    names.extend(log.limits.iter().map(|limit| limit.id.clone()));
    if !names.is_empty() && names.iter().collect::<HashSet<_>>().len() == names.len() {
        Ok(log)
    } else {
        Err("fields".into())
    }
}

/// True for a read of the catalog that is a local log and not a request.
pub(crate) fn is_log(value: &Value) -> bool {
    value.get("jsonl").is_some()
}

/// One read of the catalog that is a local log, or the key that cannot be used.
pub(crate) fn parse_log(value: &Value) -> Result<LocalLog, Bad> {
    let read = object(Some(value), "reads")?;
    only_keys(read, &READ_KEYS, "reads")?;
    let log = object(read.get("jsonl"), "jsonl")?;
    only_keys(log, &LOG_KEYS, "jsonl")?;
    let file = text(log, "file", is_file)?;
    check_names(LocalLog {
        id: text(log, "id", is_name)?,
        dir: text(log, "dir", is_home_folder)?,
        file: if file == ANY_JSONL {
            FileName::AnyJsonl
        } else {
            FileName::Exact(file)
        },
        time: text(log, "time", is_pointer)?,
        identity: list(log, "identity", MAX_IDENTITY, pointer)?,
        scope: if text(log, "identity_scope", is_scope)? == "file" {
            Scope::File
        } else {
            Scope::All
        },
        sums: read.get("sums").map(parse_sums).transpose()?,
        limits: read.get("limits").map_or(Ok(Vec::new()), parse_limits)?,
        state: StateSpec::parse(read.get("context"), read.get("plan"))?,
    })
}

/// True when the folder is one of the detected paths or below one; home itself is not enough.
pub(crate) fn is_inside(dir: &str, paths: &[String]) -> bool {
    paths
        .iter()
        .filter(|path| is_home_folder(path))
        .any(|path| {
            dir.strip_prefix(path.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
}

/// What the totals say. A category is absent when no counted row had it, so a renamed field never
/// reads as zero. `idle` means that the log exists and nothing was written to it in the longest
/// window: only then does an empty result mean zero.
pub fn sums_outcome(sums: &Sums, totals: &JsonlTotals, idle: bool) -> Outcome {
    let mut outcome = Outcome::default();
    for (row, seconds) in sums.windows.iter().enumerate() {
        for (column, field) in sums.fields.iter().enumerate() {
            let name = sum_name(&field.name, *seconds);
            if totals.seen_per_token[column] > 0 {
                let value = Reading::Estimate(totals.per_token[row][column]);
                outcome.readings.push((name, value));
            } else if idle {
                outcome.readings.push((name, Reading::Estimate(0.0)));
            } else {
                outcome.missing.push(name);
            }
        }
    }
    for (cost, seconds) in totals.cost.iter().zip(&sums.windows) {
        let known = idle || totals.counted > 0;
        cost_outcome(&sum_name(COST, *seconds), cost, known, &mut outcome);
    }
    outcome
}

/// The cost of a window and of each model in it. A cost without any price is absent.
fn cost_outcome(name: &str, cost: &WindowCost, known: bool, outcome: &mut Outcome) {
    let models = cost.by_model.iter();
    let models = models.map(|(model, cost)| (format!("{name}.{model}"), cost));
    for (name, cost) in std::iter::once((name.to_string(), &cost.total)).chain(models) {
        if known && (cost.priced > 0 || cost.unpriced == 0) {
            outcome.readings.push((name, Reading::Cost(*cost)));
        } else {
            outcome.missing.push(name);
        }
    }
}
