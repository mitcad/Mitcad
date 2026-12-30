// SPDX-License-Identifier: MIT
//! A drafting command's point on a drawing's sheet (mitcad#7453, GitHub
//! mitcad/Mitcad#2045) on the mock kernel: `drafting_snap` with
//! `sheet_snaps` snaps to the points the sheet's Line snaps to on a view
//! (an edge's end, a straight edge's middle, a circle's centre and its
//! quadrants; with a snap typed the nearest of its kind), else puts
//! the point on the drawing's grid while its Snap to Grid is on; an object
//! snap of the paper space goes first, `free` leaves the point where it is
//! and what a drag moves (`except`) is not snapped to. `drafting_pick` with
//! `beside_items` finds a placed symbol and not what the sheet selects as
//! an item of its own.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// Where the symbol is placed: off the grid of 10 mm.
const PLACED: [f64; 2] = [33.0, 31.0];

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A 100 x 100 x 20 block whose top shows its front edge and a hole of
/// radius 4 about (30, 60); drawing D1 with the top view at 1:1 (view 1),
/// Snap to Grid on with a grid of 10 mm, and in the sheet's paper space a
/// line from (20, 80) to (60, 80) and a symbol, a line from its insertion
/// point to 10 right and 4 up, placed at `PLACED`. The symbol's handle.
fn sheet() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 100},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    {
        let rim = [34.0, 60.0, 20.0];
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 20.0],
                end: [100.0, 0.0, 20.0],
            },
        );
        curves.insert(
            names[1].clone(),
            CurveGeometry::Circle {
                center: [30.0, 60.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 4.0,
                start: rim,
                end: rim,
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 10, "snap_grid": true}),
    );
    let symbol = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 4]}
        ]}),
    )["handles"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "sheet": 0, "name": "Mark",
               "base": [0, 0], "handles": symbol, "originals": "delete"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [20, 80], "end": [60, 80]}
        ]}),
    );
    let placed = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "sheet": 0, "block": "Mark",
               "at": PLACED}),
    );
    let handle = placed["handle"].clone();
    (doc, handle)
}

/// Where a point of the block's top is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let drawing = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    let place = point(&drawing["sheets"][0]["views"][0]["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// Where a click at `at` on the sheet lands, with the query's `extra`.
fn snap(doc: &Document<MockKernel>, at: [f64; 2], extra: Value) -> Value {
    let mut asked = json!({"query": "drafting_snap", "drawing": "D1", "sheet": 0, "at": at,
                           "aperture": 3.0});
    if let (Some(asked), Some(extra)) = (asked.as_object_mut(), extra.as_object()) {
        asked.extend(extra.clone());
    }
    query(doc, asked)
}

fn lands(answer: &Value, at: [f64; 2]) -> bool {
    let p = point(&answer["point"]);
    (p[0] - at[0]).hypot(p[1] - at[1]) < 1e-6
}

