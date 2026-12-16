// SPDX-License-Identifier: MIT
//! Body edges as the profile of Extrude and Revolve (mitcad#5020, GitHub
//! mitcad/Mitcad#1665), with the mock kernel: the top circle edge of a
//! hole (a countersink's, as reported) extruded into a solid on the face
//! and revolved about an axis, without a sketch; a square of four edges
//! with a circle edge inside giving one region with a hole; an open chain
//! refused without `surface` and extruded with it; a chain in no one plane
//! extruded as a surface along a direction and refused without one; all
//! made again after the body changes and after save and reopen. An edge
//! that is gone fails the feature, and other inputs beside the edges are
//! refused in words.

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

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

fn spec_count(doc: &Document<MockKernel>) -> usize {
    doc.kernel().specs.borrow().len()
}

fn faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.body_shape(body)
        .map(|s| s.faces.iter().map(ToString::to_string).collect())
        .unwrap_or_default()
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

fn line(a: [f64; 3], b: [f64; 3]) -> Curve3 {
    Curve3::Line { start: a, end: b }
}

/// The block's top edges (60 x 40 at z 20), each with its line in the
/// mock's `named_curves`; the sides in order around the top: y 0, x 60,
/// y 40, x 0.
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
        let edge: EdgeName = format!("E{{{}|F2:side({segment})}}", top(b))
            .parse()
            .expect("an edge name");
        b.doc
            .kernel()
            .named_curves
            .borrow_mut()
            .insert(edge.to_string(), line(corners[i], corners[(i + 1) % 4]));
        edges.push(edge);
    }
    edges
}

/// A hole of radius 10 cut through the block at (30, 20) (Sketch2, F3, cut
/// by Extrude2, F4), and its rim: a circle of radius 10 at z 20, as the top
/// circle of a countersink is. The mock's cut keeps the tool's faces and
/// their meetings (it makes no edge of the block's top with the hole's
/// wall), so the rim is the body's edge of the hole's wall with the tool's
/// end, given the circle as its curve.
fn hole_rim(b: &mut Block) -> EdgeName {
    let body = b.body;
    let cut = b.circle_extrude("cut", &[body]);
    assert_eq!(status(&b.doc, cut), FeatureStatus::Ok);
    let wall = format!("{cut}:side(c1)");
    let shape = b.doc.body_shape(body).expect("the cut body");
    let rim = shape
        .edges
        .iter()
        .find_map(|(x, y)| {
            let (x_name, y_name) = (x.to_string(), y.to_string());
            let end = |name: &str| name.starts_with(&format!("{cut}:end("));
            ((x_name == wall && end(&y_name)) || (y_name == wall && end(&x_name)))
                .then(|| EdgeName::new(x.clone(), y.clone()))
        })
        .unwrap_or_else(|| panic!("the hole's rim among {:?}", shape.edges));
    b.doc.kernel().named_curves.borrow_mut().insert(
        rim.to_string(),
        Curve3::Conic {
            center: [30.0, 20.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: 2.0 * std::f64::consts::PI,
            closed: true,
        },
    );
    rim
}

fn edges_json(body: BodyUid, edges: &[EdgeName]) -> Value {
    let names: Vec<String> = edges.iter().map(ToString::to_string).collect();
    json!({"body": body, "edges": names})
}

/// An extrusion of the edges, 5 mm, a new body.
fn extrusion(body: BodyUid, edges: &[EdgeName]) -> Value {
    json!({"type": "extrude", "profile_edges": edges_json(body, edges),
           "extent": {"type": "distance", "distance": 5}, "operation": "new_body"})
}

/// The same as a surface.
fn surface(body: BodyUid, edges: &[EdgeName]) -> Value {
    let mut value = extrusion(body, edges);
    value["surface"] = json!(true);
    value
}

/// A full turn of the edges about the y axis, a new body.
fn revolution(body: BodyUid, edges: &[EdgeName]) -> Value {
    json!({"type": "revolve", "profile_edges": edges_json(body, edges), "axis": "y",
           "extent": {"type": "full"}, "operation": "new_body"})
}

fn preview(doc: &mut Document<MockKernel>, value: &Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": value});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    doc.clear_preview();
    report
}

/// A copy of the document saved and opened again on a mock kernel with
/// the same edges' curves and extra edges, recomputed.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let saved = doc.to_json();
    assert!(saved.contains("\"profile_edges\""), "{saved}");
    let kernel = MockKernel::default();
    *kernel.named_curves.borrow_mut() = doc.kernel().named_curves.borrow().clone();
    *kernel.extra_edges.borrow_mut() = doc.kernel().extra_edges.borrow().clone();
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    loaded.recompute();
    loaded
}

