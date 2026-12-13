// SPDX-License-Identifier: MIT
//! A sheet metal body's and its component's computed Thickness
//! (mitcad#4504) on the mock kernel: its Sheet Rules' thickness, read-only
//! as Mass; none on a component whose sheet bodies have different
//! thicknesses, nor on a solid; a Bill of Materials column `Thickness`; a
//! property `{param:Thickness}` that follows the user parameter that
//! drives the rules' thickness, and `{Thickness}` that follows the rules.

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

/// A new component beside the root's others, active; its uid.
fn component(doc: &mut Document<MockKernel>, name: &str) -> ComponentUid {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    made["component"].as_str().unwrap().parse().unwrap()
}

/// A sheet Face of `w` × `h` on rules of its own `thickness` (a number or
/// an expression) in the active component.
fn sheet_face(doc: &mut Document<MockKernel>, thickness: Value, w: f64, h: f64) -> BodyUid {
    let rules = json!({"type":"sheet_rules","thickness":thickness,"bend_radius":2,
        "allowance":{"type":"k_factor","k":0.4},"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":3},
        "corner_relief":{"type":"rectangular","width":1,"depth":3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(w), &num(h))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":rules,"profiles":[{"sketch":sketch,"region":region}]});
    BodyUid::new(doc.add_feature(&def(face), None).unwrap().uid, 0)
}

/// A 10 mm box in the active component.
fn solid(doc: &mut Document<MockKernel>) {
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                    "length": 10, "width": 10, "height": 10, "operation": "new_body"})),
        None,
    )
    .unwrap();
}

/// The properties a level shows, computed ones too: (set, key) → the
/// property.
fn level(doc: &Document<MockKernel>, field: &str, owner: String) -> Vec<Value> {
    let mut asked = json!({"query": "property_sets", "computed": true});
    asked[field] = json!(owner);
    let levels = query(doc, asked);
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| {
            s["properties"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let mut p = p.clone();
                    p["set"] = s["name"].clone();
                    p
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn find<'a>(properties: &'a [Value], set: &str, key: &str) -> Option<&'a Value> {
    properties
        .iter()
        .find(|p| p["set"] == set && p["key"] == key)
}

/// A component's Bill of Materials cell of the column `key`.
fn bom_cell(doc: &Document<MockKernel>, name: &str, key: &str) -> Value {
    let rows = query(doc, json!({"query": "parts_list", "properties": [key]}))["rows"].clone();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {rows}"))["properties"][key]
        .clone()
}

#[test]
fn a_sheet_metal_component_has_its_rules_thickness_computed() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Thickness", "expression": "1.5 mm", "unit": "mm"}),
    );
    let bracket = component(&mut doc, "Bracket");
    let bracket_body = sheet_face(&mut doc, json!("Thickness"), 40.0, 20.0);
    let mixed = component(&mut doc, "Mixed");
    let thin = sheet_face(&mut doc, json!(1), 30.0, 10.0);
    let thick = sheet_face(&mut doc, json!(2), 30.0, 10.0);
    let block = component(&mut doc, "Block");
    solid(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );

    // The component and its body: Computed / Thickness, read-only.
    let properties = level(&doc, "component", bracket.to_string());
    let thickness = find(&properties, "Computed", "Thickness")
        .unwrap_or_else(|| panic!("no thickness: {properties:?}"));
    assert_eq!(thickness["value"], 1.5);
    assert_eq!(thickness["text"], "1.5 mm");
    assert_eq!(thickness["read_only"], true);
    assert_eq!(thickness["source"], "computed");
    let body = level(&doc, "body", bracket_body.to_string());
    assert_eq!(
        find(&body, "Computed", "Thickness").unwrap()["value"],
        1.5,
        "{body:?}"
    );
    // A Bill of Materials column Thickness lists it.
    assert_eq!(bom_cell(&doc, "Bracket", "Thickness"), "1.5 mm");

    // Bodies of different thicknesses: each its own, the component none.
    let properties = level(&doc, "component", mixed.to_string());
    assert!(
        find(&properties, "Computed", "Thickness").is_none(),
        "{properties:?}"
    );
    for (body, expected) in [(thin, 1.0), (thick, 2.0)] {
        let shown = level(&doc, "body", body.to_string());
        assert_eq!(
            find(&shown, "Computed", "Thickness").unwrap()["value"],
            expected
        );
    }
    // (Its bodies are listed on their own in the Bill of Materials: the
    // component's own value, as a column would read it.)
    assert_eq!(doc.component_property_of(mixed, None, "Thickness"), None);
    // A solid has none.
    let properties = level(&doc, "component", block.to_string());
    assert!(find(&properties, "Computed", "Thickness").is_none());

    // A property that follows the parameter, and one that follows the
    // rules.
    for (key, value) in [("Gauge", "{param:Thickness}"), ("Sheet", "t = {Thickness}")] {
        command(
            &mut doc,
            json!({"cmd": "set_property", "owner": bracket.to_string(), "set": "Identity",
                   "key": key, "value": value}),
        );
    }
    let properties = level(&doc, "component", bracket.to_string());
    assert_eq!(
        find(&properties, "Identity", "Gauge").unwrap()["text"],
        "1.5 mm"
    );
    assert_eq!(
        find(&properties, "Identity", "Sheet").unwrap()["text"],
        "t = 1.5 mm"
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "expression": "2 mm"}),
    );
    let properties = level(&doc, "component", bracket.to_string());
    assert_eq!(
        find(&properties, "Computed", "Thickness").unwrap()["value"],
        2.0
    );
    assert_eq!(
        find(&properties, "Identity", "Gauge").unwrap()["text"],
        "2 mm"
    );
    assert_eq!(
        find(&properties, "Identity", "Sheet").unwrap()["text"],
        "t = 2 mm"
    );
    assert_eq!(bom_cell(&doc, "Bracket", "Gauge"), "2 mm");
    // Never stored.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let computed = file["properties"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|o| o["sets"].as_array().unwrap().clone())
        .any(|s| s["name"] == "Computed");
    assert!(!computed);
}
