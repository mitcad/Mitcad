// SPDX-License-Identifier: MIT
//! A linear dimension Parallel to Edge or Perpendicular to Edge
//! (mitcad#5429) through the JSON api, on the mock kernel: a 100 x 60 x 20
//! plate (F2.b0) seen from the top at 1:1, its corner (0, 0) cut by a
//! bevel at 30° from (0, `rise`) to (`RUN`, 0), the case reported (a
//! tilted edge on a bracket). Two dimensions between the plate's corner
//! (100, 60) and the centre of the hole in its middle, neither on the
//! bevel, measure along the bevel and square to it.
//!
//! Their values are the projected distances; the placing preview measures
//! and runs as the placed one; the bevel made steeper (the part changed)
//! and the view turned, they follow; the panel's Direction switches
//! between the two keeping the edge, and Horizontal drops it; a reference
//! edge that is not straight is refused in words; saved and read again
//! they are the same, and with the edge gone from the part a dimension is
//! broken and says why.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type P2 = [f64; 2];

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The bevel's run along the bottom edge (x), mm.
const RUN: f64 = 40.0;

/// The plate's edges among its block's: their places in `names`.
const RIGHT: usize = 0;
const TOP: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;
const BEVEL: usize = 4;
const OTHERS: usize = 5;

/// The two points measured: the right edge's upper end and the hole's
/// centre, in the model's (x, y).
const CORNER: P2 = [100.0, 60.0];
const CENTRE: P2 = [50.0, 30.0];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(ok) => panic!("{command} was not refused: {ok}"),
        Err(e) => e.to_string(),
    }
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

fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn unit(v: P2) -> P2 {
    let length = v[0].hypot(v[1]);
    [v[0] / length, v[1] / length]
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn value(doc: &Document<MockKernel>, id: u64) -> f64 {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(entry.get("error").is_none(), "{entry}");
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

/// The lines the annotation `id` draws (its group `A<id>`), on the sheet.
fn lines(doc: &Document<MockKernel>, id: u64) -> Vec<(P2, P2)> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            Some((point(&line[0]), point(&line[1])))
        })
        .collect()
}

/// Whether the annotation `id` draws a line along `d` (either way) at
/// least `length` long: its dimension line.
fn draws_along(doc: &Document<MockKernel>, id: u64, d: P2, length: f64) -> bool {
    lines(doc, id).iter().any(|(a, b)| {
        let u = sub(*b, *a);
        let l = u[0].hypot(u[1]);
        l >= length - 1e-6 && cross(u, d).abs() <= 1e-6 * l.max(1.0)
    })
}

/// Where the top view puts the model's origin on the sheet.
fn place(doc: &Document<MockKernel>) -> P2 {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the top view");
    point(&view["place"])
}

/// A point of the plate's top on the sheet (1:1, not turned).
fn on_top(doc: &Document<MockKernel>, at: P2) -> P2 {
    let o = place(doc);
    [o[0] + at[0], o[1] + at[1]]
}

/// The bevel's rise up the left edge for its angle (degrees) with the
/// bottom edge.
fn rise_for(degrees: f64) -> f64 {
    RUN * degrees.to_radians().tan()
}

/// The bevel's direction in the view, from its upper end down to the
/// bottom edge.
fn bevel(rise: f64) -> P2 {
    unit([RUN, -rise])
}

/// The two values at a bevel's `rise`: the corner-to-centre distance
/// projected along the bevel and square to it.
fn expected(rise: f64) -> (f64, f64) {
    let u = bevel(rise);
    let d = sub(CENTRE, CORNER);
    (dot(d, u).abs(), cross(u, d).abs())
}

/// The plate's top with its corner (0, 0) cut from (0, `rise`) to
/// (`RUN`, 0); the block's other edges on a hole's circle in its middle.
fn shape(doc: &Document<MockKernel>, names: &[String], rise: f64) {
    let line = |a: P2, b: P2| CurveGeometry::Line {
        start: [a[0], a[1], 20.0],
        end: [b[0], b[1], 20.0],
    };
    let hole = CurveGeometry::Circle {
        center: [CENTRE[0], CENTRE[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius: 5.0,
        start: [CENTRE[0] + 5.0, CENTRE[1], 20.0],
        end: [CENTRE[0] + 5.0, CENTRE[1], 20.0],
    };
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(RIGHT, line([100.0, 0.0], CORNER));
    set(TOP, line(CORNER, [0.0, 60.0]));
    set(BOTTOM, line([RUN, 0.0], [100.0, 0.0]));
    set(LEFT, line([0.0, 60.0], [0.0, rise]));
    set(BEVEL, line([0.0, rise], [RUN, 0.0]));
    for i in OTHERS..names.len() {
        set(i, hole.clone());
    }
}

/// The plate's block edges' names, its geometry listed.
fn names_of(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() > OTHERS, "{names:?}");
    names
}

/// The plate beveled at 30° and Drawing1's top view of it at 1:1 (view 1):
/// the document and the edges' names.
fn plate() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let names = names_of(&doc);
    shape(&doc, &names, rise_for(30.0));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, names)
}

