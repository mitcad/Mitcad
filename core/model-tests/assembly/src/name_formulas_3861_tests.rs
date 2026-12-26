// SPDX-License-Identifier: MIT
//! Component and body names given by text formulas (mitcad#3861) on the
//! mock kernel: Rename's formula with a design parameter and a text
//! function names a component and a body; the names follow parameter
//! edits, configuration switches, undo and redo, save and reopen, and the
//! occurrences' labels follow their component; an invalid, blank or taken
//! result is refused on entry, and one that comes later keeps the last
//! name with the reason; a literal rename takes the formula off.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_api::script_export::export_script;

const PLATE: ComponentUid = ComponentUid(1);

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

/// A 10 x 10 x 5 block (Sketch and Extrude) in the active component.
fn small_block(doc: &mut Document<MockKernel>) -> BodyUid {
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

/// The `components` query's row of a component.
fn component_row(doc: &Document<MockKernel>, uid: ComponentUid) -> Value {
    query(doc, json!({"query": "components"}))["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid.to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("no component {uid}"))
}

/// The `bodies` query's row of a body.
fn body_row(doc: &Document<MockKernel>, uid: BodyUid) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == json!(uid.to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("no body {uid}"))
}

/// Width (600 mm) and Wood ('Oak'), and the component Plate with one body.
fn design() -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "value": 600}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Wood", "expression": "'Oak'"}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    let body = small_block(&mut doc);
    (doc, body)
}

/// The reporter's case: the component and its body named by formulas.
fn named_by_formulas() -> (Document<MockKernel>, BodyUid) {
    let (mut doc, body) = design();
    let reply = command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Plate",
               "formula": "'Panel ' & Width"}),
    );
    assert_eq!(reply["name"], "Panel 600 mm");
    // Only a literal rename names the default-named body with it
    // (mitcad#291).
    assert_eq!(reply["renamed_body"], Value::Null);
    assert_eq!(doc.body_name(body), "Body1");
    let reply = command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "formula": "concat(Wood; ' top')"}),
    );
    assert_eq!(reply["name"], "Oak top");
    (doc, body)
}

#[test]
fn a_component_and_a_body_follow_their_formulas() {
    let (mut doc, body) = named_by_formulas();
    assert_eq!(doc.assembly().name(PLATE), "Panel 600 mm");
    assert_eq!(doc.body_name(body), "Oak top");
    // The Browser's rows: the names and the formulas Rename offers.
    let row = component_row(&doc, PLATE);
    assert_eq!(row["name"], "Panel 600 mm");
    assert_eq!(
        row["name_formula"],
        json!({"formula": "'Panel ' & Width", "problem": null})
    );
    let row = body_row(&doc, body);
    assert_eq!(row["name"], "Oak top");
    assert_eq!(
        row["name_formula"],
        json!({"formula": "concat(Wood; ' top')", "problem": null})
    );
    // The occurrence's label: the evaluated name with its number.
    let occurrence = doc.assembly().occurrences_of(PLATE).next().unwrap().uid;
    assert_eq!(doc.assembly().occurrence_name(occurrence), "Panel 600 mm:1");

    // A parameter edit renames in its own undo step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "value": 450}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.assembly().name(PLATE), "Panel 450 mm");
    assert_eq!(doc.assembly().occurrence_name(occurrence), "Panel 450 mm:1");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wood", "expression": "'Ash'"}),
    );
    assert_eq!(doc.body_name(body), "Ash top");
    // The same objects: the body is the component's, by the same uids.
    assert!(
        doc.instances()
            .iter()
            .any(|i| i.body == body && i.component == PLATE)
    );

    // Undo and redo restore names and formulas together.
    doc.undo().unwrap();
    assert_eq!(doc.body_name(body), "Oak top");
    doc.undo().unwrap();
    assert_eq!(doc.assembly().name(PLATE), "Panel 600 mm");
    doc.undo().unwrap();
    assert_eq!(doc.body_name(body), "Body1");
    assert_eq!(body_row(&doc, body).get("name_formula"), None);
    doc.redo().unwrap();
    assert_eq!(
        body_row(&doc, body)["name_formula"]["formula"],
        "concat(Wood; ' top')"
    );
    doc.redo().unwrap();
    doc.redo().unwrap();
    assert_eq!(doc.assembly().name(PLATE), "Panel 450 mm");
    assert_eq!(doc.body_name(body), "Ash top");

    // Saved and reopened: the names and the formulas, which go on
    // following.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["name_formulas"],
        json!({"components": {"C1": "'Panel ' & Width"},
               "bodies": {body.to_string(): "concat(Wood; ' top')"}})
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(loaded.assembly().name(PLATE), "Panel 450 mm");
    assert_eq!(loaded.body_name(body), "Ash top");
    assert_eq!(
        component_row(&loaded, PLATE)["name_formula"]["formula"],
        "'Panel ' & Width"
    );
    command(
        &mut loaded,
        json!({"cmd": "set_parameter", "name": "Width", "value": 300}),
    );
    assert_eq!(loaded.assembly().name(PLATE), "Panel 300 mm");

    // A design without formulas saves none.
    let (plain, _) = design();
    let file: Value = serde_json::from_str(&plain.to_json()).unwrap();
    assert_eq!(file.get("name_formulas"), None);
}

