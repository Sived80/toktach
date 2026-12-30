//! `export`: one line of JSON with what an interface receives; here are its arguments.

use crate::args::{next_value, parse_number, ArgsError};
use monitor_reader::session::Period;

const MAX_DAYS: usize = 92;
const DEFAULT_DAYS: usize = 30;
/// The widest offsets in use.
const MAX_OFFSET: i32 = 14 * 60;

/// Take these flags out of the arguments; the others are returned as they are.
pub fn split_period(args: &[String]) -> Result<(Vec<String>, Period), ArgsError> {
    let mut period = Period {
        days: DEFAULT_DAYS,
        utc_offset: 0,
        ask: false,
    };
    let mut rest = Vec::new();
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        match flag.as_str() {
            "--days" => period.days = parse_number(flag, &next_value(&mut items, flag)?)?,
            "--ask" => period.ask = true,
            "--utc-offset" => {
                period.utc_offset = parse_number(flag, &next_value(&mut items, flag)?)?;
            }
            _ => rest.push(flag.clone()),
        }
    }
    if !(1..=MAX_DAYS).contains(&period.days) {
        return Err(ArgsError::BadValue("--days".into()));
    }
    if !(-MAX_OFFSET..=MAX_OFFSET).contains(&period.utc_offset) {
        return Err(ArgsError::BadValue("--utc-offset".into()));
    }
    Ok((rest, period))
}
