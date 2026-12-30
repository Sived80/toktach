use monitor_core::quota::{
    percent_used, percent_used_from_fraction_left, percent_used_from_percent_left,
};

fn close(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|v| (v - expected).abs() < 1e-9)
}

#[test]
fn percent_used_is_the_ratio_of_used_to_limit() {
    assert!(close(percent_used(50.0, 200.0), 25.0));
}

#[test]
fn percent_used_is_clamped_to_the_range() {
    assert!(close(percent_used(300.0, 200.0), 100.0));
    assert!(close(percent_used(-5.0, 100.0), 0.0));
}

#[test]
fn percent_used_needs_a_usable_limit() {
    assert_eq!(percent_used(1.0, 0.0), None);
    assert_eq!(percent_used(1.0, -10.0), None);
    assert_eq!(percent_used(f64::NAN, 10.0), None);
    assert_eq!(percent_used(1.0, f64::INFINITY), None);
}

#[test]
fn a_fraction_left_becomes_percent_used() {
    assert!(close(percent_used_from_fraction_left(0.25), 75.0));
    assert!(close(percent_used_from_fraction_left(1.0), 0.0));
    assert!(close(percent_used_from_fraction_left(0.0), 100.0));
}

#[test]
fn a_fraction_left_outside_the_range_is_clamped() {
    assert!(close(percent_used_from_fraction_left(1.5), 0.0));
    assert!(close(percent_used_from_fraction_left(-0.5), 100.0));
    assert_eq!(percent_used_from_fraction_left(f64::NAN), None);
}

#[test]
fn a_percent_left_becomes_percent_used() {
    assert!(close(percent_used_from_percent_left(40.0), 60.0));
    assert!(close(percent_used_from_percent_left(120.0), 0.0));
    assert!(close(percent_used_from_percent_left(-3.0), 100.0));
    assert_eq!(percent_used_from_percent_left(f64::INFINITY), None);
}
