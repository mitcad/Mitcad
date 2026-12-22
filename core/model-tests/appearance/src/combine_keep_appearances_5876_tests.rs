// SPDX-License-Identifier: MIT
//! Combine's Keep Appearances beside appearances that follow a feature's
//! faces (mitcad#5876, follow-up of mitcad#5759 and mitcad#5754), with the
//! mock kernel, whose booleans keep every face's name: a black cube cut
//! into a white one. A face shows, the later winning: the look it kept from
//! the tool, then the appearance of a feature whose faces it is among, then
//! an appearance of its own on the result. So:
//!
//! - a kept face that a feature's appearance also paints (the tool's own
//!   feature) shows the feature's, in the `bodies` query, the view's
//!   colours and the preview; Default gives it back the tool's look, and a
//!   face's own appearance wins over both;
//! - a kept face beside the faces a feature's appearance paints (the
//!   target's own feature) keeps the tool's look, the target's faces show
//!   the feature's.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const WHITE: &str = "paint_white";
const BLACK: &str = "paint_black";
const BLUE: &str = "paint_blue";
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

/// A cube of `size` at `corner`: its feature's body.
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

fn link(doc: &mut Document<MockKernel>, feature: FeatureUid, appearance: Value) {
    command(
        doc,
        json!({"cmd": "set_feature_appearance", "features": [feature], "appearance": appearance}),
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

/// The indices of a body's faces one of whose names is among `names`.
fn indices(doc: &Document<MockKernel>, body: &str, names: &[String]) -> BTreeSet<usize> {
    let shape = doc.body_shape(uid(body)).expect("the body");
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .enumerate()
        .filter(|(_, face)| face.names.iter().any(|name| names.contains(name)))
        .map(|(i, _)| i)
        .collect()
}

/// The `bodies` query's `face_appearances` of a body.
fn face_appearances(doc: &Document<MockKernel>, body: &str) -> Vec<Value> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == body)
        .unwrap_or_else(|| panic!("no body {body}"))
        .get("face_appearances")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// The faces of a body the `bodies` query lists as keeping the look of the
/// body they came from: face -> appearance.
fn kept(doc: &Document<MockKernel>, body: &str) -> BTreeMap<String, String> {
    face_appearances(doc, body)
        .iter()
        .filter(|entry| entry["kept"] == true)
        .map(|entry| {
            (
                entry["face"].as_str().unwrap().to_owned(),
                entry["appearance"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// A feature's entry in a body's `face_appearances`: (appearance, faces).
fn linked(
    doc: &Document<MockKernel>,
    body: &str,
    feature: FeatureUid,
) -> Option<(String, Vec<String>)> {
    face_appearances(doc, body)
        .iter()
        .find(|entry| entry["feature"] == json!(feature))
        .map(|entry| {
            (
                entry["appearance"].as_str().unwrap().to_owned(),
                entry["faces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_str().unwrap().to_owned())
                    .collect(),
            )
        })
}

/// What each face of a list of `face_appearances` shows, a later entry
/// winning: face name -> appearance.
fn shown(entries: &[Value]) -> BTreeMap<String, String> {
    let mut shown = BTreeMap::new();
    for entry in entries {
        for face in entry["faces"].as_array().unwrap() {
            shown.insert(
                face.as_str().unwrap().to_owned(),
                entry["appearance"].as_str().unwrap().to_owned(),
            );
        }
    }
    shown
}

fn display_color(doc: &Document<MockKernel>, id: &str) -> [f64; 3] {
    doc.appearance(id).expect("the appearance").display_color()
}

/// The faces of a body the view paints in an appearance's colour, by index.
fn painted_in(doc: &Document<MockKernel>, body: &str, id: &str) -> BTreeSet<usize> {
    let color = display_color(doc, id);
    doc.body_display_colors(uid(body))
        .1
        .into_iter()
        .filter(|(_, c)| *c == color)
        .map(|(face, _)| face)
        .collect()
}

/// The `face_appearances` the preview of adding `value` gives a body.
fn previewed(doc: &mut Document<MockKernel>, value: &Value, body: &str) -> Vec<Value> {
    let add = json!({"cmd": "add_feature", "def": value});
    let report: Value = serde_json::from_str(&doc.preview(&add.to_string()).unwrap()).unwrap();
    report["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == body)
        .unwrap_or_else(|| panic!("no {body} in the preview: {report}"))["face_appearances"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("no face appearances in the preview: {report}"))
}

fn combine_cut(target: &str, tool: &str) -> Value {
    json!({"type": "combine", "target": target, "tools": [tool], "operation": "cut",
           "keep_appearances": true})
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
fn a_kept_face_a_feature_appearance_paints_shows_the_feature_look() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    assert_eq!(tool_faces.len(), 6);
    let tool_feature = uid(&black).feature;
    // The tool's feature painted blue: its faces, wherever they are.
    link(&mut doc, tool_feature, json!(BLUE));
    let value = combine_cut(&white, &black);

    // The preview lists the kept faces first, then the feature's: each of
    // the tool's faces shows blue, as the result will.
    let entries = previewed(&mut doc, &value, &white);
    let first_linked = entries
        .iter()
        .position(|entry| entry.get("feature").is_some())
        .expect("the feature's appearance in the preview");
    assert!(
        entries[..first_linked]
            .iter()
            .all(|entry| entry["kept"] == true && entry["appearance"] == BLACK),
        "{entries:?}"
    );
    assert_eq!(
        entries[first_linked]["feature"],
        json!(tool_feature),
        "{entries:?}"
    );
    let expected: BTreeMap<String, String> = tool_faces
        .iter()
        .map(|face| (face.clone(), BLUE.to_owned()))
        .collect();
    assert_eq!(shown(&entries), expected);

    // Committed: the feature's appearance on those faces, nothing kept.
    command(&mut doc, json!({"cmd": "add_feature", "def": value}));
    assert!(
        doc.body_shape(uid(&black)).is_none(),
        "the tool is consumed"
    );
    assert!(kept(&doc, &white).is_empty(), "{:?}", kept(&doc, &white));
    let (appearance, names) = linked(&doc, &white, tool_feature).expect("the feature's faces");
    assert_eq!(appearance, BLUE);
    assert_eq!(
        names.iter().cloned().collect::<BTreeSet<_>>(),
        tool_faces.iter().cloned().collect::<BTreeSet<_>>()
    );
    assert!(doc.kept_face_looks(uid(&white)).is_empty());
    let tool_indices = indices(&doc, &white, &tool_faces);
    assert_eq!(painted_in(&doc, &white, BLUE), tool_indices);
    assert!(painted_in(&doc, &white, BLACK).is_empty());
    assert_eq!(doc.body_display_colors(uid(&white)).1.len(), 6);

    // Default: the faces show the tool's look again.
    link(&mut doc, tool_feature, Value::Null);
    let back: BTreeMap<String, String> = tool_faces
        .iter()
        .map(|face| (face.clone(), BLACK.to_owned()))
        .collect();
    assert_eq!(kept(&doc, &white), back);
    assert_eq!(painted_in(&doc, &white, BLACK), tool_indices);
    assert!(painted_in(&doc, &white, BLUE).is_empty());

    // Painted again, one of them given red of its own on the result: red
    // there, blue on the others, black on none.
    link(&mut doc, tool_feature, json!(BLUE));
    command(
        &mut doc,
        json!({"cmd": "set_face_appearance", "uid": white, "faces": [tool_faces[0]],
               "appearance": RED}),
    );
    let red = indices(&doc, &white, &tool_faces[..1]);
    assert_eq!(painted_in(&doc, &white, RED), red);
    assert_eq!(
        painted_in(&doc, &white, BLUE),
        tool_indices.difference(&red).copied().collect()
    );
    assert!(painted_in(&doc, &white, BLACK).is_empty());
    assert!(kept(&doc, &white).is_empty());
}

#[test]
fn a_kept_face_beside_the_faces_a_feature_appearance_paints_keeps_the_tool_look() {
    let (mut doc, white, black) = white_and_black();
    let tool_faces = faces(&doc, &black);
    let target_feature = uid(&white).feature;
    // The target's own feature painted blue: its faces, not the tool's.
    link(&mut doc, target_feature, json!(BLUE));
    let value = combine_cut(&white, &black);

    // The preview: the tool's faces black, the target's blue.
    let entries = previewed(&mut doc, &value, &white);
    let in_preview = shown(&entries);
    for face in &tool_faces {
        assert_eq!(
            in_preview.get(face).map(String::as_str),
            Some(BLACK),
            "{face}: {entries:?}"
        );
    }
    let blue_in_preview: BTreeSet<String> = in_preview
        .iter()
        .filter(|(_, look)| *look == BLUE)
        .map(|(face, _)| face.clone())
        .collect();
    assert!(!blue_in_preview.is_empty(), "{entries:?}");

    // Committed: the same.
    let combine = command(&mut doc, json!({"cmd": "add_feature", "def": value}))["uid"]
        .as_str()
        .expect("the combine's uid")
        .to_owned();
    let expected: BTreeMap<String, String> = tool_faces
        .iter()
        .map(|face| (face.clone(), BLACK.to_owned()))
        .collect();
    assert_eq!(kept(&doc, &white), expected);
    let (appearance, names) = linked(&doc, &white, target_feature).expect("the feature's faces");
    assert_eq!(appearance, BLUE);
    assert!(
        names.iter().all(|name| !tool_faces.contains(name)),
        "{names:?}"
    );
    assert_eq!(
        names.iter().cloned().collect::<BTreeSet<_>>(),
        blue_in_preview,
        "the preview paints the faces the result paints"
    );
    let tool_indices = indices(&doc, &white, &tool_faces);
    let blue = painted_in(&doc, &white, BLUE);
    assert_eq!(painted_in(&doc, &white, BLACK), tool_indices);
    assert_eq!(blue, indices(&doc, &white, &names));
    assert!(blue.is_disjoint(&tool_indices));
    // The kept faces as the views and the exports read them.
    let looks = doc.kept_face_looks(uid(&white));
    assert_eq!(
        looks.iter().map(|look| look.index).collect::<BTreeSet<_>>(),
        tool_indices
    );
    assert!(looks.iter().all(|look| look.appearance == BLACK));

    // Keep Appearances off: the tool's faces show the target's look, its
    // own faces stay blue.
    let mut off = combine_cut(&white, &black);
    off["keep_appearances"] = json!(false);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": combine, "def": off}),
    );
    assert!(kept(&doc, &white).is_empty());
    assert!(painted_in(&doc, &white, BLACK).is_empty());
    assert_eq!(painted_in(&doc, &white, BLUE), blue);
}
