// SPDX-License-Identifier: MIT
//! An angle on a free-form edge the view draws as a straight line
//! (mitcad#6832, GitHub mitcad/Mitcad#1965) on the mock kernel: a corner cut
//! round on a flat flange's plane and projected onto a bent flange is an
//! ellipse there, which a view along the bend draws as its chord. That edge
//! and the flat flange's make an angle, picked with the Dimension tool's
//! Type Angle and with its Auto and listed by a held press; the angle
//! follows the edge by its name. Unchanged: a parallel pair (a linear
//! dimension), and a spline the view draws curved, as the corner's edge
//! itself is seen from above, which make no angle.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Where the flanges' edges meet in the front view (x, z).
const CORNER: [f64; 2] = [20.0, 16.0];
/// How much the bent flange falls along x away from the corner.
const SLOPE: f64 = 0.8;
/// The curved spline's height.
const WAVY_Z: f64 = 4.0;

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
    /// The flat flange's edge, along x from the corner.
    flat: String,
    /// The bent flange's straight edge, x 10 to 19.
    bent: String,
    /// The corner cut's edge on the bent flange, x 2 to 10.
    cut: String,
    /// An edge of the bent flange's other face, parallel to it.
    beside: String,
    /// A spline the front view draws as an S.
    wavy: String,
}

fn free_form(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Other {
        kind: "ellipse".to_owned(),
        start,
        end,
    }
}

/// The height of the bent flange's edge at `x`.
fn on_bent(x: f64, slope: f64) -> f64 {
    CORNER[1] + slope * (x - CORNER[0])
}

/// A 40 x 30 x 20 block (F2.b0) whose edges stand for a bent sheet's: those
/// of [`Edges`], the others far away; the bent flange falling by `slope`,
/// the corner cut round with radius 8 seen from above.
fn set_edges(doc: &Document<MockKernel>, slope: f64) -> Edges {
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() > 5, "{names:?}");
    let z = |x: f64| on_bent(x, slope);
    let cut: Vec<[f64; 3]> = (0..=12)
        .map(|i| {
            let (s, c) = (f64::from(i) * PI / 24.0).sin_cos();
            let x = 10.0 - 8.0 * s;
            [x, 8.0 - 8.0 * c, z(x)]
        })
        .collect();
    let wavy = vec![
        [24.0, 0.0, WAVY_Z],
        [27.0, 0.0, WAVY_Z + 1.0],
        [30.0, 0.0, WAVY_Z],
        [33.0, 0.0, WAVY_Z - 1.0],
        [36.0, 0.0, WAVY_Z],
    ];
    let curves = [
        CurveGeometry::Line {
            start: [CORNER[0] + 1.0, 0.0, CORNER[1]],
            end: [38.0, 0.0, CORNER[1]],
        },
        CurveGeometry::Line {
            start: [19.0, 0.0, z(19.0)],
            end: [10.0, 0.0, z(10.0)],
        },
        free_form(cut[0], cut[cut.len() - 1]),
        CurveGeometry::Line {
            start: [19.0, 0.0, z(19.0) - 5.0],
            end: [12.0, 0.0, z(12.0) - 5.0],
        },
        free_form(wavy[0], wavy[wavy.len() - 1]),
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
    let mut points = doc.kernel().curve_points.borrow_mut();
    points.insert(names[2].clone(), cut);
    points.insert(names[4].clone(), wavy);
    Edges {
        flat: names[0].clone(),
        bent: names[1].clone(),
        cut: names[2].clone(),
        beside: names[3].clone(),
        wavy: names[4].clone(),
    }
}

fn block(height: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": height}, "operation": "new_body"})
}

/// The part with a drawing on A3: a front view along the bend (view 1: the
/// model's x and z) and a top view (view 2: x and y), both at 1:1.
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
    let edges = set_edges(&doc, SLOPE);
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
/// Auto, and what a held press lists there.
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

/// An angle on `view` with these picks, refused in words.
fn refused_angle(doc: &mut Document<MockKernel>, view: u64, picks: Value) -> String {
    refused(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view, "type": "angle",
               "picks": picks}),
    )
}

fn assert_angle(entry: &Value, expected: f64) {
    assert_eq!(entry["type"], "angle", "{entry}");
    assert_eq!(entry["broken"], false, "{entry}");
    let value = entry["value"].as_f64().unwrap();
    assert!((value - expected).abs() < 1e-6, "{expected}: {entry}");
}

/// A click on the cut's drawn line.
fn on_cut() -> [f64; 2] {
    [5.5, on_bent(5.5, SLOPE)]
}
/// A click on the flat flange's edge.
const ON_FLAT: [f64; 2] = [30.0, CORNER[1]];
/// Below the corner, between the flanges' far ends.
const BELOW: [f64; 2] = [24.0, 8.0];
/// Between the bent flange and the flat one's line run on past the corner.
const ASIDE: [f64; 2] = [8.0, 13.0];

