// SPDX-License-Identifier: MIT
//! Display States (mitcad#5530, GitHub mitcad/Mitcad#1759): the display
//! saved under a name in the design file (View › Show's kinds, the
//! folders' eyes, Isolate and the light bulbs of features, bodies and
//! occurrences), applied in one undo step, renamed and deleted with the
//! named views that bring it, saved and read back; designs saved before
//! have none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn document(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))
}

/// The `timeline` query's `visible` of each feature with a light bulb.
fn light_bulbs(doc: &Document<MockKernel>) -> Vec<(Value, Value)> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f.get("visible").map(|v| (f["uid"].clone(), v.clone())))
        .collect()
}

/// The bodies' own light bulbs, from the `bodies` query.
fn body_bulbs(doc: &Document<MockKernel>) -> Vec<(Value, bool)> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["uid"].clone(),
                b.get("visible").and_then(Value::as_bool).unwrap_or(true),
            )
        })
        .collect()
}

fn occurrence_shown(doc: &Document<MockKernel>, uid: OccurrenceUid) -> bool {
    doc.assembly().occurrence(uid).unwrap().visible
}

/// Everything a Display State keeps: the `document` query's display and
/// the light bulbs of the features, the bodies and the occurrence.
fn kept(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> Value {
    json!({
        "display": document(doc)["display"],
        "features": light_bulbs(doc),
        "bodies": body_bulbs(doc),
        "occurrence": occurrence_shown(doc, occurrence),
    })
}

/// Sketch1 (F1), Plane1 (F2), Sketch2 (F3) on it, a solid and a surface
/// body (F4.b0, F4.b1) and Bracket placed in the root (its occurrence).
fn part() -> (Document<MockKernel>, OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "F2"}));
    let shape = |name: &str, history: &str| ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, 4),
        face_colors: Vec::new(),
    };
    doc.add_base_feature(BaseInput::new(vec![
        shape("Solid", "solid"),
        shape("Surface", "sheet"),
    ]))
    .unwrap();
    let (_, bracket) = doc
        .create_component(
            Some("Bracket"),
            mitcad_model::transform::Transform::IDENTITY,
            false,
        )
        .unwrap();
    (doc, bracket)
}

/// A review display: Plane1's and the surface's light bulbs off, Bracket
/// hidden, View › Show's points hidden and the solid isolated.
fn review(doc: &mut Document<MockKernel>, bracket: OccurrenceUid) {
    for change in [
        json!({"cmd": "set_feature_visible", "uid": "F2", "visible": false}),
        json!({"cmd": "set_body_visible", "uid": "F4.b1", "visible": false}),
        json!({"cmd": "set_occurrence_visible", "occurrence": bracket.to_string(), "visible": false}),
        json!({"cmd": "set_view_show", "points": false}),
        json!({"cmd": "set_folder_visible", "folder": "sketches", "visible": false}),
        json!({"cmd": "set_isolation", "items": [{"body": "F4.b0"}]}),
    ] {
        command(doc, change);
    }
}

/// Every light bulb and the display back on.
fn everything_shown(doc: &mut Document<MockKernel>, bracket: OccurrenceUid) {
    for change in [
        json!({"cmd": "set_feature_visible", "uid": "F2", "visible": true}),
        json!({"cmd": "set_body_visible", "uid": "F4.b1", "visible": true}),
        json!({"cmd": "set_occurrence_visible", "occurrence": bracket.to_string(), "visible": true}),
        json!({"cmd": "set_view_show", "points": true}),
        json!({"cmd": "set_folder_visible", "folder": "sketches", "visible": true}),
        json!({"cmd": "set_isolation", "items": []}),
    ] {
        command(doc, change);
    }
}

