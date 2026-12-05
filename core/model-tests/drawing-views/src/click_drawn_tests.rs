// SPDX-License-Identifier: MIT
//! What a plain click of a drawing's annotation tools takes (mitcad#3175,
//! GitHub mitcad/Mitcad#1098) on the mock kernel: only what the view draws.
//! By a small hole seen end on, no click takes a point the view does not
//! draw (the hole's centre without a centre mark, its rim points, a point
//! of an edge seen end on there, as a hole's seam is), with or without a
//! first pick: the hole's circle is taken, and a dimension from an edge to
//! it measures to its centre. A centre the view marks is taken where it
//! is. A press held still lists the undrawn points too, and a dimension
//! to one of them made from the list keeps it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hole's centre and radius on the block's top.
const HOLE: [f64; 2] = [20.0, 15.0];
const RIM: f64 = 1.5;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

/// A 40 x 30 x 20 block (F2.b0) seen in the top view (view 2: the model's
/// x and y at 1:1) of a drawing whose front view is view 1. Its edges: 0
/// the top's front edge (y 0), 1 a hole's circle of radius 1.5 at (20, 15)
/// on the top, whole (so small on the sheet that its centre and its rim
/// lie within a point's reach of one another), 2 an upright line from the
/// hole's rim at (21.5, 15) down to the bottom, seen end on from above as
/// a hole's seam is. The view draws none of the hole's lines but its
/// circle, and no centre mark (the mock's view draws the block's box).
fn holed() -> (Document<MockKernel>, Vec<String>) {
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
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    let rim = [HOLE[0] + RIM, HOLE[1], 20.0];
    let curves = [
        line([0.0, 0.0, 20.0], [40.0, 0.0, 20.0]),
        CurveGeometry::Circle {
            center: [HOLE[0], HOLE[1], 20.0],
            normal: [0.0, 0.0, 1.0],
            radius: RIM,
            start: rim,
            end: rim,
        },
        line(rim, [rim[0], rim[1], 0.0]),
    ];
    {
        let mut edge_curves = doc.kernel().edge_curves.borrow_mut();
        for (name, curve) in names.iter().zip(curves) {
            edge_curves.insert(name.clone(), curve);
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, names)
}

/// Where a point of the block's top (the top view's) is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 2)
        .cloned()
        .expect("the top view");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// What a click of the Dimension tool's Auto at a point of the top takes,
/// after a first pick clicked at `from` (a sheet point) when given; with
/// `choices`, what a press held still there lists.
fn pick(doc: &Document<MockKernel>, at: [f64; 2], from: Option<[f64; 2]>, choices: bool) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 2,
                           "at": on_top(doc, at)});
    if let Some(from) = from {
        asked["from"] = json!(from);
    }
    if choices {
        asked["choices"] = json!(true);
    }
    query(doc, asked)
}

/// A dimension whose picks choose its type, of these picks, placed right
/// of the block (vertical); its annotation.
fn dimension(doc: &mut Document<MockKernel>, picks: Value) -> Value {
    let at = on_top(&*doc, [50.0, 8.0]);
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "dimension",
               "picks": picks, "at": at}),
    );
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

#[test]
fn no_plain_click_by_a_small_hole_takes_a_point_the_view_does_not_draw() {
    let (mut doc, names) = holed();
    let front = pick(&doc, [5.0, 0.0], None, false);
    assert_eq!(front["pick"]["edge"], names[0].as_str(), "{front}");
    assert_eq!(front["seen"], "line", "{front}");
    // Every click within 3 of the hole's centre, as the first pick and as
    // the second (with the rim points along the line from the first):
    // the hole's circle, whole; never its centre (no mark), a rim point
    // nor the upright edge's end on the rim.
    let from = on_top(&doc, [5.0, 0.0]);
    for first in [None, Some(from)] {
        for i in -6..=6 {
            for j in -6..=6 {
                let at = [HOLE[0] + 0.5 * f64::from(i), HOLE[1] + 0.5 * f64::from(j)];
                let answer = pick(&doc, at, first, false);
                let taken = &answer["pick"];
                assert_eq!(taken["edge"], names[1].as_str(), "{at:?}: {answer}");
                assert!(taken.get("point").is_none(), "{at:?}: {answer}");
                assert!(taken.get("extreme").is_none(), "{at:?}: {answer}");
                assert_eq!(answer["seen"], "circle", "{at:?}: {answer}");
            }
        }
    }
    // The front edge to the circle: its centre's distance, 15.
    let circle = pick(&doc, [HOLE[0] + 0.3, HOLE[1] + 0.2], Some(from), false);
    let entry = dimension(&mut doc, json!([front["pick"], circle["pick"]]));
    assert!(near(entry["value"].as_f64().unwrap(), 15.0), "{entry}");
}

