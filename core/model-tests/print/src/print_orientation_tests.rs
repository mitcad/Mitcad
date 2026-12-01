// SPDX-License-Identifier: MIT
//! A body's print orientation (mitcad#2910): a planar face that lies on
//! the print bed, or a direction in the body's own coordinates that points
//! down onto it, set, replaced and cleared with `set_print_orientation` as
//! undo steps and kept in the design file; the 3MF export on the bed and a
//! print plate lay the body so; a change of the design's options (a
//! parameter that drives the body) keeps it; Print Analysis takes a
//! direction when it is given none.
//! The mock kernel's meshes are the bodies' boxes.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const TOL: f64 = 1e-6;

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

fn document(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))
}

/// A block 20 x 20 on XY, as high as the parameter `h` (20): F2.b0, Body1.
/// `h` stands for an option of a configurable design that changes the
/// body.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "h", "value": 20},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "h"}, "operation": "new_body"}},
        ]),
    );
    doc
}

fn top() -> String {
    format!("F2:end({R})")
}

fn orient(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut set = json!({"cmd": "set_print_orientation", "uid": "F2.b0"});
    for (key, value) in fields.as_object().unwrap() {
        set[key] = value.clone();
    }
    command(doc, set)
}

/// The first body's entry of the `bodies` query.
fn body(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "bodies"}))[0].clone()
}

/// The first body's `print_orientation`, or null.
fn orientation(doc: &Document<MockKernel>) -> Value {
    body(doc)
        .get("print_orientation")
        .cloned()
        .unwrap_or(Value::Null)
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn folder(name: &str) -> PathBuf {
    mitcad_model::testing::unique_temp_dir(&format!("print-orientation-{name}"))
}

/// Exports Body1 to a 3MF file on the print bed: the result and the file
/// read back.
fn export_3mf(doc: &mut Document<MockKernel>, dir: &Path) -> (Value, mitcad_3mf::Model) {
    let path = dir.join("print.3mf").to_str().unwrap().to_owned();
    let result = command(
        doc,
        json!({"cmd": "export", "path": path, "bodies": ["F2.b0"], "on_bed": true}),
    );
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    (result, model)
}

/// The turn of rows `[a, b, c, t]` applied to a vector.
fn turn(rows: &Value, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| (0..3).map(|c| number(&rows[r][c]) * v[c]).sum())
}

/// The whole of rows `[a, b, c, t]` applied to a point.
fn place(rows: &Value, p: [f64; 3]) -> [f64; 3] {
    let turned = turn(rows, p);
    std::array::from_fn(|r| turned[r] + number(&rows[r][3]))
}

/// The box of a 3MF part's mesh at all its placements.
fn placed_box(part: &mitcad_3mf::Part) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for placement in &part.placements {
        for vertex in &part.mesh.vertices {
            let p = placement.apply(*vertex);
            min = std::array::from_fn(|i| min[i].min(p[i]));
            max = std::array::from_fn(|i| max[i].max(p[i]));
        }
    }
    (min, max)
}

/// The export laid Body1 so that `down` (in its own coordinates) points
/// straight down, `bottom` (a point of the side that goes down) on the bed,
/// the whole on the bed and centred on the default plate.
fn assert_laid(result: &Value, model: &mitcad_3mf::Model, down: [f64; 3], bottom: [f64; 3]) {
    let bed = &result["bed"];
    assert_eq!(bed["body"], "F2.b0", "{bed}");
    assert_eq!(bed["auto"], false, "{bed}");
    assert_eq!(bed["on_faces"], 1, "{bed}");
    let rows = &bed["transform"];
    let turned = turn(rows, down);
    assert!(
        near(turned[0], 0.0) && near(turned[1], 0.0) && near(turned[2], -1.0),
        "{turned:?}"
    );
    let at = place(rows, bottom);
    assert!(near(at[2], 0.0), "{at:?}");
    let (min, max) = placed_box(&model.parts[0]);
    assert!(near(min[2], 0.0), "lowest z {}", min[2]);
    assert!(near((min[0] + max[0]) / 2.0, 128.0), "{min:?} {max:?}");
    assert!(near((min[1] + max[1]) / 2.0, 128.0), "{min:?} {max:?}");
}

