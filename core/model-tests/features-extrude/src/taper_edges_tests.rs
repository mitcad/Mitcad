// SPDX-License-Identifier: MIT
//! Taper Edges (mitcad#3910, GitHub mitcad/Mitcad#1349), with the mock
//! kernel: what reaches the kernel for a side whose Taper Angle leans the
//! walls of picked profile edges only (sketch curves of a rectangle, the
//! edges of a block's top face), each set by the side's angle or its own;
//! All Edges as before; Two Sides with separate picks and Symmetric with
//! side one's mirrored; Thin Extrude and Cut; a saved design and a profile
//! change keep the picks; a pick that is gone or not of the profile fails
//! in words and the picks stay stored; the refusals of the check.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, RoleKey};
use mitcad_model::{Document, FeatureStatus};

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

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// An extrusion of the block's rectangle (Sketch1) with `extent`.
fn rectangle(b: &Block, extent: Value, operation: &str) -> Value {
    json!({"type": "extrude",
           "profiles": [{"sketch": b.sketch, "region": b.region}],
           "extent": extent, "operation": operation})
}

/// The walls of `feature` swept from curve `curve` of `region`, each with
/// `taper` as the mock writes it: `side`, then a thin wall's `outer` and
/// `inner`.
fn walls(feature: FeatureUid, region: &RegionKey, curve: &str, taper: &str) -> String {
    region
        .segments()
        .filter(|s| s.curve.to_string() == curve)
        .flat_map(|s| {
            ["side", "outer", "inner"].map(|role| {
                let face = FaceName::new(feature, role, Some(RoleKey::Segment(s.clone())));
                format!("{face} {taper}")
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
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

#[test]
fn one_picked_curve_leans_only_its_wall_and_two_lean_by_their_own_angles() {
    let mut b = block();
    // All Edges: every wall by the Taper Angle, as before.
    let all = rectangle(
        &b,
        json!({"type": "distance", "distance": 10, "taper": 0.1}),
        "new_body",
    );
    let uid = add(&mut b.doc, all.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let uniform = last_spec(&b.doc);
    assert!(uniform.contains("distance 10 taper 0.1"), "{uniform}");
    assert!(!uniform.contains("walls"), "{uniform}");

    // One picked edge: only its walls lean, by the shared angle.
    let mut one = all.clone();
    one["taper_edges"] = json!({"side1": [{"curves": ["c1"]}]});
    b.doc.edit_feature(uid, &def(one)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(&format!(
            "distance 10 taper 0.1 walls [{}]",
            walls(uid, &b.region, "c1", "0.1")
        )),
        "{spec}"
    );
    for other in ["c2", "c3", "c4"] {
        assert!(
            !spec.contains(&walls(uid, &b.region, other, "0.1")),
            "{spec}"
        );
    }

    // Two picked edges by different signed angles: the second its own.
    let mut two = all;
    two["taper_edges"] = json!({"side1": [
        {"curves": ["c1"]},
        {"curves": ["c3"], "taper": -0.05}]});
    b.doc.edit_feature(uid, &def(two)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(&format!(
            "walls [{}, {}]",
            walls(uid, &b.region, "c1", "0.1"),
            walls(uid, &b.region, "c3", "-0.05")
        )),
        "{}",
        last_spec(&b.doc)
    );
}

#[test]
fn two_sides_take_their_own_picks_and_symmetric_mirrors_side_one() {
    let mut b = block();
    let two = json!({
        "type": "extrude",
        "profiles": [{"sketch": b.sketch, "region": b.region}],
        "extent": {"type": "two_sides",
                   "side1": {"type": "distance", "distance": 10, "taper": 0.1},
                   "side2": {"type": "distance", "distance": 5, "taper": -0.1}},
        "taper_edges": {"side1": [{"curves": ["c1"]}],
                        "side2": [{"curves": ["c2"], "taper": 0.2}]},
        "operation": "new_body"});
    let uid = add(&mut b.doc, two);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.contains(&format!(
            "distance 10 taper 0.1 walls [{}]; distance 5 taper -0.1 walls [{}]",
            walls(uid, &b.region, "c1", "0.1"),
            walls(uid, &b.region, "c2", "0.2")
        )),
        "{spec}"
    );

    // Side two without picks: all its walls by its own Taper Angle.
    let only_one = json!({
        "type": "extrude",
        "profiles": [{"sketch": b.sketch, "region": b.region}],
        "extent": {"type": "two_sides",
                   "side1": {"type": "distance", "distance": 10, "taper": 0.1},
                   "side2": {"type": "distance", "distance": 5, "taper": -0.1}},
        "taper_edges": {"side1": [{"curves": ["c1"]}]},
        "operation": "new_body"});
    b.doc.edit_feature(uid, &def(only_one)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with("; distance 5 taper -0.1"),
        "{}",
        last_spec(&b.doc)
    );

    // Symmetric: side two leans the same walls by the same angles.
    let symmetric = json!({
        "type": "extrude",
        "profiles": [{"sketch": b.sketch, "region": b.region}],
        "extent": {"type": "symmetric", "distance": 10, "taper": 0.1},
        "taper_edges": {"side1": [{"curves": ["c4"], "taper": -0.2}]},
        "operation": "new_body"});
    b.doc.edit_feature(uid, &def(symmetric)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let leaned = walls(uid, &b.region, "c4", "-0.2");
    assert!(
        last_spec(&b.doc).contains(&format!(
            "distance 10 taper 0.1 walls [{leaned}]; distance 10 taper 0.1 walls [{leaned}]"
        )),
        "{}",
        last_spec(&b.doc)
    );
}

#[test]
fn thin_extrude_and_cut_lean_the_picked_walls() {
    let mut b = block();
    // Thin walls along the rectangle: the picked curve's walls on both
    // sides of it.
    let mut thin = rectangle(
        &b,
        json!({"type": "distance", "distance": 10, "taper": 0.1}),
        "new_body",
    );
    thin["thin"] = json!({"location": "center", "thickness": 1});
    thin["taper_edges"] = json!({"side1": [{"curves": ["c2"]}]});
    let uid = add(&mut b.doc, thin);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(&format!(
            "taper 0.1 thin Center 1 walls [{}]",
            walls(uid, &b.region, "c2", "0.1")
        )),
        "{}",
        last_spec(&b.doc)
    );
    // A cut into the block by the same picks.
    let mut cut = rectangle(
        &b,
        json!({"type": "distance", "distance": 5, "taper": -0.1}),
        "cut",
    );
    cut["taper_edges"] = json!({"side1": [{"curves": ["c3"], "taper": 0.05}]});
    let cut_uid = add(&mut b.doc, cut);
    assert_eq!(status(&b.doc, cut_uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(&format!(
            "taper -0.1 walls [{}]",
            walls(cut_uid, &b.region, "c3", "0.05")
        )),
        "{}",
        last_spec(&b.doc)
    );
}

#[test]
fn picks_survive_a_save_and_a_profile_change_and_a_gone_pick_fails_in_words() {
    let mut b = block();
    let mut tapered = rectangle(
        &b,
        json!({"type": "distance", "distance": 10, "taper": 0.1}),
        "new_body",
    );
    tapered["taper_edges"] =
        json!({"side1": [{"curves": ["c1"]}, {"curves": ["c3"], "taper": -0.05}]});
    let uid = add(&mut b.doc, tapered.clone());
    let expected = format!(
        "walls [{}, {}]",
        walls(uid, &b.region, "c1", "0.1"),
        walls(uid, &b.region, "c3", "-0.05")
    );
    assert!(
        last_spec(&b.doc).ends_with(&expected),
        "{}",
        last_spec(&b.doc)
    );

    // A saved design reopens with the same picks and angles.
    let saved = b.doc.to_json();
    assert!(saved.contains("\"taper_edges\""), "{saved}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&loaded).ends_with(&expected),
        "{}",
        last_spec(&loaded)
    );

    // A wider rectangle keeps its curves: the same walls lean.
    b.doc.set_parameter("d1", 80.0).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(&expected),
        "{}",
        last_spec(&b.doc)
    );

    // A pick that bounds no profile fails in words; the picks stay.
    tapered["taper_edges"] =
        json!({"side1": [{"curves": ["c1"]}, {"curves": ["c9"], "taper": -0.05}]});
    b.doc.edit_feature(uid, &def(tapered)).unwrap();
    let message = error(&b.doc, uid);
    assert!(
        message.contains("bounds none of the extrusion's profiles"),
        "{message}"
    );
    let saved = b.doc.to_json();
    assert!(
        saved.contains("\"c9\"") && saved.contains("\"c1\""),
        "{saved}"
    );
}

#[test]
fn a_face_extrusion_leans_the_walls_of_its_picked_edges() {
    let mut b = block();
    let top = top(&b);
    let near = top_edge(&b, "c1[c4,c2]");
    let far = top_edge(&b, "c3[c2,c4]");
    let face = json!({"body": b.body, "face": top});
    let extrusion = json!({
        "type": "extrude", "profile_face": face,
        "extent": {"type": "distance", "distance": 5, "taper": 0.1},
        "taper_edges": {"side1": [{"edges": [near]}, {"edges": [far], "taper": -0.05}]},
        "operation": "join"});
    let uid = add(&mut b.doc, extrusion);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let wall = |edge: &EdgeName, taper: &str| {
        let face = FaceName::new(uid, "side", Some(RoleKey::Edge(Box::new(edge.clone()))));
        format!("{face} {taper}")
    };
    assert_eq!(
        last_spec(&b.doc),
        format!(
            "extrude_face {uid} {top} key {top} from 0: 5 taper 0.1 0 walls1 [{}, {}]",
            wall(&near, "0.1"),
            wall(&far, "-0.05")
        )
    );

    // An edge of the block that does not bound the face (one of its
    // bottom's) fails in words.
    let side: EdgeName = format!("E{{F2:start({})|F2:side(c1[c4,c2])}}", b.region)
        .parse()
        .expect("an edge name");
    let not_of_face = json!({
        "type": "extrude", "profile_face": {"body": b.body, "face": top},
        "extent": {"type": "distance", "distance": 5, "taper": 0.1},
        "taper_edges": {"side1": [{"edges": [side]}]},
        "operation": "join"});
    b.doc.edit_feature(uid, &def(not_of_face)).unwrap();
    let message = error(&b.doc, uid);
    assert!(message.contains("does not bound face"), "{message}");
}

#[test]
fn the_check_refuses_what_taper_edges_cannot_lean() {
    let mut b = block();
    let base = rectangle(
        &b,
        json!({"type": "distance", "distance": 10, "taper": 0.1}),
        "new_body",
    );
    let refused = |b: &mut Block, taper_edges: Value, extent: Option<Value>| {
        let mut value = base.clone();
        value["taper_edges"] = taper_edges;
        if let Some(extent) = extent {
            value["extent"] = extent;
        }
        b.doc
            .add_feature(&def(value), None)
            .expect_err("refused")
            .to_string()
    };
    // Selected Edges without a pick.
    let message = refused(&mut b, json!({"side1": []}), None);
    assert!(message.contains("holds no edge"), "{message}");
    // Body edges for sketch profiles.
    let edge = top_edge(&b, "c1[c4,c2]");
    let message = refused(&mut b, json!({"side1": [{"edges": [edge]}]}), None);
    assert!(message.contains("not body edges"), "{message}");
    // One curve twice.
    let message = refused(
        &mut b,
        json!({"side1": [{"curves": ["c1"]}, {"curves": ["c1"], "taper": 0.2}]}),
        None,
    );
    assert!(message.contains("selected twice"), "{message}");
    // Side two's picks without two sides.
    let message = refused(
        &mut b,
        json!({"side1": [{"curves": ["c1"]}], "side2": [{"curves": ["c2"]}]}),
        Some(json!({"type": "symmetric", "distance": 10, "taper": 0.1})),
    );
    assert!(
        message.contains("only an extrusion of two sides"),
        "{message}"
    );
}