#[test]
fn a_centre_the_view_marks_is_taken_by_a_click() {
    let (mut doc, names) = holed();
    // A centre mark on the hole: the view draws its lines through the
    // centre, and a click by the centre takes it.
    let rim = on_top(&doc, [HOLE[0] + RIM, HOLE[1]]);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2,
               "type": "center_mark", "picks": [rim]}),
    );
    let centre = pick(&doc, [HOLE[0] + 0.3, HOLE[1] + 0.2], None, false);
    assert_eq!(centre["pick"]["edge"], names[1].as_str(), "{centre}");
    assert_eq!(centre["pick"]["point"], "center", "{centre}");
    assert_eq!(centre["seen"], "point", "{centre}");
    assert!(
        near(point(&centre["at"])[0], on_top(&doc, HOLE)[0])
            && near(point(&centre["at"])[1], on_top(&doc, HOLE)[1]),
        "{centre}"
    );
    let front = pick(&doc, [5.0, 0.0], None, false);
    let entry = dimension(&mut doc, json!([front["pick"], centre["pick"]]));
    assert!(near(entry["value"].as_f64().unwrap(), 15.0), "{entry}");
}

#[test]
fn a_held_press_lists_the_points_a_click_does_not_take() {
    let (mut doc, names) = holed();
    let front = pick(&doc, [5.0, 0.0], None, false);
    let from = on_top(&doc, [5.0, 0.0]);
    // Held on the rim where the upright edge is seen end on, as the second
    // pick: the click's own pick (the circle) first, then the centre, the
    // rim point along the line from the first pick and the upright edge's
    // point, in words a seam's or a rim point's.
    let held = pick(&doc, [HOLE[0] + RIM, HOLE[1]], Some(from), true);
    assert_eq!(held["pick"]["edge"], names[1].as_str(), "{held}");
    assert!(held["pick"].get("point").is_none(), "{held}");
    let choices = held["choices"]
        .as_array()
        .unwrap_or_else(|| panic!("no choices: {held}"))
        .clone();
    assert_eq!(choices[0]["pick"], held["pick"], "{held}");
    let centre = choices
        .iter()
        .find(|c| c["pick"]["point"] == "center")
        .unwrap_or_else(|| panic!("no centre listed: {held}"));
    assert_eq!(centre["pick"]["edge"], names[1].as_str(), "{centre}");
    let rim = choices
        .iter()
        .find(|c| c["pick"].get("extreme").is_some())
        .unwrap_or_else(|| panic!("no rim point listed: {held}"))
        .clone();
    assert_eq!(rim["rim"], true, "{rim}");
    assert_eq!(rim["pick"]["edge"], names[1].as_str(), "{rim}");
    assert!(
        choices
            .iter()
            .any(|c| c["pick"]["edge"] == names[2].as_str()),
        "the upright edge not listed: {held}"
    );
    // The rim point chosen: the dimension measures to it, above the
    // centre's height, and keeps it as it was picked.
    let expected = point(&rim["at"])[1] - on_top(&doc, [0.0, 0.0])[1];
    assert!(expected > HOLE[1] + 0.5, "{rim}");
    let entry = dimension(&mut doc, json!([front["pick"], rim["pick"]]));
    assert!(near(entry["value"].as_f64().unwrap(), expected), "{entry}");
    assert_eq!(entry["picks"][1]["edge"], names[1].as_str(), "{entry}");
    assert!(entry["picks"][1]["extreme"].is_array(), "{entry}");
    // A dimension to the unmarked centre, its reference given as stored:
    // still made and measured.
    let entry = dimension(&mut doc, json!([front["pick"], centre["pick"]]));
    assert!(near(entry["value"].as_f64().unwrap(), 15.0), "{entry}");
    assert_eq!(entry["picks"][1]["point"], "center", "{entry}");
}
