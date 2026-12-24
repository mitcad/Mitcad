// SPDX-License-Identifier: MIT
//! A circle seen tilted, which a view draws as an ellipse (mitcad#6139), on
//! the mock kernel: on an isometric view, and on a front view of a face
//! that leans to it, the pick under the pointer is a circle, not one seen
//! edge on, and a centerline of two such rims runs through their centers,
//! not halfway between the ellipses' long axes. The line follows the part,
//! its Start Offset and End Offset move its ends, and its ends are found as
//! points where it draws them. A tilted circle beside one really seen edge
//! on, or beside a parallel straight edge, counts by its center too.

use std::f64::consts::FRAC_1_SQRT_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// How far a centerline runs past a tilted circle's center (paper mm).
const BEYOND: f64 = 2.5;

/// The front view and the isometric one.
const FRONT: u64 = 1;
const ISO: u64 = 2;

/// The rims' radii: the left one's of each pair, and the right one's.
const LEFT: f64 = 4.0;
const RIGHT: f64 = 3.0;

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

/// The part's edges by their names.
struct Edges {
    /// Two holes' rims in the top face, about (12, 10) and (28, 22): edge
    /// on in the front view, ellipses in the isometric one.
    top: [String; 2],
    /// Two holes' rims in a face that leans 45 degrees to the front view,
    /// about (10, 4) and (30, 12), 4 and 12 below the top: ellipses there,
    /// their long axes level.
    leaning: [String; 2],
    /// A rim in the bottom face about (20, 15), radius 6.
    low: String,
    /// A straight edge along x, from 5 to 35 at z 3.
    straight: String,
}

/// The edges of a 40 x 30 block (F2.b0) `height` high set to stand for
/// those of [`Edges`].
fn set_edges(doc: &Document<MockKernel>, height: f64) -> Edges {
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() > 5, "{names:?}");
    // Whole circles, each from its point furthest along x.
    let circle = |center: [f64; 3], normal: [f64; 3], radius: f64| CurveGeometry::Circle {
        center,
        normal,
        radius,
        start: [center[0] + radius, center[1], center[2]],
        end: [center[0] + radius, center[1], center[2]],
    };
    let up = [0.0, 0.0, 1.0];
    let lean = [0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2];
    let curves = [
        circle([12.0, 10.0, height], up, LEFT),
        circle([28.0, 22.0, height], up, RIGHT),
        circle([10.0, 4.0, height - 4.0], lean, LEFT),
        circle([30.0, 12.0, height - 12.0], lean, RIGHT),
        circle([20.0, 15.0, 0.0], up, 6.0),
        CurveGeometry::Line {
            start: [5.0, 0.0, 3.0],
            end: [35.0, 0.0, 3.0],
        },
    ];
    let mut set = doc.kernel().edge_curves.borrow_mut();
    for (name, curve) in names.iter().zip(curves) {
        set.insert(name.clone(), curve);
    }
    let name = |i: usize| names[i].clone();
    Edges {
        top: [name(0), name(1)],
        leaning: [name(2), name(3)],
        low: name(4),
        straight: name(5),
    }
}

fn block(height: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": height}, "operation": "new_body"})
}

/// The part, 20 high, with a drawing on A3: [`FRONT`] and [`ISO`] at 1:1.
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
    let edges = set_edges(&doc, 20.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for (direction, at) in [("front", [100, 90]), ("iso", [300, 200])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": direction, "at": at, "scale": "1:1"}),
        );
    }
    (doc, edges)
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

/// A pick as the view shows it now (the words under the pointer come from
/// this answer).
fn pick_answer(doc: &Document<MockKernel>, view: u64, pick: Value) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view, "pick": pick}),
    )
}

/// Where a view draws the middle of an edge (a circle's center) on the
/// sheet.
fn center(doc: &Document<MockKernel>, view: u64, name: &str) -> [f64; 2] {
    let at = json!({"body": "F2.b0", "edge": name, "point": "center"});
    point(&pick_answer(doc, view, at)["at"])
}

/// A centerline of two edges on a view: its id.
fn centerline(doc: &mut Document<MockKernel>, view: u64, a: &str, b: &str) -> Value {
    command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
               "type": "centerline", "picks": [edge(a), edge(b)]}),
    )["annotation"]
        .clone()
}

