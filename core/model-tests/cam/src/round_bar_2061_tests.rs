// SPDX-License-Identifier: MIT
//! A round bar as a mill's stock (GitHub #2061) through the JSON api on the
//! mock kernel's box (40 x 30 x 10): the stock's box round the bar, lying and
//! upright, the refusals with the sizes the bodies need, the file, and the
//! simulation from the bar.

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

/// The block on a mill with a facing tool, its setup with `stock`.
fn part(stock: Value) -> Document<MockKernel> {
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
                    "diameter": 10, "flute_length": 25, "length": 40,
                    "cutting": {"spindle_rpm": 3000, "feed": 600, "plunge_feed": 200}}]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "stock": stock}},
        ]),
    )
    .unwrap();
    doc
}

fn work(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone()
}

fn size(work: &Value) -> [f64; 3] {
    [0, 1, 2]
        .map(|k| work["stock_max"][k].as_f64().unwrap() - work["stock_min"][k].as_f64().unwrap())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_round_bar_is_the_stock_its_box_round_it_and_the_simulation_starts_from_it() {
    // Lying along X (Axis left out): 40 long and 34 across holds the
    // 30 x 10 across it, 12 under its top.
    let doc = part(json!({"kind": "round", "diameter": 34, "length": 50, "top": 12}));
    let w = work(&doc);
    assert!(w.get("error").is_none(), "{w}");
    let [x, y, z] = size(&w);
    assert!(near(x, 50.0) && near(y, 34.0) && near(z, 34.0), "{w}");
    assert_eq!(w["stock_bar"]["axis"], "x", "{w}");
    let at =
        |key: &str, k: usize| w[key][k].as_f64().unwrap() - w["stock_min"][k].as_f64().unwrap();
    // The block in the bar's middle along and across, its top 12 down.
    assert!(
        near(at("model_min", 0), 5.0) && near(at("model_min", 1), 2.0),
        "{w}"
    );
    assert!(near(at("model_max", 2), 34.0 - 12.0), "{w}");

    // Upright, and kept by the file as it is.
    let mut doc =
        part(json!({"kind": "round", "diameter": 60, "length": 12, "axis": "z", "top": 1}));
    let [x, y, z] = size(&work(&doc));
    assert!(near(x, 60.0) && near(y, 60.0) && near(z, 12.0));
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    let kept = query(&reopened, json!({"query": "cam_setups"}))["setups"][0]["stock"].clone();
    assert_eq!(kept["kind"], "round", "{kept}");
    assert_eq!(kept["axis"], "z", "{kept}");

    // The simulation's stock: the bar at every node in its circle, nothing
    // in the corners of its box.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1,
               "operation": {"kind": {"type": "facing"}, "tool": 1}}),
    )
    .unwrap();
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    let runs: Vec<i64> = serde_json::from_value(sim["initial"].clone()).unwrap();
    let bottom = (sim["grid"]["bottom"].as_f64().unwrap() * 1000.0).round() as i64;
    let full: i64 = runs
        .chunks(2)
        .filter(|run| run[0] > bottom)
        .map(|run| run[1])
        .sum();
    assert_eq!(runs[0], bottom, "the first corner is empty");
    // The grid spans the bar's box: its nodes within 30 mm of the middle.
    let grid = &sim["grid"];
    let (nx, ny) = (grid["nx"].as_i64().unwrap(), grid["ny"].as_i64().unwrap());
    let step = [0, 1].map(|k| grid["step"][k].as_f64().unwrap());
    let from_middle = |i: i64, n: i64, step: f64| (i as f64 - (n - 1) as f64 / 2.0) * step;
    let inside = (0..nx * ny)
        .filter(|k| {
            let x = from_middle(k % nx, nx, step[0]);
            let y = from_middle(k / nx, ny, step[1]);
            x.hypot(y) < 30.0 + 1e-6
        })
        .count() as i64;
    assert!(inside > nx * ny / 2, "{grid}");
    assert_eq!(full, inside, "{grid}");
}

#[test]
fn a_round_bar_the_bodies_do_not_fit_in_is_refused_with_what_they_need() {
    // The smallest bar that New Setup proposes along each axis holds it: the
    // block's corners are on the upright one's circle.
    for stock in [
        json!({"kind": "round", "diameter": 31.63, "length": 40, "axis": "x", "top": 10.815}),
        json!({"kind": "round", "diameter": 41.24, "length": 30, "axis": "y", "top": 15.62}),
        json!({"kind": "round", "diameter": 50, "length": 10, "axis": "z"}),
    ] {
        let w = work(&part(stock.clone()));
        assert!(w.get("error").is_none(), "{stock}: {w}");
    }
    for (stock, needs) in [
        // Upright round 40 x 30: 50 across; and 10 high with 1 over it.
        (
            json!({"diameter": 45, "length": 12, "axis": "z"}),
            "it needs a Diameter of at least 50 mm.",
        ),
        (
            json!({"diameter": 45, "length": 10, "axis": "z", "top": 1}),
            "it needs a Diameter of at least 50 mm and a Length of at least 11 mm.",
        ),
        // Lying along Y round 40 x 10.
        (
            json!({"diameter": 50, "length": 29, "axis": "y", "top": 20}),
            "it needs a Length of at least 30 mm.",
        ),
        // Wide enough, but the block's edges are over its round side.
        (
            json!({"diameter": 50, "length": 30, "axis": "y"}),
            "it needs a Top Offset of at least 10 mm.",
        ),
        (
            json!({"diameter": 50, "length": 30, "axis": "y", "top": 31}),
            "it needs a Top Offset of at most 30 mm.",
        ),
        (
            json!({"diameter": 50, "length": 30, "top": -1}),
            "The stock's Top Offset must be 0 or more",
        ),
    ] {
        let mut round = stock.clone();
        round["kind"] = json!("round");
        let text = work(&part(round)).to_string();
        assert!(text.contains(needs), "{stock}: {text}");
    }
}
