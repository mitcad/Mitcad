// SPDX-License-Identifier: MIT
//! Fractional inches on drawings (mitcad#5022, GitHub #1675) on the mock
//! kernel: a drawing's Length Display and Fraction Precision
//! (`edit_drawing`), kept in the design file and left out of drawings made
//! before; a 122.5 in length on an inch sheet written `122 1/2"` and
//! `10' 2 1/2"` on the sheet and in the PDF, DXF and DWG; a dimension's own
//! unit and its alternate units; and architectural scales, `3/4" = 1'`
//! chosen and `5/8" = 1'` typed, written so in the view's panel, a
//! detail's label and the title block, a ratio chosen after them written
//! as a ratio.

use serde_json::{Value, json};

use mitcad_dxf::{Drawing, Geometry};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The reported length, 122.5 inches, in millimetres.
const LENGTH: f64 = 3111.5;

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
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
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
fn label(doc: &Document<MockKernel>, id: u64) -> String {
    let entry = sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"));
    entry["label"]
        .as_str()
        .unwrap_or_else(|| panic!("annotation {id} has no label: {entry}"))
        .to_owned()
}

/// The first sheet's view of this id, as the `drawing` query lists it.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The design file written without spaces (the file itself is
/// pretty-printed), for looking up a `"key":value` pair in it.
fn compact(file: &str) -> String {
    serde_json::from_str::<Value>(file).unwrap().to_string()
}

fn edit_drawing(doc: &mut Document<MockKernel>, edit: Value) {
    let mut c = json!({"cmd": "edit_drawing", "drawing": "D1"});
    for (key, value) in edit.as_object().unwrap() {
        c[key] = value.clone();
    }
    command(doc, c);
}

fn edit_format(doc: &mut Document<MockKernel>, format: Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1, "format": format}),
    );
}

/// A folder of a test's own beside the test program in the build tree,
/// not in the system's temporary folder.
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

fn texts_of(drawing: &Drawing) -> Vec<String> {
    drawing
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect()
}

/// Whether the drawing's PDF, DXF and DWG each write this text as one
/// text of its own.
fn exported_writes(doc: &mut Document<MockKernel>, folder: &str, text: &str) -> [bool; 3] {
    let dir = own_folder(folder);
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.pdf", "sheet.dxf", "sheet.dwg"] {
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(name)}),
        );
    }
    let pdf = std::fs::read(path("sheet.pdf")).unwrap();
    let dxf = texts_of(&mitcad_dxf::read_file(path("sheet.dxf")).unwrap());
    let dwg_bytes = std::fs::read(path("sheet.dwg")).unwrap();
    let dwg = texts_of(&mitcad_dwg::flat::drawing(
        &mitcad_dwg::read(&dwg_bytes).unwrap(),
    ));
    let in_pdf = format!("({text})").into_bytes();
    [
        pdf.windows(in_pdf.len()).any(|w| w == in_pdf.as_slice()),
        dxf.iter().any(|t| t == text),
        dwg.iter().any(|t| t == text),
    ]
}

/// A 122.5 in x 30 x 20 mm block (F2.b0) whose front's upright sides the
/// kernel lists, and a drawing (A3, no template) in inches with its front
/// view at `scale` and a linear dimension of the 122.5 in between them
/// (annotation 1).
fn dimensioned(scale: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": LENGTH, "height": 30},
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
                start: [LENGTH, 0.0, 0.0],
                end: [LENGTH, 0.0, 20.0],
            },
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "units": "in"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 150], "scale": scale}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}]}),
    );
    assert_eq!(added["annotation"], 1);
    doc
}

