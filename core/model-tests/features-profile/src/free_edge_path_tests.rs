// SPDX-License-Identifier: MIT
//! Free edges of a surface body as paths (GitHub mitcad/Mitcad#882,
//! mitcad#2820) in documents with the mock kernel: a path of edges takes
//! a surface body's free edges by their openings (`openings`, as a loft's
//! section of edges picks them, mitcad#2395), alone or with named edges;
//! a surface sweep runs along one, and along a whole opening; a surface
//! loft's rail is one; the definition keeps them through saving and
//! opening again and takes an edit of the edge's point; openings that pick
//! nothing, a solid's and an empty path are refused in words.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(
        status(doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(doc, uid)
    );
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The last spec the kernel was asked for that starts so.
fn last_spec(doc: &Document<MockKernel>, start: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with(start))
        .cloned()
        .unwrap_or_default()
}

/// The block (F1, F2, its body and top face), a circle on the XY plane
/// (F3) and one on the YZ plane (F4), and a surface body F5.b0: F3's circle
/// extruded 5 mm as a surface, one face, whose one opening (index 0) the
/// mock kernel gives as the two lines of an L, out of order. The body and
/// its face.
struct Setup {
    doc: Document<MockKernel>,
    solid: BodyUid,
    top: String,
    sheet: BodyUid,
    face: String,
}

fn setup() -> Setup {
    let b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let solid = b.body;
    let mut doc = b.doc;
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 10}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 5], "diameter": 10}),
    );
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "extrude", "surface": true, "operation": "new_body",
                        "profiles": [{"sketch": "F3", "region": "r{c1}"}],
                        "extent": {"type": "distance", "distance": 5}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    ok(&doc, uid);
    let sheet: BodyUid = format!("{uid}.b0").parse().unwrap();
    let faces = doc.body_shape(sheet).unwrap().faces.clone();
    assert_eq!(faces.len(), 1, "{faces:?}");
    doc.kernel()
        .free_edge_curves
        .borrow_mut()
        .insert(0, free_edges());
    Setup {
        doc,
        solid,
        top,
        sheet,
        face: faces[0].to_string(),
    }
}

