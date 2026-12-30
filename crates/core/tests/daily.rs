//! Use by calendar day and model, from the rows of a log.

use monitor_core::daily::{last_days, DailyUse, Day};
use monitor_core::jsonl::{Aggregator, JsonlSpec};
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::{json, Value};

/// Noon UTC of 2026-03-02.
const NOW: i64 = 1_772_452_800;
const DAY: i64 = 86_400;

fn fields() -> Value {
    json!([
        {"name": "input", "json": "/u/in", "counts_as": "input"},
        {"name": "cached", "json": "/u/cached", "inside": "input", "counts_as": "cached"},
        {"name": "written", "json": "/u/written", "inside": "input"},
        {"name": "output", "json": "/u/out", "counts_as": "output"}
    ])
}

fn route(fields: Value, cost: Value) -> Result<RouteSpec, String> {
    let mut sums = json!({"windows": [18000], "fields": fields});
    if !cost.is_null() {
        sums["cost"] = cost;
    }
    let rates = json!({"input": 1, "cached": 0.5, "written": 2, "output": 10});
    let value = json!({
        "id": "demo", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": [], "endpoints": [], "source_level": "L2",
        "prices": {"currency": "USD", "verified_at": "2026-03-01", "models": {"m": {"rates": rates}}},
        "reads": [{"jsonl": {"id": "log", "dir": "~/.demo", "file": "*.jsonl", "time": "/at",
                             "identity": ["/id"], "identity_scope": "all"}, "sums": sums}]
    });
    route_from_json(&value).map_err(|error| format!("{error:?}"))
}

fn cost() -> Value {
    json!({"model": "/model", "only": {"json": "/speed", "equals": "standard"}, "prompt": ["input"]})
}

fn use_of(rows: &[Value], days: &[Day]) -> DailyUse {
    let route = route(fields(), cost()).unwrap();
    let sums = route.local.logs[0].sums.as_ref().unwrap();
    let spec = JsonlSpec {
        time: "/at".into(),
        tokens: sums.fields.iter().map(|field| field.json.clone()).collect(),
        dedupe: vec!["/id".into()],
        windows: sums.windows.clone(),
        max_line_bytes: 10_000,
        max_dedupe: 100,
        max_dedupe_bytes: 10_000,
        cost: sums.pricing(route.local.prices.as_ref()).unwrap(),
    };
    let mut aggregator = Aggregator::new(&spec, NOW).by_day(days, sums.shares().unwrap());
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    aggregator.feed(text.as_bytes());
    aggregator.finish_with_days().1.unwrap()
}

fn row(id: u32, at: i64, model: &str, [input, cached, output]: [u64; 3]) -> Value {
    json!({"id": id, "at": at, "model": model, "speed": "standard",
           "u": {"in": input, "cached": cached, "written": 0, "out": output}})
}

#[test]
fn the_last_days_start_at_midnight_of_the_given_offset() {
    let names = |offset| -> Vec<(String, i64)> {
        let days = last_days(NOW, 3, offset);
        days.into_iter().map(|day| (day.name, day.starts)).collect()
    };
    let midnight = NOW - DAY / 2;
    let named = |name: &str, starts| (name.to_string(), starts);
    assert_eq!(
        names(0),
        vec![
            named("2026-02-28", midnight - 2 * DAY),
            named("2026-03-01", midnight - DAY),
            named("2026-03-02", midnight)
        ]
    );
    assert_eq!(names(60)[2], named("2026-03-02", midnight - 3600));
    assert_eq!(names(13 * 60)[2].0, "2026-03-03");
    assert_eq!(names(-13 * 60)[2].0, "2026-03-01");
    assert_eq!(last_days(951_782_400, 1, 0)[0].name, "2000-02-29");
}

#[test]
fn use_is_split_by_day_and_model_without_overlap() {
    let days = last_days(NOW, 2, 0);
    let midnight = days[1].starts;
    let found = use_of(
        &[
            row(1, midnight - 1, "m", [1_000_000, 400_000, 10]),
            row(2, midnight, "m", [100, 40, 7]),
            row(2, midnight, "m", [100, 40, 7]),
            row(3, midnight + 1, "other-model", [5, 0, 1]),
        ],
        &days,
    );
    let amounts = |model: &str, day: usize| found.models[model][day].amounts;
    assert_eq!(
        amounts("m", 0),
        [Some(600_000.0), Some(10.0), Some(400_000.0)]
    );
    assert_eq!(amounts("m", 1), [Some(60.0), Some(7.0), Some(40.0)]);
    let first = found.models["m"][0].cost;
    assert!((first.dollars - 0.8001).abs() < 1e-9 && first.unpriced == 0);
    let unknown = found.models["other-model"][1].cost;
    assert_eq!((unknown.priced, unknown.unpriced), (0, 1));
    assert_eq!(found.since, Some(midnight - 1));
}

#[test]
fn a_row_out_of_the_listed_prices_keeps_its_model() {
    let days = last_days(NOW, 1, 0);
    let mut fast = row(1, NOW, "m", [10, 0, 1]);
    fast["speed"] = json!("fast");
    let found = use_of(&[fast], &days);
    assert_eq!(found.models["m"][0].cost.unpriced, 1);
    assert_eq!(found.models["m"][0].amounts[0], Some(10.0));
}

#[test]
fn a_number_that_is_not_there_is_unknown_and_never_zero() {
    let days = last_days(NOW, 1, 0);
    let mut broken = row(1, NOW, "m", [10, 4, 3]);
    broken["u"].as_object_mut().unwrap().remove("cached");
    let too_large = row(2, NOW, "n", [10, 11, 3]);
    let found = use_of(&[broken, row(3, NOW, "m", [10, 4, 3]), too_large], &days);
    for model in ["m", "n"] {
        let [input, output, cached] = found.models[model][0].amounts;
        assert_eq!((input, cached), (None, None), "{model}");
        assert!(output.is_some());
    }
}

#[test]
fn rows_before_the_days_and_rows_without_tokens_only_say_since_when() {
    let days = last_days(NOW, 1, 0);
    let old = NOW - 5 * DAY;
    let found = use_of(
        &[row(1, old, "m", [9, 0, 9]), row(2, NOW, "z", [0, 0, 0])],
        &days,
    );
    assert_eq!((found.models.len(), found.since), (0, Some(old)));
}

#[test]
fn two_logs_are_added_and_the_earliest_start_stays() {
    let days = last_days(NOW, 2, 0);
    let mut one = use_of(&[row(1, NOW, "m", [10, 0, 1])], &days);
    let two = use_of(
        &[
            row(1, NOW - DAY, "m", [5, 0, 1]),
            row(2, NOW, "m", [1, 0, 1]),
        ],
        &days,
    );
    one.merge(&two);
    let inputs = |day: usize| one.models["m"][day].amounts[0];
    assert_eq!((inputs(0), inputs(1)), (Some(5.0), Some(11.0)));
    assert_eq!(one.since, Some(NOW - DAY));
}

#[test]
fn what_a_field_counts_as_must_leave_nothing_out() {
    let with = |index: usize, value: Value| {
        let mut fields = fields();
        fields[index]["counts_as"] = value;
        fields
    };
    assert!(route(fields(), cost()).is_ok());
    assert!(route(with(0, json!("money")), cost()).is_err());
    assert!(route(with(2, json!("cached")), cost()).is_ok());
    let mut missing = fields();
    missing[3].as_object_mut().unwrap().remove("counts_as");
    assert!(route(missing, cost()).is_err(), "a whole field without it");
    assert!(route(fields(), Value::Null).is_err(), "without a model");
}
