// SPDX-License-Identifier: MIT
//! Appearances that follow a feature's faces (mitcad#5754, GitHub
//! mitcad/Mitcad#1794): one appearance given to a feature paints the faces
//! the feature makes or changes at the marker, found again after every
//! edit (a profile added and one taken away, the same number of faces with
//! others among them, a Move Face moved to another face), a Fillet's
//! rounds without its edges' faces, a feature that changes two bodies;
//! a face's own appearance first, the later feature where two overlap;
//! Default, suppression, roll-back, failure, deletion, undo and redo, the
//! design file and designs saved before, deleting the appearance and
//! Optimize Design. The view, the preview and the exports read one result
//! (`face_appearance_indices`), checked here by the preview's colours.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{Block, block, corner, def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, RegionKey};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, request: Value) -> Value {
    serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn link(doc: &mut Document<MockKernel>, features: &[FeatureUid], appearance: Value) {
    command(
        doc,
        json!({"cmd": "set_feature_appearance", "features": features, "appearance": appearance}),
    );
}

/// The `feature_faces` query's faces of a feature on a body: (indices,
/// names).
fn feature_faces(
    doc: &Document<MockKernel>,
    feature: FeatureUid,
    body: BodyUid,
) -> (Vec<usize>, Vec<String>) {
    let answer = query(doc, json!({"query": "feature_faces", "uid": feature}));
    let Some(on) = answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["body"] == json!(body))
    else {
        return (Vec::new(), Vec::new());
    };
    let faces = on["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| usize::try_from(i.as_u64().unwrap()).unwrap())
        .collect();
    let names = on["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_owned())
        .collect();
    (faces, names)
}

/// The body's `face_appearances` entry of a feature, as the `bodies`
/// query lists it.
fn linked_entry(doc: &Document<MockKernel>, body: BodyUid, feature: FeatureUid) -> Option<Value> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == json!(body))?
        .get("face_appearances")?
        .as_array()?
        .iter()
        .find(|entry| entry["feature"] == json!(feature))
        .cloned()
}

/// The faces of a body the preview paints, by index, with their colours.
fn painted(doc: &Document<MockKernel>, body: BodyUid) -> BTreeMap<usize, Value> {
    doc.body_display_colors(body)
        .1
        .into_iter()
        .map(|(face, color)| (face, json!(color)))
        .collect()
}

fn display_color(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "appearances", "ids": [id]}))[0]["display_color"].clone()
}

/// The faces painted in one colour.
fn painted_in(doc: &Document<MockKernel>, body: BodyUid, id: &str) -> Vec<usize> {
    let color = display_color(doc, id);
    painted(doc, body)
        .into_iter()
        .filter(|(_, c)| *c == color)
        .map(|(face, _)| face)
        .collect()
}

/// An Emboss's definition: the regions of a sketch raised 2 mm out of a
/// face of a body.
fn emboss_def(sketch: FeatureUid, regions: &[&RegionKey], body: BodyUid, face: &str) -> Value {
    let profiles: Vec<Value> = regions
        .iter()
        .map(|region| json!({"sketch": sketch, "region": region}))
        .collect();
    json!({"type": "emboss", "profiles": profiles, "depth": 2, "mode": "raise",
           "face": {"body": body, "face": face}})
}

/// The block (Body1, F2.b0, 60 x 40 x 20) with Emboss1 raising two
/// separate rectangles of Sketch2 out of its top face, and a third
/// rectangle in Sketch2 the Emboss does not use yet: (the block, the
/// Emboss, its sketch, its two regions, the third region).
fn boss_with_spare_profile() -> (Block, FeatureUid, FeatureUid, [RegionKey; 2], RegionKey) {
    let mut b = block();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let mut rectangle = |corner: [f64; 2]| {
        b.doc
            .add_rectangle(sketch, corner, &num(10.0), &num(5.0))
            .unwrap()
            .region
    };
    let first = rectangle([5.0, 5.0]);
    let second = rectangle([20.0, 5.0]);
    let spare = rectangle([40.0, 20.0]);
    let emboss = b
        .doc
        .add_feature(
            &def(emboss_def(sketch, &[&first, &second], b.body, &top)),
            None,
        )
        .unwrap()
        .uid;
    assert!(
        matches!(b.doc.status(emboss), Some(mitcad_model::FeatureStatus::Ok)),
        "{:?}",
        b.doc.status(emboss)
    );
    (b, emboss, sketch, [first, second], spare)
}

