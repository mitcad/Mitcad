// SPDX-License-Identifier: MIT
//! Results belong to the study that was solved, not to its name (mitcad#7414):
//! a finite element study made again under a deleted one's name, or copied,
//! has no results, field or mesh before its Solve, which may take those of the
//! same inputs from the results folder. The flow studies' are in
//! `airflow_study_tests`, a range's in `simulation_range_tests`. The mock
//! kernel's triangles of a box are the box's, so the solves are real.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::{DocumentApi, prepare_simulation_solve};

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

/// The block pushed down with a force (N); without a name it gets its type's.
fn pushed(force: f64) -> Value {
    json!({"cmd": "add_simulation_study", "bodies": ["F1.b0"], "mesh": {"max_size": 5},
           "supports": [{"name": "Floor", "faces": ["F1:bottom"], "type": "fixed"}],
           "loads": [{"name": "Push", "faces": ["F1:top"], "type": "force",
                      "force": [0, 0, -force]}]})
}

fn solve(name: &str, cache: &str) -> Value {
    json!({"cmd": "solve_simulation_study", "name": name, "gpu": false, "cache": cache})
}

/// Whether the study has results to show, and whether it has a mesh.
fn shown(doc: &Document<MockKernel>, study: &str, cache: &str) -> (Value, Value) {
    let results = query(
        doc,
        json!({"query": "simulation_results", "study": study, "cache": cache}),
    );
    let field = query(doc, json!({"query": "simulation_field", "study": study}));
    assert_eq!(field["solved"], results["solved"], "{study}");
    let mesh = query(
        doc,
        json!({"query": "simulation_mesh", "study": study, "brief": true}),
    );
    (results["solved"].clone(), mesh["meshed"].clone())
}

#[test]
fn a_study_made_again_or_copied_starts_without_results() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    let cache = unique_temp_dir("study-made-again").join("results");
    let cache = cache.to_string_lossy().into_owned();
    let (yes, no) = (json!(true), json!(false));
    let has = (yes.clone(), yes.clone());
    let none = (no.clone(), no.clone());
    let undo = json!({"cmd": "undo"});

    // Static1 meshed and solved, Other beside it.
    assert_eq!(command(&mut doc, pushed(100.0))["name"], json!("Static1"));
    command(
        &mut doc,
        json!({"cmd": "mesh_simulation_study", "name": "Static1"}),
    );
    command(&mut doc, solve("Static1", &cache));
    let mut other = pushed(150.0);
    other["name"] = json!("Other");
    command(&mut doc, other);
    command(&mut doc, solve("Other", &cache));
    assert_eq!(shown(&doc, "Static1", &cache), has);

    // A copy waits for its Solve.
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_simulation_study", "name": "Static1"}),
    );
    assert_eq!(copy["name"], json!("Static1 Copy"));
    assert_eq!(shown(&doc, "Static1 Copy", &cache), none);

    // The name taken again: by itself with the same inputs, whose results its
    // Solve finds in the folder, and typed with another force.
    let delete = json!({"cmd": "delete_simulation_study", "name": "Static1"});
    command(&mut doc, delete.clone());
    assert_eq!(command(&mut doc, pushed(100.0))["name"], json!("Static1"));
    assert_eq!(shown(&doc, "Static1", &cache), none);
    let canceled = json!({"cmd": "solve_simulation_study", "name": "Static1", "gpu": false});
    let canceled = prepare_simulation_solve(&doc, &canceled.to_string()).expect("a solve");
    canceled.cancel();
    assert!(canceled.run().is_err());
    assert_eq!(shown(&doc, "Static1", &cache), none);
    let solved = command(&mut doc, solve("Static1", &cache));
    assert_eq!(solved["from_cache"], yes);
    assert_eq!(shown(&doc, "Static1", &cache), has);
    command(&mut doc, delete);
    let mut typed = pushed(200.0);
    typed["name"] = json!("Static1");
    command(&mut doc, typed);
    assert_eq!(shown(&doc, "Static1", &cache), none);
    assert_eq!(shown(&doc, "Other", &cache), has);

    // The first one back, with its results; renamed, it keeps them.
    for _ in 0..4 {
        command(&mut doc, undo.clone());
    }
    assert_eq!(shown(&doc, "Static1", &cache), has);
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Static1", "new_name": "Bracket"}),
    );
    let renamed = query(
        &doc,
        json!({"query": "simulation_results", "study": "Bracket"}),
    );
    assert_eq!(renamed["solved"], yes);
    // Its old name is another study's now.
    command(&mut doc, pushed(100.0));
    assert_eq!(shown(&doc, "Static1", &cache), none);

    // Opened again it is a study of the file, and reads its results.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.kernel().box_faces.set(true);
    opened.kernel().box_face_outlines.set(true);
    opened.recompute();
    assert_eq!(shown(&opened, "Other", &cache).0, yes);
}
