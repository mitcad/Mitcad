// SPDX-License-Identifier: MIT
//! Copies of components whose equation curves name parameters (mitcad#6905),
//! with the mock kernel: Save Component as Design, a copy into a design that
//! has parameters of the same names, and Paste New. The formulas of a
//! sketch's Equation Curve and of a 3D Equation Curve name the parameters by
//! text; the copy brings them, with what they use, and reads them by the
//! names they have there.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::features::intersection_curve::curve_polyline;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let result = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn add_parameter(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// The value of the parameter `name`; none when the design lacks it.
fn value(doc: &Document<MockKernel>, name: &str) -> Option<f64> {
    let parameters = doc.parameters();
    parameters.value(parameters.find(name)?)
}

/// The sketch and the 3D Equation Curve of `component`.
fn curves_of(doc: &Document<MockKernel>, component: ComponentUid) -> [FeatureUid; 2] {
    let find = |wanted: &dyn Fn(&FeatureDef) -> bool| {
        doc.features()
            .find(|f| f.component == component && wanted(&f.def))
            .expect("the feature")
            .uid
    };
    [
        find(&|def| matches!(def, FeatureDef::Sketch(_))),
        find(&|def| matches!(def, FeatureDef::EquationCurve(_))),
    ]
}

/// The curves of `component` are drawn without a word with `h` mm: the
/// sketch's from (0, h) to (10, 2 h), the 3D one from the origin to
/// (10, 0, h).
#[track_caller]
fn drawn_with(doc: &Document<MockKernel>, component: ComponentUid, h: f64) {
    let [sketch, curve] = curves_of(doc, component);
    for uid in [sketch, curve] {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    }
    let shown = query(doc, json!({"query": "sketch", "uid": sketch}));
    let entities = shown["entities"].as_array().unwrap();
    let find = |id: &Value| entities.iter().find(|e| e["id"] == *id).unwrap();
    let spline = entities
        .iter()
        .find(|e| e["type"] == "fitted_spline")
        .unwrap_or_else(|| panic!("no curve in {shown}"));
    let points: Vec<[f64; 2]> = spline["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [0, 1].map(|i: usize| find(p)["at"][i].as_f64().unwrap()))
        .collect();
    assert!(points.len() >= 8, "{points:?}");
    for [x, y] in &points {
        let height = h * (1.0 + x * x / 100.0);
        assert!((y - height).abs() < 1e-6, "({x}, {y}) with h = {h}");
    }
    assert!(
        (points[points.len() - 1][0] - 10.0).abs() < 1e-6,
        "{points:?}"
    );
    let line = curve_polyline(&doc.feature_curve(curve).expect("a curve"));
    let last = line[line.len() - 1];
    let end = [10.0, 0.0, h];
    assert!(
        (0..3).all(|i| (last[i] - end[i]).abs() < 1e-6),
        "{last:?} with h = {h}"
    );
}

/// A component with a sketch's Equation Curve and a 3D one of the parameter
/// `h`, twice `k`, over the range the parameter `x` ends; `h` changed from 8
/// to 4 mm since they were drawn (their points keep within the tolerance).
fn design() -> (Document<MockKernel>, ComponentUid, OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    add_parameter(&mut doc, "k", "4 mm");
    add_parameter(&mut doc, "h", "k * 2");
    add_parameter(&mut doc, "x", "10 mm");
    add_parameter(&mut doc, "other", "7 mm");
    let (component, occurrence) = doc
        .create_component(Some("Curves"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    // Inside the formula `x` is the variable, in the range the parameter.
    command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": sketch["uid"],
               "y": "h * (1 + x^2 / 100)", "start": 0, "end": "x"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "equation_curve",
               "x": "x * t", "y": "0", "z": "h * t^2", "start": 0, "end": 1}}),
    );
    drawn_with(&doc, component, 8.0);
    set(&mut doc, "k", "2 mm");
    drawn_with(&doc, component, 4.0);
    (doc, component, occurrence)
}

