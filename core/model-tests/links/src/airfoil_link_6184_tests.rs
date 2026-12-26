// SPDX-License-Identifier: MIT
//! A design of a sketch with an airfoil linked for its sketch
//! (mitcad#6184), with the mock kernel: the linked sketch is the airfoil as
//! it is drawn now, also when a named thickness changed without an edit of
//! the sketch, so that its curves have other numbers of control points than
//! the ones stored.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid};
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The spline of `curve` as the sketch last solved it.
fn spline(doc: &Document<MockKernel>, sketch: FeatureUid, curve: EntityUid) -> Nurbs {
    let output = doc
        .sketch_output(sketch)
        .unwrap_or_else(|| panic!("{sketch}: {:?}", doc.status(sketch)));
    match output.solved.curves.get(&curve) {
        Some(Curve2::Nurbs(n)) => n.clone(),
        other => panic!("{curve:?} is no spline: {other:?}"),
    }
}

/// `linked` is the same curve as `source`, point by point.
#[track_caller]
fn same(linked: &Nurbs, source: &Nurbs) {
    assert_eq!(linked.control.len(), source.control.len());
    assert_eq!(linked.knots.len(), source.knots.len());
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(
        linked
            .control
            .iter()
            .zip(&source.control)
            .all(|(a, b)| near(a[0], b[0]) && near(a[1], b[1]))
    );
    assert!(
        linked
            .knots
            .iter()
            .zip(&source.knots)
            .all(|(a, b)| near(*a, *b))
    );
}

/// The one sketch of the linked component.
fn linked_sketch(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.features()
        .find(|f| f.component == component && matches!(f.def, FeatureDef::Sketch(_)))
        .unwrap_or_else(|| panic!("no linked sketch"))
        .uid
}

fn save(doc: &Document<MockKernel>, path: &Path) {
    doc.save_file(path, FileFormat::Project).unwrap();
}

#[test]
fn a_linked_airfoil_is_the_one_drawn_after_a_parameter_change() {
    let dir = mitcad_model::testing::unique_temp_path("6184-airfoil-link");
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    let wing_file = designs.join("wing.mitcad");

    let mut wing = Document::new(MockKernel::default());
    command(&mut wing, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        &mut wing,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "profile": {"thickness_ratio": "Thickness = 12 %"}}),
    );
    let curves: Vec<EntityUid> = ["upper", "lower"]
        .iter()
        .map(|name| {
            let name = made["airfoil"][*name].as_str().unwrap();
            name.parse::<Ref>().unwrap().uid()
        })
        .collect();
    let source: FeatureUid = "F1".parse().unwrap();
    let before = spline(&wing, source, curves[0]);
    save(&wing, &wing_file);

    let mut part = Document::new(MockKernel::default());
    let options = InsertOptions {
        base: Some(designs.clone()),
        ..InsertOptions::default()
    };
    let (component, _) = part
        .insert_component(wing_file.to_str().unwrap(), &options)
        .unwrap();
    let linked = linked_sketch(&part, component);
    for curve in &curves {
        same(
            &spline(&part, linked, *curve),
            &spline(&wing, source, *curve),
        );
    }

    // The thickness alone, no edit of the sketch.
    command(
        &mut wing,
        json!({"cmd": "set_parameter", "name": "Thickness", "value": 0.15}),
    );
    let after = spline(&wing, source, curves[0]);
    assert_ne!(
        after.control.len(),
        before.control.len(),
        "the case needs other numbers of points"
    );
    save(&wing, &wing_file);
    let updated = part.update_link(Some(component), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [component], "{:?}", updated.messages);
    let linked = linked_sketch(&part, component);
    for curve in &curves {
        same(
            &spline(&part, linked, *curve),
            &spline(&wing, source, *curve),
        );
    }
    let regions = |doc: &Document<MockKernel>, uid| doc.sketch_output(uid).unwrap().regions.len();
    assert_eq!(regions(&part, linked), 1);
}
