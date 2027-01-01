// SPDX-License-Identifier: MIT
//! A drawing's Decimal Separator (mitcad#4118) in the numbers the layout
//! writes: the separator itself, lengths and angles in a sheet's unit
//! (hole table cells, hole callouts, bend notes and the bend table), the
//! drawing's defaults in and out of its file, and a table sorted by
//! numbers written with a comma.

use std::cmp::Ordering;

use crate::compose::{CalloutStyle, HoleInput, bend_note_text, hole_callout, hole_text};
use crate::def::DrawingDefaults;
use crate::tables::compare_cells;
use crate::{DecimalSeparator, RoundHole, Units};

fn comma(units: Units) -> Units {
    units.for_drawing(&DrawingDefaults {
        decimal_separator: DecimalSeparator::Comma,
        ..DrawingDefaults::default()
    })
}

fn countersunk() -> HoleInput {
    HoleInput {
        hole: RoundHole {
            face: None,
            opening: [0.0, 0.0, 0.0],
            direction: [0.0, 0.0, -1.0],
            diameter: 6.6,
            through: false,
            depth: 10.5,
            counterbore: None,
            countersink: Some((12.4, 82.5_f64.to_radians())),
        },
        thread: None,
        thread_depth: None,
        size_words: None,
    }
}

#[test]
fn the_separator_writes_only_the_points_of_numbers() {
    let point = DecimalSeparator::Point;
    let comma = DecimalSeparator::Comma;
    // Point: every text as it is.
    assert_eq!(point.write("12.5 ±0.05"), "12.5 ±0.05");
    // Comma: each point before a digit.
    assert_eq!(comma.write("12.5"), "12,5");
    assert_eq!(comma.write("±0.05"), "±0,05");
    assert_eq!(comma.write("+0.10/-0.05"), "+0,10/-0,05");
    assert_eq!(comma.write(".44"), ",44");
    assert_eq!(comma.write("7.85 g/cm³"), "7,85 g/cm³");
    assert_eq!(comma.write("1:2.5"), "1:2,5");
    assert_eq!(comma.write("Ø6.6 ↧ 10.5"), "Ø6,6 ↧ 10,5");
    // Whole numbers and a point that ends a sentence stay.
    assert_eq!(comma.write("40"), "40");
    assert_eq!(comma.write("SEE NOTE."), "SEE NOTE.");
    // Its names, as the file and the commands write them.
    assert_eq!(point.name(), "point");
    assert_eq!(comma.name(), "comma");
    assert_eq!(DecimalSeparator::default(), DecimalSeparator::Point);
}

#[test]
fn hole_texts_and_bend_notes_take_it() {
    let hole = countersunk();
    // A hole table's cells.
    let text = hole_text(&hole, comma(Units::MM));
    assert_eq!(text.size, "Ø6,6");
    assert_eq!(text.depth, "10,5");
    assert_eq!(text.extra.as_deref(), Some("CSK Ø12,4 × 82,5°"));
    let before = hole_text(&hole, Units::MM);
    assert_eq!(before.size, "Ø6.6");
    assert_eq!(before.extra.as_deref(), Some("CSK Ø12.4 × 82.5°"));
    // A hole callout on the sheet, in words and in symbols.
    assert_eq!(
        hole_callout(&hole, 2, None, comma(Units::MM), CalloutStyle::Words),
        vec!["2x Ø6,6 10,5".to_owned(), "CSK Ø12,4 × 82,5°".to_owned()]
    );
    assert_eq!(
        hole_callout(&hole, 1, None, comma(Units::MM), CalloutStyle::Symbols),
        vec!["Ø6,6 ↧ 10,5".to_owned(), "⌵ Ø12,4 × 82,5°".to_owned()]
    );
    // A Flat Pattern's bend note (and the bend table's cells, the same
    // unit's).
    assert_eq!(
        bend_note_text(false, 45.5, 1.25, comma(Units::MM)),
        "DOWN 45,5° R1,25"
    );
    assert_eq!(
        bend_note_text(false, 45.5, 1.25, Units::MM),
        "DOWN 45.5° R1.25"
    );
}

#[test]
fn a_table_sorts_numbers_with_a_comma_by_their_value() {
    assert_eq!(compare_cells("2,5", "12,5"), Ordering::Less);
    assert_eq!(compare_cells("12,5", "2,5"), Ordering::Greater);
    assert_eq!(compare_cells("-1,5", "0"), Ordering::Less);
    // Numbers before text, as with a point.
    assert_eq!(compare_cells("12,5", "A1"), Ordering::Less);
    assert_eq!(compare_cells("2.5", "12.5"), Ordering::Less);
}
