// SPDX-License-Identifier: MIT
//! Thin Extrude of body geometry (mitcad#3535), with the mock kernel: a
//! planar body face's boundary loops (`profile_face` with `thin`) and a
//! body's edges lying in one plane (`thin.edges`) make walls without a
//! sketch, in preview and committed alike, edited, saved and opened again;
//! a face or an edge that is gone and edges that do not lie in one plane
//! fail the feature in words, without another input taken instead; a sketch
//! profile's thin walls and a face's solid extrusion stay as they were.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

fn spec_count(doc: &Document<MockKernel>) -> usize {
    doc.kernel().specs.borrow().len()
}

fn history(doc: &Document<MockKernel>, body: BodyUid) -> String {
    doc.body_shape(body)
        .map_or_else(|| "none".to_owned(), |s| s.history.clone())
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// The block's top face, `F2:end(<region>)`.
fn top(b: &Block) -> String {
    format!("F2:end({})", b.region)
}

/// The edge between the block's top and its side along `segment`.
fn top_edge(b: &Block, segment: &str) -> EdgeName {
    format!("E{{{}|F2:side({segment})}}", top(b))
        .parse()
        .expect("an edge name")
}

fn line(a: [f64; 3], b: [f64; 3]) -> Curve3 {
    Curve3::Line { start: a, end: b }
}

/// The block's top edges (60 x 40 at z 20), each with its line in the
/// mock's `named_curves` (what `curves_of` gives for the edge); the sides
/// in order around the top: y 0, x 60, y 40, x 0.
fn top_edges(b: &Block) -> Vec<EdgeName> {
    let corners = [
        [0.0, 0.0, 20.0],
        [60.0, 0.0, 20.0],
        [60.0, 40.0, 20.0],
        [0.0, 40.0, 20.0],
    ];
    let segments = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
    let mut edges = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let edge = top_edge(b, segment);
        b.doc
            .kernel()
            .named_curves
            .borrow_mut()
            .insert(edge.to_string(), line(corners[i], corners[(i + 1) % 4]));
        edges.push(edge);
    }
    edges
}

/// The top face's boundary for the mock's `face_boundary`: the rectangle
/// and, with `hole`, a circle of radius 5 inside it.
fn top_boundary(b: &Block, hole: bool) {
    let edges = top_edges(b);
    let mut boundary: Vec<(EdgeName, Curve3)> = edges
        .iter()
        .map(|e| {
            let curve = b.doc.kernel().named_curves.borrow()[&e.to_string()].clone();
            (e.clone(), curve)
        })
        .collect();
    if hole {
        boundary.push((
            edges[0].clone(),
            Curve3::Conic {
                center: [30.0, 20.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 5.0,
                minor: 5.0,
                start: 0.0,
                end: 2.0 * PI,
                closed: true,
            },
        ));
    }
    b.doc
        .kernel()
        .face_boundaries
        .borrow_mut()
        .insert(top(b), boundary);
}

/// Walls of 1 mm on side 1, 2 mm up from `profile` (`profile_face`, or
/// none for `thin.edges`), joined to the block.
fn thin_def(profile: Option<Value>, edges: Option<Value>) -> Value {
    let mut walls = json!({"location": "side1", "thickness": 1});
    if let Some(edges) = edges {
        walls["edges"] = edges;
    }
    let mut value = json!({"type": "extrude",
                           "extent": {"type": "distance", "distance": 2},
                           "thin": walls, "operation": "join"});
    if let Some(face) = profile {
        value["profile_face"] = face;
    }
    value
}

fn face_walls(b: &Block) -> Value {
    thin_def(Some(json!({"body": b.body, "face": top(b)})), None)
}

fn edge_walls(b: &Block, edges: &[EdgeName]) -> Value {
    let names: Vec<String> = edges.iter().map(ToString::to_string).collect();
    thin_def(None, Some(json!({"body": b.body, "edges": names})))
}

fn preview(doc: &mut Document<MockKernel>, value: &Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": value});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    doc.clear_preview();
    report
}

const WALLS: &str =
    "extrude F3 along [0.0, 0.0, 1.0] from offset 0: distance 2 taper 0 thin Side1 1";

#[test]
fn a_planar_face_makes_walls_around_its_boundary_loops_in_preview_and_commit() {
    let mut b = block();
    top_boundary(&b, true);
    let value = face_walls(&b);
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    let previewed = last_spec(&b.doc);
    assert_eq!(previewed, WALLS, "the face's walls along its normal");
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&b.doc),
        previewed,
        "the commit builds what the preview showed"
    );
    // Walls of the face's region, not the face's own solid extrusion.
    assert_eq!(b.doc.kernel().count("extrude_face"), 0);
    let joined = history(&b.doc, b.body);
    assert!(joined.starts_with("join(prism(F2:0..20),"), "{joined}");
}

