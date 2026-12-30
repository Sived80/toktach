//! The last conversation a log holds: how full its context is, with its model and effort, and the
//! plan of the account. It is not a quota: it has no reset, and the program can compact it.

use crate::cost::is_model;
use crate::extract::{instant_at, number_at, text_at};
use crate::form::{is_pointer, object, only_keys, pointer, text, Bad};
use crate::limits::{parse_only, Only};
use crate::quota::percent_used;
use serde_json::Value;

const CONTEXT_KEYS: [&str; 6] = [
    "used",
    "size",
    "model",
    "effort",
    "not_when",
    "other_account",
];
const WINDOW_KEYS: [&str; 2] = ["model", "size"];

/// Where the parts of the context are; every one is a pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextSpec {
    /// Tokens in the context after the last answer: the sum of these.
    used: Vec<String>,
    /// Tokens the model can hold, when the log says it.
    size: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    /// A file with something here is not a conversation of the user.
    not_when: Option<String>,
    /// Rows of an account that is not the one the limits are for.
    other_account: Option<Only>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateSpec {
    pub context: Option<ContextSpec>,
    pub plan: Option<String>,
}

impl StateSpec {
    pub(crate) fn parse(context: Option<&Value>, plan: Option<&Value>) -> Result<Self, Bad> {
        Ok(Self {
            context: context.map(parse_context).transpose()?,
            plan: plan
                .map(|value| pointer(value).ok_or_else(|| Bad::from("plan")))
                .transpose()?,
        })
    }
}

/// One pointer, or a list with some.
pub(crate) fn pointers(value: Option<&Value>) -> Option<Vec<String>> {
    match value? {
        Value::Array(list) if !list.is_empty() => list.iter().map(pointer).collect(),
        one => pointer(one).map(|one| vec![one]),
    }
}

fn parse_context(value: &Value) -> Result<ContextSpec, Bad> {
    let context = object(Some(value), "context")?;
    only_keys(context, &CONTEXT_KEYS, "context")?;
    let optional = |key: &str| {
        let present = context.contains_key(key);
        present.then(|| text(context, key, is_pointer)).transpose()
    };
    Ok(ContextSpec {
        used: pointers(context.get("used")).ok_or("used")?,
        size: optional("size")?,
        model: optional("model")?,
        effort: optional("effort")?,
        not_when: optional("not_when")?,
        other_account: context.get("other_account").map(parse_only).transpose()?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub used_percent: f64,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// What is in the context, as the rows say it.
#[derive(Debug, Clone, PartialEq)]
struct Fill {
    tokens: f64,
    size: Option<f64>,
    model: Option<String>,
    effort: Option<String>,
}

/// What the rows of one file say so far.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogState {
    /// The instant, the tokens and, when the log says it, the size.
    pub(crate) used: Option<(i64, f64, Option<f64>)>,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) plan: Option<(i64, String)>,
    /// The last answer to the account the limits are for.
    pub(crate) own_use: Option<i64>,
    pub(crate) left_out: bool,
    pub(crate) future: bool,
}

/// A plain name at the pointer: any other text could be something the user wrote.
pub(crate) fn name_at(row: &Value, at: Option<&String>) -> Option<String> {
    let name = text_at(row, at?)?;
    is_model(name).then(|| name.to_string())
}

impl LogState {
    /// Look at the next row of the file; the later row is the newer one.
    pub fn see(&mut self, spec: &StateSpec, time: &str, now_unix: i64, row: &Value) {
        if let Some(context) = &spec.context {
            self.see_context(context, time, now_unix, row);
        }
        if let Some(plan) = name_at(row, spec.plan.as_ref()) {
            if let Some(instant) = self.past(row, time, now_unix) {
                self.plan = Some((instant, plan));
            }
        }
    }

    fn see_context(&mut self, spec: &ContextSpec, time: &str, now_unix: i64, row: &Value) {
        let marked = |at: &String| {
            let value = row.pointer(at).unwrap_or(&Value::Null);
            !matches!(value, Value::Null | Value::Bool(false))
        };
        self.left_out |= spec.not_when.as_ref().is_some_and(marked);
        self.model = name_at(row, spec.model.as_ref()).or_else(|| self.model.take());
        self.effort = name_at(row, spec.effort.as_ref()).or_else(|| self.effort.take());
        let parts = spec.used.iter().map(|at| number_at(row, at));
        let tokens = parts.sum::<Option<f64>>().filter(|tokens| *tokens > 0.0);
        let size = spec.size.as_ref().map(|at| number_at(row, at));
        // A log that gives the size must give a good one.
        let known = size.is_none_or(|size| size.is_some_and(|size| size > 0.0));
        if let Some(tokens) = tokens.filter(|_| known) {
            if let Some(instant) = self.past(row, time, now_unix) {
                self.used = Some((instant, tokens, size.flatten()));
                let other = spec.other_account.as_ref();
                if !other.is_some_and(|other| other.wants(row)) {
                    self.own_use = Some(instant);
                }
            }
        }
    }

    /// The instant of a row that is not in the future.
    fn past(&mut self, row: &Value, time: &str, now_unix: i64) -> Option<i64> {
        let instant = instant_at(row, time)?;
        self.future |= instant > now_unix;
        (instant <= now_unix).then_some(instant)
    }

    /// False when a row was left out only because of its time.
    pub fn is_settled(&self) -> bool {
        !self.future
    }
}

/// Which model has a context of which size, in a document that is not a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSpec {
    model: String,
    /// The first of these that is there.
    size: Vec<String>,
}

