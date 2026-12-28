// SPDX-License-Identifier: MIT
//! Cut sheets in one system with Nest Parts (mitcad#7222), through the JSON
//! api on the mock kernel, whose sheet Faces' Flat Patterns are their
//! rectangles: the kerf from each part's Sheet Rules, a cut sheet's own, two
//! rules on one sheet, rules without a kerf and a body without rules, a
//! sheet saved before; parts that go on to further sheets, one larger than
//! the sheet, an offcut; the lengths as expressions of parameters changed,
//! renamed and deleted, saved and read again; what makes the layout out of
//! date; Cancel. The packing itself: `core/model-drawing/src/nesting_tests.rs`;
//! a whole job through OCCT, holes too, and the files a sheet saved before
//! writes: `tools/cli/nest-flat-patterns-job-test.py`.

use std::sync::Arc;

use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn assert_near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-6, "{got}, not {want}");
}

/// A component of its own with a sheet Face `w` x `h`, 1 mm thick, whose
/// Sheet Rules have a kerf or none.
fn sheet_part(doc: &mut Document<MockKernel>, name: &str, w: &str, h: f64, kerf: f64) -> String {
    let width = w
        .parse()
        .map_or_else(|_| ValueInput::Name(w.to_owned()), num);
    sheet_part_of(doc, name, kerf, |doc, sketch| {
        let drawn = doc.add_rectangle(sketch, [0.0, 0.0], &width, &num(h));
        json!(drawn.unwrap().region)
    })
}

/// The same of the outline that `draw` draws in a sketch, whose region it
/// gives.
fn sheet_part_of(
    doc: &mut Document<MockKernel>,
    name: &str,
    kerf: f64,
    draw: impl FnOnce(&mut Document<MockKernel>, FeatureUid) -> Value,
) -> String {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    command(doc, json!({"cmd": "create_component", "name": name}));
    let mut rules = json!({"type":"sheet_rules","thickness":1,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    if kerf > 0.0 {
        rules["kerf"] = json!(kerf);
    }
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = draw(doc, sketch);
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    let body = BodyUid::new(doc.add_feature(&def(face), None).unwrap().uid, 0);
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    body.to_string()
}

fn sheet(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "cut_sheet", "drawing": name}))
}

/// A part's box on its sheet: lower left and upper right.
fn boxed(sheet: &Value, id: u64) -> [f64; 4] {
    let part = sheet["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("no part {id}: {sheet}"));
    let b = &part["box"];
    [
        number(&b[0][0]),
        number(&b[0][1]),
        number(&b[1][0]),
        number(&b[1][1]),
    ]
}

/// The kinds of a sheet's notes on its kerf.
fn notes(sheet: &Value) -> Vec<String> {
    sheet["kerf_notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["kind"].as_str().unwrap().to_owned())
        .collect()
}

/// The box of what a cut sheet's DXF file cuts outside: width and height.
fn dxf_outer(doc: &mut Document<MockKernel>, name: &str) -> [f64; 2] {
    let dir = unique_temp_dir("cut-sheet-7222");
    let path = dir.join("sheet.dxf").to_string_lossy().into_owned();
    command(
        doc,
        json!({"cmd": "export_cut_sheet", "drawing": name, "path": path}),
    );
    let drawing = mitcad_dxf::read_file(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let (min, max) = drawing
        .on_layers(&["CUT_OUTER".to_owned()])
        .bounds()
        .unwrap();
    [max.x - min.x, max.y - min.y]
}

fn parameter(doc: &mut Document<MockKernel>, name: &str, value: f64) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "value": value}),
    );
}

