//! The limits of an account that a program wrote down: the catalog says which pointers form one
//! limit, and the newest row that has any of them decides, even when it says less than an older one.

use crate::extract::{instant_at, number_at};
use crate::form::{is_name, is_pointer, object, only_keys, text, Bad};
use crate::quota::{percent_used_from_fraction_left, Limit};
use crate::recipe::{Outcome, Reading, MAX_NAME_LEN};
use serde_json::{Map, Value};
use std::collections::HashSet;

const LIMIT_KEYS: [&str; 6] = [
    "id",
    "only",
    "used_percent",
    "left_fraction",
    "window_minutes",
    "resets_at",
];
const ONLY_KEYS: [&str; 2] = ["json", "equals"];
const MAX_LIMITS: usize = 4;
/// The largest count of minutes that a JSON number holds exactly.
const MAX_EXACT: f64 = 9_007_199_254_740_992.0;

/// Look only at rows that have exactly this text at this pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Only {
    at: String,
    text: String,
}

impl Only {
    pub(crate) fn wants(&self, row: &Value) -> bool {
        row.pointer(&self.at).and_then(Value::as_str) == Some(self.text.as_str())
    }
}

/// How a source says what is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Used {
    /// From 0 to 100.
    Percent(String),
    /// What is left, from 1 to 0.
    FractionLeft(String),
}

impl Used {
    fn parse(object: &Map<String, Value>) -> Result<Self, Bad> {
        if !object.contains_key("left_fraction") {
            return text(object, "used_percent", is_pointer).map(Self::Percent);
        }
        if object.contains_key("used_percent") {
            return Err("used_percent".into());
        }
        text(object, "left_fraction", is_pointer).map(Self::FractionLeft)
    }

    fn pointer(&self) -> &String {
        match self {
            Self::Percent(pointer) | Self::FractionLeft(pointer) => pointer,
        }
    }

    fn read(&self, row: &Value) -> Option<f64> {
        let number = number_at(row, self.pointer())?;
        match self {
            Self::Percent(_) => (number >= 0.0).then_some(number.min(100.0)),
            Self::FractionLeft(_) => percent_used_from_fraction_left(number),
        }
    }
}

/// How long the window of a limit is: in the row, or always the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Window {
    At(String),
    Minutes(u64),
}

impl Window {
    fn parse(object: &Map<String, Value>) -> Result<Self, Bad> {
        let fixed = object.get("window_minutes").and_then(Value::as_u64);
        match fixed.filter(|minutes| *minutes > 0) {
            Some(minutes) => Ok(Self::Minutes(minutes)),
            None => text(object, "window_minutes", is_pointer).map(Self::At),
        }
    }

    fn pointer(&self) -> Option<&String> {
        match self {
            Self::At(pointer) => Some(pointer),
            Self::Minutes(_) => None,
        }
    }

    fn read(&self, row: &Value) -> Option<u64> {
        match self {
            Self::Minutes(minutes) => Some(*minutes),
            Self::At(pointer) => number_at(row, pointer)
                .filter(|minutes| (1.0..=MAX_EXACT).contains(minutes) && minutes.fract() == 0.0)
                .map(|minutes| minutes as u64),
        }
    }
}

/// Where the parts of one limit are in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSpec {
    pub id: String,
    pub only: Option<Only>,
    pub used: Used,
    pub window_minutes: Window,
    /// `None` when the source never says it.
    pub resets_at: Option<String>,
}

fn is_short_text(text: &str) -> bool {
    (1..=MAX_NAME_LEN).contains(&text.chars().count())
}

pub(crate) fn parse_only(value: &Value) -> Result<Only, Bad> {
    let object = object(Some(value), "only")?;
    only_keys(object, &ONLY_KEYS, "only")?;
    Ok(Only {
        at: text(object, "json", is_pointer)?,
        text: text(object, "equals", is_short_text)?,
    })
}

fn parse_limit(value: &Value) -> Result<LimitSpec, Bad> {
    let object = object(Some(value), "limits")?;
    only_keys(object, &LIMIT_KEYS, "limits")?;
    let window_minutes = Window::parse(object)?;
    // Without a reset only a length that is always known says until when a number is good.
    let is_fixed = matches!(window_minutes, Window::Minutes(_));
    let never_told = object.get("resets_at").is_some_and(Value::is_null) && is_fixed;
    let resets_at = (!never_told).then(|| text(object, "resets_at", is_pointer));
    Ok(LimitSpec {
        id: text(object, "id", is_name)?,
        only: object.get("only").map(parse_only).transpose()?,
        used: Used::parse(object)?,
        window_minutes,
        resets_at: resets_at.transpose()?,
    })
}

