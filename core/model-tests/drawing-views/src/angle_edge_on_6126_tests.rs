// SPDX-License-Identifier: MIT
//! An angle on a circle seen edge on (mitcad#6126, GitHub
//! mitcad/Mitcad#1873) on the mock kernel: a flange's end with a corner
//! round, whose arc a side view draws as a straight line, and the other
//! flange's inner edge make a 90 degree angle, picked with the Dimension
//! tool's Type Angle and with its Auto and listed by a held press; a hole's
//! rim seen from the side does too. The angle follows the arc by its name.
//! Unchanged: one such circle alone, parallel lines (a linear dimension),
//! a circle seen end on and one seen tilted, an ellipse, which make no
//! angle.

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The bottom flange's upper face, in the front view's height (z).
const FLANGE_Z: f64 = 2.0;
/// The other flange's inner face (x).
const INNER_X: f64 = 38.0;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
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

/// The part's edges by their names.
struct Edges {
    /// The corner round's arc in the plane z [`FLANGE_Z`], a quarter from
    /// (0, `radius`) to (`radius`, 0): the front view draws it from x 0 to
    /// `radius`.
    round: String,
    /// The bottom flange's straight edge that runs on from the arc.
    flange: String,
    /// The other flange's inner edge, upright at x [`INNER_X`].
    inner: String,
    /// A hole's rim of radius 3 about (25, 20) in the arc's plane.
    hole: String,
    /// A circle in a plane that leans 45 degrees to the front view's line
    /// of sight, about (20, 0, 14): drawn as an ellipse.
    tilted: String,
}

/// A 40 x 30 x 20 block (F2.b0) whose edges stand for a folded L's: those
/// of [`Edges`], the others far away; the arc's radius `radius`.
fn set_edges(doc: &Document<MockKernel>, radius: f64) -> Edges {
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() > 5, "{names:?}");
    let z = FLANGE_Z;
    let whole = |center: [f64; 3], normal: [f64; 3], radius: f64| CurveGeometry::Circle {
        center,
        normal,
        radius,
        start: [center[0] + radius, center[1], center[2]],
        end: [center[0] + radius, center[1], center[2]],
    };
    let curves = [
        CurveGeometry::Circle {
            center: [radius, radius, z],
            normal: [0.0, 0.0, 1.0],
            radius,
            start: [0.0, radius, z],
            end: [radius, 0.0, z],
        },
        CurveGeometry::Line {
            start: [radius, 0.0, z],
            end: [INNER_X - 3.0, 0.0, z],
        },
        CurveGeometry::Line {
            start: [INNER_X, 0.0, z + 3.0],
            end: [INNER_X, 0.0, 20.0],
        },
        whole([25.0, 20.0, z], [0.0, 0.0, 1.0], 3.0),
        whole([20.0, 0.0, 14.0], [0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2], 4.0),
    ];
    let mut set = doc.kernel().edge_curves.borrow_mut();
    for (i, name) in names.iter().enumerate() {
        let far = 300.0 + 5.0 * i as f64;
        set.insert(
            name.clone(),
            curves.get(i).cloned().unwrap_or(CurveGeometry::Line {
                start: [far, 300.0, 300.0],
                end: [far + 1.0, 300.0, 300.0],
            }),
        );
    }
    Edges {
        round: names[0].clone(),
        flange: names[1].clone(),
        inner: names[2].clone(),
        hole: names[3].clone(),
        tilted: names[4].clone(),
    }
}

/// The part with a drawing on A3: a front view (view 1: the model's x and
/// z) and a top view (view 2: x and y), both at 1:1.
fn part() -> (Document<MockKernel>, Edges) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": block(20.0)},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let edges = set_edges(&doc, 8.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for (direction, at) in [("front", [100, 90]), ("top", [100, 210])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": direction, "at": at, "scale": "1:1"}),
        );
    }
    (doc, edges)
}

fn block(height: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": height}, "operation": "new_body"})
}

/// Where a point of a view at 1:1 is on the sheet.
fn on_view(doc: &Document<MockKernel>, id: u64, at: [f64; 2]) -> [f64; 2] {
    let views = sheet(doc)["views"].clone();
    let view = views
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}"));
    [
        view["place"][0].as_f64().unwrap() + at[0],
        view["place"][1].as_f64().unwrap() + at[1],
    ]
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

/// What a click on a view picks, with a type or with the Dimension tool's
/// Auto.
fn pick(doc: &Document<MockKernel>, view: u64, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": view,
                           "at": on_view(doc, view, at), "choices": true});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// A dimension of `kind` on the front view, placed at a point of it.
fn add(doc: &mut Document<MockKernel>, kind: &str, picks: Value, placed: [f64; 2]) -> Value {
    let at = on_view(doc, 1, placed);
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": kind,
               "picks": picks, "at": at}),
    );
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn assert_right_angle(entry: &Value) {
    assert_eq!(entry["type"], "angle", "{entry}");
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), FRAC_PI_2), "{entry}");
}

/// Clicks: on the arc's drawn line, and on the inner edge.
const ON_ROUND: [f64; 2] = [4.0, FLANGE_Z];
const ON_INNER: [f64; 2] = [INNER_X, 12.0];
/// Between the two flanges.
const INSIDE: [f64; 2] = [28.0, 12.0];

