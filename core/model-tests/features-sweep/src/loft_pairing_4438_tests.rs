// SPDX-License-Identifier: MIT
//! Surface Loft between a chain of a body's edges and another section
//! (mitcad#4438, GitHub mitcad/Mitcad#1517), in documents with the mock
//! kernel:
//! - Reverse Edge Pairing (`reverse_pairing`) reaches the kernel's loft (not
//!   its loft_sheet) also with free ends, and with Perpendicular ends; it is
//!   kept through saving and loading, and left out when off, so that lofts
//!   saved before it open and rebuild the same.
//! - Tangent (Tangent to Face) at a chain of edges reaches the kernel with
//!   the face the edges all bound, or the face it names, kept through saving.
//!
//! The geometry (the lugs untwisted, the takeoff in the face's tangent
//! plane) is checked in `geometry.loft_edge_pairing`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, TopoName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

/// The spec of the last loft the kernel was asked for.
fn last_loft(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("loft ") || spec.starts_with("loft_sheet("))
        .cloned()
        .unwrap_or_default()
}

fn with_fields(mut value: Value, extra: Value) -> Value {
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

/// The 60 x 40 x 20 block (F1, F2) and a sketch of a line (F3) and of a
/// circle (F4) above it.
struct Setup {
    doc: Document<MockKernel>,
    body: BodyUid,
    top: String,
    side: String,
}

fn setup() -> Setup {
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let side = b
        .doc
        .body_shape(b.body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|name| name.contains(":side("))
        .expect("a side face");
    let mut doc = b.doc;
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [0, 0], "end": [60, 0]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 10}),
    );
    Setup {
        doc,
        body: b.body,
        top,
        side,
    }
}

/// Three of the block's top edges, a U round its top, their curves made
/// known to the mock kernel.
fn top_edges(s: &Setup) -> Vec<String> {
    let shape = s.doc.body_shape(s.body).unwrap();
    let top: FaceName = s.top.parse().unwrap();
    let sides: Vec<FaceName> = shape
        .faces
        .iter()
        .filter(|face| face.to_string().contains(":side("))
        .take(3)
        .cloned()
        .collect();
    assert_eq!(sides.len(), 3, "{:?}", shape.faces);
    let corners = [
        [0.0, 0.0, 20.0],
        [60.0, 0.0, 20.0],
        [60.0, 40.0, 20.0],
        [0.0, 40.0, 20.0],
    ];
    let mut names = Vec::new();
    let mut named = s.doc.kernel().named_curves.borrow_mut();
    for (i, side) in sides.into_iter().enumerate() {
        let edge = EdgeName::new(top.clone(), side);
        named.insert(
            TopoName::Edge(edge.clone()).to_string(),
            Curve3::Line {
                start: corners[i],
                end: corners[i + 1],
            },
        );
        names.push(edge.to_string());
    }
    names
}

/// A surface loft from a chain of the block's edges to the line of F3.
fn edge_loft(s: &Setup, edges: &[String], extra: Value) -> Value {
    with_fields(
        json!({"type": "loft", "sections": [
            {"type": "edges", "body": s.body, "edges": edges},
            {"type": "curves", "sketch": "F3", "curves": ["c1"]}],
            "surface": true, "operation": "new_body"}),
        extra,
    )
}

/// The saved definition of the feature.
fn saved(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .cloned()
        .unwrap()
}

fn added(s: &mut Setup, value: Value) -> FeatureUid {
    let uid = s.doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(
        status(&s.doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(&s.doc, uid)
    );
    uid
}

#[test]
fn reverse_edge_pairing_reaches_the_kernels_loft_and_is_kept() {
    let mut s = setup();
    let edges = top_edges(&s);
    // Off, free ends: the kernel's loft_sheet as before; nothing saved.
    let plain = edge_loft(&s, &edges, json!({}));
    let uid = added(&mut s, plain);
    let spec = last_loft(&s.doc);
    assert!(spec.starts_with("loft_sheet("), "{spec}");
    assert!(saved(&s.doc, uid).get("reverse_pairing").is_none());
    // On, free ends: the kernel's loft, which turns the matched chains
    // round.
    let reversed = edge_loft(&s, &edges, json!({"reverse_pairing": true}));
    let uid = added(&mut s, reversed);
    let spec = last_loft(&s.doc);
    assert!(spec.starts_with("loft "), "{spec}");
    assert!(spec.contains(" surface"), "{spec}");
    assert!(spec.contains(" reverse pairing"), "{spec}");
    assert_eq!(saved(&s.doc, uid)["reverse_pairing"], json!(true));
    // With Perpendicular to Face at the chain, as the reported lugs.
    let perpendicular = edge_loft(
        &s,
        &edges,
        json!({"reverse_pairing": true,
            "start_condition": {"type": "perpendicular", "weight": 1}}),
    );
    let uid = added(&mut s, perpendicular);
    let spec = last_loft(&s.doc);
    assert!(spec.contains(" reverse pairing"), "{spec}");
    assert!(
        spec.contains(&format!(
            " start Perpendicular angle 0 weight 1 face {}",
            s.top
        )),
        "{spec}"
    );
    // Through saving and loading, the same.
    let text = s.doc.to_json();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), text);
    assert_eq!(saved(&opened, uid)["reverse_pairing"], json!(true));
}

#[test]
fn tangent_to_face_at_a_chain_of_edges_reaches_the_kernel() {
    let mut s = setup();
    let edges = top_edges(&s);
    // Without a face: the face all the edges bound, the block's top.
    let condition = json!({"start_condition": {"type": "tangent", "weight": 1.5}});
    let bounded = edge_loft(&s, &edges, condition);
    added(&mut s, bounded);
    let spec = last_loft(&s.doc);
    assert!(spec.starts_with("loft "), "{spec}");
    assert!(
        spec.contains(&format!(" start Tangent angle 0 weight 1.5 face {}", s.top)),
        "{spec}"
    );
    // A face named: that one, kept through saving.
    let named = json!({"start_condition": {"type": "tangent", "weight": 1,
        "face": {"body": s.body, "face": s.side}}});
    let named = edge_loft(&s, &edges, named);
    let uid = added(&mut s, named);
    assert!(
        last_loft(&s.doc).contains(&format!(" start Tangent angle 0 weight 1 face {}", s.side)),
        "{}",
        last_loft(&s.doc)
    );
    let start = &saved(&s.doc, uid)["start_condition"];
    assert_eq!(start["type"], "tangent", "{start}");
    assert_eq!(
        start["face"],
        json!({"body": s.body, "face": s.side}),
        "{start}"
    );
    // At the end too: the chain last.
    let last = json!({"type": "loft", "sections": [
        {"type": "curves", "sketch": "F3", "curves": ["c1"]},
        {"type": "edges", "body": s.body, "edges": edges}],
        "surface": true, "operation": "new_body",
        "end_condition": {"type": "tangent", "weight": 1}});
    added(&mut s, last);
    assert!(
        last_loft(&s.doc).contains(&format!(" end Tangent angle 0 weight 1 face {}", s.top)),
        "{}",
        last_loft(&s.doc)
    );
    let text = s.doc.to_json();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), text);
}