/// That annotation `id` draws the line through the middles of the edges
/// `a` and `b`, which do not lie level on the sheet, run on past them by
/// `before` and `after`, and that its ends are found there as picks.
fn assert_through_centers(
    doc: &Document<MockKernel>,
    view: u64,
    id: &Value,
    a: &str,
    b: &str,
    [before, after]: [f64; 2],
) {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let found = |list: &str, wanted: &Value| {
        sheet[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == *wanted)
            .cloned()
            .unwrap_or_else(|| panic!("no {wanted} in {list}"))
    };
    let entry = found("annotations", id);
    assert_eq!(entry["broken"], false, "{entry}");
    let (from, to) = (center(doc, view, a), center(doc, view, b));
    assert!((from[1] - to[1]).abs() > 1.0, "{from:?} {to:?}");
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    let d = [(to[0] - from[0]) / length, (to[1] - from[1]) / length];

    let group = found("groups", &json!(format!("A{id}")));
    let ends: Vec<[f64; 2]> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item.get("line"))
        .flat_map(|line| [point(&line[0]), point(&line[1])])
        .collect();
    assert!(!ends.is_empty(), "{group}");
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &ends {
        let v = [p[0] - from[0], p[1] - from[1]];
        let off = d[0] * v[1] - d[1] * v[0];
        assert!(off.abs() < 1e-6, "{off} off the centers' line: {group}");
        let along = d[0] * v[0] + d[1] * v[1];
        (low, high) = (low.min(along), high.max(along));
    }
    assert!(
        (low + before).abs() < 1e-6 && (high - length - after).abs() < 1e-6,
        "{low} to {high}, want {} to {}",
        -before,
        length + after
    );

    // A dimension's picks of its ends find them where it is drawn.
    for (end, t) in [("start", -before), ("end", length + after)] {
        let pick = json!({"body": "F2.b0", "edge": a, "point": end,
                          "drawn": {"kind": "centerline", "centerline": id}});
        let at = point(&pick_answer(doc, view, pick)["at"]);
        let want = [from[0] + d[0] * t, from[1] + d[1] * t];
        assert!(
            (at[0] - want[0]).hypot(at[1] - want[1]) < 1e-6,
            "{end}: {at:?}, want {want:?}"
        );
    }
}

/// That the pick under the pointer on a rim is a circle, not one seen edge
/// on: by its pick, and in the list of a press held on its outline, on the
/// ellipse's long axis (level on the sheet).
fn assert_a_circle(doc: &Document<MockKernel>, view: u64, name: &str, radius: f64) {
    let answer = pick_answer(doc, view, edge(name));
    assert_eq!(answer["seen"], "circle", "{answer}");
    assert!(answer.get("edge_on").is_none(), "{answer}");
    let c = center(doc, view, name);
    let held = query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view, "type": "diameter",
               "at": [c[0] + radius, c[1]], "choices": true}),
    );
    let listed = held["choices"]
        .as_array()
        .and_then(|list| list.iter().find(|c| c["pick"]["edge"] == name))
        .unwrap_or_else(|| panic!("{name} is not listed: {held}"));
    assert_eq!(listed["seen"], "circle", "{listed}");
    assert!(listed.get("edge_on").is_none(), "{listed}");
}

#[test]
fn two_holes_on_an_isometric_view_give_the_centerline_through_their_centers() {
    let (mut doc, edges) = part();
    let [left, right] = &edges.top;
    assert_a_circle(&doc, ISO, left, LEFT);
    assert_a_circle(&doc, ISO, right, RIGHT);
    // The same rims from the front lie along the line of sight.
    let front = pick_answer(&doc, FRONT, edge(left));
    assert_eq!(front["edge_on"], true, "{front}");

    let id = centerline(&mut doc, ISO, left, right);
    assert_through_centers(&doc, ISO, &id, left, right, [BEYOND, BEYOND]);

    // Start Offset 1 and End Offset 3 (paper mm).
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "reach": {"start": 1, "end": 3}}),
    );
    let reach = [BEYOND + 1.0, BEYOND + 3.0];
    assert_through_centers(&doc, ISO, &id, left, right, reach);

    // The part 30 high: still through the centers.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": block(30.0)}),
    );
    let edges = set_edges(&doc, 30.0);
    let [left, right] = &edges.top;
    assert_through_centers(&doc, ISO, &id, left, right, reach);
}

#[test]
fn two_holes_of_a_leaning_face_give_the_centerline_through_their_centers() {
    let (mut doc, edges) = part();
    let [left, right] = &edges.leaning;
    assert_a_circle(&doc, FRONT, left, LEFT);
    assert_a_circle(&doc, FRONT, right, RIGHT);
    let id = centerline(&mut doc, FRONT, left, right);
    assert_through_centers(&doc, FRONT, &id, left, right, [BEYOND, BEYOND]);
}

#[test]
fn a_tilted_circle_beside_a_parallel_line_counts_by_its_center() {
    let (mut doc, edges) = part();
    let left = &edges.leaning[0];
    // A rim seen edge on and a straight edge, both level as the ellipse's
    // long axis is.
    let low = pick_answer(&doc, FRONT, edge(&edges.low));
    assert_eq!(low["edge_on"], true, "{low}");
    for other in [&edges.low, &edges.straight] {
        let id = centerline(&mut doc, FRONT, left, other);
        assert_through_centers(&doc, FRONT, &id, left, other, [BEYOND, BEYOND]);
    }
}
