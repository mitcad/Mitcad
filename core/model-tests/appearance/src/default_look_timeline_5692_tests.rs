// SPDX-License-Identifier: MIT
//! The default material's look (Steel - Satin) with suppressed, failed and
//! rolled-back features (mitcad#5692, a follow-up of mitcad#5654): the
//! save leaves its fetched set out when no body shows the look, read from
//! the evaluation also when not every feature is built. A suppressed
//! feature makes no body, a failed one leaves the bodies it was given; a
//! feature after the timeline marker that may make bodies keeps the set,
//! as what it would make is not known. A body whose every face has an
//! appearance of its own shows none of the look.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const EDGE: &str = "E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}";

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

fn unused(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.query(r#"{"query": "unused_resources"}"#).unwrap()).unwrap()
}

/// A small PNG file's first bytes, told apart by `tag`.
fn png(tag: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', tag, 2, 3]);
    bytes
}

fn base64(bytes: &[u8]) -> String {
    mitcad_model::internal::base64::encode(bytes)
}

/// Satin steel's fetched set.
fn steel_set() -> Value {
    let asset = "satin_steel";
    json!({
        "path": format!("{asset}_diff_2k.jpg"), "size": [1800, 1800], "projection": "grain",
        "data": base64(&png(1)),
        "normal": {"path": format!("{asset}_nor_gl_2k.jpg"), "data": base64(&png(2))},
        "source": {"id": "polyhaven", "asset": asset, "resolution": "2k",
                   "license": "CC0-1.0", "url": format!("https://polyhaven.com/a/{asset}")}
    })
}

/// The reported steps: a 20 x 20 x 20 block (F1, F2: F2.b0) without a
/// material, set to Steel - Satin, its set fetched and embedded, then set
/// to Paint - Red. No body shows the default material's look.
fn red_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "steel_satin"},
        ]),
    );
    let answer = command(
        &mut doc,
        json!({"cmd": "embed_library_texture", "appearance": "steel_satin", "texture": steel_set()}),
    );
    assert_eq!(answer["changed"], true, "{answer}");
    assert!(keeps_steel(&doc));
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "paint_red"}),
    );
    assert!(!keeps_steel(&doc));
    doc
}

/// A second block beside the first: a sketch (`sketch`, the next feature)
/// and its extrusion as a new body without a material, which shows the
/// default material's look.
fn add_second_block(doc: &mut Document<MockKernel>, sketch: &str) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [40, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
}

/// Whether a saved design file keeps the set of Steel - Satin.
fn keeps_steel(doc: &Document<MockKernel>) -> bool {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file.get("library_textures")
        .and_then(Value::as_array)
        .is_some_and(|sets| sets.iter().any(|s| s["appearance"] == "steel_satin"))
}

fn remove_steel() -> Value {
    json!({"cmd": "remove_unused_resources",
           "items": [{"kind": "library_texture", "id": "steel_satin"}]})
}

/// Optimize Design finds the set in use: its removal is refused.
fn steel_in_use(doc: &mut Document<MockKernel>) -> bool {
    match doc.command(&remove_steel().to_string()) {
        Ok(_) => {
            command(doc, json!({"cmd": "undo"}));
            false
        }
        Err(e) => {
            assert!(
                e.to_string().contains("is in use: nothing was removed."),
                "{e}"
            );
            true
        }
    }
}

#[test]
fn a_suppressed_feature_makes_no_body_that_keeps_the_default_looks_set() {
    let mut doc = red_block();
    // The second block (F3, F4) shows the default material's look: kept,
    // in use.
    add_second_block(&mut doc, "F3");
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
    // Suppressed, its extrusion makes no body: the red block alone shows
    // nothing of the look, so the save leaves the set out, and Optimize
    // Design does not find it in use (the file does not hold it, so it is
    // not listed either).
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F4"}));
    assert!(!keeps_steel(&doc));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    assert!(!steel_in_use(&mut doc));
    // The open design keeps the set: no longer suppressed, the block shows
    // the look again and the save keeps it.
    assert_eq!(doc.library_looks().len(), 1);
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": "F4", "suppressed": false}),
    );
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
    // A body that shows the look keeps the set also with a suppressed
    // feature: the first block back to its material's look.
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F4"}));
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    assert!(keeps_steel(&doc));
    let error = refused(&mut doc, remove_steel());
    assert!(error.contains("is in use: nothing was removed."), "{error}");
}

#[test]
fn a_failed_feature_leaves_the_bodies_it_was_given() {
    let mut doc = red_block();
    // A fillet of the red block that fails: the block stays as the
    // extrusion made it, red.
    doc.kernel().fail.borrow_mut().insert("fillet");
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": [EDGE], "radius": 2}}),
    );
    assert_eq!(added["uid"], "F3");
    assert_eq!(added["failed_features"][0]["uid"], "F3", "{added}");
    assert!(!keeps_steel(&doc));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    assert!(!steel_in_use(&mut doc));
    // The failed extrusion of a second block (F4, F5) makes no body
    // either.
    doc.kernel().fail.borrow_mut().insert("extrude");
    add_second_block(&mut doc, "F4");
    doc.kernel().fail.borrow_mut().remove("extrude");
    assert!(!keeps_steel(&doc));
    // The red block back to its material's look shows it: kept, also with
    // the failed features.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
}

#[test]
fn rolled_back_features_count_by_what_they_may_make() {
    let mut doc = red_block();
    // A sketch after the marker makes no body: the set is left out.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    assert!(!keeps_steel(&doc));
    assert!(!steel_in_use(&mut doc));
    // An extrusion after the marker may make a body that shows the look,
    // and the file keeps it: not known, so the set is kept.
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    assert!(keeps_steel(&doc));
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
    // Suppressed as well, it makes no body: left out again.
    command(&mut doc, json!({"cmd": "set_marker", "position": 4}));
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F4"}));
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    assert!(!keeps_steel(&doc));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    // A body before the marker that shows the look keeps the set, rolled
    // back or not.
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
}

#[test]
fn a_body_with_an_appearance_on_every_face_shows_none_of_its_look() {
    let mut doc = red_block();
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": null}),
    );
    assert!(keeps_steel(&doc));
    let sides: Vec<String> = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"]
        .iter()
        .map(|side| format!("F2:side({side})"))
        .collect();
    let mut faces = sides.clone();
    faces.push(format!("F2:start({R})"));
    // Five of the six faces red: the end face shows the look.
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": faces,
               "appearance": "paint_red"}),
    );
    assert!(keeps_steel(&doc));
    assert!(steel_in_use(&mut doc));
    // The end face blue: no face shows it any more.
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [format!("F2:end({R})")],
               "appearance": "paint_blue"}),
    );
    assert!(!keeps_steel(&doc));
    assert_eq!(unused(&doc), json!({"kinds": [], "bytes": 0}));
    // Undone, the end face shows it again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(keeps_steel(&doc));
}
