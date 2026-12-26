// SPDX-License-Identifier: MIT
//! Bend Order (mitcad#3124): the automatic order of a bracket's four bends
//! (from the outside in, then the shorter line, then by id), a set order
//! that keeps its bends when one is removed and gives an added one the next
//! number, picked bends moved to their numbers, the bend table in that
//! order with the numbers, and on the mock kernel (flat panels only) the
//! command's refusals in words, the order saved with the Flat Pattern and a
//! Flat Pattern whose geometry and DXF an order leaves as they were. The
//! real bends of a bracket, the bend table query and the drawing's bend
//! notes and table are checked through OCCT by the CLI script
//! `sheet_bend_order.json`.

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::user_text_leaks;
use mitcad_model::sheet::BendId;
use mitcad_model::sheet::bend_order::{Refusal, automatic, numbered, reordered};
use mitcad_model::sheet::bend_table::BendTable;
use mitcad_model::sheet::flat::{FlatBend, FlatLine};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn id(feature: u64) -> BendId {
    BendId {
        feature: FeatureUid(feature),
        slot: 0,
    }
}

fn bend(feature: u64, start: [f64; 2], end: [f64; 2], radius: f64) -> FlatBend {
    let angle = std::f64::consts::FRAC_PI_2;
    FlatBend {
        bend: id(feature),
        angle,
        radius,
        k_factor: 0.44,
        allowance: angle * (radius + 0.44),
        direction: "up",
        centerlines: vec![FlatLine { start, end }],
        tangents: vec![],
        slits: vec![],
        crease: vec![],
        curved: false,
    }
}

/// A bracket's blank with four bends: a 100 x 60 base with a flange on
/// each side, 10 in from its corners (bend lines 0.87 inside its edges:
/// the bottom F4 and the top F6 80 long, the right F5 and the left F7 40
/// long), the middle of the blank at (50, 30).
fn bracket() -> Vec<FlatBend> {
    vec![
        bend(4, [10.0, 0.87], [90.0, 0.87], 1.0),
        bend(5, [99.13, 10.0], [99.13, 50.0], 2.0),
        bend(6, [10.0, 59.13], [90.0, 59.13], 1.0),
        bend(7, [0.87, 10.0], [0.87, 50.0], 2.0),
    ]
}

const MIDDLE: [f64; 2] = [50.0, 30.0];

#[test]
fn the_automatic_order_runs_from_the_outside_in() {
    // The right and left bends lie 49.13 from the middle, the bottom and
    // top ones 29.13: the outer pair first, each pair by id.
    assert_eq!(automatic(&bracket(), MIDDLE), [id(5), id(7), id(4), id(6)]);
    // As far out: the shorter line first.
    let mut short = bracket();
    short[3].centerlines[0].end[1] = 30.0;
    assert_eq!(automatic(&short, MIDDLE), [id(7), id(5), id(4), id(6)]);
    // Within the sheets' tolerance (0.01 mm) as far out: still by id.
    let mut near = bracket();
    near[1].centerlines[0].start[0] += 0.001;
    near[1].centerlines[0].end[0] += 0.001;
    assert_eq!(automatic(&near, MIDDLE), [id(5), id(7), id(4), id(6)]);
    // Farther out by more: first whatever its id.
    let mut out = bracket();
    out[2].centerlines[0].start[1] = 89.0;
    out[2].centerlines[0].end[1] = 89.0;
    assert_eq!(automatic(&out, MIDDLE), [id(6), id(5), id(7), id(4)]);
    // A bend without a line on the pattern has no number.
    let mut lineless = bracket();
    lineless[2].centerlines.clear();
    assert_eq!(automatic(&lineless, MIDDLE), [id(5), id(7), id(4)]);
}

