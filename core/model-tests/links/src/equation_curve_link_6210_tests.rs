// SPDX-License-Identifier: MIT
//! An Equation Curve of a sketch that another design links or a saved
//! component freezes, after a change of its parameter alone, with no edit of
//! the sketch (mitcad#6210), with the mock kernel: both have the curve as it
//! is drawn now, not as the last sketch edit left it.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::sketch::{EntityKind, Ref};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, FileFormat, InsertOptions, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The parameter `h`, 4 mm, and an Equation Curve of it in `sketch`, right
/// of what else is there: from (20, h) to (30, 1.5 h). Its points.
fn draw(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> Vec<EntityUid> {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "4 mm"}),
    );
    let made = command(
        doc,
        json!({"cmd": "sketch.equation_curve", "sketch": sketch, "y": "h * x / 20",
               "start": 20, "end": 30}),
    );
    made["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().parse::<Ref>().unwrap().uid())
        .collect()
}

/// Where `sketch` stores `points`.
fn stored(doc: &Document<MockKernel>, sketch: FeatureUid, points: &[EntityUid]) -> Vec<[f64; 2]> {
    let FeatureDef::Sketch(def) = &doc.feature(sketch).unwrap().def else {
        panic!("{sketch} is not a sketch");
    };
    points
        .iter()
        .map(|id| match def.entity(*id).map(|e| &e.kind) {
            Some(EntityKind::Point { at }) => *at,
            other => panic!("{id:?} is no point: {other:?}"),
        })
        .collect()
}

/// `points` lie on the curve with `h` mm.
#[track_caller]
fn drawn_with(points: &[[f64; 2]], h: f64) {
    assert!(points.len() >= 8, "{points:?}");
    for p in points {
        assert!((p[1] - h * p[0] / 20.0).abs() < 1e-6, "{p:?} with h = {h}");
    }
}

/// The one sketch of `component`.
fn sketch_of(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.features()
        .find(|f| f.component == component && matches!(f.def, FeatureDef::Sketch(_)))
        .expect("a sketch")
        .uid
}

#[test]
fn a_linked_equation_curve_is_the_one_drawn_after_a_parameter_change() {
    let dir = mitcad_model::testing::unique_temp_path("6210-equation-link");
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    let file = designs.join("curve.mitcad");

    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let points = draw(&mut source, sketch);
    source.save_file(&file, FileFormat::Project).unwrap();

    let mut part = Document::new(MockKernel::default());
    let options = InsertOptions {
        base: Some(designs.clone()),
        ..InsertOptions::default()
    };
    let (component, _) = part
        .insert_component(file.to_str().unwrap(), &options)
        .unwrap();
    drawn_with(&stored(&part, sketch_of(&part, component), &points), 4.0);

    // The parameter alone: the file's sketch stores the old curve.
    command(
        &mut source,
        json!({"cmd": "set_parameter", "name": "h", "expression": "8 mm"}),
    );
    drawn_with(&stored(&source, sketch, &points), 4.0);
    source.save_file(&file, FileFormat::Project).unwrap();
    let updated = part.update_link(Some(component), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [component], "{:?}", updated.messages);
    drawn_with(&stored(&part, sketch_of(&part, component), &points), 8.0);
}

/// Save Component as Design of a component whose Extrude takes a region of
/// another component's sketch: the sketch frozen in the new design has the
/// Equation Curve beside the region as it is drawn now.
#[test]
fn a_frozen_profile_sketch_has_the_curve_as_drawn_after_a_parameter_change() {
    let mut doc = Document::new(MockKernel::default());
    let place = |doc: &mut Document<MockKernel>, name: &str| -> (ComponentUid, OccurrenceUid) {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        doc.create_component(Some(name), Transform::IDENTITY, true)
            .unwrap()
    };
    let (_, support) = place(&mut doc, "Support");
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region
        .to_string();
    let points = draw(&mut doc, sketch);
    let (user, target) = place(&mut doc, "User");
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": region,
                             "link": {"source": support.to_string(),
                                      "target": target.to_string()}}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    let extrude: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(extrude), Some(&FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "h", "expression": "8 mm"}),
    );
    drawn_with(&stored(&doc, sketch, &points), 4.0);

    let dir = mitcad_model::testing::unique_temp_path("6210-equation-frozen");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("user.mitcad");
    doc.save_component_as_design(user, &path, &SaveComponentOptions::default())
        .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let design = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    let frozen = sketch_of(&design, ComponentUid::ROOT);
    drawn_with(&stored(&design, frozen, &points), 8.0);
}
