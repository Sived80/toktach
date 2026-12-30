//! Where the bar stands: flat against one side of the screen and in the middle of it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    /// The name used by the settings; the first of them is the default there too.
    pub fn from_name(name: Option<&str>) -> Side {
        match name {
            Some("right") => Side::Right,
            Some("bottom") => Side::Bottom,
            Some("left") => Side::Left,
            _ => Side::Top,
        }
    }
}

/// In the pixels of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// From the pixels of the page to those of the screen, never more than there is.
fn length(page: f64, scale: f64, available: i32) -> i32 {
    ((page * scale).ceil() as i32).clamp(1, available.max(1))
}

/// A length with the same space on both sides: the middle stays in the middle whatever the size.
fn centred(length: i32, available: i32) -> i32 {
    length + (available - length).max(0) % 2
}

/// The window of the bar has room for its panel at all times; what is drawn is a part of it, on
/// the same side and in the same middle. The answer is in the pixels of the window.
pub fn part_of(window: Rect, side: Side, drawn: (f64, f64), scale: f64) -> Rect {
    let whole = Rect {
        x: 0,
        y: 0,
        ..window
    };
    frame(whole, side, drawn, scale)
}

/// `area` is the screen without the task bar, `size` is what the page asks for.
pub fn frame(area: Rect, side: Side, size: (f64, f64), scale: f64) -> Rect {
    let mut width = length(size.0, scale, area.width);
    let mut height = length(size.1, scale, area.height);
    match side {
        Side::Top | Side::Bottom => width = centred(width, area.width),
        Side::Left | Side::Right => height = centred(height, area.height),
    }
    let (free_x, free_y) = (area.width - width, area.height - height);
    let (x, y) = match side {
        Side::Top => (free_x / 2, 0),
        Side::Bottom => (free_x / 2, free_y),
        Side::Left => (0, free_y / 2),
        Side::Right => (free_x, free_y / 2),
    };
    Rect {
        x: area.x + x,
        y: area.y + y,
        width,
        height,
    }
}
