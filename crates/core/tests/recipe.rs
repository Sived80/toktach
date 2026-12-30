use monitor_core::recipe::{
    apply, parse_recipe, Field, Reading, Recipe, RecipeError, Source, Transform, MAX_FIELDS,
    MAX_NAME_LEN, MAX_POINTER_LEN, TRANSFORM_NAMES,
};
use monitor_core::window::WindowKind;
use serde_json::{json, Value};

fn recipe(value: Value) -> Recipe {
    parse_recipe(&value).expect("a valid recipe")
}

fn value_of(outcome: &monitor_core::recipe::Outcome, name: &str) -> Option<Reading> {
    outcome
        .readings
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r.clone())
}

fn base() -> Value {
    json!({"id": "demo-key", "fields": [
        {"name": "used", "json": "/five_hour/utilization", "transform": "number"}
    ]})
}

#[test]
fn a_valid_recipe_is_read_into_fields() {
    let r = recipe(base());
    assert_eq!(r.id, "demo-key");
    assert_eq!(
        r.fields,
        vec![Field {
            name: "used".into(),
            source: Source::Json("/five_hour/utilization".into()),
            transform: Transform::Number,
        }]
    );
}

#[test]
fn headers_can_be_a_source() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "left", "header": "x-ratelimit-remaining", "transform": "number"}
    ]}));
    assert_eq!(
        r.fields[0].source,
        Source::Header("x-ratelimit-remaining".into())
    );
}

#[test]
fn every_transform_in_the_fixed_list_is_accepted() {
    for (text, expected) in [
        ("number", Transform::Number),
        ("percent_used", Transform::PercentUsed),
        (
            "percent_from_fraction_left",
            Transform::PercentFromFractionLeft,
        ),
        (
            "percent_from_percent_left",
            Transform::PercentFromPercentLeft,
        ),
        ("instant_unix", Transform::InstantUnix),
        ("text", Transform::Text),
        ("window_from_seconds", Transform::WindowFromSeconds),
    ] {
        let r = recipe(json!({"id": "x", "fields": [
            {"name": "f", "json": "/a", "transform": text}
        ]}));
        assert_eq!(r.fields[0].transform, expected, "{text}");
    }
}

#[test]
fn an_unknown_transform_is_an_error() {
    let r = parse_recipe(&json!({"id": "x", "fields": [
        {"name": "f", "json": "/a", "transform": "eval"}
    ]}));
    assert_eq!(r, Err(RecipeError::UnknownTransform("eval".into())));
}

#[test]
fn conditions_loops_and_expressions_cannot_be_written() {
    for key in ["if", "when", "for", "loop", "expr", "script", "filter"] {
        let mut value = base();
        value["fields"][0][key] = json!("anything");
        assert_eq!(
            parse_recipe(&value),
            Err(RecipeError::UnknownKey(key.into())),
            "{key}"
        );
    }
    let mut top = base();
    top["when"] = json!("x");
    assert_eq!(
        parse_recipe(&top),
        Err(RecipeError::UnknownKey("when".into()))
    );
}

#[test]
fn a_field_needs_exactly_one_source() {
    let none = parse_recipe(&json!({"id": "x", "fields": [{"name": "f", "transform": "text"}]}));
    assert!(matches!(none, Err(RecipeError::UnknownSource(_))));
    let both = parse_recipe(&json!({"id": "x", "fields": [
        {"name": "f", "json": "/a", "header": "h", "transform": "text"}
    ]}));
    assert!(matches!(both, Err(RecipeError::UnknownSource(_))));
}

#[test]
fn required_keys_are_checked() {
    assert_eq!(parse_recipe(&json!([1])), Err(RecipeError::NotAnObject));
    assert_eq!(
        parse_recipe(&json!({"fields": []})),
        Err(RecipeError::MissingKey("id".into()))
    );
    assert_eq!(
        parse_recipe(&json!({"id": "x"})),
        Err(RecipeError::MissingKey("fields".into()))
    );
    let nameless =
        parse_recipe(&json!({"id": "x", "fields": [{"json": "/a", "transform": "text"}]}));
    assert_eq!(nameless, Err(RecipeError::MissingKey("name".into())));
    let wrong = parse_recipe(&json!({"id": "", "fields": []}));
    assert!(matches!(wrong, Err(RecipeError::BadValue(_))));
}