/// The free edges the mock kernel gives for the sheet's opening: the two
/// lines of an L, out of order.
fn free_edges() -> Vec<Curve3> {
    vec![
        Curve3::Line {
            start: [10.0, 0.0, 5.0],
            end: [10.0, 10.0, 5.0],
        },
        Curve3::Line {
            start: [0.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        },
    ]
}

/// A surface sweep of F4's circle along a path.
fn sweep(path: Value) -> Value {
    json!({"type": "sweep", "curves": {"sketch": "F4", "curves": ["c1"]}, "path": path,
           "operation": "new_body", "surface": true})
}

/// The single free edge of F5.b0 through (10, 5, 5) as a path.
fn single_edge_path(s: &Setup) -> Value {
    json!({"body": s.sheet, "openings": [{"opening": {"faces": [s.face]}, "at": [[10, 5, 5]]}]})
}

#[test]
fn a_surface_sweep_runs_along_a_single_free_edge() {
    let mut s = setup();
    let uid = s
        .doc
        .add_feature(&def(sweep(single_edge_path(&s))), None)
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    // One piece, named after the face the free edge bounds.
    let spec = last_spec(&s.doc, "sweep_sheet(");
    assert!(
        spec.contains(&format!(" path {} extents", s.face)),
        "{spec}"
    );
    assert!(s.doc.kernel().count("opening_curves") > 0);

    // The definition keeps the free edge as it was given, without named
    // edges, through saving and opening again, where it rebuilds.
    let saved = s.doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .unwrap();
    assert!(feature["path"].get("edges").is_none(), "{feature}");
    assert_eq!(feature["path"]["body"], json!(s.sheet.to_string()));
    assert_eq!(
        feature["path"]["openings"][0]["at"][0],
        json!([10.0, 5.0, 5.0])
    );
    // A kernel that gives the same free edges.
    let kernel = MockKernel::default();
    kernel.free_edge_curves.borrow_mut().insert(0, free_edges());
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    assert_eq!(opened.to_json(), saved);
    // Reading evaluates nothing: recompute builds it.
    opened.recompute();
    assert_eq!(
        opened.status(uid).cloned(),
        Some(FeatureStatus::Ok),
        "{:?}",
        opened.status(uid)
    );

    // An edit picks the other free edge by its point.
    let other = json!({"body": s.sheet,
                       "openings": [{"opening": {"faces": [s.face]}, "at": [[5, 0, 5]]}]});
    s.doc.edit_feature(uid, &def(sweep(other))).unwrap();
    ok(&s.doc, uid);
    let spec = last_spec(&s.doc, "sweep_sheet(");
    assert!(
        spec.contains(&format!(" path {} extents", s.face)),
        "{spec}"
    );
}

#[test]
fn a_surface_sweep_runs_along_a_whole_opening_joined_end_to_end() {
    let mut s = setup();
    let whole = json!({"body": s.sheet, "openings": [{"opening": {"faces": [s.face]}}]});
    let uid = s.doc.add_feature(&def(sweep(whole)), None).unwrap().uid;
    ok(&s.doc, uid);
    // Both free edges, joined into one path whatever order the kernel gave
    // them in.
    let spec = last_spec(&s.doc, "sweep_sheet(");
    assert!(
        spec.contains(&format!(" path {face},{face} extents", face = s.face)),
        "{spec}"
    );
}

#[test]
fn a_surface_lofts_rail_is_a_free_edge() {
    let mut s = setup();
    let rail = single_edge_path(&s);
    let uid = s
        .doc
        .add_feature(
            &def(json!({"type": "loft", "sections": [
                {"type": "profile", "sketch": "F3", "region": "r{c1}"},
                {"type": "profile", "sketch": "F4", "region": "r{c1}"}],
                "rails": [rail], "surface": true, "operation": "new_body"})),
            None,
        )
        .unwrap()
        .uid;
    ok(&s.doc, uid);
    let spec = last_spec(&s.doc, "loft ");
    assert!(spec.contains(&format!(" rails {}", s.face)), "{spec}");
}

#[test]
fn free_edges_that_are_not_there_are_refused_in_words() {
    let mut s = setup();
    // Only the free edges of another face: none.
    let other = json!({"body": s.sheet,
                       "openings": [{"opening": {"faces": [s.face]}, "faces": [s.top]}]});
    let uid = s.doc.add_feature(&def(sweep(other)), None).unwrap().uid;
    let message = error(&s.doc, uid);
    assert!(
        message.contains("the path's openings pick no free edges of the body"),
        "{message}"
    );
    // A solid has no openings.
    let solid = json!({"body": s.solid, "openings": [{"opening": {"faces": [s.top]}}]});
    let uid = s.doc.add_feature(&def(sweep(solid)), None).unwrap().uid;
    let message = error(&s.doc, uid);
    assert!(
        message.contains("has no opening along the faces"),
        "{message}"
    );
    // Neither named nor free edges.
    let empty = json!({"body": s.sheet, "openings": []});
    let refused = s
        .doc
        .add_feature(&def(sweep(empty)), None)
        .map(|added| error(&s.doc, added.uid))
        .unwrap_or_else(|e| e.to_string());
    assert!(refused.contains("the path has no edges"), "{refused}");
}

#[test]
fn a_path_of_named_edges_is_written_as_before() {
    // Without free edges the path keeps its form: `edges`, no `openings`.
    let path: mitcad_model::features::path::CurvePath = serde_json::from_value(
        json!({"body": "F2.b0", "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"]}),
    )
    .unwrap();
    let written = serde_json::to_value(&path).unwrap();
    assert_eq!(
        written,
        json!({"body": "F2.b0", "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"]})
    );
    // Free edges alone leave `edges` out; both keep both.
    let free =
        json!({"body": "F5.b0", "openings": [{"opening": {"faces": ["F5:side(c1[c4,c2])"]}}]});
    let path: mitcad_model::features::path::CurvePath =
        serde_json::from_value(free.clone()).unwrap();
    assert_eq!(serde_json::to_value(&path).unwrap(), free);
    let both = json!({"body": "F5.b0", "edges": ["E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"],
                      "openings": [{"opening": {"faces": ["F5:side(c1[c4,c2])"]}, "at": [[1.0, 2.0, 3.0]]}]});
    let path: mitcad_model::features::path::CurvePath =
        serde_json::from_value(both.clone()).unwrap();
    assert_eq!(serde_json::to_value(&path).unwrap(), both);
}
