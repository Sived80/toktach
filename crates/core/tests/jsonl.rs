use monitor_core::jsonl::{aggregate, Aggregator, JsonlSpec};
use serde_json::{json, Value};
use std::io::Cursor;

const NOW: i64 = 1_792_663_200; // 2026-10-22T10:00:00Z
const HOUR: i64 = 3_600;

fn spec() -> JsonlSpec {
    JsonlSpec {
        time: "/timestamp".into(),
        tokens: vec!["/usage/in".into(), "/usage/out".into()],
        dedupe: vec![],
        windows: vec![5 * 3_600, 7 * 86_400],
        max_line_bytes: 4_096,
        max_dedupe: 1_000,
        max_dedupe_bytes: 1_000_000,
        cost: None,
    }
}

fn row(seconds_ago: i64, tokens_in: u64, tokens_out: u64) -> String {
    format!(
        "{{\"timestamp\": {}, \"usage\": {{\"in\": {tokens_in}, \"out\": {tokens_out}}}}}\n",
        NOW - seconds_ago
    )
}

fn run(text: &str, spec: &JsonlSpec) -> monitor_core::jsonl::JsonlTotals {
    aggregate(Cursor::new(text.as_bytes().to_vec()), spec, NOW)
}

#[test]
fn tokens_are_summed_per_window() {
    let text = [
        row(HOUR, 10, 5),
        row(2 * HOUR, 20, 5),
        row(2 * 86_400, 100, 0),
    ]
    .concat();
    let totals = run(&text, &spec());
    assert_eq!(totals.tokens_in_window, vec![40.0, 140.0]);
    assert_eq!((totals.lines, totals.counted), (3, 3));
}

#[test]
fn rows_older_than_every_window_are_not_counted_in_any() {
    let totals = run(&row(30 * 86_400, 999, 1), &spec());
    assert_eq!(totals.tokens_in_window, vec![0.0, 0.0]);
    assert_eq!(totals.counted, 1);
}

#[test]
fn a_row_exactly_on_the_edge_of_a_window_is_outside_it() {
    let totals = run(&row(5 * 3_600, 7, 0), &spec());
    assert_eq!(totals.tokens_in_window, vec![0.0, 7.0]);
}

#[test]
fn rows_without_any_token_field_are_skipped_and_counted() {
    let text = format!(
        "{{\"timestamp\": {}, \"type\": \"user\"}}\n{}",
        NOW,
        row(HOUR, 1, 1)
    );
    let totals = run(&text, &spec());
    assert_eq!(totals.no_usage, 1);
    assert_eq!(totals.tokens_in_window[0], 2.0);
}

#[test]
fn a_missing_token_field_counts_as_zero_when_another_is_present() {
    let text = format!(
        "{{\"timestamp\": {}, \"usage\": {{\"in\": 9}}}}\n",
        NOW - HOUR
    );
    assert_eq!(run(&text, &spec()).tokens_in_window[0], 9.0);
}

#[test]
fn rows_without_an_instant_are_counted_but_not_summed() {
    let text = "{\"usage\": {\"in\": 5, \"out\": 5}}\n";
    let totals = run(text, &spec());
    assert_eq!(totals.no_time, 1);
    assert_eq!(totals.tokens_in_window, vec![0.0, 0.0]);
    assert_eq!(totals.counted, 0);
}

#[test]
fn unreadable_lines_do_not_stop_the_reading() {
    let text = format!("not json\n{{\"half\": \n{}", row(HOUR, 3, 4));
    let totals = run(&text, &spec());
    assert_eq!(totals.unreadable, 2);
    assert_eq!(totals.tokens_in_window[0], 7.0);
}

#[test]
fn a_line_over_the_cap_is_skipped_and_reading_goes_on() {
    let huge = format!("{{\"blob\": \"{}\"}}\n", "x".repeat(10_000));
    let text = format!("{}{}{}", row(HOUR, 1, 0), huge, row(HOUR, 2, 0));
    let totals = run(&text, &spec());
    assert_eq!(totals.too_long, 1);
    assert_eq!(totals.tokens_in_window[0], 3.0);
    assert_eq!(totals.lines, 3);
}

#[test]
fn a_last_line_without_a_newline_is_read() {
    let text = row(HOUR, 4, 1).trim_end().to_string();
    assert_eq!(run(&text, &spec()).tokens_in_window[0], 5.0);
}

#[test]
fn windows_line_endings_are_accepted() {
    let text = row(HOUR, 4, 1).replace('\n', "\r\n");
    assert_eq!(run(&text, &spec()).tokens_in_window[0], 5.0);
}