#[test]
fn a_display_state_is_saved_and_applied_in_one_undo_step() {
    let (mut doc, bracket) = part();
    review(&mut doc, bracket);
    let saved = kept(&doc, bracket);
    let answer = command(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Review"}),
    );
    assert_eq!(answer["name"], "Review");
    assert_eq!(document(&doc)["undo"], "Add Display State Review");
    assert_eq!(kept(&doc, bracket), saved, "saving changes nothing shown");
    let listed = query(&doc, json!({"query": "display_states"}));
    assert_eq!(listed[0]["name"], "Review");
    assert_eq!(listed[0]["show"]["points"], false);
    assert_eq!(listed[0]["features"]["F2"], false);
    assert_eq!(listed[0]["bodies"]["F4.b1"], false);
    assert_eq!(listed[0]["occurrences"][bracket.to_string()], false);
    assert_eq!(listed[0]["isolated"], json!([{"body": "F4.b0"}]));

    everything_shown(&mut doc, bracket);
    // A sketch added after the state, hidden by its own light bulb.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "set_feature_visible", "uid": "F5", "visible": false}),
    );
    let before = kept(&doc, bracket);
    let depth = document(&doc)["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "apply_display_state", "name": "Review"}),
    );
    assert_eq!(document(&doc)["undo"], "Apply Display State Review");
    assert_eq!(
        document(&doc)["undo_depth"],
        json!(depth.as_u64().unwrap() + 1)
    );
    let applied = kept(&doc, bracket);
    assert_eq!(applied["display"], saved["display"], "the display as saved");
    assert_eq!(applied["bodies"], saved["bodies"]);
    assert_eq!(applied["occurrence"], false);
    let bulbs = light_bulbs(&doc);
    assert!(bulbs.contains(&(json!("F2"), json!(false))), "{bulbs:?}");
    assert!(
        bulbs.contains(&(json!("F5"), json!(false))),
        "a sketch added later keeps its own light bulb: {bulbs:?}"
    );
    // Applied again: nothing changes, no undo step.
    command(
        &mut doc,
        json!({"cmd": "apply_display_state", "name": "Review"}),
    );
    assert_eq!(
        document(&doc)["undo_depth"],
        json!(depth.as_u64().unwrap() + 1)
    );
    // One undo step takes it all back.
    doc.undo();
    assert_eq!(kept(&doc, bracket), before);
    doc.redo();
    assert_eq!(kept(&doc, bracket), applied);

    // A name in use is refused unless replaced; without a name the next
    // free one.
    let refused = refusal(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Review"}),
    );
    assert!(refused.contains("exists"), "{refused}");
    let answer = command(&mut doc, json!({"cmd": "add_display_state"}));
    assert_eq!(answer["name"], "DisplayState1");
    let refused = refusal(
        &mut doc,
        json!({"cmd": "apply_display_state", "name": "Nope"}),
    );
    assert!(refused.contains("no display state"), "{refused}");
}

#[test]
fn display_states_are_saved_in_the_design_and_named_views_bring_them() {
    let (mut doc, bracket) = part();
    review(&mut doc, bracket);
    command(
        &mut doc,
        json!({"cmd": "add_display_state", "name": "Review"}),
    );
    let saved = kept(&doc, bracket);
    let view = |state: &str| {
        json!({"cmd": "add_named_view", "name": "Front", "eye": [0, -200, 0],
               "target": [0, 0, 0], "up": [0, 0, 1], "height": 120, "display_state": state,
               "replace": true})
    };
    let refused = refusal(&mut doc, view("Nope"));
    assert!(refused.contains("no display state"), "{refused}");
    command(&mut doc, view("Review"));
    assert_eq!(
        query(&doc, json!({"query": "named_views"}))[0]["display_state"],
        "Review"
    );
    assert_eq!(
        query(&doc, json!({"query": "display_states"}))[0]["named_views"],
        json!(["Front"])
    );

    // Renamed: the named view follows.
    command(
        &mut doc,
        json!({"cmd": "rename_display_state", "name": "Review", "new_name": "Customer"}),
    );
    assert_eq!(document(&doc)["undo"], "Rename Display State Review");
    assert_eq!(
        query(&doc, json!({"query": "named_views"}))[0]["display_state"],
        "Customer"
    );

    // In the design file for everyone who opens it, not in the display.
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["display_states"][0]["name"], "Customer");
    assert_eq!(file["display_states"][0]["hidden"], json!({"points": true}));
    assert_eq!(file["display"].get("display_states"), None);
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        query(&opened, json!({"query": "display_states"})),
        query(&doc, json!({"query": "display_states"}))
    );
    // Recalled there as it was saved.
    everything_shown(&mut opened, bracket);
    command(
        &mut opened,
        json!({"cmd": "apply_display_state", "name": "Customer"}),
    );
    assert_eq!(kept(&opened, bracket), saved);

    // Deleted: the named view keeps its camera alone.
    command(
        &mut doc,
        json!({"cmd": "delete_display_state", "name": "Customer"}),
    );
    assert_eq!(document(&doc)["undo"], "Delete Display State Customer");
    assert_eq!(query(&doc, json!({"query": "display_states"})), json!([]));
    let views = query(&doc, json!({"query": "named_views"}));
    assert_eq!(views[0]["name"], "Front");
    assert_eq!(views[0].get("display_state"), None, "{views}");
    doc.undo();
    assert_eq!(
        query(&doc, json!({"query": "named_views"}))[0]["display_state"],
        "Customer"
    );
}

#[test]
fn a_design_saved_before_has_no_display_states() {
    let (doc, _) = part();
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file.get("display_states"), None);
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        query(&opened, json!({"query": "display_states"})),
        json!([])
    );
    assert_eq!(
        query(&opened, json!({"query": "document"}))["display"],
        query(&doc, json!({"query": "document"}))["display"]
    );
}
