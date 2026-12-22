// SPDX-License-Identifier: MIT
//! Combine's Keep Appearances (mitcad#5759, GitHub mitcad/Mitcad#1795)
//! with the mock kernel, whose booleans keep every face's name: a black
//! cube cut into a white one leaves black faces where it cut and white
//! ones elsewhere, whether the tool stays (hidden) or goes. A tool face's
//! own appearance wins over its body's; two differently finished cutters
//! each leave their own; a face of two tools that disagree, and one merged
//! with the target, keeps the target's look. Join, Intersect, the pieces
//! of a split, Target Bodies, a tool placed by an occurrence and a chain
//! of combines keep them too; an edit of the result's face wins; Keep
//! Appearances off, a suppression, undo and redo leave nothing behind;
//! saved and opened again, previewed and exported as STEP, the faces show
//! the same. Off, a combine is as before.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{ExportFormat, ExportOptions, ExportPlacement, FaceColor};
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Transform, test_support::def};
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

/// A cube of `size` at `corner` in the active component: its feature's
/// body.
fn cube(doc: &mut Document<MockKernel>, corner: [f64; 2], size: f64) -> String {
    let feature = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                        "corner": corner, "length": size, "width": size, "height": size,
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(feature, 0).to_string()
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

/// The faces of a body whose names a feature made (`F2:…`).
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
            assert_eq!(entry["faces"], json!([entry["face"]]), "{entry}");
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

/// The faces of a body with appearances of their own, as the `bodies`
/// query lists them: face -> appearance.
fn own(doc: &Document<MockKernel>, uid: &str) -> BTreeMap<String, String> {
    body(doc, uid)["face_appearances"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry.get("kept").is_none())
        .map(|entry| {
            (
                entry["face"].as_str().unwrap().to_owned(),
                entry["appearance"].as_str().unwrap().to_owned(),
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

fn combine(target: &str, tools: Value, operation: &str) -> Value {
    json!({"type": "combine", "target": target, "tools": tools, "operation": operation,
           "keep_appearances": true})
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> String {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    reply["uid"].as_str().expect("uid").to_owned()
}

/// A white cube with a black one over a corner of it.
fn white_and_black() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let white = cube(&mut doc, [0.0, 0.0], 10.0);
    let black = cube(&mut doc, [5.0, 5.0], 10.0);
    paint(&mut doc, &white, WHITE);
    paint(&mut doc, &black, BLACK);
    (doc, white, black)
}

#[test]
fn a_cut_leaves_black_faces_in_a_white_body_with_the_tool_consumed() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    assert_eq!(tool_faces.len(), 6);
    add(&mut doc, combine(&white, json!([black]), "cut"));
    assert!(
        doc.body_shape(uid(&black)).is_none(),
        "the tool is consumed"
    );
    // The faces the tool left are black, the target's own white.
    assert_eq!(kept(&doc, &white), all(&tool_faces, BLACK, &black));
    assert!(own(&doc, &white).is_empty());
    assert_eq!(body(&doc, &white)["appearance"], WHITE);
    let looks = doc.kept_face_looks(uid(&white));
    assert_eq!(looks.len(), 6);
    for look in &looks {
        assert_eq!(faces(&doc, &white)[look.index], look.face);
    }
    // Nothing was written into the body's attributes.
    assert!(doc.body_attributes(uid(&white)).face_appearances.is_empty());
}

#[test]
fn a_kept_and_hidden_tool_leaves_the_same_faces() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    let mut value = combine(&white, json!([black]), "cut");
    value["keep_tools"] = json!(true);
    add(&mut doc, value);
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": black, "visible": false}),
    );
    assert!(doc.body_shape(uid(&black)).is_some(), "the tool stays");
    assert_eq!(kept(&doc, &white), all(&tool_faces, BLACK, &black));
    // The tool itself shows its own look, nothing kept.
    assert!(kept(&doc, &black).is_empty());
}

#[test]
fn off_the_result_shows_the_target_look_as_before() {
    let (mut doc, white, black) = white_and_black();
    add(
        &mut doc,
        json!({"type": "combine", "target": white, "tools": [black], "operation": "cut"}),
    );
    assert!(body(&doc, &white).get("face_appearances").is_none());
    assert!(doc.kept_face_looks(uid(&white)).is_empty());
    assert!(!doc.to_json().contains("keep_appearances"));
}

#[test]
fn a_tool_face_of_its_own_look_wins_over_the_tool_body() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    paint_face(&mut doc, &black, &tool_faces[0], RED);
    add(&mut doc, combine(&white, json!([black]), "cut"));
    let mut expected = all(&tool_faces, BLACK, &black);
    expected.insert(tool_faces[0].clone(), (RED.to_owned(), black.clone()));
    assert_eq!(kept(&doc, &white), expected);
}

#[test]
fn two_differently_finished_cutters_each_leave_their_own_whatever_their_order() {
    for order in [0, 1] {
        let (mut doc, white, black) = white_and_black();
        let red = cube(&mut doc, [-5.0, -5.0], 10.0);
        paint(&mut doc, &red, RED);
        let black_faces = faces(&doc, &black);
        let red_faces = faces(&doc, &red);
        let tools = if order == 0 {
            json!([black, red])
        } else {
            json!([red, black])
        };
        add(&mut doc, combine(&white, tools, "cut"));
        let mut expected = all(&black_faces, BLACK, &black);
        expected.extend(all(&red_faces, RED, &red));
        assert_eq!(kept(&doc, &white), expected, "order {order}");
    }
}

#[test]
fn join_and_intersect_keep_the_tool_look_too() {
    for operation in ["join", "intersect"] {
        let (mut doc, white, black) = white_and_black();
        let tool_faces = faces(&doc, &black);
        add(&mut doc, combine(&white, json!([black]), operation));
        assert_eq!(
            kept(&doc, &white),
            all(&tool_faces, BLACK, &black),
            "{operation}"
        );
        assert_eq!(body(&doc, &white)["appearance"], WHITE, "{operation}");
    }
}

#[test]
fn each_piece_of_a_split_target_keeps_the_tool_look() {
    let (mut doc, white, black) = white_and_black();
    doc.kernel().split.set(Some(2));
    let tool_faces = faces(&doc, &black);
    let feature = add(&mut doc, combine(&white, json!([black]), "cut"));
    let piece = format!("{feature}.b0");
    assert!(doc.body_shape(uid(&piece)).is_some(), "two pieces");
    for body_uid in [&white, &piece] {
        assert_eq!(
            kept(&doc, body_uid),
            all(&tool_faces, BLACK, &black),
            "{body_uid}"
        );
    }
    // The new piece shows the target's look, made from it.
    assert_eq!(body(&doc, &piece)["appearance"], WHITE);
}

#[test]
fn a_face_of_two_tools_that_disagree_keeps_the_target_look() {
    let (mut doc, white, black) = white_and_black();
    let red = cube(&mut doc, [-5.0, -5.0], 10.0);
    paint(&mut doc, &red, RED);
    let black_faces = faces(&doc, &black);
    let red_faces = faces(&doc, &red);
    // One black face carries a red face's name too (a face merged from
    // both): it and that red face are of both tools.
    doc.kernel()
        .face_aliases
        .lock()
        .unwrap()
        .insert(black_faces[0].clone(), vec![red_faces[0].clone()]);
    add(&mut doc, combine(&white, json!([black, red]), "cut"));
    let mut expected = all(&black_faces[1..], BLACK, &black);
    expected.extend(all(&red_faces[1..], RED, &red));
    assert_eq!(kept(&doc, &white), expected);
}

#[test]
fn a_face_of_two_tools_that_agree_keeps_their_look() {
    let (mut doc, white, black) = white_and_black();
    let other = cube(&mut doc, [-5.0, -5.0], 10.0);
    paint(&mut doc, &other, BLACK);
    let black_faces = faces(&doc, &black);
    let other_faces = faces(&doc, &other);
    doc.kernel()
        .face_aliases
        .lock()
        .unwrap()
        .insert(black_faces[0].clone(), vec![other_faces[0].clone()]);
    add(&mut doc, combine(&white, json!([black, other]), "cut"));
    let looks = kept(&doc, &white);
    assert_eq!(looks.len(), 12, "{looks:?}");
    assert!(looks.values().all(|(look, _)| look == BLACK), "{looks:?}");
    // Of the two, the first in the list is named, not chosen by it.
    assert_eq!(looks[&black_faces[0]].1, black);
}

#[test]
fn a_face_merged_with_the_target_keeps_the_target_look() {
    let (mut doc, white, black) = white_and_black();
    let black_faces = faces(&doc, &black);
    let white_faces = faces(&doc, &white);
    doc.kernel()
        .face_aliases
        .lock()
        .unwrap()
        .insert(black_faces[0].clone(), vec![white_faces[0].clone()]);
    add(&mut doc, combine(&white, json!([black]), "join"));
    assert_eq!(kept(&doc, &white), all(&black_faces[1..], BLACK, &black));
}

#[test]
fn an_edit_of_the_result_face_wins_and_nothing_stale_stays() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    let feature = add(&mut doc, combine(&white, json!([black]), "cut"));
    // The result's face painted by hand wins over the kept look.
    paint_face(&mut doc, &white, &tool_faces[1], RED);
    let rest: Vec<String> = tool_faces
        .iter()
        .filter(|f| **f != tool_faces[1])
        .cloned()
        .collect();
    assert_eq!(kept(&doc, &white), all(&rest, BLACK, &black));
    assert_eq!(
        own(&doc, &white),
        BTreeMap::from([(tool_faces[1].clone(), RED.to_owned())])
    );
    // Off: the kept faces go, the face painted by hand stays.
    let mut off = combine(&white, json!([black]), "cut");
    off["keep_appearances"] = json!(false);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": feature, "def": off}),
    );
    assert!(kept(&doc, &white).is_empty());
    assert_eq!(own(&doc, &white).len(), 1);
    // Undo and redo.
    assert!(doc.undo().is_some());
    assert_eq!(kept(&doc, &white), all(&rest, BLACK, &black));
    assert!(doc.redo().is_some());
    assert!(kept(&doc, &white).is_empty());
    assert!(doc.undo().is_some());
    // Suppressed: nothing kept; back again: kept.
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": feature}));
    assert!(kept(&doc, &white).is_empty());
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": feature, "suppressed": false}),
    );
    assert_eq!(kept(&doc, &white), all(&rest, BLACK, &black));
}

