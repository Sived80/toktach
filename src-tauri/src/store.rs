//! What the user chose, in one small file. Their meaning belongs to the interface.

use monitor_reader::files::write_whole;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

const MAX_CHOICES: usize = 64;
const MAX_WORD: usize = 32;

/// Names and values are short words: nothing else can come from the settings.
pub fn checked(choices: Value) -> io::Result<Value> {
    let short = |word: &str| word.len() <= MAX_WORD;
    let usable = choices.as_object().is_some_and(|all| {
        all.len() <= MAX_CHOICES
            && all
                .iter()
                .all(|(name, value)| short(name) && value.as_str().is_some_and(short))
    });
    if usable {
        Ok(choices)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

/// No file yet means no choice yet.
pub fn load(file: &Path) -> io::Result<Value> {
    match fs::read(file) {
        Ok(bytes) => checked(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(error) => Err(error),
    }
}

pub fn save(file: &Path, choices: &Value) -> io::Result<()> {
    write_whole(file, choices.to_string().as_bytes())
}

/// The place of the only copy that runs, or None when another copy has it. The system frees it
/// when the program ends, however it ends.
pub fn only_one(file: &Path) -> io::Result<Option<File>> {
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    let place = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file)?;
    match place.try_lock() {
        Ok(()) => Ok(Some(place)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