#[test]
fn a_feature_s_appearance_follows_its_faces_through_edits_of_its_profiles() {
    // The reported case: an Emboss of two profiles on a plate; a third
    // profile added and an original one taken away.
    let (mut b, boss, sketch, [first_region, second_region], spare) = boss_with_spare_profile();
    let body = b.body;
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    link(&mut b.doc, &[boss], json!("paint_red"));
    assert_eq!(undo_label(&b.doc), "Set Appearance of Emboss1");
    let (first, names) = feature_faces(&b.doc, boss, body);
    assert!(!first.is_empty());
    // Only the Emboss's own faces: its walls and its tops, no face of the
    // plate it stands on, and not the body as a whole.
    assert!(
        names.iter().all(|n| n.starts_with(&format!("{boss}:"))),
        "{names:?}"
    );
    assert_eq!(
        linked_entry(&b.doc, body, boss).unwrap(),
        json!({"feature": boss, "appearance": "paint_red", "faces": names})
    );
    assert_eq!(painted_in(&b.doc, body, "paint_red"), first);
    let all_faces = b.doc.body_display_colors(body).1.len();
    assert_eq!(
        all_faces,
        first.len(),
        "only the Emboss's faces are painted"
    );

    // A third profile: its faces take the appearance too, without picking
    // them again.
    let three = emboss_def(sketch, &[&first_region, &second_region, &spare], body, &top);
    command(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": boss, "def": three}),
    );
    let (grown, grown_names) = feature_faces(&b.doc, boss, body);
    assert!(grown.len() > first.len(), "{grown:?} {first:?}");
    assert!(names.iter().all(|n| grown_names.contains(n)));
    assert_eq!(painted_in(&b.doc, body, "paint_red"), grown);
    assert_eq!(
        linked_entry(&b.doc, body, boss).unwrap()["faces"],
        json!(grown_names)
    );

    // The first profile taken away: as many faces as at first, but others
    // among them; the first profile's faces are gone, the third's painted.
    let other = emboss_def(sketch, &[&second_region, &spare], body, &top);
    command(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": boss, "def": other}),
    );
    let (now, now_names) = feature_faces(&b.doc, boss, body);
    assert_eq!(now.len(), first.len());
    let gone: Vec<&String> = names.iter().filter(|n| !now_names.contains(n)).collect();
    let come: Vec<&String> = now_names.iter().filter(|n| !names.contains(n)).collect();
    assert!(
        !gone.is_empty() && !come.is_empty(),
        "{names:?} {now_names:?}"
    );
    assert_eq!(painted_in(&b.doc, body, "paint_red"), now);
    assert_eq!(
        linked_entry(&b.doc, body, boss).unwrap()["faces"],
        json!(now_names)
    );
    // Every face is either the Emboss's (painted) or shows the body's look.
    assert_eq!(painted(&b.doc, body).len(), now.len());
}

