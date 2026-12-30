//! What the counted tokens would cost at the public prices of the API. It is an estimate, never a
//! bill: a subscription is not charged this way. Every response is priced on its own, because the
//! price can depend on its length; one that cannot be priced is counted, never taken as free.

use crate::extract::Count;
use crate::form::{is_name, is_pointer, list, object, only_keys, text, Bad};
use crate::limits::{parse_only, Only};
use crate::recipe::{MAX_FIELDS, MAX_NAME_LEN};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

const PRICES_KEYS: [&str; 3] = ["currency", "verified_at", "models"];
const MODEL_KEYS: [&str; 2] = ["rates", "long"];
const LONG_KEYS: [&str; 2] = ["above", "rates"];
const COST_KEYS: [&str; 3] = ["model", "only", "prompt"];
const MAX_MODELS: usize = 64;
/// The rates are for this many tokens.
const PER: f64 = 1_000_000.0;

/// What a euro is worth, for who shows the estimates in euros.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exchange {
    pub dollars: f64,
    /// The day of the rate, as `YYYY-MM-DD`.
    pub on: &'static str,
}

/// The reference rate of the European Central Bank. It is written here like the prices in the
/// catalog, so nobody is asked for it; it is checked again for each version of the program.
pub const EURO: Exchange = Exchange {
    dollars: 1.0662,
    on: "2026-12-29",
};

type Rates = HashMap<String, f64>;

#[derive(Debug, Clone, PartialEq)]
struct ModelPrice {
    rates: Rates,
    /// The rates of a whole request whose prompt is longer than this.
    long: Option<(f64, Rates)>,
}

/// The prices of a route, in dollars for a million tokens of each named category.
#[derive(Debug, Clone, PartialEq)]
pub struct Prices {
    /// The day they were checked, as `YYYY-MM-DD`.
    pub verified_at: String,
    models: HashMap<String, ModelPrice>,
}

/// How the rows of a log are priced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostRule {
    pub model: String,
    /// Only rows with this text have the listed prices.
    pub only: Option<Only>,
    /// The categories that together are the length of the prompt.
    pub prompt: Vec<String>,
}

pub(crate) fn is_model(text: &str) -> bool {
    (1..=MAX_NAME_LEN).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn rate(value: &Value) -> Option<f64> {
    value.as_f64().filter(|rate| *rate >= 0.0)
}

fn parse_rates(value: Option<&Value>) -> Result<Rates, Bad> {
    let bad = || Bad::from("rates");
    let rates = object(value, "rates")?;
    if rates.is_empty() || rates.len() > MAX_FIELDS {
        return Err(bad());
    }
    let read = |(name, value): (&String, &Value)| rate(value).map(|rate| (name.clone(), rate));
    rates
        .iter()
        .map(read)
        .collect::<Option<_>>()
        .ok_or_else(bad)
}

fn parse_model(value: &Value) -> Result<ModelPrice, Bad> {
    let model = object(Some(value), "models")?;
    only_keys(model, &MODEL_KEYS, "models")?;
    let long = model.get("long").map(|value| {
        let long = object(Some(value), "long")?;
        only_keys(long, &LONG_KEYS, "long")?;
        let above = long.get("above").and_then(rate).ok_or("above")?;
        Ok::<_, Bad>((above, parse_rates(long.get("rates"))?))
    });
    Ok(ModelPrice {
        rates: parse_rates(model.get("rates"))?,
        long: long.transpose()?,
    })
}

pub(crate) fn parse_prices(value: &Value) -> Result<Prices, Bad> {
    let prices = object(Some(value), "prices")?;
    only_keys(prices, &PRICES_KEYS, "prices")?;
    text(prices, "currency", |text| text == "USD")?;
    let verified_at = text(prices, "verified_at", |text| text.len() == 10)?;
    let models = object(prices.get("models"), "models")?;
    if models.is_empty() || models.len() > MAX_MODELS || !models.keys().all(|name| is_model(name)) {
        return Err("models".into());
    }
    let read = |(name, value): (&String, &Value)| Ok((name.clone(), parse_model(value)?));
    let models = models.iter().map(read).collect::<Result<_, Bad>>()?;
    Ok(Prices {
        verified_at,
        models,
    })
}

pub(crate) fn parse_rule(value: &Value) -> Result<CostRule, Bad> {
    let rule: &Map<String, Value> = object(Some(value), "cost")?;
    only_keys(rule, &COST_KEYS, "cost")?;
    let name = |value: &Value| {
        let name = value.as_str().filter(|text| is_name(text))?;
        Some(name.to_string())
    };
    Ok(CostRule {
        model: text(rule, "model", is_pointer)?,
        only: rule.get("only").map(parse_only).transpose()?,
        prompt: list(rule, "prompt", MAX_FIELDS, name)?,
    })
}

/// A category of a log and the one it is already part of, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    pub inside: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Tier {
    /// By category; a detail without a price of its own is `None`.
    rates: Vec<Option<f64>>,
}

