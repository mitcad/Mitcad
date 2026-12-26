// SPDX-License-Identifier: MIT
//! Copied components' properties and the parameters they refer to
//! (mitcad#6735), with the mock kernel.
//!
//! - Copied into another design (Insert Component as a copy, Save Component
//!   as Design) a property reads what it did in the source: the parameter
//!   that only the property names comes along, also where that design has
//!   another of the name.
//! - In a copy within the design (Paste New, Make Unique) a property that
//!   names a dimension of the component names the copy's own, and the
//!   original's properties stay as they are.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add_parameter(doc: &mut Doc, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression, "unit": "mm"}),
    );
}

fn set_parameter(doc: &mut Doc, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

fn has_parameter(doc: &Doc, name: &str) -> bool {
    doc.parameters().find(name).is_some()
}

/// Sets a property of the set Part on `owner`.
fn set_property(doc: &mut Doc, owner: &str, key: &str, ty: &str, value: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Part", "key": key,
               "type": ty, "value": value}),
    );
}

/// A property of the set Part as the owner's own level shows it; `level`
/// is what the owner is (`component`, `occurrence`, `body`).
#[track_caller]
fn property(doc: &Doc, level: &str, owner: &str, key: &str) -> Value {
    let mut asked = json!({"query": "property_sets"});
    asked[level] = json!(owner);
    let answer = query(doc, asked);
    answer["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|set| set["name"] == "Part")
        .flat_map(|set| set["properties"].as_array().unwrap())
        .find(|property| property["key"] == key)
        .cloned()
        .unwrap_or_else(|| panic!("no {key}: {answer}"))
}

/// Asserts a property as written and as it is shown.
#[track_caller]
fn check(doc: &Doc, (level, owner): (&str, &str), key: &str, written: &str, shown: &str) {
    let property = property(doc, level, owner, key);
    assert_eq!(property["written"], written, "{property}");
    assert_eq!(property["text"], shown, "{property}");
    assert!(property.get("missing").is_none(), "{property}");
    assert!(property.get("warning").is_none(), "{property}");
}

/// The parameter a property is written as a reference to (`{param:d6}`:
/// `d6`).
#[track_caller]
fn named(doc: &Doc, level: &str, owner: &str, key: &str) -> String {
    let property = property(doc, level, owner, key);
    property["written"]
        .as_str()
        .and_then(|text| text.strip_prefix("{param:")?.strip_suffix('}'))
        .unwrap_or_else(|| panic!("{property}"))
        .to_owned()
}

/// Adds a sketch with a 10 x 10 rectangle (d1, d2) to the active component
/// and its extrusion by 5 mm (d3); `operation` is the extrusion's.
fn add_block(doc: &mut Doc, operation: &str) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
             "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude",
             "profiles": [{"sketch": "F1", "region": REGION}],
             "extent": {"type": "distance", "distance": 5}, "operation": operation}}
        ]),
    );
}

/// The component Unit (C1, placed as O1) with a block of its own.
fn unit() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Unit", "activate": true}),
    );
    add_block(&mut doc, "new_body");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    doc
}

/// The Unit with properties that refer to parameters nothing else reads:
/// a text (Label) and a length (Size) on the component and a text (Mark)
/// on its body.
fn labelled() -> Doc {
    let mut doc = unit();
    add_parameter(&mut doc, "Span", "120 mm");
    add_parameter(&mut doc, "reach", "30 mm");
    add_parameter(&mut doc, "edge", "4 mm");
    set_property(&mut doc, "C1", "Label", "text", "L = {param:Span}");
    set_property(&mut doc, "C1", "Size", "length", "{param:reach}");
    set_property(&mut doc, "F2.b0", "Mark", "text", "{param:edge}");
    let unit = ("component", "C1");
    check(&doc, unit, "Label", "L = {param:Span}", "L = 120 mm");
    check(&doc, unit, "Size", "{param:reach}", "30 mm");
    check(&doc, ("body", "F2.b0"), "Mark", "{param:edge}", "4 mm");
    doc
}

