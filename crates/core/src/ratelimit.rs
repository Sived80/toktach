//! Reading quota signals from response headers (names are matched without regard to case).

use std::time::Duration;

/// The value of the first header called `name`.
pub fn header_value<'a>(headers: &[(&'a str, &'a str)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| *value)
}

/// `Retry-After` as a whole number of seconds. The HTTP-date form is not supported and gives
/// `None`, like any other value that is not plain digits.
pub fn retry_after(headers: &[(&str, &str)]) -> Option<Duration> {
    let value = header_value(headers, "retry-after")?.trim();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<u64>().ok().map(Duration::from_secs)
}
