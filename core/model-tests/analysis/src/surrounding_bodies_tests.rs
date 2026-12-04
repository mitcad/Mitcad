// SPDX-License-Identifier: MIT
//! The `surrounding_bodies` query (mitcad#3114, GitHub mitcad/Mitcad#989)
//! on the mock kernel (`MockKernel::measures_selections`: the closest
//! points of the bodies' boxes): the bodies at most 1 mm from a body (a
//! touching one and one 0.8 mm away, not one 1.5 mm away), the nearest
//! first, with another distance; a hidden body listed as hidden and its
//! visibility left as it is; a component placed twice answered for the
//! occurrence given, each placement its own surroundings; the boxes far
//! apart left unmeasured; and the refusals: a body placed twice without
//! its occurrence, an occurrence that does not place it, a body that is
//! not there, a negative distance. The exact distances of the OCCT kernel
//! (a long tilted part whose box holds the body) are the ctest
//! `cli.surrounding_bodies`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-9;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn new_design() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    doc
}

/// A 10 mm cube with its corner at (`x`, `y`, 0) of the active
/// component, a new body; its uid.
fn cube(doc: &mut Document<MockKernel>, x: f64, y: f64) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, y],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    format!("{}.b0", added["uid"].as_str().unwrap())
}

/// The listed bodies as (body, occurrence, visible, distance).
fn listed(answer: &Value) -> Vec<(String, String, bool, f64)> {
    answer["bodies"]
        .as_array()
        .unwrap_or_else(|| panic!("no bodies: {answer}"))
        .iter()
        .map(|b| {
            (
                b["body"].as_str().unwrap().to_owned(),
                b["occurrence"].as_str().unwrap().to_owned(),
                b["visible"].as_bool().unwrap(),
                b["distance"].as_f64().unwrap(),
            )
        })
        .collect()
}

fn assert_listed(answer: &Value, expected: &[(&str, &str, bool, f64)]) {
    let found = listed(answer);
    assert_eq!(found.len(), expected.len(), "{answer}");
    for ((body, occurrence, visible, distance), (eb, eo, ev, ed)) in found.iter().zip(expected) {
        assert_eq!(
            (body.as_str(), occurrence.as_str(), *visible),
            (*eb, *eo, *ev),
            "{answer}"
        );
        assert!(
            (distance - ed).abs() < TOL,
            "{distance} instead of {ed}: {answer}"
        );
    }
}

fn visible_instances(doc: &Document<MockKernel>) -> usize {
    query(doc, json!({"query": "instances"}))
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn bodies_within_a_millimetre_the_nearest_first() {
    let mut doc = new_design();
    let anchor = cube(&mut doc, 0.0, 0.0);
    let far = cube(&mut doc, -11.5, 0.0); // 1.5 mm along -X
    let near = cube(&mut doc, 0.0, 10.8); // 0.8 mm along Y
    let touching = cube(&mut doc, 10.0, 0.0);
    let answer = query(&doc, json!({"query": "surrounding_bodies", "body": anchor}));
    assert_eq!(answer["within"], json!(1.0));
    assert_eq!(answer["anchor"]["body"], json!(anchor));
    assert_eq!(answer["anchor"]["occurrence"], json!(""));
    assert_listed(
        &answer,
        &[
            (touching.as_str(), "", true, 0.0),
            (near.as_str(), "", true, 0.8),
        ],
    );
    // The body 1.5 mm away is not measured: its box is that far too.
    assert_eq!(answer["measured"], json!(2));
    // Within 2 mm it comes in.
    let wider = query(
        &doc,
        json!({"query": "surrounding_bodies", "body": anchor, "within": 2}),
    );
    assert_listed(
        &wider,
        &[
            (touching.as_str(), "", true, 0.0),
            (near.as_str(), "", true, 0.8),
            (far.as_str(), "", true, 1.5),
        ],
    );
}

#[test]
fn a_hidden_body_is_listed_hidden_and_stays_hidden() {
    let mut doc = new_design();
    let anchor = cube(&mut doc, 0.0, 0.0);
    let hidden = cube(&mut doc, 0.0, 10.8);
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": hidden, "visible": false}),
    );
    assert_eq!(visible_instances(&doc), 1);
    let answer = query(&doc, json!({"query": "surrounding_bodies", "body": anchor}));
    assert_listed(&answer, &[(hidden.as_str(), "", false, 0.8)]);
    // Asking changes no visibility.
    assert_eq!(visible_instances(&doc), 1);
}

#[test]
fn each_placement_of_a_component_has_its_own_surroundings() {
    let mut doc = new_design();
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Block"}),
    );
    let first = made["occurrence"].as_str().unwrap().to_owned();
    let block = cube(&mut doc, 0.0, 0.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first,
               "transform": {"translation": [100, 0, 0]}}),
    );
    let second = copied["occurrence"].as_str().unwrap().to_owned();
    // Beside the first placement, and beside the second.
    let by_first = cube(&mut doc, 10.0, 0.0);
    let by_second = cube(&mut doc, 100.0, -10.8);
    let around_first = query(
        &doc,
        json!({"query": "surrounding_bodies", "body": block, "occurrence": first}),
    );
    assert_eq!(around_first["anchor"]["occurrence"], json!(first));
    assert_listed(&around_first, &[(by_first.as_str(), "", true, 0.0)]);
    let around_second = query(
        &doc,
        json!({"query": "surrounding_bodies", "body": block, "occurrence": second}),
    );
    assert_listed(&around_second, &[(by_second.as_str(), "", true, 0.8)]);
    // A root body near the first placement lists the body there.
    let around_root = query(
        &doc,
        json!({"query": "surrounding_bodies", "body": by_first}),
    );
    assert_listed(&around_root, &[(block.as_str(), first.as_str(), true, 0.0)]);
    // Placed twice: which one is needed.
    let error = query_error(&doc, json!({"query": "surrounding_bodies", "body": block}));
    assert!(error.contains("placed more than once"), "{error}");
    // An occurrence that does not place it.
    let error = query_error(
        &doc,
        json!({"query": "surrounding_bodies", "body": by_first, "occurrence": first}),
    );
    assert!(error.contains("does not place"), "{error}");
}

#[test]
fn refused_without_a_body_or_with_a_negative_distance() {
    let mut doc = new_design();
    let anchor = cube(&mut doc, 0.0, 0.0);
    let error = query_error(
        &doc,
        json!({"query": "surrounding_bodies", "body": "F9.b0"}),
    );
    assert!(error.contains("does not exist"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "surrounding_bodies", "body": anchor, "within": -1}),
    );
    assert!(error.contains("0 mm or more"), "{error}");
    // Alone in the design: nothing around it.
    let answer = query(&doc, json!({"query": "surrounding_bodies", "body": anchor}));
    assert_listed(&answer, &[]);
}
