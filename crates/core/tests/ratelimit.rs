use monitor_core::ratelimit::{header_value, retry_after};
use std::time::Duration;

#[test]
fn header_names_are_matched_without_regard_to_case() {
    let headers = [("Retry-After", "30"), ("X-RateLimit-Remaining", "7")];
    assert_eq!(header_value(&headers, "retry-after"), Some("30"));
    assert_eq!(header_value(&headers, "x-ratelimit-remaining"), Some("7"));
    assert_eq!(header_value(&headers, "missing"), None);
}

#[test]
fn the_first_of_duplicate_headers_wins() {
    let headers = [("retry-after", "5"), ("Retry-After", "99")];
    assert_eq!(retry_after(&headers), Some(Duration::from_secs(5)));
}

#[test]
fn retry_after_in_seconds_is_read_and_trimmed() {
    assert_eq!(
        retry_after(&[("retry-after", "30")]),
        Some(Duration::from_secs(30))
    );
    assert_eq!(
        retry_after(&[("retry-after", " 30 ")]),
        Some(Duration::from_secs(30))
    );
    assert_eq!(retry_after(&[("retry-after", "0")]), Some(Duration::ZERO));
}

#[test]
fn retry_after_that_is_not_a_whole_number_of_seconds_gives_none() {
    for value in ["abc", "-5", "1.5", "", "Wed, 21 Oct 2026 07:28:00 GMT"] {
        assert_eq!(
            retry_after(&[("retry-after", value)]),
            None,
            "value {value:?}"
        );
    }
    assert_eq!(retry_after(&[]), None);
}