#[test]
fn rows_in_the_future_are_excluded_from_every_window() {
    let totals = run(&row(-600, 8, 0), &spec());
    assert_eq!(totals.tokens_in_window, vec![0.0, 0.0]);
    assert_eq!(totals.counted, 0);
    assert_eq!(totals.future_time, 1);
}

#[test]
fn duplicates_are_counted_once_by_their_key() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let one = format!(
        "{{\"id\": \"a\", \"timestamp\": {}, \"usage\": {{\"in\": 5}}}}\n",
        NOW - HOUR
    );
    let two = one.replace("\"a\"", "\"b\"");
    let totals = run(&[one.clone(), one, two].concat(), &s);
    assert_eq!(totals.duplicates, 1);
    assert_eq!(totals.tokens_in_window[0], 10.0);
}

#[test]
fn the_duplicate_memory_is_capped() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    s.max_dedupe = 1;
    let make = |id: &str| {
        format!(
            "{{\"id\": \"{id}\", \"timestamp\": {}, \"usage\": {{\"in\": 1}}}}\n",
            NOW - HOUR
        )
    };
    let totals = run(&[make("a"), make("b"), make("c")].concat(), &s);
    assert_eq!(totals.dedupe_full, 2);
    assert_eq!(totals.tokens_in_window[0], 3.0);
}

#[test]
fn empty_input_gives_zero_totals_with_every_window() {
    let totals = run("", &spec());
    assert_eq!(totals.lines, 0);
    assert_eq!(totals.tokens_in_window, vec![0.0, 0.0]);
}

#[test]
fn instants_may_be_text_and_unknown_fields_are_ignored() {
    let text = "{\"timestamp\": \"2026-10-22T09:00:00Z\", \"usage\": {\"in\": 6}, \"new_field\": [1, 2]}\n";
    assert_eq!(run(text, &spec()).tokens_in_window[0], 6.0);
}

#[test]
fn per_token_sums_are_reported_for_each_window_and_pointer() {
    let text = [
        row(HOUR, 10, 5),
        row(2 * HOUR, 20, 5),
        row(2 * 86_400, 100, 0),
    ]
    .concat();
    let totals = run(&text, &spec());
    assert_eq!(totals.per_token, vec![vec![30.0, 10.0], vec![130.0, 10.0]]);
}

#[test]
fn a_missing_token_field_counts_as_zero_in_its_own_column() {
    let text = format!(
        "{{\"timestamp\": {}, \"usage\": {{\"in\": 9}}}}\n",
        NOW - HOUR
    );
    assert_eq!(run(&text, &spec()).per_token[0], vec![9.0, 0.0]);
}

#[test]
fn the_total_is_the_sum_of_the_per_token_columns() {
    let text = [row(HOUR, 7, 3), row(3 * HOUR, 11, 2)].concat();
    let totals = run(&text, &spec());
    assert_eq!(totals.per_token.len(), 2, "one row of columns per window");
    for (window, columns) in totals.per_token.iter().enumerate() {
        assert_eq!(columns.iter().sum::<f64>(), totals.tokens_in_window[window]);
    }
}

#[test]
fn empty_input_has_a_column_for_every_window_and_pointer() {
    assert_eq!(
        run("", &spec()).per_token,
        vec![vec![0.0, 0.0], vec![0.0, 0.0]]
    );
}

#[test]
fn several_inputs_share_the_totals_and_the_duplicate_memory() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let make = |id: &str, tokens: u64| {
        format!(
            "{{\"id\": \"{id}\", \"timestamp\": {}, \"usage\": {{\"in\": {tokens}}}}}\n",
            NOW - HOUR
        )
    };
    let mut aggregator = Aggregator::new(&s, NOW);
    aggregator.feed(Cursor::new(
        [make("a", 5), make("b", 7)].concat().into_bytes(),
    ));
    aggregator.feed(Cursor::new(
        [make("a", 5), make("c", 1)].concat().into_bytes(),
    ));
    let totals = aggregator.finish();
    assert_eq!(totals.lines, 4);
    assert_eq!(totals.duplicates, 1);
    assert_eq!(totals.counted, 3);
    assert_eq!(totals.tokens_in_window[0], 13.0);
}

