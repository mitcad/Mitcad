// SPDX-License-Identifier: MIT
//! The color chosen for a component in the Browser (mitcad#3134, GitHub
//! mitcad/Mitcad#1072 and #263): a slot of the application's component
//! palette set by `set_component_color`, one undo step, listed by the
//! `components` query, kept by a rename, the design file and undo, and taken
//! back by Reset (null); the root and a slot outside the palette refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn components(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "components"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// The `components` query's entry of `uid`.
fn entry(doc: &Document<MockKernel>, uid: ComponentUid) -> Value {
    components(doc)["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid))
        .cloned()
        .unwrap()
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.0)
}

#[test]
fn a_chosen_color_is_kept_by_rename_the_file_and_undo_and_reset() {
    let mut doc = Document::new(MockKernel::default());
    let (bracket, _) = doc
        .add_component(Some("Bracket"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (plate, _) = doc
        .add_component(Some("Plate"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    // Automatic until chosen: the query has no color.
    assert!(entry(&doc, bracket).get("color").is_none());

    let before = doc.undo_depth();
    let answer = command(
        &mut doc,
        json!({"cmd": "set_component_color", "component": bracket.to_string(), "color": 5}),
    )
    .unwrap();
    assert_eq!(answer["color"], json!(5));
    assert_eq!(doc.undo_depth(), before + 1);
    assert_eq!(entry(&doc, bracket)["color"], json!(5));
    assert!(entry(&doc, plate).get("color").is_none());
    // The same color again is no new step.
    command(
        &mut doc,
        json!({"cmd": "set_component_color", "component": "Bracket", "color": 5}),
    )
    .unwrap();
    assert_eq!(doc.undo_depth(), before + 1);

    // A rename keeps it.
    doc.rename_component(bracket, "Side bracket").unwrap();
    assert_eq!(entry(&doc, bracket)["color"], json!(5));

    // The design file keeps it, and only for the component it was chosen for.
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(entry(&opened, bracket)["color"], json!(5));
    assert_eq!(entry(&opened, bracket)["name"], json!("Side bracket"));
    assert!(entry(&opened, plate).get("color").is_none());

    // Reset: the automatic color again, one step; undo brings it back.
    let reset = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "set_component_color", "component": bracket.to_string(), "color": null}),
    )
    .unwrap();
    assert_eq!(doc.undo_depth(), reset + 1);
    assert!(entry(&doc, bracket).get("color").is_none());
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert!(entry(&reopened, bracket).get("color").is_none());
    doc.undo();
    assert_eq!(entry(&doc, bracket)["color"], json!(5));
}

#[test]
fn the_root_and_a_color_outside_the_palette_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    let (bracket, _) = doc
        .add_component(Some("Bracket"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let depth = doc.undo_depth();
    assert!(
        command(
            &mut doc,
            json!({"cmd": "set_component_color", "component": "C0", "color": 1}),
        )
        .is_err()
    );
    assert!(
        command(
            &mut doc,
            json!({"cmd": "set_component_color", "component": bracket.to_string(), "color": 8}),
        )
        .is_err()
    );
    assert_eq!(doc.undo_depth(), depth);
    assert!(entry(&doc, bracket).get("color").is_none());
    // A design file with a color outside the palette does not open.
    doc.set_component_color(bracket, Some(7)).unwrap();
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved = file["components"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["uid"] == json!(bracket))
        .unwrap();
    assert_eq!(saved["color"], json!(7));
    saved["color"] = json!(9);
    assert!(Document::from_json(&file.to_string(), MockKernel::default()).is_err());
}