#[test]
fn a_face_s_own_appearance_comes_first_and_default_takes_the_link_away() {
    let (mut b, boss, _, _, _) = boss_with_spare_profile();
    let body = b.body;
    command(
        &mut b.doc,
        json!({"cmd": "set_body_appearance", "uid": body, "appearance": "steel_satin"}),
    );
    link(&mut b.doc, &[boss], json!("paint_red"));
    let (faces, names) = feature_faces(&b.doc, boss, body);
    // One of the boss's faces gets its own appearance.
    command(
        &mut b.doc,
        json!({"cmd": "set_face_appearance", "uid": body, "faces": [names[0]],
               "appearance": "paint_blue"}),
    );
    assert_eq!(painted_in(&b.doc, body, "paint_blue"), vec![faces[0]]);
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces[1..].to_vec());
    let entry = linked_entry(&b.doc, body, boss).unwrap();
    assert_eq!(entry["faces"], json!(&names[1..]));
    // The bodies query lists the feature's first, the face's own after it.
    let rows = query(&b.doc, json!({"query": "bodies"}));
    let looks = rows[0]["face_appearances"].as_array().unwrap();
    assert_eq!(looks[0]["feature"], json!(boss));
    assert!(looks[0].get("face").is_none());
    assert_eq!(looks[1]["face"], json!(names[0]));
    // The same again is no undo step.
    let depth = query(&b.doc, json!({"query": "document"}))["undo_depth"].clone();
    link(&mut b.doc, &[boss], json!("paint_red"));
    assert_eq!(
        query(&b.doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
    // Default: the link goes, the face keeps its own, the others show the
    // body's appearance again.
    link(&mut b.doc, &[boss], Value::Null);
    assert_eq!(undo_label(&b.doc), "Clear Appearance of Emboss1");
    assert!(linked_entry(&b.doc, body, boss).is_none());
    assert_eq!(painted(&b.doc, body).len(), 1);
    assert_eq!(painted_in(&b.doc, body, "paint_blue"), vec![faces[0]]);
}

#[test]
fn a_move_face_s_appearance_follows_the_faces_it_moves_and_overlaps_go_to_the_later() {
    let mut b = block();
    let body = b.body;
    let end = FaceName::end(b.extrude, b.region.clone()).to_string();
    let wall = side(b.extrude, 1, 0).to_string();
    let added = command(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": {"type": "move_face", "body": body, "faces": [end],
               "transform": {"type": "free", "matrix": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 5]]}}}),
    );
    let mover: FeatureUid = serde_json::from_value(added["uid"].clone()).unwrap();
    // The block's own extrude in blue, the Move Face in red: the moved face
    // is among both, and the later one in the timeline paints it.
    link(&mut b.doc, &[b.extrude], json!("paint_blue"));
    link(&mut b.doc, &[mover], json!("paint_red"));
    let (moved, moved_names) = feature_faces(&b.doc, mover, body);
    assert_eq!(moved_names, vec![end.clone()]);
    assert_eq!(painted_in(&b.doc, body, "paint_red"), moved);
    let blue = painted_in(&b.doc, body, "paint_blue");
    assert!(!blue.contains(&moved[0]));
    let (extruded, _) = feature_faces(&b.doc, b.extrude, body);
    assert_eq!(blue.len() + 1, extruded.len());

    // The Move Face switched to another face: that face shows red now, and
    // the face it left shows the block's blue again, without picking them.
    command(
        &mut b.doc,
        json!({"cmd": "edit_feature", "uid": mover, "def": {"type": "move_face", "body": body,
               "faces": [wall], "transform": {"type": "free",
               "matrix": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 5]]}}}),
    );
    let (now, now_names) = feature_faces(&b.doc, mover, body);
    assert_eq!(now_names, vec![wall]);
    assert_eq!(painted_in(&b.doc, body, "paint_red"), now);
    assert!(painted_in(&b.doc, body, "paint_blue").contains(&moved[0]));
}

#[test]
fn a_fillet_s_appearance_paints_its_rounds_not_its_edges_faces() {
    let mut b = block();
    let body = b.body;
    let fillet = b.fillet(&[&corner(b.extrude, 1, 0)], 2.0);
    link(&mut b.doc, &[fillet], json!("paint_red"));
    let (faces, names) = feature_faces(&b.doc, fillet, body);
    assert!(!faces.is_empty());
    assert!(
        names.iter().all(|n| n.starts_with(&format!("{fillet}:"))),
        "{names:?}"
    );
    // The faces either side of the filleted edge are the block's.
    for wall in [side(b.extrude, 1, 3), side(b.extrude, 1, 0)] {
        assert!(!names.contains(&wall.to_string()));
    }
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
    assert_eq!(painted(&b.doc, body).len(), faces.len());
    // Failed: nothing painted, the block's faces neither; and back once it
    // builds again.
    b.doc.kernel().fail.borrow_mut().insert("fillet");
    b.doc.set_parameter("d3", 25.0).unwrap();
    assert!(
        matches!(
            b.doc.status(fillet),
            Some(mitcad_model::FeatureStatus::Failed(_))
        ),
        "{:?}",
        b.doc.status(fillet)
    );
    assert!(painted(&b.doc, body).is_empty());
    b.doc.kernel().fail.borrow_mut().remove("fillet");
    b.doc.set_parameter("d3", 20.0).unwrap();
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
}

