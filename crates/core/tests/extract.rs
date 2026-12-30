use monitor_core::extract::{instant_at, number_at, parse_instant, text_at};
use serde_json::json;

const NOON_ISH: i64 = 1_792_663_200; // 2026-10-22T10:00:00Z

#[test]
fn numbers_are_read_from_nested_objects_and_arrays() {
    let doc = json!({"five_hour": {"utilization": 42.5}, "items": [{"n": 7}]});
    assert_eq!(number_at(&doc, "/five_hour/utilization"), Some(42.5));
    assert_eq!(number_at(&doc, "/items/0/n"), Some(7.0));
}

#[test]
fn numeric_strings_are_accepted_as_numbers() {
    let doc = json!({"balance": " 12.5 ", "bad": "abc", "flag": true, "nothing": null});
    assert_eq!(number_at(&doc, "/balance"), Some(12.5));
    assert_eq!(number_at(&doc, "/bad"), None);
    assert_eq!(number_at(&doc, "/flag"), None);
    assert_eq!(number_at(&doc, "/nothing"), None);
}

#[test]
fn numbers_that_are_not_finite_are_rejected() {
    let doc = json!({"a": "NaN", "b": "inf", "c": "-inf"});
    for pointer in ["/a", "/b", "/c"] {
        assert_eq!(number_at(&doc, pointer), None, "pointer {pointer}");
    }
}

#[test]
fn a_missing_path_gives_none_for_every_reader() {
    let doc = json!({"a": 1});
    assert_eq!(number_at(&doc, "/x/y"), None);
    assert_eq!(text_at(&doc, "/x/y"), None);
    assert_eq!(instant_at(&doc, "/x/y"), None);
    assert_eq!(number_at(&doc, "no-leading-slash"), None);
}

#[test]
fn escaped_keys_follow_the_json_pointer_rules() {
    let doc = json!({"a/b": {"c~d": 3}});
    assert_eq!(number_at(&doc, "/a~1b/c~0d"), Some(3.0));
}

#[test]
fn text_is_returned_only_for_non_empty_strings() {
    let doc = json!({"plan": "Pro", "empty": "", "blank": "   ", "n": 5});
    assert_eq!(text_at(&doc, "/plan"), Some("Pro"));
    assert_eq!(text_at(&doc, "/empty"), None);
    assert_eq!(text_at(&doc, "/blank"), None);
    assert_eq!(text_at(&doc, "/n"), None);
}

#[test]
fn rfc_3339_instants_are_read_with_their_offset() {
    let doc = json!({
        "z": "2026-10-22T10:00:00Z",
        "plus_two": "2026-10-22T12:00:00+02:00",
        "fraction": "2026-10-22T10:00:00.999Z"
    });
    assert_eq!(instant_at(&doc, "/z"), Some(NOON_ISH));
    assert_eq!(instant_at(&doc, "/plus_two"), Some(NOON_ISH));
    assert_eq!(instant_at(&doc, "/fraction"), Some(NOON_ISH));
}

#[test]
fn unix_seconds_are_read_and_floored() {
    assert_eq!(parse_instant(&json!(NOON_ISH)), Some(NOON_ISH));
    assert_eq!(parse_instant(&json!(1)), Some(1));
    assert_eq!(parse_instant(&json!(1_792_663_200.9)), Some(NOON_ISH));
}

#[test]
fn values_that_are_not_instants_give_none() {
    for value in [
        json!("yesterday"),
        json!(""),
        json!("2026-13-01T00:00:00Z"),
        json!(-5),
        json!(null),
        json!({"a": 1}),
        json!(true),
    ] {
        assert_eq!(parse_instant(&value), None, "value {value}");
    }
}

#[test]
fn large_integer_unix_seconds_are_read_exactly() {
    for seconds in [9_007_199_254_740_993_i64, i64::MAX - 1, i64::MAX] {
        assert_eq!(parse_instant(&json!(seconds)), Some(seconds));
    }
}

#[test]
fn numeric_unix_seconds_outside_the_signed_range_are_rejected() {
    for value in [
        json!(i64::MAX as u64 + 1),
        json!(u64::MAX),
        json!(9_223_372_036_854_775_808.0),
        json!(1e100),
    ] {
        assert_eq!(parse_instant(&value), None, "{value}");
    }
}

/// Checked against the library that read the instants before, now removed.
#[test]
fn instants_are_read_as_rfc_3339_says() {
    let read = |text: &str| parse_instant(&json!(text));
    for (text, seconds) in [
        ("1970-01-01T00:00:00Z", 0),
        ("1969-12-31T23:59:59.5Z", -1),
        ("0000-01-01T00:00:00Z", -62_167_219_200),
        ("2000-02-29T12:00:00Z", 951_825_600),
        ("2024-02-29T23:59:59.999999999Z", 1_709_251_199),
        ("2026-10-22t12:00:00+02:00", 1_792_663_200),
        ("2026-10-22 09:30:00-00:30", 1_792_663_200),
        ("9999-12-31T23:59:59-23:59", 253_402_387_139),
        ("2016-12-31T23:59:60Z", 1_483_228_799),
        ("2017-01-01T00:59:60+01:00", 1_483_228_799),
    ] {
        assert_eq!(read(text), Some(seconds), "{text}");
    }
    for text in [
        "",
        "2026-10-22",
        "2026-10-22T10:00:00",
        "2026-10-22T10:00Z",
        "2026-10-22T10:00:00.Z",
        "2026-10-22T10:00:00Zx",
        "2026-10-22T10:00:00+0200",
        "2026-10-22T10:00:00+24:00",
        "2026-10-22T10:00:00+02:60",
        "2026-10-22T24:00:00Z",
        "2026-10-22T10:60:00Z",
        "2026-10-22T10:00:60Z",
        "2026-12-30T23:59:60Z",
        "2026-02-29T10:00:00Z",
        "1900-02-29T10:00:00Z",
        "2026-04-31T10:00:00Z",
        "2026-00-10T10:00:00Z",
        "2026-10-00T10:00:00Z",
        "+026-10-22T10:00:00Z",
        "2026-10-22x10:00:00Z",
        "2026-10-2\u{662}T10:00:00Z",
    ] {
        assert_eq!(read(text), None, "{text}");
    }
}
