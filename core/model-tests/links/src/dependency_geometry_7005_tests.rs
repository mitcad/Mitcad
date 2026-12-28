// SPDX-License-Identifier: MIT
//! What of its parent a dependency uses (mitcad#7005): the `dependencies`
//! query names the faces, edges and points that a child's definition names
//! on its parent, with the body and the occurrence they were picked at. A
//! constraint on faces of two components' Base bodies, one of them placed
//! twice; a fillet's edges; the face a sketch lies on, of its own component
//! and of another; a profile, which names none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::allow_attachments;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn shift(x: f64) -> Transform {
    Transform::translation([x, 0.0, 0.0])
}

fn key(uid: FeatureUid) -> String {
    format!("feature:{uid}")
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// The branch of `node` among `branches`, at the top level.
fn branch<'a>(branches: &'a Value, node: &str) -> &'a Value {
    branches
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["node"] == node)
        .unwrap_or_else(|| panic!("no {node} in {branches}"))
}

/// A 10 x 10 x 5 block in the active component: its sketch and its extrude.
fn block(doc: &mut Doc) -> (FeatureUid, FeatureUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (sketch, uid)
}

/// The face at `index` of a body, by its name.
fn face(doc: &Doc, body: BodyUid, index: usize) -> String {
    doc.body_shape(body).unwrap().faces[index].to_string()
}

/// The top of a block.
fn top_of(doc: &Doc, body: BodyUid) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "end")
        .unwrap()
        .to_string()
}

#[test]
fn a_constraint_s_inputs_name_their_faces_where_they_were_picked() {
    let mut doc = Document::new(MockKernel::default());
    // Two components of a Base body each, the first one placed twice.
    let mut parts = Vec::new();
    for (name, x) in [("Side module", 0.0), ("Cross member", 100.0)] {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (component, occurrence) = doc.create_component(Some(name), shift(x), true).unwrap();
        block(&mut doc);
        command(
            &mut doc,
            json!({"cmd": "discard_history", "component": component.to_string()}),
        );
        let bodies = doc.component_bodies(component);
        assert_eq!(bodies.len(), 1, "{bodies:?}");
        parts.push((component, occurrence, bodies[0]));
    }
    let [(side, first, side_body), (_, cross, cross_body)] = parts[..] else {
        panic!("two parts");
    };
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(side, ComponentUid::ROOT, shift(200.0))
        .unwrap();
    let side_face = face(&doc, side_body, 0);
    let cross_face = face(&doc, cross_body, 1);
    let constraint = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_constraint_set", "component": "C0", "rows": [
            {"type": "align", "offset": 0,
             "a": {"occurrence": second.to_string(),
                   "geometry": {"body": side_body, "face": side_face}},
             "b": {"occurrence": cross.to_string(),
                   "geometry": {"body": cross_body, "face": cross_face}}}]}),
    ));

    // From the occurrence it places, as the window lists it: the
    // constraint, and under it each Base with only the face it uses.
    let answer = query(
        &doc,
        json!({"query": "dependencies", "of": {"occurrence": second.to_string()},
               "direction": "parents"}),
    );
    let placed = branch(&answer["parents"], &key(constraint));
    assert_eq!(placed["reason"], "positioning", "{answer}");
    assert!(placed.get("geometry").is_none(), "{answer}");
    let on_side = branch(&placed["branches"], &key(side_body.feature));
    assert_eq!(on_side["reason"], "input", "{answer}");
    assert_eq!(on_side["used_by"], json!(constraint), "{answer}");
    assert_eq!(
        on_side["geometry"],
        json!([{"kind": "face", "name": side_face, "body": side_body,
                "source": second.to_string()}]),
        "the second placement, not {first}: {answer}"
    );
    let on_cross = branch(&placed["branches"], &key(cross_body.feature));
    assert_eq!(
        on_cross["geometry"],
        json!([{"kind": "face", "name": cross_face, "body": cross_body,
                "source": cross.to_string()}]),
        "{answer}"
    );
    // Its row's words stay: no placement is added to the reason.
    assert!(on_side.get("source_name").is_none(), "{answer}");

    // Down from the Base: the same geometry on the constraint's branch.
    let down = query(
        &doc,
        json!({"query": "dependencies", "of": {"feature": side_body.feature},
               "direction": "children"}),
    );
    let used = branch(&down["children"], &key(constraint));
    assert_eq!(used["geometry"], on_side["geometry"], "{down}");
}

#[test]
fn a_fillet_names_its_edges_a_sketch_its_face_and_a_profile_nothing() {
    let mut doc = Document::new(MockKernel::default());
    let (profile, block) = block(&mut doc);
    let body = BodyUid::new(block, 0);
    let (a, b) = doc.body_shape(body).unwrap().edges[0].clone();
    let edge = mitcad_model::EdgeName::new(a, b).to_string();
    let top = top_of(&doc, body);
    let sketch = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": body}}),
    ));
    let fillet = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "fillet", "body": body, "edges": [edge], "radius": 1}}),
    ));

    let parents = |of: FeatureUid| {
        query(
            &doc,
            json!({"query": "dependencies", "of": {"feature": of}, "direction": "parents"}),
        )["parents"]
            .clone()
    };
    let of_fillet = parents(fillet);
    let filleted = branch(&of_fillet, &key(block));
    assert_eq!(
        filleted["geometry"],
        json!([{"kind": "edge", "name": edge, "body": body, "source": ""}]),
        "{of_fillet}"
    );
    assert_eq!(filleted["used_by"], json!(fillet));
    // The block takes the sketch's profile: nothing new on that branch.
    let taken = branch(&filleted["branches"], &key(profile));
    assert_eq!(taken["reason"], "profile", "{of_fillet}");
    assert!(
        taken.get("geometry").is_none() && taken.get("used_by").is_none(),
        "{of_fillet}"
    );
    let of_sketch = parents(sketch);
    let lies_on = branch(&of_sketch, &key(block));
    assert_eq!(lies_on["reason"], "plane", "{of_sketch}");
    assert_eq!(
        lies_on["geometry"],
        json!([{"kind": "face", "name": top, "body": body, "source": ""}]),
        "{of_sketch}"
    );
}

#[test]
fn a_sketch_on_another_component_s_face_names_it_at_that_placement() {
    let mut doc = Document::new(MockKernel::default());
    let (a, first) = doc.create_component(Some("A"), shift(100.0), true).unwrap();
    let (_, block) = block(&mut doc);
    let body = BodyUid::new(block, 0);
    let top = top_of(&doc, body);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(a, ComponentUid::ROOT, shift(140.0))
        .unwrap();
    doc.create_component(Some("B"), shift(0.0), true).unwrap();
    allow_attachments(&mut doc);
    let sketch = uid_of(&command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": top, "body": body},
               "occurrence": second.to_string()}),
    ));
    let answer = query(
        &doc,
        json!({"query": "dependencies", "of": {"feature": sketch}, "direction": "parents"}),
    );
    let wanted = json!([{"kind": "face", "name": top, "body": body,
                         "source": second.to_string()}]);
    let lies_on = branch(&answer["parents"], &key(block));
    assert_eq!(
        lies_on["geometry"], wanted,
        "the second placement, not {first}: {answer}"
    );
    // The occurrence it is used at names what is used there too.
    let at = branch(&answer["parents"], &format!("occurrence:{second}"));
    assert_eq!(at["reason"], "used_at", "{answer}");
    assert_eq!(at["geometry"], wanted, "{answer}");
}
