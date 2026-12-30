//! What can be asked to an installed program about its own account, and what its answer says.
//!
//! The catalog can only name a question written here: how to ask it is code of who reads the
//! machine, never data. This module checks the declaration and takes the declared values.

use crate::conversation::{name_at, Latest, WindowSpec};
use crate::form::{is_name, is_pointer, object, only_keys, text, Bad};
use crate::limits::{parse_limits, LimitSpec, NewestLimits};
use serde_json::Value;

const READ_KEYS: [&str; 2] = ["answer", "limits"];
const ANSWER_KEYS: [&str; 5] = ["id", "question", "items", "plan", "context"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Question {
    /// The usage and the size of the context, from the messages Claude takes from its front ends.
    ClaudeUsage,
    /// The limits, from the server that Codex starts for the programs of this machine.
    CodexLimits,
    /// The usage command of Antigravity.
    AntigravityUsage,
}

impl Question {
    pub const ALL: [Self; 3] = [Self::ClaudeUsage, Self::CodexLimits, Self::AntigravityUsage];

    pub(crate) fn named(name: &str) -> Option<Self> {
        match name {
            "claude-usage" => Some(Self::ClaudeUsage),
            "codex-limits" => Some(Self::CodexLimits),
            "antigravity-usage" => Some(Self::AntigravityUsage),
            _ => None,
        }
    }

    /// The question at a key that must name one.
    pub(crate) fn parse(object: &serde_json::Map<String, Value>, key: &str) -> Result<Self, Bad> {
        let name = text(object, key, |name| Self::named(name).is_some())?;
        Self::named(&name).ok_or_else(|| key.into())
    }
}

/// Where the parts of an answer are; the pointers start from the whole document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The name shown in place of the program.
    pub id: String,
    pub question: Question,
    /// Pointer to a list; the pointers of the limits then start from one item of it.
    items: Option<String>,
    plan: Option<String>,
    window: Option<WindowSpec>,
    pub limits: Vec<LimitSpec>,
}

/// True for a read of the catalog that is the answer of a program.
pub(crate) fn is_answer(value: &Value) -> bool {
    value.get("answer").is_some()
}

/// One read of the catalog that is an answer, or the key that cannot be used.
pub(crate) fn parse_answer(value: &Value) -> Result<Asked, Bad> {
    let read = object(Some(value), "reads")?;
    only_keys(read, &READ_KEYS, "reads")?;
    let answer = object(read.get("answer"), "answer")?;
    only_keys(answer, &ANSWER_KEYS, "answer")?;
    let optional = |key: &str| {
        let present = answer.contains_key(key);
        present.then(|| text(answer, key, is_pointer)).transpose()
    };
    Ok(Asked {
        id: text(answer, "id", is_name)?,
        question: Question::parse(answer, "question")?,
        items: optional("items")?,
        plan: optional("plan")?,
        window: answer.get("context").map(WindowSpec::parse).transpose()?,
        limits: parse_limits(read.get("limits").unwrap_or(&Value::Null))?,
    })
}

impl Asked {
    /// The limits in an answer given at that instant.
    pub fn read(&self, document: &Value, at: i64, now_unix: i64) -> NewestLimits {
        NewestLimits::of_document(
            &self.limits,
            document,
            self.items.as_deref(),
            Some(at),
            now_unix,
        )
    }

    /// The plan of the account in an answer given at that instant, and the size of the context.
    pub fn latest(&self, document: &Value, at: i64) -> Latest {
        let mut latest = Latest::of_plan(at, name_at(document, self.plan.as_ref()));
        if let Some((model, size)) = self.window.as_ref().and_then(|w| w.read(document)) {
            latest.merge(Latest::of_window(&model, size));
        }
        latest
    }
}