#[test]
fn aggregate_is_the_one_input_case_of_the_aggregator() {
    let text = [row(HOUR, 10, 5), row(2 * HOUR, 20, 5)].concat();
    let single = run(&text, &spec());
    let s = spec();
    let mut aggregator = Aggregator::new(&s, NOW);
    aggregator.feed(Cursor::new(text.into_bytes()));
    assert_eq!(aggregator.finish(), single);
}

fn identified_row(mut identity: Value, tokens: u64) -> String {
    identity["timestamp"] = json!(NOW - HOUR);
    identity["usage"] = json!({"in": tokens});
    format!("{identity}\n")
}

#[test]
fn rows_without_deduplication_fields_are_counted_independently() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let text = [row(HOUR, 7, 0), row(HOUR, 11, 0)].concat();
    let totals = run(&text, &s);
    assert_eq!(totals.tokens_in_window, vec![18.0, 18.0]);
    assert_eq!((totals.counted, totals.duplicates), (2, 0));
    assert_eq!(totals.dedupe_missing, 2);
    assert_eq!(run(&text, &spec()).dedupe_missing, 0);
}

#[test]
fn partially_missing_composite_keys_do_not_identify_duplicates() {
    let mut s = spec();
    s.dedupe = vec!["/scope", "/id"]
        .into_iter()
        .map(str::to_string)
        .collect();
    for identity in [json!({"scope": "a"}), json!({"id": "a"})] {
        let text = [
            identified_row(identity.clone(), 7),
            identified_row(identity, 11),
        ]
        .concat();
        let totals = run(&text, &s);
        assert_eq!(totals.tokens_in_window[0], 18.0);
        assert_eq!((totals.counted, totals.duplicates), (2, 0));
        assert_eq!(totals.dedupe_missing, 2);
    }
}

#[test]
fn null_components_do_not_identify_duplicates() {
    let mut s = spec();
    s.dedupe = vec!["/scope", "/id"]
        .into_iter()
        .map(str::to_string)
        .collect();
    for identity in [
        json!({"scope": "a", "id": null}),
        json!({"scope": null, "id": "a"}),
        json!({"scope": null, "id": null}),
    ] {
        let text = [
            identified_row(identity.clone(), 7),
            identified_row(identity, 11),
        ]
        .concat();
        let totals = run(&text, &s);
        assert_eq!(totals.tokens_in_window[0], 18.0);
        assert_eq!((totals.counted, totals.duplicates), (2, 0));
        assert_eq!(totals.dedupe_missing, 2);
    }
}

#[test]
fn incomplete_keys_do_not_consume_duplicate_memory_between_inputs() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    s.max_dedupe = 1;
    let mut aggregator = Aggregator::new(&s, NOW);
    aggregator.feed(Cursor::new(
        [
            identified_row(json!({}), 7),
            identified_row(json!({"id": null}), 11),
            identified_row(json!({"id": "a"}), 13),
        ]
        .concat(),
    ));
    aggregator.feed(Cursor::new(identified_row(json!({"id": "a"}), 13)));
    let totals = aggregator.finish();
    assert_eq!(totals.tokens_in_window[0], 31.0);
    assert_eq!(
        (totals.counted, totals.duplicates, totals.dedupe_full),
        (3, 1, 0)
    );
    assert_eq!(totals.dedupe_missing, 2);
}

#[test]
fn complete_scalar_keys_keep_their_types_and_deduplicate() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let mut text = String::new();
    for id in [json!(0), json!(false), json!(""), json!("null"), json!("0")] {
        let item = identified_row(json!({"id": id}), 3);
        text.push_str(&item);
        text.push_str(&item);
    }
    let totals = run(&text, &s);
    assert_eq!(totals.tokens_in_window[0], 15.0);
    assert_eq!((totals.counted, totals.duplicates), (5, 5));
    assert_eq!(totals.dedupe_missing, 0);
}

#[test]
fn incomplete_identity_is_reported_only_for_rows_eligible_for_aggregation() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let text = [
        json!({"timestamp": NOW - HOUR}).to_string(),
        json!({"usage": {"in": 9}}).to_string(),
        identified_row(json!({"id": null}), 7),
    ]
    .join("\n");
    let totals = run(&text, &s);
    assert_eq!((totals.no_usage, totals.no_time), (1, 1));
    assert_eq!((totals.counted, totals.dedupe_missing), (1, 1));
    assert_eq!(totals.tokens_in_window[0], 7.0);
}

fn timed_row(timestamp: Value, tokens: u64, id: &str) -> String {
    format!(
        "{}\n",
        json!({"timestamp": timestamp, "usage": {"in": tokens}, "id": id})
    )
}

