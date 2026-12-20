// SPDX-License-Identifier: MIT
//! A drawing annotation's own color (mitcad#3188): a dimension, a hole
//! callout, a center mark and a centerline carry it into their group, the
//! whole of it; the SVG and the PDF paint their lines, arrows and texts in
//! it, the DXF and the DWG put them on layers of their own in its color
//! index (the entities by layer); Auto writes the sheet as before.
//! Since mitcad#5680 every annotation, a text, a finish symbol and a table
//! on the sheet take one, and their texts a color apart from their lines
//! (a group's `text_color`): red lines with a black text in every writer.

use mitcad_dwg::objects::{Color, Kind};
use mitcad_dxf::Drawing;

use crate::annotate::{
    Along, AnnotationColor, AnnotationType, CustomTable, Frame, Seen, SheetNote, SurfaceFinish,
    TextColor, ValueText, ViewAnnotation, lay_out, lay_out_note, paint,
};
use crate::clip::ViewMap;
use crate::compose::Bounds;
use crate::sheet::{Group, Item, Pen, Sheet};
use crate::tables::{TableData, lay_out_table};
use crate::{Standard, dwg, dxf, pdf, svg};

/// View (0, 0) at sheet (100, 100), 1:1.
fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([100.0, 100.0]);
    view_box.add([140.0, 120.0]);
    Frame {
        map,
        view_box,
        text: 3.5,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

/// The box's upright sides, 40 apart.
fn sides() -> [Seen; 2] {
    [
        Seen::Line([0.0, 0.0], [0.0, 20.0]),
        Seen::Line([40.0, 0.0], [40.0, 20.0]),
    ]
}

/// A hole of 5 mm radius seen end on at view (20, 10).
fn hole() -> Seen {
    Seen::Circle {
        center: [20.0, 10.0],
        radius: 5.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    }
}

/// An annotation of this kind and id in this color laid out on what its
/// picks are seen as; its value `40`.
fn laid(id: u32, kind: AnnotationType, seen: &[Seen], color: Option<AnnotationColor>) -> Group {
    let mut annotation = ViewAnnotation::new(id, kind, Vec::new());
    if kind == AnnotationType::Linear {
        annotation.along = Some(Along::Horizontal);
    }
    annotation.color = color;
    let value = ValueText {
        text: "40".to_owned(),
        main: "40".to_owned(),
        ..ValueText::default()
    };
    let map = map();
    lay_out(&annotation, seen, &frame(&map), Some(&value), &[])
        .unwrap_or_else(|e| panic!("{kind:?}: {e}"))
        .group
}

/// Two dimensions, the first red (A1) and the second in Auto (A2), and a
/// blue center mark (A3).
fn sheet(red: Option<AnnotationColor>, blue: Option<AnnotationColor>) -> Sheet {
    Sheet {
        width: 297.0,
        height: 210.0,
        title: "Colors".to_owned(),
        groups: vec![
            laid(1, AnnotationType::Linear, &sides(), red),
            laid(2, AnnotationType::Linear, &sides(), None),
            laid(3, AnnotationType::CenterMark, &[hole()], blue),
        ],
        widths: Default::default(),
    }
}

fn colored() -> Sheet {
    sheet(Some(AnnotationColor::Red), Some(AnnotationColor::Blue))
}

fn auto() -> Sheet {
    sheet(None, None)
}

#[test]
fn the_annotations_that_take_a_color_carry_it_into_their_group() {
    let red = Some(AnnotationColor::Red);
    let axis = Seen::Axis {
        a: [20.0, 0.0],
        b: [20.0, 20.0],
        radius: 5.0,
    };
    for (kind, seen) in [
        (AnnotationType::Linear, sides().to_vec()),
        (AnnotationType::Diameter, vec![hole()]),
        (AnnotationType::HoleCallout, vec![hole()]),
        (AnnotationType::CenterMark, vec![hole()]),
        (AnnotationType::Centerline, vec![axis]),
    ] {
        assert!(kind.takes_color(), "{kind:?}");
        assert_eq!(laid(1, kind, &seen, red).color, red, "{kind:?}");
        // Auto: the sheet's ink.
        assert_eq!(laid(1, kind, &seen, None).color, None, "{kind:?}");
    }
    // Every kind takes one since mitcad#5680; what writes no text is
    // refused a text color, in words.
    for kind in [
        AnnotationType::Note,
        AnnotationType::Datum,
        AnnotationType::Frame,
        AnnotationType::Finish,
        AnnotationType::Weld,
        AnnotationType::EdgeBreak,
        AnnotationType::Balloon,
        AnnotationType::EdgeExtension,
        AnnotationType::HoleTable,
        AnnotationType::PartsList,
        AnnotationType::BendTable,
    ] {
        assert!(kind.takes_color(), "{kind:?}");
    }
    for kind in [
        AnnotationType::CenterMark,
        AnnotationType::Centerline,
        AnnotationType::CenterPattern,
        AnnotationType::EdgeExtension,
    ] {
        assert!(!kind.takes_text_color(), "{kind:?}");
        let mut annotation = ViewAnnotation::new(1, kind, Vec::new());
        annotation.text_color = Some(TextColor::Red);
        let error = annotation.check().unwrap_err();
        assert!(error.contains("no text color"), "{kind:?}: {error}");
    }
    // The file's names and the palette: the standard color indices.
    let keys: Vec<&str> = AnnotationColor::ALL.iter().map(|c| c.key()).collect();
    assert_eq!(
        keys,
        ["red", "yellow", "green", "cyan", "blue", "magenta", "gray"]
    );
    let indices: Vec<i16> = AnnotationColor::ALL.iter().map(|c| c.index()).collect();
    assert_eq!(indices, [1, 2, 3, 4, 5, 6, 8]);
    for color in AnnotationColor::ALL {
        let [r, g, b] = mitcad_dwg::objects::aci_rgb(color.index() as u8);
        let hex = format!("#{r:02x}{g:02x}{b:02x}");
        assert_eq!(color.hex(), hex, "{color:?}: its index's true color");
        let rgb = color.rgb().map(|c| (c * 255.0).round() as u8);
        assert_eq!(rgb, [r, g, b], "{color:?}");
        let json = serde_json::to_value(color).unwrap();
        assert_eq!(json, color.key());
    }
}

/// The SVG's `<g …>` element of a group by its id, up to its end.
fn svg_group<'a>(svg: &'a str, id: &str) -> &'a str {
    let start = svg
        .find(&format!(r#"id="{id}">"#))
        .unwrap_or_else(|| panic!("no group {id}"));
    let end = svg[start..].find("</g>").unwrap() + start;
    &svg[start..end]
}

#[test]
fn the_svg_paints_a_colored_annotation_whole_in_its_color() {
    let sheet = colored();
    assert!(
        sheet.groups[0]
            .items
            .iter()
            .any(|i| matches!(i, Item::Fill { .. })),
        "the dimension has arrowheads"
    );
    let svg = svg::write(&sheet);
    let red = svg_group(&svg, "A1");
    assert!(red.contains(r##"stroke="#ff0000""##), "{red}");
    assert!(
        red.contains(r##"fill="#ff0000" stroke="none""##),
        "its arrows: {red}"
    );
    assert!(
        red.contains(r##"text-anchor="middle" fill="#ff0000">40</text>"##)
            || red.contains(r##" fill="#ff0000">40</text>"##),
        "its text: {red}"
    );
    assert!(!red.contains("black"), "{red}");
    let blue = svg_group(&svg, "A3");
    assert!(blue.contains(r##"stroke="#0000ff""##), "{blue}");
    assert!(!blue.contains("black"), "{blue}");
    // Auto: black lines and arrows, a text without a paint of its own.
    let ink = svg_group(&svg, "A2");
    assert!(ink.contains(r#"stroke="black""#), "{ink}");
    assert!(ink.contains(r#"fill="black" stroke="none""#), "{ink}");
    assert!(!ink.contains("#ff0000"), "{ink}");
    let text = ink
        .lines()
        .find(|l| l.starts_with("<text"))
        .expect("its text");
    assert!(!text.contains("fill="), "{text}");
    // A sheet all in Auto writes no color of an annotation.
    let plain = svg::write(&auto());
    assert!(!plain.contains("#ff0000") && !plain.contains("#0000ff"));
}

#[test]
fn the_pdf_sets_a_colored_annotations_ink_and_the_black_back() {
    let bytes = pdf::write(&[colored()], "Colors");
    let text = String::from_utf8_lossy(&bytes);
    let red = text.find("1 0 0 RG 1 0 0 rg").expect("the red ink");
    let black = text[red..].find("0 G 0 g").expect("black again for A2") + red;
    let blue = text[black..]
        .find("0 0 1 RG 0 0 1 rg")
        .expect("the blue ink")
        + black;
    // The red dimension's text is written in red: between the red ink and
    // the black, and the Auto dimension's after the black.
    let texts: Vec<usize> = text.match_indices("(40) Tj").map(|(i, _)| i).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(red < texts[0] && texts[0] < black, "{texts:?}");
    assert!(black < texts[1] && texts[1] < blue, "{texts:?}");
    // Auto: no ink set beyond the page's black.
    let plain = pdf::write(&[auto()], "Colors");
    let plain = String::from_utf8_lossy(&plain);
    assert!(!plain.contains("1 0 0 RG") && !plain.contains("0 0 1 RG"));
    assert_eq!(plain.matches("0 G 0 g").count(), 1, "the page's black only");
}

/// The entities of each group of a sheet in the DXF drawing: their count
/// per group, in order.
fn counts(sheet: &Sheet) -> Vec<usize> {
    sheet
        .groups
        .iter()
        .map(|g| {
            let one = Sheet {
                groups: vec![g.clone()],
                ..sheet.clone()
            };
            dxf::drawing(&one).entities.len()
        })
        .collect()
}

/// Every layer named `<prefix>_<pen's layer or TEXT>` that the colored
/// drawing has, with the color index and the pen's line.
fn check_layers(drawing: &Drawing, prefix: &str, index: i16) {
    let mut found = 0;
    for layer in drawing.layers.iter().filter(|l| l.name.starts_with(prefix)) {
        found += 1;
        assert_eq!(layer.color, index, "{}", layer.name);
        let rest = &layer.name[prefix.len()..];
        match Pen::ALL.iter().find(|p| p.layer() == rest) {
            Some(pen) => {
                assert_eq!(layer.linetype, pen.line_type(), "{}", layer.name);
                assert_eq!(
                    layer.lineweight,
                    Some((pen.width() * 100.0).round() as i16),
                    "{}",
                    layer.name
                );
            }
            None => assert_eq!(rest, "TEXT", "{}", layer.name),
        }
    }
    assert!(found >= 2, "{prefix}: its lines' and its text's layers");
}

#[test]
fn the_dxf_puts_a_colored_annotation_on_layers_in_its_color() {
    let colored = dxf::drawing(&colored());
    let auto = dxf::drawing(&auto());
    // Auto: the pens' layers and TEXT, as before.
    assert!(
        auto.layers
            .iter()
            .all(|l| l.name == "TEXT" || Pen::ALL.iter().any(|p| p.layer() == l.name)),
        "{:?}",
        auto.layers
    );
    check_layers(&colored, "DIMENSION_RED_", 1);
    assert!(colored.layer("DIMENSION_RED_THIN").is_some());
    assert!(colored.layer("DIMENSION_RED_TEXT").is_some());
    assert!(colored.layer("CENTER_MARK_BLUE_SECTION_LINE").is_some());
    // The same entities in the same order; the red dimension's and the
    // blue center mark's on their own layers, the Auto dimension's where
    // they were.
    let n = counts(&self::colored());
    assert_eq!(colored.entities.len(), auto.entities.len());
    for (i, (c, a)) in colored.entities.iter().zip(&auto.entities).enumerate() {
        assert_eq!(c.geometry, a.geometry, "entity {i}");
        let expected = if i < n[0] {
            format!("DIMENSION_RED_{}", a.layer)
        } else if i < n[0] + n[1] {
            a.layer.clone()
        } else {
            format!("CENTER_MARK_BLUE_{}", a.layer)
        };
        assert_eq!(c.layer, expected, "entity {i}");
    }
    // The red dimension's text and arrow outlines are among them.
    assert!(
        colored.entities[..n[0]]
            .iter()
            .any(|e| e.layer == "DIMENSION_RED_TEXT")
    );
    assert!(
        colored.entities[..n[0]]
            .iter()
            .any(|e| e.layer == "DIMENSION_RED_THIN")
    );
}

#[test]
fn the_dwg_keeps_the_colored_layers_and_draws_by_layer() {
    let sheet = colored();
    let bytes = dwg::write(&sheet).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let back = mitcad_dwg::flat::drawing(&file);
    let expected = dxf::drawing(&sheet);
    for (name, index) in [
        ("DIMENSION_RED_THIN", 1),
        ("DIMENSION_RED_TEXT", 1),
        ("CENTER_MARK_BLUE_SECTION_LINE", 5),
    ] {
        let layer = back.layer(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(layer.color, index, "{name}");
    }
    // Every layer with the DXF's line weight and line type (mitcad#5403),
    // the colored ones with their pens'.
    for layer in &expected.layers {
        let got = back
            .layer(&layer.name)
            .unwrap_or_else(|| panic!("{}", layer.name));
        assert_eq!(got.lineweight, layer.lineweight, "{}", layer.name);
        assert!(
            got.linetype.eq_ignore_ascii_case(&layer.linetype),
            "{}: {}",
            layer.name,
            got.linetype
        );
    }
    assert_eq!(
        back.layer("CENTER_MARK_BLUE_SECTION_LINE")
            .map(|l| l.linetype.as_str()),
        Some(Pen::Chain.line_type())
    );
    assert_eq!(
        back.layer("DIMENSION_RED_THIN").and_then(|l| l.lineweight),
        Some((Pen::Thin.width() * 100.0).round() as i16)
    );
    // Entity by entity on the DXF's layers (each text one line here).
    assert_eq!(back.entities.len(), expected.entities.len());
    for (i, (b, e)) in back.entities.iter().zip(&expected.entities).enumerate() {
        assert_eq!(b.layer, e.layer, "entity {i}");
    }
    // The entities on the colored layers take their color from the layer.
    let layers: std::collections::HashMap<u64, (&str, &Color)> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            Kind::Layer(l) => Some((o.handle, (l.name.as_str(), &l.color))),
            _ => None,
        })
        .collect();
    let mut colored = 0;
    for object in file.objects.values() {
        let Kind::Entity(common, _) = &object.kind else {
            continue;
        };
        let Some((name, color)) = common.layer.and_then(|h| layers.get(&h)) else {
            continue;
        };
        if name.starts_with("DIMENSION_RED_") {
            colored += 1;
            assert_eq!(common.color, Color::ByLayer, "{name}");
            assert_eq!(**color, Color::Index(1), "{name}");
        }
    }
    assert!(colored > 0, "the red dimension's entities");
}

// --- Texts, symbols and tables, texts apart from lines (mitcad#5680) -------

/// A leader note `DEBURR` on the box's left side in these colors.
fn note(id: u32, color: Option<AnnotationColor>, text: Option<TextColor>) -> Group {
    let mut annotation = ViewAnnotation::new(id, AnnotationType::Note, Vec::new());
    annotation.text = Some("DEBURR".to_owned());
    annotation.color = color;
    annotation.text_color = text;
    let map = map();
    lay_out(&annotation, &sides()[..1], &frame(&map), None, &[])
        .expect("a note")
        .group
}

/// A red dimension (A1) whose value is in `text`.
fn dimension(text: Option<TextColor>) -> Group {
    let mut group = laid(
        1,
        AnnotationType::Linear,
        &sides(),
        Some(AnnotationColor::Red),
    );
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    annotation.color = Some(AnnotationColor::Red);
    annotation.text_color = text;
    paint(&mut group, &annotation);
    group
}

fn one(groups: Vec<Group>) -> Sheet {
    Sheet {
        width: 297.0,
        height: 210.0,
        title: "Colors".to_owned(),
        groups,
        widths: Default::default(),
    }
}

/// The texts of a group in the DXF drawing, with their layers.
fn text_layers(drawing: &Drawing) -> Vec<(String, String)> {
    drawing
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Text(t) => Some((t.content.clone(), e.layer.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_leader_note_takes_a_color_and_its_text_one_apart() {
    let red = Some(AnnotationColor::Red);
    // Same as Color: its leader, arrow and text in its color.
    let same = note(2, red, None);
    assert_eq!((same.color, same.text_color), (red, red));
    for kind in ["line", "fill", "text"] {
        assert!(
            same.items.iter().any(|i| match i {
                Item::Line { .. } | Item::Polyline { .. } => kind == "line",
                Item::Fill { .. } => kind == "fill",
                Item::Text { .. } => kind == "text",
                _ => false,
            }),
            "its {kind}: {:?}",
            same.items
        );
    }
    // Red lines, a black (Auto) text: the commenter's picture.
    let black = note(2, red, Some(TextColor::Auto));
    assert_eq!((black.color, black.text_color), (red, None));
    // Auto lines, a blue text.
    let blue = note(2, None, Some(TextColor::Blue));
    assert_eq!(
        (blue.color, blue.text_color),
        (None, Some(AnnotationColor::Blue))
    );
    // Neither: the sheet's ink, as before.
    let plain = note(2, None, None);
    assert_eq!((plain.color, plain.text_color), (None, None));

    // The DXF: its lines on NOTE_RED_…, its text on TEXT (Auto) or on
    // NOTE_BLUE_TEXT.
    let drawing = dxf::drawing(&one(vec![black.clone()]));
    assert!(
        drawing.layer("NOTE_RED_THIN").is_some(),
        "{:?}",
        drawing.layers
    );
    assert!(drawing.layer("NOTE_RED_TEXT").is_none());
    assert_eq!(
        text_layers(&drawing),
        [("DEBURR".to_owned(), "TEXT".to_owned())]
    );
    let drawing = dxf::drawing(&one(vec![note(2, red, Some(TextColor::Blue))]));
    assert_eq!(drawing.layer("NOTE_BLUE_TEXT").map(|l| l.color), Some(5));
    assert_eq!(
        text_layers(&drawing),
        [("DEBURR".to_owned(), "NOTE_BLUE_TEXT".to_owned())]
    );
    // The SVG: its leader red, its text without a paint (black).
    let svg = svg::write(&one(vec![black]));
    let group = svg_group(&svg, "A2");
    assert!(group.contains(r##"stroke="#ff0000""##), "{group}");
    let text = group
        .lines()
        .find(|l| l.starts_with("<text"))
        .expect("its text");
    assert!(!text.contains("fill="), "{text}");
}

#[test]
fn a_dimension_has_red_lines_and_a_black_value_in_every_writer() {
    let sheet = one(vec![dimension(Some(TextColor::Auto))]);
    assert_eq!(sheet.groups[0].color, Some(AnnotationColor::Red));
    assert_eq!(sheet.groups[0].text_color, None);
    // SVG: red lines and arrows, the value without a paint of its own.
    let svg = svg::write(&sheet);
    let group = svg_group(&svg, "A1");
    assert!(group.contains(r##"stroke="#ff0000""##), "{group}");
    assert!(
        group.contains(r##"fill="#ff0000" stroke="none""##),
        "{group}"
    );
    let text = group.lines().find(|l| l.contains(">40</text>")).unwrap();
    assert!(!text.contains("fill="), "{text}");
    // PDF: the group's red, its value in black in a state of its own.
    let bytes = pdf::write(std::slice::from_ref(&sheet), "Colors");
    let pdf = String::from_utf8_lossy(&bytes);
    let red = pdf.find("1 0 0 RG 1 0 0 rg").expect("the red ink");
    let black = pdf[red..].find("q 0 G 0 g BT").expect("the value's black") + red;
    let value = pdf[black..].find("(40) Tj").expect("the value") + black;
    let back = pdf[value..].find(" ET Q").expect("the red back") + value;
    assert!(red < black && black < value && value < back);
    // DXF: its lines on DIMENSION_RED_…, its value on TEXT.
    let drawing = dxf::drawing(&sheet);
    assert!(drawing.layer("DIMENSION_RED_THIN").is_some());
    assert!(drawing.layer("DIMENSION_RED_TEXT").is_none());
    assert_eq!(
        text_layers(&drawing),
        [("40".to_owned(), "TEXT".to_owned())]
    );
    // DWG read back: the same layers.
    let file = mitcad_dwg::read(&dwg::write(&sheet).unwrap()).unwrap();
    let back = mitcad_dwg::flat::drawing(&file);
    assert_eq!(back.layer("DIMENSION_RED_THIN").map(|l| l.color), Some(1));
    assert!(back.layer("DIMENSION_RED_TEXT").is_none());
    // A green value: on DIMENSION_GREEN_TEXT, filled green in the SVG.
    let sheet = one(vec![dimension(Some(TextColor::Green))]);
    let svg = svg::write(&sheet);
    assert!(
        svg_group(&svg, "A1").contains(r##" fill="#00ff00">40</text>"##),
        "{svg}"
    );
    let bytes = pdf::write(std::slice::from_ref(&sheet), "Colors");
    assert!(String::from_utf8_lossy(&bytes).contains("q 0 1 0 RG 0 1 0 rg BT"));
    let drawing = dxf::drawing(&sheet);
    assert_eq!(
        text_layers(&drawing),
        [("40".to_owned(), "DIMENSION_GREEN_TEXT".to_owned())]
    );
    // Same as Color writes as before: the value red, no state of its own.
    let same = one(vec![dimension(None)]);
    assert_eq!(
        svg::write(&same),
        svg::write(&one(vec![laid(
            1,
            AnnotationType::Linear,
            &sides(),
            Some(AnnotationColor::Red)
        )]))
    );
    let bytes = pdf::write(&[same], "Colors");
    assert!(!String::from_utf8_lossy(&bytes).contains(" ET Q"));
}

#[test]
fn a_table_takes_a_color_for_its_grid_and_one_for_its_cells() {
    let data = TableData {
        title: "PARTS LIST".to_owned(),
        header: vec!["ITEM".to_owned(), "NAME".to_owned()],
        rows: vec![vec!["1".to_owned(), "Plate".to_owned()]],
        ..TableData::default()
    };
    for (kind, class, category) in [
        (AnnotationType::PartsList, "parts-list", "PARTS_LIST"),
        (AnnotationType::HoleTable, "hole-table", "HOLE_TABLE"),
        (AnnotationType::BendTable, "bend-table", "BEND_TABLE"),
    ] {
        let mut group = lay_out_table(5, class, &data, [20.0, 100.0], 1.0).group;
        let mut annotation = ViewAnnotation::new(5, kind, Vec::new());
        annotation.color = Some(AnnotationColor::Blue);
        annotation.text_color = Some(TextColor::Green);
        paint(&mut group, &annotation);
        assert_eq!(group.color, Some(AnnotationColor::Blue), "{kind:?}");
        assert_eq!(group.text_color, Some(AnnotationColor::Green), "{kind:?}");
        let sheet = one(vec![group]);
        let svg = svg::write(&sheet);
        let own = svg_group(&svg, "A5");
        assert!(own.contains(r##"stroke="#0000ff""##), "{kind:?}: {own}");
        assert!(
            own.contains(r##" fill="#00ff00">Plate</text>"##),
            "{kind:?}: {own}"
        );
        let drawing = dxf::drawing(&sheet);
        let texts = text_layers(&drawing);
        assert!(!texts.is_empty());
        assert!(
            texts
                .iter()
                .all(|(_, l)| *l == format!("{category}_GREEN_TEXT")),
            "{kind:?}: {texts:?}"
        );
        assert!(
            drawing
                .entities
                .iter()
                .any(|e| e.layer.starts_with(&format!("{category}_BLUE_"))),
            "{kind:?}: its grid"
        );
        // Set back: the sheet's ink.
        let mut group = sheet.groups[0].clone();
        paint(&mut group, &ViewAnnotation::new(5, kind, Vec::new()));
        assert_eq!((group.color, group.text_color), (None, None));
    }
}

#[test]
fn a_text_a_finish_symbol_and_a_table_on_the_sheet_take_their_colors() {
    // A text: its letters in its color.
    let mut text = SheetNote::text(3, "GENERAL NOTE", [20.0, 30.0]);
    text.color = Some(AnnotationColor::Magenta);
    text.check().unwrap();
    let group = lay_out_note(&text, 3.5).group;
    assert_eq!(group.class, "note");
    assert_eq!(group.text_color, Some(AnnotationColor::Magenta));
    let drawing = dxf::drawing(&one(vec![group]));
    assert_eq!(
        text_layers(&drawing),
        [("GENERAL NOTE".to_owned(), "NOTE_MAGENTA_TEXT".to_owned())]
    );
    // A surface finish symbol: red lines, its requirement black.
    let mut finish = SheetNote::text(4, "", [60.0, 30.0]);
    finish.finish = Some(SurfaceFinish {
        text: Some("Ra 6.3".to_owned()),
        ..SurfaceFinish::default()
    });
    finish.color = Some(AnnotationColor::Red);
    finish.text_color = Some(TextColor::Auto);
    finish.check().unwrap();
    let group = lay_out_note(&finish, 3.5).group;
    assert_eq!(group.class, "surface-finish");
    assert_eq!(
        (group.color, group.text_color),
        (Some(AnnotationColor::Red), None)
    );
    let drawing = dxf::drawing(&one(vec![group]));
    assert!(
        drawing
            .entities
            .iter()
            .any(|e| e.layer.starts_with("SURFACE_FINISH_RED_")),
        "{:?}",
        drawing.layers
    );
    assert!(text_layers(&drawing).iter().all(|(_, l)| l == "TEXT"));
    // A custom table: a cyan grid, gray cells.
    let mut table = SheetNote::text(5, "", [100.0, 100.0]);
    let mut cells = CustomTable::default();
    cells.rows[0].cells[0].text = "LENGTH".to_owned();
    table.table = Some(cells);
    table.color = Some(AnnotationColor::Cyan);
    table.text_color = Some(TextColor::Gray);
    table.check().unwrap();
    let group = lay_out_note(&table, 3.5).group;
    assert_eq!(group.class, "custom-table");
    let sheet = one(vec![group]);
    let svg = svg::write(&sheet);
    let own = svg_group(&svg, "A5");
    assert!(own.contains(r##"stroke="#00ffff""##), "{own}");
    assert!(own.contains(r##" fill="#808080">LENGTH</text>"##), "{own}");
    let drawing = dxf::drawing(&sheet);
    assert_eq!(
        text_layers(&drawing),
        [("LENGTH".to_owned(), "CUSTOM_TABLE_GRAY_TEXT".to_owned())]
    );
    assert_eq!(
        drawing.layer("CUSTOM_TABLE_GRAY_TEXT").map(|l| l.color),
        Some(8)
    );
    assert!(drawing.layer("CUSTOM_TABLE_CYAN_THIN").is_some());
    // Auto and Same as Color: as before, no layer of its own.
    let plain = lay_out_note(&SheetNote::text(3, "GENERAL NOTE", [20.0, 30.0]), 3.5).group;
    assert_eq!((plain.color, plain.text_color), (None, None));
    let drawing = dxf::drawing(&one(vec![plain]));
    assert_eq!(
        text_layers(&drawing),
        [("GENERAL NOTE".to_owned(), "TEXT".to_owned())]
    );
    // Files written before read the same: no color, Same as Color.
    let old: SheetNote =
        serde_json::from_value(serde_json::json!({"id": 3, "text": "A", "at": [1, 2]})).unwrap();
    assert_eq!((old.color, old.text_color), (None, None));
    let json = serde_json::to_value(&old).unwrap();
    assert!(json.get("color").is_none() && json.get("text_color").is_none());
    let json = serde_json::to_value(&table).unwrap();
    assert_eq!(json["color"], "cyan");
    assert_eq!(json["text_color"], "gray");
    assert_eq!(serde_json::to_value(TextColor::Auto).unwrap(), "auto");
}