#[test]
fn a_corner_cut_drawn_straight_makes_the_angle_by_type_and_by_auto() {
    let (mut doc, edges) = part();
    // Type Angle and Auto pick the cut's edge, a line for the hover's words;
    // a held press lists it first.
    for kind in [Some("angle"), None] {
        let picked = pick(&doc, 1, on_cut(), kind);
        assert_eq!(
            picked["pick"]["edge"],
            edges.cut.as_str(),
            "{kind:?}: {picked}"
        );
        assert_eq!(picked["seen"], "line", "{picked}");
        assert!(picked.get("edge_on").is_none(), "{picked}");
        assert_eq!(
            picked["choices"][0]["pick"]["edge"],
            edges.cut.as_str(),
            "{picked}"
        );
    }
    let falls = SLOPE.atan();
    let clicks = json!([on_view(&doc, 1, ON_FLAT), on_view(&doc, 1, on_cut())]);
    for kind in ["angle", "dimension"] {
        let entry = add(&mut doc, kind, clicks.clone(), BELOW);
        assert_angle(&entry, PI - falls);
        assert_eq!(
            entry["picks"][1]["edge"],
            edges.cut.as_str(),
            "{kind}: {entry}"
        );
        // Placed in the sector beside it.
        assert_angle(&add(&mut doc, kind, clicks.clone(), ASIDE), falls);
    }
    // By their picks, the cut's edge first.
    let picks = json!([edge(&edges.cut), edge(&edges.flat)]);
    assert_angle(&add(&mut doc, "dimension", picks, BELOW), PI - falls);
}

#[test]
fn a_held_press_of_the_angle_type_lists_the_cut_beside_the_straight_edge() {
    let (doc, edges) = part();
    // On the bent flange's straight edge, a little off the cut's end.
    let picked = pick(&doc, 1, [11.5, on_bent(11.5, SLOPE)], Some("angle"));
    assert_eq!(picked["pick"]["edge"], edges.bent.as_str(), "{picked}");
    let listed = picked["choices"].as_array().expect("a pick list");
    assert!(
        listed
            .iter()
            .any(|c| c["pick"]["edge"] == edges.cut.as_str()),
        "{picked}"
    );
}

#[test]
fn the_angle_follows_the_cut_when_the_flange_bends_otherwise() {
    let (mut doc, _) = part();
    let clicks = json!([on_view(&doc, 1, ON_FLAT), on_view(&doc, 1, on_cut())]);
    let id = add(&mut doc, "angle", clicks, BELOW)["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": block(25.0)}),
    );
    let edges = set_edges(&doc, 0.5);
    let entry = annotation(&doc, &id);
    assert_angle(&entry, PI - 0.5_f64.atan());
    assert_eq!(entry["picks"][1]["edge"], edges.cut.as_str(), "{entry}");
}

#[test]
fn a_parallel_pair_stays_linear_and_a_curved_spline_makes_no_angle() {
    let (mut doc, edges) = part();
    // Parallel: a linear dimension, and no angle.
    let along = json!([edge(&edges.cut), edge(&edges.beside)]);
    let linear = add(&mut doc, "dimension", along.clone(), [4.0, 14.0]);
    assert_eq!(linear["type"], "linear", "{linear}");
    let error = refused_angle(&mut doc, 1, along);
    assert!(error.contains("parallel"), "{error}");

    // The spline drawn as an S: Auto picks it on its chord, Type Angle
    // finds nothing there; a linear dimension by Auto, refused as an angle.
    let on_wavy = [30.0, WAVY_Z];
    let any = pick(&doc, 1, on_wavy, None);
    assert_eq!(any["pick"]["edge"], edges.wavy.as_str(), "{any}");
    let straight = pick(&doc, 1, on_wavy, Some("angle"));
    assert!(straight["pick"].is_null(), "{straight}");
    assert!(straight.get("choices").is_none(), "{straight}");
    let curved = json!([edge(&edges.wavy), edge(&edges.bent)]);
    let linear = add(&mut doc, "dimension", curved.clone(), BELOW);
    assert_eq!(linear["type"], "linear", "{linear}");
    let error = refused_angle(&mut doc, 1, curved);
    assert!(error.contains("curved edge"), "{error}");

    // The corner cut's edge from above, where it is round.
    let round = json!([edge(&edges.cut), edge(&edges.flat)]);
    let error = refused_angle(&mut doc, 2, round);
    assert!(error.contains("curved edge"), "{error}");
}
