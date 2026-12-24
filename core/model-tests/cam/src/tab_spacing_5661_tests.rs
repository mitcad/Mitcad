// SPDX-License-Identifier: MIT
//! A Contour's holding tabs laid out by their spacing (mitcad#5661, GitHub
//! mitcad/Mitcad#1770) through the JSON api on the mock kernel: each
//! outline gets a number of tabs that follows its length, the layout is
//! kept as typed, saved, read back and edited; a count layout reads,
//! writes and cuts as before; a spacing of zero or less and tabs that do
//! not fit are refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The tool's diameter.
const DIAMETER: f64 = 6.0;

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// A large part, a 200 x 100 rectangle extruded 10 (F2), and a small one,
/// a 20 x 10 rectangle at (250, 0) extruded 10 (F4); a router with a 6 mm
/// flat end mill (1) and a setup whose stock's top is the parts' (work X
/// and Y the design's).
fn parts() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 100},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [250, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [-100, -100, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": DIAMETER,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// A Contour outside both rectangles, 5 mm deep in one pass, with the
/// holding tabs given.
fn contour(tabs: Value) -> Value {
    json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F1", "region": R},
                   {"kind": "region", "sketch": "F3", "region": R}],
        "depths": {"bottom": -5, "step_down": 5},
        "tabs": tabs})
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    added["operation"].as_u64().unwrap()
}

/// The generated operations' states and errors.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// The length of the tool center's loop outside a `w` x `h` rectangle:
/// its sides and a circle of the tool's radius round its corners.
fn loop_length(w: f64, h: f64) -> f64 {
    2.0 * (w + h) + std::f64::consts::PI * DIAMETER
}

/// The tabs as the engine lays them out by a spacing: about one every
/// `spacing` mm, at least one.
fn tabs_by_spacing(length: f64, spacing: f64) -> usize {
    ((length / spacing).round() as usize).max(1)
}

/// The tabs the first operation's toolpath rises over at the bottom of the
/// cut, on the large part (less than 225 mm right of the leftmost point,
/// the large loop's) and on the small one: each tab a straight rise at the
/// feed from the bottom.
fn tabs_cut(doc: &Document<MockKernel>) -> (usize, usize) {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    let moves = op["toolpath"]["moves"].as_array().unwrap();
    let point = |m: &Value| {
        [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ]
    };
    let left = moves
        .iter()
        .map(|m| point(m)[0])
        .fold(f64::INFINITY, f64::min);
    let (mut large, mut small) = (0, 0);
    let mut at: Option<[f64; 3]> = None;
    for m in moves {
        let to = point(m);
        if let Some(from) = at
            && m["kind"] == json!("line")
            && (to[0] - from[0]).hypot(to[1] - from[1]) < 1e-9
            && (from[2] + 5.0).abs() < 1e-9
            && to[2] > from[2] + 1e-9
        {
            assert!((to[2] + 4.0).abs() < 1e-9, "a tab 1 high: {m}");
            if to[0] < left + 225.0 {
                large += 1;
            } else {
                small += 1;
            }
        }
        at = Some(to);
    }
    (large, small)
}

#[test]
fn tabs_by_spacing_follow_each_outlines_length() {
    let mut doc = parts();
    add(
        &mut doc,
        contour(json!({"spacing": "100 mm", "width": 3, "height": 1})),
    );
    // Kept as typed, without a count.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(
        operations["operations"][0]["tabs"],
        json!({"spacing": "100 mm", "width": 3.0, "height": 1.0}),
        "{operations}"
    );
    for op in generate(&mut doc) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    // The large loop is about 619 mm: six tabs; the small one about 79
    // mm: one, as the engine lays them out for that spacing.
    let large = tabs_by_spacing(loop_length(200.0, 100.0), 100.0);
    let small = tabs_by_spacing(loop_length(20.0, 10.0), 100.0);
    assert_eq!((large, small), (6, 1));
    assert_eq!(tabs_cut(&doc), (large, small));

    // By a count both get as many.
    let mut doc = parts();
    add(
        &mut doc,
        contour(json!({"count": 4, "width": 3, "height": 1})),
    );
    generate(&mut doc);
    assert_eq!(tabs_cut(&doc), (4, 4));
}

