// SPDX-License-Identifier: MIT
//! Bold, Italic and Underline of drawn texts and custom tables
//! (mitcad#5430): a styled text's face and underline on the sheet, and the
//! same text bold in the PDF (Helvetica-Bold), the SVG (`font-weight`),
//! the DXF and the DWG (a text style of its face); a Normal text written
//! as before; a custom table's grid, alignment and cell styles.
#![cfg(test)]

use std::collections::BTreeMap;

use mitcad_model::drawing::custom_table_def::{CellEdit, CustomTable, TableChange};
use mitcad_model::drawing::tables_def::CellAlign;
use mitcad_model::drawing::text_style::TextStyle;

use crate::P2;
use crate::sheet::{
    Anchor, Group, Item, Pen, Sheet, TextFace, UNDERLINE_DROP, face_of, text_width, text_width_in,
};

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
    underline: false,
};
const ITALIC: TextStyle = TextStyle {
    bold: false,
    italic: true,
    underline: false,
};
const UNDERLINE: TextStyle = TextStyle {
    bold: false,
    italic: false,
    underline: true,
};
const ALL: TextStyle = TextStyle {
    bold: true,
    italic: true,
    underline: true,
};

fn sheet_of(group: Group) -> Sheet {
    Sheet {
        width: 420.0,
        height: 297.0,
        title: "Styles".to_owned(),
        groups: vec![group],
        widths: Default::default(),
    }
}

/// A note group with a normal, a bold, an italic, an underlined and a
/// bold italic underlined line.
fn styled_sheet() -> Sheet {
    let mut g = Group::new("note");
    for (i, (text, style)) in [
        ("NORMAL", TextStyle::NORMAL),
        ("BOLD", BOLD),
        ("ITALIC", ITALIC),
        ("UNDER", UNDERLINE),
        ("ALL", ALL),
    ]
    .into_iter()
    .enumerate()
    {
        g.text_in_style(
            [20.0, 200.0 - 10.0 * i as f64],
            3.5,
            0.0,
            Anchor::Start,
            text,
            style,
        );
    }
    sheet_of(g)
}

#[test]
fn a_normal_style_writes_the_plain_text_and_underline_draws_a_thin_line_under_it() {
    let mut plain = Group::new("note");
    plain.text([10.0, 20.0], 3.5, 0.0, Anchor::Start, "NOTE");
    let mut normal = Group::new("note");
    normal.text_in_style(
        [10.0, 20.0],
        3.5,
        0.0,
        Anchor::Start,
        "NOTE",
        TextStyle::NORMAL,
    );
    assert_eq!(plain, normal);

    // Underlined, anchored at its end: the line from its start to its end,
    // under its baseline.
    let mut g = Group::new("note");
    g.text_in_style([50.0, 20.0], 3.5, 0.0, Anchor::End, "NOTE", UNDERLINE);
    let width = text_width("NOTE", 3.5);
    let drop = UNDERLINE_DROP * 3.5;
    assert!(matches!(
        &g.items[0],
        Item::Line { pen: Pen::Thin, a, b }
            if (a[0] - (50.0 - width)).abs() < 1e-9
                && (b[0] - 50.0).abs() < 1e-9
                && (a[1] - (20.0 - drop)).abs() < 1e-9
                && (b[1] - a[1]).abs() < 1e-9
    ));
    assert!(matches!(&g.items[1], Item::Text { face, .. } if *face == TextFace::default()));

    // Turned a quarter: the line runs up the text's baseline, to its right.
    let mut turned = Group::new("note");
    turned.text_in_style(
        [0.0, 0.0],
        3.5,
        std::f64::consts::FRAC_PI_2,
        Anchor::Start,
        "NOTE",
        UNDERLINE,
    );
    let Item::Line { a, b, .. } = &turned.items[0] else {
        panic!("no underline: {:?}", turned.items);
    };
    assert!((a[0] - drop).abs() < 1e-9 && a[1].abs() < 1e-9, "{a:?}");
    assert!(
        (b[0] - drop).abs() < 1e-9 && (b[1] - width).abs() < 1e-9,
        "{b:?}"
    );
}