#[test]
fn the_top_circle_of_a_hole_extrudes_into_a_solid_on_the_face_without_a_sketch() {
    let mut b = block();
    let rim = hole_rim(&mut b);
    let value = extrusion(b.body, std::slice::from_ref(&rim));
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    // Up the top face's outward normal, a solid of the circle's area: its
    // wall is the side of the circle `c1`, its caps the region's.
    let built = specs(
        &b.doc,
        &format!("extrude {uid} along [0.0, 0.0, 1.0] from offset 0"),
    );
    assert_eq!(built.len(), 1, "{:?}", b.doc.kernel().specs.borrow());
    assert!(built[0].contains("distance 5"), "{built:?}");
    let body = BodyUid::new(uid, 0);
    let made = faces(&b.doc, body);
    assert!(made.contains(&format!("{uid}:side(c1)")), "{made:?}");
    assert_eq!(made.iter().filter(|f| f.contains(":end(")).count(), 1);
    // No sketch, no surface.
    assert_eq!(b.doc.kernel().count("extrude_sheet"), 0);
}

#[test]
fn the_top_circle_of_a_hole_revolves_into_a_solid_about_the_axis() {
    let mut b = block();
    let rim = hole_rim(&mut b);
    let uid = add(&mut b.doc, revolution(b.body, std::slice::from_ref(&rim)));
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let built = specs(&b.doc, &format!("revolve {uid} axis"));
    assert_eq!(built.len(), 1, "{:?}", b.doc.kernel().specs.borrow());
    assert!(built[0].contains("[0.0, 1.0, 0.0]"), "about y: {built:?}");
    assert!(built[0].contains("target false"), "{built:?}");
    let made = faces(&b.doc, BodyUid::new(uid, 0));
    assert!(made.contains(&format!("{uid}:side(c1)")), "{made:?}");
    assert_eq!(b.doc.kernel().count("revolve_sheet"), 0);
}

#[test]
fn a_square_of_edges_with_a_circle_edge_inside_is_one_region_with_a_hole() {
    let mut b = block();
    let rim = hole_rim(&mut b);
    let mut edges = top_edges(&b);
    edges.push(rim);
    let uid = add(&mut b.doc, extrusion(b.body, &edges));
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let made = faces(&b.doc, BodyUid::new(uid, 0));
    // One region (one end cap) bounded by the square c1..c4, the circle,
    // the fifth edge, its hole.
    let ends: Vec<&String> = made.iter().filter(|f| f.contains(":end(")).collect();
    assert_eq!(ends.len(), 1, "{made:?}");
    assert!(
        ends[0].contains("c1[") && ends[0].contains("c4["),
        "{ends:?}"
    );
    assert!(!ends[0].contains("c5"), "the circle is a hole: {ends:?}");
    assert!(made.contains(&format!("{uid}:side(c5)")), "{made:?}");
    // Revolved too: the same region.
    let turned = add(&mut b.doc, revolution(b.body, &edges));
    assert_eq!(status(&b.doc, turned), FeatureStatus::Ok);
    let made = faces(&b.doc, BodyUid::new(turned, 0));
    assert!(made.contains(&format!("{turned}:side(c5)")), "{made:?}");
}

#[test]
fn an_open_chain_is_refused_without_surface_and_extruded_with_it() {
    let mut b = block();
    let edges = top_edges(&b);
    let open = &edges[..2];
    let report = preview(&mut b.doc, &extrusion(b.body, open));
    assert_ne!(report["status"], "ok", "{report}");
    assert!(
        report.to_string().contains("make a surface only"),
        "{report}"
    );
    let refused = add(&mut b.doc, extrusion(b.body, open));
    assert!(
        error(&b.doc, refused).contains("make a surface only: use Surface Extrude"),
        "{}",
        error(&b.doc, refused)
    );
    let turned = add(&mut b.doc, revolution(b.body, open));
    assert!(
        error(&b.doc, turned).contains("make a surface only: use Surface Revolve"),
        "{}",
        error(&b.doc, turned)
    );
    // As a surface: the run swept up the top's normal.
    let sheet = add(&mut b.doc, surface(b.body, open));
    assert_eq!(status(&b.doc, sheet), FeatureStatus::Ok);
    let built = specs(
        &b.doc,
        &format!("extrude_sheet({sheet}: c1>c2 along [0, 0, 1] 5"),
    );
    assert_eq!(built.len(), 1, "{:?}", b.doc.kernel().specs.borrow());
    // And turned as a surface.
    let mut value = revolution(b.body, open);
    value["surface"] = json!(true);
    let sheet = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, sheet), FeatureStatus::Ok);
    assert_eq!(b.doc.kernel().count("revolve_sheet"), 1);
}

