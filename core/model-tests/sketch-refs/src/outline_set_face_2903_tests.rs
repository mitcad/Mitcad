// SPDX-License-Identifier: MIT
//! The outline set of a sketch made on a block's face with its outline
//! (`sketch.create` with `project_face`) and a circle drawn inside the face
//! (mitcad#2903, GitHub mitcad/Mitcad#908): the disc alone, the face's
//! leftover left out as a face-bounded region is. Extrude starts with the
//! outline set; with the face less the disc, Cut through the block left a
//! plug and Intersect a hole, as if the two were swapped. With the mock
//! kernel.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, TopoName};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The block's region in Sketch1 and its top face.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const FACE: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

/// A 60 x 40 block 20 high (Sketch1 F1, Extrude1 F2), with the mock's
/// geometry of its top face: its edges (the face-bounded regions), its
/// outline (Project of the face) and each edge's line.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let top: FaceName = FACE.parse().unwrap();
    let region: RegionKey = REGION.parse().unwrap();
    let c = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    let edges: Vec<(EdgeName, Curve3)> = region
        .segments()
        .enumerate()
        .map(|(i, segment)| {
            let side = FaceName::side(mitcad_model::ids::FeatureUid(2), segment.clone());
            let (a, b) = (c[i], c[(i + 1) % 4]);
            let line = Curve3::Line {
                start: [a[0], a[1], 20.0],
                end: [b[0], b[1], 20.0],
            };
            (EdgeName::new(top.clone(), side), line)
        })
        .collect();
    let kernel = doc.kernel();
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(top.to_string(), edges.clone());
    *kernel.curves.borrow_mut() = edges.iter().map(|(_, c)| c.clone()).collect();
    let mut named = kernel.named_curves.borrow_mut();
    for (edge, curve) in edges {
        named.insert(TopoName::Edge(edge).to_string(), curve);
    }
    drop(named);
    doc
}

#[test]
fn a_circle_drawn_inside_a_face_is_the_outline_set_with_or_without_the_outline() {
    let mut doc = block();
    // F3 without the face's outline, F4 with it, as the app makes them.
    for project_face in [false, true] {
        command(
            &mut doc,
            json!({"cmd": "sketch.create", "plane": {"face": FACE},
                   "project_face": project_face}),
        );
    }
    for uid in ["F3", "F4"] {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_circle", "sketch": uid, "center": [30, 20], "diameter": 10}),
        );
    }
    for uid in ["F3", "F4"] {
        let sketch = query(&doc, json!({"query": "sketch", "uid": uid}));
        let regions = sketch["regions"].as_array().unwrap();
        assert_eq!(regions.len(), 2, "{uid}: {sketch}");
        let disc = regions
            .iter()
            .find(|r| r["loops"].as_array().unwrap().len() == 1)
            .unwrap_or_else(|| panic!("{uid}: no disc in {sketch}"))["key"]
            .as_str()
            .unwrap()
            .to_owned();
        // The disc alone is the outline set: what Extrude starts with.
        assert_eq!(sketch["outline_set"], json!([disc]), "{uid}: {sketch}");
        assert_eq!(sketch["curves_cross"], json!(false), "{uid}: {sketch}");
        let profiles = query(&doc, json!({"query": "profiles", "sketch": uid}));
        let rows = profiles.as_array().unwrap();
        assert_eq!(rows.len(), 2, "{uid}: {profiles}");
        for row in rows {
            if row["region"] == json!(disc) {
                assert_eq!(row["outline"], json!(true), "{uid}: {row}");
            } else {
                // The face less the disc: no member and no hole, as a
                // face-bounded region (Show profiles fills it as before).
                assert!(row.get("outline").is_none(), "{uid}: {row}");
            }
        }
    }
}

#[test]
fn the_face_outline_alone_stays_the_outline_set() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}, "project_face": true}),
    );
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F3"}));
    let regions = sketch["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{sketch}");
    assert_eq!(
        sketch["outline_set"],
        json!([regions[0]["key"]]),
        "{sketch}"
    );
}
