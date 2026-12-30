// SPDX-License-Identifier: MIT
//! The near and the far side of each of two circles or arcs, chosen apart
//! (mitcad#7829, GitHub mitcad/Mitcad#2085), through the JSON api on the
//! mock kernel: a plate (F2.b0) seen from the top at 1:1 whose edges are
//! the circles, the arcs and the straight edge a test gives.
//!
//! - The case reported: two equal upper semicircles, their centres 16 apart
//!   one above the other. Top to top reads 16 in either order, both
//!   extension lines start at the tops, and one radius changed changes it.
//! - Concentric circles of 10 and 6: 4 on one side, 16 across; Aligned has
//!   no direction there and is refused in words. Two holes in a row: the
//!   overall height of their rims by the sides clicked.
//! - Unequal circles offset both ways, along the view's axes and along and
//!   square to an edge sloping either way: every pair of sides, the
//!   preview's contact points and value and the placed dimension's; then
//!   the edge turned, Direction changed, the view turned, undo, save and
//!   reopen, Re-attach.
//! - A short arc gives its end nearest the side it does not reach.
//! - Beside a straight edge a side is its tangent point, as before; beside
//!   a round's centre it follows the direction.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type P2 = [f64; 2];

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// `p` moved by `by` along `d`.
fn moved(p: P2, d: P2, by: f64) -> P2 {
    [p[0] + d[0] * by, p[1] + d[1] * by]
}

fn way(degrees: f64) -> P2 {
    let (s, c) = degrees.to_radians().sin_cos();
    [c, s]
}

/// An arc on the plate's top from one angle to another (degrees,
/// counter-clockwise as the view sees it).
fn arc(center: P2, radius: f64, from: f64, to: f64) -> CurveGeometry {
    let at = |degrees: f64| {
        let p = moved(center, way(degrees), radius);
        [p[0], p[1], 20.0]
    };
    CurveGeometry::Circle {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: at(from),
        end: at(to),
    }
}

fn circle(center: P2, radius: f64) -> CurveGeometry {
    arc(center, radius, 0.0, 0.0)
}

