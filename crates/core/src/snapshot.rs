//! A JSON file in which a program keeps the present limits of an account. This module checks the
//! declaration and takes the declared values; the file is opened elsewhere.
//!
//! Such a file can hold account details next to the limits: only the declared pointers are read,
//! and nothing else of it is kept or shown.

use crate::conversation::{Latest, WindowSpec};
use crate::extract::instant_at;
use crate::form::{is_name, is_pointer, object, only_keys, text, Bad};
use crate::limits::{parse_limits, LimitSpec, NewestLimits};
use crate::locallog::{is_home_folder, is_inside, is_plain_part};
use serde_json::Value;

const READ_KEYS: [&str; 2] = ["snapshot", "limits"];
const SNAPSHOT_KEYS: [&str; 10] = [
    "id",
    "dir",
    "file",
    "written_by",
    "time",
    "time_in",
    "items",
    "newest_of",
    "context",
    "other_account",
];
const MILLISECONDS: &str = "milliseconds";
/// The home folder itself: only the very file by which the entry detects its program is read there.
const HOME: &str = "~";
const JSON_ENDING: &str = ".json";
/// Words in the name of a file that may hold secrets: such a file is never read.
const SECRET_WORDS: [&str; 6] = ["credential", "auth", "token", "secret", "key", "cookie"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The name shown in place of the file.
    pub id: String,
    /// `~/` and plain folder names, or `~` alone.
    pub dir: String,
    pub file: String,
    /// The program that writes the file, when it is not the one of the entry.
    pub written_by: Option<String>,
    /// Pointer to the instant the limits were read by that program.
    pub time: String,
    /// The instant is a number of milliseconds.
    pub in_milliseconds: bool,
    /// Pointer to a list; the pointers of the limits then start from one item of it.
    pub items: Option<String>,
    /// Pointer to a history; every other pointer then starts from its newest item.
    pub newest_of: Option<String>,
    /// The model in use and the size of its context.
    window: Option<WindowSpec>,
    /// The file is of the account whose rows the logs mark in the same way.
    pub other_account: bool,
    pub limits: Vec<LimitSpec>,
}

fn is_json_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_plain_part(name)
        && name.len() > JSON_ENDING.len()
        && name.ends_with(JSON_ENDING)
        && !SECRET_WORDS.iter().any(|word| lower.contains(word))
}

/// True for a read of the catalog that is a snapshot.
pub(crate) fn is_snapshot(value: &Value) -> bool {
    value.get("snapshot").is_some()
}

/// One read of the catalog that is a snapshot, or the key that cannot be used.
pub(crate) fn parse_snapshot(value: &Value) -> Result<Snapshot, Bad> {
    let read = object(Some(value), "reads")?;
    only_keys(read, &READ_KEYS, "reads")?;
    let file = object(read.get("snapshot"), "snapshot")?;
    only_keys(file, &SNAPSHOT_KEYS, "snapshot")?;
    let optional = |key: &str, good: fn(&str) -> bool| {
        let present = file.contains_key(key);
        present.then(|| text(file, key, good)).transpose()
    };
    let folder = |dir: &str| dir == HOME || is_home_folder(dir);
    let snapshot = Snapshot {
        id: text(file, "id", is_name)?,
        dir: text(file, "dir", folder)?,
        file: text(file, "file", is_json_file)?,
        written_by: optional("written_by", is_name)?,
        time: text(file, "time", is_pointer)?,
        in_milliseconds: optional("time_in", |unit| unit == MILLISECONDS)?.is_some(),
        items: optional("items", is_pointer)?,
        newest_of: optional("newest_of", is_pointer)?,
        window: file.get("context").map(WindowSpec::parse).transpose()?,
        other_account: match file.get("other_account") {
            None => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err("other_account".into()),
        },
        limits: parse_limits(read.get("limits").unwrap_or(&Value::Null))?,
    };
    if snapshot.items.is_some() && snapshot.newest_of.is_some() {
        return Err("newest_of".into());
    }
    // A hidden file of the home folder belongs to the program of the entry or is not read.
    let at_home = snapshot.dir == HOME;
    if at_home && snapshot.written_by.is_some() {
        return Err("written_by".into());
    }
    if !at_home && snapshot.file.starts_with('.') {
        return Err("file".into());
    }
    Ok(snapshot)
}

impl Snapshot {
    /// True when the file is where the entry detects its program, or says who else writes it.
    pub(crate) fn allowed(&self, paths: &[String]) -> bool {
        if self.dir == HOME {
            return paths.contains(&format!("{HOME}/{}", self.file));
        }
        self.written_by.is_some() || is_inside(&self.dir, paths)
    }

    fn read_at(&self, document: &Value) -> Option<i64> {
        if self.in_milliseconds {
            let instant = document.pointer(&self.time)?.as_i64()?;
            return Some(instant.div_euclid(1_000));
        }
        instant_at(document, &self.time)
    }

    /// The part of the document that says how things are now.
    fn present<'a>(&self, document: &'a Value) -> &'a Value {
        let Some(history) = &self.newest_of else {
            return document;
        };
        let items = document.pointer(history).and_then(Value::as_array);
        let dated = items.into_iter().flatten();
        dated
            .filter_map(|item| Some((self.read_at(item)?, item)))
            .max_by_key(|(instant, _)| *instant)
            .map_or(&Value::Null, |(_, item)| item)
    }

    /// The size of the context, said of the account of the file.
    pub fn latest(&self, document: &Value) -> Latest {
        let document = self.present(document);
        let window = self.window.as_ref().and_then(|spec| spec.read(document));
        let latest = window.map_or_else(Latest::default, |(model, size)| {
            Latest::of_window(&model, size)
        });
        if self.other_account {
            latest.of_other_account()
        } else {
            latest
        }
    }

    /// The limits in the document. Without a readable time nothing is known of them.
    pub fn read(&self, document: &Value, now_unix: i64) -> NewestLimits {
        let document = self.present(document);
        let read_at = self.read_at(document);
        NewestLimits::of_document(
            &self.limits,
            document,
            self.items.as_deref(),
            read_at,
            now_unix,
        )
    }
}