#[test]
fn a_feature_that_changes_two_bodies_paints_both_in_one_step() {
    let mut b = block();
    let first = b.body;
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [100.0, 0.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    let made = b
        .doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let second = BodyUid::new(made, 0);
    // A cut across both.
    let tool = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let slot = b
        .doc
        .add_rectangle(tool, [50.0, 5.0], &num(60.0), &num(5.0))
        .unwrap()
        .region;
    let cut = b
        .doc
        .add_feature(&extrude(tool, &[&slot], 5.0, "cut", &[first, second]), None)
        .unwrap()
        .uid;
    let depth = query(&b.doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap();
    link(&mut b.doc, &[cut], json!("paint_red"));
    assert_eq!(
        query(&b.doc, json!({"query": "document"}))["undo_depth"],
        json!(depth + 1)
    );
    let answer = query(&b.doc, json!({"query": "feature_faces", "uid": cut}));
    assert_eq!(answer["appearance"], "paint_red");
    let bodies: BTreeSet<String> = answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|on| on["body"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        bodies,
        BTreeSet::from([first.to_string(), second.to_string()])
    );
    for body in [first, second] {
        let (faces, _) = feature_faces(&b.doc, cut, body);
        assert!(!faces.is_empty());
        assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
        assert!(linked_entry(&b.doc, body, cut).is_some());
    }
    // One undo takes both away.
    command(&mut b.doc, json!({"cmd": "undo"}));
    for body in [first, second] {
        assert!(painted(&b.doc, body).is_empty());
    }
    command(&mut b.doc, json!({"cmd": "redo"}));
    for body in [first, second] {
        assert!(!painted(&b.doc, body).is_empty());
    }
}

#[test]
fn a_suppressed_rolled_back_or_failed_feature_paints_nothing_until_restored() {
    let (mut b, boss, _, _, _) = boss_with_spare_profile();
    let body = b.body;
    link(&mut b.doc, &[boss], json!("paint_red"));
    let (faces, _) = feature_faces(&b.doc, boss, body);
    // Suppressed.
    command(
        &mut b.doc,
        json!({"cmd": "suppress_feature", "uid": boss, "suppressed": true}),
    );
    assert_eq!(feature_faces(&b.doc, boss, body).0, Vec::<usize>::new());
    assert!(painted(&b.doc, body).is_empty());
    assert!(linked_entry(&b.doc, body, boss).is_none());
    // A link cannot be given while it has no faces.
    let error = refused(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": [boss], "appearance": "paint_blue"}),
    );
    assert!(
        error.contains("has no faces at the timeline marker"),
        "{error}"
    );
    command(
        &mut b.doc,
        json!({"cmd": "suppress_feature", "uid": boss, "suppressed": false}),
    );
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);

    // Rolled back: the marker before it; and back.
    let at = b.doc.state().position(boss).unwrap();
    command(&mut b.doc, json!({"cmd": "set_marker", "position": at}));
    assert!(painted(&b.doc, body).is_empty());
    assert!(linked_entry(&b.doc, body, boss).is_none());
    let end = b.doc.features().count();
    command(&mut b.doc, json!({"cmd": "set_marker", "position": end}));
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
}

#[test]
fn deleting_the_feature_takes_its_link_and_undo_brings_it_back() {
    let (mut b, boss, _, _, _) = boss_with_spare_profile();
    let body = b.body;
    link(&mut b.doc, &[boss], json!("paint_red"));
    let (faces, _) = feature_faces(&b.doc, boss, body);
    command(&mut b.doc, json!({"cmd": "delete_feature", "uid": boss}));
    // Nothing else is painted: no face of the block.
    assert!(painted(&b.doc, body).is_empty());
    assert!(!b.doc.to_json().contains("feature_appearances"));
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
    command(&mut b.doc, json!({"cmd": "redo"}));
    assert!(painted(&b.doc, body).is_empty());
    // The undo and redo of the link itself.
    command(&mut b.doc, json!({"cmd": "undo"}));
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert!(painted(&b.doc, body).is_empty());
    command(&mut b.doc, json!({"cmd": "redo"}));
    assert_eq!(painted_in(&b.doc, body, "paint_red"), faces);
}

#[test]
fn feature_appearances_are_saved_read_back_and_older_designs_have_none() {
    let (mut b, boss, _, _, _) = boss_with_spare_profile();
    let body = b.body;
    let plain = b.doc.to_json();
    link(&mut b.doc, &[boss], json!("paint_red"));
    let saved = b.doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["feature_appearances"],
        json!({(boss.to_string()): "paint_red"})
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(painted(&loaded, body), painted(&b.doc, body));
    assert_eq!(
        linked_entry(&loaded, body, boss),
        linked_entry(&b.doc, body, boss)
    );
    // A design saved before has none.
    assert!(!plain.contains("feature_appearances"));
    let mut old = Document::from_json(&plain, MockKernel::default()).unwrap();
    command(&mut old, json!({"cmd": "recompute"}));
    assert!(painted(&old, body).is_empty());
    // A link of a feature the design does not have is refused.
    let mut broken = file.clone();
    broken["feature_appearances"] = json!({"F99": "paint_red"});
    let Err(error) = Document::from_json(&broken.to_string(), MockKernel::default()) else {
        panic!("a link of a missing feature was read");
    };
    assert!(error.to_string().contains("no feature"), "{error}");
}

#[test]
fn deleting_the_appearance_takes_the_link_and_optimize_design_keeps_a_linked_one() {
    let (mut b, boss, _, _, _) = boss_with_spare_profile();
    let body = b.body;
    command(
        &mut b.doc,
        json!({"cmd": "create_appearance", "id": "lettering", "name": "Lettering"}),
    );
    link(&mut b.doc, &[boss], json!("lettering"));
    let listed = query(
        &b.doc,
        json!({"query": "appearances", "ids": ["lettering"]}),
    );
    assert_eq!(listed[0]["features"], json!([boss]));
    // Optimize Design does not list it: a link uses it.
    let unused = query(&b.doc, json!({"query": "unused_resources"}));
    assert!(!unused.to_string().contains("\"lettering\""), "{unused}");
    let deleted = command(
        &mut b.doc,
        json!({"cmd": "delete_appearance", "id": "lettering"}),
    );
    assert_eq!(deleted["features"], json!([boss]));
    assert!(linked_entry(&b.doc, body, boss).is_none());
    assert!(painted(&b.doc, body).is_empty());
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert!(linked_entry(&b.doc, body, boss).is_some());
}

#[test]
fn a_feature_without_faces_or_not_there_is_refused() {
    let mut b = block();
    let error = refused(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": [b.sketch], "appearance": "paint_red"}),
    );
    assert!(
        error.contains("has no faces at the timeline marker"),
        "{error}"
    );
    let error = refused(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": ["F99"], "appearance": "paint_red"}),
    );
    assert!(error.contains("does not exist"), "{error}");
    let error = refused(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": [], "appearance": "paint_red"}),
    );
    assert!(error.contains("no features"), "{error}");
    // A sketch has no faces to list.
    let answer = query(&b.doc, json!({"query": "feature_faces", "uid": b.sketch}));
    assert_eq!(answer["bodies"], json!([]));
}
