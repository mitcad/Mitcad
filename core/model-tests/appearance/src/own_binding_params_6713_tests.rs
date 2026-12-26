// SPDX-License-Identifier: MIT
//! A deleted feature's own parameter that bindings use (mitcad#6713), with
//! the mock kernel: it goes when only bindings of what goes with the feature
//! use it (its body's visibility, looks and material, its own suppression,
//! an occurrence of the component it made), and stays with its value when
//! another body's visibility uses it. Bindings that another body or feature
//! takes over (Replace with a Link, Discard History, Convert to Features)
//! keep their parameters.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The rows of the parameters that `pick` holds for.
fn parameters(doc: &Doc, pick: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut rows = query(doc, json!({"query": "parameters"}));
    let rows = std::mem::take(rows.as_array_mut().unwrap());
    rows.into_iter().filter(|p| pick(p)).collect()
}

fn parameter(doc: &Doc, name: &str) -> Option<Value> {
    parameters(doc, |p| p["name"] == name).pop()
}

/// A body's row of the `bodies` query.
fn body(doc: &Doc, uid: BodyUid) -> Value {
    let rows = query(doc, json!({"query": "bodies"}));
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == json!(uid));
    row.unwrap_or_else(|| panic!("{uid}: {rows}")).clone()
}

/// The parameter `name` is a user parameter of `value`.
#[track_caller]
fn assert_kept(doc: &Doc, name: &str, value: f64) {
    let row = parameter(doc, name).unwrap_or_else(|| panic!("{name} is gone"));
    assert_eq!(row["kind"], "user", "{row}");
    assert!(row["owner"].is_null(), "{row}");
    assert!(
        (row["value"].as_f64().unwrap() - value).abs() < 1e-6,
        "{row}"
    );
}

/// A body follows `condition` and nothing is wrong with it.
#[track_caller]
fn assert_follows(doc: &Doc, uid: BodyUid, condition: &str) {
    let row = body(doc, uid);
    assert_eq!(row["visible_when"], condition, "{row}");
    assert!(row.get("warnings").is_none(), "{row}");
}

/// A rectangle (F1) and an Extrude of it (F2) whose distance is its own
/// parameter Depth, 20 mm.
fn block() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
        ]),
    );
    add_extrude(&mut doc, json!("Depth = 20"), "new_body");
    let own = parameter(&doc, "Depth").unwrap();
    assert_eq!(own["owner"], "F2", "{own}");
    doc
}

fn add_extrude(doc: &mut Doc, distance: Value, operation: &str) {
    run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": distance},
               "operation": operation}}),
    );
}

/// F2 is deleted, Depth goes with it, and undo gives both back.
#[track_caller]
fn assert_goes(mut doc: Doc, what: &str) {
    let before = doc.to_json();
    run(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    assert_eq!(parameter(&doc, "Depth"), None, "{what}");
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before, "{what}");
}

#[test]
fn a_parameter_only_the_features_own_bindings_use_goes_with_it() {
    let look = "if(Depth > 10 mm; 'paint_black'; 'paint_white')";
    for binding in [
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "expression": "Depth > 10 mm"}),
        json!({"cmd": "suppress_feature", "uid": "F2", "expression": "Depth > 30 mm"}),
        json!({"cmd": "set_body_appearance", "uid": "F2.b0", "expression": look}),
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": ["F2:side(c1[c4,c2])"],
               "expression": look}),
        json!({"cmd": "set_body_material", "uid": "F2.b0",
               "expression": "if(Depth > 10 mm; 'pla'; 'steel')"}),
    ] {
        let mut doc = block();
        let what = binding.to_string();
        run(&mut doc, binding);
        assert_goes(doc, &what);
    }
}

#[test]
fn a_parameter_only_the_made_components_occurrence_uses_goes_with_it() {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
        ]),
    );
    add_extrude(&mut doc, json!("Depth = 20"), "new_component");
    let made = doc.assembly().created_by(FeatureUid(2)).unwrap();
    let placed = doc.assembly().occurrences_of(made).next().unwrap().uid;
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": placed.to_string(),
               "expression": "Depth > 10 mm"}),
    );
    assert_goes(doc, "the occurrence's visibility");
}

