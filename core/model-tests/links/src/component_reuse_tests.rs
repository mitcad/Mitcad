// SPDX-License-Identifier: MIT
//! Inserted configurable components shared by their values (mitcad#2691)
//! with the mock kernel and a library in memory: a cable box with the
//! options Width (60, 80 or 100 mm) and Lid, a Label kept per occurrence,
//! a grid mount frame on its top whose cells follow Width, and a rule
//! that warns of a wide box. Inserting the same values twice places one
//! component; other values make another; one occurrence moves to other
//! values; labels per occurrence; the parts list's rows; the frame after
//! `set_component_parameters` (its cells and where it is); the `form` query
//! of a component and of a library's component; the rules' warnings; the
//! names the model gives following the values; the `components` query's
//! variants; an occurrence of a linked design moved to other values in a
//! design not saved yet.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const WIDE: &str = "a wide box needs two hands to carry";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The cable box: a block `Width` x 40 x `Height` (= Width / 2), the
/// published options Width (a choice of 60, 80 and 100 mm) and Lid (a
/// boolean), the published text Label kept per occurrence, `Cells` = Width
/// / 20 mm, a grid frame `top` of `Cells` x 1 cells of 20 mm on its top
/// (`Height` up), the row Small and the warning rule Wide box.
fn cable_box() -> String {
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "add_parameter", "name": "Width", "expression": "60 mm",
               "values": ["60 mm", "80 mm", "100 mm"], "published": true}),
        json!({"cmd": "add_parameter", "name": "Lid", "expression": "1", "unit": "",
               "type": "boolean", "published": true}),
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'Cables'",
               "published": true, "per_occurrence": true}),
        json!({"cmd": "add_parameter", "name": "Cells", "expression": "Width / 20 mm",
               "unit": ""}),
        json!({"cmd": "add_parameter", "name": "Height", "expression": "Width / 2",
               "unit": "mm"}),
    ] {
        run(&mut doc, step);
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Width".into()),
            &ValueInput::Number(40.0),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "Height"},
                    "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "offset": "Height",
            "mount": {"name": "top", "kind": "grid", "pitch": [20, 20], "cells": ["Cells", 1]}}}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Lid"],
            "default": "Small",
            "rows": [{"name": "Small", "values": {"Width": "60 mm", "Lid": "1"}}],
            "rules": [{"name": "Wide box", "when": "Width > 90 mm", "then": [{"warn": WIDE}]}]}}),
    );
    doc.to_json()
}

/// The library in memory: the cable box at one version, named by the
/// pattern `Cable box {Width}`.
struct Boxes {
    text: String,
}

impl LinkResolver for Boxes {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.component != "cable-box" {
            return Err(format!("the library has no {}", request.component));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-boxes".to_owned(),
            url: "https://example.org/boxes.git".to_owned(),
            library_name: "Test boxes".to_owned(),
            component: request.component.clone(),
            authors: vec!["Box makers".to_owned()],
            path: "boxes/cable-box.mitcad".to_owned(),
            name: "Cable box".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Cable box {Width}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn part() -> Value {
    json!({"id": "test-boxes", "url": "https://example.org/boxes.git", "rev": V1,
           "component": "cable-box"})
}

/// A design with the library and the parameter Box_W (80 mm).
fn shelf() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Boxes { text: cable_box() })));
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Box_W", "expression": "80 mm"}),
    );
    doc
}

/// Inserts the cable box with `parameters`; the answer.
fn insert(doc: &mut Document<MockKernel>, parameters: Value) -> Value {
    run(
        doc,
        json!({"cmd": "insert_component", "library": part(), "parameters": parameters}),
    )
}

fn component(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

fn occurrence(answer: &Value) -> OccurrenceUid {
    answer["occurrence"].as_str().unwrap().parse().unwrap()
}

/// The component an occurrence places.
fn placed(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> ComponentUid {
    doc.assembly().occurrence(occurrence).unwrap().component
}

fn count(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.assembly().occurrences_of(component).count()
}

/// A field of a form's top level by its name.
fn field<'a>(form: &'a Value, name: &str) -> &'a Value {
    form["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no field {name} in {form}"))
}

