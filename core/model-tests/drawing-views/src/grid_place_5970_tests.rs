// SPDX-License-Identifier: MIT
//! Snap to Grid for a new view's placing click and a viewing arrow's drag
//! (mitcad#5970) on the mock kernel: `drawing_snap` of an
//! `add_drawing_view` with its `at` answers the place and the box the
//! command then gives the view with `on_grid` (a base view's place on a
//! grid point, a projected view's along its parent only, in line with it),
//! storing nothing; free, the place the command gives without `on_grid`.
//! `drawing_snap` of an `edit_drawing_view` with its `arrow_move` moves a
//! section's arrow in whole steps of the grid, as given when free or while
//! Snap to Grid is off.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const STEP: f64 = 5.0;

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 2] {
    [number(&value[0]), number(&value[1])]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// Whether `v` lies on a grid of [`STEP`] through 0.
fn on_step(v: f64) -> bool {
    let k = v / STEP;
    (k - k.round()).abs() < 1e-6
}

fn views(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    views(doc)
        .into_iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}"))
}

fn snap(doc: &Document<MockKernel>, command: &Value, free: bool) -> Value {
    query(
        doc,
        json!({"query": "drawing_snap", "command": command, "free": free}),
    )
}

/// A 40 x 30 x 20 block's front at 1:1 on an A3 drawing, its middle at
/// (101.3, 122.2): its place off the grid.
fn front_view() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [101.3, 122.2], "scale": "1:1"}),
    );
    doc
}

fn grid_on(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": STEP, "snap_grid": true}),
    );
}

/// Runs `add` (with `on_grid` when asked) and gives the new view's place
/// and box as the drawing then has them.
fn placed(doc: &mut Document<MockKernel>, add: &Value, on_grid: bool) -> ([f64; 2], Value) {
    let mut add = add.clone();
    if on_grid {
        add["on_grid"] = json!(true);
    }
    let id = command(doc, add)["view"].as_u64().unwrap();
    let v = view(doc, id);
    (point(&v["place"]), v["box"].clone())
}

/// Whether two boxes (`[[x0, y0], [x1, y1]]`) are the same.
fn same_box(a: &Value, b: &Value) -> bool {
    near2(point(&a[0]), point(&b[0])) && near2(point(&a[1]), point(&b[1]))
}

#[test]
fn a_new_views_placing_click_is_answered_where_the_command_puts_it() {
    let mut doc = front_view();
    grid_on(&mut doc);
    let add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                     "direction": "top", "at": [251.3, 82.9], "scale": "1:1"});
    let answer = snap(&doc, &add, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(number(&answer["grid"]), STEP), "{answer}");
    let place = point(&answer["place"]);
    assert!(on_step(place[0]) && on_step(place[1]), "{answer}");
    // Its middle is its box's, near the click (the grid moves it less than
    // a step each way).
    let middle = point(&answer["at"]);
    let low = point(&answer["box"][0]);
    let high = point(&answer["box"][1]);
    assert!(near2(
        middle,
        [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0]
    ));
    assert!(
        (middle[0] - 251.3).abs() <= STEP / 2.0 + 1e-9
            && (middle[1] - 82.9).abs() <= STEP / 2.0 + 1e-9,
        "{answer}"
    );
    // Asking stores nothing.
    assert_eq!(views(&doc).len(), 1);
    // Free (Alt): the place the command gives without the grid.
    let free = snap(&doc, &add, true);
    assert_eq!(free["snapped"], false, "{free}");
    assert!(free.get("grid").is_none(), "{free}");
    let (free_place, free_box) = placed(&mut doc, &add, false);
    assert!(
        near2(point(&free["place"]), free_place),
        "{free} {free_place:?}"
    );
    assert!(same_box(&free["box"], &free_box), "{free} {free_box}");
    command(&mut doc, json!({"cmd": "undo"}));
    // The click placed with `on_grid`: where the answer said, its box too.
    let (on_place, on_box) = placed(&mut doc, &add, true);
    assert!(near2(on_place, place), "{on_place:?} {answer}");
    assert!(same_box(&answer["box"], &on_box), "{on_box} {answer}");
}