#[test]
fn a_spacing_layout_is_saved_read_back_and_edited() {
    let mut doc = parts();
    let id = add(
        &mut doc,
        contour(json!({"spacing": "100 mm", "width": 3, "height": 1})),
    );
    generate(&mut doc);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["cam"]["setups"][0]["operations"][0]["tabs"],
        json!({"spacing": "100 mm", "width": 3.0, "height": 1.0})
    );
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    let states = query(&reopened, json!({"query": "cam_setups"}));
    assert_eq!(
        query(&reopened, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["tabs"],
        json!({"spacing": "100 mm", "width": 3.0, "height": 1.0}),
        "{states}"
    );
    assert_eq!(tabs_cut(&reopened), (6, 1));

    // An edit to a count and back to another spacing: the layout and its
    // value are what the edit gave, and the toolpath follows.
    command(
        &mut reopened,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"tabs": {"count": 2, "width": 3, "height": 1}}}),
    );
    let op = &query(&reopened, json!({"query": "cam_operations", "setup": 1}))["operations"][0];
    assert_eq!(
        op["tabs"],
        json!({"count": 2, "width": 3.0, "height": 1.0}),
        "{op}"
    );
    let ops = generate(&mut reopened);
    assert_eq!(ops[0]["state"], json!("up_to_date"), "{}", ops[0]);
    assert_eq!(tabs_cut(&reopened), (2, 2));
    command(
        &mut reopened,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"tabs": {"spacing": 50, "width": 3, "height": 1}}}),
    );
    generate(&mut reopened);
    assert_eq!(
        tabs_cut(&reopened),
        (
            tabs_by_spacing(loop_length(200.0, 100.0), 50.0),
            tabs_by_spacing(loop_length(20.0, 10.0), 50.0)
        )
    );
}

#[test]
fn a_count_layout_reads_writes_and_cuts_as_before() {
    let mut doc = parts();
    add(
        &mut doc,
        contour(json!({"count": 4, "width": 3, "height": 1})),
    );
    generate(&mut doc);
    let saved = doc.to_json();
    // The file's tabs as a file of before the spacing has them.
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["cam"]["setups"][0]["operations"][0]["tabs"],
        json!({"count": 4, "width": 3.0, "height": 1.0})
    );
    let before = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    // Generated before the save, up to date after it: the same toolpath.
    let setups = query(&reopened, json!({"query": "cam_setups"}));
    assert_eq!(
        setups["setups"][0]["operations"][0]["state"],
        json!("up_to_date"),
        "{setups}"
    );
    assert_eq!(
        query(&reopened, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"],
        before["operations"][0]["toolpath"]
    );
}

#[test]
fn a_spacing_of_zero_or_less_and_tabs_that_do_not_fit_are_refused() {
    let mut doc = parts();
    for (tabs, wanted) in [
        (
            json!({"spacing": 0, "width": 3, "height": 1}),
            "The spacing of the tabs must be more than zero.",
        ),
        (
            json!({"spacing": -20, "width": 3, "height": 1}),
            "The spacing of the tabs must be more than zero.",
        ),
        (
            json!({"count": 4, "spacing": 100, "width": 3, "height": 1}),
            "Holding tabs are laid out by their count or by their spacing, not both.",
        ),
        (
            json!({"width": 3, "height": 1}),
            "Holding tabs need their count, their spacing or their positions.",
        ),
        (
            json!({"count": 0, "width": 3, "height": 1}),
            "An outline has 1 to 64 holding tabs.",
        ),
    ] {
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": contour(tabs.clone())}),
        );
        assert_eq!(message, wanted, "{tabs}");
    }
    // A spacing that evaluates to less than zero, and the one tab of the
    // small outline wider than it is long: Generate says why.
    for (tabs, wanted) in [
        (
            json!({"spacing": "-20 mm", "width": 3, "height": 1}),
            "The spacing of the tabs must be more than zero.",
        ),
        (
            json!({"spacing": 100, "width": 80, "height": 1}),
            "The tabs do not fit along an outline; use fewer or narrower tabs.",
        ),
    ] {
        let mut doc = parts();
        add(&mut doc, contour(tabs.clone()));
        let ops = generate(&mut doc);
        assert_eq!(ops[0]["state"], json!("failed"), "{tabs}: {}", ops[0]);
        assert!(
            ops[0]["error"].as_str().unwrap().contains(wanted),
            "{tabs}: {}",
            ops[0]
        );
    }
}