/// The command adding a dimension between the corner and the hole's
/// centre `along` a direction, its reference edge `reference`, placed
/// beside the plate.
fn add(doc: &Document<MockKernel>, names: &[String], along: &str, reference: Value) -> Value {
    json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
           "picks": [{"body": "F2.b0", "edge": names[RIGHT], "point": "end"},
                     {"body": "F2.b0", "edge": names[OTHERS], "point": "center"}],
           "along": along, "reference": reference,
           "at": on_top(doc, [120.0, 80.0])})
}

#[test]
fn dimensions_along_and_square_to_a_beveled_edge_follow_the_part_and_the_view() {
    let (mut doc, names) = plate();
    let rise = rise_for(30.0);
    let (along, across) = expected(rise);
    // Not the corners' distance along either axis or between them.
    assert!(!near(along, 50.0) && !near(across, 30.0) && !near(across, 50.0));

    // The third click of the Dimension tool: a straight edge, whole.
    let middle = on_top(&doc, [RUN / 2.0, rise / 2.0]);
    let clicked = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "type": "linear",
               "want": "line", "at": middle}),
    );
    assert_eq!(clicked["pick"]["edge"], names[BEVEL].as_str(), "{clicked}");
    assert!(clicked["pick"].get("point").is_none(), "{clicked}");

    // The placing preview measures and runs as the placed one.
    let edge = json!({"body": "F2.b0", "edge": names[BEVEL]});
    let preview = query(
        &doc,
        json!({"query": "drawing_snap", "free": true,
               "command": add(&doc, &names, "parallel_to_edge", edge.clone())}),
    );
    assert_eq!(preview["type"], "linear", "{preview}");
    assert_eq!(preview["along"], "parallel_to_edge", "{preview}");
    let direction = point(&preview["direction"]);
    assert!(near(cross(direction, bevel(rise)), 0.0), "{preview}");
    assert!(near(preview["value"].as_f64().unwrap(), along), "{preview}");

    // Placed: the edge as a pick, and as a click on it.
    let adding = add(&doc, &names, "parallel_to_edge", edge.clone());
    let parallel = command(&mut doc, adding)["annotation"].as_u64().unwrap();
    let adding = add(&doc, &names, "perpendicular_to_edge", json!(middle));
    let perpendicular = command(&mut doc, adding)["annotation"].as_u64().unwrap();
    for id in [parallel, perpendicular] {
        let entry = annotation(&doc, id);
        assert_eq!(entry["reference"]["edge"], names[BEVEL].as_str(), "{entry}");
        assert!(entry["reference"].get("point").is_none(), "{entry}");
        assert!(entry.get("turn").is_none(), "{entry}");
    }
    assert!(near(value(&doc, parallel), along), "{along}");
    assert!(near(value(&doc, perpendicular), across), "{across}");
    let u = bevel(rise);
    assert!(draws_along(&doc, parallel, u, along));
    assert!(draws_along(&doc, perpendicular, [-u[1], u[0]], across));

    // 1. The part changed: the bevel at 45°. Both follow it.
    let steeper = rise_for(45.0);
    shape(&doc, &names, steeper);
    let (along, across) = expected(steeper);
    assert!(near(value(&doc, parallel), along), "the part changed");
    assert!(near(value(&doc, perpendicular), across), "the part changed");
    let u = bevel(steeper);
    assert!(draws_along(&doc, parallel, u, along));
    assert!(draws_along(&doc, perpendicular, [-u[1], u[0]], across));

    // 2. The view turned a quarter: the same values, drawn turned with the
    // bevel, with no turn of their own.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    for id in [parallel, perpendicular] {
        let entry = annotation(&doc, id);
        assert!(entry.get("turn").is_none(), "{entry}");
        assert_eq!(entry["reference"]["edge"], names[BEVEL].as_str(), "{entry}");
    }
    assert_eq!(annotation(&doc, parallel)["along"], "parallel_to_edge");
    assert!(near(value(&doc, parallel), along), "the view turned");
    assert!(near(value(&doc, perpendicular), across), "the view turned");
    // A quarter turn either way puts the bevel's direction square to where
    // it was.
    assert!(draws_along(&doc, parallel, [-u[1], u[0]], along));
    assert!(draws_along(&doc, perpendicular, u, across));
    command(&mut doc, json!({"cmd": "undo"}));

    // 3. Direction switched between the two keeps the edge; Horizontal
    // drops it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": parallel,
               "along": "perpendicular_to_edge"}),
    );
    let entry = annotation(&doc, parallel);
    assert_eq!(entry["reference"]["edge"], names[BEVEL].as_str(), "{entry}");
    assert!(near(value(&doc, parallel), across));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": parallel,
               "along": "horizontal"}),
    );
    let entry = annotation(&doc, parallel);
    assert!(entry.get("reference").is_none(), "{entry}");
    assert!(near(value(&doc, parallel), 50.0), "{entry}");
    // Back to an edge's direction without an edge: refused in words.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": parallel,
               "along": "parallel_to_edge"}),
    );
    assert!(why.contains("needs that edge"), "{why}");
    // With a new one given, it measures along it again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": parallel,
               "along": "parallel_to_edge", "reference": edge}),
    );
    assert!(near(value(&doc, parallel), along));

    // 4. A reference that is not straight, or with no edge there: refused
    // in words.
    let round = json!({"body": "F2.b0", "edge": names[OTHERS]});
    let adding = add(&doc, &names, "parallel_to_edge", round);
    let why = refused(&mut doc, adding);
    assert!(why.contains("not straight"), "{why}");
    let nothing = json!(on_top(&doc, [70.0, 45.0]));
    let adding = add(&doc, &names, "parallel_to_edge", nothing);
    let why = refused(&mut doc, adding);
    assert!(why.contains("no straight edge there"), "{why}");
    // An ordinate takes the view's x or y only.
    let mut ordinate = add(
        &doc,
        &names,
        "parallel_to_edge",
        json!({"body": "F2.b0", "edge": names[BEVEL]}),
    );
    ordinate["type"] = json!("ordinate");
    let why = refused(&mut doc, ordinate);
    assert!(why.contains("x or y"), "{why}");

    // 5. Saved and read again: the same; the bevel's edge gone from the
    // part (its name no longer found), the dimension is broken and says
    // why, the other one is not.
    let saved = doc.to_json();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["drawings"][0]["sheets"][0]["views"][0]["annotations"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["id"] == perpendicular)
        .unwrap();
    assert_eq!(stored["along"], "perpendicular_to_edge", "{stored}");
    assert_eq!(
        stored["reference"]["edge"],
        names[BEVEL].as_str(),
        "{stored}"
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // The same edge of a feature the part does not have: not found.
    let missing = names[BEVEL].replace("F2", "F7");
    assert_ne!(missing, names[BEVEL]);
    stored["reference"]["edge"] = json!(missing);
    let mut gone = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    // A loaded document has its bodies once it is recomputed.
    gone.kernel().lists_geometry.set(true);
    command(&mut gone, json!({"cmd": "recompute"}));
    let names = names_of(&gone);
    shape(&gone, &names, steeper);
    let broken = annotation(&gone, perpendicular);
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(
        broken["error"]
            .as_str()
            .is_some_and(|e| e.contains("reference edge")),
        "{broken}"
    );
    // The other one, on edges still there, is drawn.
    assert!(near(value(&gone, parallel), along));
}

