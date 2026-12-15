// SPDX-License-Identifier: MIT
//! A drawing's Line Widths (mitcad#4683) on the mock kernel: ISO 128 by
//! default (0.18, 0.35, 0.7 mm, the widths drawn before), ASME Y14.2 (0.3,
//! 0.6, 1.2 mm) and Custom's own widths, for every pen of a width class on
//! the sheet (the drawing query's `pens`) and in the SVG (and so print),
//! PDF, DXF and DWG exports; hatching and the frame keep theirs; Standard
//! leaves them alone; refusals in words; one undo step; kept in the file.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::def::{DrawingDefaults, LineWidthSet};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn drawing(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))
}

/// The width of a pen of the sheet's table (`pens`), mm.
fn width(doc: &Document<MockKernel>, pen: &str) -> f64 {
    let pens = drawing(doc)["sheets"][0]["pens"].clone();
    pens[pen]["width"]
        .as_f64()
        .unwrap_or_else(|| panic!("no pen {pen}: {pens}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The widths of the narrow, wide and extra wide pens and of their
/// patterned forms, as the sheet's table gives them.
fn classes(doc: &Document<MockKernel>) -> [f64; 3] {
    let thin = width(doc, "thin");
    let thick = width(doc, "thick");
    let extra = width(doc, "extra_thick");
    for pen in ["hidden", "chain", "phantom"] {
        assert!(near(width(doc, pen), thin), "{pen}");
    }
    for pen in ["dashed_thick", "chain_thick", "phantom_thick"] {
        assert!(near(width(doc, pen), thick), "{pen}");
    }
    for pen in [
        "dashed_extra_thick",
        "chain_extra_thick",
        "phantom_extra_thick",
    ] {
        assert!(near(width(doc, pen), extra), "{pen}");
    }
    // Hatching and the frame keep theirs whatever the set.
    assert!(near(width(doc, "hatch"), 0.13));
    assert!(near(width(doc, "frame"), 0.5));
    [thin, thick, extra]
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| near(*x, y))
}

/// A 40 x 30 x 20 block (F2.b0) and a drawing with its front view at 1:1.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
        ]),
    );
    doc
}

fn edit(doc: &mut Document<MockKernel>, fields: Value) {
    let mut c = json!({"cmd": "edit_drawing", "drawing": "D1"});
    for (k, v) in fields.as_object().unwrap() {
        c[k] = v.clone();
    }
    command(doc, c);
}

#[test]
fn line_widths_are_iso_128_until_chosen_and_standard_leaves_them() {
    let mut doc = block();
    // A drawing made before, or new: ISO 128's, as drawn before.
    let answer = drawing(&doc);
    assert_eq!(answer["line_widths"], "iso_128", "{answer}");
    assert!(answer["thick_width"].is_null(), "{answer}");
    assert_eq!(answer["widths"], json!([0.18, 0.35, 0.7]), "{answer}");
    assert!(same(classes(&doc), [0.18, 0.35, 0.7]));
    // ASME dimensions alone change no line.
    edit(&mut doc, json!({"standard": "asme"}));
    assert!(same(classes(&doc), [0.18, 0.35, 0.7]));
    // Left out of the file while ISO 128.
    let saved = serde_json::to_value(DrawingDefaults::default()).unwrap();
    assert!(saved.get("line_widths").is_none(), "{saved}");
}

