// SPDX-License-Identifier: MIT
//! A drawing's Decimal Separator (mitcad#4118) on the mock kernel: the
//! `edit_drawing` command's `decimal_separator` and the `drawing` query's;
//! with Comma a 12.5 mm length with a ±0.05 tolerance reads `12,5 ±0,05`,
//! a parts list's mass, the title block's mass, scale and parameter values
//! and a note's filled parameter take a comma, on the sheet and in the PDF,
//! SVG and DXF; text typed into a note or a text property stays as typed;
//! undo, redo and the design file keep the setting; a drawing saved before
//! reads with a point.

use serde_json::{Value, json};

use mitcad_dxf::Geometry;

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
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
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Bracket"}),
    )
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    drawing(doc)["sheets"][0].clone()
}

/// The texts drawn on the first sheet.
fn texts(doc: &Document<MockKernel>) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// The first sheet's annotation entry of this id.
fn entry(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A title block field's text, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let s = sheet(doc);
    s["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {}", s["title_fields"]))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn separator(doc: &mut Document<MockKernel>, separator: &str) {
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": separator}),
    );
}

fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The drawing exported as PDF, SVG and DXF: the PDF's bytes, the SVG's
/// text and the DXF's texts.
fn exported(doc: &mut Document<MockKernel>, folder: &str) -> (Vec<u8>, String, Vec<String>) {
    let dir = own_folder(folder);
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.pdf", "sheet.svg", "sheet.dxf"] {
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(name), "title": "Bracket"}),
        );
    }
    let pdf = std::fs::read(path("sheet.pdf")).unwrap();
    let svg = std::fs::read_to_string(path("sheet.svg")).unwrap();
    let dxf = mitcad_dxf::read_file(path("sheet.dxf"))
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    (pdf, svg, dxf)
}

fn has(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// A 12.5 x 30 x 20 mm block (F2.b0) whose front's upright sides the
/// kernel lists, and a drawing (A3, no template) with its front view at
/// 1:1 and a linear dimension of the 12.5 mm between them with a ±0.05
/// tolerance (annotation 1).
fn dimensioned() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 12.5, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 2, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 0.0],
                end: [0.0, 0.0, 20.0],
            },
        );
        curves.insert(
            names[1].clone(),
            CurveGeometry::Line {
                start: [12.5, 0.0, 0.0],
                end: [12.5, 0.0, 20.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}],
               "tolerance": {"type": "symmetric", "value": 0.05}}),
    );
    assert_eq!(added["annotation"], 1);
    doc
}

#[test]
fn a_dimension_and_its_tolerance_take_the_drawings_separator() {
    let mut doc = dimensioned();
    // A point at first, as every drawing made before: the file leaves the
    // setting out.
    assert_eq!(drawing(&doc)["decimal_separator"], "point");
    assert_eq!(entry(&doc, 1)["label"], "12.5 ±0.05");
    assert!(!doc.to_json().contains("decimal_separator"));

    // Comma: the value and its tolerance, in one undo step.
    separator(&mut doc, "comma");
    assert_eq!(drawing(&doc)["decimal_separator"], "comma");
    assert_eq!(entry(&doc, 1)["label"], "12,5 ±0,05");
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "12,5 ±0,05"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t.contains("12.5")), "{drawn:?}");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Edit Drawing1"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawing(&doc)["decimal_separator"], "point");
    assert_eq!(entry(&doc, 1)["label"], "12.5 ±0.05");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(entry(&doc, 1)["label"], "12,5 ±0,05");

    // Deviations: both with a comma.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "tolerance": {"type": "deviations", "upper": 0.1, "lower": -0.05}}),
    );
    assert_eq!(entry(&doc, 1)["label"], "12,5 +0,10/-0,05");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entry(&doc, 1)["label"], "12,5 ±0,05");

    // Kept in the design file and read back.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(
        file.to_string().contains(r#""decimal_separator":"comma""#),
        "the file keeps the setting"
    );
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    assert_eq!(drawing(&reopened)["decimal_separator"], "comma");

    // Another separator is refused, and nothing changes.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": "space"}),
    );
    assert!(error.contains("space"), "{error}");
    assert_eq!(drawing(&doc)["decimal_separator"], "comma");

    // The PDF, the SVG and the DXF write it as the sheet does.
    let (pdf, svg, dxf) = exported(&mut doc, "decimal-separator-dimension");
    assert!(has(&pdf, b"(12,5 \xb10,05)"), "the PDF's 12,5 ±0,05");
    assert!(svg.contains(">12,5 ±0,05<"), "the SVG's 12,5 ±0,05");
    assert!(
        dxf.iter().any(|t| t == "12,5 ±0,05"),
        "the DXF's 12,5 ±0,05: {dxf:?}"
    );

    // Point again: as before.
    separator(&mut doc, "point");
    assert_eq!(entry(&doc, 1)["label"], "12.5 ±0.05");
}