/// Re-attach with the Type Parallel to Edge or Perpendicular to Edge
/// (mitcad#5674, GitHub #1771): a horizontal dimension between the corner
/// and the hole's centre takes the same picks again with `along` and the
/// bevel as its `reference` in one `edit_drawing_annotation`, one undo
/// step, and measures along the bevel or square to it; a radius re-attached
/// so becomes such a linear dimension.
#[test]
fn a_dimension_re_attached_takes_an_edge_direction_in_one_edit() {
    let (mut doc, names) = plate();
    let (along, across) = expected(rise_for(30.0));
    let picks = json!([{"body": "F2.b0", "edge": names[RIGHT], "point": "end"},
                       {"body": "F2.b0", "edge": names[OTHERS], "point": "center"}]);
    let beside = on_top(&doc, [120.0, 80.0]);
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": picks, "along": "horizontal", "at": beside}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert!(near(value(&doc, id), 50.0));
    let edge = json!({"body": "F2.b0", "edge": names[BEVEL]});
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "picks": picks, "type": "linear", "along": "parallel_to_edge",
               "reference": edge}),
    );
    let entry = annotation(&doc, id);
    assert_eq!(entry["along"], "parallel_to_edge", "{entry}");
    assert_eq!(entry["reference"]["edge"], names[BEVEL].as_str(), "{entry}");
    assert!(near(value(&doc, id), along), "{entry}");
    // One step: undone, horizontal again without an edge.
    command(&mut doc, json!({"cmd": "undo"}));
    let entry = annotation(&doc, id);
    assert!(entry.get("reference").is_none(), "{entry}");
    assert!(near(value(&doc, id), 50.0), "{entry}");

    // A radius of the hole re-attached to the corner and the centre, square
    // to the bevel: a linear dimension with the bevel as its edge.
    let inside = on_top(&doc, [70.0, 50.0]);
    let radius = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "radius",
               "picks": [{"body": "F2.b0", "edge": names[OTHERS]}], "at": inside}),
    )["annotation"]
        .as_u64()
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": radius,
               "picks": picks, "type": "linear", "along": "perpendicular_to_edge",
               "reference": edge}),
    );
    let entry = annotation(&doc, radius);
    assert_eq!(entry["type"], "linear", "{entry}");
    assert_eq!(entry["along"], "perpendicular_to_edge", "{entry}");
    assert_eq!(entry["reference"]["edge"], names[BEVEL].as_str(), "{entry}");
    assert!(near(value(&doc, radius), across), "{entry}");
}
