//! The icons drawn from the SVG.

#[path = "../build/icon.rs"]
mod icon;

use icon::{ico, png, shapes};

const HALF: &str =
    r##"<svg width="8" height="8"><polygon points="0,0 4,0 4,8 0,8" fill="#0A141E"/></svg>"##;

/// The bytes of the only block of a small picture, without the mark that begins each row.
fn pixels(png: &[u8], size: usize) -> Vec<[u8; 4]> {
    let start = png.windows(4).position(|name| name == b"IDAT").unwrap() + 4 + 7;
    let rows = png[start..].chunks(1 + size * 4).take(size);
    rows.flat_map(|row| row[1..].chunks(4).map(|p| [p[0], p[1], p[2], p[3]]))
        .collect()
}

#[test]
fn a_shape_is_filled_and_the_rest_is_clear() {
    let (side, found) = shapes(HALF).unwrap();
    let drawn = pixels(&png(side, &found, 4), 4);
    let row = [[10, 20, 30, 255], [10, 20, 30, 255], [0; 4], [0; 4]];
    assert_eq!(drawn, row.repeat(4));
}

#[test]
fn an_edge_inside_a_pixel_is_partly_clear() {
    let (side, found) = shapes(HALF).unwrap();
    assert_eq!(pixels(&png(side, &found, 1), 1), [[10, 20, 30, 127]]);
}

/// The sums that every reader of the format checks, on an empty last part.
#[test]
fn the_sums_are_those_of_the_format() {
    let (side, found) = shapes(HALF).unwrap();
    let end = b"\0\0\0\0IEND\xAE\x42\x60\x82";
    assert!(png(side, &found, 2).ends_with(end));
}

#[test]
fn the_list_of_an_icon_says_where_each_picture_is() {
    let icon = ico(&[(16, vec![1; 5]), (256, vec![2; 7])]);
    assert_eq!(&icon[..6], [0, 0, 1, 0, 2, 0]);
    assert_eq!((icon[6], icon[22]), (16, 0));
    assert_eq!((icon[18], icon[34]), (38, 43));
    assert_eq!(&icon[38..], [1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2]);
}

#[test]
fn a_file_of_another_kind_is_refused() {
    for svg in [
        "",
        r#"<svg width="8"><circle r="3"/></svg>"#,
        r#"<svg width="8"><polygon points="0,0 x" fill="red"/></svg>"#,
    ] {
        assert!(shapes(svg).is_none(), "{svg}");
    }
}

#[test]
fn the_drawing_of_the_project_can_be_used() {
    let svg = std::fs::read_to_string("../assets/icon.svg").unwrap();
    let (side, found) = shapes(&svg).unwrap();
    assert_eq!((side, found.len()), (512.0, 3));
}