fn near(value: &Value, expected: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - expected).abs() < 1e-6)
}

#[test]
fn the_same_values_place_one_component_and_other_values_another() {
    let mut doc = shelf();
    let first = insert(&mut doc, json!({"Width": "80 mm"}));
    assert_eq!(first["reused"], false, "{first}");
    let again = insert(&mut doc, json!({"Width": 80}));
    assert_eq!(again["reused"], true, "{again}");
    assert_eq!(component(&again), component(&first));
    assert_ne!(occurrence(&again), occurrence(&first));
    assert_eq!(count(&doc, component(&first)), 2);
    // Other values: a component of their own.
    let wide = insert(&mut doc, json!({"Width": "100 mm"}));
    assert_eq!(wide["reused"], false);
    assert_ne!(component(&wide), component(&first));
    // A value bound to this design's parameters is not shared with the
    // number it has now, but with the same expression.
    let bound = insert(&mut doc, json!({"Width": "Box_W"}));
    assert_eq!(bound["reused"], false);
    assert_ne!(component(&bound), component(&first));
    let bound_again = insert(&mut doc, json!({"Width": "Box_W"}));
    assert_eq!(bound_again["reused"], true);
    assert_eq!(component(&bound_again), component(&bound));
    // A name of its own makes a new one.
    let named = run(
        &mut doc,
        json!({"cmd": "insert_component", "library": part(),
               "parameters": {"Width": "80 mm"}, "name": "Spare box"}),
    );
    assert_ne!(component(&named), component(&first));
    // Undo takes one insert back at a time.
    run(&mut doc, json!({"cmd": "undo"}));
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(count(&doc, component(&bound)), 1);
}

#[test]
fn one_occurrence_moves_to_the_component_of_its_new_values() {
    let mut doc = shelf();
    let first = insert(&mut doc, json!({"Width": "80 mm"}));
    let second = insert(&mut doc, json!({"Width": "80 mm"}));
    let boxes = component(&first);
    let moved = occurrence(&second);
    // The second occurrence alone takes 100 mm: a new component.
    let changed = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": moved.to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    assert_eq!(changed["reused"], false, "{changed}");
    assert_eq!(changed["removed"], Value::Null);
    assert_eq!(changed["occurrence"], json!(moved));
    let wide = component(&changed);
    assert_ne!(wide, boxes);
    assert_eq!(placed(&doc, moved), wide);
    assert_eq!(placed(&doc, occurrence(&first)), boxes);
    assert_eq!(changed["designation"], "Cable box 100", "{changed}");
    // One undo step.
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(placed(&doc, moved), boxes);
    assert_eq!(count(&doc, boxes), 2);
    run(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(placed(&doc, moved), wide);

    // A box of 60 mm, its only occurrence moved to 80 mm: it joins the
    // first component, and its own goes.
    let small = insert(&mut doc, json!({"Width": "60 mm"}));
    let lone = component(&small);
    let joined = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": lone.to_string(),
               "occurrence": occurrence(&small).to_string(),
               "parameters": {"Width": "80 mm"}}),
    );
    assert_eq!(joined["reused"], true, "{joined}");
    assert_eq!(joined["removed"], json!(lone));
    assert_eq!(component(&joined), boxes);
    assert_eq!(placed(&doc, occurrence(&small)), boxes);
    assert!(!doc.assembly().exists(lone));

    // The only occurrence of a component with no other in the new values
    // changes in place.
    let in_place = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": moved.to_string(),
               "parameters": {"Width": "60 mm"}}),
    );
    assert_eq!(component(&in_place), wide);
    assert_eq!(in_place["reused"], false);

    // An occurrence of another component is refused.
    let error = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": boxes.to_string(),
               "occurrence": moved.to_string(), "parameters": {"Width": "100 mm"}}),
    )
    .unwrap_err();
    assert!(error.contains("is not an occurrence of"), "{error}");
}