#[test]
fn a_set_order_keeps_its_bends_and_new_ones_follow() {
    let bends = bracket();
    let set = [id(6), id(4), id(5), id(7)];
    assert_eq!(numbered(&bends, &set, MIDDLE), set);
    // None set: the automatic order.
    assert_eq!(numbered(&bends, &[], MIDDLE), [id(5), id(7), id(4), id(6)]);
    // A bend removed: the others keep their order, numbered on.
    let removed: Vec<FlatBend> = bends.iter().filter(|b| b.bend != id(4)).cloned().collect();
    assert_eq!(numbered(&removed, &set, MIDDLE), [id(6), id(5), id(7)]);
    // A bend added: the next number.
    let mut added = bracket();
    added.push(bend(8, [30.0, 20.0], [70.0, 20.0], 1.0));
    assert_eq!(
        numbered(&added, &set, MIDDLE),
        [id(6), id(4), id(5), id(7), id(8)]
    );
    // Two added: after the set ones, in their automatic order (F9's line
    // 30 from the middle, F8's 10).
    added.push(bend(9, [20.0, 40.0], [20.0, 45.0], 1.0));
    assert_eq!(
        numbered(&added, &set, MIDDLE),
        [id(6), id(4), id(5), id(7), id(9), id(8)]
    );
    // A bend set twice or one the sheet no longer has: passed over.
    assert_eq!(
        numbered(&bends, &[id(7), id(7), id(99)], MIDDLE),
        [id(7), id(5), id(4), id(6)]
    );
}

#[test]
fn picked_bends_take_their_numbers_and_the_others_keep_their_order() {
    let current = [id(5), id(7), id(4), id(6)];
    // Bends picked in turn from 1.
    assert_eq!(
        reordered(&current, &[id(6), id(4)], 1),
        Ok(vec![id(6), id(4), id(5), id(7)])
    );
    // One bend and its new number.
    let changed = [id(6), id(4), id(5), id(7)];
    assert_eq!(
        reordered(&changed, &[id(7)], 2),
        Ok(vec![id(6), id(7), id(4), id(5)])
    );
    assert_eq!(
        reordered(&current, &[id(5)], 4),
        Ok(vec![id(7), id(4), id(6), id(5)])
    );
    // Refused: no room for the picks from that number, a number 0, a bend
    // the pattern has no line of, a bend picked twice.
    assert_eq!(
        reordered(&current, &[id(5)], 5),
        Err(Refusal::Number { bends: 4, last: 4 })
    );
    assert_eq!(
        reordered(&current, &[id(5), id(6)], 4),
        Err(Refusal::Number { bends: 4, last: 3 })
    );
    assert_eq!(
        reordered(&current, &[id(5)], 0),
        Err(Refusal::Number { bends: 4, last: 4 })
    );
    assert_eq!(reordered(&current, &[id(9)], 1), Err(Refusal::NotABend));
    assert_eq!(reordered(&current, &[id(5), id(5)], 1), Err(Refusal::Twice));
    assert_eq!(
        Refusal::Number { bends: 4, last: 3 }.to_string(),
        "the first number of the picked bends is from 1 to 3: the sheet's bends are numbered up \
         to 4"
    );
}

#[test]
fn the_bend_table_lists_the_bends_in_their_order_with_their_numbers() {
    let mut bends = bracket();
    // The bottom bend's line in two pieces: two rows, one number.
    bends[0].centerlines[0].end[0] = 40.0;
    bends[0].centerlines.push(FlatLine {
        start: [60.0, 0.87],
        end: [90.0, 0.87],
    });
    let order = [id(6), id(4), id(5), id(7)];
    let table = BendTable::in_order("Bracket", "Steel", 1.0, &bends, &order);
    assert_eq!(table.bends, 4);
    let listed: Vec<(BendId, usize, f64)> = table
        .rows
        .iter()
        .map(|r| (r.bend, r.order, r.radius_mm))
        .collect();
    assert_eq!(
        listed,
        [
            (id(6), 1, 1.0),
            (id(4), 2, 1.0),
            (id(4), 2, 1.0),
            (id(5), 3, 2.0),
            (id(7), 4, 2.0)
        ]
    );
    let csv = table.csv();
    let lines: Vec<&str> = csv.split("\r\n").collect();
    assert!(
        lines[0].ends_with(",included_angle_deg,order"),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].starts_with("\"Bracket\",\"Steel\",1,0.44,\"F6:0\","),
        "{}",
        lines[1]
    );
    assert!(lines[1].ends_with(",1"), "{}", lines[1]);
    assert!(lines[5].starts_with("\"Bracket\",\"Steel\",1,0.44,\"F7:0\","));
    assert!(lines[5].ends_with(",4"), "{}", lines[5]);
    // In the slice's order without an order: numbered so.
    let plain = BendTable::from_bends("Bracket", "Steel", 1.0, &bracket());
    let numbers: Vec<usize> = plain.rows.iter().map(|r| r.order).collect();
    assert_eq!(numbers, [1, 2, 3, 4]);
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// What a person reads of a refusal: before the agents' ids.
fn shown(error: &str) -> &str {
    error.split("\n[placed: ").next().unwrap_or(error)
}