#[test]
fn a_corner_rounds_arc_seen_edge_on_makes_the_angle_by_type_and_by_auto() {
    let (mut doc, edges) = part();
    // Type Angle and Auto pick the arc, still named a circle seen edge on;
    // a held press lists it first.
    for kind in [Some("angle"), None] {
        let picked = pick(&doc, 1, ON_ROUND, kind);
        assert_eq!(
            picked["pick"]["edge"],
            edges.round.as_str(),
            "{kind:?}: {picked}"
        );
        assert_eq!(picked["seen"], "circle", "{picked}");
        assert_eq!(picked["edge_on"], true, "{picked}");
        assert_eq!(
            picked["choices"][0]["pick"]["edge"],
            edges.round.as_str(),
            "{picked}"
        );
    }
    let clicks = json!([on_view(&doc, 1, ON_ROUND), on_view(&doc, 1, ON_INNER)]);
    for kind in ["angle", "dimension"] {
        let entry = add(&mut doc, kind, clicks.clone(), INSIDE);
        assert_right_angle(&entry);
        assert_eq!(
            entry["picks"][0]["edge"],
            edges.round.as_str(),
            "{kind}: {entry}"
        );
    }
    // A hole's rim seen from the side, by its pick, either way round.
    for picks in [
        json!([edge(&edges.hole), edge(&edges.inner)]),
        json!([edge(&edges.inner), edge(&edges.hole)]),
    ] {
        assert_right_angle(&add(&mut doc, "dimension", picks, INSIDE));
    }
}

#[test]
fn a_held_press_of_the_angle_type_lists_an_arc_beside_a_nearer_edge() {
    let (doc, edges) = part();
    // On the flange's straight edge, 1.5 mm past the arc's end: the edge
    // is picked, the arc listed after it.
    let picked = pick(&doc, 1, [9.5, FLANGE_Z], Some("angle"));
    assert_eq!(picked["pick"]["edge"], edges.flange.as_str(), "{picked}");
    let listed = picked["choices"].as_array().expect("a pick list");
    assert!(
        listed
            .iter()
            .any(|c| c["pick"]["edge"] == edges.round.as_str()),
        "{picked}"
    );
}

#[test]
fn the_angle_follows_the_arc_when_the_part_changes_and_flips() {
    let (mut doc, _) = part();
    let clicks = json!([on_view(&doc, 1, ON_ROUND), on_view(&doc, 1, ON_INNER)]);
    let id = add(&mut doc, "angle", clicks, INSIDE)["id"].clone();
    // The part taller and its corner round larger.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": block(25.0)}),
    );
    let edges = set_edges(&doc, 12.0);
    let entry = annotation(&doc, &id);
    assert_right_angle(&entry);
    assert_eq!(entry["picks"][0]["edge"], edges.round.as_str(), "{entry}");
    // Flip to Supplementary Angle: the sector beside it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "supplementary": true}),
    );
    let entry = annotation(&doc, &id);
    assert_right_angle(&entry);
    assert!(
        entry["reverse_a"] == true || entry["reverse_b"] == true,
        "{entry}"
    );
}

#[test]
fn a_circle_alone_parallel_lines_and_circles_not_edge_on_make_no_angle() {
    let (mut doc, edges) = part();
    // Alone: an arc's radius, a whole circle's diameter, as before.
    let alone = add(&mut doc, "dimension", json!([edge(&edges.round)]), INSIDE);
    assert_eq!(alone["type"], "radius", "{alone}");
    let alone = add(&mut doc, "dimension", json!([edge(&edges.hole)]), INSIDE);
    assert_eq!(alone["type"], "diameter", "{alone}");
    // On one line with the straight edge: a linear dimension, and no angle.
    let along = json!([edge(&edges.hole), edge(&edges.flange)]);
    let linear = add(&mut doc, "dimension", along.clone(), INSIDE);
    assert_eq!(linear["type"], "linear", "{linear}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "angle",
               "picks": along}),
    );
    assert!(error.contains("parallel"), "{error}");

    // Seen tilted it is an ellipse: not picked for an angle at its own
    // outline's side, a linear dimension by Auto, refused as an angle.
    let side = [24.0, 14.0];
    let any = pick(&doc, 1, side, Some("diameter"));
    assert_eq!(any["pick"]["edge"], edges.tilted.as_str(), "{any}");
    let straight = pick(&doc, 1, side, Some("angle"));
    assert!(straight["pick"].is_null(), "{straight}");
    assert!(straight.get("choices").is_none(), "{straight}");
    let tilted = json!([edge(&edges.tilted), edge(&edges.inner)]);
    let linear = add(&mut doc, "dimension", tilted.clone(), INSIDE);
    assert_eq!(linear["type"], "linear", "{linear}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "angle",
               "picks": tilted}),
    );
    assert!(error.contains("two straight edges"), "{error}");

    // Seen end on, in the top view, a hole's rim is a circle: a click on
    // it for an angle never picks it (its centre mark's line at most).
    let rim = pick(&doc, 2, [28.0, 20.0], Some("angle"));
    assert_ne!(rim["seen"], "circle", "{rim}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "angle",
               "picks": [edge(&edges.hole), edge(&edges.flange)]}),
    );
    assert!(error.contains("two straight edges"), "{error}");
}