#[test]
fn a_bold_text_is_measured_wider_and_its_underline_as_long() {
    let bold = TextFace {
        bold: true,
        italic: false,
    };
    let italic = TextFace {
        bold: false,
        italic: true,
    };
    assert!(text_width_in("Bold text 12", 3.5, bold) > text_width("Bold text 12", 3.5));
    assert_eq!(
        text_width_in("Italic", 3.5, italic),
        text_width("Italic", 3.5)
    );
    let mut g = Group::new("note");
    g.text_in_style([0.0, 0.0], 5.0, 0.0, Anchor::Start, "MAX 12", ALL);
    let Item::Line { a, b, .. } = &g.items[0] else {
        panic!("no underline");
    };
    let face = TextFace {
        bold: true,
        italic: true,
    };
    assert!((b[0] - a[0] - text_width_in("MAX 12", 5.0, face)).abs() < 1e-9);
    assert!(matches!(&g.items[1], Item::Text { face: f, .. } if *f == face));
}

#[test]
fn a_leader_notes_lines_take_its_style_with_an_underline_each() {
    let mut g = Group::new("note");
    g.line(Pen::Thin, [0.0, 0.0], [5.0, 5.0]);
    let from = g.items.len();
    g.text([6.0, 9.0], 3.5, 0.0, Anchor::Start, "FIRST");
    g.text([6.0, 6.0], 3.5, 0.0, Anchor::Start, "SECOND");
    g.style_texts(from, UNDERLINE);
    let lines = g
        .items
        .iter()
        .filter(|i| matches!(i, Item::Line { .. }))
        .count();
    // The leader and one underline per text line.
    assert_eq!(lines, 3);
    assert_eq!(g.items.len(), 5);
}

#[test]
fn a_leader_note_and_a_sheet_text_are_laid_out_in_their_style() {
    use crate::annotate::{AnnotationType, Frame, Seen, ViewAnnotation, lay_out, lay_out_note};
    use crate::clip::ViewMap;
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    let frame = Frame {
        map: &map,
        view_box: crate::compose::Bounds::empty(),
        text: 3.5,
        standard: crate::Standard::default(),
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    // A note's leader starts at its one pick, an edge of the view.
    let pick: crate::annotate::ViewPick = serde_json::from_value(serde_json::json!({
        "body": "F2.b0", "edge": "E{F2:start|F2:side(c1[c4,c2])}"
    }))
    .unwrap();
    let mut note = ViewAnnotation::new(1, AnnotationType::Note, vec![pick]);
    note.text = Some("DEBURR".to_owned());
    let seen = [Seen::Line([0.0, 0.0], [0.0, 20.0])];
    let plain = lay_out(&note, &seen, &frame, None, &[]).unwrap().group;
    note.style = TextStyle {
        bold: true,
        italic: false,
        underline: true,
    };
    note.check().unwrap();
    let styled = lay_out(&note, &seen, &frame, None, &[]).unwrap().group;
    let lines = |g: &Group| {
        g.items
            .iter()
            .filter(|i| matches!(i, Item::Line { .. }))
            .count()
    };
    // Its underline beside its leader and shoulder, its text bold.
    assert_eq!(lines(&styled), lines(&plain) + 1);
    assert!(styled.items.iter().any(|i| matches!(
        i,
        Item::Text { text, face, .. } if text == "DEBURR" && face.bold && !face.italic
    )));
    // Only a note takes a style of its own.
    let mut linear = ViewAnnotation::new(2, AnnotationType::Linear, Vec::new());
    linear.style = ITALIC;
    assert!(linear.check().unwrap_err().contains("style of its own"));

    let mut text = crate::annotate::SheetNote::text(3, "GENERAL NOTES\nISO 2768-m", [20.0, 60.0]);
    text.style = ITALIC;
    text.check().unwrap();
    let laid = lay_out_note(&text, 3.5).group;
    let faces: Vec<TextFace> = laid
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text { face, .. } => Some(*face),
            _ => None,
        })
        .collect();
    assert_eq!(faces, [face_of(ITALIC), face_of(ITALIC)]);
    // A table of the sheet is laid out as one.
    let mut table = crate::annotate::SheetNote::text(4, "", [20.0, 60.0]);
    table.table = Some(reported_table());
    table.check().unwrap();
    assert_eq!(lay_out_note(&table, 3.5).group.class, "custom-table");
    table.text = "X".to_owned();
    assert!(table.check().is_err());
}

