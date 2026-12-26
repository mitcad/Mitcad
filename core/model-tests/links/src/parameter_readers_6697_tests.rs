// SPDX-License-Identifier: MIT
//! Parameters that only a formula kept beside them uses (mitcad#6697), with
//! the mock kernel: the formula of a component's or a body's name, an
//! Equation Curve of a sketch or a 3D one (its formula or its range), or an
//! option of a linked design. Such a user parameter is not deleted, the
//! refusal, the `parameters` query's `used_by` and Where Used naming the
//! user in words; a feature's own one stays as a user parameter with its
//! value when the feature is deleted, unless its user goes with it.
//!
//! The linked design is the drawer slide of `link_tree_options_tests`: its
//! option Pituus (350 mm or 450 mm) sets the travel (300 mm or 400 mm).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

use crate::link_tree_options_tests::{insert, listed, saved, travel};

/// The region of a sketch's first rectangle.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

/// The `uid` of a command's answer.
fn made(doc: &mut Document<MockKernel>, cmd: Value) -> String {
    let answer = command(doc, cmd);
    answer["uid"]
        .as_str()
        .unwrap_or_else(|| panic!("no uid in {answer}"))
        .to_owned()
}

/// The `parameters` query's row of a parameter.
fn parameter(doc: &Document<MockKernel>, name: &str) -> Option<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
}

/// The rectangle of F1 extruded `height` mm.
fn block(height: f64, operation: &str) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "extrude",
           "profiles": [{"sketch": "F1", "region": REGION}],
           "extent": {"type": "distance", "distance": height}, "operation": operation}})
}

/// An Equation Curve in `sketch` from 0 to `end`.
fn curve(sketch: &str, y: &str, end: &str) -> Value {
    json!({"cmd": "sketch.equation_curve", "sketch": sketch, "y": y, "start": 0, "end": end})
}

/// A 3D Equation Curve from 0 to `end`.
fn curve3(z: &str, end: &str) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "equation_curve",
           "x": "t", "y": "t^2", "z": z, "start": 0, "end": end}})
}

/// Sketch1 (F1) with a rectangle, Extrude1 (F2) of it, Sketch2 (F3) for
/// curves and the component Plate.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20,
             "height": 20},
            block(20.0, "new_body"),
            {"cmd": "sketch.create"},
            {"cmd": "create_component", "name": "Plate", "activate": false},
        ]),
    );
    doc
}

/// Gives each kind of formula the parameter named for it: a component's
/// name, a body's name, a sketch curve's formula and end, a 3D curve's
/// formula and end (`last`, a plain number of its parameter) and the linked
/// slide's option.
fn use_each(
    doc: &mut Document<MockKernel>,
    dir: &std::path::Path,
    [part, body, rise, reach, climb, last, drawer]: [&str; 7],
) -> mitcad_model::ids::ComponentUid {
    command(
        doc,
        json!([
            {"cmd": "rename_component", "component": "Plate", "formula": format!("'Panel ' & {part}")},
            {"cmd": "rename_body", "uid": "F2.b0", "formula": format!("'Top ' & {body}")},
            curve("F3", &format!("{rise} * x / 10"), "10 mm"),
            curve("F3", "x^2 / 10", reach),
            curve3(&format!("{climb} * t"), "2"),
            curve3("t", last),
        ]),
    );
    insert(doc, dir, json!({"parameters": {"Pituus": drawer}})).0
}

/// The one use of a parameter that Where Used lists, in words.
fn where_used(doc: &Document<MockKernel>, name: &str) -> String {
    let answer = query(doc, json!({"query": "parameter_uses", "name": name}));
    let uses = answer["uses"].as_array().unwrap();
    assert_eq!(uses.len(), 1, "{answer}");
    assert_eq!(uses[0]["kind"], "other", "{answer}");
    assert_eq!(uses[0]["direct"], true, "{answer}");
    uses[0]["text"].as_str().unwrap().to_owned()
}

