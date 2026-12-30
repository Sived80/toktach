//! `report-key --to FILE` makes the pair of keys of the reports, `report-open --key FILE --file
//! REPORT` reads one. Both are for the developer only.

use crate::args::{next_value, require, unknown_flag, ArgsError, RunError};
use monitor_reader::sealed::{new_pair, unseal};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{absolute, Path};

/// The values of the flags, in the order they are asked for.
fn values<const N: usize>(args: &[String], flags: [&str; N]) -> Result<[String; N], RunError> {
    let mut found: [Option<String>; N] = [const { None }; N];
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        let place = flags.iter().position(|known| known == flag);
        let place = place.ok_or_else(|| RunError::Args(unknown_flag(flag)))?;
        found[place] = Some(next_value(&mut items, flag).map_err(RunError::Args)?);
    }
    let mut whole = [const { String::new() }; N];
    for (index, value) in found.into_iter().enumerate() {
        whole[index] = require(value, flags[index]).map_err(RunError::Args)?;
    }
    Ok(whole)
}

fn is_in_a_repository(file: &Path) -> bool {
    file.ancestors().any(|folder| folder.join(".git").exists())
}

/// The private key goes in a new file and is never shown; the public one is the answer.
pub fn make_key(args: &[String]) -> Result<Vec<String>, RunError> {
    let io = |error: std::io::Error| RunError::Io(error.kind());
    let [file] = values(args, ["--to"])?;
    let file = absolute(file).map_err(io)?;
    if is_in_a_repository(&file) {
        let why = "--to: a private key stays out of every repository";
        return Err(RunError::Args(ArgsError::BadValue(why.into())));
    }
    let (private, public) = new_pair().ok_or(RunError::Io(ErrorKind::Other))?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut kept = options.open(file).map_err(io)?;
    writeln!(kept, "{private}").map_err(io)?;
    Ok(vec![public])
}

/// The lines of a report. Who sent it could have put anything in it, so what could give orders to
/// the terminal is left out.
pub fn open_report(args: &[String]) -> Result<Vec<String>, RunError> {
    let read = |file: &str| fs::read_to_string(file).map_err(|error| RunError::Io(error.kind()));
    let [key, file] = values(args, ["--key", "--file"])?;
    let report = unseal(&read(&file)?, &read(&key)?);
    let report = report.ok_or(RunError::Io(ErrorKind::InvalidData))?;
    let is_text = |letter: &char| *letter == '\t' || !letter.is_control();
    let clean = |line: &str| line.chars().filter(is_text).collect();
    Ok(report.lines().map(clean).collect())
}
