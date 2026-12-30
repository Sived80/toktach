//! What must not be forgotten when the program closes: the AIs the user wants asked nothing, and
//! those whose two accounts were seen to be one.

use crate::files::write_whole;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

const NOT_ASKED: &str = "not_asked";
const ONE_ACCOUNT: &str = "one_account";

#[derive(Debug, Default)]
pub struct Kept {
    /// Nothing is written without it.
    file: Option<PathBuf>,
    not_asked: BTreeSet<String>,
    one_account: BTreeSet<String>,
}

fn names(document: &Value, key: &str) -> BTreeSet<String> {
    let list = document[key].as_array().into_iter().flatten();
    list.filter_map(Value::as_str).map(String::from).collect()
}

fn turn(names: &mut BTreeSet<String>, ai: &str, inside: bool) -> bool {
    if inside {
        names.insert(ai.to_string())
    } else {
        names.remove(ai)
    }
}

impl Kept {
    /// A file that is not there, or not good, is as if nothing had been chosen.
    pub fn at(file: PathBuf) -> Self {
        let bytes = std::fs::read(&file).unwrap_or_default();
        let document = serde_json::from_slice(&bytes).unwrap_or_default();
        Self {
            file: Some(file),
            not_asked: names(&document, NOT_ASKED),
            one_account: names(&document, ONE_ACCOUNT),
        }
    }

    fn write(&self) -> io::Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        let document = json!({NOT_ASKED: self.not_asked, ONE_ACCOUNT: self.one_account});
        write_whole(file, document.to_string().as_bytes())
    }

    pub fn asks(&self, ai: &str) -> bool {
        !self.not_asked.contains(ai)
    }

    pub fn set_asks(&mut self, ai: &str, asks: bool) -> io::Result<()> {
        if turn(&mut self.not_asked, ai, !asks) {
            self.write()
        } else {
            Ok(())
        }
    }

    pub fn one_account(&self) -> &BTreeSet<String> {
        &self.one_account
    }

    /// What was seen now; an AI that is not named stays as it was.
    pub fn see_accounts(&mut self, seen: &[(&str, bool)]) -> io::Result<()> {
        let mut changed = false;
        for (ai, one) in seen {
            changed |= turn(&mut self.one_account, ai, *one);
        }
        if changed {
            self.write()
        } else {
            Ok(())
        }
    }
}
