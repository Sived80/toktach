//! What happened, for who looks into a problem: a small file of this machine and, when the user
//! wants it, one report to hand over.
//!
//! Only names of the catalog, outcomes, percentages and times are given to it. Every line is
//! masked all the same before it is written, and looked at again before it enters a report.

use crate::files::{open_tail, write_whole};
use crate::sealed::{seal, PublicKey};
use monitor_core::daily::last_days;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Under the home folder, with the other files of this program.
const FILE: &str = ".toktach/events.log";
/// The file in use and three older ones.
const MAX_BYTES: u64 = 1_000_000;
const OLDER: usize = 3;
/// Shorter names are found inside too many other words.
const SHORTEST_NAME: usize = 3;
const LONGEST_WORD: usize = 31;
const SECRETS: [&str; 5] = ["token", "secret", "password", "apikey", "authorization"];
const REMOVED: &str = "[line removed]";

/// Why there is no report. Nothing was written in either case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Seal,
    Write,
}

impl Fault {
    pub fn name(self) -> &'static str {
        match self {
            Self::Seal => "seal",
            Self::Write => "write",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warning => "WARNING",
        }
    }
}

/// Seconds of the clock as the user reads them, with the distance from UTC.
fn time_text(unix: i64, offset_minutes: i32) -> String {
    let local = unix + i64::from(offset_minutes) * 60;
    let second = local.rem_euclid(86_400);
    let day = last_days(unix, 1, offset_minutes).remove(0).name;
    let (hours, minutes) = (second / 3_600, second / 60 % 60);
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let ahead = offset_minutes.abs();
    format!(
        "{day}T{hours:02}:{minutes:02}:{:02}{sign}{:02}:{:02}",
        second % 60,
        ahead / 60,
        ahead % 60
    )
}

/// What must not be read in a line: the home folder and the name of who uses the computer.
#[derive(Debug, Clone, Default)]
struct Mask {
    /// In small letters, each with what takes its place.
    private: Vec<(String, &'static str)>,
}

fn replace(text: &str, small: &str, by: &str) -> String {
    let (mut out, mut from) = (String::new(), 0);
    // Only the letters of ASCII change, so the places are the same in both texts.
    let lower = text.to_ascii_lowercase();
    while let Some(at) = lower[from..].find(small) {
        out.push_str(&text[from..from + at]);
        out.push_str(by);
        from += at + small.len();
    }
    out.push_str(&text[from..]);
    out
}

fn mask_word(word: &str) -> String {
    let bare = word.trim_matches(|letter: char| !letter.is_alphanumeric());
    let is_address = |text: &str| text.parse::<IpAddr>().is_ok_and(|ip| !ip.is_loopback());
    let host = bare.rsplit_once(':').map_or(bare, |(host, _)| host);
    let opaque = |part: &str| {
        part.len() > LONGEST_WORD && part.chars().any(|letter| letter.is_ascii_digit())
    };
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    if let Some((name, value)) = word.split_once(['=', ':']) {
        let name = name.trim_matches(|letter: char| !letter.is_alphanumeric());
        let name = name.to_ascii_lowercase().replace(['_', '-'], "");
        if !value.is_empty() && SECRETS.iter().any(|secret| name.ends_with(secret)) {
            return "[secret]".to_string();
        }
    }
    match word {
        _ if word.split_once('@').is_some_and(|(who, _)| !who.is_empty()) => "[email]".to_string(),
        _ if is_address(bare) || is_address(host) => "[address]".to_string(),
        _ if word.split(|letter| !is_plain(letter)).any(opaque) => "[secret]".to_string(),
        _ => word.to_string(),
    }
}

impl Mask {
    fn of(home: &Path) -> Self {
        let whole = home.to_string_lossy().to_ascii_lowercase();
        let mut private = Vec::new();
        if whole.len() >= SHORTEST_NAME {
            for form in [whole.replace('\\', "/"), whole.replace('/', "\\"), whole] {
                private.push((form, "~"));
            }
        }
        let name = home.file_name().unwrap_or_default().to_string_lossy();
        if name.len() >= SHORTEST_NAME {
            private.push((name.to_ascii_lowercase(), "[me]"));
        }
        Self { private }
    }

    /// One line, with nothing that says who or where.
    fn line(&self, text: &str) -> String {
        let masked = self
            .private
            .iter()
            .fold(text.to_string(), |text, (one, by)| replace(&text, one, by));
        let words: Vec<String> = masked.split_whitespace().map(mask_word).collect();
        words.join(" ")
    }

