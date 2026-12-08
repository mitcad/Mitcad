// SPDX-License-Identifier: MIT
//! The `curvature_comb` query's `undefined` of mitcad#3702 on the mock
//! kernel: Measure's Smallest radius of curvature reads each comb's
//! `tightest`, `straight` and `undefined`. A curve that stands still (two
//! control points at one place) has undefined curvature; a bent or a
//! straight spline has not; and a 2D sketch's fitted spline and a 3D
//! sketch's spline are combed with it as Measure asks (two teeth).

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

fn spline(control: Value, degree: u64, knots: Value) -> Value {
    json!({"geometry": {"degree": degree, "control": control, "knots": knots}})
}

#[test]
fn a_spline_that_stands_still_has_undefined_curvature() {
    let doc = Document::new(MockKernel::default());
    let answer = query(
        &doc,
        json!({"query": "curvature_comb", "teeth": 2, "items": [
            // Its first two control points at one place: still at its start.
            spline(json!([[0, 0], [0, 0], [10, 10], [20, 0]]), 3,
                   json!([0, 0, 0, 0, 1, 1, 1, 1])),
            // An S: bent all along.
            spline(json!([[0, 0], [10, 10], [20, -10], [30, 0]]), 3,
                   json!([0, 0, 0, 0, 1, 1, 1, 1])),
            // Straight: its control points on a line.
            spline(json!([[0, 0], [10, 10], [20, 20], [30, 30]]), 3,
                   json!([0, 0, 0, 0, 1, 1, 1, 1])),
        ]}),
    );
    let combs = answer["combs"].as_array().unwrap();
    assert_eq!(combs.len(), 3, "{answer}");
    assert_eq!(combs[0]["undefined"], json!(true), "{answer}");
    assert_eq!(combs[1]["undefined"], json!(false), "{answer}");
    assert_eq!(combs[1]["straight"], json!(false), "{answer}");
    assert!(combs[1]["tightest"]["radius"].as_f64().unwrap() > 0.0);
    assert_eq!(combs[2]["undefined"], json!(false), "{answer}");
    assert_eq!(combs[2]["straight"], json!(true), "{answer}");
    assert!(combs[2]["tightest"].is_null(), "{answer}");
}

#[test]
fn sketch_splines_of_2d_and_3d_sketches_are_defined() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let fitted = command(
        &mut doc,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 8], [20, 0], [30, 6]]}),
    );
    // Its points come first among what it made: the curve is the c… one.
    let fitted = fitted["made"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let spatial = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_spline", "sketch": "F2", "degree": 3,
               "points": [[0, 40, 0], [10, 50, 5], [20, 40, 15], [30, 50, 5]]}),
    );
    let spatial = spatial["made"][0].as_str().unwrap().to_owned();
    let answer = query(
        &doc,
        json!({"query": "curvature_comb", "teeth": 2, "items": [
            {"sketch": "F1", "curve": fitted},
            {"sketch": "F2", "curve": spatial},
        ]}),
    );
    for comb in answer["combs"].as_array().unwrap() {
        assert!(comb.get("error").is_none(), "{answer}");
        assert_eq!(comb["undefined"], json!(false), "{comb}");
        assert_eq!(comb["straight"], json!(false), "{comb}");
        let tightest = &comb["tightest"];
        assert!(tightest["radius"].as_f64().unwrap() > 0.0, "{comb}");
        assert_eq!(tightest["point"].as_array().unwrap().len(), 3, "{comb}");
    }
}
