// SPDX-License-Identifier: MIT
//! Designs saved with an explode step whose direction or axis is taken
//! from an occurrence that is gone (mitcad#6658), with the mock kernel: the
//! occurrence deleted, or moved out of the view's component. The design
//! opens, and the steps say that their geometry is gone, as before saving.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A component with a 10 x 10 x 5 block, placed at `at` in the active
/// component, which stays active.
fn part(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]) -> (OccurrenceUid, BodyUid) {
    let active = doc.assembly().active;
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    doc.activate_component(active).unwrap();
    (occurrence, BodyUid::new(feature, 0))
}

/// The view `Apart` of `component`: `moved` along the normal of the top
/// face of `from`'s body, turned about that normal, then moved along y.
fn add_view(
    doc: &mut Document<MockKernel>,
    component: &str,
    moved: &str,
    (from, body): (&str, BodyUid),
) {
    let top = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "end")
        .unwrap()
        .to_string();
    let normal = json!({"occurrence": from, "geometry": {"body": body, "face": top}});
    command(
        doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "component": component, "steps": [
            {"occurrences": [moved], "distance": 10, "direction": normal},
            {"occurrences": [moved], "angle": 90, "axis": normal},
            {"occurrences": [moved], "distance": 7, "direction": "y"}]}),
    );
}

fn views(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "explode_views"}))
}

fn apart(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "explode_view", "name": "Apart"}))
}

/// Whether a step's distance or angle is `value`.
fn does(shown: &Value, step: usize, what: &str, value: f64) -> bool {
    (shown["steps"][step][what].as_f64().unwrap() - value).abs() < 1e-9
}

/// Every step does what it says, and nothing is warned of.
fn assert_whole(doc: &Document<MockKernel>) {
    let shown = apart(doc);
    assert_eq!(shown["warnings"], json!([]), "{shown}");
    assert!(does(&shown, 0, "distance", 10.0), "{shown}");
    assert!(does(&shown, 1, "angle_degrees", 90.0), "{shown}");
}

/// The steps that took the gone geometry do nothing and say so; the step
/// along y still moves its part.
fn assert_gone(doc: &Document<MockKernel>) {
    let shown = apart(doc);
    let said: Vec<&str> = shown["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    assert_eq!(said.len(), 2, "{shown}");
    assert!(
        said[0].starts_with("Apart, Step 1: its direction cannot be found (its geometry is gone"),
        "{shown}"
    );
    assert!(
        said[1].starts_with("Apart, Step 2: its axis cannot be found (its geometry is gone"),
        "{shown}"
    );
    assert!(does(&shown, 0, "distance", 0.0), "{shown}");
    assert!(does(&shown, 1, "angle_degrees", 0.0), "{shown}");
    assert!(does(&shown, 2, "distance", 7.0), "{shown}");
}

/// The design saved and read back, its explode view as it was.
fn read_back(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut copy = Document::from_json(&doc.to_json(), MockKernel::default())
        .unwrap_or_else(|e| panic!("the saved design does not open: {e}"));
    copy.recompute();
    assert_eq!(views(&copy), views(doc));
    assert_eq!(apart(&copy), apart(doc));
    copy
}

#[test]
fn a_design_opens_after_the_occurrence_of_a_steps_axis_is_deleted() {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Lid", [0.0, 0.0, 30.0]);
    let (wall, wall_body) = part(&mut doc, "Wall", [22.0, 0.0, 5.0]);
    add_view(&mut doc, "", "Lid:1", ("Wall:1", wall_body));
    assert_whole(&doc);

    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": wall.to_string()}),
    );
    assert_gone(&doc);
    let mut copy = read_back(&doc);
    assert_gone(&copy);

    // An occurrence made in the design read back is not taken for the one
    // that is gone.
    let (next, _) = part(&mut copy, "Post", [40.0, 0.0, 0.0]);
    assert_ne!(next, wall);
    assert_gone(&copy);

    // Undo brings the geometry back.
    doc.undo();
    assert_whole(&doc);
}

#[test]
fn a_design_opens_after_the_occurrence_of_a_steps_axis_leaves_the_views_component() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    part(&mut doc, "Lid", [0.0, 0.0, 30.0]);
    let (_, bolt_body) = part(&mut doc, "Bolt", [0.0, 0.0, 20.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    add_view(&mut doc, "Frame", "Lid:1", ("Bolt:1", bolt_body));
    assert_whole(&doc);

    command(
        &mut doc,
        json!({"cmd": "reparent_occurrence", "occurrence": "Frame:1/Bolt:1", "parent": ""}),
    );
    assert_gone(&doc);
    assert_gone(&read_back(&doc));

    doc.undo();
    assert_whole(&doc);
}