#[test]
fn a_parameter_another_bodys_visibility_uses_stays_with_its_value() {
    let mut doc = block();
    add_extrude(&mut doc, json!(5), "new_body");
    let other = BodyUid::new(FeatureUid(3), 0);
    for uid in ["F2.b0", "F3.b0"] {
        run(
            &mut doc,
            json!({"cmd": "set_body_visible", "uid": uid, "expression": "Depth > 10 mm"}),
        );
    }
    run(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    assert_kept(&doc, "Depth", 20.0);
    assert_follows(&doc, other, "Depth > 10 mm");
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Depth", "value": 5}),
    );
    assert_eq!(body(&doc, other)["visible"], false);
}

#[test]
fn a_component_replaced_with_a_link_keeps_its_bodys_condition() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    let (unit, _) = doc
        .create_component(Some("Unit"), Transform::IDENTITY, true)
        .unwrap();
    let made = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 30, "height": "Depth = 20", "operation": "new_body"}}),
    );
    let made: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    let old = BodyUid::new(made, 0);
    run(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": old.to_string(), "expression": "Depth > 10 mm"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();

    let dir = unique_temp_dir("6713-link");
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Unit",
               "path": dir.join("Unit.mitcad"), "base": dir, "replace": true}),
    );
    remove_temp(&dir);
    let bodies = doc.component_bodies(unit);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_ne!(bodies[0], old);
    assert_follows(&doc, bodies[0], "Depth > 10 mm");
    assert_kept(&doc, "Depth", 20.0);
}

#[test]
fn a_discarded_history_keeps_the_driven_dimension_its_body_follows() {
    let mut doc = block();
    doc.kernel().adopts_bounds.set(true);
    run(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": "c1"}, "driven": true}),
    );
    let measured = parameters(&doc, |p| p["kind"] == "reference");
    assert_eq!(measured.len(), 1, "{measured:?}");
    let name = measured[0]["name"].as_str().unwrap().to_owned();
    let condition = format!("{name} > 10 mm");
    run(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F2.b0", "expression": condition}),
    );
    run(&mut doc, json!({"cmd": "discard_history"}));
    let bodies = doc.component_bodies(ComponentUid::ROOT);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_ne!(bodies[0].feature, FeatureUid(2));
    assert_follows(&doc, bodies[0], &condition);
    assert_kept(&doc, &name, 20.0);
}

/// A clamp with the options Finish and Stage, which no feature of it uses.
fn clamp() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    for (name, text) in [("Finish", "'Raw'"), ("Stage", "'Draft'")] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": text}),
        );
    }
    let sketch = run(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 11.0, "new_body", &[]), None)
        .unwrap();
    doc
}

#[test]
fn a_part_converted_to_features_keeps_its_conditions() {
    let dir = unique_temp_dir("6713-convert");
    std::fs::write(dir.join("clamp.mitcad"), clamp().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "clamp.mitcad", "link": true, "base": dir,
               "parameters": {"Finish": "'Oiled'", "Stage": "'Ready'"}}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let part = doc.derived_part_of(component).expect("a derived part");
    let old = BodyUid::new(part, 0);
    // The part's own parameters of the two options.
    let own = |doc: &Doc, text: &str| -> String {
        let rows = parameters(doc, |p| {
            p["owner"] == json!(part) && p["expression"] == text
        });
        assert_eq!(rows.len(), 1, "{text}: {rows:?}");
        rows[0]["name"].as_str().unwrap().to_owned()
    };
    let (finish, stage) = (own(&doc, "'Oiled'"), own(&doc, "'Ready'"));
    let shown = format!("{finish} == 'Oiled'");
    let suppressed = format!("{stage} == 'Draft'");
    run(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": old.to_string(), "expression": shown}),
    );
    // The part's condition as a design file holds it: a linked component's
    // feature is given none here.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let row = file["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["uid"] == json!(part))
        .unwrap();
    row["suppressed_when"] = json!(suppressed);
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(doc.suppressed_when(part), Some(suppressed.as_str()));

    let reply = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    remove_temp(&dir);
    let new: BodyUid = reply["bodies"][old.to_string()]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    assert_ne!(new.feature, part);
    assert_follows(&doc, new, &shown);
    assert_eq!(doc.suppressed_when(new.feature), Some(suppressed.as_str()));
    assert_eq!(doc.state().feature_binding_warning(new.feature), None);
    for (name, text) in [(&finish, "'Oiled'"), (&stage, "'Ready'")] {
        let row = parameter(&doc, name).unwrap_or_else(|| panic!("{name} is gone"));
        assert_eq!(row["expression"], text, "{row}");
    }
}
