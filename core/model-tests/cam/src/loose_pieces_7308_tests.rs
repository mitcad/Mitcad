// SPDX-License-Identifier: MIT
//! Pieces cut free with nothing holding them (mitcad#7308) through the JSON
//! api on the mock kernel: a 50 x 60 part cut out of a 130 x 181 sheet 10 mm
//! thick by a Contour without tabs, with them, short of the bottom, and with
//! them and then without; told by `cam_simulate` and `cam_playback`, holding
//! no post; a stock body and a pattern's copies of the stock.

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

/// The part (F2.b0, on F1's rectangle) from X40 Y60 to X90 Y120 of a sheet
/// (F4.b0) from the origin, each 10 mm high, a router with a 6 mm end mill,
/// and Setup 1 with `stock`, its work zero at the stock's top front left
/// corner.
fn part(stock: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let block = |sketch: &str| {
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [40, 60], "width": 50, "height": 60},
            block("F1"),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 130, "height": 181},
            block("F3"),
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {
                    "name": "Bench router", "controller": "linuxcnc",
                    "travel": {"min": [-100, -100, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 40,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "router", "bodies": ["F2.b0"], "stock": stock}},
        ]),
    );
    doc
}

/// The sheet as a box round the part, as the stock body is.
fn sheet() -> Value {
    json!({"kind": "fixed", "x": 130, "y": 181, "z": 10, "top": 0, "y_offset": 0.5})
}

/// A Contour outside the part down to `bottom`.
fn contour(doc: &mut Document<MockKernel>, bottom: f64, tabs: bool) {
    let mut operation = json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
        "depths": {"bottom": bottom}});
    if tabs {
        operation["tabs"] = json!({"count": 4, "width": 6, "height": 2});
    }
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

fn ids(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect()
}

/// The loose pieces of the whole setup.
fn loose(doc: &Document<MockKernel>) -> Vec<Value> {
    let sim = query(
        doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
    );
    assert_eq!(sim["rapid_cuts"], json!([]), "{sim}");
    sim["loose_pieces"].as_array().unwrap().clone()
}

/// `[x, y]` within a grid step of `want`.
fn near(value: &Value, want: [f64; 2]) -> bool {
    (0..2).all(|k| (value[k].as_f64().unwrap() - want[k]).abs() <= 0.75)
}

#[test]
fn a_part_cut_through_without_tabs_is_told_of_and_holds_no_post() {
    let mut doc = part(sheet());
    contour(&mut doc, -10.0, false);
    let pieces = loose(&doc);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    let piece = &pieces[0];
    assert!(near(&piece["size"], [50.0, 60.0]), "{piece}");
    assert!(near(&piece["at"], [65.0, 90.0]), "{piece}");
    assert!(
        (piece["area"].as_f64().unwrap() - 3000.0).abs() < 85.0,
        "{piece}"
    );
    assert_eq!(piece["operation"], ids(&doc)[0], "{piece}");
    assert_eq!(
        piece["message"],
        json!(
            "Contour 1 cuts free a piece of 50 × 60 mm at X65 Y90 with nothing holding it. Add \
             tabs, or leave a thin skin."
        )
    );

    // Simulate's player: the same piece, at the operation's last move, and
    // none of the problems that hold a program.
    let played = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    let shown = played["loose_pieces"].as_array().unwrap();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0]["message"], piece["message"]);
    assert_eq!(shown[0]["operation"], piece["operation"]);
    assert_eq!(
        shown[0]["index"].as_u64().unwrap() + 1,
        played["moves"].as_u64().unwrap()
    );
    assert_eq!(played["problems"], json!([]));
    let posted = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true}),
    );
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert!(posted["text"].is_string(), "{posted}");

    // Halfway round, it is still held.
    let moves = played["moves"].as_u64().unwrap();
    let half = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining",
               "until": {"operation": piece["operation"], "move": moves / 2}}),
    );
    assert_eq!(half["loose_pieces"], json!([]), "{half}");
}

#[test]
fn tabs_or_a_thin_skin_hold_the_part() {
    for (bottom, tabs) in [(-10.0, true), (-9.8, false)] {
        let mut doc = part(sheet());
        contour(&mut doc, bottom, tabs);
        assert_eq!(loose(&doc), Vec::<Value>::new(), "{bottom} {tabs}");
        let played = query(&doc, json!({"query": "cam_playback", "setup": 1}));
        assert_eq!(played["loose_pieces"], json!([]), "{bottom} {tabs}");
    }
}

#[test]
fn the_operation_that_cuts_the_tabs_away_is_named() {
    let mut doc = part(sheet());
    contour(&mut doc, -10.0, true);
    contour(&mut doc, -10.0, false);
    let second = ids(&doc)[1].clone();
    let pieces = loose(&doc);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0]["operation"], second);
    let message = pieces[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("Contour 2 cuts free a piece of 50 × 60 mm at X65 Y90"),
        "{message}"
    );
    // The second operation alone in the player, from what the first leaves:
    // the slot the first cut is no edge of the stock.
    let played = query(
        &doc,
        json!({"query": "cam_playback", "setup": 1, "operations": [second]}),
    );
    let shown = played["loose_pieces"].as_array().unwrap();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0]["message"], pieces[0]["message"]);
}

#[test]
fn a_stock_body_holds_what_reaches_its_edge() {
    let stock = json!({"kind": "body", "body": "F4.b0"});
    let mut held = part(stock.clone());
    contour(&mut held, -10.0, true);
    assert_eq!(loose(&held), Vec::<Value>::new());
    let mut free = part(stock);
    contour(&mut free, -10.0, false);
    assert_eq!(loose(&free).len(), 1);
}

#[test]
fn a_patterns_copies_of_the_stock_are_told_apart() {
    for tabs in [true, false] {
        let mut doc = part(sheet());
        contour(&mut doc, -10.0, tabs);
        let operation = ids(&doc)[0].clone();
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Sheets", "operations": [operation], "kind": {"type": "linear", "count": 2}}
            ]}}),
        );
        let pieces = loose(&doc);
        if tabs {
            // Each copy reaches its own stock's edge.
            assert_eq!(pieces, Vec::<Value>::new());
            continue;
        }
        let copies: Vec<&Value> = pieces.iter().map(|p| &p["copy"]).collect();
        assert_eq!(copies, [&json!(1), &json!(2)], "{pieces:?}");
        assert!(pieces.iter().all(|p| p["operation"] == operation));
        // The second sheet's 140 mm along X from the first's.
        assert!(near(&pieces[0]["at"], [65.0, 90.0]), "{pieces:?}");
        assert!(near(&pieces[1]["at"], [205.0, 90.0]), "{pieces:?}");
    }
}
