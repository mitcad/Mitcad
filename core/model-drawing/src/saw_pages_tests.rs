// SPDX-License-Identifier: MIT
//! A saw plan's page: the cuts in words, what is over, and every part's
//! name and size on it.

use super::super::sheet::Item;
use super::*;

fn piece(at: P2, size: P2, of: SawnOf) -> SawnPiece {
    SawnPiece { at, size, of }
}

/// A sheet of 1220 x 2076 ripped into two strips of 605, five shelves of
/// 405 across each, kerf 4.
fn shelves() -> SawPage {
    let strip = |x: f64| {
        let mut pieces: Vec<SawnPiece> = (0..5)
            .map(|k| piece([x, 409.0 * f64::from(k)], [605.0, 405.0], SawnOf::Part(0)))
            .collect();
        pieces.push(piece([x, 2045.0], [605.0, 31.0], SawnOf::Waste));
        piece([x, 0.0], [605.0, 2076.0], SawnOf::Across(pieces))
    };
    SawPage {
        title: "Sheets 1–3 (3 pcs)".to_owned(),
        info: "Plywood 12 mm.".to_owned(),
        other: "From other material: Top.".to_owned(),
        size: [1220.0, 2076.0],
        trim: 0.0,
        kerf: 4.0,
        narrow: 10.0,
        piece: piece(
            [0.0, 0.0],
            [1220.0, 2076.0],
            SawnOf::Lengthwise(vec![
                strip(0.0),
                strip(609.0),
                piece([1218.0, 0.0], [2.0, 2076.0], SawnOf::Waste),
            ]),
        ),
        kinds: vec![("Shelf".to_owned(), [605.0, 405.0])],
        grain: true,
        notes: Vec::new(),
    }
}

#[test]
fn the_cuts_are_told_in_the_order_they_are_made() {
    assert_eq!(
        steps(&shelves(), Lengths::MM),
        [
            "Rip the sheet lengthwise into 2 × 605 mm.",
            "Cut both 605 mm strips across into 5 × 405 mm (Shelf); 31 mm left over.",
        ]
    );
}

#[test]
fn what_is_over_counts_the_kerfs_between_the_parts() {
    let page = shelves();
    // 1220 - 605 - 4 - 605, and 2076 - 5 x 405 - 4 x 4.
    assert_eq!(spare(&page.piece, 0, 4.0), Some(6.0));
    assert_eq!(spare(&page.piece, 1, 4.0), Some(35.0));
}

#[test]
fn a_strip_wider_than_its_part_leaves_its_rest_over() {
    // A side 600 wide and a strip of 616 with a shelf 600 wide in it.
    let sheet = piece(
        [0.0, 0.0],
        [1220.0, 2076.0],
        SawnOf::Lengthwise(vec![
            piece([0.0, 0.0], [600.0, 2076.0], SawnOf::Part(0)),
            piece(
                [604.0, 0.0],
                [616.0, 2076.0],
                SawnOf::Lengthwise(vec![
                    piece([604.0, 0.0], [600.0, 2076.0], SawnOf::Part(0)),
                    piece([1208.0, 0.0], [12.0, 2076.0], SawnOf::Waste),
                ]),
            ),
        ]),
    );
    assert_eq!(spare(&sheet, 0, 4.0), Some(16.0));
    assert_eq!(spare(&sheet, 1, 4.0), None);
}

#[test]
fn a_page_names_every_part_and_lies_within_its_edges() {
    let drawn = pages(&[shelves()], Lengths::MM);
    assert_eq!(drawn.len(), 1);
    let texts: Vec<&str> = drawn[0]
        .groups
        .iter()
        .flat_map(|g| &g.items)
        .filter_map(|item| match item {
            Item::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let count = |t: &str| texts.iter().filter(|text| **text == t).count();
    assert_eq!(count("Shelf"), 10);
    assert_eq!(count("405 × 605"), 10);
    assert_eq!(count("2076"), 1);
    assert_eq!(count("From other material: Top."), 1);
    for item in drawn[0].groups.iter().flat_map(|g| &g.items) {
        let points = match item {
            Item::Text { at, .. } => vec![*at],
            Item::Line { a, b, .. } => vec![*a, *b],
            Item::Polyline { points, .. } => points.clone(),
            _ => Vec::new(),
        };
        for p in points {
            assert!((0.0..=PAGE[0]).contains(&p[0]) && (0.0..=PAGE[1]).contains(&p[1]));
        }
    }
}