#[test]
fn a_direction_is_set_replaced_cleared_and_saved() {
    let mut doc = block();
    let result = orient(&mut doc, json!({"down": [0, 0, 5]}));
    assert_eq!(result["recomputed"], 0, "no geometry changes");
    assert_eq!(
        result["print_orientation"],
        json!({"down": [0.0, 0.0, 1.0]})
    );
    assert_eq!(document(&doc)["undo"], "Set Print Orientation of Body1");
    assert_eq!(orientation(&doc), json!({"down": [0.0, 0.0, 1.0]}));
    assert_eq!(body(&doc).get("print_bed_face"), None);
    // The same again is no undo step.
    let depth = document(&doc)["undo_depth"].clone();
    orient(&mut doc, json!({"down": [0, 0, 1]}));
    assert_eq!(document(&doc)["undo_depth"], depth);

    // A face replaces the direction, and is the print bed face.
    orient(&mut doc, json!({"face": top()}));
    assert_eq!(orientation(&doc), json!({"face": top(), "faces": [top()]}));
    assert_eq!(
        body(&doc)["print_bed_face"],
        json!({"face": top(), "faces": [top()]})
    );
    // A direction replaces the face.
    orient(&mut doc, json!({"down": [1, 0, 0]}));
    assert_eq!(orientation(&doc), json!({"down": [1.0, 0.0, 0.0]}));
    assert_eq!(body(&doc).get("print_bed_face"), None);

    // Kept in the design file, and read back the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["bodies"][0]["print_down"], json!([1.0, 0.0, 0.0]));
    assert_eq!(file["bodies"][0].get("print_bed_face"), None);
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(orientation(&loaded), orientation(&doc));
    // A direction without a length, or beside a face, is not read.
    let mut zero = file.clone();
    zero["bodies"][0]["print_down"] = json!([0.0, 0.0, 0.0]);
    let mut both = file.clone();
    both["bodies"][0]["print_bed_face"] = json!(top());
    for (broken, says) in [(zero, "length"), (both, "not both")] {
        let Err(error) = Document::from_json(&broken.to_string(), MockKernel::default()) else {
            panic!("a broken print_down was read");
        };
        assert!(error.to_string().contains(says), "{error}");
    }

    // Neither a face nor a direction takes it away; undo brings it back.
    let result = orient(&mut doc, json!({}));
    assert_eq!(result["print_orientation"], Value::Null);
    assert_eq!(document(&doc)["undo"], "Clear Print Orientation of Body1");
    assert_eq!(orientation(&doc), Value::Null);
    assert!(!doc.to_json().contains("print_down"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(orientation(&doc), json!({"down": [1.0, 0.0, 0.0]}));
    // Clearing the print bed face clears a direction too: the body has
    // one orientation.
    command(
        &mut doc,
        json!({"cmd": "set_print_bed_face", "uid": "F2.b0", "face": null}),
    );
    assert_eq!(orientation(&doc), Value::Null);
}

#[test]
fn an_orientation_that_cannot_be_used_is_refused() {
    let mut doc = block();
    for (fields, says) in [
        (json!({"down": [0, 0, 0]}), "must have a length"),
        (
            json!({"down": [0, 0, 1], "face": top()}),
            "either as a face or",
        ),
        (json!({"face": "F2:end(r{c9})"}), "has no face"),
        (json!({"face": "no face at all"}), "no face name"),
    ] {
        let mut set = json!({"cmd": "set_print_orientation", "uid": "F2.b0"});
        for (key, value) in fields.as_object().unwrap() {
            set[key] = value.clone();
        }
        let error = refused(&mut doc, set);
        assert!(error.contains(says), "{fields}: {error}");
    }
    let error = refused(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": "F9.b0", "down": [0, 0, 1]}),
    );
    assert!(error.contains("F9.b0"), "{error}");
    assert_eq!(orientation(&doc), Value::Null);
}

#[test]
fn a_3mf_export_lays_the_body_down_its_orientation() {
    let mut doc = block();
    let dir = folder("export");
    // Upside down: its +Z points down, its top (z = 20) on the bed.
    orient(&mut doc, json!({"down": [0, 0, 1]}));
    let (result, model) = export_3mf(&mut doc, &dir);
    assert_eq!(
        result["bed"]["face"],
        Value::Null,
        "a direction names no face"
    );
    assert_eq!(result["warnings"], json!([]));
    assert_laid(&result, &model, [0.0, 0.0, 1.0], [10.0, 10.0, 20.0]);

    // On its side: its +X down, the side at x = 20 on the bed.
    orient(&mut doc, json!({"down": [2, 0, 0]}));
    let (result, model) = export_3mf(&mut doc, &dir);
    assert_laid(&result, &model, [1.0, 0.0, 0.0], [20.0, 10.0, 10.0]);

    // On a face chosen the same way: the face is named.
    orient(&mut doc, json!({"face": top()}));
    let (result, model) = export_3mf(&mut doc, &dir);
    assert_eq!(result["bed"]["face"], top());
    assert_laid(&result, &model, [0.0, 0.0, 1.0], [10.0, 10.0, 20.0]);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn an_option_change_keeps_the_orientation() {
    let mut doc = block();
    let dir = folder("option");
    orient(&mut doc, json!({"down": [0, 0, 1]}));
    // The option makes the body taller: it is still printed upside down,
    // its new top on the bed.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "value": 35}),
    );
    assert_eq!(orientation(&doc), json!({"down": [0.0, 0.0, 1.0]}));
    let (result, model) = export_3mf(&mut doc, &dir);
    assert_laid(&result, &model, [0.0, 0.0, 1.0], [10.0, 10.0, 35.0]);
    let (min, max) = placed_box(&model.parts[0]);
    assert!(near(max[2] - min[2], 35.0), "{min:?} {max:?}");

    // A face follows the body by its name the same way.
    orient(&mut doc, json!({"face": top()}));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "value": 15}),
    );
    assert_eq!(orientation(&doc), json!({"face": top(), "faces": [top()]}));
    let (result, model) = export_3mf(&mut doc, &dir);
    assert_eq!(result["bed"]["face"], top());
    assert_laid(&result, &model, [0.0, 0.0, 1.0], [10.0, 10.0, 15.0]);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_print_plate_lays_the_body_down_its_direction() {
    let mut doc = block();
    orient(&mut doc, json!({"down": [0, 0, 1]}));
    command(&mut doc, json!({"cmd": "add_print_plate"}));
    command(
        &mut doc,
        json!({"cmd": "place_on_plate", "plate": "plate1", "items": [{"body": "F2.b0"}]}),
    );
    let layout = query(&doc, json!({"query": "plate_layout", "plate": "plate1"}));
    let laid = layout["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["body"] == "F2.b0")
        .unwrap_or_else(|| panic!("{layout}"));
    // Its +Z turned straight down, as the export turns it.
    let turned = turn(&laid["transforms"][0], [0.0, 0.0, 1.0]);
    assert!(
        near(turned[0], 0.0) && near(turned[1], 0.0) && near(turned[2], -1.0),
        "{layout}"
    );
}

#[test]
fn print_analysis_takes_a_direction_when_given_none() {
    let mut doc = block();
    let overhangs = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "print_overhangs", "bodies": ["F2.b0"]}),
        )["down"]
            .clone()
    };
    assert_eq!(overhangs(&doc), json!([0.0, 0.0, -1.0]));
    orient(&mut doc, json!({"down": [0, 0, 1]}));
    assert_eq!(overhangs(&doc), json!([0.0, 0.0, 1.0]));
    // A direction given still wins.
    let given = query(
        &doc,
        json!({"query": "print_overhangs", "bodies": ["F2.b0"], "down": [0, 0, -1]}),
    );
    assert_eq!(given["down"], json!([0.0, 0.0, -1.0]));
    // A kept analysis without a bed face prints along it too.
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "print", "bodies": ["F2.b0"]}}),
    );
    let analyses = query(&doc, json!({"query": "analyses"}));
    assert_eq!(analyses[0]["down"], json!([0.0, 0.0, 1.0]), "{analyses}");
    // A face is the analysis' own bed face: without one, the design's −Z.
    orient(&mut doc, json!({"face": top()}));
    assert_eq!(overhangs(&doc), json!([0.0, 0.0, -1.0]));
}