/// Inserts the design as a copy, from a file: the component it came in as
/// and its body.
fn insert(other: &mut Doc, source: &Doc, folder: &str) -> (String, String) {
    let dir = unique_temp_dir(folder);
    let path = dir.join("unit.mitcad");
    std::fs::write(&path, source.to_json()).unwrap();
    let made = command(
        other,
        json!({"cmd": "insert_component", "path": path.to_string_lossy(), "link": false}),
    );
    std::fs::remove_dir_all(&dir).ok();
    let component = made["component"].as_str().unwrap().to_owned();
    let bodies = other.component_bodies(component.parse().unwrap());
    assert_eq!(bodies.len(), 1);
    (component, bodies[0].to_string())
}

#[test]
fn an_empty_design_gets_the_parameters_the_properties_name() {
    let source = labelled();
    let mut other = Document::new(MockKernel::default());
    let (component, body) = insert(&mut other, &source, "6735-empty");
    let copy = ("component", component.as_str());
    check(&other, copy, "Label", "L = {param:Span}", "L = 120 mm");
    check(&other, copy, "Size", "{param:reach}", "30 mm");
    check(
        &other,
        ("body", body.as_str()),
        "Mark",
        "{param:edge}",
        "4 mm",
    );

    // They follow that design's own parameters now.
    set_parameter(&mut other, "Span", "80 mm");
    set_parameter(&mut other, "reach", "50 mm");
    check(&other, copy, "Label", "L = {param:Span}", "L = 80 mm");
    check(&other, copy, "Size", "{param:reach}", "50 mm");
}

#[test]
fn others_of_the_same_names_there_are_not_what_the_copy_shows() {
    let source = labelled();
    let mut other = Document::new(MockKernel::default());
    add_parameter(&mut other, "Span", "7 mm");
    add_parameter(&mut other, "reach", "100 mm");
    add_parameter(&mut other, "edge", "1 mm");
    let (component, body) = insert(&mut other, &source, "6735-taken");
    let copy = ("component", component.as_str());
    check(&other, copy, "Label", "L = {param:Span_1}", "L = 120 mm");
    check(&other, copy, "Size", "{param:reach_1}", "30 mm");
    check(
        &other,
        ("body", body.as_str()),
        "Mark",
        "{param:edge_1}",
        "4 mm",
    );

    // The design's own change nothing in the copy; those that came do.
    set_parameter(&mut other, "Span", "9 mm");
    set_parameter(&mut other, "reach", "200 mm");
    check(&other, copy, "Label", "L = {param:Span_1}", "L = 120 mm");
    check(&other, copy, "Size", "{param:reach_1}", "30 mm");
    set_parameter(&mut other, "Span_1", "80 mm");
    set_parameter(&mut other, "reach_1", "50 mm");
    check(&other, copy, "Label", "L = {param:Span_1}", "L = 80 mm");
    check(&other, copy, "Size", "{param:reach_1}", "50 mm");

    // Undone, the copy goes with the parameters it brought.
    for _ in 0..5 {
        command(&mut other, json!({"cmd": "undo"}));
    }
    assert!(has_parameter(&other, "Span"));
    assert!(!has_parameter(&other, "Span_1"));
    assert!(!has_parameter(&other, "reach_1"));
}

