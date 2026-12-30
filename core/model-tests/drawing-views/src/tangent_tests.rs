// SPDX-License-Identifier: MIT
//! Tangent Near and Tangent Far of circles and arcs for a dimension from a
//! straight edge on a drawing's view (mitcad#4285, GitHub #1402), on the
//! mock kernel. A front view at 1:1 shows a slanted edge at 45 degrees
//! through the view's origin, a horizontal edge 20 below it, a circle of
//! radius 5 and an arc of radius 5 from 60 to 150 degrees, both 21.21
//! from the slanted edge's line:
//!
//! - with the slanted edge as the first pick (`from_edge`), the circle's
//!   points along the edge's normal are listed by a press held still there
//!   (a plain click takes the whole circle: its rim points are not drawn,
//!   mitcad#3175), the arc's are taken by a click, named near and far; a
//!   dimension to each reads the distance square to the edge (centre
//!   distance ∓ radius), aligned in the Auto, and follows the radius;
//! - without `from_edge` the held press lists none of them, as before;
//! - the right-click menu's choice (`tangent`) takes the centre (today's
//!   centre dimension), the near and the far tangent point; on an arc that
//!   does not reach the far point, its end nearest it;
//! - with the horizontal edge, the circle's top is its far tangent point
//!   and a vertical dimension reads to it;
//! - Near and Far without another pick keep their side (mitcad#7829): with
//!   the slanted edge picked after them they are the same tangent points,
//!   and between the circle and the arc, in either order, each pick's
//!   choice is its own.

use std::f64::consts::FRAC_1_SQRT_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The circle's and the arc's centres (the model's x and z), their
/// radius, and the arc's ends (degrees in the view, counter-clockwise).
const CIRCLE: [f64; 2] = [40.0, 10.0];
const ARC: [f64; 2] = [70.0, 40.0];
const RADIUS: f64 = 5.0;
const ARC_FROM: f64 = 60.0;
const ARC_TO: f64 = 150.0;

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

/// A point of a circle about `center` (the model's x and z) in the front
/// view's plane, at an angle of the view (degrees).
fn rim(center: [f64; 2], radius: f64, degrees: f64) -> [f64; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [center[0] + radius * c, 0.0, center[1] + radius * s]
}

/// The circle (whole) and the arc, seen end on in the front view: their
/// normal toward its eye, so that they run counter-clockwise as it sees
/// them.
fn rounds(radius: f64) -> [CurveGeometry; 2] {
    let start = rim(CIRCLE, radius, 0.0);
    [
        CurveGeometry::Circle {
            center: [CIRCLE[0], 0.0, CIRCLE[1]],
            normal: [0.0, -1.0, 0.0],
            radius,
            start,
            end: start,
        },
        CurveGeometry::Circle {
            center: [ARC[0], 0.0, ARC[1]],
            normal: [0.0, -1.0, 0.0],
            radius,
            start: rim(ARC, radius, ARC_FROM),
            end: rim(ARC, radius, ARC_TO),
        },
    ]
}

fn extrude(distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// The names of the block's top face's edges (the circle and the arc) and
/// of its other edges (the slanted and the horizontal edge).
fn edge_names(doc: &Document<MockKernel>, face: &str) -> (Vec<String>, Vec<String>) {
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .partition(|n| n.contains(face))
}

/// Puts the edges' curves: the circle and the arc of `radius`, the two
/// straight edges, every other edge far away.
fn place(doc: &Document<MockKernel>, face: &str, radius: f64) {
    let (own, others) = edge_names(doc, face);
    assert!(own.len() >= 2 && others.len() >= 2, "{own:?} {others:?}");
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut far = 0.0;
    let mut away = || {
        far += 5.0;
        line([300.0 + far, 0.0, 300.0], [301.0 + far, 0.0, 300.0])
    };
    let [circle, arc] = rounds(radius);
    for (k, name) in own.iter().enumerate() {
        let curve = match k {
            0 => circle.clone(),
            1 => arc.clone(),
            _ => away(),
        };
        curves.insert(name.clone(), curve);
    }
    for (k, name) in others.iter().enumerate() {
        let curve = match k {
            0 => line([0.0, 0.0, 0.0], [30.0, 0.0, 30.0]),
            1 => line([0.0, 0.0, -20.0], [100.0, 0.0, -20.0]),
            _ => away(),
        };
        curves.insert(name.clone(), curve);
    }
}

/// A 40 x 30 x 20 block whose edges are the view's curves, and a drawing
/// with its front view at 1:1 (the model's x and z at the view's place
/// plus (x, z) on the sheet). Returns the top face's name.
fn drawing() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": extrude(20.0)},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let face = format!("F2:end({R})");
    place(&doc, &face, RADIUS);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, face)
}

