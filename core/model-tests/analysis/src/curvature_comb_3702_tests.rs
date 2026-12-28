// SPDX-License-Identifier: MIT
//! The `curvature_comb` query's `undefined` of mitcad#3702 on the mock
//! kernel: Measure's Smallest radius of curvature reads each comb's
//! `tightest`, `straight` and `undefined`. A curve that stands still (two
//! control points at one place) has undefined curvature; a bent or a
//! straight spline has not.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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
