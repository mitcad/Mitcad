// SPDX-License-Identifier: MIT
//! Keep Appearances of the other tools that make one body of several
//! (mitcad#5763, after Combine's, mitcad#5759) with the mock kernel: Split
//! Body by a face or a body leaves the tool face's look on its cut faces;
//! Boundary Fill's cells keep the looks of the tools that bound them, as
//! new bodies and joined into a body; Stitch keeps the sewn bodies' looks;
//! Replace Face's new face takes the look of the face or body it lies on;
//! an extrusion that joins several bodies keeps the looks of those merged
//! into the first. Off (left out), each is as before. Pocket Insert's case
//! is in the assembly tests (`pocket_insert_keep_appearances_5763_tests.rs`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const WHITE: &str = "paint_white";
const BLACK: &str = "paint_black";
const RED: &str = "paint_red";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(text: &str) -> BodyUid {
    text.parse().unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> String {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    reply["uid"].as_str().expect("uid").to_owned()
}

/// A cube of `size` with its lowest corner at `corner`, a new body: its
/// feature's body.
fn cube(doc: &mut Document<MockKernel>, corner: [f64; 3], size: f64) -> String {
    let feature = add(
        doc,
        json!({"type": "box",
               "plane": {"type": "fixed", "origin": corner, "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "length": size, "width": size, "height": size, "operation": "new_body"}),
    );
    format!("{feature}.b0")
}

fn paint(doc: &mut Document<MockKernel>, body: &str, look: &str) {
    command(
        doc,
        json!({"cmd": "set_body_appearance", "uid": body, "appearance": look}),
    );
}

fn paint_face(doc: &mut Document<MockKernel>, body: &str, face: &str, look: &str) {
    command(
        doc,
        json!({"cmd": "set_face_appearance", "uid": body, "faces": [face], "appearance": look}),
    );
}

/// The first name of each face of a body, in the kernel's order.
fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let shape = doc.body_shape(uid(body)).expect("the body");
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect()
}

/// The faces of a body whose names a feature made (`F4:…`).
fn faces_of(doc: &Document<MockKernel>, body: &str, feature: &str) -> Vec<String> {
    let prefix = format!("{feature}:");
    faces(doc, body)
        .into_iter()
        .filter(|face| face.starts_with(&prefix))
        .collect()
}

/// The `bodies` query's entry of a body.
fn body(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no body {uid}"))
}

/// The faces of a body the `bodies` query lists as keeping the look of the
/// body they came from: face -> (appearance, that body).
fn kept(doc: &Document<MockKernel>, uid: &str) -> BTreeMap<String, (String, String)> {
    body(doc, uid)["face_appearances"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["kept"] == true)
        .map(|entry| {
            (
                entry["face"].as_str().unwrap().to_owned(),
                (
                    entry["appearance"].as_str().unwrap().to_owned(),
                    entry["from"].as_str().unwrap().to_owned(),
                ),
            )
        })
        .collect()
}

/// Each face in `faces` keeping `look` from `from`.
fn all(faces: &[String], look: &str, from: &str) -> BTreeMap<String, (String, String)> {
    faces
        .iter()
        .map(|face| (face.clone(), (look.to_owned(), from.to_owned())))
        .collect()
}

/// `value` with Keep Appearances on.
fn keeping(mut value: Value) -> Value {
    value["keep_appearances"] = json!(true);
    value
}

/// A white 20 mm cube at the origin (F1.b0) and a black one at (10, 10, 10)
/// (F2.b0): they share the cube from 10 to 20.
fn white_and_black() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let white = cube(&mut doc, [0.0, 0.0, 0.0], 20.0);
    let black = cube(&mut doc, [10.0, 10.0, 10.0], 20.0);
    paint(&mut doc, &white, WHITE);
    paint(&mut doc, &black, BLACK);
    (doc, white, black)
}

// Split Body.

/// The split of the white cube by `tool`, its kernel naming the cut faces
/// after the tool's faces as the geometry kernel does: the split's uid.
fn split_by(doc: &mut Document<MockKernel>, white: &str, tool: Value, keep: bool) -> String {
    doc.kernel().split_keys.set(true);
    let value = json!({"type": "split_body", "bodies": [white], "tool": tool});
    add(doc, if keep { keeping(value) } else { value })
}

#[test]
fn a_split_by_a_body_or_a_face_leaves_the_tool_look_on_the_cut_faces() {
    for by_face in [false, true] {
        let (mut doc, white, black) = white_and_black();
        let black_faces = faces(&doc, &black);
        let tool = if by_face {
            json!({"body": black, "face": black_faces[2]})
        } else {
            json!({"body": black})
        };
        let split = split_by(&mut doc, &white, tool, true);
        let piece = format!("{split}.b0");
        for body_uid in [&white, &piece] {
            let cut = faces_of(&doc, body_uid, &split);
            assert_eq!(cut.len(), 1, "{body_uid}: {cut:?}");
            assert_eq!(
                kept(&doc, body_uid),
                all(&cut, BLACK, &black),
                "by a face: {by_face}, {body_uid}"
            );
            // The pieces themselves stay white.
            assert_eq!(body(&doc, body_uid)["appearance"], WHITE);
        }
        assert!(doc.to_json().contains("keep_appearances"));
    }
}

#[test]
fn a_split_tool_face_of_its_own_look_wins_over_the_tool_body() {
    let (mut doc, white, black) = white_and_black();
    let black_faces = faces(&doc, &black);
    paint_face(&mut doc, &black, &black_faces[2], RED);
    let split = split_by(
        &mut doc,
        &white,
        json!({"body": black, "face": black_faces[2]}),
        true,
    );
    let cut = faces_of(&doc, &white, &split);
    assert_eq!(kept(&doc, &white), all(&cut, RED, &black));
}

#[test]
fn a_split_by_a_plane_or_with_the_option_off_keeps_no_look() {
    let (mut doc, white, _) = white_and_black();
    split_by(&mut doc, &white, json!("xy"), true);
    assert!(kept(&doc, &white).is_empty());

    let (mut doc, white, black) = white_and_black();
    split_by(&mut doc, &white, json!({"body": black}), false);
    assert!(body(&doc, &white).get("face_appearances").is_none());
    assert!(doc.kept_face_looks(uid(&white)).is_empty());
    assert!(!doc.to_json().contains("keep_appearances"));
}

#[test]
fn a_split_preview_shows_the_tool_look_as_the_result_will() {
    let (mut doc, white, black) = white_and_black();
    doc.kernel().split_keys.set(true);
    let value = keeping(json!({"type": "split_body", "bodies": [white], "tool": {"body": black}}));
    let preview = doc.preview_add(&def(value), None).unwrap();
    let looks = preview
        .face_looks
        .get(&uid(&white))
        .expect("the white piece's face looks");
    assert_eq!(looks.len(), 1, "{looks:?}");
    assert_eq!(looks[0].appearance, BLACK);
    assert_eq!(looks[0].kept_from, Some(uid(&black)));
}

// Boundary Fill.

fn fill(white: &str, black: &str, operation: &str, participants: &[&str]) -> Value {
    json!({"type": "boundary_fill", "tools": [white, black], "cells": [[15, 15, 15]],
           "operation": operation, "participants": participants})
}

#[test]
fn a_filled_cell_keeps_the_looks_of_the_tools_that_bound_it() {
    let (mut doc, white, black) = white_and_black();
    let white_faces = faces(&doc, &white);
    let black_faces = faces(&doc, &black);
    let feature = add(&mut doc, keeping(fill(&white, &black, "new_body", &[])));
    let cell = format!("{feature}.b0");
    let mut expected = all(&white_faces, WHITE, &white);
    expected.extend(all(&black_faces, BLACK, &black));
    assert_eq!(kept(&doc, &cell), expected);
    // The tools stay as they were.
    assert!(kept(&doc, &white).is_empty());
    assert!(kept(&doc, &black).is_empty());
}

#[test]
fn a_cell_joined_into_a_body_keeps_the_tool_looks_and_the_body_its_own() {
    let (mut doc, white, black) = white_and_black();
    let red = cube(&mut doc, [5.0, 5.0, 5.0], 20.0);
    paint(&mut doc, &red, RED);
    let white_faces = faces(&doc, &white);
    let black_faces = faces(&doc, &black);
    add(&mut doc, keeping(fill(&white, &black, "join", &[&red])));
    let mut expected = all(&white_faces, WHITE, &white);
    expected.extend(all(&black_faces, BLACK, &black));
    assert_eq!(kept(&doc, &red), expected);
    assert_eq!(body(&doc, &red)["appearance"], RED);
}

#[test]
fn a_fill_with_the_option_off_keeps_no_look() {
    let (mut doc, white, black) = white_and_black();
    let feature = add(&mut doc, fill(&white, &black, "new_body", &[]));
    let cell = format!("{feature}.b0");
    assert!(body(&doc, &cell).get("face_appearances").is_none());
    assert!(!doc.to_json().contains("keep_appearances"));
}

// Stitch.

/// Two surface bodies, white (F2.b0) and black (F2.b1), of a patch of two
/// rectangles.
fn white_and_black_sheets() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let a = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(10.0))
        .unwrap()
        .region;
    let b = doc
        .add_rectangle(sketch, [20.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let patch = add(
        &mut doc,
        json!({"type": "patch", "profiles": [{"sketch": sketch, "region": a},
                                             {"sketch": sketch, "region": b}]}),
    );
    let white = format!("{patch}.b0");
    let black = format!("{patch}.b1");
    paint(&mut doc, &white, WHITE);
    paint(&mut doc, &black, BLACK);
    (doc, white, black)
}

#[test]
fn a_stitch_keeps_the_looks_of_the_bodies_sewn_into_the_first() {
    let (mut doc, white, black) = white_and_black_sheets();
    let black_faces = faces(&doc, &black);
    add(
        &mut doc,
        keeping(json!({"type": "stitch", "bodies": [white, black], "tolerance": 0.01})),
    );
    assert!(doc.body_shape(uid(&black)).is_none(), "sewn into the first");
    assert_eq!(kept(&doc, &white), all(&black_faces, BLACK, &black));
    assert_eq!(body(&doc, &white)["appearance"], WHITE);
}

#[test]
fn a_stitch_with_the_option_off_keeps_no_look() {
    let (mut doc, white, black) = white_and_black_sheets();
    add(
        &mut doc,
        json!({"type": "stitch", "bodies": [white, black], "tolerance": 0.01}),
    );
    assert!(body(&doc, &white).get("face_appearances").is_none());
    assert!(!doc.to_json().contains("keep_appearances"));
}

// Replace Face.

/// The white cube's first face replaced by `target`: the new face's name.
fn replace(
    doc: &mut Document<MockKernel>,
    white: &str,
    target: Value,
    keep: bool,
) -> (String, String) {
    doc.kernel().replaces_faces.set(true);
    let face = faces(doc, white)[0].clone();
    let value = json!({"type": "replace_face", "body": white, "faces": [face], "target": target});
    let feature = add(doc, if keep { keeping(value) } else { value });
    let new = faces_of(doc, white, &feature);
    assert_eq!(new.len(), 1, "{new:?}");
    (feature, new[0].clone())
}

#[test]
fn a_replaced_face_takes_the_look_of_the_face_it_lies_on() {
    let (mut doc, white, black) = white_and_black();
    let black_faces = faces(&doc, &black);
    let (_, new) = replace(
        &mut doc,
        &white,
        json!({"body": black, "face": black_faces[1]}),
        true,
    );
    assert_eq!(
        kept(&doc, &white),
        all(std::slice::from_ref(&new), BLACK, &black)
    );
    // That face's own look wins over its body's, live.
    paint_face(&mut doc, &black, &black_faces[1], RED);
    assert_eq!(kept(&doc, &white), all(&[new], RED, &black));
}

#[test]
fn a_face_replaced_by_a_body_takes_the_body_look() {
    let (mut doc, white, black) = white_and_black();
    let (_, new) = replace(&mut doc, &white, json!({"body": black}), true);
    assert_eq!(kept(&doc, &white), all(&[new], BLACK, &black));
}

#[test]
fn a_face_replaced_by_a_plane_or_with_the_option_off_keeps_no_look() {
    let (mut doc, white, _) = white_and_black();
    replace(&mut doc, &white, json!("xy"), true);
    assert!(kept(&doc, &white).is_empty());

    let (mut doc, white, black) = white_and_black();
    replace(&mut doc, &white, json!({"body": black}), false);
    assert!(body(&doc, &white).get("face_appearances").is_none());
    assert!(!doc.to_json().contains("keep_appearances"));
}

// An extrusion's join of several bodies.

/// An extrusion of a rectangle over both cubes, joining `participants`.
fn extrude_join(doc: &mut Document<MockKernel>, participants: &[&str], keep: bool) -> String {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(30.0), &num(30.0))
        .unwrap()
        .region;
    let value = json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                       "extent": {"type": "distance", "distance": 5}, "operation": "join",
                       "participants": participants});
    add(doc, if keep { keeping(value) } else { value })
}

#[test]
fn a_join_of_several_bodies_keeps_the_looks_of_those_merged_into_the_first() {
    let (mut doc, white, black) = white_and_black();
    let black_faces = faces(&doc, &black);
    let extrude = extrude_join(&mut doc, &[&white, &black], true);
    assert!(doc.body_shape(uid(&black)).is_none(), "merged into white");
    assert_eq!(kept(&doc, &white), all(&black_faces, BLACK, &black));
    // The extrusion's own faces are the white body's.
    assert!(!faces_of(&doc, &white, &extrude).is_empty());
    assert!(
        kept(&doc, &white)
            .keys()
            .all(|face| !face.starts_with(&format!("{extrude}:")))
    );
    assert_eq!(body(&doc, &white)["appearance"], WHITE);
}

#[test]
fn a_join_into_one_body_or_with_the_option_off_keeps_no_look() {
    let (mut doc, white, _) = white_and_black();
    extrude_join(&mut doc, &[&white], true);
    assert!(kept(&doc, &white).is_empty());

    let (mut doc, white, black) = white_and_black();
    extrude_join(&mut doc, &[&white, &black], false);
    assert!(body(&doc, &white).get("face_appearances").is_none());
    assert!(!doc.to_json().contains("keep_appearances"));
}
