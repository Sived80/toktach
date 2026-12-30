use monitor_core::window::{classify_window, WindowKind, LONG_WINDOW_SECONDS};

#[test]
fn five_hours_is_a_short_window() {
    assert_eq!(classify_window(18_000), WindowKind::Short);
}

#[test]
fn seven_days_is_a_long_window() {
    assert_eq!(classify_window(604_800), WindowKind::Long);
}

#[test]
fn the_boundary_belongs_to_the_long_side() {
    assert_eq!(classify_window(LONG_WINDOW_SECONDS - 1), WindowKind::Short);
    assert_eq!(classify_window(LONG_WINDOW_SECONDS), WindowKind::Long);
}

#[test]
fn a_zero_length_window_is_short() {
    assert_eq!(classify_window(0), WindowKind::Short);
}

#[test]
fn the_position_in_a_response_does_not_matter() {
    // A service may put the long window first; only the length counts.
    let kinds: Vec<_> = [604_800, 18_000].into_iter().map(classify_window).collect();
    assert_eq!(kinds, vec![WindowKind::Long, WindowKind::Short]);
}