#[test]
fn pointers_must_look_like_pointers() {
    let bad = parse_recipe(&json!({"id": "x", "fields": [
        {"name": "f", "json": "five_hour", "transform": "number"}
    ]}));
    assert!(matches!(bad, Err(RecipeError::BadValue(_))));
}

#[test]
fn applying_reads_values_from_the_body_and_the_headers() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "pct", "json": "/five_hour/utilization", "transform": "percent_used"},
        {"name": "reset", "json": "/five_hour/resets_at", "transform": "instant_unix"},
        {"name": "plan", "json": "/plan", "transform": "text"},
        {"name": "left", "header": "X-Remaining", "transform": "number"}
    ]}));
    let body = json!({"five_hour": {"utilization": 42.0, "resets_at": "2026-10-22T10:00:00Z"}, "plan": "Pro"});
    let out = apply(&r, Some(&body), &[("x-remaining", "7")]);
    assert_eq!(value_of(&out, "pct"), Some(Reading::Percent(42.0)));
    assert_eq!(
        value_of(&out, "reset"),
        Some(Reading::Instant(1_792_663_200))
    );
    assert_eq!(value_of(&out, "plan"), Some(Reading::Text("Pro".into())));
    assert_eq!(value_of(&out, "left"), Some(Reading::Number(7.0)));
    assert!(out.missing.is_empty());
}

#[test]
fn quota_transforms_convert_to_percent_used() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "a", "json": "/fraction", "transform": "percent_from_fraction_left"},
        {"name": "b", "json": "/percent", "transform": "percent_from_percent_left"}
    ]}));
    let out = apply(&r, Some(&json!({"fraction": 0.25, "percent": 40})), &[]);
    assert_eq!(value_of(&out, "a"), Some(Reading::Percent(75.0)));
    assert_eq!(value_of(&out, "b"), Some(Reading::Percent(60.0)));
}

#[test]
fn a_window_is_classified_by_its_length() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "w1", "json": "/short", "transform": "window_from_seconds"},
        {"name": "w2", "json": "/long", "transform": "window_from_seconds"}
    ]}));
    let out = apply(&r, Some(&json!({"short": 18000, "long": 604800})), &[]);
    assert_eq!(
        value_of(&out, "w1"),
        Some(Reading::Window(WindowKind::Short))
    );
    assert_eq!(
        value_of(&out, "w2"),
        Some(Reading::Window(WindowKind::Long))
    );
}

#[test]
fn what_cannot_be_read_is_reported_missing_and_never_invented() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "present", "json": "/a", "transform": "number"},
        {"name": "gone", "json": "/nope", "transform": "number"},
        {"name": "bad", "json": "/text", "transform": "number"},
        {"name": "hdr", "header": "absent", "transform": "number"}
    ]}));
    let out = apply(&r, Some(&json!({"a": 1, "text": "abc"})), &[]);
    assert_eq!(value_of(&out, "present"), Some(Reading::Number(1.0)));
    assert_eq!(out.missing, vec!["gone", "bad", "hdr"]);
    assert_eq!(out.readings.len(), 1);
}

#[test]
fn no_body_means_json_fields_are_missing_but_headers_still_work() {
    let r = recipe(json!({"id": "x", "fields": [
        {"name": "j", "json": "/a", "transform": "number"},
        {"name": "h", "header": "x-n", "transform": "number"}
    ]}));
    let out = apply(&r, None, &[("X-N", "3")]);
    assert_eq!(out.missing, vec!["j"]);
    assert_eq!(value_of(&out, "h"), Some(Reading::Number(3.0)));
}

#[test]
fn a_response_with_unknown_extra_fields_is_still_read() {
    let r = recipe(base());
    let body =
        json!({"five_hour": {"utilization": 5, "brand_new_field": [1, 2, 3]}, "extra": {"x": 1}});
    let out = apply(&r, Some(&body), &[]);
    assert_eq!(value_of(&out, "used"), Some(Reading::Number(5.0)));
}

// ---------------------------------------------------------------- the cap on what a recipe can do

/// No wildcard arm on purpose: adding a transform stops this file from compiling. A new transform
/// needs the owner's yes; only then is this test updated.
fn name_of(transform: Transform) -> &'static str {
    match transform {
        Transform::Number => "number",
        Transform::PercentUsed => "percent_used",
        Transform::PercentFromFractionLeft => "percent_from_fraction_left",
        Transform::PercentFromPercentLeft => "percent_from_percent_left",
        Transform::InstantUnix => "instant_unix",
        Transform::Text => "text",
        Transform::WindowFromSeconds => "window_from_seconds",
        Transform::Count => "count",
        Transform::Sum => "sum",
        Transform::Texts => "texts",
        Transform::Numbers => "numbers",
        Transform::Instants => "instants",
    }
}

