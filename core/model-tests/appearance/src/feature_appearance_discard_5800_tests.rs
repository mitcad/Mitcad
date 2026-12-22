// SPDX-License-Identifier: MIT
//! Appearances that follow a feature's faces through Discard History
//! (mitcad#5800, follow-up of mitcad#5754): the features go, and each
//! link becomes face appearances of the faces it painted, so the same
//! faces show the same appearance; one undo step brings the links back,
//! and the design file keeps the faces' appearances.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{Block, block, corner};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, request: Value) -> Value {
    serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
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

/// The body's `face_appearances`, as the `bodies` query lists them.
fn face_entries(doc: &Document<MockKernel>, body: BodyUid) -> Vec<Value> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == json!(body))
        .and_then(|b| b.get("face_appearances"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The block with a Fillet on a corner and Extrude2 joined into it, the
/// Fillet's rounds in blue, Extrude2's faces in red and one of Extrude2's
/// faces green of its own: (the block, the Fillet, Extrude2).
fn painted_block() -> (Block, FeatureUid, FeatureUid) {
    let mut b = block();
    let fillet = b.fillet(&[&corner(b.extrude, 1, 0)], 2.0);
    let (_, _, boss) = b.join_boss();
    for uid in [fillet, boss] {
        assert!(b.doc.status(uid).is_some_and(|s| s.is_ok()), "{uid}");
    }
    command(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": [boss], "appearance": "paint_red"}),
    );
    command(
        &mut b.doc,
        json!({"cmd": "set_feature_appearance", "features": [fillet],
               "appearance": "paint_blue"}),
    );
    let boss_faces = b.doc.feature_faces(boss);
    assert_eq!(boss_faces.len(), 1, "{boss_faces:?}");
    assert!(boss_faces[0].names.len() >= 2, "{boss_faces:?}");
    command(
        &mut b.doc,
        json!({"cmd": "set_face_appearance", "uid": b.body,
               "faces": [boss_faces[0].names[0]], "appearance": "paint_green"}),
    );
    (b, fillet, boss)
}

#[test]
fn discard_history_keeps_the_look_of_faces_that_followed_features() {
    let (mut b, fillet, boss) = painted_block();
    let body = b.body;
    let before = painted(&b.doc, body);
    let colors: Vec<Value> = ["paint_red", "paint_blue", "paint_green"]
        .iter()
        .map(|id| display_color(&b.doc, id))
        .collect();
    for color in &colors {
        assert!(before.values().any(|c| c == color), "{color} in {before:?}");
    }
    let links = b.doc.feature_appearances();
    assert_eq!(
        links,
        vec![
            (fillet, "paint_blue".to_owned()),
            (boss, "paint_red".to_owned())
        ]
    );

    command(&mut b.doc, json!({"cmd": "discard_history"}));
    let label = undo_label(&b.doc);
    assert!(
        label
            .as_str()
            .is_some_and(|l| l.starts_with("Discard History of")),
        "{label}"
    );
    // The features and their links are gone; the new body's faces show
    // what the old body's did, as appearances of their own.
    assert!(b.doc.feature_appearances().is_empty());
    assert!(b.doc.status(boss).is_none() && b.doc.status(fillet).is_none());
    let bodies = b.doc.component_bodies(ComponentUid::ROOT);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let new = bodies[0];
    assert_ne!(new, body);
    assert_eq!(painted(&b.doc, new), before);
    let entries = face_entries(&b.doc, new);
    assert!(!entries.is_empty());
    for entry in &entries {
        assert!(entry.get("feature").is_none(), "{entry}");
        assert!(
            !entry["faces"].as_array().unwrap().is_empty(),
            "every face appearance finds its face: {entry}"
        );
    }

    // Saved and opened again: the same faces, the same appearances.
    let saved = b.doc.to_json();
    assert!(!saved.contains("feature_appearances"));
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(painted(&loaded, new), before);

    // One undo step brings the features and their links back.
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(b.doc.feature_appearances(), links);
    assert!(b.doc.status(boss).is_some_and(|s| s.is_ok()));
    assert_eq!(painted(&b.doc, body), before);
    assert!(
        face_entries(&b.doc, body)
            .iter()
            .any(|e| e["feature"] == json!(boss))
    );
    command(&mut b.doc, json!({"cmd": "redo"}));
    assert!(b.doc.feature_appearances().is_empty());
    assert_eq!(painted(&b.doc, new), before);
}

#[test]
fn the_discard_plan_changes_nothing_of_the_links() {
    let (b, fillet, boss) = painted_block();
    let before = painted(&b.doc, b.body);
    let plan = query(&b.doc, json!({"query": "discard_history"}));
    assert!(plan.is_object(), "{plan}");
    assert_eq!(b.doc.feature_appearances().len(), 2);
    assert!(b.doc.status(fillet).is_some() && b.doc.status(boss).is_some());
    assert_eq!(painted(&b.doc, b.body), before);
}