#[test]
fn a_part_is_cut_with_the_kerf_of_its_own_rules() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.2);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "bodies": [plate]}),
    );
    let shown = sheet(&doc, "CutSheet1");
    assert_eq!(shown["kerf_from_rules"], true);
    assert_eq!(shown["kerf"], 0.2);
    assert_eq!(notes(&shown), Vec::<String>::new());
    // Its outline 0.1 mm out on every side.
    let [w, h] = dxf_outer(&mut doc, "CutSheet1");
    assert_near(w, 40.2);
    assert_near(h, 20.2);

    // A value of the sheet's own replaces it, and the sheet says so.
    command(
        &mut doc,
        json!({"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "kerf": 1}),
    );
    let shown = sheet(&doc, "CutSheet1");
    assert_eq!(shown["kerf_from_rules"], false);
    assert_eq!(shown["kerf"], 1.0);
    assert_eq!(notes(&shown), ["not_the_rules"]);
    let [w, h] = dxf_outer(&mut doc, "CutSheet1");
    assert_near(w, 41.0);
    assert_near(h, 21.0);

    // The rules' again; the plasma query uses the same one.
    command(
        &mut doc,
        json!({"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "kerf": null}),
    );
    assert_eq!(notes(&sheet(&doc, "CutSheet1")), Vec::<String>::new());
    let cut = query(
        &doc,
        json!({"query": "cut_sheet_cutting", "drawing": "CutSheet1"}),
    );
    assert_eq!(cut["kerf"], 0.2, "{cut}");
    assert_eq!(cut["ready"], true, "{cut}");
}

#[test]
fn parts_with_two_kerfs_are_each_cut_with_their_own() {
    let mut doc = Document::new(MockKernel::default());
    let wide = sheet_part(&mut doc, "Wide", "40", 20.0, 0.2);
    let small = sheet_part(&mut doc, "Small", "30", 10.0, 0.6);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3,
               "width": 200, "height": 100, "bodies": [wide, small]}),
    );
    let shown = sheet(&doc, "CutSheet1");
    assert_eq!(shown["kerf"], Value::Null, "{shown}");
    assert_eq!(shown["parts"][0]["kerf"], 0.2);
    assert_eq!(shown["parts"][1]["kerf"], 0.6);
    assert_eq!(notes(&shown), ["different"]);
    // The spacing is what is left between the two cuts, each a kerf wide
    // beside its part.
    let (a, b) = (boxed(&shown, 1), boxed(&shown, 2));
    assert_near(a[0], 3.2);
    assert_near(b[0] - a[2], 3.0 + 0.2 + 0.6);
    // The program is written with each part's own, and says so.
    let dir = unique_temp_dir("cut-sheet-7222-two");
    let path = dir.join("two.nc").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "post_cut_sheet", "drawing": "CutSheet1", "path": path}),
    );
    let program = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        program.contains("Kerf by component, 0.2 to 0.6 mm"),
        "{program}"
    );
}

#[test]
fn a_missing_kerf_is_said_and_never_taken_from_elsewhere() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.0);
    let block = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 50, "width": 30, "height": 3, "operation": "new_body"}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0";
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "bodies": [plate]}),
    );
    command(&mut doc, json!({"cmd": "add_cut_sheet", "bodies": [block]}));
    for (name, kind) in [("CutSheet1", "not_set"), ("CutSheet2", "no_rules")] {
        let shown = sheet(&doc, name);
        assert_eq!(shown["kerf"], 0.0, "{shown}");
        assert_eq!(notes(&shown), [kind]);
        // No plasma program without one: the torch always takes some.
        let cut = query(&doc, json!({"query": "cut_sheet_cutting", "drawing": name}));
        assert_eq!(cut["ready"], false, "{cut}");
        assert_eq!(
            cut["problems"][0]["message"],
            shown["kerf_notes"][0]["message"]
        );
        // The sheet's own value is enough.
        command(
            &mut doc,
            json!({"cmd": "edit_cut_sheet", "drawing": name, "kerf": 1.5}),
        );
        let shown = sheet(&doc, name);
        assert_eq!(notes(&shown), Vec::<String>::new(), "{shown}");
        let cut = query(&doc, json!({"query": "cut_sheet_cutting", "drawing": name}));
        assert_eq!(cut["ready"], true, "{cut}");
    }
}

#[test]
fn a_sheet_saved_before_keeps_its_kerf_or_none() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.2);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "bodies": [plate], "kerf": 0}),
    );
    // As the files before had it: a number, or nothing.
    for (kerf, outer, kind) in [
        (Some(1.5), 41.5, "not_the_rules"),
        (None, 40.0, "not_the_rules"),
    ] {
        let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
        let mut cut = json!({"width": 600.0, "height": 300.0, "parts": [
            {"id": 1, "body": plate, "place": [100.0, 100.0], "flat": true}]});
        if let Some(kerf) = kerf {
            cut["kerf"] = json!(kerf);
        }
        file["drawings"][0]["cut_sheet"] = cut.clone();
        let mut old = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
        command(&mut old, json!({"cmd": "recompute"}));
        // It is written again as it was read.
        let again: Value = serde_json::from_str(&old.to_json()).unwrap();
        assert_eq!(again["drawings"][0]["cut_sheet"], cut);
        let shown = sheet(&old, "CutSheet1");
        assert_eq!(shown["kerf_from_rules"], false);
        assert_eq!(shown["kerf"], json!(kerf.unwrap_or(0.0)));
        assert_eq!(notes(&shown), [kind]);
        assert_eq!(shown["out_of_date"], json!([]));
        assert_near(dxf_outer(&mut old, "CutSheet1")[0], outer);
    }
}