/// Sheet rules F1, Sketch F2 with a 40 x 20 rectangle, the sheet Face F3
/// (F3.b0): flat, no bends (the mock kernel develops flat panels only).
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
        ]),
    );
    doc
}

#[test]
fn bend_order_refusals_are_in_words() {
    let mut doc = plate();
    // The automatic order of a sheet without a Flat Pattern: nothing kept.
    let result = command(
        &mut doc,
        json!({"cmd": "set_bend_order", "body": "F3.b0", "automatic": true}),
    );
    assert_eq!(result["bend_order"], json!([]));
    assert!(doc.flat_pattern_defs().is_empty());
    // A pick that is no bend with a line on the Flat Pattern.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_bend_order", "body": "F3.b0", "bends": [{"feature": "F3", "slot": 0}]}),
    );
    let said = shown(&error);
    assert_eq!(
        said,
        "a picked bend has no bend line on the Flat Pattern; pick bends of this sheet"
    );
    assert_eq!(user_text_leaks(said), None, "{said}");
    assert!(doc.flat_pattern_defs().is_empty(), "nothing kept");
    // No bends and not automatic; automatic with bends.
    let error = refused(&mut doc, json!({"cmd": "set_bend_order", "body": "F3.b0"}));
    assert!(error.contains("give the bends to number"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "set_bend_order", "body": "F3.b0", "automatic": true, "first": 2}),
    );
    assert!(error.contains("takes no bends or first number"), "{error}");
    // A body that is no sheet: "this body", never its id.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_bend_order", "body": "F9.b0", "bends": [{"feature": "F3", "slot": 0}]}),
    );
    assert!(
        shown(&error).contains("this body is not a sheet-metal body"),
        "{error}"
    );
    // The bend table of a sheet without bends.
    let table = query(&doc, json!({"query": "bend_table", "body": "F3.b0"}));
    assert_eq!(table, json!({"bends": 0, "rows": []}));
}

#[test]
fn an_order_is_saved_with_the_flat_pattern_and_changes_nothing_it_is_made_of() {
    let mut doc = plate();
    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0"}),
    );
    let never = query(&doc, json!({"query": "flat_pattern", "body": "F3.b0"}));
    assert_eq!(
        never["bend_order"],
        json!({"set": false, "bends": [], "automatic": []}),
        "{never}"
    );
    assert!(never["settings"].get("bend_order").is_none(), "{never}");
    let dir = mitcad_model::testing::unique_temp_dir("bend-order");
    let before = dir.join("never.dxf").to_string_lossy().into_owned();
    command(
        &mut doc,
        json!({"cmd": "export_flat_pattern_dxf", "body": "F3.b0", "path": before}),
    );
    // A design whose Flat Pattern keeps an order (of a bend the sheet no
    // longer has: passed over) opens with it.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["flat_patterns"][0]["bend_order"] = json!([{"feature": "F9", "slot": 0}]);
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    let set = query(&opened, json!({"query": "flat_pattern", "body": "F3.b0"}));
    assert_eq!(
        set["bend_order"],
        json!({"set": true, "bends": [], "automatic": []}),
        "{set}"
    );
    assert_eq!(
        set["settings"]["bend_order"],
        json!([{"feature": "F9", "slot": 0}])
    );
    // The same blank, the same DXF.
    for key in ["status", "area", "bounds", "regions", "bends", "frame"] {
        assert_eq!(set[key], never[key], "{key}");
    }
    let after = dir.join("set.dxf").to_string_lossy().into_owned();
    command(
        &mut opened,
        json!({"cmd": "export_flat_pattern_dxf", "body": "F3.b0", "path": after}),
    );
    assert_eq!(
        std::fs::read(&before).unwrap(),
        std::fs::read(&after).unwrap()
    );
    // Saved again with it; the automatic order again takes it away, one
    // undo step.
    assert!(opened.to_json().contains("\"bend_order\""));
    command(
        &mut opened,
        json!({"cmd": "set_bend_order", "body": "F3.b0", "automatic": true}),
    );
    assert_eq!(opened.undo_label(), Some("Automatic Bend Order"));
    assert!(!opened.to_json().contains("\"bend_order\""));
    opened.undo();
    assert!(opened.to_json().contains("\"bend_order\""));
    std::fs::remove_dir_all(&dir).ok();
}
