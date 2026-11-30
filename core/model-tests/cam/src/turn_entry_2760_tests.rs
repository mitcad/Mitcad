// SPDX-License-Identifier: MIT
//! The entry at a turning limit towards the face for a tool without its
//! insert and holder (mitcad#2760, GitHub mitcad/Mitcad#837), through the
//! JSON api on the mock kernel's turned block (40 x 30 x 10 about the
//! design's Z: 20 mm from the axis, the stock 22).
//!
//! With Don't plunge the tool goes down into the stock at `limit_from` no
//! steeper than its insert's back angle less 2 degrees. A tool without
//! its insert and holder has no known room behind its nose: Turn Roughing
//! and Turn Finishing refuse it there in words, before any path, rather
//! than send it straight down. The same tool given its insert ramps in no
//! steeper than its back angle allows; Free goes straight down as asked,
//! Tool geometry asks for the insert; a limit that needs no entry into the
//! stock is not refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The limit's own refusal (`core/cam/src/turning/ops.rs`, `side_contour`).
const REFUSAL: &str = "The tool cannot go down into the stock at the limit towards the face: choose Plunge Free, or a tool whose insert leaves room behind its nose.";

/// The stock's radius on the block: 20 from the axis and 2 over it.
const STOCK: f64 = 22.0;
/// The limit towards the face of the cases that enter the stock.
const FROM: f64 = -3.0;
/// The tools' nose radius.
const NOSE: f64 = 0.4;
/// The entry angle of a VNMG 160404 in an SVJBR 2525 M16: its back angle
/// of 52 degrees (mitcad#2502) less the 2 degrees of clearance.
const ENTRY: f64 = 50.0;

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

/// Tool `number`, a turning tool with a nose of 0.4; with `insert` its
/// insert and holder (a VNMG in an SVJBR).
fn turning_tool(number: u32, insert: bool) -> Value {
    let mut tool = json!({
        "number": number, "name": "Turning", "shape": {"kind": "turning", "nose_radius": NOSE},
        "diameter": 20, "flute_length": 3, "length": 30
    });
    if insert {
        tool["insert"] = json!({"insert": "VNMG 160404", "holder": "SVJBR 2525 M16"});
    }
    tool
}

/// The block on a two-axis lathe with tool 1 without its insert and tool
/// 2 with it, roughed all along its outside by tool 1 without a plunge
/// (operation 0).
fn lathe() -> Document<MockKernel> {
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
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "lathe",
            "machine": {
                "name": "Lathe",
                "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000,
                "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
            },
            "tools": {"tools": [turning_tool(1, false)]}
        }}),
    );
    // The insert by its code and the holder's, read as the tool is put
    // (the machine's own library keeps the geometry read from them).
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "lathe", "tool": turning_tool(2, true)}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
            "post": {"canned_cycles": true}
        }}),
    );
    add(
        &mut doc,
        json!({"type": "turn_rough", "side": "outside"}),
        1,
        json!({}),
    );
    doc
}

/// Adds an operation of `kind` with `tool` and the `turning` values (its
/// limits); its index in the setup.
fn add(doc: &mut Document<MockKernel>, kind: Value, tool: u32, turning: Value) -> usize {
    let mut operation = json!({"kind": kind, "tool": tool, "stock_to_leave": 0.2});
    if turning.as_object().is_some_and(|t| !t.is_empty()) {
        operation["turning"] = turning;
    }
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let setups = query(doc, json!({"query": "cam_setups"}));
    setups["setups"][0]["operations"].as_array().unwrap().len() - 1
}

/// Generates the setup: its operations as `cam_generate` answers.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// Every point an operation's feed moves go to: [X (radius), Z].
fn feeds(doc: &Document<MockKernel>, index: usize) -> Vec<[f64; 2]> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"][index]["turn_path"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("no path of operation {index}: {paths}"))
        .iter()
        .filter(|m| m["kind"] == "line")
        .map(|m| [m["to"][0].as_f64().unwrap(), m["to"][1].as_f64().unwrap()])
        .collect()
}

/// Below the stock's surface the nose (its bottom at X, its back at Z
/// and its front 2 x 0.4 towards the face) never passes the limit
/// towards the face.
fn stays_behind_the_limit(points: &[[f64; 2]]) {
    for p in points {
        if p[0] < STOCK - 1e-6 {
            assert!(p[1] + 2.0 * NOSE <= FROM + 1e-6, "past the limit at {p:?}");
        }
    }
}

/// The nose stays over the line going down from the stock's surface at
/// the limit at `angle` degrees from the Z axis: what lies under it is
/// left. The bottom of a nose clear of that line is over it by more than
/// its radius.
fn over_the_ramp(points: &[[f64; 2]], angle: f64) {
    let slope = angle.to_radians().tan();
    for p in points {
        let centre_z = p[1] + NOSE;
        if p[0] < STOCK - 1e-6 && centre_z < FROM {
            let line = STOCK - slope * (FROM - centre_z);
            assert!(
                p[0] >= line - 1e-6,
                "under the {angle} degree entry at {p:?}"
            );
        }
    }
}

/// Whether the tool goes straight down at the limit: its nose's front
/// within 0.5 of it and its bottom 1.5 below the stock's surface. A 50
/// degree entry reaches that depth only 1.3 behind the limit.
fn straight_down(points: &[[f64; 2]]) -> bool {
    points
        .iter()
        .any(|p| p[0] < STOCK - 1.5 && p[1] + 2.0 * NOSE > FROM - 0.5)
}

