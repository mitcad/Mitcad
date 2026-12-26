// SPDX-License-Identifier: MIT
//! A fixed-size box as the stock (idea I6a): its bought size along the work
//! axes, the bodies' box centred across and its top the Top Offset under
//! the stock's top; refused in words when the bodies do not fit. On the
//! mock kernel's box (40 x 30 x 10).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn part() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-600, -400, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 8000, "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [{"number": 1, "name": "10 mm", "shape": {"kind": "flat"},
                    "diameter": 10, "flute_length": 25, "length": 40}]}}},
        ]),
    )
    .unwrap();
    doc
}

fn work(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone()
}

#[test]
fn a_fixed_box_holds_the_bodies_centred_with_their_top_under_its_top() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill",
               "stock": {"kind": "fixed", "x": 50, "y": 40, "z": 12, "top": 1}}}),
    )
    .unwrap();
    let w = work(&doc);
    assert!(w.get("error").is_none(), "{w}");
    // Across: the 40 x 30 box centred in 50 x 40; up: the stock's top 1 mm
    // over the part's, 12 deep.
    let size = |k: usize| w["stock_max"][k].as_f64().unwrap() - w["stock_min"][k].as_f64().unwrap();
    assert!(
        (size(0) - 50.0).abs() < 1e-6 && (size(1) - 40.0).abs() < 1e-6,
        "{w}"
    );
    assert!((size(2) - 12.0).abs() < 1e-6, "{w}");
    let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-6;
    assert!(
        near(&w["model_min"][0], 5.0) && near(&w["model_min"][1], 5.0),
        "{w}"
    );
    let top = w["stock_max"][2].as_f64().unwrap();
    assert!(near(&w["bodies_top"], top - 1.0), "{w}");
}

#[test]
fn a_fixed_box_too_small_is_refused_in_words() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill",
               "stock": {"kind": "fixed", "x": 38, "y": 40, "z": 10.5, "top": 1}}}),
    )
    .unwrap();
    let text = work(&doc).to_string();
    assert!(
        text.contains("do not fit in the 38 x 40 x 10.5 stock: it needs at least X 40, Z 11"),
        "{text}"
    );
    // A negative Top Offset: the bodies would stand out of the top.
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill",
               "stock": {"kind": "fixed", "x": 50, "y": 40, "z": 12, "top": -1}}}),
    )
    .unwrap();
    assert!(
        work(&doc)
            .to_string()
            .contains("Top Offset must be 0 or more")
    );
}

#[test]
fn a_fixed_box_moves_by_its_x_and_y_offset() {
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill",
               "stock": {"kind": "fixed", "x": 50, "y": 40, "z": 12, "top": 1,
                         "x_offset": 3, "y_offset": -2}}}),
    )
    .unwrap();
    // Centred the part would start 5 in from the stock's corner on X and
    // Y; the stock moved +3 on X and -2 on Y leaves it 2 and 7 in.
    let w = work(&doc);
    assert!(w.get("error").is_none(), "{w}");
    let near = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-6;
    assert!(
        near(&w["model_min"][0], 2.0) && near(&w["model_min"][1], 7.0),
        "{w}"
    );
    // Moved so far the part sticks out: refused in words.
    let mut doc = part();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill",
               "stock": {"kind": "fixed", "x": 50, "y": 40, "z": 12, "top": 1, "x_offset": 8}}}),
    )
    .unwrap();
    let text = work(&doc).to_string();
    assert!(text.contains("sticking out of it: X by 3"), "{text}");
}
