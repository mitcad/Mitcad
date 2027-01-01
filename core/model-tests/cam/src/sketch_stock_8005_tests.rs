// SPDX-License-Identifier: MIT
//! A fixed-size stock in a mill setup without bodies (mitcad#8005): a
//! 100 mm circle in a sketch, the stock 110 x 110 x 20 on it, a Contour, a
//! Pocket and an engraving generated, posted and simulated to their typed
//! Bottom.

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

/// The circle about (30, -20) in the sketch F1, a router with a 6 mm end
/// mill (1) and a V-bit (2), and a setup with `stock`: the circle's curve.
fn design(stock: Value) -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [30, -20], "diameter": 100}),
    )["curves"][0]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 40,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                {"number": 2, "name": "V-bit", "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                 "diameter": 6, "flute_length": 6, "length": 40,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": stock}}),
    );
    (doc, circle)
}

fn setup(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0].clone()
}

/// The stock's box in the design's coordinates; its work axes are the
/// design's.
fn stock_box(doc: &Document<MockKernel>) -> [[f64; 3]; 2] {
    let setup = setup(doc);
    assert!(setup.get("error").is_none(), "{setup}");
    let work = &setup["work"];
    ["stock_min", "stock_max"].map(|end| {
        std::array::from_fn(|k| {
            let at = work["origin"][k].as_f64().unwrap() + work[end][k].as_f64().unwrap();
            (at * 1e6).round() / 1e6
        })
    })
}

#[test]
fn a_circle_alone_is_machined_from_a_fixed_size_stock() {
    let (mut doc, circle) = design(json!({"kind": "fixed", "x": 110, "y": 110, "z": 20}));
    // Without picks: about the design's origin, its top there.
    assert_eq!(stock_box(&doc), [[-55.0, -55.0, -20.0], [55.0, 55.0, 0.0]]);
    // About a picked work zero, its top there.
    let mut zero_at = |origin: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"wcs": {"origin": origin}}}),
        );
        stock_box(&doc)
    };
    assert_eq!(
        zero_at(json!({"kind": "point", "at": {"point": [10, 10, 5]}})),
        [[-45.0, -45.0, -15.0], [65.0, 65.0, 5.0]]
    );
    zero_at(json!({"kind": "stock"}));
    let operations = [
        (json!({"type": "contour", "side": "outside"}), 1, -5.0),
        (json!({"type": "pocket"}), 1, -3.0),
        (json!({"type": "contour", "side": "on"}), 2, -0.5),
    ];
    for (kind, tool, bottom) in &operations {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": kind, "tool": tool,
                "inputs": [{"kind": "curves", "sketch": "F1", "curves": [circle]}],
                "depths": {"bottom": bottom}}}),
        );
    }
    // With picks: the circle in its middle, the sketch on its top.
    assert_eq!(stock_box(&doc), [[-25.0, -75.0, -20.0], [85.0, 35.0, 0.0]]);
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let made = generated["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(made.len(), 3);
    for op in made {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    for (op, (_, _, bottom)) in paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .zip(&operations)
    {
        let lowest = op["toolpath"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["to"][2].as_f64().unwrap())
            .fold(f64::INFINITY, f64::min);
        assert!((lowest - bottom).abs() < 1e-6, "{lowest}, not {bottom}");
    }
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap_or_else(|| panic!("{post}"));
    assert!(text.contains("Z-5"), "{text}");
    let simulated = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(simulated["rapid_cuts"], json!([]), "{simulated}");
    let lowest = simulated["lowest"].as_f64().unwrap();
    assert!((lowest + 5.0).abs() < 1e-3, "{lowest}");

    // Moved by its offsets, the sketch 1 mm under its top.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock":
            {"kind": "fixed", "x": 110, "y": 110, "z": 20, "top": 1, "x_offset": 2, "y_offset": -3}}}),
    );
    assert_eq!(stock_box(&doc), [[-23.0, -78.0, -19.0], [87.0, 32.0, 1.0]]);
}

#[test]
fn a_stock_around_no_bodies_says_to_choose_fixed_size() {
    let (doc, _) = design(json!({"kind": "around_bodies"}));
    assert_eq!(
        setup(&doc)["error"],
        json!(
            "The setup has no bodies to machine: choose Fixed size stock to machine sketch curves alone."
        )
    );
    // A fixed size of nothing is still refused.
    let (doc, _) = design(json!({"kind": "fixed", "x": 110, "y": 0, "z": 20}));
    assert_eq!(
        setup(&doc)["error"],
        json!("The stock's size must be more than zero.")
    );
}
