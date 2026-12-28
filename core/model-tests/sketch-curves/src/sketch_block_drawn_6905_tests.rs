// SPDX-License-Identifier: MIT
//! Sketch blocks after a change of a parameter alone, with no edit of the
//! sketch (mitcad#6905), through the JSON api: the stored definition keeps
//! the geometry as the last edit left it, and the block commands take it as
//! it is drawn now. Create Block of an Equation Curve and of a dimensioned
//! line, their default base points with them, and Finish Block of a block
//! edited while the parameter changed.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::sketch::{Entity, EntityKind};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::SketchBlocksCommands;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

fn at(entities: &[Entity], id: EntityUid) -> [f64; 2] {
    match entities.iter().find(|e| e.id == id).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => *at,
        other => panic!("{id:?} is no point: {other:?}"),
    }
}

/// The points of the one fit point spline among `entities`.
fn curve_points(entities: &[Entity]) -> Vec<[f64; 2]> {
    entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::FittedSpline { points, .. } => {
                Some(points.iter().map(|p| at(entities, *p)).collect())
            }
            _ => None,
        })
        .expect("a fit point spline")
}

/// The ends of the one line of `entities` that is no construction line.
fn line_ends(entities: &[Entity]) -> [[f64; 2]; 2] {
    entities
        .iter()
        .find_map(|e| match e.kind {
            EntityKind::Line { start, end, .. } if !e.construction && e.axis.is_none() => {
                Some([at(entities, start), at(entities, end)])
            }
            _ => None,
        })
        .expect("a line")
}

/// The entities sketch `uid` stores.
fn stored(doc: &Document<MockKernel>, uid: &str) -> Vec<Entity> {
    match &doc.feature(uid.parse().unwrap()).unwrap().def {
        FeatureDef::Sketch(def) => def.entities.clone(),
        _ => panic!("{uid} is not a sketch"),
    }
}

/// `points`, seen from `base`, lie on the curve with `h` mm, its ends at
/// x = 0 and x = 10.
#[track_caller]
fn drawn_with(points: &[[f64; 2]], base: [f64; 2], h: f64) {
    assert!(points.len() >= 8, "{points:?}");
    let height = |x: f64| h * (1.0 + x * x / 100.0);
    for p in points {
        let p = [p[0] + base[0], p[1] + base[1]];
        assert!(near(p, [p[0], height(p[0])]), "{p:?} with h = {h}");
    }
    let last = points[points.len() - 1];
    assert!(
        near([points[0][0] + base[0], last[0] + base[0]], [0.0, 10.0]),
        "{points:?}"
    );
}

#[track_caller]
fn works(doc: &Document<MockKernel>, uid: &str) {
    let uid: FeatureUid = uid.parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

/// The reported case: the block and the sketch have the curve as it is
/// drawn now, the block's base point at its start.
#[test]
fn a_block_of_an_equation_curve_is_the_curve_as_drawn_after_a_parameter_change() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "8 mm"}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "h * (1 + x^2 / 100)",
               "start": 0, "end": 10}),
    );
    set(&mut doc, "h", "4 mm");
    drawn_with(&curve_points(&stored(&doc, "F1")), [0.0, 0.0], 8.0);

    command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [made["curve"]]}),
    );
    let content = &doc.sketch_blocks()[0].content.entities;
    drawn_with(&curve_points(content), [0.0, 4.0], 4.0);
    assert!(near(curve_points(content)[0], [0.0, 0.0]), "the base point");
    drawn_with(&curve_points(&stored(&doc, "F1")), [0.0, 0.0], 4.0);
    works(&doc, "F1");
}

/// A line whose length a parameter gives: the block has the length of now.
#[test]
fn a_block_of_a_dimensioned_line_has_the_length_as_drawn_after_a_parameter_change() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "w", "expression": "20 mm"}),
    );
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [5, 5], "end": [25, 5]}),
    )["made"][0]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "value": "w",
               "dimension": {"type": "length", "line": line}}),
    );
    set(&mut doc, "w", "50 mm");
    let length = |[a, b]: [[f64; 2]; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    assert!((length(line_ends(&stored(&doc, "F1"))) - 20.0).abs() < 1e-6);

    command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [line]}),
    );
    let ends = line_ends(&doc.sketch_blocks()[0].content.entities);
    assert!((length(ends) - 50.0).abs() < 1e-6, "{ends:?}");
    assert!(near(ends[0], [0.0, 0.0]), "the base point: {ends:?}");
    let ends = line_ends(&stored(&doc, "F1"));
    assert!((length(ends) - 50.0).abs() < 1e-6, "{ends:?}");
    works(&doc, "F1");
}

/// A curve drawn while a block is edited in a sketch of its own, the
/// parameter then changed: Finish Block takes it as drawn, and the block's
/// instance in the other sketch follows.
#[test]
fn a_finished_block_is_the_geometry_as_drawn_after_a_parameter_change() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "8 mm"}),
    );
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [2, -5], "end": [12, -5]}),
    )["made"][0]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [line], "name": "Rib"}),
    );
    let opened = command(
        &mut doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": opened["sketch"],
               "y": "h * (1 + x^2 / 100)", "start": 0, "end": 10}),
    );
    set(&mut doc, "h", "4 mm");
    command(&mut doc, json!({"cmd": "finish_sketch_block"}));
    let content = &doc.sketch_blocks()[0].content.entities;
    drawn_with(&curve_points(content), [0.0, 0.0], 4.0);
    // The instance's base point is the line's start, (2, -5).
    drawn_with(&curve_points(&stored(&doc, "F1")), [-2.0, 5.0], 4.0);
    works(&doc, "F1");
}