#[test]
fn a_configuration_switch_renames() {
    let (mut doc, body) = named_by_formulas();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Wood"],
            "rows": [{"name": "Small", "values": {"Width": "300 mm", "Wood": "'Elm'"}},
                     {"name": "Large", "values": {"Width": "900 mm", "Wood": "'Ash'"}}]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "apply_configuration", "name": "Large"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Panel 900 mm");
    assert_eq!(doc.body_name(body), "Ash top");
    command(
        &mut doc,
        json!({"cmd": "apply_configuration", "name": "Small"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Panel 300 mm");
    assert_eq!(doc.body_name(body), "Elm top");
    doc.undo().unwrap();
    assert_eq!(doc.assembly().name(PLATE), "Panel 900 mm");
    assert_eq!(doc.body_name(body), "Ash top");
}

#[test]
fn an_invalid_blank_or_taken_result_is_refused_on_entry() {
    let (mut doc, body) = design();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame"}),
    );
    let other = small_block(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": other, "name": "Oak top"}),
    );
    let depth = doc.undo_depth();
    let rename = |formula: &str| {
        json!({"cmd": "rename_component", "component": "Plate",
                                        "formula": formula})
    };
    // Taken, cannot be evaluated (an unknown name, a number, a syntax
    // error), blank.
    assert!(refused(&mut doc, rename("'Fra' & 'me'")).contains("another component already has"),);
    assert!(refused(&mut doc, rename("Depth & 'x'")).contains("cannot be evaluated"));
    assert!(refused(&mut doc, rename("Width")).contains("cannot be evaluated"));
    assert!(refused(&mut doc, rename("'Panel' &")).contains("cannot be evaluated"));
    assert!(refused(&mut doc, rename("'  '")).contains("empty name"));
    assert!(refused(&mut doc, rename("")).contains("formula is empty"));
    // A name and a formula at once.
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "rename_component", "component": "Plate", "name": "Lid",
                   "formula": "'Lid'"})
        )
        .contains("not both")
    );
    // Nothing of it was done.
    assert_eq!(doc.assembly().name(PLATE), "Plate");
    assert_eq!(component_row(&doc, PLATE).get("name_formula"), None);
    assert_eq!(doc.undo_depth(), depth);
    // A body's name is unique in its component only: Frame's body has the
    // name, so Plate's body may take it.
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "formula": "Wood & ' top'"}),
    );
    assert_eq!(doc.body_name(body), "Oak top");
    let second = {
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C1"}),
        );
        small_block(&mut doc)
    };
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "rename_body", "uid": second, "formula": "Wood & ' top'"})
        )
        .contains("another body of the component")
    );
    assert_eq!(body_row(&doc, second).get("name_formula"), None);
}

#[test]
fn a_later_problem_keeps_the_last_name_and_says_why() {
    let (mut doc, _) = design();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "create_component", "name": "Ash"}));
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Plate",
               "formula": "concat(Wood)"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Oak");

    // The name the formula gives now is another component's: Plate keeps
    // its name, and Rename says why.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wood", "expression": "'Ash'"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Oak");
    assert_eq!(
        component_row(&doc, PLATE)["name_formula"]["problem"],
        "another component already has the name the formula gives"
    );
    // A blank one, the same.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wood", "expression": "' '"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Oak");
    assert_eq!(
        component_row(&doc, PLATE)["name_formula"]["problem"],
        "the name's formula gives an empty name"
    );
    // Then one it may have again.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wood", "expression": "'Elm'"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Elm");
    assert_eq!(
        component_row(&doc, PLATE)["name_formula"]["problem"],
        Value::Null
    );

    // A parameter renamed: the formula follows.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Wood", "new_name": "Timber"}),
    );
    assert_eq!(
        component_row(&doc, PLATE)["name_formula"]["formula"],
        "concat(Timber)"
    );
    // The parameter is not deleted under the formula (mitcad#6697).
    let message = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "Timber"}),
    );
    assert!(
        message.ends_with("parameter Timber is used by the name of the component Elm"),
        "{message}"
    );

    // A value the formula cannot be worked out with: the name stays, and
    // Rename says why.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Count", "expression": "2", "unit": ""}),
    );
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "Elm",
               "formula": "Timber & ' ' & 6 / Count"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Elm 3");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Count", "expression": "0"}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Elm 3");
    let problem = component_row(&doc, PLATE)["name_formula"]["problem"].clone();
    assert!(
        problem
            .as_str()
            .is_some_and(|p| p.contains("cannot be evaluated")),
        "{problem}"
    );
}

#[test]
fn a_literal_rename_takes_the_formula_off() {
    let (mut doc, body) = named_by_formulas();
    // The same name typed over the formula's: literal from then on.
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "C1", "name": "Panel 600 mm"}),
    );
    assert_eq!(component_row(&doc, PLATE).get("name_formula"), None);
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "name": "Lid"}),
    );
    assert_eq!(body_row(&doc, body).get("name_formula"), None);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "value": 450}),
    );
    assert_eq!(doc.assembly().name(PLATE), "Panel 600 mm");
    assert_eq!(doc.body_name(body), "Lid");
}

#[test]
fn a_script_export_names_by_the_formulas() {
    let (doc, body) = named_by_formulas();
    let script = export_script(&doc, None).unwrap().script;
    assert!(
        script.contains(&json!({"cmd": "rename_component", "component": "C1",
                                    "formula": "'Panel ' & Width"}))
    );
    assert!(
        script.contains(&json!({"cmd": "rename_body", "uid": body.to_string(),
                                    "formula": "concat(Wood; ' top')"}))
    );
}
