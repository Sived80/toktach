//! Waiting between retries: capped exponential growth with randomness supplied by the caller.
//!
//! The ceiling of the wait doubles with every attempt up to `cap`, and the actual wait is a
//! random share of that ceiling (`unit`, chosen by the caller). A wait requested by the server
//! is a minimum: the server's value plus a small random part of `base`.

use std::time::Duration;

/// The ceiling stops doubling after this many doublings (also keeps the shift in range).
const MAX_DOUBLINGS: u32 = 30;
/// `unit` must stay strictly below one.
const JUST_BELOW_ONE: f64 = 0.999_999;

#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub base: Duration,
    pub cap: Duration,
    pub max_attempts: u32,
}

fn safe_unit(unit: f64) -> f64 {
    if unit.is_finite() {
        unit.clamp(0.0, JUST_BELOW_ONE)
    } else {
        0.0
    }
}

impl Backoff {
    /// Wait before retry number `attempt` (counting from one), or `None` when the attempts
    /// are exhausted. `unit` is a number in `[0, 1)` supplied by the caller.
    pub fn delay(
        &self,
        attempt: u32,
        unit: f64,
        retry_after: Option<Duration>,
    ) -> Option<Duration> {
        if attempt == 0 || attempt > self.max_attempts {
            return None;
        }
        let unit = safe_unit(unit);
        Some(match retry_after {
            Some(wait) => wait.saturating_add(self.base.mul_f64(unit)),
            None => self.ceiling(attempt).mul_f64(unit),
        })
    }

    fn ceiling(&self, attempt: u32) -> Duration {
        let doublings = (attempt - 1).min(MAX_DOUBLINGS);
        self.base.saturating_mul(1u32 << doublings).min(self.cap)
    }
}
