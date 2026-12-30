// SPDX-License-Identifier: MIT
//! A named component's first body takes the component's name when the
//! user's `add_feature` makes it, and follows the component's renames
//! (mitcad#5791, a follow-up of mitcad#291).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// A 4 mm box at `x`, a new body, added by the api's `add_feature` (the
/// user's own command): its body.
fn add_box(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let reply = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
               "length": 4, "width": 4, "height": 4, "operation": "new_body"}}),
    );
    let uid: FeatureUid = serde_json::from_value(reply["uid"].clone()).unwrap();
    BodyUid::new(uid, 0)
}

/// A 10 x 10 x 5 block added straight on the model, as an importer or a
/// generator adds its features (no api command): its body.
fn block_on_the_model(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn create(doc: &mut Document<MockKernel>, name: &str) {
    command(doc, json!({"cmd": "create_component", "name": name}));
}

fn rename(doc: &mut Document<MockKernel>, component: &str, name: &str) -> Value {
    command(
        doc,
        json!({"cmd": "rename_component", "component": component, "name": name}),
    )["renamed_body"]
        .clone()
}

#[test]
fn a_named_components_first_body_takes_its_name_and_follows_its_renames() {
    // The ticket's case: New Component named Bracket, then a feature in it.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.component_bodies(ComponentUid(1)), [body]);
    assert_eq!(doc.body_name(body), "Bracket");
    // Stored with the command: saved as it is shown.
    assert_eq!(
        doc.state().body_names.get(&body).map(String::as_str),
        Some("Bracket")
    );

    // Renaming the component renames the body with it, in one undo step.
    let depth = doc.undo_depth();
    assert_eq!(
        rename(&mut doc, "Bracket", "Bracket2"),
        json!({"uid": body, "name": "Bracket2"})
    );
    assert_eq!(doc.body_name(body), "Bracket2");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo().unwrap(), "Rename Bracket to Bracket2");
    assert_eq!(doc.body_name(body), "Bracket");
    assert_eq!(doc.assembly().name(ComponentUid(1)), "Bracket");
    doc.redo().unwrap();
    assert_eq!(doc.body_name(body), "Bracket2");
    // And again: the body still has its component's name.
    assert_eq!(
        rename(&mut doc, "Bracket2", "Holder"),
        json!({"uid": body, "name": "Holder"})
    );
    assert_eq!(doc.body_name(body), "Holder");
}

#[test]
fn a_default_named_component_gives_body_n_and_its_rename_names_the_body() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "create_component"}));
    assert_eq!(doc.assembly().name(ComponentUid(1)), "Component1");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Body1");
    // mitcad#291 as before.
    assert_eq!(
        rename(&mut doc, "Component1", "Bracket"),
        json!({"uid": body, "name": "Bracket"})
    );
    assert_eq!(doc.body_name(body), "Bracket");
}

#[test]
fn a_second_body_takes_the_next_free_body_name_and_a_rename_leaves_both() {
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let first = add_box(&mut doc, 0.0);
    let second = add_box(&mut doc, 10.0);
    assert_eq!(doc.body_name(first), "Bracket");
    // The component's name takes no number: the first free one is 1.
    assert_eq!(doc.body_name(second), "Body1");
    assert_eq!(rename(&mut doc, "Bracket", "Holder"), Value::Null);
    assert_eq!(
        (doc.body_name(first), doc.body_name(second)),
        ("Bracket".to_owned(), "Body1".to_owned())
    );
}

#[test]
fn only_a_body_named_as_its_component_without_a_formula_follows_a_rename() {
    // A name of the user's own.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 0.0);
    doc.rename_body(body, "Bracket top").unwrap();
    assert_eq!(rename(&mut doc, "Bracket", "Holder"), Value::Null);
    assert_eq!(doc.body_name(body), "Bracket top");

    // The component's name, given by a formula of the body's.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 0.0);
    let reply = command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "formula": "'Bra' & 'cket'"}),
    );
    assert_eq!(reply["name"], "Bracket");
    assert_eq!(rename(&mut doc, "Bracket", "Holder"), Value::Null);
    assert_eq!(doc.body_name(body), "Bracket");

    // The new name another body has.
    let mut doc = Document::new(MockKernel::default());
    let root_body = add_box(&mut doc, 20.0);
    doc.rename_body(root_body, "Holder").unwrap();
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Bracket");
    assert_eq!(rename(&mut doc, "Bracket", "Holder"), Value::Null);
    assert_eq!(doc.body_name(body), "Bracket");
}

#[test]
fn opening_and_recompute_all_rename_no_body() {
    // A saved design whose component's body has a default name.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let body = block_on_the_model(&mut doc);
    assert_eq!(doc.body_name(body), "Body1");
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.body_name(body), "Body1");
    command(&mut opened, json!({"cmd": "recompute", "all": true}));
    assert_eq!(opened.body_name(body), "Body1");

    // A file that lists no body names: opening names the body Body<n>,
    // not after its component.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Bracket");
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["bodies"] = json!([]);
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    command(&mut opened, json!({"cmd": "recompute", "all": true}));
    assert_eq!(opened.body_name(body), "Body1");

    // The named one keeps its name through a save, opening and
    // Recompute All.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    command(&mut opened, json!({"cmd": "recompute", "all": true}));
    assert_eq!(opened.body_name(body), "Bracket");
}