#[test]
fn a_component_saved_as_a_design_shows_its_properties_as_before() {
    let mut doc = labelled();
    let dir = unique_temp_dir("6735-saved");
    let path = dir.join("Unit.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "C1",
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let mut saved = Document::from_json(&text, MockKernel::default()).unwrap();
    // The component's properties are the new design's root's.
    let root = ("component", "C0");
    check(&saved, root, "Label", "L = {param:Span}", "L = 120 mm");
    check(&saved, root, "Size", "{param:reach}", "30 mm");
    set_parameter(&mut saved, "reach", "50 mm");
    check(&saved, root, "Size", "{param:reach}", "50 mm");
}

#[test]
fn a_component_pasted_as_new_shows_its_own_dimension() {
    let mut doc = unit();
    add_parameter(&mut doc, "Shared", "8 mm");
    set_property(&mut doc, "C1", "Depth", "length", "{param:d3}");
    set_property(&mut doc, "C1", "Width", "text", "W = {param:d1}");
    set_property(&mut doc, "C1", "Gap", "length", "{param:Shared}");
    set_property(&mut doc, "F2.b0", "Depth", "length", "{param:d3}");
    let made = command(&mut doc, json!({"cmd": "paste_new", "occurrence": "O1"}));
    let component = made["component"].as_str().unwrap();
    let body = doc.component_bodies(component.parse().unwrap())[0].to_string();
    let (original, copy) = (("component", "C1"), ("component", component));

    // d1, d2 and d3 are d4, d5 and d6 in the copy; a user parameter is
    // shared.
    check(&doc, copy, "Depth", "{param:d6}", "5 mm");
    check(&doc, copy, "Width", "W = {param:d4}", "W = 10 mm");
    check(&doc, copy, "Gap", "{param:Shared}", "8 mm");
    check(&doc, ("body", body.as_str()), "Depth", "{param:d6}", "5 mm");
    check(&doc, original, "Depth", "{param:d3}", "5 mm");
    assert!(!has_parameter(&doc, "Shared_1"));

    set_parameter(&mut doc, "d6", "12 mm");
    set_parameter(&mut doc, "d4", "20 mm");
    check(&doc, copy, "Depth", "{param:d6}", "12 mm");
    check(&doc, copy, "Width", "W = {param:d4}", "W = 20 mm");
    check(
        &doc,
        ("body", body.as_str()),
        "Depth",
        "{param:d6}",
        "12 mm",
    );
    check(&doc, original, "Depth", "{param:d3}", "5 mm");
    check(&doc, original, "Width", "W = {param:d1}", "W = 10 mm");
    check(&doc, ("body", "F2.b0"), "Depth", "{param:d3}", "5 mm");
}

#[test]
fn the_component_that_makes_the_pasted_one_keeps_its_properties() {
    // The block is a component that the root's extrusion makes: Paste New
    // copies that extrusion too, but not the root.
    let mut doc = Document::new(MockKernel::default());
    add_block(&mut doc, "new_component");
    let made = doc.assembly().components[0].uid.to_string();
    let placed = doc.assembly().occurrences[0].uid;
    set_property(&mut doc, "C0", "Depth", "length", "{param:d3}");
    set_property(&mut doc, &made, "Depth", "length", "{param:d3}");
    let (copy, _) = doc.paste_new(placed, None).unwrap();
    let copy = copy.to_string();

    let own = named(&doc, "component", &copy, "Depth");
    assert_ne!(own, "d3");
    set_parameter(&mut doc, &own, "12 mm");
    let depth = |owner: &str| property(&doc, "component", owner, "Depth")["text"].clone();
    assert_eq!(depth(&copy), "12 mm");
    assert_eq!(depth(&made), "5 mm");
    assert_eq!(depth("C0"), "5 mm");
    assert_eq!(named(&doc, "component", "C0", "Depth"), "d3");
}

#[test]
fn an_occurrence_made_unique_shows_its_own_dimension() {
    // The Unit placed twice, each placement with a value of its own that
    // names the Unit's depth.
    let mut doc = unit();
    let first = OccurrenceUid(1);
    let second = doc.copy_occurrence(first, None).unwrap();
    let (one, two) = (first.to_string(), second.to_string());
    set_property(&mut doc, "C1", "Depth", "length", "{param:d3}");
    set_property(&mut doc, &one, "Note", "text", "{param:d3}");
    set_property(&mut doc, &two, "Note", "text", "{param:d3}");
    let (component, _) = doc.make_unique(second).unwrap();
    let component = component.to_string();

    let own = named(&doc, "component", &component, "Depth");
    assert_ne!(own, "d3");
    assert_eq!(named(&doc, "occurrence", &two, "Note"), own);
    set_parameter(&mut doc, &own, "12 mm");
    let shown =
        |level: &str, owner: &str, key: &str| property(&doc, level, owner, key)["text"].clone();
    assert_eq!(shown("component", &component, "Depth"), "12 mm");
    assert_eq!(shown("occurrence", &two, "Note"), "12 mm");
    assert_eq!(shown("component", "C1", "Depth"), "5 mm");
    assert_eq!(shown("occurrence", &one, "Note"), "5 mm");
}