#[test]
fn labels_kept_per_occurrence_are_variants_of_one_component() {
    let mut doc = shelf();
    let answers: Vec<Value> = (0..3)
        .map(|_| insert(&mut doc, json!({"Width": "60 mm"})))
        .collect();
    let base = component(&answers[0]);
    let [o1, o2, o3] = [0, 1, 2].map(|i| occurrence(&answers[i]));
    assert_eq!(count(&doc, base), 3);
    let label = |doc: &mut Document<MockKernel>, o: OccurrenceUid, text: &str| -> Value {
        run(
            doc,
            json!({"cmd": "set_occurrence_parameters", "occurrence": o.to_string(),
                   "parameters": {"Label": format!("'{text}'")}}),
        )
    };
    let a = label(&mut doc, o1, "Shelf A");
    assert_eq!(a["reused"], false, "{a}");
    assert_eq!(a["name"], "Cable box 60 (Shelf A)", "{a}");
    let b = label(&mut doc, o2, "Shelf B");
    assert_eq!(b["reused"], false);
    let a_again = label(&mut doc, o3, "Shelf A");
    assert_eq!(a_again["reused"], true, "{a_again}");
    assert_eq!(a_again["removed"], json!(base));
    assert_eq!(placed(&doc, o1), placed(&doc, o3));
    assert_ne!(placed(&doc, o1), placed(&doc, o2));
    assert!(!doc.assembly().exists(base));
    // The variants know each other.
    assert_eq!(
        doc.component_variants(placed(&doc, o1)),
        vec![placed(&doc, o2)]
    );
    // An option of the component is not set per occurrence.
    let error = command(
        &mut doc,
        json!({"cmd": "set_occurrence_parameters", "occurrence": o1.to_string(),
               "parameters": {"Width": "80 mm"}}),
    )
    .unwrap_err();
    assert!(error.contains("not kept per occurrence"), "{error}");

    // The parts list counts them in one row.
    let list = query(&doc, json!({"query": "parts_list"}));
    let rows: Vec<&Value> = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["designation"] == "Cable box 60")
        .collect();
    assert_eq!(rows.len(), 1, "{list}");
    assert_eq!(rows[0]["quantity"], 3);

    // A change of the component changes every variant, each keeping its
    // label.
    let shelf_a = placed(&doc, o1).to_string();
    let wider = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": shelf_a,
               "parameters": {"Width": "80 mm"}}),
    );
    assert_eq!(wider["designation"], "Cable box 80", "{wider}");
    let form = query(&doc, json!({"query": "form", "occurrence": o2.to_string()}));
    assert!(near(&field(&form, "Width")["value"], 80.0), "{form}");
    assert_eq!(field(&form, "Label")["value"], "Shelf B");
    assert_eq!(field(&form, "Label")["per_occurrence"], true);
    assert_eq!(field(&form, "Width")["per_occurrence"], false);
    let form = query(&doc, json!({"query": "form", "occurrence": o3.to_string()}));
    assert_eq!(field(&form, "Label")["value"], "Shelf A");
}

#[test]
fn the_parts_list_counts_by_values_and_designation() {
    let mut doc = shelf();
    insert(&mut doc, json!({"Width": "60 mm"}));
    insert(&mut doc, json!({"Width": "60 mm"}));
    insert(&mut doc, json!({"Width": "100 mm"}));
    // The same values under another name: still one row of three.
    run(
        &mut doc,
        json!({"cmd": "insert_component", "library": part(),
               "parameters": {"Width": "60 mm"}, "name": "Spare box"}),
    );
    let list = query(&doc, json!({"query": "parts_list"}));
    let quantity = |designation: &str| -> Vec<Value> {
        list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["designation"] == designation)
            .map(|r| r["quantity"].clone())
            .collect()
    };
    assert_eq!(quantity("Cable box 60"), vec![json!(3)], "{list}");
    assert_eq!(quantity("Cable box 100"), vec![json!(1)], "{list}");
}