#[test]
fn an_inch_drawing_writes_its_lengths_as_fractions_in_every_file() {
    let mut doc = dimensioned("1:20");
    // Decimals at first, as every drawing made before: the file leaves the
    // settings out.
    assert_eq!(drawing(&doc)["length_display"], "decimal");
    assert_eq!(drawing(&doc)["fraction_precision"], 64);
    assert_eq!(label(&doc, 1), "122.5 in");
    let before = doc.to_json();
    assert!(
        !before.contains("length_display"),
        "nothing new in the file"
    );
    assert!(!before.contains("fraction_precision"));

    // Fractional Inches: on the sheet and in the PDF, DXF and DWG.
    edit_drawing(&mut doc, json!({"length_display": "fractional_inches"}));
    assert_eq!(drawing(&doc)["length_display"], "fractional_inches");
    assert_eq!(label(&doc, 1), "122 1/2\"");
    assert!(texts(&doc).iter().any(|t| t == "122 1/2\""));
    assert_eq!(
        exported_writes(&mut doc, "fractional-inches", "122 1/2\""),
        [true; 3]
    );

    // Feet and Fractional Inches, the same way.
    edit_drawing(&mut doc, json!({"length_display": "feet_inches"}));
    assert_eq!(label(&doc, 1), "10' 2 1/2\"");
    assert_eq!(
        exported_writes(&mut doc, "feet-inches", "10' 2 1/2\""),
        [true; 3]
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Edit Drawing1"
    );

    // Fraction Precision: kept, and one not offered refused in words.
    edit_drawing(&mut doc, json!({"fraction_precision": 16}));
    assert_eq!(drawing(&doc)["fraction_precision"], 16);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "fraction_precision": 10}),
    );
    assert!(error.contains("fraction precision"), "{error}");
    assert_eq!(drawing(&doc)["fraction_precision"], 16);

    // Kept in the design file and read back.
    let saved = doc.to_json();
    assert!(compact(&saved).contains(r#""length_display":"feet_inches""#));
    assert!(compact(&saved).contains(r#""fraction_precision":16"#));
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    // The reopened drawing has its settings back (its dimension is not
    // measured again: the reopened mock kernel has no edge geometry).
    assert_eq!(drawing(&reopened)["length_display"], "feet_inches");
    assert_eq!(drawing(&reopened)["fraction_precision"], 16);

    // Undone, as it was.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(label(&doc, 1), "122.5 in");
    assert!(!doc.to_json().contains("length_display"));

    // A millimetre sheet stays decimal whatever the drawing's display.
    edit_drawing(&mut doc, json!({"length_display": "fractional_inches"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "units": "mm"}),
    );
    assert_eq!(label(&doc, 1), "3111.5");
}

#[test]
fn a_dimensions_own_unit_and_alternate_units() {
    let mut doc = dimensioned("1:20");
    edit_drawing(
        &mut doc,
        json!({"length_display": "fractional_inches", "fraction_precision": 2}),
    );
    assert_eq!(label(&doc, 1), "122 1/2\"");
    // Its own unit: millimetres without their unit, as ISO writes them.
    edit_format(&mut doc, json!({"length_display": "mm"}));
    assert_eq!(label(&doc, 1), "3111.5");
    // With alternate units: both values, each with its unit.
    edit_format(&mut doc, json!({"alternate_units": "fractional_inches"}));
    assert_eq!(label(&doc, 1), "3111.5 mm / 122 1/2\"");
    edit_format(&mut doc, json!({"alternate_units": "in"}));
    assert_eq!(label(&doc, 1), "3111.5 mm / 122.5 in");
    assert!(texts(&doc).iter().any(|t| t == "3111.5 mm / 122.5 in"));
    // Kept by name in the file.
    let saved = compact(&doc.to_json());
    assert!(
        saved.contains(r#""length_display":"mm""#),
        "its own display"
    );
    assert!(
        saved.contains(r#""alternate_units":"in""#),
        "its alternate units"
    );
    // Back to the drawing's, alternate units off.
    edit_format(
        &mut doc,
        json!({"length_display": null, "alternate_units": null}),
    );
    assert_eq!(label(&doc, 1), "122 1/2\"");
    // What a dimension cannot take is refused in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "format": {"alternate_units": "decimal"}}),
    );
    assert!(error.contains("alternate units"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "format": {"fraction_precision": 3}}),
    );
    assert!(error.contains("fraction precision"), "{error}");
}

#[test]
fn architectural_scales_keep_their_notation() {
    // Chosen: 3/4" = 1' is 1:16, written as chosen.
    let mut doc = dimensioned("3/4\" = 1'-0\"");
    let base = view(&doc, 1);
    assert!((base["scale"].as_f64().unwrap() - 1.0 / 16.0).abs() < 1e-12);
    assert_eq!(base["scale_text"], "3/4\" = 1'-0\"");
    assert_eq!(sheet(&doc)["scale"], "3/4\" = 1'-0\"");
    assert!(
        texts(&doc).iter().any(|t| t == "3/4\" = 1'-0\""),
        "the title block's SCALE: {:?}",
        texts(&doc)
    );
    // Typed: 5/8" = 1' is 1:19.2.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "5/8\" = 1'"}),
    );
    let base = view(&doc, 1);
    assert!((base["scale"].as_f64().unwrap() - 1.0 / 19.2).abs() < 1e-12);
    assert_eq!(base["scale_text"], "5/8\" = 1'-0\"");
    // A projected view after it, and a detail at its own scale.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "below"}),
    );
    assert_eq!(view(&doc, 2)["scale_text"], "5/8\" = 1'-0\"");
    assert_eq!(view(&doc, 2)["automatic_scale"], "5/8\" = 1'-0\"");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [110, 150], "radius": 15, "at": [300, 200], "scale": "3\" = 1'"}),
    );
    let detail = view(&doc, 3);
    assert_eq!(detail["scale_text"], "3\" = 1'-0\"");
    let detail_label = detail["label"].as_str().unwrap_or_default().to_owned();
    assert!(
        detail_label.starts_with("DETAIL ") && detail_label.ends_with(" (3\" = 1'-0\")"),
        "the detail's label: {detail_label}"
    );
    // Kept in the file.
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(view(&reopened, 1)["scale_text"], "5/8\" = 1'-0\"");
    // A ratio chosen after it is written as a ratio.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "1:20"}),
    );
    assert_eq!(view(&doc, 1)["scale_text"], "1:20");
    assert_eq!(sheet(&doc)["scale"], "1:20");
    // Anything else is refused in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "3/4 = 1"}),
    );
    assert!(error.contains("architectural scale"), "{error}");
}