#[test]
fn a_parameter_only_one_formula_uses_is_not_deleted() {
    let dir = saved("6697-parameters", None);
    let mut doc = design();
    let add = |name: &str, expression: &str, unit: &str| {
        json!({"cmd": "add_parameter", "name": name, "expression": expression,
                         "unit": unit})
    };
    command(
        &mut doc,
        Value::Array(vec![
            add("Width", "600 mm", "mm"),
            add("Wood", "'Oak'", "Text"),
            add("Rise", "20 mm", "mm"),
            add("Reach", "15 mm", "mm"),
            add("Climb", "20 mm", "mm"),
            add("Turns", "3", ""),
            add("Drawer", "450 mm", "mm"),
            // Named as the 3D curves' variable: they do not use it.
            add("t", "1", ""),
        ]),
    );
    use_each(
        &mut doc,
        &dir,
        ["Width", "Wood", "Rise", "Reach", "Climb", "Turns", "Drawer"],
    );
    let sketch_curve = format!(
        "an Equation Curve of {}",
        doc.feature(uid("F3")).unwrap().name
    );
    let users = [
        ("Width", "the name of the component Panel 600 mm"),
        ("Wood", "the name of the body Top Oak"),
        ("Rise", sketch_curve.as_str()),
        ("Reach", sketch_curve.as_str()),
        ("Climb", "EquationCurve1"),
        ("Turns", "EquationCurve2"),
        ("Drawer", "the option Pituus of slide"),
    ];
    let before = doc.to_json();
    let depth = doc.undo_depth();
    let locations = query(&doc, json!({"query": "parameter_locations"}));
    for (name, user) in users {
        let message = refused(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
        assert!(
            message.ends_with(&format!("parameter {name} is used by {user}")),
            "{message}"
        );
        // The Parameters window's delete button, Where Used and the window's
        // grouped views name the same.
        let row = parameter(&doc, name).unwrap();
        assert_eq!(row["used_by"], json!([user]), "{row}");
        assert_eq!(where_used(&doc, name), user);
        let listed = locations["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap_or_else(|| panic!("no {name} in {locations}"));
        let references = listed["references"].as_array().unwrap();
        assert_eq!(references.len(), 1, "{listed}");
        assert_eq!(references[0]["text"], user, "{listed}");
    }
    assert_eq!(doc.to_json(), before);
    assert_eq!(doc.undo_depth(), depth);

    // The variable of a curve is no parameter, and a parameter whose user
    // is gone is deleted.
    command(
        &mut doc,
        json!([
            {"cmd": "delete_parameter", "name": "t"},
            {"cmd": "rename_component", "component": "Panel 600 mm", "name": "Board"},
            {"cmd": "delete_parameter", "name": "Width"},
        ]),
    );
    assert!(parameter(&doc, "t").is_none());
    assert!(parameter(&doc, "Width").is_none());
    mitcad_model::testing::remove_temp(&dir);
}

/// An extrusion `height` mm high and the name of its distance's own
/// parameter.
fn own_parameter(doc: &mut Document<MockKernel>, height: f64, operation: &str) -> (String, String) {
    let feature = made(doc, block(height, operation));
    let parameters = query(doc, json!({"query": "parameters"}));
    let own: Vec<&Value> = parameters
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["owner"] == json!(feature) && p["value"] == json!(height))
        .collect();
    assert_eq!(own.len(), 1, "{feature} in {parameters}");
    let name = own[0]["name"].as_str().unwrap().to_owned();
    (feature, name)
}

#[test]
fn a_deleted_feature_leaves_the_parameter_a_formula_uses() {
    let dir = saved("6697-features", None);
    let mut doc = design();
    let heights = [11.0, 12.0, 13.0, 14.0, 16.0, 15.0, 350.0];
    let owned = heights.map(|height| own_parameter(&mut doc, height, "new_body"));
    let [part, body, rise, reach, climb, last, drawer] =
        [0, 1, 2, 3, 4, 5, 6].map(|i| owned[i].1.as_str());
    let turns = format!("{last} / 5 mm");
    let linked = use_each(
        &mut doc,
        &dir,
        [part, body, rise, reach, climb, &turns, drawer],
    );
    let curves: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.name.starts_with("EquationCurve"))
        .map(|f| f.uid)
        .collect();
    assert_eq!(curves.len(), 2);
    let sketch_curve = format!(
        "an Equation Curve of {}",
        doc.feature(uid("F3")).unwrap().name
    );
    let users = [
        "the name of the component Panel 11 mm",
        "the name of the body Top 12 mm",
        sketch_curve.as_str(),
        sketch_curve.as_str(),
        "EquationCurve1",
        "EquationCurve2",
        "the option Pituus of slide",
    ];
    let before = doc.to_json();
    for (((feature, name), height), user) in owned.iter().zip(heights).zip(users) {
        assert_eq!(parameter(&doc, name).unwrap()["kind"], "model");
        command(&mut doc, json!({"cmd": "delete_feature", "uid": feature}));
        assert!(doc.feature(uid(feature)).is_none());
        let kept = parameter(&doc, name).unwrap_or_else(|| panic!("{name} went, used by {user}"));
        assert_eq!(kept["kind"], "user", "{kept}");
        assert_eq!(kept["owner"], Value::Null, "{kept}");
        assert_eq!(kept["value"], json!(height), "{kept}");
        assert_eq!(kept["used_by"], json!([user]), "{kept}");
        // What uses it works as before.
        assert_eq!(doc.status(uid("F3")), Some(&FeatureStatus::Ok));
        assert!(doc.warnings(uid("F3")).is_empty());
        for curve in &curves {
            assert_eq!(doc.status(*curve), Some(&FeatureStatus::Ok));
        }
        let options = listed(&doc, linked)["link_options"].clone();
        assert_eq!(options["error"], Value::Null, "{options}");
        assert_eq!(travel(&doc, linked), 300.0);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before);
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_parameter_goes_with_its_feature_when_its_user_goes_too() {
    let mut doc = design();
    // Nothing uses it.
    let (unused, unused_height) = own_parameter(&mut doc, 11.0, "new_body");
    // The name of the feature's own body.
    let (rod, rod_height) = own_parameter(&mut doc, 12.0, "new_body");
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": format!("{rod}.b0"),
               "formula": format!("'Rod ' & {rod_height}")}),
    );
    // The name of the component the feature made.
    let (case, case_height) = own_parameter(&mut doc, 13.0, "new_component");
    let component = doc.assembly().created_by(uid(&case)).unwrap();
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": component.to_string(),
               "formula": format!("'Case ' & {case_height}")}),
    );
    assert_eq!(doc.assembly().name(component), "Case 13 mm");
    for (feature, height) in [
        (unused, unused_height),
        (rod, rod_height),
        (case, case_height),
    ] {
        command(&mut doc, json!({"cmd": "delete_feature", "uid": feature}));
        assert_eq!(parameter(&doc, &height), None, "of {feature}");
    }
    assert!(doc.assembly().component(component).is_none());
}
