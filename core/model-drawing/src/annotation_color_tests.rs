// SPDX-License-Identifier: MIT
//! A drawing annotation's own color (mitcad#3188): a dimension, a hole
//! callout, a center mark and a centerline carry it into their group, the
//! whole of it; the SVG and the PDF paint their lines, arrows and texts in
//! it, the DXF and the DWG put them on layers of their own in its color
//! index (the entities by layer); Auto writes the sheet as before.

use mitcad_dwg::objects::{Color, Kind};
use mitcad_dxf::Drawing;

use crate::annotate::{
    Along, AnnotationColor, AnnotationType, Frame, Seen, ValueText, ViewAnnotation, lay_out,
};
use crate::clip::ViewMap;
use crate::compose::Bounds;
use crate::sheet::{Group, Item, Pen, Sheet};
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
    // What takes none is refused a color, in words.
    for kind in [
        AnnotationType::Note,
        AnnotationType::Datum,
        AnnotationType::HoleTable,
        AnnotationType::EdgeExtension,
    ] {
        assert!(!kind.takes_color(), "{kind:?}");
        let mut annotation = ViewAnnotation::new(1, kind, Vec::new());
        annotation.color = red;
        let error = annotation.check().unwrap_err();
        assert!(
            error.contains("has a color of its own"),
            "{kind:?}: {error}"
        );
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
