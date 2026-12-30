//! What was already read of the logs, written to one file so that the next start is quick.
//!
//! The file holds instants, counts, names of models and marks: no text of a conversation, no
//! path and no identity. It is only a help: when it is not there, too old, too large, written by
//! another version or damaged, the logs are read again.

use crate::files::{open_regular, write_whole};
use crate::logcache::{Content, Known, LogCache, Memory, Present};
use monitor_core::conversation::LogState;
use monitor_core::jsonl::Digest;
use monitor_core::limits::NewestLimits;
use monitor_core::mark::mark;
use monitor_core::saved::{mark_from_saved, mark_to_saved};
use serde_json::{json, Value};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// To be raised when the same log would be read in another way.
const FORMAT: u64 = 2;
/// A text whose mark says whether the marks of the file can still be compared.
const KNOWN_TEXT: &[u8] = b"toktach";
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// The newest rows are kept; the files left out are read again at the next start.
pub const MAX_SAVED_ROWS: usize = 200_000;
/// The logs are looked at for the last month: an older file says nothing useful.
const MAX_AGE: i64 = 30 * 86_400;
/// Writing less often spares the disk; what is lost is read again.
const EVERY: Duration = Duration::from_secs(600);

fn known_to_saved(path: u128, known: &Known) -> Value {
    json!({
        "path": mark_to_saved(path),
        "end": known.end,
        "head": mark_to_saved(known.head),
        "before_end": mark_to_saved(known.before_end),
        "cut": known.cut,
        "content": known.content.rows.to_saved(),
        "limits": known.content.present.limits.to_saved(),
        "state": known.content.present.state.to_saved(),
    })
}

fn known_from_saved(value: &Value, columns: usize) -> Option<(u128, Known)> {
    let present = Present {
        limits: NewestLimits::from_saved(&value["limits"])?,
        state: LogState::from_saved(&value["state"])?,
    };
    let rows = Arc::new(Digest::from_saved(&value["content"], columns)?);
    let known = Known {
        end: value["end"].as_u64()?,
        head: mark_from_saved(&value["head"])?,
        before_end: mark_from_saved(&value["before_end"])?,
        cut: value["cut"].as_bool()?,
        content: Content { rows, present },
    };
    Some((mark_from_saved(&value["path"])?, known))
}

fn memory_from_saved(value: &Value) -> Option<(String, Memory)> {
    let columns = usize::try_from(value["columns"].as_u64()?).ok()?;
    let files = value["files"].as_array()?.iter();
    let memory = Memory {
        declared: mark_from_saved(&value["declared"])?,
        columns,
        files: files
            .map(|file| known_from_saved(file, columns))
            .collect::<Option<_>>()?,
    };
    Some((value["log"].as_str()?.to_string(), memory))
}

/// The marks of the files to write: the newest ones, until their rows are too many.
fn newest_files(cache: &LogCache, max_rows: usize) -> Vec<(&String, u128)> {
    let files = cache.logs.iter().flat_map(|(key, memory)| {
        let files = memory.files.iter();
        files.map(move |(path, known)| (key, *path, &known.content.rows))
    });
    let mut files: Vec<_> = files.collect();
    files.sort_by_key(|(_, path, rows)| (std::cmp::Reverse(rows.newest()), *path));
    let mut rows_left = max_rows;
    let fits = files.into_iter().filter(|(_, _, rows)| {
        let left = rows_left.checked_sub(rows.len().max(1));
        rows_left = left.unwrap_or(rows_left);
        left.is_some()
    });
    fits.map(|(key, path, _)| (key, path)).collect()
}

fn to_saved(cache: &LogCache, max_rows: usize) -> Value {
    let chosen = newest_files(cache, max_rows);
    let logs = cache.logs.iter().map(|(key, memory)| {
        let files = chosen.iter().filter(|(log, _)| *log == key);
        let files = files.map(|(_, path)| known_to_saved(*path, &memory.files[path]));
        json!({
            "log": key,
            "declared": mark_to_saved(memory.declared),
            "columns": memory.columns,
            "files": files.collect::<Vec<_>>(),
        })
    });
    json!({
        "format": FORMAT,
        "version": env!("CARGO_PKG_VERSION"),
        "mark": mark_to_saved(mark(KNOWN_TEXT)),
        "at": cache.now_unix,
        "logs": logs.collect::<Vec<_>>(),
    })
}

fn from_saved(value: &Value, now_unix: i64) -> Option<LogCache> {
    let at = value["at"].as_i64()?;
    let ours = value["format"] == FORMAT
        && value["version"] == env!("CARGO_PKG_VERSION")
        && mark_from_saved(&value["mark"])? == mark(KNOWN_TEXT);
    if !ours || !(0..=MAX_AGE).contains(&now_unix.checked_sub(at)?) {
        return None;
    }
    let mut cache = LogCache::default();
    cache.now_unix = at;
    let logs = value["logs"].as_array()?.iter();
    cache.logs = logs.map(memory_from_saved).collect::<Option<_>>()?;
    Some(cache)
}

/// What the file holds; an empty memory when it cannot be used.
pub fn load(path: &Path, now_unix: i64) -> LogCache {
    let read = || {
        let (file, length) = open_regular(path).ok()?;
        let mut bytes = Vec::new();
        let within = length <= MAX_FILE_BYTES;
        file.take(length)
            .read_to_end(&mut bytes)
            .ok()
            .filter(|_| within)?;
        from_saved(&serde_json::from_slice(&bytes).ok()?, now_unix)
    };
    read().unwrap_or_default()
}

/// Write the newest rows, at most `max_rows`. A file that would be too large is not written.
pub fn save(path: &Path, cache: &LogCache, max_rows: usize) -> io::Result<()> {
    let bytes = serde_json::to_vec(&to_saved(cache, max_rows))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    write_whole(path, &bytes)
}

/// The file of one program that keeps running, written now and then.
#[derive(Debug)]
pub struct Saved {
    path: PathBuf,
    /// When it was written last and how much had been read by then.
    last: Option<(Instant, u64)>,
}

impl Saved {
    pub fn at(path: PathBuf) -> Self {
        Self { path, last: None }
    }

    pub fn load(&self, now_unix: i64) -> LogCache {
        load(&self.path, now_unix)
    }

    fn is_due(&self, now: Instant, bytes_read: u64) -> bool {
        self.last.is_none_or(|(at, before)| {
            bytes_read != before && now.saturating_duration_since(at) >= EVERY
        })
    }

    /// Write the file if there is something new and enough time has passed. After an error it
    /// waits as long as after a success.
    pub fn follow(&mut self, cache: &LogCache, now: Instant) -> io::Result<()> {
        if !self.is_due(now, cache.bytes_read) {
            return Ok(());
        }
        self.last = Some((now, cache.bytes_read));
        save(&self.path, cache, MAX_SAVED_ROWS)
    }
}
