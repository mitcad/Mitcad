// SPDX-License-Identifier: MIT
//! A primitive standing on a face of another component's body
//! (mitcad#4306), with the mock kernel: its `links` read the body in its
//! component and move it where the design places it, as a construction
//! plane's do (mitcad#196); without them the face is out of reach; the
//! primitive follows when the occurrence moves; the definition keeps them.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The lowest point of a body.
fn bottom_of(doc: &Document<MockKernel>, body: &str) -> [f64; 3] {
    let shape = doc
        .body_shape(body.parse().unwrap())
        .unwrap_or_else(|| panic!("no body {body}"));
    shape.bounds.expect("bounds").min
}

/// A block (60 x 40 x 20, F2.b0) in a component placed 5 mm up, the root
/// active again, and the block's occurrence.
fn placed_block() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    let (part, _) = doc
        .create_component(Some("Part"), Transform::translation([0.0, 0.0, 5.0]), true)
        .unwrap();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}]),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let occurrence = doc.assembly().occurrences_of(part).next().unwrap().uid;
    (doc, occurrence.to_string())
}

/// A cylinder in the root on the block's top face.
fn cylinder(links: Option<Value>) -> Value {
    let mut def = json!({"type": "cylinder",
        "plane": {"body": "F2.b0", "face": format!("F2:end({REGION})")},
        "center": [0, 0], "diameter": 10, "height": 8, "operation": "new_body"});
    if let Some(links) = links {
        def["links"] = links;
    }
    def
}

#[test]
fn a_cylinder_on_a_face_of_another_component_stands_where_the_design_places_it() {
    let (mut doc, occurrence) = placed_block();
    let links = json!({"F2.b0": {"source": occurrence}});
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": cylinder(Some(links.clone()))}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(feature["def"]["links"], links, "the link is kept");
    // The top face is at z = 20 in the block's component, 25 in the design.
    let body = format!("{uid}.b0");
    assert!((bottom_of(&doc, &body)[2] - 25.0).abs() < 1e-9);
    // The occurrence 10 mm higher takes the cylinder with it.
    doc.set_occurrence_transform(
        occurrence.parse().unwrap(),
        Transform::translation([0.0, 0.0, 15.0]),
        false,
    )
    .unwrap();
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{feature}");
    assert!((bottom_of(&doc, &body)[2] - 35.0).abs() < 1e-9);
}

#[test]
fn without_its_link_a_cylinder_does_not_reach_another_components_face() {
    let (mut doc, _) = placed_block();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": cylinder(None)}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_ne!(feature["status"], "ok", "{feature}");
}