#[test]
fn a_point_on_a_sheet_snaps_to_its_views_and_its_grid() {
    let (doc, symbol) = sheet();
    let on_sheet = || json!({"sheet_snaps": true});

    // The view's points, each with the snap the marker and the hint show.
    // The front edge's right end: at its left one the mock kernel puts the
    // block's other edges, lines of 1 mm whose middles are nearer.
    for (near, target, kind) in [
        ([99.5, 0.4], [100.0, 0.0], "endpoint"),
        ([50.6, -0.5], [50.0, 0.0], "midpoint"),
        ([30.7, 60.4], [30.0, 60.0], "center"),
        ([30.6, 64.5], [30.0, 64.0], "quadrant"),
    ] {
        let answer = snap(&doc, on_top(&doc, near), on_sheet());
        assert_eq!(answer["snap"], kind, "{answer}");
        assert_eq!(answer["view"], 1, "{answer}");
        assert!(lands(&answer, on_top(&doc, target)), "{answer}");
    }
    // A snap typed takes its own kind though another point is nearer: the
    // hole's top from nearer its centre, its centre from nearer its top.
    for (near, target, kind) in [
        ([30.3, 61.7], [30.0, 64.0], "quadrant"),
        ([30.3, 62.4], [30.0, 60.0], "center"),
    ] {
        let typed = json!({"sheet_snaps": true, "snap": kind});
        let answer = snap(&doc, on_top(&doc, near), typed);
        assert_eq!(answer["snap"], kind, "{answer}");
        assert!(lands(&answer, on_top(&doc, target)), "{answer}");
    }
    // A kind turned off for the query (mitcad#7755): the edge's middle no
    // longer, and near the hole's centre the nearest point of another kind.
    let without = |kind: &str| json!({"sheet_snaps": true, "running_changes": {kind: false}});
    let answer = snap(&doc, on_top(&doc, [50.6, -0.5]), without("midpoint"));
    assert!(answer["snap"].is_null(), "{answer}");
    let by_centre = on_top(&doc, [30.3, 61.7]);
    let answer = snap(&doc, by_centre, on_sheet());
    assert_eq!(answer["snap"], "center", "{answer}");
    let answer = snap(&doc, by_centre, without("center"));
    assert_eq!(answer["snap"], "quadrant", "{answer}");
    assert!(lands(&answer, on_top(&doc, [30.0, 64.0])), "{answer}");
    // Asked without `sheet_snaps` (a script's own query) neither the view
    // nor the grid holds the point.
    let at = on_top(&doc, [99.5, 0.4]);
    let answer = snap(&doc, at, json!({}));
    assert!(
        answer["snap"].is_null() && answer["guide"].is_null() && lands(&answer, at),
        "{answer}"
    );

    // Off every snap the sheet's grid.
    let at = [52.3, 47.1];
    let answer = snap(&doc, at, on_sheet());
    assert_eq!(answer["guide"], "grid", "{answer}");
    assert!(lands(&answer, [50.0, 50.0]), "{answer}");
    // The symbol's own end first; not while a drag moves the symbol.
    let beside = [33.4, 31.2];
    let answer = snap(&doc, beside, on_sheet());
    assert_eq!(answer["snap"], "endpoint", "{answer}");
    assert!(lands(&answer, PLACED), "{answer}");
    let answer = snap(
        &doc,
        beside,
        json!({"sheet_snaps": true, "except": [symbol]}),
    );
    assert_eq!(answer["guide"], "grid", "{answer}");
    assert!(lands(&answer, [30.0, 30.0]), "{answer}");

    // Placed freely: neither the view, the symbol nor the grid.
    for at in [on_top(&doc, [99.5, 0.4]), beside, [52.3, 47.1]] {
        let answer = snap(&doc, at, json!({"sheet_snaps": true, "free": true}));
        assert!(
            answer["snap"].is_null() && answer["guide"].is_null(),
            "{answer}"
        );
        assert!(lands(&answer, at), "{answer}");
    }
}

#[test]
fn only_what_is_no_item_of_the_sheet_is_picked_beside_its_items() {
    let (doc, symbol) = sheet();
    let pick = |at: [f64; 2], beside: bool| {
        query(
            &doc,
            json!({"query": "drafting_pick", "drawing": "D1", "sheet": 0, "at": at, "tolerance": 1.0,
                   "beside_items": beside, "window": [[0, 0], [420, 297]], "pixel": 0.05}),
        )
    };
    // The symbol by its line, with what draws it hovered.
    let found = pick([38.0, 33.0], true);
    assert_eq!(found["entity"]["type"], "INSERT", "{found}");
    assert_eq!(found["entity"]["handle"], symbol, "{found}");
    assert_eq!(
        found["highlight"]["lines"].as_array().map(Vec::len),
        Some(1),
        "{found}"
    );
    // The sheet's own line: an annotation of the sheet.
    assert_eq!(pick([40.0, 80.0], false)["entity"]["type"], "LINE");
    assert!(pick([40.0, 80.0], true)["entity"].is_null());
}