#[test]
fn a_face_carried_into_thin_extrude_and_the_solid_face_extrusion_unchanged() {
    let mut b = block();
    top_boundary(&b, false);
    // Type Extrude with the face: the face's own extrusion, as before.
    let solid = json!({"type": "extrude", "profile_face": {"body": b.body, "face": top(&b)},
                       "extent": {"type": "distance", "distance": 2}, "operation": "join"});
    let uid = add(&mut b.doc, solid);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(b.doc.kernel().count("extrude_face"), 1);
    // The same face, Type switched to Thin Extrude (the panel's edit).
    b.doc.edit_feature(uid, &def(face_walls(&b))).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(last_spec(&b.doc), WALLS);
    assert_eq!(
        b.doc.kernel().count("extrude_face"),
        1,
        "no solid of the face"
    );
}

#[test]
fn an_open_chain_of_edges_makes_a_wall_along_the_run() {
    let mut b = block();
    let edges = top_edges(&b);
    let value = edge_walls(&b, &edges[..2]);
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    // In the top face's plane, up its normal; the run bends to the left.
    let previewed = last_spec(&b.doc);
    assert_eq!(
        previewed,
        format!("{WALLS}; chains c1>c2 open from [0, 0, 20]")
    );
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&b.doc),
        previewed,
        "the commit builds what the preview showed"
    );
}

#[test]
fn a_closed_chain_of_edges_makes_a_continuous_wall() {
    let mut b = block();
    let edges = top_edges(&b);
    let value = edge_walls(&b, &edges);
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(spec.starts_with(&format!("{WALLS}; chains c1>")), "{spec}");
    assert!(spec.ends_with(" closed"), "one closed chain: {spec}");
    assert!(!spec.contains('|'), "one chain: {spec}");
}

#[test]
fn edges_that_do_not_lie_in_one_plane_are_refused_in_words() {
    let mut b = block();
    let edges = top_edges(&b);
    // The third edge turned down the block's corner.
    b.doc.kernel().named_curves.borrow_mut().insert(
        edges[2].to_string(),
        line([60.0, 40.0, 20.0], [60.0, 40.0, 0.0]),
    );
    let value = edge_walls(&b, &edges[..3]);
    let report = preview(&mut b.doc, &value);
    assert_ne!(report["status"], "ok", "{report}");
    assert!(
        report.to_string().contains("do not lie in one plane"),
        "{report}"
    );
    let uid = add(&mut b.doc, value);
    assert!(error(&b.doc, uid).contains("do not lie in one plane"));
    assert_eq!(b.doc.kernel().count("extrude_curves"), 0);
    assert_eq!(history(&b.doc, b.body), "prism(F2:0..20)");
}

#[test]
fn face_and_edge_walls_are_edited_saved_and_follow_upstream_edits() {
    let mut b = block();
    top_boundary(&b, false);
    let edges = top_edges(&b);
    let value = face_walls(&b);
    let walls = add(&mut b.doc, value);
    let value = edge_walls(&b, &edges[..2]);
    let along = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, walls), FeatureStatus::Ok);
    assert_eq!(status(&b.doc, along), FeatureStatus::Ok);
    // The block 30 deep: both found again where they are.
    let before = spec_count(&b.doc);
    b.doc.set_parameter("d3", 30.0).unwrap();
    assert_eq!(status(&b.doc, walls), FeatureStatus::Ok);
    assert_eq!(status(&b.doc, along), FeatureStatus::Ok);
    assert!(spec_count(&b.doc) > before, "the walls were built again");
    // The edges edited: the closed run.
    b.doc
        .edit_feature(along, &def(edge_walls(&b, &edges)))
        .unwrap();
    assert_eq!(status(&b.doc, along), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(" closed"),
        "{}",
        last_spec(&b.doc)
    );
    // Saved and opened again: the same inputs and results.
    let saved = b.doc.to_json();
    assert!(saved.contains("\"edges\""), "{saved}");
    assert!(saved.contains("\"profile_face\""), "{saved}");
    let kernel = MockKernel::default();
    *kernel.named_curves.borrow_mut() = b.doc.kernel().named_curves.borrow().clone();
    *kernel.face_boundaries.borrow_mut() = b.doc.kernel().face_boundaries.borrow().clone();
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, walls), FeatureStatus::Ok);
    assert_eq!(status(&loaded, along), FeatureStatus::Ok);
    assert_eq!(history(&loaded, b.body), history(&b.doc, b.body));
}