/// One to four limits, each with its own name.
pub(crate) fn parse_limits(value: &Value) -> Result<Vec<LimitSpec>, Bad> {
    let bad = || Bad::from("limits");
    let items = value.as_array().ok_or_else(bad)?;
    let limits: Vec<LimitSpec> = items.iter().map(parse_limit).collect::<Result<_, _>>()?;
    let ids: HashSet<&String> = limits.iter().map(|limit| &limit.id).collect();
    if (1..=MAX_LIMITS).contains(&limits.len()) && ids.len() == limits.len() {
        Ok(limits)
    } else {
        Err(bad())
    }
}

impl LimitSpec {
    /// True when the row is of the right kind and says something about this limit.
    fn is_in(&self, row: &Value) -> bool {
        let wanted = self.only.as_ref().is_none_or(|only| only.wants(row));
        wanted
            && std::iter::once(self.used.pointer())
                .chain(&self.resets_at)
                .chain(self.window_minutes.pointer())
                .any(|at| row.pointer(at).is_some_and(|value| !value.is_null()))
    }

    /// The limit, when the row gives a percentage and a reset that can be true. A reset that is
    /// said to be none is good only with nothing used: nobody has begun the window. A source that
    /// never says it is believed.
    fn read(&self, row: &Value, read_at: i64) -> Option<Limit> {
        let used_percent = self.used.read(row)?;
        let window_minutes = self.window_minutes.read(row);
        let none = |at: &str| row.pointer(at).is_some_and(Value::is_null);
        let resets_at = match &self.resets_at {
            None => None,
            Some(at) if none(at) && used_percent == 0.0 && window_minutes.is_some() => None,
            Some(at) => Some(instant_at(row, at)?),
        };
        Some(Limit {
            used_percent,
            window_minutes,
            resets_at,
            read_at,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Newest {
    pub(crate) instant: i64,
    pub(crate) limit: Option<Limit>,
}

/// For each limit, what the newest row that mentions it says.
#[derive(Debug, Clone, PartialEq)]
pub struct NewestLimits {
    pub(crate) newest: Vec<Option<Newest>>,
    /// Rows with a limit that were later than the reference second: not used.
    pub future: u64,
    /// Rows with a limit and no readable time: not used.
    pub no_time: u64,
}

impl NewestLimits {
    /// Nothing seen yet of this many limits.
    pub fn new(count: usize) -> Self {
        Self {
            newest: vec![None; count],
            future: 0,
            no_time: 0,
        }
    }

    /// The limits in one document, read at that instant; with `items`, in the items of that list.
    pub(crate) fn of_document(
        specs: &[LimitSpec],
        document: &Value,
        items: Option<&str>,
        read_at: Option<i64>,
        now_unix: i64,
    ) -> Self {
        let mut newest = Self::new(specs.len());
        let rows = match items {
            None => std::slice::from_ref(document),
            Some(items) => document
                .pointer(items)
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice),
        };
        for row in rows {
            newest.see_at(specs, read_at, now_unix, row);
        }
        newest
    }

    /// Look at the next row of one input. In the same second, the later row is the newer one.
    pub fn see(&mut self, specs: &[LimitSpec], time: &str, now_unix: i64, row: &Value) {
        self.see_at(specs, instant_at(row, time), now_unix, row);
    }

    /// `see` for a row whose instant is not in it.
    fn see_at(&mut self, specs: &[LimitSpec], read_at: Option<i64>, now_unix: i64, row: &Value) {
        if !specs.iter().any(|spec| spec.is_in(row)) {
            return;
        }
        match read_at {
            None => self.no_time += 1,
            Some(instant) if instant > now_unix => self.future += 1,
            Some(instant) => {
                for (newest, spec) in self.newest.iter_mut().zip(specs) {
                    if spec.is_in(row) && newest.is_none_or(|newest| instant >= newest.instant) {
                        let limit = spec.read(row, instant);
                        *newest = Some(Newest { instant, limit });
                    }
                }
            }
        }
    }

    /// Add what another input says. In the same second, the first input stays.
    pub fn merge(&mut self, other: &Self) {
        self.future += other.future;
        self.no_time += other.no_time;
        for (newest, found) in self.newest.iter_mut().zip(&other.newest) {
            if found.is_some_and(|found| newest.is_none_or(|newest| found.instant > newest.instant))
            {
                *newest = *found;
            }
        }
    }

    /// Add the limits still true to the outcome. One that has reset is absent.
    pub fn finish_into(&self, specs: &[LimitSpec], now_unix: i64, outcome: &mut Outcome) {
        for (spec, newest) in specs.iter().zip(&self.newest) {
            match newest.and_then(|newest| newest.limit) {
                Some(limit) if limit.good_until() > now_unix => {
                    let reading = (spec.id.clone(), Reading::Limit(limit));
                    outcome.readings.push(reading);
                }
                past => {
                    outcome.missing.push(spec.id.clone());
                    outcome.expired.extend(past);
                }
            }
        }
    }
}