#[test]
fn a_mount_frame_follows_the_options_after_they_change() {
    let mut doc = shelf();
    let inserted = insert(&mut doc, json!({"Width": "60 mm"}));
    assert_eq!(inserted["frames"][0]["name"], "top", "{inserted}");
    assert_eq!(inserted["frames"][0]["cells"], json!([3, 1]), "{inserted}");
    let frame: FeatureUid = inserted["frames"][0]["feature"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let cells = |doc: &Document<MockKernel>| {
        let FeatureDef::JointOrigin(def) = &doc.feature(frame).unwrap().def else {
            panic!("a joint origin");
        };
        def.mount.clone().unwrap().cell_counts()
    };
    assert_eq!(cells(&doc), Some([3, 1]));
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": component(&inserted).to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    assert_eq!(cells(&doc), Some([5, 1]));
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(cells(&doc), Some([3, 1]));
}

#[test]
fn the_form_of_a_component_and_of_a_library_component() {
    let mut doc = shelf();
    // Before inserting: the values tried, nothing made.
    let before = query(
        &doc,
        json!({"query": "form", "library": part(), "values": {"Width": "100 mm"}}),
    );
    assert!(near(&field(&before, "Width")["value"], 100.0), "{before}");
    assert_eq!(field(&before, "Label")["per_occurrence"], true);
    assert_eq!(before["designation"], "Cable box 100");
    assert_eq!(before["component"], "cable-box");
    assert_eq!(before["rev"], V1);
    assert_eq!(before["moves"], json!([]));
    assert_eq!(before["warnings"][0]["rule"], "Wide box", "{before}");
    assert!(doc.assembly().components.is_empty());

    // An inserted component bound to this design's parameters.
    let inserted = insert(&mut doc, json!({"Width": "Box_W"}));
    let uid = component(&inserted);
    let form = query(&doc, json!({"query": "form", "component": uid.to_string()}));
    let width = field(&form, "Width");
    assert_eq!(width["bound"], true, "{form}");
    assert_eq!(width["driven"], true);
    assert_eq!(width["parameter"], "Box_W");
    assert!(near(&width["value"], 80.0));
    assert_eq!(field(&form, "Lid")["bound"], false);
    assert_eq!(form["designation"], "Cable box 80");
    assert_eq!(form["warnings"], json!([]));
    // Values tried instead of its own: nothing changes.
    let tried = query(
        &doc,
        json!({"query": "form", "component": uid.to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    assert!(near(&field(&tried, "Width")["value"], 100.0), "{tried}");
    assert_eq!(field(&tried, "Width")["bound"], false);
    assert_eq!(tried["warnings"][0]["rule"], "Wide box");
    let again = query(&doc, json!({"query": "form", "component": uid.to_string()}));
    assert_eq!(again, form);
    // A component without options has none.
    let root = json!({"query": "form", "component": ComponentUid::ROOT.to_string()});
    let error = doc
        .query(&root.to_string())
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no options"), "{error}");
}

#[test]
fn configure_answers_the_rules_warnings_of_a_component_and_a_library() {
    let mut doc = shelf();
    let library = query(
        &doc,
        json!({"query": "configure", "library": part(), "values": {"Width": 100}}),
    );
    assert_eq!(library["warnings"][0]["rule"], "Wide box", "{library}");
    assert_eq!(library["warnings"][0]["message"], WIDE);
    let inserted = insert(&mut doc, json!({"Width": "100 mm"}));
    let uid = component(&inserted).to_string();
    let answer = query(&doc, json!({"query": "configure", "component": uid}));
    assert_eq!(answer["warnings"][0]["rule"], "Wide box", "{answer}");
    assert_eq!(answer["warnings"][0]["parameters"], json!(["Width"]));
    let narrow = query(
        &doc,
        json!({"query": "configure", "component": uid, "parameters": {"Width": "60 mm"}}),
    );
    assert_eq!(narrow["warnings"], json!([]), "{narrow}");
}

/// The name of the component an occurrence places.
fn name_of(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> String {
    doc.assembly().name(placed(doc, occurrence))
}

#[test]
fn automatic_names_follow_the_values_and_names_typed_stay() {
    let mut doc = shelf();
    let answers: Vec<Value> = (0..4)
        .map(|_| insert(&mut doc, json!({"Width": "60 mm"})))
        .collect();
    let [o1, o2, o3, o4] = [0, 1, 2, 3].map(|i| occurrence(&answers[i]));
    for (o, text) in [(o1, "A"), (o2, "B"), (o3, "C")] {
        run(
            &mut doc,
            json!({"cmd": "set_occurrence_parameters", "occurrence": o.to_string(),
                   "parameters": {"Label": format!("'{text}'")}}),
        );
    }
    assert_eq!(name_of(&doc, o1), "Cable box 60 (A)");
    assert_eq!(name_of(&doc, o4), "Cable box 60");
    // A name the user typed.
    let typed = placed(&doc, o3).to_string();
    run(
        &mut doc,
        json!({"cmd": "rename_component", "component": typed, "name": "Spare box"}),
    );
    // The whole component in other values: the names the model gave follow
    // them, each variant's with its own values; the typed one stays.
    let whole = placed(&doc, o4).to_string();
    let wider = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": whole,
               "parameters": {"Width": "80 mm"}}),
    );
    assert_eq!(wider["name"], "Cable box 80", "{wider}");
    assert_eq!(name_of(&doc, o1), "Cable box 80 (A)");
    assert_eq!(name_of(&doc, o2), "Cable box 80 (B)");
    assert_eq!(name_of(&doc, o3), "Spare box");
    assert_eq!(name_of(&doc, o4), "Cable box 80");
    // One undo step takes the names back with the values.
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(name_of(&doc, o1), "Cable box 60 (A)");
    assert_eq!(name_of(&doc, o4), "Cable box 60");
    run(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(name_of(&doc, o2), "Cable box 80 (B)");

    // A second occurrence labelled B places the variant B; moved alone to
    // other values, it goes to a new component named after them.
    let fifth = occurrence(&insert(&mut doc, json!({"Width": "80 mm"})));
    let b = run(
        &mut doc,
        json!({"cmd": "set_occurrence_parameters", "occurrence": fifth.to_string(),
               "parameters": {"Label": "'B'"}}),
    );
    assert_eq!(b["reused"], true, "{b}");
    let moved = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": fifth.to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    assert_eq!(moved["reused"], false, "{moved}");
    assert_eq!(moved["name"], "Cable box 100 (B)", "{moved}");
    assert_eq!(name_of(&doc, o2), "Cable box 80 (B)");
    // The only occurrence of a variant changes in place, renamed so.
    let alone = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": o1.to_string(),
               "parameters": {"Width": "60 mm"}}),
    );
    assert_eq!(alone["name"], "Cable box 60 (A)", "{alone}");
}