#[test]
fn the_closed_list_of_transforms_is_pinned() {
    assert_eq!(TRANSFORM_NAMES.len(), 12);
    for (name, transform) in TRANSFORM_NAMES {
        assert_eq!(name_of(transform), name);
    }
}

fn fields(count: usize) -> Value {
    let items: Vec<Value> = (0..count)
        .map(|i| json!({"name": format!("f{i}"), "json": "/a", "transform": "number"}))
        .collect();
    json!({"id": "demo-key", "fields": items})
}

#[test]
fn a_recipe_has_a_cap_on_its_number_of_fields() {
    assert_eq!(MAX_FIELDS, 32);
    assert!(parse_recipe(&fields(MAX_FIELDS)).is_ok());
    assert_eq!(
        parse_recipe(&fields(MAX_FIELDS + 1)),
        Err(RecipeError::BadValue("fields".into()))
    );
}

fn one_field(key: &str, value: &str) -> Value {
    let mut field = json!({"name": "n", "json": "/a", "transform": "number"});
    if key == "header" {
        field.as_object_mut().unwrap().remove("json");
    }
    field[key] = json!(value);
    json!({"id": "demo-key", "fields": [field]})
}

#[test]
fn a_pointer_or_header_name_has_a_cap_on_its_length() {
    assert_eq!(MAX_POINTER_LEN, 200);
    let longest = format!("/{}", "a".repeat(MAX_POINTER_LEN - 1));
    assert!(parse_recipe(&one_field("json", &longest)).is_ok());
    assert_eq!(
        parse_recipe(&one_field("json", &format!("{longest}a"))),
        Err(RecipeError::BadValue("json".into()))
    );
    assert!(parse_recipe(&one_field("header", &"h".repeat(MAX_POINTER_LEN))).is_ok());
    assert_eq!(
        parse_recipe(&one_field("header", &"h".repeat(MAX_POINTER_LEN + 1))),
        Err(RecipeError::BadValue("header".into()))
    );
}

#[test]
fn a_field_name_has_a_cap_on_its_length() {
    assert_eq!(MAX_NAME_LEN, 64);
    assert!(parse_recipe(&one_field("name", &"n".repeat(MAX_NAME_LEN))).is_ok());
    assert_eq!(
        parse_recipe(&one_field("name", &"n".repeat(MAX_NAME_LEN + 1))),
        Err(RecipeError::BadValue("name".into()))
    );
}

// ---------------------------------------------------------------- lists: * in a path, count and sum

fn list_recipe(pointer: &str, transform: &str) -> Recipe {
    recipe(json!({"id": "lists", "fields": [
        {"name": "v", "json": pointer, "transform": transform}
    ]}))
}

fn only(recipe: &Recipe, body: Value) -> Option<Reading> {
    let out = apply(recipe, Some(&body), &[]);
    value_of(&out, "v")
}

#[test]
fn count_tells_how_many_elements_a_path_with_a_star_matched() {
    let r = list_recipe("/models/*", "count");
    let body = json!({"models": [{"size": 1}, {"size": 2}, {"size": 3}]});
    assert_eq!(only(&r, body), Some(Reading::Number(3.0)));
}

#[test]
fn an_empty_list_counts_zero_and_a_missing_list_is_absent() {
    let r = list_recipe("/models/*", "count");
    assert_eq!(only(&r, json!({"models": []})), Some(Reading::Number(0.0)));
    assert_eq!(only(&r, json!({"other": []})), None);
    assert_eq!(only(&r, json!({"models": 5})), None);
}

#[test]
fn sum_adds_the_numbers_a_path_with_a_star_matched() {
    let r = list_recipe("/models/*/size", "sum");
    let body = json!({"models": [{"size": 1}, {"size": 2.5}, {"size": 3}]});
    assert_eq!(only(&r, body), Some(Reading::Number(6.5)));
    assert_eq!(only(&r, json!({"models": []})), Some(Reading::Number(0.0)));
}