impl WindowSpec {
    pub(crate) fn parse(value: &Value) -> Result<Self, Bad> {
        let window = object(Some(value), "context")?;
        only_keys(window, &WINDOW_KEYS, "context")?;
        Ok(Self {
            model: text(window, "model", is_pointer)?,
            size: pointers(window.get("size")).ok_or("size")?,
        })
    }

    pub(crate) fn read(&self, document: &Value) -> Option<(String, f64)> {
        let size = self.size.iter().find_map(|at| number_at(document, at))?;
        Some((name_at(document, Some(&self.model))?, size))
    }
}

/// What is known of the conversations of one account.
#[derive(Debug, Clone, PartialEq, Default)]
struct Account {
    context: Option<(i64, Fill)>,
    /// Models and the sizes of their contexts, from elsewhere.
    windows: Vec<(String, f64)>,
}

impl Account {
    fn size_of(&self, model: Option<&String>) -> Option<f64> {
        let mut windows = self.windows.iter();
        windows
            .find(|(known, _)| Some(known) == model)
            .map(|(_, size)| *size)
    }

    fn merge(&mut self, other: Self) {
        keep_newer(&mut self.context, other.context);
        for (model, size) in other.windows {
            self.windows.retain(|(known, _)| *known != model);
            self.windows.push((model, size));
        }
    }
}

/// The newest among the files looked at.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Latest {
    /// The account the limits of the entry are for.
    own: Account,
    /// The one of the rows marked as `other_account`.
    other: Account,
    own_use: Option<i64>,
    plan: Option<(i64, String)>,
}

fn keep_newer<T>(kept: &mut Option<(i64, T)>, found: Option<(i64, T)>) {
    let newer = |found: &(i64, T)| kept.as_ref().is_none_or(|kept| found.0 > kept.0);
    if let Some(found) = found.filter(newer) {
        *kept = Some(found);
    }
}

impl Latest {
    pub(crate) fn of_plan(instant: i64, plan: Option<String>) -> Self {
        Self {
            plan: plan.map(|plan| (instant, plan)),
            ..Self::default()
        }
    }

    /// The size of the context of a model.
    pub fn of_window(model: &str, size: f64) -> Self {
        let mut latest = Self::default();
        latest.own.windows.push((model.to_string(), size));
        latest
    }

    /// The same facts, said of the other account.
    pub fn of_other_account(self) -> Self {
        Self {
            own: self.other,
            other: self.own,
            ..Self::default()
        }
    }

    pub fn add(&mut self, log: &LogState) {
        let context = log.used.filter(|_| !log.left_out);
        let context = context.map(|(instant, tokens, size)| {
            let context = Fill {
                tokens,
                size,
                model: log.model.clone(),
                effort: log.effort.clone(),
            };
            (instant, context)
        });
        self.own_use = self.own_use.max(log.own_use.filter(|_| !log.left_out));
        // The last answer of the file says whose conversation it is.
        let is_own = context.as_ref().map(|(instant, _)| *instant) == log.own_use;
        let account = if is_own {
            &mut self.own
        } else {
            &mut self.other
        };
        keep_newer(&mut account.context, context);
        keep_newer(&mut self.plan, log.plan.clone());
    }

    /// Add what another log of the same AI says.
    pub fn merge(&mut self, other: Self) {
        self.own_use = self.own_use.max(other.own_use);
        self.own.merge(other.own);
        self.other.merge(other.other);
        keep_newer(&mut self.plan, other.plan);
    }

    /// The newest conversation of any account, when the size of its context is known.
    pub fn context(&self) -> Option<Context> {
        let instant = |account: &Account| account.context.as_ref().map(|(instant, _)| *instant);
        if instant(&self.other) > instant(&self.own) {
            self.other_context()
        } else {
            self.own_context()
        }
    }

    /// The newest conversation of the account the limits are for.
    pub fn own_context(&self) -> Option<Context> {
        Self::context_of(&self.own, &self.other)
    }

    /// The newest conversation of the other account.
    pub fn other_context(&self) -> Option<Context> {
        Self::context_of(&self.other, &self.own)
    }

    /// `second` can know the size of a model that `account` does not.
    fn context_of(account: &Account, second: &Account) -> Option<Context> {
        let (_, fill) = account.context.as_ref()?;
        let model = fill.model.as_ref();
        let elsewhere = || account.size_of(model).or_else(|| second.size_of(model));
        Some(Context {
            used_percent: percent_used(fill.tokens, fill.size.or_else(elsewhere)?)?,
            model: fill.model.clone(),
            effort: fill.effort.clone(),
        })
    }

    /// When the account the limits are for last had an answer.
    pub fn last_use(&self) -> Option<i64> {
        self.own_use
    }

    pub fn plan(&self) -> Option<&str> {
        self.plan.as_ref().map(|(_, plan)| plan.as_str())
    }
}
