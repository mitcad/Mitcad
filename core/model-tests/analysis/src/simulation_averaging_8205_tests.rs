// SPDX-License-Identifier: MIT
//! Averaged and unaveraged stresses of one solve, and the reading of an
//! element's nodes under the pointer (mitcad#8205), on the mock kernel, whose
//! box is meshed and solved for real.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn numbers(value: &Value) -> Vec<f64> {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"))
}

/// A bar bent by two load cases, the second half the first. Its picture is
/// made averaged, unaveraged and averaged again: the results stay the ones
/// solved, the range, the marks, the probe and the section are of the values
/// shown, and what is read of each triangle's element is what its corners have.
#[test]
fn one_solve_is_shown_averaged_and_by_element() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().box_edge_curves.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": 10, "height": 10, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0"],
               "supports": [{"name": "Wall", "faces": ["F1:side3"], "type": "fixed"}],
               "loads": [{"name": "Tip", "faces": ["F1:side1"], "type": "force",
                          "force": [0, 0, -100]}],
               "load_cases": [{"name": "Full", "loads": [["Tip", 1.0]]},
                              {"name": "Half", "loads": [["Tip", 0.5]]}],
               "mesh": {"max_size": 5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    let field = |quantity: &str, averaging: &str, more: Value| {
        let mut ask = json!({"query": "simulation_field", "study": "S", "load_case": "Half",
                             "quantity": quantity, "averaging": averaging, "scale": 50,
                             "elements": true, "mesh_edges": true,
                             "probes": [{"name": "P1", "at": [3, 5, 9]}]});
        for (key, value) in more.as_object().unwrap() {
            ask[key] = value.clone();
        }
        query(&doc, ask)
    };
    let averaged = field("von_mises", "averaged", json!({}));
    let raw = field("von_mises", "unaveraged", json!({}));
    assert_eq!(averaged, field("von_mises", "averaged", json!({})));
    assert_eq!(averaged["results"], raw["results"]);
    assert_eq!(
        (&averaged["current"], &raw["current"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(raw["averaging"], json!("unaveraged"));
    assert_eq!(
        averaged["triangles"].as_array().unwrap().len(),
        raw["triangles"].as_array().unwrap().len()
    );
    assert_ne!(raw["max"], averaged["max"]);
    assert_ne!(averaged["probes"][0]["value"], raw["probes"][0]["value"]);
    // A displacement is the node's alone.
    let moved = field("displacement", "averaged", json!({}));
    assert_eq!(moved, field("displacement", "unaveraged", json!({})));

    let cut = json!({"section": {"normal": [1, 0, 0], "share": 0.3}});
    let section = field("von_mises", "unaveraged", cut);
    for (shown, averaging) in [
        (&averaged, "averaged"),
        (&raw, "unaveraged"),
        (&section, "unaveraged"),
    ] {
        let (points, values) = (numbers(&shown["points"]), numbers(&shown["values"]));
        let place = |v: usize| [points[3 * v], points[3 * v + 1], points[3 * v + 2]];
        let triangles: Vec<usize> = serde_json::from_value(shown["triangles"].clone()).unwrap();
        let owners: Vec<i64> = serde_json::from_value(shown["elements"].clone()).unwrap();
        assert_eq!(triangles.len(), 3 * owners.len());
        // The marks are where the values are.
        let highest = triangles
            .iter()
            .copied()
            .max_by(|a, b| values[*a].total_cmp(&values[*b]));
        assert_eq!(values[highest.unwrap()], shown["max"].as_f64().unwrap());
        let mut met = 0;
        for (corners, owner) in triangles.chunks(3).zip(owners).step_by(37) {
            let read = query(
                &doc,
                json!({"query": "simulation_element", "study": "S", "load_case": "Half",
                       "quantity": "von_mises", "averaging": averaging, "scale": 50,
                       "element": owner, "results": shown["results"]}),
            );
            let (drawn, at) = (numbers(&read["drawn"]), numbers(&read["at"]));
            let (stress, movement) = (numbers(&read["von_mises"]), numbers(&read["displacement"]));
            assert_eq!(read["von_mises"], read["values"]);
            assert!(numbers(&read["equivalent_strain"]).iter().all(|e| *e > 0.0));
            for k in 0..10 {
                let by: f64 = (0..3)
                    .map(|c| (drawn[3 * k + c] - at[3 * k + c]).powi(2))
                    .sum();
                // The number is the real one, whatever the picture's scale.
                assert!((by.sqrt() - 50.0 * movement[k]).abs() < 1e-9);
                for corner in corners {
                    let same = (0..3).all(|c| (drawn[3 * k + c] - place(*corner)[c]).abs() < 1e-9);
                    if same {
                        met += 1;
                        assert!((stress[k] - values[*corner]).abs() < 1e-9 * stress[k].max(1.0));
                    }
                }
            }
        }
        assert!(met > 0, "no corner is a node");
    }
    // The other load case's are twice these.
    let read = |case: &str| {
        let ask =
            json!({"query": "simulation_element", "study": "S", "load_case": case, "element": 0});
        numbers(&query(&doc, ask)["von_mises"])
    };
    for (full, half) in read("Full").into_iter().zip(read("Half")) {
        assert!((full - 2.0 * half).abs() < 1e-6 * full.max(1.0));
    }
    let refused = |ask: Value| doc.query(&ask.to_string()).unwrap_err().to_string();
    let factor = json!({"query": "simulation_field", "study": "S", "quantity": "temperature",
                        "averaging": "unaveraged"});
    assert!(refused(factor).contains("nothing unaveraged"));
    let others = json!({"query": "simulation_element", "study": "S", "element": 0, "results": "x"});
    assert!(refused(others).contains("others now"));
}
