//! How full the last conversation is, and the plan of the account, from the rows of a log.

use monitor_core::conversation::{Context, Latest, LogState, StateSpec};
use monitor_core::route::route_from_json;
use serde_json::{json, Value};

const NOW: i64 = 1_800_000_000;

fn spec_from(context: Value, plan: Value) -> Result<StateSpec, String> {
    let mut read = json!({
        "jsonl": {"id": "log", "dir": "~/.demo", "file": "*.jsonl", "time": "/at",
                  "identity": ["/id"], "identity_scope": "all"},
        "sums": {"windows": [18000], "fields": [{"name": "input", "json": "/in"}]}
    });
    for (key, value) in [("context", context), ("plan", plan)] {
        if !value.is_null() {
            read[key] = value;
        }
    }
    let route = json!({"id": "demo", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": [], "endpoints": [], "source_level": "L2", "reads": [read]});
    let route = route_from_json(&route).map_err(|error| format!("{error:?}"))?;
    Ok(route.local.logs[0].state.clone())
}

fn context() -> Value {
    json!({"used": "/used", "size": "/size", "model": "/model", "effort": "/effort", "not_when": "/helper"})
}

fn spec() -> StateSpec {
    spec_from(context(), json!("/plan")).unwrap()
}

fn log(rows: &[Value]) -> LogState {
    let mut state = LogState::default();
    rows.iter()
        .for_each(|row| state.see(&spec(), "/at", NOW, row));
    state
}

fn latest(logs: &[LogState]) -> Latest {
    let mut latest = Latest::default();
    logs.iter().for_each(|log| latest.add(log));
    latest
}

fn percent(latest: &Latest) -> Option<f64> {
    latest.context().map(|context| context.used_percent)
}

#[test]
fn the_last_row_counts_with_the_model_named_before_it() {
    let found = latest(&[log(&[
        json!({"at": NOW - 9, "model": "old", "effort": "low"}),
        json!({"at": NOW - 8, "used": 90, "size": 200}),
        json!({"at": NOW - 7, "model": "new", "effort": "high"}),
        json!({"at": NOW - 6, "used": 50, "size": 200}),
        json!({"at": NOW - 5, "other": 1}),
    ])]);
    let wanted = Context {
        used_percent: 25.0,
        model: Some("new".into()),
        effort: Some("high".into()),
    };
    assert_eq!(found.context(), Some(wanted));
}

#[test]
fn the_newest_conversation_wins_and_one_of_a_helper_is_not_one() {
    let row = |age: i64, used: u64| json!({"at": NOW - age, "used": used, "size": 100});
    let helper = log(&[json!({"at": NOW - 3, "helper": "x"}), row(1, 70)]);
    let logs = [
        log(&[row(20, 10)]),
        log(&[row(10, 20)]),
        helper,
        log(&[row(30, 30)]),
    ];
    assert_eq!(percent(&latest(&logs)), Some(20.0));
}

#[test]
fn what_cannot_be_true_is_not_shown() {
    for (used, size) in [
        (json!(-1), json!(10)),
        (json!(5), json!(0)),
        (json!(5), Value::Null),
        (json!("x"), json!(10)),
    ] {
        let row = json!({"at": NOW, "used": used, "size": size});
        assert_eq!(percent(&latest(&[log(&[row])])), None);
    }
    let over = json!({"at": NOW, "used": 30, "size": 10});
    assert_eq!(percent(&latest(&[log(&[over])])), Some(100.0));
    let named = json!({"at": NOW, "used": 1, "size": 10, "model": "a private sentence"});
    assert_eq!(latest(&[log(&[named])]).context().unwrap().model, None);
}

#[test]
fn a_row_of_the_future_is_left_for_later() {
    let state = log(&[json!({"at": NOW + 5, "used": 5, "size": 10, "plan": "pro"})]);
    assert!(!state.is_settled());
    let found = latest(&[state]);
    assert_eq!((found.context(), found.plan()), (None, None));
    assert!(log(&[json!({"at": NOW, "used": 5, "size": 10})]).is_settled());
}

#[test]
fn the_tokens_can_be_in_parts_and_the_size_elsewhere() {
    let context = json!({"used": ["/new", "/cached"], "model": "/model"});
    let spec = spec_from(context, Value::Null).unwrap();
    let see = |rows: &[Value]| {
        let mut state = LogState::default();
        rows.iter()
            .for_each(|row| state.see(&spec, "/at", NOW, row));
        latest(&[state])
    };
    let row = json!({"at": NOW - 9, "model": "big", "new": 10, "cached": 40});
    let mut found = see(&[
        row,
        // Rows the program writes by itself: nothing was sent.
        json!({"at": NOW - 5, "model": "<none>", "new": 0, "cached": 0}),
        json!({"at": NOW - 4, "new": 5}),
    ]);
    // Without a size nothing is shown, nor with the size of another model.
    assert_eq!(percent(&found), None);
    found.merge(Latest::of_window("other", 100.0));
    assert_eq!(percent(&found), None);
    found.merge(Latest::of_window("big", 200.0));
    assert_eq!(percent(&found), Some(25.0));
}

#[test]
fn a_mark_that_says_no_leaves_the_conversation_in() {
    let row = |helper: Value| json!({"at": NOW, "helper": helper, "used": 5, "size": 10});
    assert_eq!(percent(&latest(&[log(&[row(json!(false))])])), Some(50.0));
    assert_eq!(percent(&latest(&[log(&[row(json!(true))])])), None);
}

#[test]
fn an_answer_to_another_account_fills_the_context_but_is_not_a_use_of_this_one() {
    let mut context = context();
    context["other_account"] = json!({"json": "/from", "equals": "app"});
    let spec = spec_from(context, Value::Null).unwrap();
    let see = |rows: &[Value]| {
        let mut state = LogState::default();
        rows.iter()
            .for_each(|row| state.see(&spec, "/at", NOW, row));
        state
    };
    let row =
        |age: i64, from: &str| json!({"at": NOW - age, "from": from, "used": 50, "size": 200});
    let app = see(&[row(3, "app")]);
    assert_eq!(latest(std::slice::from_ref(&app)).last_use(), None);
    let both = latest(&[see(&[row(9, "terminal"), row(5, "app")]), app]);
    assert_eq!(
        (percent(&both), both.last_use()),
        (Some(25.0), Some(NOW - 9))
    );
    let used = |context: Option<Context>| context.map(|context| context.used_percent);
    let apart = latest(&[
        see(&[row(9, "terminal")]),
        see(&[json!({"at": NOW - 5, "from": "app", "used": 80, "size": 200})]),
    ]);
    let known = [apart.own_context(), apart.other_context(), apart.context()];
    assert_eq!(known.map(used), [Some(25.0), Some(40.0), Some(40.0)]);
    // Without a word on who asked, it is a use.
    let silent = see(&[json!({"at": NOW - 2, "used": 50, "size": 200})]);
    assert_eq!(latest(&[silent]).last_use(), Some(NOW - 2));
}

#[test]
fn the_plan_is_the_newest_one_whoever_wrote_it() {
    let row = |age: i64, plan: &str| json!({"at": NOW - age, "plan": plan});
    let helper = log(&[json!({"at": NOW - 9, "helper": 1}), row(1, "pro")]);
    assert_eq!(
        latest(&[log(&[row(5, "plus")]), helper]).plan(),
        Some("pro")
    );
}

#[test]
fn the_declaration_is_closed() {
    assert!(spec_from(Value::Null, Value::Null).is_ok());
    assert!(spec_from(json!({"used": "/u", "size": "/s"}), Value::Null).is_ok());
    for bad in [
        json!({"used": []}),
        json!({"size": "/s"}),
        json!({"used": "u", "size": "/s"}),
        json!({"used": "/u", "size": "/s", "x": "/x"}),
    ] {
        assert!(spec_from(bad, Value::Null).is_err());
    }
    assert!(spec_from(Value::Null, json!("plan")).is_err());
}

#[test]
fn each_account_has_its_own_size_of_the_same_model() {
    let context = json!({"used": "/used", "model": "/model",
        "other_account": {"json": "/from", "equals": "app"}});
    let spec = spec_from(context, Value::Null).unwrap();
    let of = |from: &str| {
        let mut state = LogState::default();
        let row = json!({"at": NOW - 9, "from": from, "model": "big", "used": 50});
        state.see(&spec, "/at", NOW, &row);
        state
    };
    let mut found = latest(&[of("terminal"), of("app")]);
    let used = |context: Option<Context>| context.map(|context| context.used_percent);
    found.merge(Latest::of_window("big", 100.0));
    // Until its own is known, the size of the other one is good.
    assert_eq!(used(found.other_context()), Some(50.0));
    found.merge(Latest::of_window("big", 500.0).of_other_account());
    assert_eq!(used(found.own_context()), Some(50.0));
    assert_eq!(used(found.other_context()), Some(10.0));
}
