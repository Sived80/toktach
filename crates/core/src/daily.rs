//! Use by calendar day and model, for the rows that also make the rolling sums.
//!
//! Three amounts that never overlap: input, output and what was read from a cache. A number that a
//! row does not give makes the amount of that day unknown, never smaller.

use crate::cost::Cost;
use crate::extract::Count;
use crate::instant::date_of;
use std::collections::BTreeMap;

const DAY_SECONDS: i64 = 86_400;
/// Most models told apart in one log; the others are taken together.
const MAX_MODELS: usize = 16;
const OTHER: &str = "other";

/// A calendar day: its date and its first second. It ends where the next one starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// `YYYY-MM-DD`.
    pub name: String,
    pub starts: i64,
}

/// The last `count` days, the present one included, for a clock that is `offset_minutes` ahead of
/// UTC. A front end that knows when the clocks change builds its own list.
pub fn last_days(now_unix: i64, count: usize, offset_minutes: i32) -> Vec<Day> {
    let offset = i64::from(offset_minutes) * 60;
    let today = (now_unix + offset).div_euclid(DAY_SECONDS);
    let first = today + 1 - i64::try_from(count).unwrap_or(0);
    (first..=today)
        .map(|day| Day {
            name: date_of(day),
            starts: day * DAY_SECONDS - offset,
        })
        .collect()
}

/// What a number of a row counts as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Input,
    Output,
    Cached,
}

/// For each number of a row, what it counts as; one inside another leaves the amount of that one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share {
    pub kind: Kind,
    pub taken_from: Option<Kind>,
}

/// What one model did in one day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayUse {
    /// Input, output and cached; `None` when a row did not say it.
    pub amounts: [Option<f64>; 3],
    pub cost: Cost,
}

impl DayUse {
    const NONE: Self = Self {
        amounts: [Some(0.0); 3],
        cost: Cost {
            dollars: 0.0,
            priced: 0,
            unpriced: 0,
        },
    };

    /// True when at least one response was counted.
    pub fn any(&self) -> bool {
        self.cost.priced + self.cost.unpriced > 0
    }

    fn add(&mut self, other: &Self) {
        for (amount, more) in self.amounts.iter_mut().zip(other.amounts) {
            *amount = amount.zip(more).map(|(amount, more)| amount + more);
        }
        self.cost.dollars += other.cost.dollars;
        self.cost.priced += other.cost.priced;
        self.cost.unpriced += other.cost.unpriced;
    }
}

fn amounts_of(shares: &[Option<Share>], numbers: &[Count]) -> [Option<f64>; 3] {
    let mut amounts = [Some(0.0); 3];
    for (share, number) in shares.iter().zip(numbers) {
        let Some(share) = share else { continue };
        let value = match number {
            Count::Whole(value) => Some(*value),
            _ => None,
        };
        let mut change = |kind: Kind, sign: f64| {
            let amount = &mut amounts[kind as usize];
            *amount = amount
                .zip(value)
                .map(|(amount, value)| amount + sign * value);
        };
        change(share.kind, 1.0);
        if let Some(kind) = share.taken_from {
            change(kind, -1.0);
        }
    }
    // A part larger than its whole says nothing of either.
    let too_small = amounts.map(|amount| amount.is_some_and(|amount| amount < 0.0));
    for share in shares.iter().flatten() {
        if share
            .taken_from
            .is_some_and(|kind| too_small[kind as usize])
        {
            amounts[share.kind as usize] = None;
        }
    }
    amounts.map(|amount| amount.filter(|amount| *amount >= 0.0))
}

/// The use of each day, in the order of the days it was asked for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DailyUse {
    pub models: BTreeMap<String, Vec<DayUse>>,
    /// The earliest instant the source says something about, before the days too.
    pub since: Option<i64>,
    /// Something was left out: a day without rows is then unknown, not empty.
    pub incomplete: bool,
}

impl DailyUse {
    fn at(&mut self, model: &str, day: usize, days: usize, found: &DayUse) {
        let known = self.models.contains_key(model) || self.models.len() < MAX_MODELS;
        let name = if known { model } else { OTHER };
        let list = self.models.entry(name.into());
        list.or_insert_with(|| vec![DayUse::NONE; days])[day].add(found);
    }

    pub fn see(&mut self, instant: i64) {
        self.since = Some(self.since.map_or(instant, |since| since.min(instant)));
    }

    /// Add another source of the same AI, over the same days.
    pub fn merge(&mut self, other: &Self) {
        self.incomplete |= other.incomplete;
        other.since.iter().for_each(|since| self.see(*since));
        for (model, days) in &other.models {
            for (index, found) in days.iter().enumerate() {
                self.at(model, index, days.len(), found);
            }
        }
    }
}

/// Splits the rows of one log.
pub(crate) struct Splitter {
    days: Vec<i64>,
    shares: Vec<Option<Share>>,
    pub(crate) found: DailyUse,
}

impl Splitter {
    pub(crate) fn new(days: &[Day], shares: Vec<Option<Share>>) -> Self {
        Self {
            days: days.iter().map(|day| day.starts).collect(),
            shares,
            found: DailyUse::default(),
        }
    }

    /// Add a response that is not in the future. One without any token used nothing.
    pub(crate) fn add(
        &mut self,
        instant: i64,
        model: Option<&str>,
        numbers: &[Count],
        dollars: Option<f64>,
    ) {
        self.found.see(instant);
        let started = self.days.partition_point(|starts| *starts <= instant);
        let empty = numbers.iter().all(|number| *number == Count::Whole(0.0));
        let Some(day) = started.checked_sub(1).filter(|_| !empty) else {
            return;
        };
        let mut cost = Cost::default();
        cost.add(dollars);
        let amounts = amounts_of(&self.shares, numbers);
        let count = self.days.len();
        self.found.at(
            model.unwrap_or(OTHER),
            day,
            count,
            &DayUse { amounts, cost },
        );
    }
}
