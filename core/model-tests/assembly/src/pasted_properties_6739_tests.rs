// SPDX-License-Identifier: MIT
//! Paste New of a component that is copied as its bodies (mitcad#6739) on
//! the mock kernel: a linked component, one made by Create Components from
//! Bodies and one that a body was moved into keep the stored properties of
//! the component, of its bodies (each on the body that stands for it) and
//! of the occurrences placed in it. A value that refers to a parameter
//! follows the same parameter as the original's.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn new_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "value": "40 mm"}),
    );
    doc
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// Sets a text property of the set Shop.
fn set(doc: &mut Document<MockKernel>, owner: &str, key: &str, value: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Shop", "key": key, "type": "text",
               "value": value}),
    );
}

/// The text the owner itself shows for a property of the set Shop; `level`
/// is `component`, `body` or `occurrence`.
fn shown(
    doc: &Document<MockKernel>,
    level: &str,
    owner: impl ToString,
    key: &str,
) -> Option<String> {
    let mut asked = json!({"query": "property_sets"});
    asked[level] = json!(owner.to_string());
    let answer = query(doc, asked);
    let first = &answer["levels"][0];
    assert_eq!(first["level"], level, "{answer}");
    first["sets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Shop")?["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == key)
        .map(|p| p["text"].as_str().unwrap().to_owned())
}

fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// Checks that the bill of materials shows the `Finish` Zinc for a
/// component: in its row, or in the row of each of its bodies when it has
/// several and is not linked.
fn assert_listed_zinc(doc: &Document<MockKernel>, component: ComponentUid) {
    let answer = query(
        doc,
        json!({"query": "parts_list", "properties": ["Finish"]}),
    );
    let rows: Vec<&Value> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["component"] == json!(component))
        .collect();
    let linked = doc
        .assembly()
        .component(component)
        .is_some_and(|c| c.link.is_some());
    let expected = if linked {
        1
    } else {
        doc.component_bodies(component).len()
    };
    assert_eq!(rows.len(), expected, "{component}: {answer}");
    for row in rows {
        assert_eq!(row["properties"]["Finish"], "Zinc", "{row}");
    }
}

/// Gives `component` and its body `marked` properties, pastes `occurrence`
/// as new and reads the same values on the copy, `marked`'s only on the
/// body that stands for it. Returns the copy.
fn paste_and_compare(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
    marked: BodyUid,
) -> ComponentUid {
    set(doc, &component.to_string(), "Finish", "Zinc");
    set(doc, &component.to_string(), "Cut", "{param:Width} wide");
    set(doc, &marked.to_string(), "Lot", "L-7");
    let bodies = doc.component_bodies(component);
    let place = bodies.iter().position(|b| *b == marked).unwrap();

    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (copy, _) = doc
        .paste_new(occurrence, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    // Copied as its bodies: one base feature.
    let features: Vec<_> = doc
        .features()
        .filter(|f| f.component == copy)
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(features.len(), 1, "{features:?}");

    assert_eq!(shown(doc, "component", copy, "Finish"), text("Zinc"));
    assert_listed_zinc(doc, component);
    assert_listed_zinc(doc, copy);
    let copied = doc.component_bodies(copy);
    assert_eq!(copied.len(), bodies.len());
    for (i, body) in copied.iter().enumerate() {
        let expected = if i == place { text("L-7") } else { None };
        assert_eq!(shown(doc, "body", body, "Lot"), expected, "body {i}");
    }

    // Both follow the one parameter.
    let before = shown(doc, "component", copy, "Cut");
    assert_eq!(before, shown(doc, "component", component, "Cut"));
    assert!(before.as_ref().unwrap().contains("40"), "{before:?}");
    doc.set_parameter("Width", 55.0).unwrap();
    let after = shown(doc, "component", copy, "Cut");
    assert_eq!(after, shown(doc, "component", component, "Cut"));
    assert!(after.as_ref().unwrap().contains("55"), "{after:?}");

    // The copy's values are its own from now on.
    set(doc, &copy.to_string(), "Finish", "Black");
    set(doc, &copied[place].to_string(), "Lot", "L-8");
    assert_eq!(shown(doc, "component", component, "Finish"), text("Zinc"));
    assert_eq!(shown(doc, "body", marked, "Lot"), text("L-7"));
    copy
}

#[test]
fn a_linked_component_keeps_its_properties() {
    let dir = mitcad_model::testing::unique_temp_dir("6739-pasted-properties");
    let mut part = Document::new(MockKernel::default());
    block(&mut part, 0.0);
    block(&mut part, 20.0);
    // One of the linked design's own, which the linked component shows.
    set(&mut part, "C0", "Grade", "S235");
    std::fs::write(dir.join("part.mitcad"), part.to_json()).unwrap();

    let mut doc = new_design();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "part.mitcad",
               "base": dir.to_string_lossy(), "name": "Part", "link": true}),
    );
    let component: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = answer["occurrence"].as_str().unwrap().parse().unwrap();
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 2);
    let copy = paste_and_compare(&mut doc, component, occurrence, bodies[1]);
    assert_eq!(shown(&doc, "component", copy, "Grade"), text("S235"));
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_component_made_from_bodies_keeps_its_properties() {
    let mut doc = new_design();
    let body = block(&mut doc, 0.0);
    let component = doc.components_from_bodies(&[body]).unwrap()[0].1;
    let occurrence = doc.assembly().occurrences_of(component).next().unwrap().uid;
    paste_and_compare(&mut doc, component, occurrence, body);
}

/// The moved body stands beside the component's own one, and an occurrence
/// placed in the component has a value of its own.
#[test]
fn a_component_that_takes_a_body_in_keeps_its_properties() {
    let mut doc = new_design();
    let moved = block(&mut doc, 0.0);
    let (component, occurrence) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 20.0);
    let (_, pin) = doc
        .create_component(Some("Pin"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "transfer_bodies", "bodies": [moved],
               "destination": {"component": "Bracket"}}),
    );
    assert_eq!(doc.component_bodies(component).len(), 2);
    set(&mut doc, &pin.to_string(), "Mark", "P-3");

    let copy = paste_and_compare(&mut doc, component, occurrence, moved);
    let copied_pin = doc.assembly().children(copy).next().unwrap().uid;
    assert_ne!(copied_pin, pin);
    assert_eq!(shown(&doc, "occurrence", copied_pin, "Mark"), text("P-3"));
}
