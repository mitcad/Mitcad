// SPDX-License-Identifier: MIT
//! A component's drawing names what its shown bodies are made of
//! (mitcad#3365, GitHub mitcad/Mitcad#1131) with the mock kernel: the ISO
//! and ANSI templates' MATERIAL field follows a Material pick on the
//! component's bodies without retyping, lists each material once for a
//! component of mixed bodies, only the bodies its views show, names none
//! for a body without a material, keeps a Material property given as an
//! override, and is the same after the design is opened again.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The first sheet's title field of `drawing` by its label.
fn field(doc: &Document<MockKernel>, drawing: &str, label: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": drawing, "sheet": 0, "title": "Bracket"}),
    );
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn name_of(doc: &Document<MockKernel>, id: &str) -> String {
    doc.material(id).unwrap().name.clone()
}

/// A rectangle's block of 40 × 30 × 20 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 40,
               "height": 30}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
}

/// A Bracket component of two blocks; its bodies' uids.
fn bracket(doc: &mut Document<MockKernel>) -> (String, Vec<String>) {
    doc.kernel().measures.set(true);
    let component =
        command(doc, json!({"cmd": "create_component", "name": "Bracket"}))["component"]
            .as_str()
            .unwrap()
            .to_owned();
    block(doc, 0.0);
    block(doc, 60.0);
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    let targets = query(
        doc,
        json!({"query": "material_targets", "component": component}),
    );
    let bodies = targets["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect();
    (component, bodies)
}

/// A drawing of `component` with `template` and a front view; its id.
fn drawn(doc: &mut Document<MockKernel>, component: &str, template: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_drawing", "component": component, "template": template}),
    );
    let id = added["uid"]
        .as_str()
        .or_else(|| added["drawing"].as_str())
        .unwrap_or_else(|| panic!("no drawing id: {added}"))
        .to_owned();
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": id, "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    id
}

/// Every body of `bodies` made of `material` in one undo step, as the
/// Material pick on a component runs it.
fn assign(doc: &mut Document<MockKernel>, bodies: &[String], material: &str) {
    let depth = doc.undo_depth();
    let commands: Vec<Value> = bodies
        .iter()
        .map(|uid| {
            json!({"cmd": "set_body_material", "uid": uid, "material": material,
                   "appearance": "replace"})
        })
        .collect();
    command(doc, Value::Array(commands));
    command(
        doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Material"}),
    );
}

#[test]
fn a_component_drawing_names_its_shown_bodies_materials() {
    let mut doc = Document::new(MockKernel::default());
    let (component, bodies) = bracket(&mut doc);
    assert_eq!(bodies.len(), 2);
    let iso = drawn(&mut doc, &component, "iso");
    let ansi = drawn(&mut doc, &component, "ansi");
    // No material anywhere: the field names none, never steel.
    assert_eq!(field(&doc, &iso, "MATERIAL"), "");
    assert_eq!(field(&doc, &ansi, "MATERIAL"), "");

    // A Material pick on the component: both templates follow at once.
    assign(&mut doc, &bodies, "pla");
    let pla = name_of(&doc, "pla");
    assert_eq!(field(&doc, &iso, "MATERIAL"), pla);
    assert_eq!(field(&doc, &ansi, "MATERIAL"), pla);
    // A later change follows too, without retyping.
    assign(&mut doc, &bodies, "abs");
    let abs = name_of(&doc, "abs");
    assert_eq!(field(&doc, &iso, "MATERIAL"), abs);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(field(&doc, &iso, "MATERIAL"), pla);

    // Mixed bodies: each material once, in the bodies' order.
    assign(&mut doc, &bodies[1..], "aluminum");
    let aluminum = name_of(&doc, "aluminum");
    assert_eq!(field(&doc, &iso, "MATERIAL"), format!("{pla}, {aluminum}"));
    assign(&mut doc, &bodies[1..], "pla");
    assert_eq!(field(&doc, &iso, "MATERIAL"), pla);

    // A body without a material names none; the other still does.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": bodies[1], "material": null}),
    );
    assert_eq!(field(&doc, &iso, "MATERIAL"), pla);

    // A Material property given on purpose stays the field's.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": component, "set": "Identity", "key": "Material",
               "value": "Catalogue grade"}),
    );
    assert_eq!(field(&doc, &iso, "MATERIAL"), "Catalogue grade");
    assert_eq!(field(&doc, &ansi, "MATERIAL"), "Catalogue grade");

    // Opened again: the same.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(field(&again, &iso, "MATERIAL"), "Catalogue grade");
    command(
        &mut again,
        json!({"cmd": "remove_property", "owner": component, "set": "Identity",
               "key": "Material"}),
    );
    assert_eq!(field(&again, &iso, "MATERIAL"), pla);
}

#[test]
fn a_drawing_of_part_of_a_mixed_component_names_what_it_shows() {
    let mut doc = Document::new(MockKernel::default());
    let (component, bodies) = bracket(&mut doc);
    assign(&mut doc, &bodies[..1], "pla");
    assign(&mut doc, &bodies[1..], "aluminum");
    // The second body hidden when the view is placed: the view shows the
    // first alone, and so does its MATERIAL field.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": bodies[1], "visible": false}),
    );
    let partial = drawn(&mut doc, &component, "iso");
    assert_eq!(field(&doc, &partial, "MATERIAL"), name_of(&doc, "pla"));
    // A change of the body shown follows.
    assign(&mut doc, &bodies[..1], "abs");
    assert_eq!(field(&doc, &partial, "MATERIAL"), name_of(&doc, "abs"));
}