#[test]
fn the_components_query_gives_the_variants_and_their_values() {
    let mut doc = shelf();
    let answers: Vec<Value> = (0..3)
        .map(|_| insert(&mut doc, json!({"Width": "60 mm"})))
        .collect();
    let [o1, o2, o3] = [0, 1, 2].map(|i| occurrence(&answers[i]));
    let base = placed(&doc, o3);
    for (o, text) in [(o1, "Shelf A"), (o2, "Shelf B")] {
        run(
            &mut doc,
            json!({"cmd": "set_occurrence_parameters", "occurrence": o.to_string(),
                   "parameters": {"Label": format!("'{text}'")}}),
        );
    }
    let [a, b] = [o1, o2].map(|o| placed(&doc, o));
    let components = query(&doc, json!({"query": "components"}));
    let entry = |uid: ComponentUid| -> Value {
        components["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == json!(uid))
            .cloned()
            .unwrap_or_else(|| panic!("no {uid} in {components}"))
    };
    let family = json!({"name": "Cable box 60", "components": [base, a, b]});
    assert_eq!(entry(base)["variants"], family, "{components}");
    assert_eq!(entry(a)["variants"], family);
    assert_eq!(entry(b)["variants"], family);
    assert_eq!(entry(base)["per_occurrence"], json!({"Label": "Cables"}));
    assert_eq!(entry(a)["per_occurrence"], json!({"Label": "Shelf A"}));
    // The root has neither.
    assert_eq!(entry(ComponentUid::ROOT).get("variants"), None);
    assert_eq!(entry(ComponentUid::ROOT).get("per_occurrence"), None);
    // In other values the base is no variant of theirs.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": o3.to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    let components = query(&doc, json!({"query": "components"}));
    let variants = |uid: ComponentUid| {
        components["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == json!(uid))
            .and_then(|c| c.get("variants").cloned())
    };
    assert_eq!(variants(base), None, "{components}");
    assert_eq!(
        variants(a),
        Some(json!({"name": "Cable box 60", "components": [a, b]}))
    );
}

#[test]
fn an_occurrence_of_a_linked_design_moves_to_other_values_in_a_design_not_saved() {
    let dir = mitcad_model::testing::unique_temp_dir("options-not-saved");
    std::fs::write(dir.join("cable-box.mitcad"), cable_box()).unwrap();
    // A design never saved: it has no folder; the file is given by its
    // whole path and recorded from the folder given, as Insert Component
    // records it.
    let mut doc = shelf();
    let file = dir.join("cable-box.mitcad").to_string_lossy().into_owned();
    let folder = dir.to_string_lossy().into_owned();
    let insert_file = |doc: &mut Document<MockKernel>| {
        run(
            doc,
            json!({"cmd": "insert_component", "path": file, "base": folder,
                   "parameters": {"Width": "60 mm"}}),
        )
    };
    let first = insert_file(&mut doc);
    let second = insert_file(&mut doc);
    assert_eq!(second["reused"], true, "{second}");
    let boxes = component(&first);
    let path = |doc: &Document<MockKernel>, uid: ComponentUid| {
        doc.assembly()
            .component(uid)
            .and_then(|c| c.link.as_ref())
            .map(|l| l.path.clone())
    };
    assert_eq!(path(&doc, boxes).as_deref(), Some("cable-box.mitcad"));
    // The second occurrence in other values: a component of its own, read
    // from where the insert read the file.
    let moved = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": occurrence(&second).to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    assert_eq!(moved["reused"], false, "{moved}");
    let wide = component(&moved);
    assert_ne!(wide, boxes);
    assert_eq!(placed(&doc, occurrence(&second)), wide);
    assert_eq!(path(&doc, wide).as_deref(), Some("cable-box.mitcad"));
    // A label of its own: a variant, from the same file.
    let labelled = run(
        &mut doc,
        json!({"cmd": "set_occurrence_parameters", "occurrence": occurrence(&first).to_string(),
               "parameters": {"Label": "'Shelf A'"}}),
    );
    assert_eq!(labelled["name"], "cable-box (Shelf A)", "{labelled}");
    assert_eq!(
        path(&doc, component(&labelled)).as_deref(),
        Some("cable-box.mitcad")
    );
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_mount_frame_is_where_the_source_puts_it_in_the_new_values() {
    let mut doc = shelf();
    let inserted = insert(&mut doc, json!({"Width": "60 mm"}));
    let other = insert(&mut doc, json!({"Width": "60 mm"}));
    // The frame `top` of an occurrence: its cells and where it is.
    let top = |doc: &Document<MockKernel>, occurrence: &Value| -> Value {
        let listed = query(
            doc,
            json!({"query": "mount_frames", "occurrence": occurrence}),
        );
        listed["frames"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == "top")
            .cloned()
            .unwrap_or_else(|| panic!("no frame top in {listed}"))
    };
    let at = |frame: &Value, axis: usize| frame["frame"]["origin"][axis].clone();
    let frame = top(&doc, &inserted["occurrence"]);
    assert_eq!(frame["cells"], json!([3, 1]), "{frame}");
    assert!(near(&at(&frame, 2), 30.0), "{frame}");
    assert!(near(&frame["frame"]["z_axis"][2], 1.0), "{frame}");
    // The whole component at 100 mm: the source puts its top 50 mm up.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": component(&inserted).to_string(),
               "parameters": {"Width": "100 mm"}}),
    );
    for occurrence in [&inserted["occurrence"], &other["occurrence"]] {
        let frame = top(&doc, occurrence);
        assert_eq!(frame["cells"], json!([5, 1]), "{frame}");
        assert!(near(&at(&frame, 0), 0.0), "{frame}");
        assert!(near(&at(&frame, 1), 0.0), "{frame}");
        assert!(near(&at(&frame, 2), 50.0), "{frame}");
        assert!(near(&frame["frame"]["x_axis"][0], 1.0), "{frame}");
    }
    // One occurrence moved to 80 mm: its new component's frame is 40 mm up,
    // the other's stays.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": other["occurrence"],
               "parameters": {"Width": "80 mm"}}),
    );
    let moved = top(&doc, &other["occurrence"]);
    assert_eq!(moved["cells"], json!([4, 1]), "{moved}");
    assert!(near(&at(&moved, 2), 40.0), "{moved}");
    assert!(near(&at(&top(&doc, &inserted["occurrence"]), 2), 50.0));
    // Undo puts it back.
    run(&mut doc, json!({"cmd": "undo"}));
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(near(&at(&top(&doc, &inserted["occurrence"]), 2), 30.0));
}

