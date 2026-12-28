// SPDX-License-Identifier: MIT
//! A named component's first body takes the component's name when the
//! user's `add_feature` makes it, and follows the component's renames
//! (mitcad#5791, a follow-up of mitcad#291).

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions};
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
fn undo_of_the_feature_takes_the_body_and_its_name_away() {
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Bracket");
    let depth = doc.undo_depth();
    let names_before = doc.state().body_names.clone();
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Bracket");
    assert_eq!(doc.undo_depth(), depth + 1);

    // One undo: no body, no stored name, the design as it was.
    doc.undo().unwrap();
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.component_bodies(ComponentUid(1)).is_empty());
    assert!(!doc.state().body_names.contains_key(&body));
    assert_eq!(doc.state().body_names, names_before);
    assert_eq!(doc.assembly().name(ComponentUid(1)), "Bracket");
    // Redo brings both back.
    doc.redo().unwrap();
    assert_eq!(doc.body_name(body), "Bracket");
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
fn the_root_and_a_name_another_body_has_keep_body_n() {
    // The root's body.
    let mut doc = Document::new(MockKernel::default());
    let root_body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(root_body), "Body1");

    // A body already named as the component.
    doc.rename_body(root_body, "Bracket").unwrap();
    create(&mut doc, "Bracket");
    let body = add_box(&mut doc, 10.0);
    assert_eq!(doc.body_name(body), "Body1");
    assert_eq!(doc.body_name(root_body), "Bracket");
}

#[test]
fn a_component_named_by_a_formula_keeps_body_n() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "value": 600}),
    );
    create(&mut doc, "Plate");
    let reply = command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Plate",
               "formula": "'Panel ' & Width"}),
    );
    assert_eq!(reply["name"], "Panel 600 mm");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Body1");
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
fn bodies_added_on_the_model_and_imported_keep_body_n_and_a_pasted_one_its_name() {
    // Straight on the model (an importer, a generator): no api command.
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Plate");
    let body = block_on_the_model(&mut doc);
    assert_eq!(doc.body_name(body), "Body1");

    // Paste New copies the component; its copied body keeps its name
    // (mitcad#6935).
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Plate");
    let body = add_box(&mut doc, 0.0);
    assert_eq!(doc.body_name(body), "Plate");
    // Copies go into the active component: paste into the root.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let pasted = command(&mut doc, json!({"cmd": "paste_new", "occurrence": "O1"}));
    let component: ComponentUid = serde_json::from_value(pasted["component"].clone()).unwrap();
    assert_ne!(component, ComponentUid(1));
    let copies = doc.component_bodies(component);
    assert_eq!(copies.len(), 1, "{pasted}");
    assert_eq!(doc.body_name(copies[0]), "Plate");
    assert_eq!(doc.body_name(body), "Plate");

    // An imported body without a name of its own (a Base feature).
    let brep =
        |data: &str| serde_json::to_value(mitcad_model::features::Brep::new(data.into())).unwrap();
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Holder");
    let reply = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "base",
               "bodies": [{"brep": brep("6 bolt")}]}}),
    );
    let uid: FeatureUid = serde_json::from_value(reply["uid"].clone()).unwrap();
    let body = BodyUid::new(uid, 0);
    assert_eq!(doc.component_bodies(ComponentUid(1)), [body]);
    assert_eq!(doc.body_name(body), "Body1");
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

#[test]
fn a_linked_components_body_keeps_its_name() {
    // A design with one body, linked into an assembly as a component.
    let mut source = Document::new(MockKernel::default());
    let source_body = add_box(&mut source, 0.0);
    assert_eq!(source.body_name(source_body), "Body1");
    let dir = mitcad_model::testing::unique_temp_dir("5791-linked");
    std::fs::write(dir.join("holder.mitcad"), source.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (linked, _) = doc.insert_component("holder.mitcad", &options).unwrap();
    let bodies = doc.component_bodies(linked);
    assert_eq!(bodies.len(), 1);
    let name = doc.body_name(bodies[0]);
    assert_ne!(name, doc.assembly().name(linked));
    // A feature the user adds elsewhere names no linked body.
    let root_body = add_box(&mut doc, 20.0);
    assert_eq!(doc.body_name(bodies[0]), name);
    assert_ne!(doc.body_name(root_body), name);
}

/// A board `width` mm wide with the parameter Length: a source of derived
/// parts.
fn board(width: f64) -> String {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "1200 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "Length", "width": width, "height": 20, "operation": "new_body"}}),
    );
    doc.to_json()
}

#[test]
fn a_derived_parts_body_does_not_take_its_components_name() {
    // mitcad#6173. A board linked with an option leaves its source in the
    // design, which a derived part of the user's own is made from.
    let dir = mitcad_model::testing::unique_temp_dir("6173-derived");
    let file = dir.join("board.mitcad");
    std::fs::write(&file, board(200.0)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "board.mitcad", "base": dir.to_string_lossy(),
               "parameters": {"Length": 600}}),
    );
    let linked: ComponentUid = serde_json::from_value(reply["component"].clone()).unwrap();
    let source = doc.state().library_sources.iter().next().unwrap().id;
    let linked_bodies = doc.component_bodies(linked);
    assert_eq!(linked_bodies.len(), 1);
    assert_eq!(doc.body_name(linked_bodies[0]), "Body1");

    // The derived part is the only body of the active component Bracket.
    create(&mut doc, "Bracket");
    let bracket = doc.assembly().active;
    assert_eq!(doc.assembly().name(bracket), "Bracket");
    let reply = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "derived_part", "source": source,
               "parameters": {"Length": 300}}}),
    );
    let part: FeatureUid = serde_json::from_value(reply["uid"].clone()).unwrap();
    let body = BodyUid::new(part, 0);
    assert_eq!(doc.component_bodies(bracket), [body], "{reply}");
    // It takes the next free generated name.
    assert_eq!(doc.body_name(body), "Body2");

    // Update Link, its file changed.
    std::fs::write(&file, board(250.0)).unwrap();
    let reply = command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked, "base": dir.to_string_lossy()}),
    );
    assert_eq!(reply["updated"], json!([linked]), "{reply}");
    assert_eq!(doc.component_bodies(bracket), [body]);
    assert_eq!(doc.body_name(body), "Body2");

    // Recompute All.
    command(&mut doc, json!({"cmd": "recompute", "all": true}));
    assert_eq!(doc.component_bodies(bracket), [body]);
    assert_eq!(doc.body_name(body), "Body2");

    // Saved and opened.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.component_bodies(bracket), [body]);
    assert_eq!(opened.body_name(body), "Body2");

    // Renaming the component: Body2 is a generated name, so mitcad#291's
    // rule gives the body the component's new name, a derived part's too.
    assert_eq!(
        rename(&mut opened, "Bracket", "Holder"),
        json!({"uid": body, "name": "Holder"})
    );
    assert_eq!(opened.body_name(body), "Holder");
    mitcad_model::testing::remove_temp(&dir);
}
