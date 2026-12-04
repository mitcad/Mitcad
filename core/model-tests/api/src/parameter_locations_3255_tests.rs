// SPDX-License-Identifier: MIT
//! The parameters by model location (mitcad#3255, GitHub mitcad/Mitcad#957):
//! the `parameter_locations` query gives each parameter's direct uses, a
//! dimension's or a field's with its model paths from child to parent
//! (sketch, feature, body, the component's occurrences up to the root),
//! one path per placement of a shared component placed under two parents;
//! a feature without a sketch starts with the feature; a formula and an
//! unused parameter have no path; a field's own parameter is in its own
//! place; nothing changes.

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

/// The references of one parameter.
fn references(answer: &Value, name: &str) -> Vec<Value> {
    answer["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {answer}"))["references"]
        .as_array()
        .cloned()
        .unwrap()
}

/// A path's places as `kind name` words, child first.
fn words(path: &Value) -> Vec<String> {
    path.as_array()
        .unwrap()
        .iter()
        .map(|place| {
            format!(
                "{} {}",
                place["kind"].as_str().unwrap(),
                place["name"].as_str().unwrap()
            )
        })
        .collect()
}

/// Asm:1 holds Peg:1; Peg's Sketch1 (F1) has a rectangle whose width
/// dimension is `width` and whose height is its own parameter, Extrude1
/// (F2) makes Peg's body. Peg is placed a second time under Frame:1.
/// Plate:1 has Sketch2 (F3) and Extrude2 (F4), whose distance is
/// `width / 8`. A construction plane (F5) in the root is offset by
/// `width`. `depth = width / 2`, `gap = base * 2`, `half` = the height's
/// parameter / 2, `free` unused.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [
        ("width", "40 mm"),
        ("depth", "width / 2"),
        ("base", "5 mm"),
        ("gap", "base * 2"),
        ("free", "5 mm"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(&mut doc, json!({"cmd": "create_component", "name": "Asm"}));
    command(&mut doc, json!({"cmd": "create_component", "name": "Peg"}));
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
            "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    // Frame is active once made: the copy of Peg:1 is placed in it.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame"}),
    );
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Asm:1/Peg:1"}),
    );
    assert_eq!(copy["name"], "Peg:2", "{copy}");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let plate = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0],
               "width": 80, "height": 60}),
    )["region"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": "F3", "region": plate}],
            "extent": {"type": "distance", "distance": "width / 8"}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": "width"}}}),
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
fn a_shared_value_has_a_path_per_placement_and_per_use() {
    let (doc, _) = design();
    let answer = query(&doc, json!({"query": "parameter_locations"}));
    let width = references(&answer, "width");
    // Sketch1's width dimension: one path per placement of Peg, each
    // sketch, feature, body and Peg's occurrence up to the top one.
    let dimension = width
        .iter()
        .find(|r| r["kind"] == "dimension")
        .unwrap_or_else(|| panic!("no dimension in {width:?}"));
    assert_eq!(dimension["owner"], "Sketch1", "{dimension}");
    assert_eq!(dimension["expression"], "width", "{dimension}");
    let paths = dimension["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 2, "{dimension}");
    let mut placed: Vec<Vec<String>> = paths.iter().map(words).collect();
    placed.sort();
    for path in &placed {
        assert_eq!(path[0], "sketch Sketch1", "{placed:?}");
        assert_eq!(path[1], "feature Extrude1", "{placed:?}");
        assert!(path[2].starts_with("body "), "{placed:?}");
        assert_eq!(path.len(), 5, "{placed:?}");
    }
    assert_eq!(
        placed[0][3..],
        ["component Peg:1", "component Asm:1"],
        "{placed:?}"
    );
    assert_eq!(
        placed[1][3..],
        ["component Peg:2", "component Frame:1"],
        "{placed:?}"
    );
    for path in paths {
        let places = path.as_array().unwrap();
        // The sketch, the feature and the body in Peg's placement on this
        // path; each occurrence's path under its parent's.
        let own = places[3]["occurrence"].as_str().unwrap();
        let parent = places[4]["occurrence"].as_str().unwrap();
        assert!(own.starts_with(&format!("{parent}/")), "{path}");
        assert!(!parent.contains('/'), "{path}");
        for place in &places[..3] {
            assert_eq!(place["occurrence"], own, "{path}");
        }
        // The timeline's features: the sketch's and the feature's own, the
        // body's creating feature; none for a component.
        assert_eq!(places[0]["feature"], "F1", "{path}");
        assert_eq!(places[1]["feature"], "F2", "{path}");
        assert_eq!(places[2]["feature"], "F2", "{path}");
        assert_eq!(
            places[2]["uid"].as_str().unwrap().split('.').next(),
            Some("F2"),
            "{path}"
        );
        assert!(places[3].get("feature").is_none(), "{path}");
        assert_eq!(places[3]["kind"], "component", "{path}");
    }
    // Extrude2's distance on Plate's body: one path from Sketch2.
    let field = width
        .iter()
        .find(|r| r["kind"] == "field" && r["owner"] == "Extrude2")
        .unwrap_or_else(|| panic!("no field of Extrude2 in {width:?}"));
    assert_eq!(field["field"], "distance", "{field}");
    let paths = field["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 1, "{field}");
    let path = words(&paths[0]);
    assert_eq!(path[0], "sketch Sketch2", "{path:?}");
    assert_eq!(path[1], "feature Extrude2", "{path:?}");
    assert!(path[2].starts_with("body "), "{path:?}");
    assert_eq!(path[3], "component Plate:1", "{path:?}");
    assert_eq!(path.len(), 4, "{path:?}");
    // The construction plane: a feature without a sketch or a body, in
    // the root: the feature alone.
    let plane = width
        .iter()
        .find(|r| r["kind"] == "field" && r["owner_type"] == "construction_plane")
        .unwrap_or_else(|| panic!("no plane in {width:?}"));
    let paths = plane["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 1, "{plane}");
    let places = paths[0].as_array().unwrap();
    assert_eq!(places.len(), 1, "{plane}");
    assert_eq!(places[0]["kind"], "feature", "{plane}");
    assert_eq!(places[0]["occurrence"], "", "{plane}");
    assert_eq!(places[0]["feature"], "F5", "{plane}");
    // `depth`'s formula: outside the model's paths.
    let formula = width
        .iter()
        .find(|r| r["kind"] == "formula")
        .unwrap_or_else(|| panic!("no formula in {width:?}"));
    assert_eq!(formula["parameter"], "depth", "{formula}");
    assert_eq!(formula["expression"], "width / 2", "{formula}");
    assert_eq!(formula["paths"], json!([]), "{formula}");
    // The fields first, in timeline order, then the formulas.
    let kinds: Vec<&str> = width.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.last(), Some(&"formula"), "{width:?}");
}

#[test]
fn unused_formula_only_and_model_parameters() {
    let (doc, height) = design();
    let answer = query(&doc, json!({"query": "parameter_locations"}));
    // Unused: no reference.
    assert_eq!(references(&answer, "free"), Vec::<Value>::new());
    // Referenced only from another formula: that formula, no path.
    let base = references(&answer, "base");
    assert_eq!(base.len(), 1, "{base:?}");
    assert_eq!(base[0]["kind"], "formula", "{base:?}");
    assert_eq!(base[0]["parameter"], "gap", "{base:?}");
    assert_eq!(base[0]["paths"], json!([]), "{base:?}");
    // The height's own parameter: its own place in Sketch1 (two paths),
    // and `half`'s formula.
    let model = references(&answer, &height);
    let own = model
        .iter()
        .find(|r| r["kind"] == "dimension")
        .unwrap_or_else(|| panic!("no own place in {model:?}"));
    assert_eq!(own["own"], true, "{own}");
    assert_eq!(own["parameter"], height, "{own}");
    assert_eq!(own["paths"].as_array().unwrap().len(), 2, "{own}");
    assert!(
        model
            .iter()
            .any(|r| r["kind"] == "formula" && r["parameter"] == "half"),
        "{model:?}"
    );
    // Every parameter is listed, in the parameters' order.
    let names: Vec<&str> = answer["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    let listed: Vec<Value> = query(&doc, json!({"query": "parameters"}))
        .as_array()
        .cloned()
        .unwrap();
    let expected: Vec<&str> = listed.iter().map(|p| p["name"].as_str().unwrap()).collect();
    let mut sorted_names = names.clone();
    let mut sorted_expected = expected.clone();
    sorted_names.sort_unstable();
    sorted_expected.sort_unstable();
    assert_eq!(sorted_names, sorted_expected);
}

#[test]
fn the_query_changes_nothing() {
    let (doc, _) = design();
    let before = query(&doc, json!({"query": "parameters"}));
    let undo = doc.undo_depth();
    query(&doc, json!({"query": "parameter_locations"}));
    assert_eq!(query(&doc, json!({"query": "parameters"})), before);
    assert_eq!(doc.undo_depth(), undo);
}