/// Another occurrence of a component the design has (mitcad#2691) is the
/// first of an empty subassembly as any insert is (mitcad#5831): grounded
/// there as its base by `ground_first`, the first one in the root grounded
/// as it was, a later one in the subassembly free.
#[test]
fn a_reused_component_is_grounded_as_the_first_of_an_empty_subassembly() {
    let mut doc = shelf();
    let insert_first = |doc: &mut Document<MockKernel>| {
        run(
            doc,
            json!({"cmd": "insert_component", "library": part(),
                   "parameters": {"Width": "80 mm"}, "ground_first": true}),
        )
    };
    let first = insert_first(&mut doc);
    assert_eq!(
        first["grounded"]["occurrence"], first["occurrence"],
        "{first}"
    );
    // An empty Rack, active.
    let rack = run(&mut doc, json!({"cmd": "create_component", "name": "Rack"}));
    let rack: ComponentUid = rack["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.active_component(), rack);
    let again = insert_first(&mut doc);
    assert_eq!(again["reused"], true, "{again}");
    assert_eq!(component(&again), component(&first));
    assert_eq!(
        doc.assembly()
            .occurrence(occurrence(&again))
            .unwrap()
            .parent,
        rack
    );
    assert_eq!(
        again["grounded"]["occurrence"], again["occurrence"],
        "{again}"
    );
    assert!(
        doc.assembly()
            .occurrence(occurrence(&first))
            .unwrap()
            .grounded
    );
    // Rack has one now: the next is free.
    let third = insert_first(&mut doc);
    assert!(third.get("grounded").is_none(), "{third}");
    assert!(
        !doc.assembly()
            .occurrence(occurrence(&third))
            .unwrap()
            .grounded
    );
}

/// A part inserted from the library with options is made by a derived part
/// of the timeline; placed again in the same values no feature says when,
/// and the timeline has an entry of it (mitcad#6671).
#[test]
fn a_reused_component_placed_again_has_a_timeline_entry() {
    let mut doc = shelf();
    let first = insert(&mut doc, json!({"Width": "80 mm"}));
    let timeline = query(&doc, json!({"query": "timeline"}));
    assert!(timeline.get("entries").is_none(), "{timeline}");
    let again = insert(&mut doc, json!({"Width": "80 mm"}));
    assert_eq!(component(&again), component(&first));
    let features = doc.features().count();
    let name = doc.assembly().occurrence_name(occurrence(&again));
    assert_eq!(
        query(&doc, json!({"query": "timeline"}))["entries"],
        json!([{"occurrence": occurrence(&again), "kind": "insert_from_library",
                "name": name, "component": component(&first), "parent": "C0",
                "position": features, "before_marker": true}])
    );
    // Undone with the placement.
    doc.undo().unwrap();
    let timeline = query(&doc, json!({"query": "timeline"}));
    assert!(timeline.get("entries").is_none(), "{timeline}");
}