/// A straight edge on the plate's top through `at`, sloping `degrees`.
fn sloping(at: P2, degrees: f64) -> CurveGeometry {
    let end = moved(at, way(degrees), 40.0);
    CurveGeometry::Line {
        start: [at[0], at[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

/// Puts `curves` on the plate's first edges, every other edge far away.
fn shape(doc: &Document<MockKernel>, names: &[String], curves: &[CurveGeometry]) {
    let mut placed = doc.kernel().edge_curves.borrow_mut();
    for (k, name) in names.iter().enumerate() {
        let x = 400.0 + 5.0 * f64::from(u32::try_from(k).unwrap());
        let curve = curves.get(k).cloned().unwrap_or(CurveGeometry::Line {
            start: [x, 0.0, 300.0],
            end: [x + 1.0, 0.0, 300.0],
        });
        placed.insert(name.clone(), curve);
    }
}

/// The names of the plate's edges, its geometry listed.
fn names_of(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// A plate whose first edges are `curves`, and Drawing1's top view of it at
/// 1:1 (view 1): the document and the edges' names.
fn drawing(curves: &[CurveGeometry]) -> (Document<MockKernel>, Vec<String>) {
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
    assert!(names.len() > curves.len(), "{names:?}");
    shape(&doc, &names, curves);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, names)
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    let entry = sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"));
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn value(doc: &Document<MockKernel>, id: u64) -> f64 {
    let entry = annotation(doc, id);
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

/// A point of the plate's top on the sheet (1:1, the view not turned).
fn on_top(doc: &Document<MockKernel>, at: P2) -> P2 {
    let view = sheet(doc)["views"][0].clone();
    let o = point(&view["place"]);
    [o[0] + at[0], o[1] + at[1]]
}

/// Whether the annotation `id` draws an extension line that starts at a
/// point of the plate: on the line through it, no more than the gap from it.
fn starts_at(doc: &Document<MockKernel>, id: u64, at: P2) -> bool {
    let p = on_top(doc, at);
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .unwrap_or_else(|| panic!("annotation {id} draws nothing"));
    group["items"].as_array().unwrap().iter().any(|item| {
        let Some(line) = item.get("line") else {
            return false;
        };
        let (a, b) = (point(&line[0]), point(&line[1]));
        let (gap, run) = (sub(a, p), sub(b, a));
        gap[0].hypot(gap[1]) <= 2.0 && cross(gap, run).abs() <= 1e-6 * run[0].hypot(run[1])
    })
}

/// The right-click menu's Tangent Near or Tangent Far (`side`) over the
/// round at `at`, the other pick `other` made already.
fn side_of(doc: &Document<MockKernel>, at: P2, side: &str, other: Option<&Value>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": on_top(doc, at), "tangent": side});
    if let Some(other) = other {
        asked["other"] = other.clone();
    }
    let answer = query(doc, asked);
    assert_eq!(answer["tangent"], side, "{answer}");
    answer["pick"].clone()
}

/// Both picks in turn: each a point of its round and the side chosen there.
fn sides(doc: &Document<MockKernel>, first: (P2, &str), second: (P2, &str)) -> [Value; 2] {
    let a = side_of(doc, first.0, first.1, None);
    let b = side_of(doc, second.0, second.1, Some(&a));
    [a, b]
}

/// The command adding a dimension between two picks, its line through `at`;
/// `along` none: as the Auto takes it from where it is placed.
fn adding(
    doc: &Document<MockKernel>,
    picks: &[Value; 2],
    along: Option<&str>,
    edge: Option<&str>,
    at: P2,
) -> Value {
    let kind = if along.is_some() {
        "linear"
    } else {
        "dimension"
    };
    let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                           "type": kind, "picks": picks, "at": on_top(doc, at)});
    if let Some(along) = along {
        asked["along"] = json!(along);
    }
    if let Some(edge) = edge {
        asked["reference"] = json!({"body": "F2.b0", "edge": edge});
    }
    asked
}

/// The placing preview of `add`: its value and its two contact points, as
/// points of the plate.
fn preview(doc: &Document<MockKernel>, add: &Value) -> (f64, [P2; 2]) {
    let answer = query(
        doc,
        json!({"query": "drawing_snap", "free": true, "command": add}),
    );
    let o = on_top(doc, [0.0, 0.0]);
    let end = |k: usize| sub(point(&answer["ends"][k]), o);
    (answer["value"].as_f64().unwrap(), [end(0), end(1)])
}

fn place(doc: &mut Document<MockKernel>, add: Value) -> u64 {
    command(doc, add)["annotation"].as_u64().unwrap()
}

fn same(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// The case reported: from the top of one semicircle to the top of the one
/// above it.
#[test]
fn the_tops_of_two_semicircles_are_measured_in_either_order() {
    let lower = [40.0, 0.0];
    let upper = [40.0, 16.0];
    let both = |r: f64| [arc(lower, 23.0, 0.0, 180.0), arc(upper, r, 0.0, 180.0)];
    let (mut doc, names) = drawing(&both(23.0));
    let (low, high) = ([40.0, 23.0], [40.0, 39.0]);
    // The lower one's top lies toward the other centre, the upper one's
    // away from it.
    let mut placed = Vec::new();
    for (first, second) in [
        ((low, "near"), (high, "far")),
        ((high, "far"), (low, "near")),
    ] {
        let picks = sides(&doc, first, second);
        let add = adding(&doc, &picks, None, None, [90.0, 30.0]);
        let (shown, ends) = preview(&doc, &add);
        assert!(near(shown, 16.0), "{shown}");
        assert!(
            same(ends[0], first.0) && same(ends[1], second.0),
            "{ends:?}"
        );
        let id = place(&mut doc, add);
        assert_eq!(annotation(&doc, id)["along"], "vertical");
        assert!(near(value(&doc, id), 16.0));
        assert!(starts_at(&doc, id, low) && starts_at(&doc, id, high));
        placed.push(id);
    }
    // The upper one's radius made 20: its top alone comes down by 3.
    shape(&doc, &names, &both(20.0));
    for id in placed {
        assert!(near(value(&doc, id), 13.0), "{}", value(&doc, id));
        assert!(starts_at(&doc, id, low) && starts_at(&doc, id, [40.0, 36.0]));
    }
}

/// Where neither centre lies before the other the side clicked is Near, the
/// one opposite Far.
#[test]
fn level_centres_take_the_sides_clicked() {
    let center = [40.0, 30.0];
    // A tube of 10 and 6, and two holes of 8 and 5 in a row with it.
    let (a, b) = ([90.0, 30.0], [140.0, 30.0]);
    let (mut doc, _) = drawing(&[
        circle(center, 10.0),
        circle(center, 6.0),
        circle(a, 8.0),
        circle(b, 5.0),
    ]);
    // Clicked at the right, placed above: Horizontal; placed beside:
    // Vertical.
    let right = |r: f64| moved(center, [1.0, 0.0], r);
    let left = |r: f64| moved(center, [-1.0, 0.0], r);
    for (side, reads, at) in [("near", 4.0, right(6.0)), ("far", 16.0, left(6.0))] {
        let picks = sides(&doc, (right(10.0), "near"), (right(6.0), side));
        let add = adding(&doc, &picks, None, None, [40.0, 70.0]);
        let (shown, ends) = preview(&doc, &add);
        assert!(near(shown, reads), "{side}: {shown}");
        assert!(
            same(ends[0], right(10.0)) && same(ends[1], at),
            "{side}: {ends:?}"
        );
        let id = place(&mut doc, add);
        assert_eq!(annotation(&doc, id)["along"], "horizontal");
        assert!(near(value(&doc, id), reads), "{side}");
        assert!(starts_at(&doc, id, right(10.0)) && starts_at(&doc, id, at));
        let add = adding(&doc, &picks, None, None, [5.0, 30.0]);
        let id = place(&mut doc, add);
        assert_eq!(annotation(&doc, id)["along"], "vertical");
        assert!(near(value(&doc, id), reads), "{side}");

        // Aligned has no direction there: refused in words, by a new one
        // and by the panel's Direction.
        let aligned = adding(&doc, &picks, Some("aligned"), None, [40.0, 70.0]);
        for asked in [
            aligned,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "along": "aligned"}),
        ] {
            let why = refused(&mut doc, asked);
            assert!(why.contains("the centers lie on one point"), "{why}");
            assert!(!why.contains("F2"), "{why}");
        }
    }
    // The two holes in a row, clicked at their tops: the tops' difference,
    // and the height from the top of one to the bottom of the other.
    let top = |c: P2, r: f64| moved(c, [0.0, 1.0], r);
    for (side, reads) in [("near", 3.0), ("far", 13.0)] {
        let picks = sides(&doc, (top(a, 8.0), "near"), (top(b, 5.0), side));
        let add = adding(&doc, &picks, Some("vertical"), None, [170.0, 30.0]);
        let id = place(&mut doc, add);
        assert!(near(value(&doc, id), reads), "{side}");
        assert!(starts_at(&doc, id, top(a, 8.0)), "{side}");
    }
}

const FIRST: (P2, f64) = ([10.0, 10.0], 8.0);
const SECOND: (P2, f64) = ([50.0, 40.0], 5.0);

/// The contact points of the two rounds' sides along `d`, and the distance
/// between them along it.
fn contacts(first: &str, second: &str, d: P2) -> ([P2; 2], f64) {
    let toward = dot(sub(SECOND.0, FIRST.0), d).signum();
    let sign = |side: &str| if side == "near" { toward } else { -toward };
    let a = moved(FIRST.0, d, sign(first) * FIRST.1);
    let b = moved(SECOND.0, d, -sign(second) * SECOND.1);
    ([a, b], dot(sub(b, a), d).abs())
}

/// Every pair of sides along every direction, previewed and placed; one
/// dimension then followed through every change.
#[test]
fn both_sides_follow_the_direction() {
    let edge_at = [70.0, 5.0];
    let curves = |degrees: f64| {
        [
            circle(FIRST.0, FIRST.1),
            circle(SECOND.0, SECOND.1),
            sloping(edge_at, degrees),
            circle([100.0, 80.0], 10.0),
            circle([100.0, 80.0], 6.0),
        ]
    };
    let (mut doc, names) = drawing(&curves(30.0));
    let edge = names[2].clone();
    let clicked = (
        moved(FIRST.0, way(200.0), FIRST.1),
        moved(SECOND.0, way(100.0), SECOND.1),
    );
    let along_ways = |degrees: f64| {
        [
            ("horizontal", None, way(0.0)),
            ("vertical", None, way(90.0)),
            ("parallel_to_edge", Some(edge.as_str()), way(degrees)),
            (
                "perpendicular_to_edge",
                Some(edge.as_str()),
                way(degrees + 90.0),
            ),
        ]
    };
    for degrees in [30.0, -20.0] {
        shape(&doc, &names, &curves(degrees));
        for (first, second) in [
            ("near", "near"),
            ("far", "far"),
            ("near", "far"),
            ("far", "near"),
        ] {
            let picks = sides(&doc, (clicked.0, first), (clicked.1, second));
            for (along, reference, d) in along_ways(degrees) {
                let (at, reads) = contacts(first, second, d);
                let add = adding(&doc, &picks, Some(along), reference, [-40.0, 90.0]);
                let (shown, ends) = preview(&doc, &add);
                let case = format!("{first} {second} {along} {degrees}");
                assert!(near(shown, reads), "{case}: {shown}, not {reads}");
                assert!(
                    same(ends[0], at[0]) && same(ends[1], at[1]),
                    "{case}: {ends:?}, not {at:?}"
                );
                let id = place(&mut doc, add);
                assert!(near(value(&doc, id), reads), "{case}");
                assert!(
                    starts_at(&doc, id, at[0]) && starts_at(&doc, id, at[1]),
                    "{case}"
                );
            }
        }
    }

    // One of them: far to far along the edge. The edge turned, it follows.
    shape(&doc, &names, &curves(30.0));
    let picks = sides(&doc, (clicked.0, "far"), (clicked.1, "far"));
    let add = adding(
        &doc,
        &picks,
        Some("parallel_to_edge"),
        Some(&edge),
        [-40.0, 90.0],
    );
    let id = place(&mut doc, add);
    shape(&doc, &names, &curves(75.0));
    let (at, reads) = contacts("far", "far", way(75.0));
    assert!(near(value(&doc, id), reads));
    assert!(starts_at(&doc, id, at[0]) && starts_at(&doc, id, at[1]));
    let entry = annotation(&doc, id);
    assert_eq!(entry["reference"]["edge"], edge.as_str(), "{entry}");

    // Direction changed: the sides stay chosen; undo.
    let edit = |along: &str| {
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "along": along})
    };
    command(&mut doc, edit("perpendicular_to_edge"));
    let (at, square) = contacts("far", "far", way(165.0));
    assert!(near(value(&doc, id), square));
    assert!(starts_at(&doc, id, at[0]) && starts_at(&doc, id, at[1]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(value(&doc, id), reads));
    command(&mut doc, edit("horizontal"));
    let (_, level) = contacts("far", "far", way(0.0));
    assert!(near(value(&doc, id), level));

    // The view turned a quarter: the same distance of the plate.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    assert!(near(value(&doc, id), level), "{}", value(&doc, id));
    command(&mut doc, json!({"cmd": "undo"}));

    // Saved and read again: the same sides, the same reading.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.kernel().lists_geometry.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    let read = names_of(&loaded);
    shape(&loaded, &read, &curves(75.0));
    assert!(near(value(&loaded, id), level));

    // Re-attach: Aligned between these two, then to the sides of concentric
    // circles, which have no line between their centres: the way clicked.
    command(&mut doc, edit("aligned"));
    let between = sub(SECOND.0, FIRST.0);
    let apart = between[0].hypot(between[1]);
    assert!(near(value(&doc, id), apart + FIRST.1 + SECOND.1));
    let ring = |r: f64| [100.0 + r, 80.0];
    let picks = sides(&doc, (ring(10.0), "near"), (ring(6.0), "near"));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "view": 1, "type": "dimension", "picks": picks}),
    );
    assert_eq!(annotation(&doc, id)["along"], "horizontal");
    assert!(near(value(&doc, id), 4.0));
    assert!(starts_at(&doc, id, ring(10.0)) && starts_at(&doc, id, ring(6.0)));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(value(&doc, id), apart + FIRST.1 + SECOND.1));
}

