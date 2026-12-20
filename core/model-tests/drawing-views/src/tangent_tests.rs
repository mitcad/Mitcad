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
//! - Near and Far without another pick are refused in words.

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

    // Near and Far against nothing: refused in words.
    let asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                       "at": on_front(&doc, on_rim), "tangent": "far"});
    let refused = doc.query(&asked.to_string()).unwrap_err().to_string();
    assert!(refused.contains("another pick"), "{refused}");
    assert!(!refused.contains("F2"), "{refused}");
}

#[test]
fn a_horizontal_edge_gives_the_top_of_a_circle_as_its_far_tangent_point() {
    let (mut doc, _) = drawing();
    let bottom = [[0.0, -20.0], [100.0, -20.0]];
    let middle = [50.0, -20.0];
    let first = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_front(&doc, middle)}),
    );
    assert_eq!(first["seen"], "line", "{first}");
    // The circle's top, a rim point the view does not draw: in the held
    // press's list, named its far tangent point.
    let top = [CIRCLE[0], CIRCLE[1] + RADIUS];
    let found = listed(&doc, top, middle, Some(bottom))
        .into_iter()
        .find(|c| c["tangent"] == "far")
        .unwrap_or_else(|| panic!("no far tangent point listed"));
    assert_eq!(found["seen"], "point", "{found}");
    let got = point(&found["at"]);
    let want = on_front(&doc, top);
    assert!(near(got[0], want[0]) && near(got[1], want[1]), "{found}");
    // Beside the picks and above them: always square to the edge.
    for place in [[20.0, 0.0], [45.0, 25.0]] {
        let at = on_front(&doc, place);
        let id = command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "dimension", "picks": [first["pick"], found["pick"]], "at": at}),
        )["annotation"]
            .clone();
        let entry = annotation(&doc, &id);
        assert_eq!(entry["along"], "vertical", "{entry}");
        assert!(
            near(entry["value"].as_f64().unwrap(), CIRCLE[1] + RADIUS + 20.0),
            "{entry}"
        );
    }
}

/// The Dimension tool's Type Tangent Near and Tangent Far (mitcad#5674,
/// GitHub #1771) with the circle picked first and the slanted edge second:
/// the circle's stored pick asked with `tangent` against the edge gives the
/// same tangent points, and the dimension the same values, as the other
/// order; a pick that is no whole round gives none.
#[test]
fn a_circle_picked_first_takes_its_tangent_point_against_the_edge_picked_second() {
    let (mut doc, _) = drawing();
    let edge = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_front(&doc, SLANTED_MIDDLE)}),
    );
    assert_eq!(edge["seen"], "line", "{edge}");
    // The circle clicked first on its rim: the circle, whole.
    let on_rim = [CIRCLE[0], CIRCLE[1] + RADIUS];
    let circle = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_front(&doc, on_rim)}),
    );
    assert_eq!(circle["seen"], "circle", "{circle}");
    let centre = from_slanted(CIRCLE);
    let far_at = [CIRCLE[0] + RADIUS * AWAY[0], CIRCLE[1] + RADIUS * AWAY[1]];
    let near_at = [CIRCLE[0] - RADIUS * AWAY[0], CIRCLE[1] - RADIUS * AWAY[1]];
    let from_edge = json!([on_front(&doc, SLANTED[0]), on_front(&doc, SLANTED[1])]);
    for (side, at, value) in [
        ("far", far_at, centre + RADIUS),
        ("near", near_at, centre - RADIUS),
    ] {
        let found = query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                   "pick": circle["pick"], "tangent": side,
                   "from": edge["at"], "from_edge": from_edge}),
        );
        assert_eq!(found["seen"], "point", "{found}");
        assert_eq!(found["tangent"], side, "{found}");
        assert!(found["pick"]["extreme"].is_array(), "{found}");
        let got = point(&found["at"]);
        let want = on_front(&doc, at);
        assert!(near(got[0], want[0]) && near(got[1], want[1]), "{found}");
        // The round first, the edge second: square to the edge, as the
        // other order measures it.
        let id = add(&mut doc, "dimension", None, [&found, &edge]);
        let entry = annotation(&doc, &id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert_eq!(entry["along"], "aligned", "{entry}");
        assert!(near(entry["value"].as_f64().unwrap(), value), "{entry}");
    }
    // The edge's own pick is no round: nothing.
    let none = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "pick": edge["pick"], "tangent": "far", "from": on_front(&doc, CIRCLE)}),
    );
    assert!(none["pick"].is_null(), "{none}");
    // A list of a stored pick is still refused.
    let asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                       "pick": circle["pick"], "choices": true});
    let refused = doc.query(&asked.to_string()).unwrap_err().to_string();
    assert!(refused.contains("no list"), "{refused}");
}