/// Where a point of the front view (the model's x and z) is on the sheet.
fn on_front(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .unwrap();
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// A second pick at `at` after the first, a straight edge (`edge`, its ends
/// in the view) with its point `from`; `tangent` the right-click menu's.
fn second(
    doc: &Document<MockKernel>,
    at: [f64; 2],
    from: [f64; 2],
    edge: Option<[[f64; 2]; 2]>,
    tangent: Option<&str>,
) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": on_front(doc, at), "from": on_front(doc, from)});
    if let Some([a, b]) = edge {
        asked["from_edge"] = json!([on_front(doc, a), on_front(doc, b)]);
    }
    if let Some(side) = tangent {
        asked["tangent"] = json!(side);
    }
    query(doc, asked)
}

/// What a press held still at `at` lists as the second pick after a
/// straight edge (its point `from`, and the edge itself as `edge` gives it).
fn listed(
    doc: &Document<MockKernel>,
    at: [f64; 2],
    from: [f64; 2],
    edge: Option<[[f64; 2]; 2]>,
) -> Vec<Value> {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": on_front(doc, at), "from": on_front(doc, from),
                           "choices": true});
    if let Some([a, b]) = edge {
        asked["from_edge"] = json!([on_front(doc, a), on_front(doc, b)]);
    }
    query(doc, asked)["choices"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The slanted edge's ends and middle, and its unit normal toward the
/// circle.
const SLANTED: [[f64; 2]; 2] = [[0.0, 0.0], [30.0, 30.0]];
const SLANTED_MIDDLE: [f64; 2] = [15.0, 15.0];
const AWAY: [f64; 2] = [FRAC_1_SQRT_2, -FRAC_1_SQRT_2];

/// How far a view point lies from the slanted edge's line, toward the
/// circle.
fn from_slanted(p: [f64; 2]) -> f64 {
    p[0] * AWAY[0] + p[1] * AWAY[1]
}

fn add(
    doc: &mut Document<MockKernel>,
    kind: &str,
    along: Option<&str>,
    picks: [&Value; 2],
) -> Value {
    let at = on_front(doc, [80.0, -5.0]);
    let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                           "type": kind, "picks": [picks[0]["pick"], picks[1]["pick"]],
                           "at": at});
    if let Some(along) = along {
        asked["along"] = json!(along);
    }
    command(doc, asked)["annotation"].clone()
}

#[test]
fn a_slanted_edges_normal_gives_a_circles_near_and_far_tangent_points() {
    let (mut doc, face) = drawing();
    let first = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_front(&doc, SLANTED_MIDDLE)}),
    );
    assert_eq!(first["seen"], "line", "{first}");
    let centre = from_slanted(CIRCLE);
    let far_at = [CIRCLE[0] + RADIUS * AWAY[0], CIRCLE[1] + RADIUS * AWAY[1]];
    let near_at = [CIRCLE[0] - RADIUS * AWAY[0], CIRCLE[1] - RADIUS * AWAY[1]];

    // A whole circle's tangent points are no points the view draws: a plain
    // click there takes the circle whole (mitcad#3175), and without the edge
    // only its point, the held press lists none of them, as before.
    let plain = second(&doc, far_at, SLANTED_MIDDLE, Some(SLANTED), None);
    assert_ne!(plain["seen"], "point", "{plain}");
    let before = listed(&doc, far_at, SLANTED_MIDDLE, None);
    assert!(
        before.iter().all(|c| c.get("tangent").is_none()),
        "{before:?}"
    );

    // With the edge the held press lists the far and the near one, named
    // so.
    for (at, side, value) in [
        (far_at, "far", centre + RADIUS),
        (near_at, "near", centre - RADIUS),
    ] {
        let found = listed(&doc, at, SLANTED_MIDDLE, Some(SLANTED))
            .into_iter()
            .find(|c| c["tangent"] == side)
            .unwrap_or_else(|| panic!("no {side} tangent point listed at {at:?}"));
        assert_eq!(found["seen"], "point", "{found}");
        assert!(found["pick"]["extreme"].is_array(), "{found}");
        let got = point(&found["at"]);
        let want = on_front(&doc, at);
        assert!(near(got[0], want[0]) && near(got[1], want[1]), "{found}");
        // The Auto measures it square to the edge, wherever it is placed.
        let id = add(&mut doc, "dimension", None, [&first, &found]);
        let entry = annotation(&doc, &id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert_eq!(entry["type"], "linear", "{entry}");
        assert_eq!(entry["along"], "aligned", "{entry}");
        assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
        // Aligned likewise.
        let id = add(&mut doc, "linear", Some("aligned"), [&first, &found]);
        let entry = annotation(&doc, &id);
        assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
    }

    // An arc's tangent point is a point a plain click takes: the arc's near
    // one (at 135 degrees, on its span).
    let arc_near = [ARC[0] - RADIUS * AWAY[0], ARC[1] - RADIUS * AWAY[1]];
    let found = second(&doc, arc_near, SLANTED_MIDDLE, Some(SLANTED), None);
    assert_eq!(found["seen"], "point", "{found}");
    assert_eq!(found["tangent"], "near", "{found}");
    let id = add(&mut doc, "dimension", None, [&first, &found]);
    let entry = annotation(&doc, &id);
    assert_eq!(entry["along"], "aligned", "{entry}");
    assert!(
        near(entry["value"].as_f64().unwrap(), from_slanted(ARC) - RADIUS),
        "{entry}"
    );

    // The radius made 6: the far one follows (centre distance + 6).
    let far = second(&doc, far_at, SLANTED_MIDDLE, Some(SLANTED), Some("far"));
    let id = add(&mut doc, "dimension", None, [&first, &far]);
    place(&doc, &face, 6.0);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": extrude(21.0)}),
    );
    command(&mut doc, json!({"cmd": "recompute"}));
    let entry = annotation(&doc, &id);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(
        near(entry["value"].as_f64().unwrap(), centre + 6.0),
        "{entry}"
    );
}

