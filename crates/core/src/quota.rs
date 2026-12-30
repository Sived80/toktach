//! Turn the different ways a service reports a quota into one number: percent used.
//!
//! Every function clamps its result to 0..=100 and returns `None` for input that cannot be a
//! quota (not a number, infinite, or a limit that is zero or negative).

/// One limit of an account as the service gave it: its parts are true together or not at all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub used_percent: f64,
    /// `None` when the source does not say how long the window is.
    pub window_minutes: Option<u64>,
    /// `None` for a window nobody has begun, where nothing is used and nothing will reset, and when
    /// the source never says it.
    pub resets_at: Option<i64>,
    /// When the service gave it, not when it was found.
    pub read_at: i64,
}

impl Limit {
    /// Until when the percentage can be true. A window begun right after the reading has reset by
    /// the end of its length.
    pub fn good_until(&self) -> i64 {
        let length = self.window_minutes.map_or(0, |minutes| minutes as i64 * 60);
        self.resets_at
            .unwrap_or_else(|| self.read_at.saturating_add(length))
    }
}

/// Percent of the limit that is used.
pub fn percent_used(used: f64, limit: f64) -> Option<f64> {
    if !used.is_finite() || !limit.is_finite() || limit <= 0.0 {
        return None;
    }
    Some((used / limit * 100.0).clamp(0.0, 100.0))
}

/// Some services report the fraction that is left (0..=1) instead of the amount used.
pub fn percent_used_from_fraction_left(left: f64) -> Option<f64> {
    left.is_finite()
        .then(|| ((1.0 - left) * 100.0).clamp(0.0, 100.0))
}

/// Some services report the percent that is left (0..=100) instead of the amount used.
pub fn percent_used_from_percent_left(left: f64) -> Option<f64> {
    left.is_finite().then(|| (100.0 - left).clamp(0.0, 100.0))
}
