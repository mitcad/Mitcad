// SPDX-License-Identifier: MIT
//! Inspection balloons, fiducials, an inspection table's final sign-off
//! row and the PDF's form (mitcad#6963): the number in its hexagon beside
//! the annotation's text and clear of the others, the triangle, where a
//! table's cells and its footer lie, and the fields over the blank ones,
//! which no other file writes.
#![cfg(test)]

use crate::P2;
use crate::compose::Bounds;
use crate::inspection::{balloon, fiducial, form_fields, new_offset, target};
use crate::inspection_def::SIGN_OFF_LABELS;
use crate::sheet::{Anchor, FieldKind, Group, Item, Pen, Sheet};
use crate::tables::{
    HeaderRow, TableData, footer_label_room, lay_out_table, table_cells, table_edges,
};

fn sheet_of(groups: Vec<Group>) -> Sheet {
    Sheet {
        width: 420.0,
        height: 297.0,
        title: "Inspection".to_owned(),
        groups,
        widths: Default::default(),
    }
}

/// An inspection table of two items, its last two columns blank, with the
/// final sign-off row.
fn table() -> TableData {
    let header = ["Item Number", "Dimension", "Inspected Value", "Inspector"];
    TableData {
        title: "INSPECTION TABLE".to_owned(),
        header: header.iter().map(|h| (*h).to_owned()).collect(),
        rows: [["1", "12.5", "", ""], ["2", "40", "", ""]]
            .iter()
            .map(|r| r.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        footer: SIGN_OFF_LABELS.iter().map(|l| (*l).to_owned()).collect(),
        ..TableData::default()
    }
}

fn close(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// The corners of a mark's closed outline.
fn outline(group: &Group) -> Vec<P2> {
    group
        .items
        .iter()
        .find_map(|i| match i {
            Item::Polyline {
                points,
                closed: true,
                ..
            } => Some(points.clone()),
            _ => None,
        })
        .expect("an outline")
}

fn count(text: &str, what: &str) -> usize {
    text.matches(what).count()
}

/// A PDF as text, a byte per character, so that offsets are the file's.
fn as_text(pdf: &[u8]) -> String {
    pdf.iter()
        .map(|&b| if b.is_ascii() { char::from(b) } else { '?' })
        .collect()
}

#[test]
fn a_balloon_is_a_number_in_a_hexagon_on_a_leader_from_its_annotation() {
    // A dimension's group: its line far to the left, its text at the right.
    let mut dimension = Group::new("dimension");
    dimension.line(Pen::Thin, [0.0, 100.0], [120.0, 100.0]);
    dimension.text([100.0, 101.0], 3.5, 0.0, Anchor::Middle, "40");
    let (box_of, up) = target(&dimension).expect("it draws a text");
    assert!(close(up, [0.0, 1.0]));
    assert!(box_of.min[0] > 90.0, "its text alone: {box_of:?}");

    // Straight up, clear of nothing; then turned from a taken place.
    let up_there = new_offset(&box_of, up, 2, 3.5, &[]);
    assert!(
        up_there[0].abs() < 1e-9 && up_there[1] > 4.0,
        "{up_there:?}"
    );
    let first = balloon(7, 2, &box_of, up_there, 3.5);
    let beside = new_offset(&box_of, up, 3, 3.5, &[first.bounds]);
    assert!(!close(beside, up_there), "{beside:?}");

    assert_eq!(first.group.class, "inspection-balloon");
    assert_eq!(first.group.id.as_deref(), Some("A7"));
    let hexagon = outline(&first.group);
    assert_eq!(hexagon.len(), 6);
    let middle = [
        box_of.center()[0] + up_there[0],
        box_of.center()[1] + up_there[1],
    ];
    let radius = (hexagon[0][0] - middle[0]).hypot(hexagon[0][1] - middle[1]);
    for corner in &hexagon {
        let r = (corner[0] - middle[0]).hypot(corner[1] - middle[1]);
        assert!((r - radius).abs() < 1e-9);
    }
    assert!(first.group.items.iter().any(|i| matches!(
        i,
        Item::Text { text, .. } if text == "2"
    )));
    // Its leader from the text's box to the hexagon's side.
    let leader = first.group.items.iter().find_map(|i| match i {
        Item::Line { a, b, .. } => Some((*a, *b)),
        _ => None,
    });
    let (a, b) = leader.expect("a leader");
    assert!((a[1] - box_of.max[1]).abs() < 1e-9, "{a:?}");
    let side = middle[1] - radius * (std::f64::consts::PI / 6.0).cos();
    assert!((b[1] - side).abs() < 1e-9, "{b:?} {side}");
    // On its annotation no leader is left.
    let on_it = balloon(7, 2, &box_of, [0.0, 0.0], 3.5);
    assert!(
        !on_it
            .group
            .items
            .iter()
            .any(|i| matches!(i, Item::Line { .. }))
    );
}

#[test]
fn a_fiducial_is_a_number_in_a_triangle_about_its_place() {
    let laid = fiducial(9, 12, [100.0, 200.0], 3.5);
    assert_eq!(laid.group.class, "fiducial");
    let corners = outline(&laid.group);
    assert_eq!(corners.len(), 3);
    let middle: P2 = [
        corners.iter().map(|c| c[0]).sum::<f64>() / 3.0,
        corners.iter().map(|c| c[1]).sum::<f64>() / 3.0,
    ];
    assert!(close(middle, [100.0, 200.0]), "{middle:?}");
}

#[test]
fn a_tables_cells_and_its_sign_off_row_tile_its_grid() {
    let place = [20.0, 250.0];
    for header_row in [HeaderRow::Top, HeaderRow::Bottom] {
        let data = TableData {
            header_row,
            ..table()
        };
        let cells = table_cells(&data, place, 1.0);
        let edges = table_edges(&data, place, 1.0);
        let (left, right) = (edges.x[0], edges.x[4]);
        assert_eq!(cells.rows.len(), 2);
        for row in &cells.rows {
            assert_eq!(row.len(), 4);
            assert!((row[0][0][0] - left).abs() < 1e-9);
            assert!((row[3][1][0] - right).abs() < 1e-9);
            for (a, b) in row.iter().zip(&row[1..]) {
                assert!((a[1][0] - b[0][0]).abs() < 1e-9);
            }
            assert!(row[0][0][1] > edges.bottom - 1e-9 && row[0][1][1] < edges.top + 1e-9);
        }
        // Its footer on the side away from the header row, as wide as it.
        assert_eq!(cells.footer.len(), SIGN_OFF_LABELS.len());
        let of = |k: usize, at: usize| cells.footer.iter().map(move |c| c[at][k]);
        assert!((of(0, 0).fold(f64::INFINITY, f64::min) - left).abs() < 1e-9);
        assert!((of(0, 1).fold(f64::NEG_INFINITY, f64::max) - right).abs() < 1e-9);
        match header_row {
            HeaderRow::Top => {
                let top = of(1, 1).fold(f64::NEG_INFINITY, f64::max);
                assert!((top - edges.bottom).abs() < 1e-9);
            }
            HeaderRow::Bottom => {
                let bottom = of(1, 0).fold(f64::INFINITY, f64::min);
                assert!((bottom - edges.top).abs() < 1e-9);
            }
        }
        let area: f64 = cells
            .footer
            .iter()
            .map(|[a, b]| (b[0] - a[0]) * (b[1] - a[1]))
            .sum();
        let height =
            of(1, 1).fold(f64::NEG_INFINITY, f64::max) - of(1, 0).fold(f64::INFINITY, f64::min);
        assert!((area - (right - left) * height).abs() < 1e-6);
        // Drawn with its labels, its title clear of it.
        let laid = lay_out_table(3, "inspection-table", &data, place, 1.0);
        let text_at = |what: &str| {
            laid.group.items.iter().find_map(|i| match i {
                Item::Text { at, text, .. } if text == what => Some(*at),
                _ => None,
            })
        };
        for label in SIGN_OFF_LABELS {
            assert!(text_at(label).is_some(), "{label}");
        }
        let title = text_at("INSPECTION TABLE").expect("its title");
        let upper = of(1, 1).fold(edges.top, f64::max);
        assert!(title[1] > upper, "{title:?} over {upper}");
    }
    // Without a footer nothing is added.
    let plain = TableData {
        footer: Vec::new(),
        ..table()
    };
    assert!(table_cells(&plain, place, 1.0).footer.is_empty());
    let laid = lay_out_table(3, "inspection-table", &plain, place, 1.0);
    assert!(laid.bounds.min[1] > table_edges(&plain, place, 1.0).bottom - 0.5);
}

/// The table laid out with its form's fields over its blank cells.
fn with_fields() -> Group {
    let (data, place) = (table(), [20.0, 250.0]);
    let cells = table_cells(&data, place, 1.0);
    let blank: Vec<(usize, usize, String)> = (0..2)
        .flat_map(|r| {
            [(2, "Inspected Value"), (3, "Inspector")]
                .map(|(c, name)| (r, c, format!("Item {} {name}", r + 1)))
        })
        .collect();
    let mut group = lay_out_table(3, "inspection-table", &data, place, 1.0).group;
    group.fields = form_fields(&cells, &blank, 2.5, 1.0);
    // Each field inside its cell, a sign-off one under its label.
    assert_eq!(group.fields.len(), 4 + 6);
    let own = &group.fields[0];
    let cell = cells.rows[0][2];
    assert!(own.min[0] > cell[0][0] && own.max[0] < cell[1][0]);
    assert!(own.min[1] > cell[0][1] && own.max[1] < cell[1][1]);
    assert!(group.fields[4].max[1] < cells.footer[0][1][1] - footer_label_room(1.0));
    group
}

#[test]
fn the_pdf_has_the_fields_and_no_other_file_does() {
    let filled = sheet_of(vec![with_fields()]);
    let mut plain = filled.clone();
    plain.groups[0].fields.clear();
    assert_eq!(filled.groups[0].fields[9].kind, FieldKind::Signature);

    let bytes = crate::pdf::write(&[plain.clone(), filled.clone(), filled.clone()], "Report");
    let text = as_text(&bytes);
    assert_eq!(count(&text, "/AcroForm"), 1);
    assert_eq!(count(&text, "/FT /Tx"), 2 * 9);
    assert_eq!(count(&text, "/FT /Sig"), 2);
    // Unsigned: no signature's value.
    assert_eq!(count(&text, "/Type /Sig"), 0);
    assert_eq!(count(&text, "/SigFlags 1"), 1);
    assert_eq!(count(&text, "/Annots ["), 2, "none on the first page");
    // Names of their own, the second page's numbered.
    assert_eq!(count(&text, "/T (Item 1 Inspected Value) "), 1);
    assert_eq!(count(&text, "/T (Item 1 Inspected Value \\(2\\)) "), 1);
    assert_eq!(count(&text, "/T (Signature) "), 1);
    // Every object of the table starts where it says.
    let start: usize = text
        .rsplit("startxref\n")
        .next()
        .and_then(|t| t.lines().next())
        .and_then(|l| l.parse().ok())
        .expect("where the table is");
    let offsets: Vec<usize> = text[start..]
        .lines()
        .skip(3)
        .take_while(|l| l.ends_with(" n "))
        .map(|l| l[..10].parse().expect("an offset"))
        .collect();
    for (i, offset) in offsets.iter().enumerate() {
        assert!(
            text[*offset..].starts_with(&format!("{} 0 obj", i + 1)),
            "object {}",
            i + 1
        );
    }
    // Each reference of the form is to a field's object.
    let fields = text
        .split("/AcroForm << /Fields [")
        .nth(1)
        .and_then(|t| t.split(']').next())
        .expect("the form's fields");
    let numbers: Vec<usize> = fields
        .split(" 0 R")
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    assert_eq!(numbers.len(), 20);
    for n in numbers {
        let object = &text[offsets[n - 1]..];
        let object = &object[..object.find("endobj").expect("its end")];
        assert!(object.contains("/Subtype /Widget"), "{object}");
    }

    // A plain sheet has no form, and is written as it always was.
    let bare = as_text(&crate::pdf::write(std::slice::from_ref(&plain), "Report"));
    for what in ["/AcroForm", "/Annots", "/Widget"] {
        assert!(!bare.contains(what), "{what}");
    }
    // The other files draw the cells, empty.
    assert_eq!(crate::svg::write(&filled), crate::svg::write(&plain));
    assert_eq!(count(&crate::svg::write(&filled), "Date-Time"), 1);
}

#[test]
fn a_mark_whose_number_is_long_stays_inside_its_outline() {
    let of = Bounds {
        min: [0.0, 0.0],
        max: [10.0, 4.0],
    };
    let width = |points: &[P2]| {
        let x = |f: fn(f64, f64) -> f64, from: f64| points.iter().map(|p| p[0]).fold(from, f);
        x(f64::max, f64::NEG_INFINITY) - x(f64::min, f64::INFINITY)
    };
    let small = outline(&balloon(1, 1, &of, [0.0, 20.0], 3.5).group);
    let large = outline(&balloon(1, 1234, &of, [0.0, 20.0], 3.5).group);
    assert!(width(&large) > width(&small));
    assert!(width(&large) > crate::sheet::text_width("1234", 3.5));
    let triangle = outline(&fiducial(1, 1234, [0.0, 0.0], 3.5).group);
    assert!(width(&triangle) > crate::sheet::text_width("1234", 3.5));
}