#[test]
fn the_sum_of_an_empty_list_is_a_plain_zero_not_a_negative_zero() {
    // -0.0 equals 0.0 in a comparison but prints as "-0": found in a field test.
    let r = list_recipe("/models/*/size", "sum");
    match only(&r, json!({"models": []})) {
        Some(Reading::Number(sum)) => {
            assert_eq!(sum, 0.0);
            assert!(sum.is_sign_positive(), "the zero is negative");
            assert_eq!(sum.to_string(), "0");
        }
        other => panic!("expected a number, got {other:?}"),
    }
}

#[test]
fn a_sum_with_a_missing_or_non_numeric_element_is_absent_never_understated() {
    let r = list_recipe("/models/*/size", "sum");
    assert_eq!(
        only(&r, json!({"models": [{"size": 1}, {"name": "x"}]})),
        None
    );
    assert_eq!(
        only(&r, json!({"models": [{"size": 1}, {"size": "big"}]})),
        None
    );
    assert_eq!(
        only(&r, json!({"models": [{"size": 1}, {"size": null}]})),
        None
    );
}

#[test]
fn stars_can_be_nested() {
    let body = json!({"data": [
        {"results": [{"n": 1}, {"n": 2}]},
        {"results": [{"n": 3}]}
    ]});
    let sum = list_recipe("/data/*/results/*/n", "sum");
    let count = list_recipe("/data/*/results/*", "count");
    assert_eq!(only(&sum, body.clone()), Some(Reading::Number(6.0)));
    assert_eq!(only(&count, body), Some(Reading::Number(3.0)));
}

#[test]
fn escaped_keys_and_indexes_still_work_around_a_star() {
    let r = list_recipe("/a~1b/*", "count");
    assert_eq!(only(&r, json!({"a/b": [1, 2]})), Some(Reading::Number(2.0)));
    let by_index = list_recipe("/rows/1/items/*", "count");
    let body = json!({"rows": [{"items": [1]}, {"items": [1, 2, 3, 4]}]});
    assert_eq!(only(&by_index, body), Some(Reading::Number(4.0)));
}

fn field(pointer_key: &str, pointer: &str, transform: &str) -> Value {
    json!({"id": "x", "fields": [{"name": "v", pointer_key: pointer, "transform": transform}]})
}

#[test]
fn a_star_and_an_aggregate_transform_go_together_or_not_at_all() {
    let bad = Err(RecipeError::BadValue("transform".into()));
    assert_eq!(parse_recipe(&field("json", "/m/*/size", "number")), bad);
    assert_eq!(parse_recipe(&field("json", "/m/size", "count")), bad);
    assert_eq!(parse_recipe(&field("json", "/m/size", "sum")), bad);
    assert_eq!(parse_recipe(&field("header", "x-n", "count")), bad);
    assert!(parse_recipe(&field("json", "/m/*", "count")).is_ok());
    assert!(parse_recipe(&field("json", "/m/*/size", "sum")).is_ok());
}

#[test]
fn a_star_is_only_a_whole_segment() {
    // "/m/a*" is an ordinary key that happens to contain a star: no wildcard, so no aggregate.
    assert_eq!(
        parse_recipe(&field("json", "/m/a*", "count")),
        Err(RecipeError::BadValue("transform".into()))
    );
    assert!(parse_recipe(&field("json", "/m/a*", "number")).is_ok());
}

#[test]
fn a_list_gives_every_value_in_order_or_nothing() {
    let body = json!({"m": [{"t": "b", "n": 2, "at": "1970-01-01T00:00:09Z"}, {"t": "a", "n": 1, "at": 5}]});
    let read = |path: &str, transform: &str| {
        let out = apply(&list_recipe(path, transform), Some(&body), &[]);
        out.readings.first().map(|(_, value)| value.clone())
    };
    let texts = Reading::Texts(vec!["b".into(), "a".into()]);
    assert!(
        !format!("{texts:?}").contains('b'),
        "texts are not shown in diagnostics"
    );
    assert_eq!(read("/m/*/t", "texts"), Some(texts));
    assert_eq!(
        read("/m/*/n", "numbers"),
        Some(Reading::Numbers(vec![2.0, 1.0]))
    );
    assert_eq!(
        read("/m/*/at", "instants"),
        Some(Reading::Instants(vec![9, 5]))
    );
    for (path, transform) in [
        ("/m/*/t", "numbers"),
        ("/m/*/x", "texts"),
        ("/none/*/t", "texts"),
    ] {
        assert_eq!(read(path, transform), None);
    }
}
