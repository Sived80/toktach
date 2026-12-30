//! `status --every SECONDS [--times N]`: read again at a regular pace.

use crate::args::{next_value, parse_number, ArgsError};
use std::ops::RangeInclusive;
use std::time::Duration;

const SECONDS: RangeInclusive<u64> = 5..=86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    pub every: Duration,
    /// `None` goes on until the program is stopped.
    pub times: Option<u64>,
}

/// Take the two flags out of the arguments; the others are returned as they are.
pub fn split_repeat(args: &[String]) -> Result<(Vec<String>, Option<Repeat>), ArgsError> {
    let (mut rest, mut every, mut times) = (Vec::new(), None, None);
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        let slot = match flag.as_str() {
            "--every" => &mut every,
            "--times" => &mut times,
            _ => {
                rest.push(flag.clone());
                continue;
            }
        };
        *slot = Some(parse_number::<u64>(flag, &next_value(&mut items, flag)?)?);
    }
    let repeat = match (every, times) {
        (None, None) => None,
        (None, Some(_)) => return Err(ArgsError::MissingFlag("--every".into())),
        (Some(seconds), _) if !SECONDS.contains(&seconds) => {
            return Err(ArgsError::BadValue("--every".into()))
        }
        (_, Some(0)) => return Err(ArgsError::BadValue("--times".into())),
        (Some(seconds), times) => Some(Repeat {
            every: Duration::from_secs(seconds),
            times,
        }),
    };
    Ok((rest, repeat))
}
