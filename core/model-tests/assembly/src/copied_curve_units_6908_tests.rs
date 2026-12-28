// SPDX-License-Identifier: MIT
//! Equation curves copied into a design with other default units
//! (mitcad#6908), with the mock kernel: a component of a millimetre design
//! with a sketch's Equation Curve and a 3D one, whose formulas and ranges
//! have numbers without units, copied into an inch design. The curves keep
//! their shape there, follow the parameters that came along, and go on doing
//! so after a save, an edit, a change of units and another copy.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::intersection_curve::curve_polyline;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{FeatureStatus, expr::LengthUnit};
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

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// The features with a curve of `component`: the sketch and the 3D one.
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

/// The points of the curves of `component`, mm: the fit points of the
/// sketch's, those along the 3D one. Both are drawn without a word.
#[track_caller]
fn points(doc: &Document<MockKernel>, component: ComponentUid) -> [Vec<[f64; 3]>; 2] {
    let [sketch, curve] = curves_of(doc, component);
    for uid in [sketch, curve] {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    }
    let shown = query(doc, json!({"query": "sketch", "uid": sketch}));
    let entities = shown["entities"].as_array().unwrap();
    let spline = entities
        .iter()
        .find(|e| e["type"] == "fitted_spline")
        .unwrap_or_else(|| panic!("no curve in {shown}"));
    let flat = spline["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let at = &entities.iter().find(|e| e["id"] == *p).unwrap()["at"];
            [at[0].as_f64().unwrap(), at[1].as_f64().unwrap(), 0.0]
        })
        .collect();
    [
        flat,
        curve_polyline(&doc.feature_curve(curve).expect("a curve")),
    ]
}

/// Whether two curves run through the same points.
#[track_caller]
fn same(a: &[Vec<[f64; 3]>; 2], b: &[Vec<[f64; 3]>; 2]) {
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(b) {
            assert!((0..3).all(|i| (p[i] - q[i]).abs() < 1e-9), "{p:?} {q:?}");
        }
    }
}

/// The curves end where their formulas do with `h` mm: the sketch's at
/// (10, 5 + h), the 3D one at (10, h, 25).
#[track_caller]
fn ends_with(points: &[Vec<[f64; 3]>; 2], h: f64) {
    for (points, end) in points.iter().zip([[10.0, 5.0 + h, 0.0], [10.0, h, 25.0]]) {
        let last = points.last().unwrap();
        assert!(
            (0..3).all(|i| (last[i] - end[i]).abs() < 1e-6),
            "{last:?} {end:?}"
        );
    }
}

/// A millimetre design whose component has `y = x^2 / 20 + h` over 0 to 10
/// in a sketch and `(t, h, 2 t + 5)` over 0 to `n` in space.
fn design() -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("h", "4 mm"), ("n", "10")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let (component, _) = doc
        .create_component(Some("Curves"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": sketch["uid"],
               "y": "x^2 / 20 + h", "start": "0", "end": "10"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "equation_curve",
               "x": "t", "y": "h", "z": "2 * t + 5", "start": 0, "end": "n",
               "variable_unit": "length"}}),
    );
    (doc, component)
}

/// An empty design in `unit` with a copy of `source` in it: the design and
/// the component that holds the curves.
fn copied_into(
    source: &Document<MockKernel>,
    unit: LengthUnit,
) -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_units(unit).unwrap();
    doc.add_component_copy(
        source,
        Some("Copy"),
        ComponentUid::ROOT,
        Transform::IDENTITY,
    )
    .unwrap();
    let component = doc
        .features()
        .find(|f| matches!(f.def, FeatureDef::EquationCurve(_)))
        .expect("the copied curve")
        .component;
    (doc, component)
}

#[test]
fn curves_copied_into_an_inch_design_keep_their_shape_and_follow_their_parameters() {
    let (mut source, original) = design();
    let drawn = points(&source, original);
    ends_with(&drawn, 4.0);
    let (mut doc, copy) = copied_into(&source, LengthUnit::Inch);
    same(&points(&doc, copy), &drawn);

    // A changed parameter there: as the same change in the first design.
    set(&mut doc, "h", "6 mm");
    set(&mut source, "h", "6 mm");
    let followed = points(&source, original);
    ends_with(&followed, 6.0);
    same(&points(&doc, copy), &followed);

    // Saved and opened, and drawn again from the formulas.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    same(&points(&opened, copy), &followed);
    set(&mut opened, "h", "4 mm");
    same(&points(&opened, copy), &drawn);
}

#[test]
fn copied_curves_keep_their_units_when_edited_and_copied_on() {
    let (source, original) = design();
    let drawn = points(&source, original);
    let (mut doc, copy) = copied_into(&source, LengthUnit::Inch);
    let [sketch, curve] = curves_of(&doc, copy);

    // The units are told beside the formulas, which are as written.
    let units = json!({"length": "mm", "angle": "deg"});
    let shown = query(&doc, json!({"query": "sketch", "uid": sketch}));
    let record = &shown["equations"][0];
    assert_eq!(record["expression_units"], units);
    assert_eq!(record["y"], "x^2 / 20 + h");
    assert_eq!(record["end"], "10");
    let def = query(&doc, json!({"query": "feature", "uid": curve}))["def"].clone();
    assert_eq!(def["expression_units"], units);
    assert_eq!(def["z"], "2 * t + 5");
    // The first design's own curves have none.
    let [own, _] = curves_of(&source, original);
    let shown = query(&source, json!({"query": "sketch", "uid": own}));
    assert!(shown["equations"][0].get("expression_units").is_none());

    // Another change of this design's units does not reach them.
    doc.set_units(LengthUnit::Metre).unwrap();
    same(&points(&doc, copy), &drawn);

    // Copied on into a third design, and pasted there as a new component.
    let (mut third, again) = copied_into(&doc, LengthUnit::Foot);
    same(&points(&third, again), &drawn);
    let occurrence = third
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.component == again)
        .expect("the copy is placed")
        .uid;
    let (pasted, _) = third.paste_new(occurrence, None).unwrap();
    same(&points(&third, pasted), &drawn);

    // A new formula is read in the curve's units, as a copied parameter's
    // new expression is in the parameter's.
    let id = record["curve"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_equation_curve", "sketch": sketch, "curve": id,
               "y": "x^2 / 10 + h"}),
    );
    let [flat, _] = points(&doc, copy);
    let last = flat.last().unwrap();
    assert!(
        (last[0] - 10.0).abs() < 1e-6 && (last[1] - 14.0).abs() < 1e-6,
        "{last:?}"
    );
}