#[test]
fn the_pdf_writes_bold_and_italic_in_helveticas_faces_and_plain_text_as_before() {
    let pdf = String::from_utf8_lossy(&crate::pdf::write(&[styled_sheet()], "Styles")).into_owned();
    for base in [
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
    ] {
        assert!(
            pdf.contains(&format!("/BaseFont /{base} /Encoding /WinAnsiEncoding")),
            "{base}"
        );
    }
    assert!(pdf.contains("/F5 ") && pdf.contains("/F6 ") && pdf.contains("/F7 "));
    assert!(pdf.contains("BT /F1 "), "the normal line in Helvetica");
    assert!(pdf.contains("BT /F5 ") && pdf.contains("(BOLD) Tj"));
    assert!(pdf.contains("BT /F6 ") && pdf.contains("(ITALIC) Tj"));
    assert!(pdf.contains("BT /F7 ") && pdf.contains("(ALL) Tj"));

    // A sheet without a styled text has Helvetica alone.
    let mut g = Group::new("note");
    g.text([10.0, 10.0], 3.5, 0.0, Anchor::Start, "PLAIN");
    let plain = String::from_utf8_lossy(&crate::pdf::write(&[sheet_of(g)], "Plain")).into_owned();
    assert!(!plain.contains("Helvetica-Bold") && !plain.contains("/F5 "));
}

