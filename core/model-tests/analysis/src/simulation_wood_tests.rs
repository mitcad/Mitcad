// SPDX-License-Identifier: MIT
//! A study with a body of wood through the api on the mock kernel: Check, the
//! results, the solve's answer and the report say that wood is calculated as
//! stiff across its grain as along it; a study of another material, of heat
//! alone or of a beam along its grain says nothing. The mock kernel's
//! triangles of a box are the box's, so the solve is real.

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// What Check says besides problems.
fn notes(doc: &Document<MockKernel>, study: &str) -> Vec<String> {
    let answer = query(doc, json!({"query": "simulation_check", "study": study}));
    serde_json::from_value(answer["notes"].clone()).unwrap()
}

/// A block of a built-in material, 10 mm wide, long and high, held by its
/// bottom and pressed on its top in the static study S.
fn block(material: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
               "corner": [0, 0], "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": material}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0"],
               "supports": [{"name": "Floor", "faces": ["F1:bottom"], "type": "fixed"}],
               "loads": [{"name": "Press", "faces": ["F1:top"], "type": "force", "force": [0, 0, -100]}],
               "mesh": {"max_size": 5}}),
    );
    doc
}

/// The handbook's ratios across the grain (oak across the growth rings,
/// birch along them), as `core/model/src/simulation/wood.rs` tests them.
const SOFTER: &str = "across the grain it is 6 to 20 times softer";

#[test]
fn a_study_of_wood_says_that_it_is_as_stiff_across_its_grain() {
    let mut doc = block("wood_oak");
    let name = query(&doc, json!({"query": "simulation_studies"}))[0]["body_names"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let said = notes(&doc, "S");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(&name), "{said:?}");
    assert!(said[0].contains(SOFTER), "{said:?}");
    // It is no problem: the study solves, and its numbers come with it.
    let answer = query(&doc, json!({"query": "simulation_check", "study": "S"}));
    assert_eq!(answer["ready"], json!(true), "{answer}");
    let solved = command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    assert_eq!(solved["material_notes"], json!(said));
    let results = query(&doc, json!({"query": "simulation_results", "study": "S"}));
    assert_eq!(results["material_notes"], json!(said));
    let report = query(&doc, json!({"query": "simulation_report", "study": "S"})).to_string();
    let (note, table) = (report.find(SOFTER), report.find("Largest displacement"));
    assert!(note.is_some() && note < table, "{note:?} {table:?}");

    // Heated, it also expands as along its grain.
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Warm", "kind": "thermal_stress",
               "bodies": ["F1.b0"], "temperatures": {"uniform": 60}}),
    );
    let said = notes(&doc, "Warm");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].contains("expands 10 to 18 times more"), "{said:?}");
}

#[test]
fn a_study_without_the_assumption_says_nothing() {
    let steel = block("steel");
    assert!(notes(&steel, "S").is_empty());

    let mut wood = block("wood_oak");
    // Heat alone reads no stiffness.
    command(
        &mut wood,
        json!({"cmd": "add_simulation_study", "name": "Heat", "kind": "thermal", "bodies": ["F1.b0"]}),
    );
    assert!(notes(&wood, "Heat").is_empty());
    // A beam bends along its grain.
    command(
        &mut wood,
        json!({"cmd": "edit_simulation_study", "name": "S",
               "idealisations": [{"body": "F1.b0", "as": "beam"}]}),
    );
    assert!(notes(&wood, "S").is_empty());
    // A study's own material counts, not the body's.
    command(
        &mut wood,
        json!({"cmd": "edit_simulation_study", "name": "S", "idealisations": [],
               "materials": [{"body": "F1.b0", "material": "steel"}]}),
    );
    assert!(notes(&wood, "S").is_empty());
}