#[test]
fn parts_that_do_not_fit_go_on_to_further_sheets() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.2);
    let depth = doc.undo_depth();
    let added = command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3,
               "width": 50, "height": 60, "bodies": [{"body": plate, "count": 3}]}),
    );
    // Two on each sheet, the ids unique over them.
    let sheets = added["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 2, "{added}");
    assert_eq!(added["parts"], json!([1, 2, 3]));
    assert_eq!(added["warnings"], json!([]));
    assert_eq!(sheets[0]["name"], "CutSheet1");
    assert_eq!(sheets[1]["name"], "CutSheet2");
    assert_eq!(sheets[0]["parts"], 2);
    assert_eq!(sheets[1]["parts"], 1);
    assert_near(number(&sheets[0]["used"]), 1600.0 / 3000.0);
    assert_near(number(&sheets[1]["used"]), 800.0 / 3000.0);
    for name in ["CutSheet1", "CutSheet2"] {
        let shown = sheet(&doc, name);
        assert_eq!(
            (&shown["width"], &shown["height"]),
            (&json!(50.0), &json!(60.0))
        );
        assert_eq!(shown["warnings"], json!([]));
        assert_eq!(shown["out_of_date"], json!([]));
    }
    // One undo step.
    assert_eq!(doc.undo_depth(), depth + 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));

    // No more sheets than there are.
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3, "sheets": 1,
               "width": 50, "height": 60, "bodies": [{"body": plate, "count": 3}]}),
    );
    assert!(error.contains("need more sheets than there are"), "{error}");
    // One larger than the sheet, in words; nothing is made.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3,
               "width": 35, "height": 35, "bodies": [plate]}),
    );
    assert!(error.contains("larger than the sheet"), "{error}");
    assert_eq!(doc.to_json(), before);

    // A sheet of the design nested again hands its parts on too.
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "width": 50, "height": 60,
               "name": "Steel", "bodies": [{"body": plate, "count": 3}]}),
    );
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_cut_sheet", "drawing": "Steel", "gap": 3}),
    );
    assert_eq!(nested["sheets"][1]["name"], "Steel 2", "{nested}");
    assert_eq!(sheet(&doc, "Steel 2")["parts"][0]["id"], 3);
}

/// An L of 100 x 100 with arms 30 wide drawn in a sketch; its region.
fn l_shape(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> Value {
    let corners = [
        [0.0, 0.0],
        [100.0, 0.0],
        [100.0, 30.0],
        [30.0, 30.0],
        [30.0, 100.0],
        [0.0, 100.0],
    ];
    // Each line from the end point of the one before, the last to the
    // first's start.
    let mut first = Value::Null;
    let mut at = json!(corners[0]);
    for i in 0..6 {
        let end = if i == 5 {
            first.clone()
        } else {
            json!(corners[i + 1])
        };
        let line = command(
            doc,
            json!({"cmd": "sketch.add_line", "sketch": sketch, "start": at, "end": end}),
        )["made"][0]
            .clone();
        let drawn = query(doc, json!({"query": "sketch", "uid": sketch}));
        let entity = drawn["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == line)
            .unwrap_or_else(|| panic!("no {line} in {drawn}"));
        if i == 0 {
            first = entity["start"].clone();
        }
        at = entity["end"].clone();
    }
    query(doc, json!({"query": "profiles", "sketch": sketch}))[0]["region"].clone()
}

#[test]
fn parts_are_nested_by_their_outlines_not_their_boxes() {
    let mut doc = Document::new(MockKernel::default());
    let part = sheet_part_of(&mut doc, "Angle", 0.2, l_shape);
    // Their boxes side by side would need 200 mm each way.
    let added = command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3,
               "width": 150, "height": 150, "bodies": [{"body": part, "count": 2}]}),
    );
    assert_eq!(added["sheets"].as_array().unwrap().len(), 1, "{added}");
    assert_eq!(added["warnings"], json!([]), "{added}");
    let shown = sheet(&doc, "CutSheet1");
    let (a, b) = (boxed(&shown, 1), boxed(&shown, 2));
    assert!(
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3],
        "{shown}"
    );
}

#[test]
fn an_offcut_is_cut_first() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.0);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [500.0, 500.0], &num(60.0), &num(30.0))
        .unwrap()
        .region;
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "gap": 3,
               "width": 200, "height": 100, "offcut": {"sketch": sketch, "region": region},
               "bodies": [{"body": plate, "count": 3}]}),
    );
    let first = sheet(&doc, "CutSheet1");
    assert_near(number(&first["width"]), 60.0);
    assert_near(number(&first["height"]), 30.0);
    assert_eq!(first["parts"].as_array().unwrap().len(), 1, "{first}");
    assert_eq!(first["warnings"], json!([]));
    assert_eq!(first["sheet_size"], json!([200.0, 100.0]));
    let rest = sheet(&doc, "CutSheet2");
    assert_eq!(rest["width"], 200.0);
    assert_eq!(rest["parts"].as_array().unwrap().len(), 2, "{rest}");
    assert!(rest.get("offcut").is_none(), "{rest}");
    // Its contour is drawn on the sheet.
    let drawn = query(&doc, json!({"query": "drawing", "drawing": "CutSheet1"}));
    assert_eq!(drawn["sheets"][0]["groups"][0]["id"], "offcut");
}