/// A short arc's side it does not reach is its end nearest it; beside a
/// straight edge a side is its tangent point; beside a centre it follows
/// the direction.
#[test]
fn a_short_arc_an_edge_and_a_centre_beside_a_side() {
    let hole = [40.0, 50.0];
    let (mut doc, names) = drawing(&[
        arc([10.0, 10.0], 10.0, 60.0, 120.0),
        circle(hole, 5.0),
        sloping([0.0, -10.0], 0.0),
    ]);
    let on_arc = [10.0, 20.0];
    let end = |degrees: f64| moved([10.0, 10.0], way(degrees), 10.0);
    let on_hole = [40.0, 55.0];
    for (side, along, at, reads) in [
        ("near", "vertical", on_arc, 25.0),
        ("near", "horizontal", end(60.0), 20.0),
        ("far", "horizontal", end(120.0), 30.0),
    ] {
        let picks = sides(&doc, (on_arc, side), (on_hole, "near"));
        let add = adding(&doc, &picks, Some(along), None, [-30.0, 90.0]);
        let id = place(&mut doc, add);
        assert!(near(value(&doc, id), reads), "{side} {along}");
        assert!(starts_at(&doc, id, at), "{side} {along}");
    }

    // The side first, then the straight edge at y -10: the hole's far
    // tangent point from it, a point of its own, as when the edge is
    // picked first.
    let far = side_of(&doc, on_hole, "far", None);
    let edge = json!({"body": "F2.b0", "edge": names[2]});
    let add = adding(&doc, &[far.clone(), edge], None, None, [90.0, 20.0]);
    let id = place(&mut doc, add);
    let entry = annotation(&doc, id);
    assert!(near(value(&doc, id), 65.0), "{entry}");
    assert!(entry["picks"][0]["extreme"].is_array(), "{entry}");
    assert!(entry["picks"][0].get("tangent").is_none(), "{entry}");

    // Beside the arc's centre: the hole's far side along the direction.
    let centre = json!({"body": "F2.b0", "edge": names[0], "point": "center"});
    let add = adding(
        &doc,
        &[centre, far.clone()],
        Some("horizontal"),
        None,
        [20.0, 90.0],
    );
    let id = place(&mut doc, add);
    assert!(near(value(&doc, id), 35.0), "{}", annotation(&doc, id));

    // A side alone measures nothing: refused in words.
    let alone = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                       "type": "dimension", "picks": [far], "at": on_top(&doc, [90.0, 20.0])});
    let why = refused(&mut doc, alone);
    assert!(why.contains("pick a second edge"), "{why}");
}
