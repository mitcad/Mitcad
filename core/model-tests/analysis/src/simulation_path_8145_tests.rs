// SPDX-License-Identifier: MIT
//! A result along a path (mitcad#8145, `simulation_path_curve`) of studies
//! with results on their bodies' mesh, on the mock kernel: its triangles and
//! edges of a box are the box's, so the solves are real.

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

/// Blocks 10 mm wide and high along X, each from a place on it to another.
fn blocks(ends: &[[f64; 2]]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().box_edge_curves.set(true);
    for [from, to] in ends {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [from, 0], "length": to - from, "width": 10, "height": 10,
                   "operation": "new_body"}}),
        );
    }
    doc
}

/// A curve of the study S with `parts` of the query.
fn curve(doc: &Document<MockKernel>, path: Value, parts: Value) -> Value {
    let mut ask = json!({"query": "simulation_path_curve", "study": "S", "path": path});
    for (key, value) in parts.as_object().unwrap() {
        ask[key] = value.clone();
    }
    query(doc, ask)
}

fn numbers(value: &Value) -> Vec<Option<f64>> {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"))
}

/// A bar held at one end and loaded down at the other: along its top edge the
/// stress is that of bending and the displacement has its sign, each what a
/// probe reads at the same place, for each load case; a path that leaves the
/// bar ends there.
#[test]
fn a_path_along_a_loaded_bar_reads_what_its_probes_read() {
    let mut doc = blocks(&[[0.0, 40.0]]);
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
    let edge = json!([{"body": "F1.b0", "edge": "E{F1:side0|F1:top}"}]);
    assert_eq!(curve(&doc, edge.clone(), json!({}))["solved"], json!(false));
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    // M c / I at half the length: 100 N · 20 mm · 5 mm / (10⁴ / 12) mm⁴.
    for (case, bending) in [("Full", 12.0), ("Half", 6.0)] {
        for (quantity, unit) in [("stress_xx", "MPa"), ("displacement_z", "mm")] {
            let parts = json!({"quantity": quantity, "load_case": case, "scale": 100});
            let read = curve(&doc, edge.clone(), parts);
            assert_eq!(read["unit"], json!(unit));
            assert_eq!(read["load_case"], json!(case));
            assert!((read["length"].as_f64().unwrap() - 40.0).abs() < 1e-9);
            let values = numbers(&read["values"]);
            let (points, drawn) = (numbers(&read["points"]), numbers(&read["drawn"]));
            let half = values.len() / 2;
            let value = values[half].unwrap();
            if quantity == "stress_xx" {
                assert!((value / bending - 1.0).abs() < 0.1, "{case}: {value}");
            } else {
                assert!(value < 0.0, "{case}: {value}");
                // On the shape as the view draws it.
                let lower = drawn[3 * half + 2].unwrap() - points[3 * half + 2].unwrap();
                assert!((lower - 100.0 * value).abs() < 1e-9, "{lower}, {value}");
            }
            let places = [half / 2, half, half + half / 2];
            let probes: Vec<Value> = places
                .iter()
                .map(|i| json!({"name": format!("P{i}"), "at": points[3 * i..3 * i + 3]}))
                .collect();
            let field = query(
                &doc,
                json!({"query": "simulation_field", "study": "S", "quantity": quantity,
                       "load_case": case, "probes": probes}),
            );
            for (k, i) in places.into_iter().enumerate() {
                let probe = field["probes"][k]["value"].as_f64().unwrap();
                let along = values[i].unwrap();
                assert!((along - probe).abs() < 1e-9 * probe.abs().max(1.0), "{i}");
            }
        }
    }
    // Along the bottom from the middle of the bar to 20 mm past its end.
    let out = json!([{"geometry": {"start": [20, 5], "end": [60, 5]}}]);
    let read = curve(&doc, out, json!({"quantity": "von_mises"}));
    let values = numbers(&read["values"]);
    let at = |share: f64| values[(share * (values.len() - 1) as f64) as usize];
    assert!(at(0.25).is_some() && at(0.45).is_some());
    assert_eq!((at(0.55), at(1.0)), (None, None));
    assert!(read["max"].as_f64().unwrap() > 0.0);
}

/// The edge where two bodies touch reads the body it was picked on: one is
/// pressed, the other stands beside it untouched.
#[test]
fn an_edge_between_two_bodies_reads_its_own() {
    let mut doc = blocks(&[[0.0, 10.0], [10.0, 20.0]]);
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0", "F2.b0"],
               "auto_contacts": false,
               "supports": [{"name": "Floor", "faces": ["F1:bottom", "F2:bottom"], "type": "fixed"}],
               "loads": [{"name": "Press", "faces": ["F1:top"], "type": "force",
                          "force": [0, 0, -1000]}],
               "mesh": {"max_size": 5}}),
    );
    command(
        &mut doc,
        json!({"cmd": "solve_simulation_study", "name": "S", "gpu": false}),
    );
    let largest = |body: &str, edge: &str| {
        let path = json!([{"body": body, "edge": edge}]);
        let read = curve(&doc, path, json!({"quantity": "displacement"}));
        assert!(numbers(&read["values"]).iter().all(Option::is_some));
        read["max"].as_f64().unwrap()
    };
    let pressed = largest("F1.b0", "E{F1:side1|F1:top}");
    let beside = largest("F2.b0", "E{F2:side3|F2:top}");
    assert!(
        pressed > 1e-5 && beside < 1e-3 * pressed,
        "{pressed}, {beside}"
    );
}

/// A study that solves nothing in its bodies has no path, and says so.
#[test]
fn a_study_without_values_in_its_bodies_has_no_path() {
    let mut doc = blocks(&[[0.0, 10.0]]);
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "kind": "cooling", "bodies": ["F1.b0"],
               "cooling": {"ambient": 30, "heat": [{"body": "F1.b0", "power": 2.0}]}}),
    );
    let ask = json!({"query": "simulation_path_curve", "study": "S", "path": []});
    let said = match doc.query(&ask.to_string()) {
        Ok(answer) => panic!("not refused: {answer}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(said, "S has no results along a path");
}