#[test]
fn the_lengths_follow_their_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.2);
    parameter(&mut doc, "stock", 200.0);
    parameter(&mut doc, "room", 6.0);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "width": "stock",
               "height": "stock / 2", "gap": "room", "bodies": [{"body": plate, "count": 2}]}),
    );
    let first = sheet(&doc, "CutSheet1");
    assert_eq!(
        (&first["width"], &first["height"]),
        (&json!(200.0), &json!(100.0))
    );
    assert_eq!(
        first["expressions"],
        json!({"width": "stock", "height": "stock / 2", "spacing": "room"})
    );
    let boxes = [boxed(&first, 1), boxed(&first, 2)];

    // Where Used, and a parameter in use is not deleted.
    for name in ["stock", "room"] {
        let uses = query(&doc, json!({"query": "parameter_uses", "name": name}));
        assert_eq!(uses["uses"][0]["text"], "the cut sheet CutSheet1", "{uses}");
        let error = refused(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
        assert!(
            error.contains(&format!(
                "parameter {name} is used by the cut sheet CutSheet1"
            )),
            "{error}"
        );
    }

    // A changed value moves nothing: the layout is out of date.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "stock", "value": 300}),
    );
    let changed = sheet(&doc, "CutSheet1");
    assert_eq!(changed["width"], 300.0);
    assert_eq!([boxed(&changed, 1), boxed(&changed, 2)], boxes);
    assert_eq!(
        changed["out_of_date"].as_array().unwrap().len(),
        1,
        "{changed}"
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "room", "value": 10}),
    );
    let changed = sheet(&doc, "CutSheet1");
    assert_eq!(
        changed["out_of_date"].as_array().unwrap().len(),
        2,
        "{changed}"
    );
    // Nested again with what it has.
    command(
        &mut doc,
        json!({"cmd": "nest_cut_sheet", "drawing": "CutSheet1"}),
    );
    let again = sheet(&doc, "CutSheet1");
    assert_eq!(again["out_of_date"], json!([]));
    assert_eq!(again["expressions"]["spacing"], "room");
    assert_near(boxed(&again, 2)[0] - boxed(&again, 1)[2], 10.4);

    // The new name is followed.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "stock", "new_name": "sheet_width"}),
    );
    let renamed = sheet(&doc, "CutSheet1");
    assert_eq!(
        renamed["expressions"],
        json!({"width": "sheet_width", "height": "sheet_width / 2", "spacing": "room"})
    );
    assert_eq!(renamed["out_of_date"], json!([]));

    // Saved and read again.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    command(&mut opened, json!({"cmd": "recompute"}));
    assert_eq!(sheet(&opened, "CutSheet1"), renamed);

    // With plain numbers the parameter goes.
    command(
        &mut doc,
        json!({"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "width": 300, "height": 150}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "sheet_width"}),
    );
    assert_eq!(sheet(&doc, "CutSheet1")["out_of_date"], json!([]));
}

#[test]
fn a_part_of_another_size_or_kerf_puts_the_layout_out_of_date() {
    let mut doc = Document::new(MockKernel::default());
    parameter(&mut doc, "len", 40.0);
    let plate = sheet_part(&mut doc, "Plate", "len", 20.0, 0.2);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "nest": true, "bodies": [plate]}),
    );
    assert_eq!(sheet(&doc, "CutSheet1")["out_of_date"], json!([]));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "len", "value": 45}),
    );
    assert_eq!(
        sheet(&doc, "CutSheet1")["out_of_date"],
        json!(["A component has another size than when it was nested."])
    );
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "edit_cut_sheet", "drawing": "CutSheet1", "kerf": 1}),
    );
    assert_eq!(
        sheet(&doc, "CutSheet1")["out_of_date"],
        json!(["The kerf has changed since the components were nested."])
    );
}

#[test]
fn a_canceled_nesting_changes_nothing() {
    let mut doc = Document::new(MockKernel::default());
    let plate = sheet_part(&mut doc, "Plate", "40", 20.0, 0.2);
    command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "bodies": [{"body": plate, "count": 4}]}),
    );
    let before = doc.to_json();
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let error = refused(
        &mut doc,
        json!({"cmd": "nest_cut_sheet", "drawing": "CutSheet1"}),
    );
    assert!(error.contains("canceled"), "{error}");
    doc.set_monitor(None);
    assert_eq!(doc.to_json(), before);
}