    /// The last look at a line of a report: one that still changes was not written by this program.
    fn checked<'a>(&self, line: &'a str) -> &'a str {
        let text = line.splitn(3, '\t').last().unwrap_or(line);
        let same = text
            .split_whitespace()
            .eq(self.line(text).split_whitespace());
        if same {
            line
        } else {
            REMOVED
        }
    }
}

/// What an AI shows, in one line.
pub fn state_of(provider: &Value) -> (Level, String) {
    let mut words = vec![provider["state"].as_str().unwrap_or("?").to_string()];
    for limit in provider["limits"].as_array().into_iter().flatten() {
        let window = limit["windowMinutes"].as_i64().unwrap_or(0);
        let used = limit["usedPercent"].as_f64();
        let used = used.map_or("?".to_string(), |used| format!("{used:.0}%"));
        words.push(format!("{window}min={used}"));
    }
    if let Some(loaded) = provider["local"]["loaded"].as_array() {
        words.push(format!("loaded={}", loaded.len()));
    }
    if let Some(link) = provider["link"]["state"].as_str() {
        words.push(format!("link={link}"));
    }
    let Some(problem) = provider["problem"].as_str() else {
        return (Level::Info, words.join(" "));
    };
    words.push(format!("problem={problem}"));
    (Level::Warning, words.join(" "))
}

#[derive(Debug, Default)]
pub struct Journal {
    path: PathBuf,
    mask: Mask,
    offset_minutes: i32,
    /// The last thing said of each subject.
    said: HashMap<String, String>,
}

impl Journal {
    pub fn new(home: &Path) -> Self {
        Self {
            path: home.join(FILE),
            mask: Mask::of(home),
            ..Self::default()
        }
    }

    pub fn set_offset(&mut self, minutes: i32) {
        self.offset_minutes = minutes;
    }

    fn older(&self, index: usize) -> PathBuf {
        match index {
            0 => self.path.clone(),
            _ => self.path.with_extension(format!("{index}.log")),
        }
    }

    /// The oldest file makes room when the present one is full.
    fn turn(&self) -> io::Result<()> {
        if fs::metadata(&self.path).map_or(0, |about| about.len()) < MAX_BYTES {
            return Ok(());
        }
        for index in (0..OLDER).rev() {
            let from = self.older(index);
            if from.is_file() {
                fs::rename(from, self.older(index + 1))?;
            }
        }
        Ok(())
    }

    fn write(&self, line: &str) -> io::Result<()> {
        self.path.parent().map_or(Ok(()), fs::create_dir_all)?;
        self.turn()?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(line.as_bytes())
    }

    /// Say what happened. A program that cannot write its journal works all the same.
    pub fn note(&self, now_unix: i64, level: Level, text: &str) {
        let when = time_text(now_unix, self.offset_minutes);
        let line = format!("{when}\t{}\t{}\n", level.name(), self.mask.line(text));
        let _ = self.write(&line);
    }

    /// Say how a subject is, only when it is no longer as last said.
    pub fn change(&mut self, now_unix: i64, subject: &str, (level, state): (Level, String)) {
        if self.said.get(subject) != Some(&state) {
            self.note(now_unix, level, &format!("{subject} {state}"));
            self.said.insert(subject.to_string(), state);
        }
    }

    /// All that is known, oldest first, for who looks into a problem.
    pub fn report(&self, version: &str) -> io::Result<String> {
        let (system, machine) = (std::env::consts::OS, std::env::consts::ARCH);
        let mut report = format!("TokTach {version}, {system} {machine}\n");
        report.push_str("No conversation, account, address or name is in this file.\n\n");
        for index in (0..=OLDER).rev() {
            let mut bytes = Vec::new();
            match open_tail(&self.older(index), 2 * MAX_BYTES) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                found => found?.reader.read_to_end(&mut bytes)?,
            };
            for line in String::from_utf8_lossy(&bytes).lines() {
                report.push_str(self.mask.checked(line));
                report.push('\n');
            }
        }
        Ok(report)
    }

    /// Write the report in a folder and say where it is: closed with the key or, without one,
    /// readable by all. One that cannot be closed is not written, not even in the other way.
    pub fn export(
        &self,
        folder: &Path,
        version: &str,
        now_unix: i64,
        key: Option<&PublicKey>,
    ) -> Result<PathBuf, Fault> {
        let report = self.report(version).map_err(|_| Fault::Write)?;
        let (name, text) = match key {
            Some(key) => ("report", seal(&report, key).ok_or(Fault::Seal)?),
            None => ("log", report),
        };
        let when = time_text(now_unix, self.offset_minutes);
        let when = when[..19].replace([':', '-'], "").replace('T', "-");
        let path = folder.join(format!("toktach-{name}-{when}.txt"));
        write_whole(&path, text.as_bytes()).map_err(|_| Fault::Write)?;
        Ok(path)
    }
}