/// The prices of a route put in the order of the categories of one log.
#[derive(Debug, Clone, PartialEq)]
pub struct Pricing {
    inside: Vec<Option<usize>>,
    prompt: Vec<usize>,
    models: HashMap<String, (Tier, Option<(f64, Tier)>)>,
}

fn position(categories: &[Category], name: &str) -> Result<usize, Bad> {
    categories
        .iter()
        .position(|category| category.name == name)
        .ok_or_else(|| name.into())
}

/// Every rate must have its category, and every category that is not a detail its rate.
fn tier(categories: &[Category], rates: &Rates) -> Result<Tier, Bad> {
    for name in rates.keys() {
        position(categories, name)?;
    }
    let rate = |category: &Category| match rates.get(&category.name) {
        None if category.inside.is_none() => Err(category.name.clone()),
        rate => Ok(rate.copied()),
    };
    let rates = categories.iter().map(rate).collect::<Result<_, Bad>>()?;
    Ok(Tier { rates })
}

impl Pricing {
    pub fn new(prices: &Prices, rule: &CostRule, categories: &[Category]) -> Result<Self, Bad> {
        let whole = |category: &Category| {
            let Some(name) = &category.inside else {
                return Ok(None);
            };
            let index = position(categories, name)?;
            let nested = categories[index].inside.is_some();
            (!nested).then_some(Some(index)).ok_or_else(|| name.clone())
        };
        let priced = |(name, price): (&String, &ModelPrice)| {
            let long = price.long.as_ref().map(|(above, rates)| {
                let tier = tier(categories, rates)?;
                Ok::<_, Bad>((*above, tier))
            });
            let base = tier(categories, &price.rates)?;
            Ok::<_, Bad>((name.clone(), (base, long.transpose()?)))
        };
        Ok(Self {
            inside: categories.iter().map(whole).collect::<Result<_, Bad>>()?,
            prompt: rule
                .prompt
                .iter()
                .map(|name| position(categories, name))
                .collect::<Result<_, Bad>>()?,
            models: prices
                .models
                .iter()
                .map(priced)
                .collect::<Result<_, Bad>>()?,
        })
    }

    /// The dollars of one response, or `None` when its model, a number or their sum is not known.
    pub(crate) fn dollars(&self, model: Option<&str>, counts: &[Count]) -> Option<f64> {
        let amounts: Vec<f64> = counts
            .iter()
            .map(|count| match count {
                Count::Whole(value) => Some(*value),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let (base, long) = self.models.get(model?)?;
        let prompt: f64 = self.prompt.iter().map(|index| amounts[*index]).sum();
        let tier = match long {
            Some((above, tier)) if prompt > *above => tier,
            _ => base,
        };
        let mut own = amounts.clone();
        for (index, whole) in self.inside.iter().enumerate() {
            if let (Some(whole), Some(_)) = (whole, tier.rates[index]) {
                own[*whole] -= amounts[index];
            }
        }
        if own.iter().any(|amount| *amount < 0.0) {
            return None;
        }
        let parts = own.iter().zip(&tier.rates);
        Some(
            parts
                .map(|(own, rate)| own * rate.unwrap_or(0.0))
                .sum::<f64>()
                / PER,
        )
    }
}

/// The cost of some responses.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cost {
    pub dollars: f64,
    pub priced: u64,
    /// Responses with tokens and no known price: the dollars do not include them.
    pub unpriced: u64,
}

impl Cost {
    pub(crate) fn add(&mut self, dollars: Option<f64>) {
        match dollars {
            Some(dollars) => {
                self.dollars += dollars;
                self.priced += 1;
            }
            None => self.unpriced += 1,
        }
    }
}

/// Most models told apart; the others are taken together.
const MAX_SPLIT: usize = 16;
const OTHER: &str = "other";

/// The cost of one window, whole and by model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WindowCost {
    pub total: Cost,
    pub by_model: BTreeMap<String, Cost>,
}

impl WindowCost {
    /// Add a response. One without any token costs nothing and is left out.
    pub(crate) fn add(&mut self, model: Option<&str>, counts: &[Count], dollars: Option<f64>) {
        if counts.iter().all(|count| *count == Count::Whole(0.0)) {
            return;
        }
        self.total.add(dollars);
        let name = model
            .filter(|name| self.by_model.contains_key(*name) || self.by_model.len() < MAX_SPLIT);
        let name = name.unwrap_or(OTHER).to_string();
        self.by_model.entry(name).or_default().add(dollars);
    }
}
