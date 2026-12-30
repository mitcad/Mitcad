// SPDX-License-Identifier: MIT
//! `simulation_mesh_body` with a `reference_mesh` (mitcad#7318): the agreed
//! study is solved on the stored mesh and the body is not meshed for it, and a
//! body that lies flat on no side of its box is refused in words, which the
//! tool that writes the reference folder keeps and goes on.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

/// A design with one block, and the query's answer for it with `mesh` as the
/// stored reference mesh.
fn solved_on(name: &str, mesh: &Value) -> Result<Value, String> {
    let mut doc = Document::new(MockKernel::default());
    let block = json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
        "corner": [0, 0], "length": 40, "width": 10, "height": 10, "operation": "new_body"}});
    doc.command(&block.to_string()).expect("a block");
    let folder = unique_temp_dir(name);
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("body.mesh.json");
    std::fs::write(&file, mesh.to_string()).expect("a mesh file");
    let query = json!({"query": "simulation_mesh_body", "mesh": {"max_size": 2.5},
                       "reference_mesh": file.to_str().expect("a path"),
                       "split_elements": 7_000});
    doc.query(&query.to_string())
        .map(|answer| serde_json::from_str(&answer).expect("JSON"))
        .map_err(|e| e.to_string())
}

/// The block as 8 x 4 x 4 boxes of six tets each.
fn bar() -> Value {
    let (nx, n) = (8, 4);
    let index = |i: usize, j: usize, k: usize| (k * (n + 1) + j) * (nx + 1) + i;
    let mut nodes = Vec::new();
    for k in 0..=n {
        for j in 0..=n {
            for i in 0..=nx {
                nodes.push(json!([i as f64 * 5.0, j as f64 * 2.5, k as f64 * 2.5]));
            }
        }
    }
    let mut tets = Vec::new();
    for k in 0..n {
        for j in 0..n {
            for i in 0..nx {
                let c = [
                    index(i, j, k),
                    index(i + 1, j, k),
                    index(i + 1, j + 1, k),
                    index(i, j + 1, k),
                    index(i, j, k + 1),
                    index(i + 1, j, k + 1),
                    index(i + 1, j + 1, k + 1),
                    index(i, j + 1, k + 1),
                ];
                for [a, b] in [[1, 2], [2, 3], [3, 7], [7, 4], [4, 5], [5, 1]] {
                    tets.push(json!([c[0], c[a], c[b], c[6]]));
                }
            }
        }
    }
    json!({"nodes": nodes, "tets": tets})
}

#[test]
fn the_study_is_solved_on_the_stored_mesh_alone() {
    let answer = solved_on("reference_mesh_7318", &bar()).expect("results");
    let results = &answer["reference_results"];
    assert_eq!(results["study"]["axis"], "x");
    assert_eq!(results["elements"], json!(8 * 4 * 4 * 6));
    // Its values are of the mesh split once (mitcad#7358).
    assert_eq!(results["splits"], 1);
    assert!(results["study"]["bed"].as_f64().expect("a number") > 0.0);
    assert!(results["max_displacement"].as_f64().expect("a number") > 0.0);
    assert!(!results["points"].as_array().expect("points").is_empty());
    // Nothing of a mesh of MitCad's own.
    for key in ["elements", "quality", "seconds"] {
        assert!(answer.get(key).is_none(), "{key}: {answer}");
    }
}

#[test]
fn a_body_that_lies_flat_on_no_side_is_refused_in_words() {
    // Eight tets about the middle of a double pyramid, which touches each side
    // of its box with a corner.
    let nodes = json!([
        [0, 0, 0],
        [5, 0, 0],
        [-5, 0, 0],
        [0, 5, 0],
        [0, -5, 0],
        [0, 0, 5],
        [0, 0, -5]
    ]);
    let mut tets = Vec::new();
    for x in [1, 2] {
        for y in [3, 4] {
            for z in [5, 6] {
                tets.push(json!([0, x, y, z]));
            }
        }
    }
    let why = solved_on(
        "reference_mesh_flat_7318",
        &json!({"nodes": nodes, "tets": tets}),
    )
    .expect_err("no side to hold");
    assert!(why.contains("flat on no side"), "{why}");
}

#[test]
fn a_mesh_too_large_to_split_is_refused_in_words() {
    let mesh = json!({"nodes": [[0, 0, 0], [5, 0, 0], [0, 5, 0], [0, 0, 5]],
                      "tets": vec![json!([0, 1, 2, 3]); 1000]});
    let why = solved_on("reference_mesh_large_7358", &mesh).expect_err("8 000 pieces");
    assert!(why.contains("too many to split (7000 at most)"), "{why}");
}