#[test]
fn a_face_or_an_edge_that_is_gone_fails_without_another_input() {
    let mut b = block();
    let edges = top_edges(&b);
    let gone = thin_def(Some(json!({"body": b.body, "face": "F2:top"})), None);
    let uid = add(&mut b.doc, gone);
    assert!(
        error(&b.doc, uid).contains("F2:top"),
        "{}",
        error(&b.doc, uid)
    );
    let missing: EdgeName = format!("E{{{}|F2:side(c9[c8,c7])}}", top(&b))
        .parse()
        .unwrap();
    let value = edge_walls(&b, &[edges[0].clone(), missing]);
    let uid = add(&mut b.doc, value);
    assert!(matches!(status(&b.doc, uid), FeatureStatus::Failed(_)));
    assert_eq!(b.doc.kernel().count("extrude_curves"), 0);
    assert_eq!(b.doc.kernel().count("extrude_face"), 0);
    assert_eq!(history(&b.doc, b.body), "prism(F2:0..20)");
}

#[test]
fn edges_beside_other_inputs_are_refused() {
    let mut b = block();
    let edges = top_edges(&b);
    let refused = |doc: &mut Document<MockKernel>, value: Value, text: &str| {
        let why = doc.add_feature(&def(value), None).unwrap_err().to_string();
        assert!(why.contains(text), "{text}: {why}");
    };
    let base = edge_walls(&b, &edges[..2]);
    let mut with_profiles = base.clone();
    with_profiles["profiles"] = json!([{"sketch": b.sketch, "region": b.region}]);
    refused(&mut b.doc, with_profiles, "take no profiles");
    let mut with_curves = base.clone();
    with_curves["thin"]["curves"] = json!({"sketch": b.sketch, "curves": ["c1"]});
    refused(&mut b.doc, with_curves, "not both");
    let mut with_face = base.clone();
    with_face["profile_face"] = json!({"body": b.body, "face": top(&b)});
    refused(&mut b.doc, with_face, "no curves or edges beside it");
    let mut from_object = base;
    from_object["start"] = json!({"type": "object", "object": {"type": "plane", "plane": "xy"}});
    refused(&mut b.doc, from_object, "start in the edges' plane");
}

/// The x of the direction in a mock extrusion's spec line (`extrude F3
/// along [x, y, z] from …`).
fn along_x(spec: &str) -> f64 {
    let rest = spec.split("along [").nth(1).expect("a direction");
    rest.split(',').next().unwrap().trim().parse().unwrap()
}

#[test]
fn a_pattern_copy_of_edge_walls_turns_their_own_direction_with_it() {
    let mut b = block();
    let edges = top_edges(&b);
    // Up to a plane above the block, along a direction of their own that
    // leans to +x.
    let mut value = edge_walls(&b, &edges[..2]);
    value["extent"] = json!({"type": "to_object",
                             "object": {"type": "plane",
                                        "plane": {"origin": [0, 0, 30], "normal": [0, 0, 1]}}});
    value["direction"] = json!([1, 0, 1]);
    value["operation"] = json!("new_body");
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let specs = |doc: &Document<MockKernel>| -> Vec<String> {
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .filter(|s| s.starts_with(&format!("extrude {uid} along")))
            .cloned()
            .collect()
    };
    assert_eq!(specs(&b.doc).len(), 1);
    assert!(along_x(&specs(&b.doc)[0]) > 0.5, "{:?}", specs(&b.doc));
    // A half turn about z, each copy rebuilt up to the plane (Adjust).
    let pattern = json!({"type": "circular_pattern",
                         "objects": {"type": "features", "features": [uid]},
                         "axis": {"type": "origin", "axis": "z"}, "quantity": 2,
                         "angle": 2.0 * PI, "compute": "adjust"});
    let adjust = add(&mut b.doc, pattern);
    assert_eq!(status(&b.doc, adjust), FeatureStatus::Ok);
    let built = specs(&b.doc);
    assert_eq!(built.len(), 2, "{built:?}");
    // The copy's walls lean to -x: the direction turned with the edges.
    assert!(along_x(&built[1]) < -0.5, "{built:?}");
    assert!(
        built[1].contains("to plane [0.0, 0.0, 30.0] [0.0, 0.0, 1.0]"),
        "{built:?}"
    );
}
