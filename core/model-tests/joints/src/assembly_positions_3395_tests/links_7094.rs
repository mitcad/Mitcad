// SPDX-License-Identifier: MIT
//! What reads the links of a sketch keeps the saved Position they name
//! (mitcad#7094): Convert to Unlinked Sketch Geometry on a face seen in a
//! Position.

use serde_json::{Value, json};

use super::{Carriage, carriage, face, query, square};
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::topo::EdgeName;

/// The edges of the carriage's top face with their lines, in the order
/// around it.
fn top_edges(rig: &Carriage) -> Vec<(EdgeName, Curve3)> {
    let shape = rig.doc.body_shape(rig.carriage_body).unwrap();
    let top = shape.faces.iter().find(|f| f.role == "end").unwrap();
    let edges: Vec<(EdgeName, Curve3)> = shape
        .faces
        .iter()
        .filter(|f| f.role == "side")
        .map(|side| EdgeName::new(top.clone(), side.clone()))
        .zip(square(10.0))
        .collect();
    assert_eq!(edges.len(), 4);
    edges
}

fn sketch(rig: &Carriage, uid: FeatureUid) -> Value {
    query(&rig.doc, json!({"query": "sketch", "uid": uid.to_string()}))
}

/// The slide at 40 mm in Low and at 120 mm in High, at 0 in the design.
fn with_positions() -> Carriage {
    let mut rig = carriage();
    for (name, tx) in [("Low", 40.0), ("High", 120.0)] {
        rig.drive(tx);
        rig.run(json!({"cmd": "capture_assembly_position", "name": name}));
    }
    rig.drive(0.0);
    rig
}

/// A sketch on the carriage's top face as Low has it: the profile its edges
/// bound converts to lines on those edges, not where the design has the
/// carriage now, so it stays the one profile there is.
#[test]
fn a_face_seen_in_a_position_converts_where_the_position_has_it() {
    let mut rig = with_positions();
    let edges = top_edges(&rig);
    let top = face(&rig.doc, rig.carriage_body, "end");
    {
        let kernel = rig.doc.kernel();
        kernel
            .face_boundaries
            .borrow_mut()
            .insert(top.clone(), edges.clone());
        let mut named = kernel.named_curves.borrow_mut();
        for (edge, curve) in edges {
            named.insert(edge.to_string(), curve);
        }
    }
    // The link of a projection in Low, as the plane's.
    rig.project(Some("Low"));
    let link = sketch(&rig, rig.sketch)["projections"][0]["link"].clone();
    assert!(link["position"].is_u64(), "{link}");
    rig.doc.activate_component(rig.chassis_component).unwrap();
    let made = rig.run(json!({"cmd": "add_feature", "def": {
        "type": "sketch", "plane": {"face": top, "body": rig.carriage_body},
        "plane_link": link}}));
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let on_face: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(rig.doc.status(on_face), Some(&FeatureStatus::Ok));
    let before = sketch(&rig, on_face);
    let regions = before["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{before}");
    assert_eq!(regions[0]["face_bounded"], true, "{before}");

    let converted = rig.run(json!({"cmd": "sketch.convert_projected",
                                   "sketch": on_face.to_string(),
                                   "profiles": [regions[0]["key"]]}));
    let lines = converted["converted"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|id| id.as_str().unwrap().starts_with('c'))
        .count();
    assert_eq!(lines, 4, "{converted}");
    let after = sketch(&rig, on_face);
    let regions = after["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "converted beside the face: {after}");
    assert!(
        (regions[0]["area"].as_f64().unwrap() - 100.0).abs() < 1e-6,
        "{after}"
    );
}