#[test]
fn a_component_saved_as_a_design_brings_the_parameters_its_equation_curves_name() {
    let (mut doc, component, _) = design();
    let dir = mitcad_model::testing::unique_temp_path("6905-equation-saved");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("curves.mitcad");
    doc.save_component_as_design(component, &path, &SaveComponentOptions::default())
        .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut saved = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    // A design read from a file is not evaluated yet.
    saved.recompute();
    // Those the formulas and the range name, and what they use; no other.
    assert_eq!(value(&saved, "h"), Some(4.0));
    assert_eq!(value(&saved, "k"), Some(2.0));
    assert_eq!(value(&saved, "x"), Some(10.0));
    assert_eq!(value(&saved, "other"), None);
    drawn_with(&saved, ComponentUid::ROOT, 4.0);
    set(&mut saved, "k", "1 mm");
    drawn_with(&saved, ComponentUid::ROOT, 2.0);
}

/// Another design has an `h` and an `x` of its own: the copy's get other
/// names, which its formulas take, and the variable `x` stays.
#[test]
fn a_copy_into_another_design_names_its_parameters_as_they_are_there() {
    let (part, _, _) = design();
    let mut doc = Document::new(MockKernel::default());
    add_parameter(&mut doc, "h", "3 mm");
    add_parameter(&mut doc, "x", "5 mm");
    doc.add_component_copy(&part, Some("Copy"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let component = doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::EquationCurve(_)))
        .expect("the copied curve")
        .component;
    drawn_with(&doc, component, 4.0);
    let [sketch, curve] = curves_of(&doc, component);
    let shown = query(&doc, json!({"query": "sketch", "uid": sketch}));
    let record = &shown["equations"][0];
    assert_eq!(record["y"], "h_1 * (1 + x^2 / 100)");
    assert_eq!(record["end"], "x_1");
    let def = query(&doc, json!({"query": "feature", "uid": curve}))["def"].clone();
    assert_eq!(def["x"], "x_1 * t");
    assert_eq!(def["z"], "h_1 * t^2");
    // This design's own parameter changes nothing, the copy's does.
    set(&mut doc, "h", "30 mm");
    drawn_with(&doc, component, 4.0);
    set(&mut doc, "h_1", "3 mm");
    drawn_with(&doc, component, 3.0);
}

/// Paste New in the same design: a parameter of the design is shared, and a
/// dimension of the copied sketch that a formula names is the copy's own.
#[test]
fn paste_new_reads_the_copied_sketch_s_own_dimension() {
    let mut doc = Document::new(MockKernel::default());
    add_parameter(&mut doc, "h", "4 mm");
    let (component, occurrence) = doc
        .create_component(Some("Curves"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"].clone();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [0, -20], "end": [12, -20]}),
    )["made"][0]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": sketch, "value": 12,
               "dimension": {"type": "length", "line": line}}),
    );
    let own = |doc: &Document<MockKernel>, component: ComponentUid| -> String {
        let entry = doc
            .features()
            .find(|f| f.component == component)
            .expect("the sketch");
        let FeatureDef::Sketch(def) = &entry.def else {
            panic!("not a sketch");
        };
        doc.parameters()
            .name(def.dimensions[0].value.expect("a driving dimension"))
    };
    let first = own(&doc, component);
    command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": sketch,
               "y": format!("h + {first} * x / 10"), "start": 0, "end": 10}),
    );
    // The copy goes into the active component, which must not be the copied
    // one.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (copy, _) = doc.paste_new(occurrence, None).unwrap();
    let second = own(&doc, copy);
    assert_ne!(first, second);
    let uid = doc
        .features()
        .find(|f| f.component == copy)
        .expect("the copied sketch")
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let shown = query(&doc, json!({"query": "sketch", "uid": uid}));
    assert_eq!(shown["equations"][0]["y"], format!("h + {second} * x / 10"));
}