#[test]
fn asme_y14_2_and_custom_widths_change_every_pen_of_their_class_in_one_undo_step() {
    let mut doc = block();
    edit(&mut doc, json!({"line_widths": "asme_y14_2"}));
    let answer = drawing(&doc);
    assert_eq!(answer["line_widths"], "asme_y14_2", "{answer}");
    assert_eq!(answer["widths"], json!([0.3, 0.6, 1.2]), "{answer}");
    assert!(same(classes(&doc), [0.3, 0.6, 1.2]));
    // One undo step back to ISO 128.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(same(classes(&doc), [0.18, 0.35, 0.7]));
    // Custom: its widths in one edit, one undo step; a width left out is
    // ISO 128's.
    edit(
        &mut doc,
        json!({"line_widths": "custom", "thin_width": 0.25, "thick_width": 0.5}),
    );
    assert!(same(classes(&doc), [0.25, 0.5, 0.7]));
    edit(&mut doc, json!({"extra_thick_width": 1.0}));
    assert!(same(classes(&doc), [0.25, 0.5, 1.0]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(same(classes(&doc), [0.25, 0.5, 0.7]));
    // Kept while another set is chosen, used again by Custom.
    edit(&mut doc, json!({"line_widths": "iso_128"}));
    assert!(same(classes(&doc), [0.18, 0.35, 0.7]));
    assert_eq!(drawing(&doc)["thick_width"], 0.5);
    edit(
        &mut doc,
        json!({"line_widths": "custom", "thick_width": null}),
    );
    assert!(same(classes(&doc), [0.25, 0.35, 0.7]));
    // Outside 0.05 to 2 mm, or a set not known: refused in words, nothing
    // changed.
    for wrong in [json!(0.01), json!(2.5), json!(-1.0)] {
        let why = refused(
            &mut doc,
            json!({"cmd": "edit_drawing", "drawing": "D1", "thin_width": wrong}),
        );
        assert!(why.contains("a line's width is 0.05 to 2 mm"), "{why}");
    }
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "line_widths": "asme"}),
    );
    assert!(why.contains("asme"), "{why}");
    assert!(same(classes(&doc), [0.25, 0.35, 0.7]));
    // Kept in the file as the set and the widths given.
    let saved = serde_json::to_value(DrawingDefaults {
        line_widths: LineWidthSet::Custom,
        thin_width: Some(0.25),
        ..DrawingDefaults::default()
    })
    .unwrap();
    assert_eq!(saved["line_widths"], "custom", "{saved}");
    assert_eq!(saved["thin_width"], 0.25, "{saved}");
    let read: DrawingDefaults = serde_json::from_value(saved).unwrap();
    assert_eq!(read.line_widths(), [0.25, 0.35, 0.7]);
    let asme: DrawingDefaults =
        serde_json::from_value(json!({"line_widths": "asme_y14_2"})).unwrap();
    assert_eq!(asme.line_widths(), [0.3, 0.6, 1.2]);
}

#[test]
fn the_exports_write_the_drawings_line_widths() {
    let mut doc = block();
    edit(&mut doc, json!({"line_widths": "asme_y14_2"}));
    let dir = mitcad_model::testing::unique_temp_dir("drawing-line-widths");
    let svg = dir.join("widths.svg");
    let pdf = dir.join("widths.pdf");
    let dxf = dir.join("widths.dxf");
    let dwg = dir.join("widths.dwg");
    for path in [&svg, &pdf, &dxf, &dwg] {
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
    }
    // SVG (and so print): the visible edges 0.6 mm wide, the frame 0.5,
    // nothing at ISO 128's wide 0.35.
    let text = std::fs::read_to_string(&svg).unwrap();
    assert!(
        text.contains(r#"stroke-width="0.6""#),
        "no 0.6 mm line in the SVG"
    );
    assert!(
        text.contains(r#"stroke-width="0.5""#),
        "no frame in the SVG"
    );
    assert!(
        !text.contains(r#"stroke-width="0.35""#),
        "a 0.35 mm line in the SVG"
    );
    let bytes = std::fs::read(&pdf).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("0.6 w"), "no 0.6 mm pen in the PDF");
    assert!(!text.contains("0.35 w"), "a 0.35 mm pen in the PDF");
    // DXF: the layers' line weights, hundredths of a millimetre.
    let text = std::fs::read_to_string(&dxf).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    // The group-code pairs, then each LAYER record's.
    let pairs: Vec<(i32, String)> = lines
        .chunks(2)
        .filter_map(|pair| {
            let code = pair.first()?.trim().parse().ok()?;
            Some((code, pair.get(1)?.trim().to_owned()))
        })
        .collect();
    let mut layers: Vec<&[(i32, String)]> = Vec::new();
    for (i, pair) in pairs.iter().enumerate() {
        if pair.0 == 0 && pair.1 == "LAYER" {
            let end = pairs[i + 1..]
                .iter()
                .position(|p| p.0 == 0)
                .map_or(pairs.len(), |e| i + 1 + e);
            layers.push(&pairs[i + 1..end]);
        }
    }
    let weight_of = |layer: &str| -> Option<String> {
        let record = layers
            .iter()
            .find(|r| r.iter().any(|p| p.0 == 2 && p.1 == layer))?;
        record.iter().find(|p| p.0 == 370).map(|p| p.1.clone())
    };
    assert_eq!(weight_of("VISIBLE").as_deref(), Some("60"));
    assert_eq!(weight_of("THIN").as_deref(), Some("30"));
    assert_eq!(weight_of("EXTRA_THICK").as_deref(), Some("120"));
    assert_eq!(weight_of("HATCH").as_deref(), Some("13"));
    // DWG: written from the same layers.
    assert!(std::fs::metadata(&dwg).unwrap().len() > 0);
}