/// The notation parsed: fractions, mixed numbers and decimals of inches,
/// with or without the inch mark of nothing after the feet; anything else
/// is no architectural scale.
#[test]
fn architectural_scales_are_read_with_their_fractions() {
    use mitcad_model_drawing::{ARCHITECTURAL_SCALES, parse_architectural_scale, parse_scale};
    let read = |text: &str| parse_architectural_scale(text).unwrap();
    let (scale, text) = read("3/4\" = 1'");
    assert!((scale - 1.0 / 16.0).abs() < 1e-15);
    assert_eq!(text, "3/4\" = 1'-0\"");
    assert_eq!(read("5/8\"=1'-0\"").1, "5/8\" = 1'-0\"");
    assert!((read("5/8\" = 1'").0 - 1.0 / 19.2).abs() < 1e-15);
    assert_eq!(read("1 1/2\" = 1' 0\"").1, "1 1/2\" = 1'-0\"");
    assert_eq!(read("1-1/2\" = 1'").1, "1 1/2\" = 1'-0\"");
    assert_eq!(read("0.75\" = 1'").1, "3/4\" = 1'-0\"");
    assert_eq!(read("2/4\" = 1'0\"").1, "1/2\" = 1'-0\"");
    let (scale, text) = read("1\" = 10'");
    assert!((scale - 1.0 / 120.0).abs() < 1e-15);
    assert_eq!(text, "1\" = 10'-0\"");
    assert_eq!(read("0.1\" = 1'").1, "0.1\" = 1'-0\"");
    for scale in ARCHITECTURAL_SCALES {
        assert_eq!(read(scale).1, scale, "each offered scale reads as itself");
    }
    for not in [
        "3/4 = 1",
        "3/4\" = 1",
        "-3/4\" = 1'",
        "0\" = 1'",
        "3/4\" = 0'",
        "1:2",
        "x\" = 1'",
    ] {
        assert!(parse_architectural_scale(not).is_none(), "{not}");
    }
    // A ratio as before, an architectural scale as its ratio.
    assert_eq!(parse_scale("1:2"), Some(0.5));
    assert!((parse_scale("3\" = 1'").unwrap() - 0.25).abs() < 1e-15);
}