#[test]
fn a_projected_views_landing_stays_in_line_with_its_parent() {
    let mut doc = front_view();
    grid_on(&mut doc);
    let add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected",
                     "parent": 1, "at": [181.7, 125.4]});
    let answer = snap(&doc, &add, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    let place = point(&answer["place"]);
    // Along its parent on the grid; across it in line with it, where it is
    // without the grid (the parent's place is off the grid).
    assert!(on_step(place[0]), "{answer}");
    let free = point(&snap(&doc, &add, true)["place"]);
    assert!(near(place[1], free[1]), "{answer} {free:?}");
    assert!(!on_step(place[1]), "{answer}");
    let (on_place, on_box) = placed(&mut doc, &add, true);
    assert!(near2(on_place, place), "{on_place:?} {answer}");
    assert!(same_box(&answer["box"], &on_box), "{on_box} {answer}");
    // Snap to Grid off: as placed without the grid, nothing snapped.
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": false}),
    );
    let off = snap(&doc, &add, false);
    assert_eq!(off["snapped"], false, "{off}");
    let (off_place, _) = placed(&mut doc, &add, false);
    assert!(
        near2(point(&off["place"]), off_place),
        "{off} {off_place:?}"
    );
    // A placing click needs its place.
    let wrong = doc.query(
        &json!({"query": "drawing_snap",
                "command": {"cmd": "add_drawing_view", "drawing": "D1", "type": "projected",
                            "parent": 1}})
        .to_string(),
    );
    assert!(wrong.is_err(), "{wrong:?}");
}

#[test]
fn a_viewing_arrows_drag_moves_in_whole_grid_steps() {
    let mut doc = front_view();
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[101.3, 100.0], [101.3, 145.0]], "at": [300, 120]}),
    )["view"]
        .as_u64()
        .unwrap();
    let drag = |by: f64| {
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "arrow_move": {"end": 0, "by": by}})
    };
    // Off: as dragged.
    let off = snap(&doc, &drag(7.3), false);
    assert_eq!(
        off,
        json!({"arrow_move": {"end": 0, "by": 7.3}, "snapped": false})
    );
    grid_on(&mut doc);
    for (by, steps) in [(7.3, 5.0), (8.1, 10.0), (-6.4, -5.0), (1.2, 0.0)] {
        let answer = snap(&doc, &drag(by), false);
        assert_eq!(answer["snapped"], true, "{answer}");
        assert!(near(number(&answer["grid"]), STEP), "{answer}");
        assert_eq!(answer["arrow_move"]["end"], 0, "{answer}");
        assert!(
            near(number(&answer["arrow_move"]["by"]), steps),
            "{by}: {answer}"
        );
    }
    // Free (Shift or Alt): as dragged.
    let free = snap(&doc, &drag(7.3), true);
    assert_eq!(
        free,
        json!({"arrow_move": {"end": 0, "by": 7.3}, "snapped": false})
    );
    // The drop moves it by the answer's steps.
    let answer = snap(&doc, &drag(7.3), false);
    let mut moved = drag(0.0);
    moved["arrow_move"] = answer["arrow_move"].clone();
    command(&mut doc, moved);
    let offsets = view(&doc, id)["arrow_offsets"].clone();
    assert!(near(number(&offsets[0]), 5.0), "{offsets}");
    // A view that is not there, and a drag of nothing.
    for wrong in [
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 9,
               "arrow_move": {"end": 0, "by": 3}}),
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id}),
    ] {
        let refused = doc.query(&json!({"query": "drawing_snap", "command": wrong}).to_string());
        assert!(refused.is_err(), "{wrong}: {refused:?}");
    }
}
