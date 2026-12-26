// SPDX-License-Identifier: MIT
//! Adaptive Clearing's Predrill Positions on the mock kernel: the
//! 60 x 40 block of the rest machining's tests, its 36 x 24 pocket cleared
//! with a 5 mm tool that goes down in a drilled hole.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The block 60 x 40 x 10 with a pocket 36 x 24 (F3) and a slot 25 x 8
/// (F4), a router with 10 mm (1) and 5 mm (2) flat end mills, one setup.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 8], "width": 36, "height": 24},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [30, 16], "width": 25, "height": 8},
        ]),
    );
    let tool = |number: u32, diameter: f64| {
        json!({"number": number, "name": format!("{diameter} mm flat end mill"), "shape": {"kind": "flat"},
               "diameter": diameter, "flute_length": 20, "length": 40,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [tool(1, 10.0), tool(2, 5.0)]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// An Adaptive Clearing of the pocket (F3), 8 mm deep in two levels, by a
/// helix unless it is drilled.
fn adaptive(positions: Value) -> Value {
    json!({"kind": {"type": "adaptive", "max_engagement": 80}, "tool": 2,
           "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
           "entry": {"kind": "helix", "angle": "3 deg"},
           "depths": {"bottom": -8, "step_down": 4}, "predrill_positions": positions})
}

fn at(p: [f64; 2]) -> Value {
    json!({"kind": "point", "at": {"point": [p[0], p[1], 10.0]}})
}

/// The operation as generated, and where its feeds go down below `z`.
#[allow(clippy::type_complexity)]
fn made(doc: &mut Document<MockKernel>, z: f64) -> (Value, Vec<([f64; 3], [f64; 3])>) {
    let op = command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["operations"][0]
        .clone();
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let to = |m: &Value| -> [f64; 3] { serde_json::from_value(m["to"].clone()).unwrap() };
    let down = paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .windows(2)
        .map(|w| (to(&w[0]), to(&w[1])))
        .filter(|(a, b)| a[2] > z - 1e-9 && b[2] < z - 1e-9)
        .collect();
    (op, down)
}

#[test]
fn the_pocket_is_entered_in_the_drilled_hole() {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": adaptive(json!([at([12.0, 15.0]), at([50.0, 35.0])]))}),
    );
    let work = query(&doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone();
    let origin: [f64; 3] = serde_json::from_value(work["origin"].clone()).unwrap();
    let hole = [12.0 - origin[0], 15.0 - origin[1]];
    for z in [0.0, -4.0] {
        let (op, down) = made(&mut doc, z);
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        let (from, to) = down[0];
        assert!(
            (0..2).all(|i| (from[i] - hole[i]).abs() < 1e-6 && (to[i] - hole[i]).abs() < 1e-6),
            "{from:?} to {to:?}, the hole at {hole:?}"
        );
        // The other one is in no area: said, once, the position its place,
        // on the stock's top (mitcad#6648).
        let notes = op["notes"].to_string();
        let unused: Vec<FeatureError> = op["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| FeatureError::from_text(n.as_str().unwrap()))
            .filter(|n| n.message.contains("is not used"))
            .collect();
        assert_eq!(unused.len(), 1, "{notes}");
        assert_eq!(
            unused[0].message,
            "A predrill position is not used: it is outside the areas."
        );
        assert_eq!(
            unused[0].agent_text(),
            format!(
                "The predrill position at X{} Y{} is not used: it is outside the areas.",
                50.0 - origin[0],
                35.0 - origin[1]
            )
        );
        let [NoticePlace::Point { at }] = unused[0].places.as_slice() else {
            panic!("{:?}", unused[0].places);
        };
        assert!(
            (at[0] - 50.0).abs() < 1e-6
                && (at[1] - 35.0).abs() < 1e-6
                && (at[2] - 10.0).abs() < 1e-6,
            "{at:?}"
        );
        // No drilling comes before: the hole the used one needs is told.
        // Where it is: the note's place, its X and Y only in the detail for
        // agents and the log (mitcad#6644).
        let told: Vec<FeatureError> = op["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| FeatureError::from_text(n.as_str().unwrap()))
            .filter(|n| n.message.contains("goes straight down"))
            .collect();
        assert_eq!(told.len(), 1, "{notes}");
        assert_eq!(
            told[0].message,
            "The tool goes straight down at a predrill position: drill a hole there first, at least 5 mm wide and down to Z-8 mm."
        );
        assert_eq!(
            told[0].agent_text(),
            format!(
                "The tool goes straight down at X{} Y{}: drill a hole there first, at least 5 mm wide and down to Z-8.",
                hole[0], hole[1]
            )
        );
        let [NoticePlace::Point { at }] = told[0].places.as_slice() else {
            panic!("{:?}", told[0].places);
        };
        assert!(
            (at[0] - 12.0).abs() < 1e-6
                && (at[1] - 15.0).abs() < 1e-6
                && (at[2] - (origin[2] - 8.0)).abs() < 1e-6,
            "{at:?}"
        );
    }
    let cut = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(cut["rapid_cuts"], json!([]));

    // Kept through a save, and left out of the file when there are none.
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    let id =
        query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"predrill_positions": []}}),
    );
    assert!(!doc.to_json().contains("predrill_positions"));
    // By the helix again.
    let (op, down) = made(&mut doc, 0.0);
    assert!(!op["notes"].to_string().contains("drill a hole"), "{op}");
    let first = down[0].1;
    assert!(
        (first[0] - hole[0]).hypot(first[1] - hole[1]) > 5.0,
        "{first:?}"
    );
}

#[test]
fn predrill_positions_are_points_of_an_adaptive_clearing() {
    let mut doc = block();
    let mut refused = |operation: Value| {
        let add = json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation});
        doc.command(&add.to_string()).unwrap_err().to_string()
    };
    let region = json!([{"kind": "region", "sketch": "F3", "region": R}]);
    assert!(refused(adaptive(region)).contains("A predrill position is a point"));
    let mut pocket = adaptive(json!([at([12.0, 15.0])]));
    pocket["kind"] = json!({"type": "pocket"});
    assert!(refused(pocket).contains("Predrill Positions are for Adaptive Clearing."));
}

/// A sketch point that the parameter `px` moves along X, picked.
fn moving(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!([
            {"cmd": "add_parameter", "name": "px", "expression": "12 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_point", "sketch": "F5", "at": ["px", 15]},
        ]),
    );
    let sketch = query(doc, json!({"query": "sketch", "uid": "F5"}));
    // (The sketch's own origin is a point too.)
    let point = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "point" && e["at"] == json!([12.0, 15.0]))
        .unwrap_or_else(|| panic!("{sketch}"));
    json!({"kind": "point", "at": {"sketch": "F5", "point": point["id"]}})
}

fn state(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["state"].clone()
}

#[test]
fn a_moved_predrill_position_needs_generating_again() {
    let mut doc = block();
    let point = moving(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": adaptive(json!([point]))}),
    );
    let (_, before) = made(&mut doc, 0.0);
    assert_eq!(state(&doc), json!("up_to_date"));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "px", "value": 20}),
    );
    assert_eq!(state(&doc), json!("out_of_date"));
    let (_, after) = made(&mut doc, 0.0);
    assert!(
        (after[0].1[0] - before[0].1[0] - 8.0).abs() < 1e-6,
        "{:?}, then {:?}",
        before[0],
        after[0]
    );
}