#[test]
fn rolling_window_edges_are_open_on_the_left_and_closed_on_the_right() {
    let mut s = spec();
    s.windows = vec![0, 1, 60, 120];
    for (age, expected) in [
        (121, vec![0.0, 0.0, 0.0, 0.0]),
        (120, vec![0.0, 0.0, 0.0, 0.0]),
        (119, vec![0.0, 0.0, 0.0, 7.0]),
        (61, vec![0.0, 0.0, 0.0, 7.0]),
        (60, vec![0.0, 0.0, 0.0, 7.0]),
        (59, vec![0.0, 0.0, 7.0, 7.0]),
        (1, vec![0.0, 0.0, 7.0, 7.0]),
        (0, vec![0.0, 7.0, 7.0, 7.0]),
        (-1, vec![0.0, 0.0, 0.0, 0.0]),
    ] {
        let totals = run(&row(age, 7, 0), &s);
        assert_eq!(totals.tokens_in_window, expected, "age={age}");
        for (columns, total) in totals.per_token.iter().zip(expected) {
            assert_eq!(columns, &vec![total, 0.0]);
        }
    }
}

#[test]
fn a_future_identity_cannot_hide_a_valid_row_in_a_later_input() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let mut aggregator = Aggregator::new(&s, NOW);
    aggregator.feed(Cursor::new(timed_row(json!(NOW + 1), 99, "a")));
    aggregator.feed(Cursor::new(timed_row(json!(NOW), 7, "a").repeat(2)));
    let totals = aggregator.finish();
    assert_eq!(totals.tokens_in_window, vec![7.0, 7.0]);
    assert_eq!((totals.counted, totals.duplicates), (1, 1));
    assert_eq!(totals.future_time, 1);
}

#[test]
fn future_rows_do_not_occupy_duplicate_memory() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    s.max_dedupe = 1;
    let text = [
        timed_row(json!(NOW + 1), 99, "future"),
        timed_row(json!(NOW), 7, "a"),
        timed_row(json!(NOW), 7, "a"),
    ]
    .concat();
    let totals = run(&text, &s);
    assert_eq!(totals.tokens_in_window[0], 7.0);
    assert_eq!(
        (totals.counted, totals.duplicates, totals.dedupe_full),
        (1, 1, 0)
    );
    assert_eq!(totals.future_time, 1);
}

#[test]
fn windows_larger_than_signed_seconds_are_not_truncated() {
    let mut s = spec();
    s.windows = vec![i64::MAX as u64, i64::MAX as u64 + 1, u64::MAX];
    let totals = aggregate(Cursor::new(timed_row(json!(0), 5, "a")), &s, i64::MAX);
    assert_eq!(totals.tokens_in_window, vec![0.0, 5.0, 5.0]);
}

#[test]
fn adjacent_large_integer_timestamps_keep_one_second_boundaries() {
    let now = 9_007_199_254_740_993_i64;
    let mut s = spec();
    s.windows = vec![1];
    let text = [
        timed_row(json!(now - 1), 11, "edge"),
        timed_row(json!(now), 7, "now"),
        timed_row(json!(now + 1), 13, "future"),
    ]
    .concat();
    let totals = aggregate(Cursor::new(text), &s, now);
    assert_eq!(totals.tokens_in_window, vec![7.0]);
    assert_eq!(totals.counted, 2);
    assert_eq!(totals.future_time, 1);
}

#[test]
fn offsets_and_fractional_flooring_keep_the_documented_second_boundaries() {
    let mut s = spec();
    s.windows = vec![60];
    for (timestamp, expected) in [
        ("2026-10-22T10:00:00Z", 3.0),
        ("2026-10-22T12:00:00+02:00", 3.0),
        ("2026-10-22T09:59:59.999Z", 3.0),
        ("2026-10-22T09:59:00Z", 0.0),
        ("2026-10-22T09:59:00.999Z", 0.0),
        ("2026-10-22T10:00:00.999Z", 3.0),
        ("2026-10-22T10:00:01Z", 0.0),
    ] {
        let totals = run(&timed_row(json!(timestamp), 3, "a"), &s);
        assert_eq!(totals.tokens_in_window[0], expected, "{timestamp}");
    }
}

