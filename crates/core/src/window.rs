//! Classify a limit window by its length, never by its position in a response.

/// A window of one day or more is a long window; anything shorter is a short one.
pub const LONG_WINDOW_SECONDS: u64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Short,
    Long,
}

pub fn classify_window(seconds: u64) -> WindowKind {
    if seconds >= LONG_WINDOW_SECONDS {
        WindowKind::Long
    } else {
        WindowKind::Short
    }
}
