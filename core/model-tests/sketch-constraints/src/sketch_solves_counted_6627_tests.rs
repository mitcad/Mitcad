// SPDX-License-Identifier: MIT
//! `sketch.add_constraint` and `sketch.add_dimension` solve the sketch
//! twice, the recompute included (mitcad#6627): before the change and with
//! it. The recompute takes the solve the edit finished with; what it shows is
//! what a solve of the stored sketch gives. A parameter set outside the
//! sketch and undo show their own solutions.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::sketch::solve::{Solved, solves_made};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const F1: FeatureUid = FeatureUid(1);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The sketch's solves while the command runs.
fn solves(doc: &mut Document<MockKernel>, value: Value) -> u64 {
    let start = solves_made();
    command(doc, value);
    solves_made() - start
}

/// Two joined lines, neither level nor upright: c4 from the fixed point p1
/// at (0, 0) to p2 at (30, 2), and c5 on to p3 at (33, 20).
fn two_lines() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [0, 0], "fixed": true},
                {"id": "p2", "type": "point", "at": [30, 2]},
                {"id": "p3", "type": "point", "at": [33, 20]},
                {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
                {"id": "c5", "type": "line", "start": "p2", "end": "p3"}],
            "constraints": [], "dimensions": []}}),
    );
    doc
}

fn horizontal() -> Value {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1",
           "constraint": {"type": "horizontal", "line": "c4"}})
}

fn length(line: &str, value: f64) -> Value {
    json!({"cmd": "sketch.add_dimension", "sketch": "F1",
           "dimension": {"type": "length", "line": line}, "value": value})
}

/// The evaluation's solve, which is what a solve of the stored sketch with
/// the parameters' values gives: the positions and the status.
fn shown(doc: &Document<MockKernel>) -> Solved {
    let shown = doc.evaluated_solve(F1).expect("the sketch is evaluated");
    let FeatureDef::Sketch(def) = &doc.feature(F1).unwrap().def else {
        panic!("F1 is a sketch");
    };
    let params = doc.parameters();
    let again = def
        .solve_with(
            &mut |id| params.value(id).ok_or_else(|| "missing".to_owned()),
            &|id| params.name(id),
        )
        .unwrap();
    assert_eq!(shown.points.len(), again.points.len());
    for (id, p) in &shown.points {
        assert!(near(*p, again.points[id]), "p{}: {p:?}", id.0);
    }
    assert_eq!(shown.status, again.status);
    (*shown).clone()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// Where the point `p<id>` is shown.
fn at(solved: &Solved, id: u32) -> [f64; 2] {
    *solved
        .points
        .iter()
        .find(|(p, _)| p.0 == id)
        .unwrap_or_else(|| panic!("no p{id}"))
        .1
}

#[test]
fn a_constraint_and_a_dimension_solve_the_sketch_twice_each() {
    let mut doc = two_lines();
    let free = shown(&doc);
    let made = solves(&mut doc, horizontal());
    assert!((1..=2).contains(&made), "the constraint: {made} solves");
    let level = shown(&doc);
    assert!(at(&level, 2)[1].abs() < 1e-9, "{:?}", at(&level, 2));
    assert_eq!(level.status.dof + 1, free.status.dof);

    let made = solves(&mut doc, length("c4", 40.0));
    assert!((1..=2).contains(&made), "the dimension: {made} solves");
    let long = shown(&doc);
    assert!(near(at(&long, 2), [40.0, 0.0]), "{:?}", at(&long, 2));
    assert_eq!(long.status.dof + 1, level.status.dof);

    // Set outside the sketch: solved with the new value.
    let made = solves(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d1", "value": 50}),
    );
    assert!(made >= 1);
    let set = shown(&doc);
    assert!(near(at(&set, 2), [50.0, 0.0]), "{:?}", at(&set, 2));
    // Undo goes back through each.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc), long);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc), level);
}

#[test]
fn a_sketch_with_an_offset_shows_what_its_stored_sketch_solves_to() {
    let mut doc = two_lines();
    command(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c4", "c5"],
               "distance": 2}),
    );
    shown(&doc);
    command(&mut doc, horizontal());
    shown(&doc);
    command(&mut doc, length("c5", 25.0));
    let solved = shown(&doc);
    let (a, b) = (at(&solved, 2), at(&solved, 3));
    assert!(((a[0] - b[0]).hypot(a[1] - b[1]) - 25.0).abs() < 1e-9);
    // Dragged, the offset follows its source.
    command(
        &mut doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p2", "to": [35, 0]}),
    );
    shown(&doc);
}

#[test]
fn a_refused_dimension_leaves_the_sketch_as_it_was() {
    let mut doc = two_lines();
    command(&mut doc, length("c4", 40.0));
    let before = shown(&doc);
    let refused = doc.command(&length("c4", 45.0).to_string());
    assert!(refused.is_err());
    assert_eq!(shown(&doc), before);
    // The next edit starts from the sketch, not from the refused one.
    command(&mut doc, horizontal());
    assert!(near(at(&shown(&doc), 2), [40.0, 0.0]));
}