#[test]
fn out_of_range_timestamps_are_unusable_instead_of_clamped() {
    let invalid = [
        json!(i64::MAX as u64 + 1),
        json!(u64::MAX),
        json!(1e100),
        json!(-1),
        json!("invalid"),
    ];
    let text: String = invalid
        .iter()
        .map(|timestamp| timed_row(timestamp.clone(), 7, "a"))
        .collect();
    let totals = run(&text, &spec());
    assert_eq!(totals.no_time, invalid.len() as u64);
    assert_eq!(totals.counted, 0);
    assert_eq!(totals.tokens_in_window, vec![0.0, 0.0]);
    assert_eq!(totals.future_time, 0);
}

#[test]
fn future_rows_are_rejected_before_incomplete_identity_is_reported() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let totals = run(&[row(-1, 99, 0), row(0, 7, 0)].concat(), &s);
    assert_eq!(totals.tokens_in_window, vec![7.0, 7.0]);
    assert_eq!((totals.counted, totals.dedupe_missing), (1, 1));
    assert_eq!(totals.future_time, 1);
}

#[test]
fn the_duplicate_memory_is_capped_by_the_size_of_the_keys_too() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    // A text key is stored with its quotes: "a" and "b" take three bytes each.
    s.max_dedupe_bytes = 6;
    let long = "x".repeat(50);
    let text = ["a", long.as_str(), "b", "c", "a", "b", "c"]
        .map(|id| identified_row(json!({"id": id}), 1))
        .concat();
    let totals = run(&text, &s);
    // The long key and both "c" did not fit; nothing is lost from the sums.
    assert_eq!(
        (totals.counted, totals.duplicates, totals.dedupe_full),
        (5, 2, 3)
    );
}

#[test]
fn an_identity_can_be_valid_inside_one_input_only() {
    let spec = JsonlSpec {
        dedupe: vec!["/step".into()],
        ..spec()
    };
    let row = json!({"timestamp": NOW - 1, "step": 1, "usage": {"in": 5}});
    let twice = format!("{row}\n{row}\n");
    let count = |separate: bool| {
        let mut aggregator = Aggregator::new(&spec, NOW);
        for _ in 0..2 {
            if separate {
                aggregator.forget_identities();
            }
            aggregator.feed(twice.as_bytes());
        }
        let totals = aggregator.finish();
        (totals.counted, totals.duplicates, totals.seen_per_token)
    };
    assert_eq!(count(false), (1, 3, vec![1, 0]));
    assert_eq!(count(true), (2, 2, vec![2, 0]));
}

/// A row one hour old with these numbers.
fn numbers(usage: Value) -> String {
    format!("{}\n", json!({"timestamp": NOW - HOUR, "usage": usage}))
}

#[test]
fn a_number_missing_from_a_row_is_reported_next_to_the_sums() {
    let text = [
        numbers(json!({"in": 1, "out": 2})),
        numbers(json!({"in": 4})),
        numbers(json!({"in": 8, "out": null})),
        numbers(json!({})),
    ]
    .concat();
    let totals = run(&text, &spec());
    assert_eq!((totals.missing_number, totals.invalid_number), (2, 0));
    assert_eq!((totals.no_usage, totals.counted), (1, 3));
    assert_eq!(totals.per_token[0], vec![13.0, 2.0]);
}

#[test]
fn what_is_not_a_count_is_reported_and_never_added() {
    for bad in [
        json!(-3),
        json!(1.5),
        json!("x"),
        json!(true),
        json!([2]),
        json!("NaN"),
    ] {
        let totals = run(&numbers(json!({"in": 5, "out": bad})), &spec());
        assert_eq!(
            (totals.missing_number, totals.invalid_number),
            (0, 1),
            "{bad}"
        );
        assert_eq!(totals.per_token[0], vec![5.0, 0.0], "{bad}");
        assert_eq!(totals.seen_per_token, vec![1, 0], "{bad}");
    }
    let only_bad = run(&numbers(json!({"in": -1})), &spec());
    assert_eq!((only_bad.no_usage, only_bad.invalid_number), (0, 1));
    let whole = run(&numbers(json!({"in": 5.0, "out": "7"})), &spec());
    assert_eq!((whole.invalid_number, whole.tokens_in_window[0]), (0, 12.0));
}

#[test]
fn numbers_missing_before_every_window_or_from_a_copy_are_not_reported() {
    let mut s = spec();
    s.dedupe = vec!["/id".into()];
    let row = |age: i64, id: &str| {
        format!(
            "{}\n",
            json!({"id": id, "timestamp": NOW - age, "usage": {"in": 1}})
        )
    };
    let text = [row(8 * 86_400, "old"), row(HOUR, "a"), row(HOUR, "a")].concat();
    assert_eq!(run(&text, &s).missing_number, 1);
}
