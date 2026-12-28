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

/// Near a Poisson's ratio of 0.5 the stress components are not reliable, and
/// Check says so (mitcad#6634).
#[test]
fn a_study_of_a_nearly_incompressible_material_says_so() {
    let mut doc = block("steel");
    for (id, ratio, said) in [("firm", 0.44, 0), ("soft", 0.48, 1)] {
        command(
            &mut doc,
            json!({"cmd": "create_material", "id": id, "name": id, "density": 1.1,
                   "class": "plastic",
                   "properties": {"youngs_modulus": 500, "poissons_ratio": ratio}}),
        );
        command(
            &mut doc,
            json!({"cmd": "edit_simulation_study", "name": "S",
                   "materials": [{"body": "F1.b0", "material": id}]}),
        );
        let notes = notes(&doc, "S");
        let found = notes.iter().filter(|n| n.contains("Poisson's ratio"));
        assert_eq!(found.count(), said, "{notes:?}");
    }
}

/// What a study's supports and conditions leave out is said with its numbers
/// and in the report before them, not in Check alone (mitcad#6634): the modes
/// a frictionless support hides, the heat that faces send each other.
#[test]
fn the_results_say_what_the_supports_and_conditions_leave_out() {
    let mut doc = block("steel");
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Sway", "kind": "modal", "bodies": ["F1.b0"],
               "supports": [{"name": "Foot", "faces": ["F1:bottom"], "type": "fixed"},
                            {"name": "Middle", "faces": ["F1:side0"], "type": "frictionless"}],
               "eigen": {"modes": 1}, "mesh": {"max_size": 5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Glow", "kind": "thermal", "bodies": ["F1.b0"],
               "thermal": [{"name": "Hot", "faces": ["F1:bottom"], "type": "temperature",
                            "temperature": 100},
                           {"name": "Sides", "faces": ["F1:top"], "type": "radiation",
                            "emissivity": 0.9, "ambient": 20}],
               "mesh": {"max_size": 5}}),
    );
    for (study, said) in [
        ("S", None),
        (
            "Sway",
            Some("modes that move across a frictionless support"),
        ),
        (
            "Glow",
            Some("each face radiates as if it saw only the surroundings"),
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "solve_simulation_study", "name": study, "gpu": false}),
        );
        let results = query(&doc, json!({"query": "simulation_results", "study": study}));
        let notes = results["method_notes"].as_array().expect("an array");
        assert_eq!(
            notes.len(),
            usize::from(said.is_some()),
            "{study}: {notes:?}"
        );
        if let Some(said) = said {
            assert!(notes[0].as_str().unwrap().starts_with(said), "{notes:?}");
            let report = query(&doc, json!({"query": "simulation_report", "study": study}));
            assert!(report.to_string().contains(said), "{study}");
        }
    }
}