#[test]
fn a_tool_without_its_insert_is_refused_at_the_limit_towards_the_face() {
    let mut doc = lathe();
    let rough = add(
        &mut doc,
        json!({"type": "turn_rough", "side": "outside"}),
        1,
        json!({"limit_from": FROM}),
    );
    let finish = add(
        &mut doc,
        json!({"type": "turn_finish", "side": "outside"}),
        1,
        json!({"limit_from": FROM, "limit_to": -7}),
    );
    // Don't plunge, and nothing says how steeply the tool can go down:
    // both are refused in words, with no path.
    let ops = generate(&mut doc);
    assert_eq!(ops[0]["state"], json!("up_to_date"), "{}", ops[0]);
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    for i in [rough, finish] {
        assert_eq!(ops[i]["state"], json!("failed"), "{}", ops[i]);
        assert!(
            ops[i]["error"].as_str().unwrap().contains(REFUSAL),
            "{}",
            ops[i]
        );
        assert!(
            paths["operations"][i]["turn_path"].is_null(),
            "{}",
            paths["operations"][i]
        );
    }
    // Nothing is posted.
    let error = doc
        .query(&json!({"query": "cam_post", "setup": 1}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains(REFUSAL), "{error}");

    // The same tool given its insert and holder ramps in, no steeper than
    // its back angle allows.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "lathe", "tool": turning_tool(1, true)}),
    );
    let ops = generate(&mut doc);
    for op in &ops {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    for i in [rough, finish] {
        let points = feeds(&doc, i);
        stays_behind_the_limit(&points);
        over_the_ramp(&points, ENTRY);
        assert!(!straight_down(&points), "{points:?}");
        // Further in, it cuts down to the diameter (and the roughing's
        // stock to leave).
        assert!(points.iter().any(|p| p[0] < 20.2 + 1e-6), "{points:?}");
    }
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(post["text"].as_str().is_some_and(|t| !t.is_empty()));
}

#[test]
fn the_other_plunge_modes_keep_their_entry() {
    let mut doc = lathe();
    let limited = |doc: &mut Document<MockKernel>, kind: &str, plunge: &str, tool: u32| {
        let turning = if kind == "turn_finish" {
            json!({"limit_from": FROM, "limit_to": -7})
        } else {
            json!({"limit_from": FROM})
        };
        add(
            doc,
            json!({"type": kind, "side": "outside", "plunge": plunge}),
            tool,
            turning,
        )
    };
    // Free: straight down at the limit, as asked, without the insert.
    let free = [
        limited(&mut doc, "turn_rough", "free", 1),
        limited(&mut doc, "turn_finish", "free", 1),
    ];
    // Tool geometry with the insert: in at its angle.
    let geometry = [
        limited(&mut doc, "turn_rough", "tool", 2),
        limited(&mut doc, "turn_finish", "tool", 2),
    ];
    // Don't plunge with the insert: in at its angle too.
    let none = [
        add(
            &mut doc,
            json!({"type": "turn_rough", "side": "outside"}),
            2,
            json!({"limit_from": FROM}),
        ),
        add(
            &mut doc,
            json!({"type": "turn_finish", "side": "outside"}),
            2,
            json!({"limit_from": FROM, "limit_to": -7}),
        ),
    ];
    let ops = generate(&mut doc);
    for op in &ops {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    for i in free {
        let points = feeds(&doc, i);
        stays_behind_the_limit(&points);
        assert!(straight_down(&points), "{points:?}");
    }
    for i in geometry.into_iter().chain(none) {
        let points = feeds(&doc, i);
        stays_behind_the_limit(&points);
        over_the_ramp(&points, ENTRY);
        assert!(!straight_down(&points), "{points:?}");
    }

    // Tool geometry without the insert asks for it, as before.
    let mut doc = lathe();
    let asked = [
        limited(&mut doc, "turn_rough", "tool", 1),
        limited(&mut doc, "turn_finish", "tool", 1),
    ];
    let ops = generate(&mut doc);
    for i in asked {
        assert_eq!(ops[i]["state"], json!("failed"), "{}", ops[i]);
        assert_eq!(
            ops[i]["error"],
            json!(
                "Plunge by Tool geometry needs the insert and holder of tool 1: give them in Machines and Tools (Edit Tool), or choose Free or Don't plunge."
            )
        );
    }
}

#[test]
fn a_limit_that_needs_no_entry_is_not_refused() {
    let mut doc = lathe();
    // In front of the part's face (inside the stock's front) and towards
    // the chuck alone: the tool never goes down into the stock at a limit,
    // so a tool without its insert works as before.
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let face = setups["setups"][0]["work"]["turning"]["part"]["outside"][0]["z"]
        .as_f64()
        .unwrap();
    let front = face + 0.5;
    let indices = [
        add(
            &mut doc,
            json!({"type": "turn_rough", "side": "outside"}),
            1,
            json!({"limit_from": front}),
        ),
        add(
            &mut doc,
            json!({"type": "turn_rough", "side": "outside"}),
            1,
            json!({"limit_to": -7}),
        ),
        add(
            &mut doc,
            json!({"type": "turn_finish", "side": "outside"}),
            1,
            json!({"limit_from": front, "limit_to": -7}),
        ),
        add(
            &mut doc,
            json!({"type": "turn_finish", "side": "outside"}),
            1,
            json!({"limit_to": -7}),
        ),
    ];
    let ops = generate(&mut doc);
    for i in indices {
        assert_eq!(ops[i]["state"], json!("up_to_date"), "{}", ops[i]);
        // It cuts the side from its face.
        let points = feeds(&doc, i);
        assert!(points.iter().any(|p| p[0] < 20.2 + 1e-6), "{points:?}");
    }
}