#[test]
fn the_svg_writes_bold_and_italic_attributes_and_the_underline_as_a_line() {
    let svg = crate::svg::write(&styled_sheet());
    let text = |word: &str| {
        svg.lines()
            .find(|l| l.starts_with("<text ") && l.contains(&format!(">{word}</text>")))
            .unwrap_or_else(|| panic!("no {word}: {svg}"))
            .to_owned()
    };
    let normal = text("NORMAL");
    assert!(!normal.contains("font-weight") && !normal.contains("font-style"));
    // Each alone, without the other's attribute.
    let bold = text("BOLD");
    assert!(bold.contains(r#"font-weight="bold""#) && !bold.contains("font-style"));
    let italic = text("ITALIC");
    assert!(italic.contains(r#"font-style="italic""#) && !italic.contains("font-weight"));
    let all = text("ALL");
    assert!(all.contains(r#"font-weight="bold""#) && all.contains(r#"font-style="italic""#));
    // Two underlines (UNDER and ALL), thin lines.
    let lines = svg.lines().filter(|l| l.starts_with("<line ")).count();
    assert_eq!(lines, 2, "{svg}");
}

#[test]
fn the_dxf_and_the_dwg_write_each_face_in_a_text_style_of_its_own() {
    let sheet = styled_sheet();
    let drawing = crate::dxf::drawing(&sheet);
    let written = mitcad_dxf::write_string(&drawing, &mitcad_dxf::WriteOptions::default()).unwrap();
    let problems = mitcad_dxf::check_r2000(&written);
    assert!(problems.is_empty(), "{problems:#?}");
    let records: Vec<&str> = written.split("\n  0\n").collect();
    let styles: Vec<&&str> = records
        .iter()
        .filter(|r| r.starts_with("STYLE\n"))
        .collect();
    let named = |name: &str, font: &str| {
        styles
            .iter()
            .any(|s| s.contains(&format!("  2\n{name}\n")) && s.contains(&format!("  3\n{font}\n")))
    };
    assert_eq!(styles.len(), 4, "{written}");
    assert!(named("Standard", "txt"));
    assert!(named("Bold", "arialbd.ttf"));
    assert!(named("Italic", "ariali.ttf"));
    assert!(named("BoldItalic", "arialbi.ttf"));
    let style_of = |word: &str| -> Option<String> {
        let text = records
            .iter()
            .find(|r| r.starts_with("TEXT\n") && r.contains(&format!("  1\n{word}\n")))
            .unwrap_or_else(|| panic!("no {word}"));
        text.split("\n  7\n")
            .nth(1)
            .map(|rest| rest.lines().next().unwrap_or_default().to_owned())
    };
    assert_eq!(style_of("NORMAL"), None);
    assert_eq!(style_of("UNDER"), None);
    assert_eq!(style_of("BOLD").as_deref(), Some("Bold"));
    assert_eq!(style_of("ITALIC").as_deref(), Some("Italic"));
    assert_eq!(style_of("ALL").as_deref(), Some("BoldItalic"));

    let bytes = crate::dwg::write(&sheet).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let styles: BTreeMap<u64, String> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            mitcad_dwg::objects::Kind::Style(s) => Some((o.handle, s.name.clone())),
            _ => None,
        })
        .collect();
    let texts: BTreeMap<String, String> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            mitcad_dwg::objects::Kind::Entity(
                _,
                mitcad_dwg::objects::EntityData::Text { value, style, .. },
            ) => Some((
                mitcad_dwg::write::decode(value),
                style
                    .and_then(|h| styles.get(&h))
                    .cloned()
                    .unwrap_or_default(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(texts["NORMAL"], "Standard");
    assert_eq!(texts["BOLD"], "Bold");
    assert_eq!(texts["ITALIC"], "Italic");
    assert_eq!(texts["ALL"], "BoldItalic");
}

/// The reporter's picture as a table: words in the first column, numbers
/// in the second, right-aligned, one cell bold.
fn reported_table() -> CustomTable {
    let mut t = CustomTable::default();
    t.columns[0].width = 50.0;
    t.columns[1].width = 25.0;
    t.columns[1].align = CellAlign::Right;
    for (row, cells) in [["LENGTH", "120"], ["WIDTH", "45.5"]].iter().enumerate() {
        for (column, text) in cells.iter().enumerate() {
            t.edit_cell(&CellEdit {
                row,
                column,
                text: Some((*text).to_owned()),
                ..CellEdit::default()
            })
            .unwrap();
        }
    }
    t.edit_cell(&CellEdit {
        row: 0,
        column: 0,
        style: Some(BOLD),
        ..CellEdit::default()
    })
    .unwrap();
    t
}

#[test]
fn a_custom_tables_grid_texts_and_styles_are_laid_out_from_its_corner() {
    let t = reported_table();
    let g = crate::custom_table::lay_out(7, &t, [100.0, 200.0], 3.5);
    assert_eq!(g.class, "custom-table");
    assert_eq!(g.id.as_deref(), Some("A7"));
    let e = crate::custom_table::edges(&t, [100.0, 200.0]);
    assert_eq!(e.x, [100.0, 150.0, 175.0]);
    assert_eq!(e.y, [200.0, 192.0, 184.0]);
    // The border, one inner column line and one inner row line, thin.
    assert!(matches!(
        &g.items[0],
        Item::Polyline {
            pen: Pen::Thin,
            closed: true,
            ..
        }
    ));
    let thin_lines = g
        .items
        .iter()
        .filter(|i| matches!(i, Item::Line { pen: Pen::Thin, .. }))
        .count();
    assert_eq!(thin_lines, 2);
    let texts: Vec<(String, P2, Anchor, TextFace)> = g
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text {
                text,
                at,
                anchor,
                face,
                ..
            } => Some((text.clone(), *at, *anchor, *face)),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 4);
    let (word, at, anchor, face) = &texts[0];
    assert_eq!(word, "LENGTH");
    assert_eq!(*anchor, Anchor::Start);
    assert!((at[0] - 101.5).abs() < 1e-9);
    // Its capitals in the middle of the row.
    assert!((at[1] + 3.5 / 2.0 - 196.0).abs() < 1e-9, "{at:?}");
    assert!(face.bold);
    let (number, at, anchor, face) = &texts[1];
    assert_eq!(number, "120");
    assert_eq!(*anchor, Anchor::End);
    assert!((at[0] - 173.5).abs() < 1e-9);
    assert_eq!(*face, TextFace::default());
    assert_eq!(
        crate::custom_table::cell_at(&t, [100.0, 200.0], [160.0, 190.0]),
        Some((1, 1))
    );
    assert_eq!(
        crate::custom_table::cell_at(&t, [100.0, 200.0], [90.0, 190.0]),
        None
    );
}

#[test]
fn a_custom_table_grows_and_shrinks_by_rows_and_columns() {
    let mut t = reported_table();
    t.apply(TableChange::InsertRow(2)).unwrap();
    t.apply(TableChange::InsertColumn(1)).unwrap();
    let g = crate::custom_table::lay_out(1, &t, [0.0, 100.0], 3.5);
    let e = crate::custom_table::edges(&t, [0.0, 100.0]);
    assert_eq!(e.x.len(), 4);
    assert_eq!(e.y.len(), 4);
    let thin_lines = g
        .items
        .iter()
        .filter(|i| matches!(i, Item::Line { .. }))
        .count();
    assert_eq!(thin_lines, 4);
    t.apply(TableChange::RemoveRow(2)).unwrap();
    t.apply(TableChange::RemoveColumn(1)).unwrap();
    assert_eq!(t, reported_table());
}