#[test]
fn saved_and_opened_again_the_faces_show_the_same() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    add(&mut doc, combine(&white, json!([black]), "cut"));
    let saved = doc.to_json();
    // The file is pretty-printed: compare the compact form of its value.
    let compact = serde_json::from_str::<Value>(&saved).unwrap().to_string();
    assert!(compact.contains("\"keep_appearances\":true"), "{saved}");
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(kept(&doc, &white), all(&tool_faces, BLACK, &black));
}

#[test]
fn the_preview_shows_the_faces_the_result_shows() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    let add_command = json!({"cmd": "add_feature",
                             "def": combine(&white, json!([black]), "cut")});
    let report: Value =
        serde_json::from_str(&doc.preview(&add_command.to_string()).unwrap()).unwrap();
    let row = report["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == white.as_str())
        .cloned()
        .expect("the target in the preview");
    let previewed: BTreeMap<String, String> = row["face_appearances"]
        .as_array()
        .expect("face appearances in the preview")
        .iter()
        .map(|entry| {
            assert_eq!(entry["kept"], true, "{entry}");
            assert_eq!(entry["from"], black.as_str(), "{entry}");
            (
                entry["face"].as_str().unwrap().to_owned(),
                entry["appearance"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let expected: BTreeMap<String, String> = tool_faces
        .iter()
        .map(|f| (f.clone(), BLACK.to_owned()))
        .collect();
    assert_eq!(previewed, expected);
    // Committed: the same.
    command(&mut doc, add_command);
    assert_eq!(kept(&doc, &white), all(&tool_faces, BLACK, &black));
}

#[test]
fn a_step_file_writes_the_kept_faces_colors() {
    let (mut doc, white, black) = white_and_black();
    add(&mut doc, combine(&white, json!([black]), "cut"));
    let black_color = doc.appearance(BLACK).expect("black").display_color();
    let tool_faces = faces_of(&doc, &white, &uid(&black).feature.to_string());
    let expected: Vec<FaceColor> = faces(&doc, &white)
        .iter()
        .enumerate()
        .filter(|(_, face)| tool_faces.contains(face))
        .map(|(face, _)| FaceColor {
            face,
            color: black_color,
        })
        .collect();
    assert_eq!(expected.len(), 6);
    doc.export_bodies(
        "/out/kept.step",
        &[],
        &ExportOptions::new(ExportFormat::Step),
        &BTreeMap::new(),
        &ExportPlacement::default(),
    )
    .unwrap();
    let written = doc
        .kernel()
        .written_face_colors
        .borrow()
        .last()
        .cloned()
        .expect("a file written");
    assert_eq!(written, vec![expected]);
}

#[test]
fn a_chain_of_combines_keeps_each_first_tool_look() {
    let (mut doc, white, black) = white_and_black();
    let red = cube(&mut doc, [8.0, 8.0], 4.0);
    paint(&mut doc, &red, RED);
    let red_faces = faces(&doc, &red);
    let black_faces = faces(&doc, &black);
    // The red cube cut into the black one, then the black one into the
    // white one: each face shows the body it first came from.
    add(&mut doc, combine(&black, json!([red]), "cut"));
    add(&mut doc, combine(&white, json!([black]), "cut"));
    let mut expected = all(&black_faces, BLACK, &black);
    expected.extend(all(&red_faces, RED, &black));
    assert_eq!(kept(&doc, &white), expected);
}

#[test]
fn target_bodies_each_keep_the_tool_look() {
    let mut doc = Document::new(MockKernel::default());
    let first = cube(&mut doc, [0.0, 0.0], 10.0);
    let second = cube(&mut doc, [12.0, 0.0], 10.0);
    let tool = cube(&mut doc, [5.0, 2.0], 10.0);
    for body in [&first, &second] {
        paint(&mut doc, body, WHITE);
    }
    paint(&mut doc, &tool, BLACK);
    let tool_faces = faces(&doc, &tool);
    let root = json!({"component": "C0", "occurrence": ""});
    let picked: Vec<Value> = [&first, &second]
        .iter()
        .map(|b| json!({"component": "C0", "occurrence": "", "body": b}))
        .collect();
    add(
        &mut doc,
        json!({"type": "combine", "tools": [tool], "operation": "cut", "keep_appearances": true,
               "cut_scope": {"context": root,
                             "targets": {"type": "explicit", "included": [root], "bodies": picked}}}),
    );
    for body_uid in [&first, &second] {
        assert_eq!(
            kept(&doc, body_uid),
            all(&tool_faces, BLACK, &tool),
            "{body_uid}"
        );
    }
}

#[test]
fn a_tool_placed_by_an_occurrence_keeps_its_look() {
    let mut doc = Document::new(MockKernel::default());
    let (_, occurrence) = doc
        .create_component(Some("Pin"), Transform::translation([2.0, 2.0, 0.0]), true)
        .unwrap();
    let pin = cube(&mut doc, [0.0, 0.0], 4.0);
    paint(&mut doc, &pin, BLACK);
    let pin_faces = faces(&doc, &pin);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let white = cube(&mut doc, [0.0, 0.0], 10.0);
    paint(&mut doc, &white, WHITE);
    add(
        &mut doc,
        combine(
            &white,
            json!([{"body": pin, "occurrence": occurrence.to_string()}]),
            "cut",
        ),
    );
    assert_eq!(kept(&doc, &white), all(&pin_faces, BLACK, &pin));
}
