// SPDX-License-Identifier: MIT
//! The `bodies` query's `kind` for every body (mitcad#4534, GitHub
//! mitcad/Mitcad#1472): `solid`, `sheet` (a surface body) or `mesh`, by
//! which the Browser draws a body's icon. It follows the body as it is at
//! the marker: a Thicken's new body is a solid, and undo takes it away.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{Block, block, def, top_edge};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Each body's uid, `kind` and `mesh` (null: none), in the query's order.
fn kinds(doc: &Document<MockKernel>, asked: Value) -> Vec<(String, Value, Value)> {
    query(doc, asked)
        .as_array()
        .unwrap()
        .iter()
        .map(|body| {
            (
                body["uid"].as_str().unwrap().to_owned(),
                body["kind"].clone(),
                body["mesh"].clone(),
            )
        })
        .collect()
}

fn mesh_body() -> ImportBody<MockShape> {
    ImportBody {
        name: Some("Scan".to_owned()),
        color: None,
        // The mock kernel's mesh body: its history names a mesh.
        shape: MockShape::imported("mesh triangles", 4),
        face_colors: Vec::new(),
    }
}

/// A block (a solid), a ruled surface off its top edges (a surface body)
/// and an inserted mesh body: the document and the three bodies.
fn solid_surface_and_mesh() -> (Document<MockKernel>, [BodyUid; 3]) {
    let Block {
        mut doc,
        extrude,
        region,
        body: solid,
        ..
    } = block();
    let edges: Vec<String> = (0..4)
        .map(|i| top_edge(extrude, 1, &region, i).to_string())
        .collect();
    let ruled = doc
        .add_feature(
            &def(
                json!({"type": "ruled_surface", "body": solid, "edges": edges,
                        "face": format!("F2:end({region})"), "distance": 5,
                        "mode": "tangent"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(ruled).is_some_and(|s| s.is_ok()));
    let mesh = doc
        .add_base_feature(BaseInput::new(vec![mesh_body()]))
        .unwrap()
        .feature
        .uid;
    let bodies = [solid, BodyUid::new(ruled, 0), BodyUid::new(mesh, 0)];
    (doc, bodies)
}

/// The three bodies' expected rows: a solid, a surface body and a mesh body.
fn three(bodies: &[BodyUid; 3]) -> Vec<(String, Value, Value)> {
    vec![
        (bodies[0].to_string(), json!("solid"), Value::Null),
        (bodies[1].to_string(), json!("sheet"), Value::Null),
        (bodies[2].to_string(), json!("mesh"), json!(true)),
    ]
}

#[test]
fn every_body_says_whether_it_is_a_solid_a_surface_or_a_mesh() {
    let (doc, bodies) = solid_surface_and_mesh();
    // Asked for nothing more: the kind is there, and `mesh` stays for its
    // users on the mesh body only.
    // (The mock kernel measures no mass properties, so `properties`, which
    // gave the kind before, is not asked here; both read the same kind.)
    assert_eq!(kinds(&doc, json!({"query": "bodies"})), three(&bodies));
}

#[test]
fn a_thickened_surface_s_new_body_is_a_solid_until_undone() {
    let (mut doc, bodies) = solid_surface_and_mesh();
    let thickened = doc
        .add_feature(
            &def(
                json!({"type": "thicken", "bodies": [bodies[1]], "thickness": 2,
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(thickened).is_some_and(|s| s.is_ok()));
    let mut expected = three(&bodies);
    expected.push((
        BodyUid::new(thickened, 0).to_string(),
        json!("solid"),
        Value::Null,
    ));
    assert_eq!(kinds(&doc, json!({"query": "bodies"})), expected);
    // Undo takes the solid away; the surface is a surface still.
    doc.undo().expect("the Thicken's undo step");
    assert_eq!(kinds(&doc, json!({"query": "bodies"})), three(&bodies));
}
