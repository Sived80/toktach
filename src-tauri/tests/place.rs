//! Where the bar stands on the screen.

use toktach::place::{frame, part_of, Rect, Side};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1920,
    height: 1040,
};

fn at(area: Rect, side: Side, size: (f64, f64), scale: f64) -> (i32, i32, i32, i32) {
    let Rect {
        x,
        y,
        width,
        height,
    } = frame(area, side, size, scale);
    (x, y, width, height)
}

#[test]
fn the_bar_is_flat_against_its_side_and_in_the_middle_of_it() {
    let size = (400.0, 40.0);
    assert_eq!(at(SCREEN, Side::Top, size, 1.0), (760, 0, 400, 40));
    assert_eq!(at(SCREEN, Side::Bottom, size, 1.0), (760, 1000, 400, 40));
    let size = (40.0, 400.0);
    assert_eq!(at(SCREEN, Side::Left, size, 1.0), (0, 320, 40, 400));
    assert_eq!(at(SCREEN, Side::Right, size, 1.0), (1880, 320, 40, 400));
}

#[test]
fn the_size_of_the_page_is_enlarged_as_the_screen_asks() {
    assert_eq!(at(SCREEN, Side::Top, (400.0, 40.2), 1.5), (660, 0, 600, 61));
}

#[test]
fn a_screen_beside_the_first_one_has_its_own_origin() {
    let second = Rect {
        x: -1280,
        y: 48,
        width: 1280,
        height: 700,
    };
    assert_eq!(at(second, Side::Top, (400.0, 40.0), 1.0).0, -840);
    assert_eq!(at(second, Side::Bottom, (400.0, 40.0), 1.0).1, 708);
}

/// An odd remainder would move the bar by one pixel each time the panel opens.
#[test]
fn the_middle_does_not_move_when_the_size_changes() {
    let middle = |width| {
        let (x, _, width, _) = at(SCREEN, Side::Top, (width, 40.0), 1.0);
        2 * x + width
    };
    assert_eq!([middle(400.0), middle(401.0), middle(328.0)], [1920; 3]);
}

#[test]
fn the_bar_is_never_larger_than_the_screen_nor_empty() {
    assert_eq!(
        at(SCREEN, Side::Top, (9000.0, 9000.0), 1.0),
        (0, 0, 1920, 1040)
    );
    for size in [(0.0, -5.0), (f64::NAN, f64::NAN)] {
        let (_, _, width, height) = at(SCREEN, Side::Left, size, 1.0);
        assert!(width >= 1 && height >= 1);
    }
}

#[test]
fn a_side_that_is_not_known_is_the_top() {
    let sides = [Some("right"), Some("left"), Some("bottom"), Some("x"), None];
    assert_eq!(
        sides.map(Side::from_name),
        [Side::Right, Side::Left, Side::Bottom, Side::Top, Side::Top]
    );
}

#[test]
fn the_bar_does_not_move_on_the_screen_when_its_panel_opens() {
    let area = Rect {
        x: 1920,
        y: 40,
        width: 2560,
        height: 1392,
    };
    let sides = [
        (Side::Top, (227.0, 34.0), (328.0, 218.0)),
        (Side::Bottom, (227.0, 34.0), (328.0, 218.0)),
        (Side::Left, (34.0, 227.0), (362.0, 227.0)),
        (Side::Right, (34.0, 151.0), (362.0, 184.0)),
    ];
    for (side, bar, room) in sides {
        let window = frame(area, side, room, 1.5);
        let part = part_of(window, side, bar, 1.5);
        let alone = frame(area, side, bar, 1.5);
        let on_screen = Rect {
            x: window.x + part.x,
            y: window.y + part.y,
            ..part
        };
        assert_eq!(on_screen, alone, "{side:?}");
        // With the panel open all the window is shown.
        let all = part_of(window, side, room, 1.5);
        assert_eq!((all.x, all.y), (0, 0));
        assert_eq!((all.width, all.height), (window.width, window.height));
    }
}
