// SPDX-License-Identifier: MIT
//! Convert to 3D Sketch keeps what places the sketch and what its texts
//! follow (mitcad#6467): a sketch with a chosen origin stays where it is
//! with the features on it, follows the origin and turns back with it; a
//! text's height keeps its formula; a conic whose Rho follows a parameter is
//! converted in the shape it has now, with its pattern's copies and its mirror
//! image, and the answer says that it follows it no longer. A 3D sketch's text
//! that follows a parameter is shown as the parameter has it now. With the
//! mock kernel, whose extrusions' bounds follow their sketches' frames.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::notice::{FeatureError, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// Body1's lowest and highest corner.
#[track_caller]
fn assert_body(doc: &Document<MockKernel>, min: [f64; 3], max: [f64; 3]) {
    let shape = doc
        .body_shape(BodyUid::new(FeatureUid(3), 0))
        .expect("the extrusion's body");
    let b = shape.bounds.expect("bounds");
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-6);
    assert!(
        near(b.min, min) && near(b.max, max),
        "{b:?}, expected {min:?} to {max:?}"
    );
}

fn point_at(point: [f64; 3]) -> Value {
    json!({"type": "construction_point", "definition": {"type": "fixed", "point": point}})
}

#[test]
fn a_sketch_with_a_chosen_origin_stays_where_it_is() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": point_at([25.0, 12.0, 0.0])}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": "xy", "origin": {"point": "F1"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0],
               "width": 10, "height": 6}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F2", "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    assert_body(&doc, [25.0, 12.0, 0.0], [35.0, 18.0, 5.0]);

    let converted = command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F2"}));
    assert_body(&doc, [25.0, 12.0, 0.0], [35.0, 18.0, 5.0]);
    assert_eq!(converted["planar"], json!(["its origin on the plane"]));
    assert!(converted.get("warnings").is_none(), "{converted}");
    let shown = query(&doc, json!({"query": "sketch3d", "uid": "F2"}));
    assert_eq!(shown["planar"]["origin"], json!({"point": "F1"}));
    assert_eq!(shown["frame"]["origin"], json!([25.0, 12.0, 0.0]));

    // The 3D sketch follows its origin as the planar one did.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": point_at([5.0, 2.0, 0.0])}),
    );
    assert_body(&doc, [5.0, 2.0, 0.0], [15.0, 8.0, 5.0]);

    // Saved and read again.
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    doc.recompute();
    assert_body(&doc, [5.0, 2.0, 0.0], [15.0, 8.0, 5.0]);

    // Back in 2D the sketch has its origin again.
    let back = command(
        &mut doc,
        json!({"cmd": "sketch3d.convert_to_2d", "sketch": "F2"}),
    );
    assert_eq!(back["type"], "sketch");
    assert_body(&doc, [5.0, 2.0, 0.0], [15.0, 8.0, 5.0]);
    let def = query(&doc, json!({"query": "feature", "uid": "F2"}))["def"].clone();
    assert_eq!(def["origin"], json!({"point": "F1"}));
}

#[test]
fn a_texts_height_keeps_its_formula() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Big", "expression": "4 mm"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -5], "end": [10, -5]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "X", "at": [0, 0],
               "height": "Big * 2"}),
    );
    command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Big", "expression": "6 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch3d.convert_to_2d", "sketch": "F1"}),
    );
    let text = query(&doc, json!({"query": "sketch", "uid": "F1"}))["texts"][0].clone();
    assert_eq!(text["height"], 12.0, "{text}");
    assert_eq!(text["numbers"]["height"]["expression"], "Big * 2", "{text}");
}

#[test]
fn a_conic_is_converted_in_the_shape_its_parameter_gives_now() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "shoulder", "expression": "0.5", "unit": ""}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.conic", "sketch": "F1", "start": [0, 0], "end": [20, 0],
               "apex": [10, 10], "rho": "shoulder"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "shoulder", "expression": "0.75"}),
    );
    let converted = command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    let warnings = converted["warnings"].as_array().expect("told");
    assert_eq!(warnings.len(), 1, "{converted}");
    let told = FeatureError::from_text(warnings[0].as_str().unwrap()).message;
    assert!(told.contains("Rho"), "{told}");
    assert_eq!(user_text_leaks(&told), None);
    // The middle weight of a conic of Rho 0.75 is 0.75 / (1 - 0.75).
    let curve = query(&doc, json!({"query": "sketch3d", "uid": "F1"}))["curves"][0].clone();
    let weight = curve["weights"][1].as_f64().expect("a weight");
    assert!((weight - 3.0).abs() < 1e-9, "{curve}");
}

/// A pattern's copy and a mirror image have their original's Rho, also when
/// its parameter changed after they were made: all are converted alike.
#[test]
fn a_conics_copies_are_converted_in_the_shape_its_parameter_gives_now() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "shoulder", "expression": "0.5", "unit": ""}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.conic", "sketch": "F1", "start": [0, 0], "end": [20, 0],
               "apex": [10, 10], "rho": "shoulder"}),
    );
    let conic = made["made"][0].clone();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, 0], "end": [-10, 20]}),
    );
    let axis = made["made"][0].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.mirror", "sketch": "F1", "entities": [conic], "axis": axis}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [conic],
               "direction": [1, 0], "count": [2, 1], "spacing": [40, 10]}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "shoulder", "expression": "0.75"}),
    );
    command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));

    let shown = query(&doc, json!({"query": "sketch3d", "uid": "F1"}));
    // The axis is the one curve that is no spline.
    let splines: Vec<&Value> = shown["curves"]
        .as_array()
        .expect("curves")
        .iter()
        .filter(|c| c["weights"].is_array())
        .collect();
    assert_eq!(splines.len(), 3, "{shown}");
    for curve in splines {
        let weight = curve["weights"][1].as_f64().expect("a weight");
        assert!((weight - 3.0).abs() < 1e-9, "{curve}");
    }
}

/// The view draws a 3D sketch's texts from the `sketch3d` query: with the
/// text and the height their parameters give now, as the bodies are made.
#[test]
fn a_3d_sketch_shows_the_text_its_parameters_give_now() {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Label", "'X'"), ("Big", "4 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -5], "end": [10, -5]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "value": "Label", "at": [0, 0],
               "height": "Big"}),
    );
    command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    let shown = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "sketch3d", "uid": "F1"}))["texts"][0].clone()
    };
    // The mock kernel's X has one contour.
    let contours = |text: &Value| text["outline"].as_array().expect("an outline").len();
    let before = shown(&doc);
    assert_eq!(before["planar"]["text"], "X", "{before}");
    assert_eq!(contours(&before), 1, "{before}");

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Label", "expression": "'XXX'"}),
    );
    let after = shown(&doc);
    assert_eq!(after["planar"]["text"], "XXX", "{after}");
    assert_eq!(contours(&after), 3, "{after}");
    assert_eq!(after["outline"][0], before["outline"][0]);
    // As many as the evaluation laid out for the regions.
    let evaluated = doc.sketch_output(FeatureUid(1)).expect("evaluated");
    assert_eq!(evaluated.texts[0].contours.len(), 3);

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Big", "expression": "8 mm"}),
    );
    let larger = shown(&doc);
    assert_eq!(larger["planar"]["height"], 8.0, "{larger}");
    assert_ne!(larger["outline"], after["outline"]);
}
