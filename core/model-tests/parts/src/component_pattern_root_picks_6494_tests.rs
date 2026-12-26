// SPDX-License-Identifier: MIT
//! Patterns of components in a component below the root whose axis, path,
//! plane or followed pattern is picked in the root (mitcad#6494): the
//! panel writes the root's path `""` with the pick, and the model reads it
//! in the design's coordinates and carries it into the pattern's
//! component. Without a path it is the component's own geometry, as before.

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn box_def() -> Value {
    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// In the root a sketch whose curve c1 runs along the design's X and a box
/// patterned 30 mm along it. Frame, active, is turned a quarter about Z
/// and 60 mm along Y, so that its (x, y) is the design's (-y, x + 60); in
/// it Pin at (25, 0), the design's (0, 85), with a 10 mm box.
struct Design {
    doc: Document<MockKernel>,
    sketch: FeatureUid,
    row: FeatureUid,
    pin: ComponentUid,
    pin_path: String,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap();
    let block = add(&mut doc, box_def());
    let row = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "bodies", "bodies": [format!("{block}.b0")]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 30},
               "distance_type": "spacing"}),
    );
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let (frame, frame_occurrence) = doc
        .create_component(
            Some("Frame"),
            Transform::translation([0.0, 60.0, 0.0]).after(&quarter),
            true,
        )
        .unwrap();
    let (pin, pin_occurrence) = doc
        .create_component(Some("Pin"), Transform::translation([25.0, 0.0, 0.0]), true)
        .unwrap();
    add(&mut doc, box_def());
    doc.activate_component(frame).unwrap();
    Design {
        doc,
        sketch,
        row,
        pin,
        pin_path: format!("{frame_occurrence}/{pin_occurrence}"),
    }
}

impl Design {
    /// A pattern of Pin with these fields.
    fn pattern(&self, kind: &str, fields: &Value) -> Value {
        let mut value = json!({"type": kind,
            "objects": {"type": "components", "occurrences": [self.pin_path]}});
        for (key, field) in fields.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    }

    /// Where the copy the pattern makes is in the design.
    fn copy(&mut self, definition: Value) -> Transform {
        let uid = add(&mut self.doc, definition);
        assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok));
        let copies: Vec<Transform> = self
            .doc
            .instances()
            .into_iter()
            .filter(|i| i.component == self.pin)
            .map(|i| i.transform)
            .filter(|t| !near(t.translation, [0.0, 85.0, 0.0]))
            .collect();
        assert_eq!(copies.len(), 1, "{copies:?}");
        copies[0]
    }

    fn refusal(&mut self, definition: Value) -> String {
        self.doc
            .add_feature(&def(definition), None)
            .unwrap_err()
            .to_string()
    }
}

fn near(found: [f64; 3], wanted: [f64; 3]) -> bool {
    found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() < 1e-6)
}

fn assert_at(copy: &Transform, wanted: [f64; 3]) {
    assert!(near(copy.translation, wanted), "{copy:?} != {wanted:?}");
}

#[test]
fn a_direction_of_the_root_runs_along_the_designs_axis() {
    let fields = |direction: Value| {
        json!({"direction1": direction,
        "distance_type": "spacing"})
    };
    let mut d = design();
    let of_root = d.pattern(
        "rectangular_pattern",
        &fields(json!({"axis": "x", "occurrence": "", "quantity": 2, "distance": 20})),
    );
    assert_at(&d.copy(of_root), [20.0, 85.0, 0.0]);

    // Without a path: Frame's own X, the design's Y.
    let mut d = design();
    let own = d.pattern(
        "rectangular_pattern",
        &fields(json!({"axis": "x", "quantity": 2, "distance": 20})),
    );
    assert_at(&d.copy(own), [0.0, 105.0, 0.0]);
}

#[test]
fn an_axis_of_the_root_is_where_the_design_has_it_and_is_kept() {
    let mut d = design();
    let definition = d.pattern(
        "circular_pattern",
        &json!({"axis": "z", "axis_occurrence": "", "quantity": 2, "angle": TAU}),
    );
    // Half a turn about the design's origin, not about Frame's.
    assert_at(&d.copy(definition), [0.0, -85.0, 0.0]);

    let uid = d.doc.features().last().unwrap().uid;
    let answer = d
        .doc
        .query(&json!({"query": "feature", "uid": uid}).to_string())
        .unwrap();
    let stored: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(stored["def"]["axis_occurrence"], json!(""), "{stored}");
}

#[test]
fn a_path_of_the_root_is_carried_into_the_component() {
    let mut d = design();
    let mut fields = json!({
        "path": {"type": "sketch_curve", "sketch": d.sketch.to_string(), "curve": "c1"},
        "quantity": 2, "distance": 20, "distance_type": "spacing"});
    let unnamed = d.pattern("path_pattern", &fields);
    let error = d.refusal(unnamed);
    assert!(error.contains("not geometry of the component"), "{error}");
    fields["path_occurrence"] = json!("");
    let of_root = d.pattern("path_pattern", &fields);
    assert_at(&d.copy(of_root), [20.0, 85.0, 0.0]);
}

#[test]
fn a_plane_of_the_root_mirrors_across_the_designs_plane() {
    let mut d = design();
    let definition = d.pattern("mirror", &json!({"plane": "yz", "plane_occurrence": ""}));
    let copy = d.copy(definition);
    // Pin's box is at x -10..0, y 85..95; its mirror image at x 0..10.
    let a = copy.apply_point([0.0; 3]);
    let b = copy.apply_point([10.0; 3]);
    let low: [f64; 3] = std::array::from_fn(|i| a[i].min(b[i]));
    let high: [f64; 3] = std::array::from_fn(|i| a[i].max(b[i]));
    assert!(near(low, [0.0, 85.0, 0.0]), "{low:?} {copy:?}");
    assert!(near(high, [10.0, 95.0, 10.0]), "{high:?} {copy:?}");
}

#[test]
fn a_pattern_of_the_root_is_followed_from_a_component() {
    let mut d = design();
    let mut fields = json!({
        "direction1": {"axis": "x", "quantity": 2, "distance": 20},
        "distance_type": "spacing", "follow": {"feature": d.row.to_string()}});
    let unnamed = d.pattern("rectangular_pattern", &fields);
    let error = d.refusal(unnamed);
    assert!(
        error.contains("not in the component it is picked on"),
        "{error}"
    );
    fields["follow"]["occurrence"] = json!("");
    let of_root = d.pattern("rectangular_pattern", &fields);
    assert_at(&d.copy(of_root), [30.0, 85.0, 0.0]);
}
