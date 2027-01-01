// SPDX-License-Identifier: MIT
//! A sketch dimension's own tolerance (mitcad#8219): each type on a
//! distance, a diameter and an angle is stored in the design and read back
//! by the `sketch` query, driving or driven, and moves nothing; an angle
//! refuses a fit code with the annotations' words; a radius and diameter
//! switch scales it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "sketch", "uid": "F1"}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

fn dimension(doc: &Document<MockKernel>, id: &str) -> Value {
    let s = sketch(doc);
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// The ids of the sketch's entities of a type, in its order.
fn entities(doc: &Document<MockKernel>, kind: &str) -> Vec<String> {
    sketch(doc)["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

fn driven(doc: &mut Document<MockKernel>, dimension: Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "driven": true,
               "dimension": dimension}),
    );
    added["dimensions"][0].as_str().unwrap().to_owned()
}

fn set_tolerance(doc: &mut Document<MockKernel>, id: &str, tolerance: Value) {
    command(
        doc,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": id,
               "tolerance": tolerance}),
    );
}

/// Sketch1 (F1) with two lines and a circle of 20 mm: the driven distance
/// (35 mm) of the first line's ends, the driving diameter and the driven
/// angle of the lines.
fn dimensioned() -> (Document<MockKernel>, [String; 3]) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [35, 0]}),
    );
    let points = entities(&doc, "point");
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 5], "end": [20, 25]}),
    );
    let lines = entities(&doc, "line");
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [70, 40], "diameter": 20}),
    );
    let distance = driven(
        &mut doc,
        json!({"type": "distance", "a": points[0], "b": points[1]}),
    );
    let angle = driven(
        &mut doc,
        json!({"type": "angle", "a": lines[0], "b": lines[1]}),
    );
    let s = sketch(&doc);
    let diameter = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["type"] == "diameter")
        .unwrap_or_else(|| panic!("no diameter in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (doc, [distance, diameter, angle])
}

#[test]
fn each_tolerance_is_kept_in_the_design_and_read_back() {
    let (mut doc, [distance, diameter, angle]) = dimensioned();
    let fit = json!({"type": "fit", "code": "h6"});
    let tolerances = [
        json!({"type": "symmetric", "value": 0.1}),
        json!({"type": "deviations", "upper": 0.1, "lower": -0.05}),
        json!({"type": "limits", "upper": 0.2, "lower": -0.1}),
        fit.clone(),
    ];
    doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    for id in [&distance, &diameter, &angle] {
        let bare = dimension(&doc, id);
        assert!(bare.get("tolerance").is_none(), "{bare}");
        for tolerance in &tolerances {
            if *id == angle && *tolerance == fit {
                continue;
            }
            set_tolerance(&mut doc, id, tolerance.clone());
            doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
            let mut read = dimension(&doc, id);
            assert_eq!(read["tolerance"], *tolerance, "{read}");
            assert!(read["tolerance_text"].is_string(), "{read}");
            // Nothing else of it changed: its value, driven or driving.
            let fields = read.as_object_mut().unwrap();
            fields.remove("tolerance");
            fields.remove("tolerance_text");
            assert_eq!(read, bare);
        }
        set_tolerance(&mut doc, id, Value::Null);
        assert_eq!(dimension(&doc, id), bare);
    }
}

#[test]
fn a_fit_code_on_an_angle_is_refused_as_an_annotations() {
    let (mut doc, [_, _, angle]) = dimensioned();
    let error = doc
        .command(
            &json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": angle,
                    "tolerance": {"type": "fit", "code": "h6"}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("a fit code is a length's tolerance"),
        "{error}"
    );
    assert!(dimension(&doc, &angle).get("tolerance").is_none());
}

#[test]
fn a_diameter_made_a_radius_halves_its_tolerance() {
    let (mut doc, [_, diameter, _]) = dimensioned();
    set_tolerance(
        &mut doc,
        &diameter,
        json!({"type": "deviations", "upper": 0.5, "lower": -0.25}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": diameter,
               "diameter": false}),
    );
    let radius = dimension(&doc, &diameter);
    assert_eq!(radius["type"], "radius", "{radius}");
    assert_eq!(
        radius["tolerance"],
        json!({"type": "deviations", "upper": 0.25, "lower": -0.125}),
        "{radius}"
    );
}
