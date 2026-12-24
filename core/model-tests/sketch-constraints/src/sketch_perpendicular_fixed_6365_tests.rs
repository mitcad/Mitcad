// SPDX-License-Identifier: MIT
//! Perpendicular of a horizontal line and a fixed one parallel to it
//! (mitcad#6365), with the mock kernel: refused for the Horizontal alone,
//! which the refusal names, so that Replace can swap it out; without it the
//! line turns about its middle and keeps its length.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn perpendicular(a: &str, b: &str) -> String {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1",
           "constraint": {"type": "perpendicular", "a": a, "b": b}})
    .to_string()
}

fn at(doc: &Document<MockKernel>, point: &str) -> [f64; 2] {
    let s: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let entity = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == point)
        .unwrap_or_else(|| panic!("no {point} in {s}"));
    [0, 1].map(|i| entity["at"][i].as_f64().unwrap())
}

#[test]
fn the_horizontal_is_named_and_without_it_the_line_turns() {
    for (a, b) in [("c6", "c3"), ("c3", "c6")] {
        let mut d = Document::new(MockKernel::default());
        d.command(
            &json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
                "entities": [
                    {"id": "p1", "type": "point", "at": [0, 40], "fixed": true},
                    {"id": "p2", "type": "point", "at": [60, 40], "fixed": true},
                    {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                    {"id": "p4", "type": "point", "at": [10, 12]},
                    {"id": "p5", "type": "point", "at": [24, 12]},
                    {"id": "c6", "type": "line", "start": "p4", "end": "p5"}],
                "constraints": [{"id": "k7", "type": "horizontal", "line": "c6"}]}})
            .to_string(),
        )
        .unwrap();
        let error = d.command(&perpendicular(a, b)).unwrap_err().to_string();
        assert!(error.contains("[conflicts: k7]"), "{error}");
        assert_eq!(at(&d, "p4"), [10.0, 12.0]);

        d.command(&json!({"cmd": "sketch.remove", "sketch": "F1", "items": ["k7"]}).to_string())
            .unwrap();
        d.command(&perpendicular(a, b)).unwrap();
        for (point, expected) in [("p4", [17.0, 5.0]), ("p5", [17.0, 19.0])] {
            let p = at(&d, point);
            assert!(
                (p[0] - expected[0]).hypot(p[1] - expected[1]) < 1e-6,
                "{point} at {p:?}"
            );
        }
    }
}