#[test]
fn a_chain_in_no_one_plane_is_a_surface_along_a_direction() {
    let mut b = block();
    let edges = top_edges(&b);
    // The third edge turned down the block's corner: the run leaves the
    // top's plane.
    b.doc.kernel().named_curves.borrow_mut().insert(
        edges[2].to_string(),
        line([60.0, 40.0, 20.0], [60.0, 40.0, 0.0]),
    );
    let bent = &edges[..3];
    let solid = add(&mut b.doc, extrusion(b.body, bent));
    assert!(error(&b.doc, solid).contains("make a surface only"));
    // A surface needs a direction to go along.
    let lost = add(&mut b.doc, surface(b.body, bent));
    assert!(
        error(&b.doc, lost).contains("do not lie in one plane"),
        "{}",
        error(&b.doc, lost)
    );
    assert_eq!(b.doc.kernel().count("extrude_sheet"), 0);
    let mut value = surface(b.body, bent);
    value["direction"] = json!([0, -1, 1]);
    let sheet = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, sheet), FeatureStatus::Ok);
    let built = specs(&b.doc, &format!("extrude_sheet({sheet}: "));
    assert_eq!(built.len(), 1, "{:?}", b.doc.kernel().specs.borrow());
    assert!(built[0].contains("c2"), "{built:?}");
    assert!(
        built[0].contains("along [0, -0.707106781, 0.707106781]"),
        "{built:?}"
    );
    // Revolved as a surface without a direction.
    let mut value = revolution(b.body, bent);
    value["surface"] = json!(true);
    let turned = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, turned), FeatureStatus::Ok);
}

#[test]
fn edge_profiles_are_made_again_after_the_body_changes_and_after_save_and_reopen() {
    let mut b = block();
    let rim = hole_rim(&mut b);
    let edges = top_edges(&b);
    let solid = add(&mut b.doc, extrusion(b.body, std::slice::from_ref(&rim)));
    let turned = add(&mut b.doc, revolution(b.body, std::slice::from_ref(&rim)));
    let sheet = add(&mut b.doc, surface(b.body, &edges[..2]));
    for uid in [solid, turned, sheet] {
        assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    }
    // The block 30 deep: the edges found again on the changed body.
    let before = spec_count(&b.doc);
    b.doc.set_parameter("d3", 30.0).unwrap();
    for uid in [solid, turned, sheet] {
        assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    }
    assert!(spec_count(&b.doc) > before, "made again");
    // Edited: the square with the hole instead of the circle alone.
    let mut square = edges.clone();
    square.push(rim);
    b.doc
        .edit_feature(solid, &def(extrusion(b.body, &square)))
        .unwrap();
    assert_eq!(status(&b.doc, solid), FeatureStatus::Ok);
    let made = faces(&b.doc, BodyUid::new(solid, 0));
    assert!(made.contains(&format!("{solid}:side(c5)")), "{made:?}");
    // Saved and opened again: the same inputs and results.
    let loaded = reopened(&b.doc);
    for uid in [solid, turned, sheet] {
        assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
        let body = BodyUid::new(uid, 0);
        assert_eq!(history(&loaded, body), history(&b.doc, body));
        assert_eq!(faces(&loaded, body), faces(&b.doc, body));
    }
}

#[test]
fn an_edge_that_is_gone_fails_without_another_input() {
    let mut b = block();
    let edges = top_edges(&b);
    let missing: EdgeName = format!("E{{{}|F2:side(c9[c8,c7])}}", top(&b))
        .parse()
        .unwrap();
    let uid = add(&mut b.doc, extrusion(b.body, &[edges[0].clone(), missing]));
    assert!(matches!(status(&b.doc, uid), FeatureStatus::Failed(_)));
    assert!(specs(&b.doc, &format!("extrude {uid}")).is_empty());
    assert!(b.doc.body_shape(BodyUid::new(uid, 0)).is_none());
}

#[test]
fn edges_beside_other_inputs_are_refused_in_words() {
    let mut b = block();
    let edges = top_edges(&b);
    let refused = |doc: &mut Document<MockKernel>, value: Value, text: &str| {
        let why = doc.add_feature(&def(value), None).unwrap_err().to_string();
        assert!(why.contains(text), "{text}: {why}");
    };
    let base = extrusion(b.body, &edges);
    let mut with_profiles = base.clone();
    with_profiles["profiles"] = json!([{"sketch": b.sketch, "region": b.region}]);
    refused(&mut b.doc, with_profiles, "goes alone");
    let mut with_face = base.clone();
    with_face["profile_face"] = json!({"body": b.body, "face": top(&b)});
    refused(&mut b.doc, with_face, "goes alone");
    let mut thin = base.clone();
    thin["thin"] = json!({"location": "side1", "thickness": 1});
    refused(&mut b.doc, thin, "thin walls follow edges as thin.edges");
    let mut from_object = base.clone();
    from_object["start"] = json!({"type": "object", "object": {"type": "plane", "plane": "xy"}});
    refused(&mut b.doc, from_object, "starts in the edges' plane");
    let mut joined_surface = surface(b.body, &edges);
    joined_surface["operation"] = json!("join");
    refused(&mut b.doc, joined_surface, "a new body or a new component");
    let mut none = base;
    none["profile_edges"]["edges"] = json!([]);
    refused(&mut b.doc, none, "select the edges of the profile");
    let mut projected = revolution(b.body, &edges);
    projected["project_axis"] = json!(true);
    refused(&mut b.doc, projected, "does not project its axis");
    let mut with_curves = revolution(b.body, &edges);
    with_curves["profiles"] = json!([{"sketch": b.sketch, "region": b.region}]);
    refused(&mut b.doc, with_curves, "goes alone");
}
