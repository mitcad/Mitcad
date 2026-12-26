// SPDX-License-Identifier: MIT
//! B1: a drilling goes from hole to hole along the retract height where
//! the stock (as before any cut, at every copy of its pattern) and the
//! fixtures leave room for the tool and its holder; up and over the rest.
//! A fixture added, moved or taken away makes the drilling out of date.
//! So does a parameter behind a spacing of the pattern (mitcad#6617).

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

/// An 80 x 30 x 10 plate (F1.b0) and a clamp across it 4 mm wide and 25
/// high at X `clamp` (F2.b0), not yet a fixture; a 5 mm drill 30 mm out
/// of a BT40-ER16-70, holes along Y15 at the X of `holes`, the stock the
/// plate's box.
fn plate(clamp: f64, holes: &[f64]) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    let inputs: Vec<Value> = holes
        .iter()
        .map(|x| json!({"kind": "point", "at": {"point": [x, 15, 10]}}))
        .collect();
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 80, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [clamp - 2.0, -10],
             "length": 4, "width": 50, "height": 25, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-800, -500, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 12000, "nose_diameter": 60, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 10000},
                "tools": {"tools": [{"number": 2, "shape": {"kind": "drill", "point_angle": 118},
                    "diameter": 5, "flute_length": 15, "length": 30, "holder": "BT40-ER16-70",
                    "cutting": {"spindle_rpm": 3000, "feed": 300, "plunge_feed": 150}}]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                "stock": {"kind": "around_bodies"}}},
            {"cmd": "cam_operation_add", "setup": 1,
             "operation": {"kind": {"type": "drill"}, "tool": 2, "inputs": inputs,
                           "depths": {"bottom": -5}}},
        ]),
    );
    doc
}

fn set(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
    );
}

/// For each move across in X or Y after the first, whether it goes along
/// the retract height (where the tool stands before its first feed down)
/// rather than higher.
fn hops(doc: &mut Document<MockKernel>) -> Vec<bool> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let moves = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{paths}"))
        .clone();
    let to = |m: &Value| -> [f64; 3] {
        let p = &m["to"];
        [0, 1, 2].map(|k| p[k].as_f64().unwrap())
    };
    let across: Vec<f64> = moves
        .windows(2)
        .filter_map(|w| {
            let (a, b) = (to(&w[0]), to(&w[1]));
            ((a[0] - b[0]).abs() > 1e-9 || (a[1] - b[1]).abs() > 1e-9).then_some(b[2])
        })
        .collect();
    let first_feed = moves
        .iter()
        .position(|m| m["kind"] == json!("line"))
        .unwrap();
    let retract = to(&moves[first_feed - 1])[2];
    across.iter().map(|z| (z - retract).abs() < 1e-9).collect()
}

fn state(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0]["state"].clone()
}

#[test]
fn hops_go_along_the_retract_height_and_over_a_fixture_in_the_way() {
    let mut doc = plate(40.0, &[10.0, 30.0, 50.0, 70.0]);
    // The clamp is not a fixture yet (nothing knows of it): all along.
    assert_eq!(hops(&mut doc), [true, true, true]);
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!text.contains("G98") && !text.contains("G81"), "{text}");
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    // A fixture now counts for the drilling: out of date, then over it.
    assert_eq!(state(&doc), json!("out_of_date"));
    assert_eq!(hops(&mut doc), [true, false, true]);
    assert_eq!(state(&doc), json!("up_to_date"));
    // With canned cycles: along, over, along can't be said by G98 and G99
    // the same way on every controller (docs/cam.md): the moves.
    set(&mut doc, json!({"post": {"canned_cycles": true}}));
    assert!(!post_text(&doc).contains("G81"));
    // Over a clamp first, then along: G98, then G99 from the hole before
    // the hops, up after G80 by its own line.
    let mut doc = plate(20.0, &[10.0, 30.0, 50.0, 70.0]);
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    assert_eq!(hops(&mut doc), [false, true, true]);
    set(&mut doc, json!({"post": {"canned_cycles": true}}));
    let text = post_text(&doc);
    let cycle: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.contains("G81"))
        .take(6)
        .collect();
    assert!(cycle[0].starts_with("G98 G81 X10 "), "{text}");
    assert!(cycle[1].starts_with("G99 X30 "), "{text}");
    assert!(cycle[2].starts_with("X50 "), "{text}");
    assert!(cycle[3].starts_with("X70 "), "{text}");
    assert_eq!(cycle[4], "G80", "{text}");
    assert!(cycle[5].starts_with("G0 Z"), "{text}");
}

fn post_text(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_hop_goes_over_a_fixture_another_copy_of_its_pattern_meets() {
    // Holes at X10 and X30, a copy 40 further on; the clamp between the
    // copy's holes (X58-62) is 18 mm off the first ones' way.
    let mut doc = plate(60.0, &[10.0, 30.0]);
    set(&mut doc, json!({"fixtures": ["F2.b0"]}));
    // The clamp's top is 13 mm over the retract height, under the holder
    // (30 mm up): only the drill comes down to it, 3.5 mm round with the
    // margin, and 18 mm clears that.
    assert_eq!(hops(&mut doc), [true]);
    let id =
        query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone();
    set(
        &mut doc,
        json!({"patterns": [{"operations": [id],
               "kind": {"type": "linear", "direction": [1, 0], "count": 2, "spacing": 40}}]}),
    );
    assert_eq!(hops(&mut doc), [false]);
}

#[test]
fn a_parameter_behind_a_pattern_s_spacings_makes_the_drilling_out_of_date() {
    // The same holes and clamp, the copy 100 further on (clear of the
    // clamp), then 40 (over it), by a parameter (mitcad#6617): along the
    // first direction, and along a grid's second.
    let mut kinds = [
        json!({"type": "linear", "direction": [1, 0], "count": 2, "spacing": "step"}),
        json!({"type": "grid", "direction": [0, 1], "count": 2, "spacing": 100,
               "direction2": [1, 0], "count2": 2, "spacing2": "step"}),
    ];
    for kind in &mut kinds {
        let mut doc = plate(60.0, &[10.0, 30.0]);
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "step", "value": 100}),
        );
        set(&mut doc, json!({"fixtures": ["F2.b0"]}));
        let id = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"]
            .clone();
        set(
            &mut doc,
            json!({"patterns": [{"operations": [id], "kind": kind}]}),
        );
        assert_eq!(hops(&mut doc), [true], "{kind}");
        assert_eq!(state(&doc), json!("up_to_date"), "{kind}");
        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "step", "value": 40}),
        );
        assert_eq!(state(&doc), json!("out_of_date"), "{kind}");
        assert_eq!(hops(&mut doc), [false], "{kind}");
        // The setup is named when the parameter is deleted, and a spacing
        // that means nothing is refused with the pattern's name.
        let refused = doc
            .command(&json!({"cmd": "delete_parameter", "name": "step"}).to_string())
            .unwrap_err()
            .to_string();
        assert!(refused.contains("the CAM setup Setup 1"), "{refused}");
        let last = if kind["type"] == json!("grid") {
            "spacing2"
        } else {
            "spacing"
        };
        kind[last] = json!("nothing");
        let refused = doc
            .command(
                &json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
                    "patterns": [{"name": "Row", "operations": [id], "kind": kind}]}})
                .to_string(),
            )
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("Row: ") && refused.contains("is not a value here"),
            "{refused}"
        );
    }
}
