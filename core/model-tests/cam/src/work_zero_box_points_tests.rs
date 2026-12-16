// SPDX-License-Identifier: MIT
//! Work zero on a point of the stock's box or of the model's own (no
//! margins): any corner, edge middle or face middle; the Setup panel shows
//! them as dots on the box (2026-12-12, a customer job).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use super::{command, query, router};

/// A 40 x 30 x 10 box, its stock 5 mm round it and 2 mm over it.
fn plate(origin: Value) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 5, "top": 2, "bottom": 0},
                "wcs": {"origin": origin}}},
        ]),
    );
    doc
}

fn origin(doc: &Document<MockKernel>) -> [f64; 3] {
    let work = &query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"];
    std::array::from_fn(|k| {
        work["origin"][k]
            .as_f64()
            .unwrap_or_else(|| panic!("{work}"))
    })
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

#[test]
fn a_model_box_point_is_on_the_part_whatever_the_margins() {
    let doc = plate(json!({"kind": "model", "corner": "top_front_left"}));
    assert!(near(origin(&doc), [0.0, 0.0, 10.0]), "{:?}", origin(&doc));
    let work = &query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"];
    assert_eq!(work["model_min"], json!([0.0, 0.0, -10.0]), "{work}");
    let doc = plate(json!({"kind": "stock", "corner": "top_front_left"}));
    assert!(near(origin(&doc), [-5.0, -5.0, 12.0]), "{:?}", origin(&doc));
}

#[test]
fn edge_and_face_middles_of_either_box() {
    let doc = plate(json!({"kind": "stock", "corner": "middle_front"}));
    assert!(near(origin(&doc), [20.0, -5.0, 6.0]), "{:?}", origin(&doc));
    let doc = plate(json!({"kind": "model", "corner": "bottom_back_right"}));
    assert!(near(origin(&doc), [40.0, 30.0, 0.0]), "{:?}", origin(&doc));
    let doc = plate(json!({"kind": "model", "corner": "top_left"}));
    assert!(near(origin(&doc), [0.0, 15.0, 10.0]), "{:?}", origin(&doc));
}
