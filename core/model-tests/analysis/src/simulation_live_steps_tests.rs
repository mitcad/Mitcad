// SPDX-License-Identifier: MIT
//! The load steps of a nonlinear study that is being solved, through the api
//! on the mock kernel (mitcad#6969): `simulation_results` and
//! `simulation_field` with `so_far` answer with the steps kept so far, say
//! how far the load is, and without it nothing changes; the final results
//! take their place. The queries run inside the solve's own progress calls,
//! so what is kept at each is known.

use std::cell::Cell;

use mitcad_fea::{Control, LoopProgress};
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 10 mm steel cube pulled past its yield in four load steps.
fn pulled() -> Document<MockKernel> {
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
        json!({"cmd": "create_material", "id": "shop_steel", "name": "Shop steel", "density": 7.85,
               "class": "metal", "properties": {"youngs_modulus": 210000, "poissons_ratio": 0.3,
                                                "yield_strength": 235}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "shop_steel"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Pull", "kind": "nonlinear", "bodies": ["F1.b0"],
               "supports": [{"name": "X", "faces": ["F1:side3"], "type": "frictionless"},
                            {"name": "Y", "faces": ["F1:side0"], "type": "frictionless"},
                            {"name": "Z", "faces": ["F1:bottom"], "type": "frictionless"},
                            {"name": "Grip", "faces": ["F1:side1"], "type": "displacement", "x": 0.1}],
               "mesh": {"max_size": 6},
               "nonlinear": {"large_displacements": false, "steps": 4,
                             "plastic": [{"body": "F1.b0", "tangent_modulus": 2100}]}}),
    );
    doc
}

fn results(doc: &Document<MockKernel>, so_far: bool) -> Value {
    query(
        doc,
        json!({"query": "simulation_results", "study": "Pull", "so_far": so_far}),
    )
}

fn close(value: &Value, right: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - right).abs() <= 1e-6)
}

#[test]
fn a_study_being_solved_answers_with_its_kept_steps() {
    let doc = pulled();
    // Not being solved: nothing so far, as without asking.
    assert_eq!(results(&doc, true), results(&doc, false));
    let seen = Cell::new(0);
    let look = |progress: LoopProgress| {
        let LoopProgress::Load(at) = progress else {
            return;
        };
        let kept = at.step - 1;
        // Who does not ask for the steps so far sees an unsolved study.
        assert_eq!(results(&doc, false)["solved"], json!(false));
        let answer = results(&doc, true);
        if kept == 0 {
            assert_eq!(answer["solved"], json!(false));
            return;
        }
        if kept == seen.get() {
            return;
        }
        seen.set(kept);
        let load = 0.25 * kept as f64;
        assert_eq!(answer["solved"], json!(true));
        assert_eq!(answer["current"], json!(true));
        assert_eq!(answer["so_far"], json!({"steps": kept, "load": load}));
        assert_eq!(answer["nonlinear"]["completed"], json!(false));
        assert_eq!(answer["nonlinear"]["stopped"], Value::Null);
        assert_eq!(answer["cases"].as_array().map(Vec::len), Some(kept));
        assert_eq!(
            answer["nonlinear"]["steps"][kept - 1]["factor"],
            json!(load)
        );
        // The last kept step unless another one is asked for.
        let last = query(
            &doc,
            json!({"query": "simulation_field", "study": "Pull",
                   "quantity": "displacement_x", "so_far": true}),
        );
        assert_eq!(last["load_case"], json!(format!("Step {kept}")));
        assert_eq!(
            last["so_far"],
            json!({"steps": kept, "load": load, "shown": load})
        );
        assert!(close(&last["max"], 0.1 * load), "{}", last["max"]);
        let first = query(
            &doc,
            json!({"query": "simulation_field", "study": "Pull", "load_case": "Step 1",
                   "quantity": "displacement_x", "so_far": true}),
        );
        assert!(close(&first["max"], 0.025), "{}", first["max"]);
        assert_eq!(
            first["so_far"],
            json!({"steps": kept, "load": load, "shown": 0.25})
        );
    };
    doc.solve_simulation_study("Pull", None, &Control::none().with_loops(&look))
        .expect("solves");
    assert_eq!(seen.get(), 3);
    // Solved: the whole load, and no word of a part of it.
    let done = results(&doc, true);
    assert_eq!(done, results(&doc, false));
    assert_eq!(done["so_far"], Value::Null);
    assert_eq!(done["nonlinear"]["completed"], json!(true));
    assert_eq!(done["cases"].as_array().map(Vec::len), Some(4));
    let field = query(
        &doc,
        json!({"query": "simulation_field", "study": "Pull", "quantity": "displacement_x",
               "so_far": true}),
    );
    assert_eq!(field["load_case"], json!("Step 4"));
    assert_eq!(field["so_far"], Value::Null);
}
