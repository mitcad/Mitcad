// SPDX-License-Identifier: MIT
//! Where Used of a parameter (mitcad#3112, GitHub mitcad/Mitcad#955): the
//! `parameter_uses` query lists a sketch dimension that uses a user
//! parameter directly, an Extrude's distance reached through another
//! parameter's formula (with that parameter), the formula itself and the
//! other stored uses; it lists the parameters of a field's value to choose
//! from, gives an unused parameter no use, inspects model parameters too,
//! and changes nothing.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let result = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uses(doc: &Document<MockKernel>, name: &str) -> Vec<Value> {
    let answer = query(doc, json!({"query": "parameter_uses", "name": name}));
    assert_eq!(answer["name"], name, "{answer}");
    answer["uses"].as_array().cloned().unwrap_or_default()
}

/// Sketch1 (F1): a rectangle whose width dimension is `width` and whose
/// height dimension is its own parameter at 30 mm; Extrude1 (F2) whose
/// distance is `depth = width / 2`, suppressed while `width > 100 mm`;
/// `gap` and `free` unused, and `half` = the height's parameter / 2.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [
        ("width", "40 mm"),
        ("depth", "width / 2"),
        ("gap", "2 mm"),
        ("free", "5 mm"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let region = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": "width", "height": 30}),
    )["region"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
            "extent": {"type": "distance", "distance": "depth"}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": "F2", "expression": "width > 100 mm"}),
    );
    // The height dimension's own model parameter.
    let parameters = query(&doc, json!({"query": "parameters"}));
    let height = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "model" && (p["value"].as_f64().unwrap_or(0.0) - 30.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("no height parameter in {parameters}"))["name"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "half", "expression": format!("{height} / 2")}),
    );
    (doc, height)
}

