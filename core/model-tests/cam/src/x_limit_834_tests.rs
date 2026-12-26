// SPDX-License-Identifier: MIT
//! A limit in X on Turn Roughing, Turn Finishing and Turn Facing through
//! the JSON api (GitHub mitcad/Mitcad#834), on the mock kernel: the block
//! 40 x 30 x 10 turned about the design's Z through its middle
//! (spun_limits_2629_tests.rs), 40 mm across in the section, from 44 mm
//! stock. `turning.limit_x` is a diameter: the finish and the roughing run
//! along it where the part goes past it, the roughing still a G71, and the
//! facing stops at it, short of the centre. The operations keep it through
//! a save and a reopen; a negative one and one that leaves facing nothing
//! are refused in words; the design is not changed.

use serde_json::{Value, json};

use mitcad_model::Document;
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

/// A lathe with a turning tool (1).
fn lathe() -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe",
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30}
        ]}
    })
}

/// The block on the lathe with `operations`, generated: the document, the
/// operations' ids and what the generation answered.
fn block(operations: &[Value]) -> (Document<MockKernel>, Vec<Value>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "post": {"canned_cycles": true},
            "lathe": {}
        }}),
    );
    let mut ids = Vec::new();
    for operation in operations {
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
        ids.push(added["operation"].clone());
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    (doc, ids, generated)
}

fn path(doc: &Document<MockKernel>, index: usize) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"][index]["turn_path"].clone()
}

/// Every point an operation's moves go to, `[x, z]` (x a radius), and
/// whether the move is a feed.
fn moves(doc: &Document<MockKernel>, index: usize) -> Vec<([f64; 2], bool)> {
    path(doc, index)["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                [m["to"][0].as_f64().unwrap(), m["to"][1].as_f64().unwrap()],
                m["kind"] == "line",
            )
        })
        .collect()
}

fn feeds(doc: &Document<MockKernel>, index: usize) -> Vec<[f64; 2]> {
    moves(doc, index)
        .into_iter()
        .filter_map(|(p, feed)| feed.then_some(p))
        .collect()
}

#[test]
fn an_x_limit_keeps_roughing_finishing_and_facing_off_it() {
    let (mut doc, ids, generated) = block(&[
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1,
               "turning": {"limit_x": 42}}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1,
               "turning": {"limit_x": 41}}),
        json!({"kind": {"type": "turn_face"}, "tool": 1, "turning": {"limit_x": 10}}),
    ]);
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    for op in ops {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    // The part (radius 20) goes past both limits: the roughing stays at
    // radius 21 and over, still a G71, the finish at 20.5, running along it.
    let rough = feeds(&doc, 0);
    assert!(rough.iter().all(|p| p[0] >= 21.0 - 1e-6), "{rough:?}");
    // Down to it but for its stock to leave (0.2 where none is given).
    assert!(
        rough.iter().any(|p| (p[0] - 21.2).abs() < 1e-6),
        "{rough:?}"
    );
    assert!(!path(&doc, 0)["cycle"].is_null(), "{}", path(&doc, 0));
    let finish = feeds(&doc, 1);
    assert!(finish.iter().all(|p| p[0] >= 20.5 - 1e-6), "{finish:?}");
    assert!(
        finish.iter().filter(|p| (p[0] - 20.5).abs() < 1e-6).count() >= 2,
        "{finish:?}"
    );
    // The facing stops at radius 5 and goes out along the face (the same
    // Z) before it comes away; no move goes inside the limit.
    let face = moves(&doc, 2);
    let lowest = face.iter().map(|(p, _)| p[0]).fold(f64::INFINITY, f64::min);
    assert!((lowest - 5.0).abs() < 1e-6, "{face:?}");
    for w in face.windows(2) {
        if (w[0].0[0] - 5.0).abs() < 1e-6 {
            assert!(w[1].1 && (w[1].0[1] - w[0].0[1]).abs() < 1e-9, "{w:?}");
            assert!(w[1].0[0] > 5.0 + 0.8 - 1e-9, "{w:?}");
        }
    }
    // The G-code: a G71 for the roughing.
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("G71"), "{text}");

    // Saved and reopened: the limits kept, the same toolpaths.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let saved_ops = &file["cam"]["setups"][0]["operations"];
    for (i, d) in [(0, 42.0), (1, 41.0), (2, 10.0)] {
        assert_eq!(
            saved_ops[i]["turning"]["limit_x"].as_f64(),
            Some(d),
            "{}",
            saved_ops[i]
        );
    }
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    command(&mut reopened, json!({"cmd": "cam_generate", "setup": 1}));
    for i in 0..3 {
        assert_eq!(moves(&reopened, i), moves(&doc, i), "operation {i}");
    }

    // Outside the stock (44 across) for the facing, negative for the
    // finish: refused in words.
    for (id, limit) in [(&ids[2], 60.0), (&ids[1], -2.0)] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {
                "turning": {"limit_x": limit}}}),
        );
    }
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let refused = &generated["setups"][0]["operations"];
    assert_eq!(refused[2]["state"], json!("failed"), "{}", refused[2]);
    assert_eq!(
        refused[2]["error"],
        json!("The X limit is at or outside the stock's diameter: facing has nothing to cut.")
    );
    assert_eq!(refused[1]["state"], json!("failed"), "{}", refused[1]);
    assert_eq!(
        refused[1]["error"],
        json!("The X limit must not be negative.")
    );
}

/// Without a limit nothing changes, and nothing is written: an operation
/// without `limit_x` is saved without it.
#[test]
fn without_an_x_limit_nothing_is_written() {
    let (doc, _, generated) = block(&[
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
    ]);
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    // The finish down to the part (radius 20), the facing past the centre.
    assert!(feeds(&doc, 0).iter().any(|p| (p[0] - 20.0).abs() < 1e-6));
    assert!(feeds(&doc, 1).iter().any(|p| p[0] < 0.0));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for op in file["cam"]["setups"][0]["operations"].as_array().unwrap() {
        assert!(op["turning"].get("limit_x").is_none(), "{op}");
    }
}