#[test]
fn the_right_click_menu_takes_the_centre_or_a_tangent_point() {
    let (mut doc, _) = drawing();
    let first = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_front(&doc, SLANTED_MIDDLE)}),
    );
    // Anywhere on the circle's rim, away from its tangent points.
    let on_rim = [CIRCLE[0], CIRCLE[1] + RADIUS];
    let centre = from_slanted(CIRCLE);

    // Center: the centre, as today's dimension to the circle.
    let center = second(&doc, on_rim, SLANTED_MIDDLE, Some(SLANTED), Some("center"));
    assert_eq!(center["seen"], "point", "{center}");
    assert_eq!(center["pick"]["point"], "center", "{center}");
    let id = add(&mut doc, "linear", Some("aligned"), [&first, &center]);
    let entry = annotation(&doc, &id);
    assert!(near(entry["value"].as_f64().unwrap(), centre), "{entry}");

    for (side, value) in [("far", centre + RADIUS), ("near", centre - RADIUS)] {
        let found = second(&doc, on_rim, SLANTED_MIDDLE, Some(SLANTED), Some(side));
        assert_eq!(found["seen"], "point", "{found}");
        assert_eq!(found["tangent"], side, "{found}");
        let id = add(&mut doc, "dimension", None, [&first, &found]);
        let entry = annotation(&doc, &id);
        assert_eq!(entry["along"], "aligned", "{entry}");
        assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
    }

    // The arc from 60 to 150 degrees reaches its near point (at 135) but not
    // its far one (at -45): there its end nearest it, the one at 60.
    let on_arc = [ARC[0], ARC[1] + RADIUS];
    let arc_centre = from_slanted(ARC);
    let nearest_end = rim(ARC, RADIUS, ARC_FROM);
    for (side, value) in [
        ("near", arc_centre - RADIUS),
        ("far", from_slanted([nearest_end[0], nearest_end[2]])),
    ] {
        let found = second(&doc, on_arc, SLANTED_MIDDLE, Some(SLANTED), Some(side));
        assert_eq!(found["seen"], "point", "{found}");
        let id = add(&mut doc, "linear", Some("aligned"), [&first, &found]);
        let entry = annotation(&doc, &id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert!(
            near(entry["value"].as_f64().unwrap(), value),
            "{side}: {entry}"
        );
    }
    assert!(from_slanted([nearest_end[0], nearest_end[2]]) < arc_centre);

    // Near and Far against nothing yet (mitcad#7829): the side is kept, and
    // with the slanted edge picked second it is the same tangent point.
    let picked = |doc: &Document<MockKernel>, at: [f64; 2], side: &str, other: Option<&Value>| {
        let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                               "at": on_front(doc, at), "tangent": side});
        if let Some(other) = other {
            asked["other"] = other["pick"].clone();
        }
        query(doc, asked)
    };
    for (side, value) in [("far", centre + RADIUS), ("near", centre - RADIUS)] {
        let kept = picked(&doc, on_rim, side, None);
        assert_eq!(kept["tangent"], side, "{kept}");
        assert_eq!(kept["pick"]["tangent"]["side"], side, "{kept}");
        let id = add(&mut doc, "dimension", None, [&kept, &first]);
        let entry = annotation(&doc, &id);
        assert_eq!(entry["along"], "aligned", "{entry}");
        assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
    }

    // Between the circle and the arc, 30 across, in either order: each
    // pick's Center, Near or Far is its own. The arc's end at 60 degrees is
    // its rightmost point, the one at 150 its leftmost.
    let across = ARC[0] - CIRCLE[0];
    let left = RADIUS * ARC_TO.to_radians().cos();
    let right = RADIUS * ARC_FROM.to_radians().cos();
    for (circle, circle_end) in [("center", 0.0), ("near", RADIUS), ("far", -RADIUS)] {
        for (arc, arc_end) in [("center", 0.0), ("near", left), ("far", right)] {
            let value = across + arc_end - circle_end;
            let a = picked(&doc, on_rim, circle, None);
            let b = picked(&doc, on_arc, arc, Some(&a));
            let c = picked(&doc, on_arc, arc, None);
            let d = picked(&doc, on_rim, circle, Some(&c));
            for picks in [[&a, &b], [&c, &d]] {
                let id = add(&mut doc, "linear", Some("horizontal"), picks);
                let entry = annotation(&doc, &id);
                assert!(
                    near(entry["value"].as_f64().unwrap(), value),
                    "{circle} {arc}: {entry}"
                );
            }
        }
    }
}