#[test]
fn where_used_lists_a_direct_dimension_a_field_through_a_formula_and_other_uses() {
    let (doc, _) = design();
    let found = uses(&doc, "width");
    // The width dimension of Sketch1: directly, its value `width`.
    let dimension = found
        .iter()
        .find(|u| u["kind"] == "dimension")
        .unwrap_or_else(|| panic!("no dimension in {found:?}"));
    assert_eq!(dimension["owner"], "Sketch1", "{dimension}");
    assert_eq!(dimension["owner_type"], "sketch", "{dimension}");
    assert_eq!(dimension["direct"], true, "{dimension}");
    assert_eq!(dimension["via"], json!([]), "{dimension}");
    assert_eq!(dimension["expression"], "width", "{dimension}");
    // Its kind in words, no ids.
    let words = dimension["field"].as_str().unwrap();
    assert!(
        !words.is_empty() && !words.contains('[') && !words.contains('_'),
        "{dimension}"
    );
    // Extrude1's distance through `depth`.
    let field = found
        .iter()
        .find(|u| u["kind"] == "field")
        .unwrap_or_else(|| panic!("no field in {found:?}"));
    assert_eq!(field["owner"], "Extrude1", "{field}");
    assert_eq!(field["owner_type"], "extrude", "{field}");
    assert_eq!(field["field"], "distance", "{field}");
    assert_eq!(field["direct"], false, "{field}");
    assert_eq!(field["via"], json!(["depth"]), "{field}");
    assert_eq!(field["expression"], "depth", "{field}");
    // `depth`'s formula, directly.
    let formula = found
        .iter()
        .find(|u| u["kind"] == "formula")
        .unwrap_or_else(|| panic!("no formula in {found:?}"));
    assert_eq!(formula["parameter"], "depth", "{formula}");
    assert_eq!(formula["expression"], "width / 2", "{formula}");
    assert_eq!(formula["direct"], true, "{formula}");
    assert!(formula.get("owner").is_none(), "{formula}");
    // The suppression of Extrude1: a stored use the model names.
    let other: Vec<&str> = found
        .iter()
        .filter(|u| u["kind"] == "other")
        .map(|u| u["text"].as_str().unwrap())
        .collect();
    assert_eq!(other, vec!["the suppression of Extrude1"], "{found:?}");
    // Fields first, in timeline order, then formulas, then the others.
    let kinds: Vec<&str> = found.iter().map(|u| u["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        vec!["dimension", "field", "formula", "other"],
        "{found:?}"
    );
    // `depth` itself: the distance directly.
    let depth = uses(&doc, "depth");
    assert_eq!(depth.len(), 1, "{depth:?}");
    assert_eq!(depth[0]["owner"], "Extrude1");
    assert_eq!(depth[0]["direct"], true);
}

#[test]
fn an_unused_parameter_has_no_use_and_an_unknown_one_is_refused() {
    let (doc, _) = design();
    for name in ["free", "gap", "half"] {
        assert!(uses(&doc, name).is_empty(), "{name}");
    }
    let refused = doc
        .query(&json!({"query": "parameter_uses", "name": "nothere"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("unknown parameter nothere"), "{refused}");
}

#[test]
fn a_model_parameter_s_uses_are_its_dimension_and_the_formulas() {
    let (doc, height) = design();
    let answer = query(&doc, json!({"query": "parameter_uses", "name": height}));
    assert_eq!(answer["kind"], "model", "{answer}");
    let found = answer["uses"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{answer}");
    // Its own dimension, whose value is its formula.
    assert_eq!(found[0]["kind"], "dimension", "{answer}");
    assert_eq!(found[0]["owner"], "Sketch1");
    assert_eq!(found[0]["own"], true);
    assert_eq!(found[0]["parameter"], json!(height));
    assert_eq!(found[0]["direct"], true);
    // And `half`'s formula.
    assert_eq!(found[1]["kind"], "formula", "{answer}");
    assert_eq!(found[1]["parameter"], "half");
    assert_eq!(found[1]["direct"], true);
}

#[test]
fn a_field_s_value_lists_its_parameters_to_choose_from() {
    let (doc, height) = design();
    let listed = |expression: &str, own: Option<&str>| -> Value {
        let mut q = json!({"query": "parameter_uses", "expression": expression});
        if let Some(own) = own {
            q["own"] = json!(own);
        }
        query(&doc, q)["parameters"].clone()
    };
    // Each once, in order, names the design lacks left out.
    assert_eq!(
        listed("width + gap * 2 - width + nothere", None),
        json!(["width", "gap"])
    );
    // The field's own parameter after the value's.
    assert_eq!(listed("depth", Some(&height)), json!(["depth", height]));
    assert_eq!(listed("20 mm", Some(&height)), json!([height]));
    assert_eq!(listed("20 mm", None), json!([]));
    // A value that does not parse refers to none.
    assert_eq!(listed("width +", None), json!([]));
}

#[test]
fn where_used_changes_nothing() {
    let (doc, height) = design();
    let before = query(&doc, json!({"query": "document"}));
    let parameters = query(&doc, json!({"query": "parameters"}));
    for name in ["width", "depth", "free", height.as_str()] {
        uses(&doc, name);
    }
    query(
        &doc,
        json!({"query": "parameter_uses", "expression": "width + gap", "own": height}),
    );
    assert_eq!(query(&doc, json!({"query": "document"})), before);
    assert_eq!(query(&doc, json!({"query": "parameters"})), parameters);
}

/// mitcad#3308: an Extrude to two sides whose distances both use `width`
/// lists two uses told apart, the second side's as the second side's.
#[test]
fn an_extrude_s_two_sides_are_two_uses_told_apart() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "40 mm"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let region = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 20, "height": 30}),
    )["region"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
            "extent": {"type": "two_sides",
                       "side1": {"type": "distance", "distance": "width"},
                       "side2": {"type": "distance", "distance": "width / 4"}},
            "operation": "new_body"}}),
    );
    let found = uses(&doc, "width");
    let fields: Vec<&Value> = found.iter().filter(|u| u["kind"] == "field").collect();
    assert_eq!(fields.len(), 2, "{found:?}");
    let slots: Vec<&str> = fields.iter().map(|u| u["slot"].as_str().unwrap()).collect();
    assert_eq!(
        slots,
        vec!["extent.side1.distance", "extent.side2.distance"],
        "{found:?}"
    );
    // The words differ: the second side's says so.
    assert_eq!(fields[0]["field"], "distance", "{found:?}");
    assert_eq!(fields[1]["field"], "distance of side 2", "{found:?}");
    for field in &fields {
        assert_eq!(field["owner"], "Extrude1", "{field}");
        assert_eq!(field["owner_type"], "extrude", "{field}");
        // In the design's root: no component named.
        assert!(field.get("component").is_none(), "{field}");
    }
}

/// mitcad#3308: a use inside a component other than the design's root
/// names the component with its owner; one in the root names none.
#[test]
fn a_use_inside_a_component_names_the_component() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "40 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": "width", "height": 30}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [100, 0],
               "width": "width / 2", "height": 10}),
    );
    let found = uses(&doc, "width");
    let dimensions: Vec<&Value> = found.iter().filter(|u| u["kind"] == "dimension").collect();
    assert_eq!(dimensions.len(), 2, "{found:?}");
    assert_eq!(dimensions[0]["owner"], "Sketch1", "{found:?}");
    assert_eq!(dimensions[0]["component"], "Bracket", "{found:?}");
    assert_eq!(dimensions[1]["owner"], "Sketch2", "{found:?}");
    assert!(dimensions[1].get("component").is_none(), "{found:?}");
}