/// A design with one component, Plate (a 40 × 30 × 5 mm block, its stored
/// mass 1.25 kg), the parameter Gap (2.5 mm), the design's stored mass
/// (2.5 kg) and a text property typed with a point; a drawing of it on the
/// ISO template with a top view at 1:2.5, a parts list of the item, the
/// name, the quantity and the mass, a text on the sheet with Gap's value
/// and words typed with a point (annotation 2), and its TITLE field with
/// Gap's value and the text property.
fn listed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Gap", "expression": "2.5 mm"},
            {"cmd": "set_property", "owner": "Plate", "set": "Physical", "key": "Mass",
             "type": "mass", "value": 1.25},
            {"cmd": "set_property", "owner": "C0", "set": "Physical", "key": "Mass",
             "type": "mass", "value": 2.5},
            {"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Customer",
             "value": "1.23456"},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:2.5"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280], "table": {"columns": ["item", "name", "quantity", "Mass"]}}),
    );
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [30, 60],
               "text": "GAP {param:Gap} TYPED 1.5"}),
    );
    assert_eq!(note["annotation"], 2, "{note}");
    let mut layout = sheet(&doc)["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!("G={param:Gap} C={Customer}");
        }
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
    doc
}

#[test]
fn tables_the_title_block_and_filled_values_take_it_typed_text_stays() {
    let mut doc = listed();
    // A point, as before.
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "1.25 kg"), "{drawn:?}");
    assert_eq!(field(&doc, "MASS"), "2.5 kg");
    assert_eq!(field(&doc, "SCALE"), "1:2.5");
    assert_eq!(field(&doc, "TITLE"), "G=2.5 mm C=1.23456");
    assert_eq!(entry(&doc, 2)["label"], "GAP 2.5 mm TYPED 1.5");

    separator(&mut doc, "comma");
    // The parts list's mass.
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "1,25 kg"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "1.25 kg"), "{drawn:?}");
    // The title block's mass, scale and parameter value; the text property
    // as typed.
    assert_eq!(field(&doc, "MASS"), "2,5 kg");
    assert_eq!(field(&doc, "SCALE"), "1:2,5");
    assert_eq!(field(&doc, "TITLE"), "G=2,5 mm C=1.23456");
    // The text's parameter value; its typed words as typed, and its entry
    // keeps the text as written.
    let text = entry(&doc, 2);
    assert_eq!(text["label"], "GAP 2,5 mm TYPED 1.5", "{text}");
    assert_eq!(text["text"], "GAP {param:Gap} TYPED 1.5");
    assert!(
        drawn.iter().any(|t| t == "GAP 2,5 mm TYPED 1.5"),
        "{drawn:?}"
    );

    // The PDF, the SVG and the DXF as the sheet.
    let (pdf, svg, dxf) = exported(&mut doc, "decimal-separator-tables");
    for expected in [
        "1,25 kg",
        "2,5 kg",
        "G=2,5 mm C=1.23456",
        "GAP 2,5 mm TYPED 1.5",
    ] {
        assert!(
            has(&pdf, format!("({expected})").as_bytes()),
            "the PDF's {expected}"
        );
        assert!(
            svg.contains(&format!(">{expected}<")),
            "the SVG's {expected}"
        );
        assert!(
            dxf.iter().any(|t| t == expected),
            "the DXF's {expected}: {dxf:?}"
        );
    }

    // Point again: the texts of before.
    separator(&mut doc, "point");
    assert!(texts(&doc).iter().any(|t| t == "1.25 kg"));
    assert_eq!(field(&doc, "MASS"), "2.5 kg");
    assert_eq!(entry(&doc, 2)["label"], "GAP 2.5 mm TYPED 1.5");
    // The values themselves do not change: the parameters keep a point.
    let parameters = doc.parameters();
    let gap = parameters.get(parameters.find("Gap").unwrap()).unwrap();
    assert!((gap.value_in_unit() - 2.5).abs() < 1e-12);
}

/// A detail's default label in the `drawing` query's view and in the
/// `drawings` query's row is the one the sheet draws (mitcad#7074).
#[test]
fn a_details_label_is_listed_as_the_sheet_draws_it() {
    let mut doc = listed();
    doc.kernel().cuts_sections.set(true);
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [150, 150], "radius": 6, "at": [250, 220], "scale": "2.5:1"}),
    )["view"]
        .clone();
    for (chosen, expected) in [("point", "DETAIL A (2.5:1)"), ("comma", "DETAIL A (2,5:1)")] {
        separator(&mut doc, chosen);
        let drawn = texts(&doc);
        assert!(drawn.iter().any(|t| t == expected), "{drawn:?}");
        let on_sheet = sheet(&doc);
        let view = on_sheet["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == detail)
            .unwrap();
        assert_eq!(view["label"], expected);
        let listed = query(&doc, json!({"query": "drawings"}));
        let row = listed[0]["sheets"][0]["contents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["view"] == detail)
            .unwrap();
        assert_eq!(row["label"], expected);
    }
    // A label of the user's own stays as typed.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "label": "BOSS 1.5"}),
    );
    assert_eq!(sheet(&doc)["views"][1]["label"], "BOSS 1.5");
}
