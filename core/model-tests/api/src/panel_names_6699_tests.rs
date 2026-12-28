// SPDX-License-Identifier: MIT
//! The model's side of naming a feature in its command's panel (mitcad#6699,
//! GitHub mitcad/Mitcad#1925): the name the panel shows before OK
//! (`default_feature_name`) is the one `add_feature` gives, and an edit
//! renames in its own undo step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|result| serde_json::from_str(&result).unwrap())
        .map_err(|e| e.to_string())
}

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|result| serde_json::from_str(&result).unwrap())
        .map_err(|e| e.to_string())
}

fn extrude(distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

fn default_name(doc: &Document<MockKernel>, def: Value) -> String {
    query(doc, json!({"query": "default_feature_name", "def": def})).unwrap()["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn name_of(doc: &Document<MockKernel>, uid: &str) -> String {
    doc.features()
        .find(|f| f.uid.to_string() == uid)
        .expect("the feature")
        .name
        .clone()
}

/// Sketch1 (F1), a rectangle, and Extrude1 (F2) of it.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"})).unwrap();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": extrude(20.0)}),
    )
    .unwrap();
    doc
}

#[test]
fn the_default_name_is_the_one_add_feature_gives() {
    let mut doc = plate();
    // By the type alone, as a panel still waiting for its picks asks, and
    // by the whole definition.
    assert_eq!(default_name(&doc, json!({"type": "extrude"})), "Extrude2");
    assert_eq!(default_name(&doc, extrude(5.0)), "Extrude2");
    assert_eq!(default_name(&doc, json!({"type": "sketch"})), "Sketch2");
    // A name in use is skipped, as when the feature is added.
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F1", "name": "Extrude2"}),
    )
    .unwrap();
    let shown = default_name(&doc, extrude(5.0));
    let added = command(&mut doc, json!({"cmd": "add_feature", "def": extrude(5.0)})).unwrap();
    assert_eq!(added["name"], json!(shown));
    assert_eq!(shown, "Extrude3");
    // Asking changes nothing.
    let depth = doc.undo_depth();
    default_name(&doc, json!({"type": "fillet"}));
    assert_eq!(doc.undo_depth(), depth);
}

#[test]
fn a_joint_and_a_motion_link_are_named_by_type_when_asked() {
    let doc = plate();
    let name = |def: Value, by_kind: bool| {
        query(
            &doc,
            json!({"query": "default_feature_name", "def": def, "name_by_kind": by_kind}),
        )
        .unwrap()["name"]
            .clone()
    };
    let slider = json!({"type": "joint", "kind": "slider"});
    assert_eq!(name(slider.clone(), true), json!("Slider1"));
    assert_eq!(name(slider, false), json!("Joint1"));
    let screw = json!({"type": "motion_link", "coupling": {"type": "screw"}});
    assert_eq!(name(screw, true), json!("Screw1"));
    // A type without a kind known yet takes the plain default.
    assert_eq!(name(json!({"type": "joint"}), true), json!("Joint1"));
}

#[test]
fn a_feature_whose_name_is_taken_away_takes_its_default_one() {
    let mut doc = plate();
    let asked = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "default_feature_name", "def": {"type": "extrude"}, "uid": "F2"}),
        )
        .unwrap()
    };
    // An automatic name stays; a given one makes way for the next free one.
    assert_eq!(
        asked(&doc),
        json!({"name": "Extrude1", "after_edit": "Extrude1"})
    );
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F2", "name": "Base plate"}),
    )
    .unwrap();
    assert_eq!(
        asked(&doc),
        json!({"name": "Extrude1", "after_edit": "Base plate"})
    );
}

#[test]
fn an_edit_with_a_name_is_one_undo_step() {
    let mut doc = plate();
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(35.0), "name": "Base plate"}),
    )
    .unwrap();
    assert_eq!(name_of(&doc, "F2"), "Base plate");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Edit Base plate"));
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(name_of(&doc, "F2"), "Extrude1");
    assert_eq!(doc.undo_depth(), depth);
    // Only the name changed: a step too.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(20.0), "name": "Plate"}),
    )
    .unwrap();
    assert_eq!(name_of(&doc, "F2"), "Plate");
    assert_eq!(doc.undo_depth(), depth + 1);
    // Without a name it keeps the one it has.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(25.0)}),
    )
    .unwrap();
    assert_eq!(name_of(&doc, "F2"), "Plate");
}

#[test]
fn an_empty_name_and_an_unknown_type_are_refused() {
    let mut doc = plate();
    let depth = doc.undo_depth();
    let error = command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(35.0), "name": " "}),
    )
    .unwrap_err();
    assert!(error.contains("name is empty"), "{error}");
    assert_eq!(doc.undo_depth(), depth);
    for def in [json!({}), json!({"type": "nothing"})] {
        query(&doc, json!({"query": "default_feature_name", "def": def})).unwrap_err();
    }
    query(
        &doc,
        json!({"query": "default_feature_name", "def": {"type": "extrude"}, "uid": "F9"}),
    )
    .unwrap_err();
}
