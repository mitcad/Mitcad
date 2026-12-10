// SPDX-License-Identifier: MIT
//! Where the lines of an edge extension of two edges cross, as a point a
//! dimension picks (mitcad#4117, GitHub mitcad/Mitcad#1400) on the mock
//! kernel: a plate with a rounded corner and a chamfered corner, an edge
//! extension on each corner's two edges; `drawing_pick` offers each
//! crossing as a point to a dimension's clicks, hover and pick list
//! (`extension_crossing`), not to other annotations; a dimension from a
//! crossing to a hole's centre, to a straight edge and to the other
//! crossing, an ordinate and a chain measure the theoretical sharp
//! corners, follow a change of the corner's radius and of the plate's
//! size, and are broken in words when the extension goes. Two straight
//! edges picked in Auto still make an angle.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The chamfer's size at the plate's corner (0, 0), the hole's centre and
/// radius.
const CHAMFER: f64 = 8.0;
const HOLE_AT: [f64; 2] = [50.0, 30.0];
const HOLE: f64 = 5.0;

/// The plate's edges among its block's: their places in `names`.
const RIGHT: usize = 0;
const TOP: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;
const BEVEL: usize = 4;
const ROUND: usize = 5;
const HOLE_EDGE: usize = 6;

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

fn value(entry: &Value) -> f64 {
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

fn line(start: [f64; 2], end: [f64; 2]) -> CurveGeometry {
    CurveGeometry::Line {
        start: [start[0], start[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

/// An arc on the plate's top, counter-clockwise about `center` from
/// `start` to `end`; a whole circle when they are one point.
fn arc(center: [f64; 2], radius: f64, start: [f64; 2], end: [f64; 2]) -> CurveGeometry {
    CurveGeometry::Circle {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [start[0], start[1], 20.0],
        end: [end[0], end[1], 20.0],
    }
}

/// The plate's top as `width` x `height`: its corner (width, height)
/// rounded by `round`, its corner (0, 0) chamfered by `CHAMFER`, a hole at
/// `HOLE_AT`; the block's other edges on the hole's circle.
fn shape(doc: &Document<MockKernel>, names: &[String], width: f64, height: f64, round: f64) {
    let hole = arc(
        HOLE_AT,
        HOLE,
        [HOLE_AT[0] + HOLE, HOLE_AT[1]],
        [HOLE_AT[0] + HOLE, HOLE_AT[1]],
    );
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(RIGHT, line([width, 0.0], [width, height - round]));
    set(TOP, line([width - round, height], [0.0, height]));
    set(BOTTOM, line([CHAMFER, 0.0], [width, 0.0]));
    set(LEFT, line([0.0, height], [0.0, CHAMFER]));
    set(BEVEL, line([0.0, CHAMFER], [CHAMFER, 0.0]));
    set(
        ROUND,
        arc(
            [width - round, height - round],
            round,
            [width, height - round],
            [width - round, height],
        ),
    );
    for i in HOLE_EDGE..names.len() {
        set(i, hole.clone());
    }
}

/// A plate like the report's: a 100 x 60 x 20 block (F2.b0) shaped by
/// [`shape`] with a rounded corner of 10; a drawing whose view 1 looks at
/// its top at 1:1; an edge extension on the rounded corner's two edges and
/// one on the chamfered corner's (their ids returned with the edges'
/// names).
fn plate() -> (Document<MockKernel>, Vec<String>, Value, Value) {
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
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() > HOLE_EDGE, "{names:?}");
    shape(&doc, &names, 100.0, 60.0, 10.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    let extension = |doc: &mut Document<MockKernel>, a: usize, b: usize| {
        let added = command(
            doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "edge_extension",
                   "picks": [{"body": "F2.b0", "edge": names[a]}, {"body": "F2.b0", "edge": names[b]}]}),
        );
        let entry = annotation(doc, &added["annotation"]);
        assert_eq!(entry["broken"], false, "{entry}");
        added["annotation"].clone()
    };
    let rounded = extension(&mut doc, RIGHT, TOP);
    let chamfered = extension(&mut doc, BOTTOM, LEFT);
    (doc, names, rounded, chamfered)
}

/// Where a point of the plate's top is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the top view");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// What a click at a point of the top picks for an annotation `type`
/// (none: a dimension whose picks choose its type).
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": on_top(doc, at)});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// The pick of where the lines of the edge extension `extension` cross, as
/// an agent gives it: its first edge and the extension.
fn crossing(names: &[String], first: usize, extension: &Value) -> Value {
    json!({"body": "F2.b0", "edge": names[first],
           "drawn": {"kind": "edge_extension", "extension": extension}})
}

/// A dimension of `picks` (picks or sheet points) of a `type`, along a
/// direction or none; its entry, not broken.
fn dimension(
    doc: &mut Document<MockKernel>,
    kind: &str,
    along: Option<&str>,
    picks: Value,
) -> Value {
    let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                         "type": kind, "picks": picks});
    if let Some(along) = along {
        add["along"] = json!(along);
    }
    let added = command(doc, add);
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

/// Whether an answer of `drawing_pick` is a crossing of `extension`, seen
/// as a point where its lines cross (`at`, on the top).
fn is_crossing(
    doc: &Document<MockKernel>,
    answer: &Value,
    extension: &Value,
    at: [f64; 2],
) -> bool {
    let sheet_at = on_top(doc, at);
    answer["extension_crossing"] == true
        && answer["seen"] == "point"
        && answer["pick"]["drawn"]["kind"] == "edge_extension"
        && answer["pick"]["drawn"]["extension"] == *extension
        && answer["pick"].get("point").is_none()
        && near(point(&answer["at"])[0], sheet_at[0])
        && near(point(&answer["at"])[1], sheet_at[1])
}

#[test]
fn a_crossing_is_a_point_for_a_dimensions_clicks_only() {
    let (doc, names, rounded, chamfered) = plate();
    // Beside the rounded corner's sharp corner (100, 60): its arc lies
    // over 4 mm off, its edges' ends 10 mm.
    let beside = [100.6, 60.4];
    for kind in [None, Some("linear"), Some("ordinate")] {
        let picked = pick_at(&doc, beside, kind);
        assert!(
            is_crossing(&doc, &picked, &rounded, [100.0, 60.0]),
            "{kind:?}: {picked}"
        );
        assert_eq!(picked["pick"]["edge"], names[RIGHT].as_str(), "{picked}");
    }
    // The Auto: a point alone measures nothing; a second pick is wanted.
    let auto = pick_at(&doc, beside, None);
    assert_eq!(auto["alone"], false, "{auto}");
    // The chamfered corner's: (0, 0), its chamfer over 5 mm off.
    let other = pick_at(&doc, [0.5, -0.6], None);
    assert!(is_crossing(&doc, &other, &chamfered, [0.0, 0.0]), "{other}");
    // Not for what is no dimension of points: a note, an angle, a
    // diameter, a centre mark.
    for kind in ["note", "angle", "diameter", "center_mark", "balloon"] {
        let picked = pick_at(&doc, beside, Some(kind));
        assert_ne!(picked["extension_crossing"], true, "{kind}: {picked}");
    }
    // A press held still lists it.
    let held = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
               "at": on_top(&doc, beside), "choices": true}),
    );
    let choices = held["choices"].as_array().expect("a pick list");
    assert!(
        choices
            .iter()
            .any(|c| is_crossing(&doc, c, &rounded, [100.0, 60.0])),
        "{held}"
    );
    // On the rounded corner's arc, away from the crossing: the arc.
    let on_arc = pick_at(&doc, [90.0 + 10.0 * 0.6, 50.0 + 10.0 * 0.8], None);
    assert_eq!(on_arc["seen"], "circle", "{on_arc}");
    assert_ne!(on_arc["extension_crossing"], true, "{on_arc}");
}

#[test]
fn dimensions_from_a_crossing_measure_the_sharp_corner_and_follow_the_model() {
    let (mut doc, names, rounded, chamfered) = plate();
    let corner = crossing(&names, RIGHT, &rounded);
    let other = crossing(&names, BOTTOM, &chamfered);
    let centre = json!({"body": "F2.b0", "edge": names[HOLE_EDGE], "point": "center"});
    let bottom = json!({"body": "F2.b0", "edge": names[BOTTOM]});
    // To the hole's centre: 50 along x.
    let to_hole = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([corner, centre]),
    );
    assert!(near(value(&to_hole), 50.0), "{to_hole}");
    assert_eq!(to_hole["picks"][0]["drawn"]["kind"], "edge_extension");
    // To the bottom edge: the plate's height, 60.
    let to_edge = dimension(
        &mut doc,
        "linear",
        Some("vertical"),
        json!([corner, bottom]),
    );
    assert!(near(value(&to_edge), 60.0), "{to_edge}");
    // To the other crossing: the plate's diagonal between its sharp
    // corners.
    let across = dimension(&mut doc, "linear", Some("aligned"), json!([other, corner]));
    assert!(near(value(&across), 100f64.hypot(60.0)), "{across}");
    // An ordinate from the chamfered corner's crossing to the rounded's.
    let ordinate = dimension(
        &mut doc,
        "ordinate",
        Some("horizontal"),
        json!([other, corner]),
    );
    assert!(near(value(&ordinate).abs(), 100.0), "{ordinate}");
    // A chain from one crossing over the hole's centre to the other.
    let below = on_top(&doc, [50.0, -20.0]);
    let chain = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "series": "chain", "along": "horizontal", "at": below,
               "picks": [other, centre, corner]}),
    );
    let links: Vec<Value> = chain["annotations"].as_array().unwrap().clone();
    assert_eq!(links.len(), 2, "{chain}");
    for id in &links {
        let link = annotation(&doc, id);
        assert_eq!(link["broken"], false, "{link}");
        assert!(near(value(&link), 50.0), "{link}");
    }
    // Clicks: a linear dimension's click beside the crossing picks it.
    let clicks = json!([on_top(&doc, [100.5, 60.5]), on_top(&doc, [0.4, -0.5])]);
    let clicked = dimension(&mut doc, "linear", Some("horizontal"), clicks);
    assert_eq!(
        clicked["picks"][0]["drawn"]["extension"], rounded,
        "{clicked}"
    );
    assert_eq!(
        clicked["picks"][1]["drawn"]["extension"], chamfered,
        "{clicked}"
    );
    assert!(near(value(&clicked), 100.0), "{clicked}");

    // The rounded corner's radius 10 -> 20: its sharp corner stays where it
    // is, and so do the values.
    shape(&doc, &names, 100.0, 60.0, 20.0);
    for (entry, expected) in [(&to_hole, 50.0), (&to_edge, 60.0), (&clicked, 100.0)] {
        let now = annotation(&doc, &entry["id"]);
        assert_eq!(now["broken"], false, "{now}");
        assert!(near(value(&now), expected), "{now}");
    }
    // The plate 120 x 70: the sharp corner moves with its edges.
    shape(&doc, &names, 120.0, 70.0, 20.0);
    for (entry, expected) in [
        (&to_hole, 70.0),
        (&to_edge, 70.0),
        (&across, 120f64.hypot(70.0)),
        (&clicked, 120.0),
    ] {
        let now = annotation(&doc, &entry["id"]);
        assert_eq!(now["broken"], false, "{now}");
        assert!(near(value(&now), expected), "{now}");
    }
    let ordinate = annotation(&doc, &ordinate["id"]);
    assert!(near(value(&ordinate).abs(), 120.0), "{ordinate}");
}

#[test]
fn a_crossing_whose_extension_is_gone_or_parallel_breaks_its_dimension_in_words() {
    let (mut doc, names, rounded, chamfered) = plate();
    let corner = crossing(&names, RIGHT, &rounded);
    let centre = json!({"body": "F2.b0", "edge": names[HOLE_EDGE], "point": "center"});
    let kept = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([crossing(&names, BOTTOM, &chamfered), centre]),
    );
    let gone = dimension(
        &mut doc,
        "linear",
        Some("horizontal"),
        json!([corner, centre]),
    );
    // The rounded corner's edges made parallel: their lines do not meet.
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(names[TOP].clone(), line([100.0, 30.0], [100.0, 40.0]));
    }
    let parallel = annotation(&doc, &gone["id"]);
    assert_eq!(parallel["broken"], true, "{parallel}");
    assert!(
        parallel["error"]
            .as_str()
            .is_some_and(|e| e.contains("parallel")),
        "{parallel}"
    );
    shape(&doc, &names, 100.0, 60.0, 10.0);
    assert_eq!(annotation(&doc, &gone["id"])["broken"], false);
    // The rounded corner's edge extension deleted: the dimension on its
    // crossing is broken and says why; the other stays.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": rounded}),
    );
    let broken = annotation(&doc, &gone["id"]);
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(
        broken["error"]
            .as_str()
            .is_some_and(|e| e.contains("edge extension") && e.contains("gone")),
        "{broken}"
    );
    let still = annotation(&doc, &kept["id"]);
    assert_eq!(still["broken"], false, "{still}");
    assert!(near(value(&still), 50.0), "{still}");
    // No longer offered where it was.
    let there = pick_at(&doc, [100.6, 60.4], None);
    assert_ne!(there["extension_crossing"], true, "{there}");
}

#[test]
fn a_crossing_is_refused_where_no_point_is_measured_to() {
    let (mut doc, names, rounded, _) = plate();
    let corner = crossing(&names, RIGHT, &rounded);
    for kind in ["angle", "diameter", "radius"] {
        let refused = doc
            .command(
                &json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                "type": kind, "picks": if kind == "angle" {
                    json!([corner, {"body": "F2.b0", "edge": names[BEVEL]}])
                } else {
                    json!([corner])
                }})
                .to_string(),
            )
            .expect_err("no angle, radius or diameter to a crossing");
        assert!(
            refused.to_string().contains("edge extension"),
            "{kind}: {refused}"
        );
    }
    // A point of its first edge given with it: refused too.
    let mut with_point = corner.clone();
    with_point["point"] = json!("start");
    let refused = doc
        .command(
            &json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                    "type": "linear", "along": "horizontal",
                    "picks": [with_point, {"body": "F2.b0", "edge": names[HOLE_EDGE], "point": "center"}]})
            .to_string(),
        )
        .expect_err("a crossing with a point");
    assert!(refused.to_string().contains("edge extension"), "{refused}");
}

#[test]
fn two_straight_edges_still_make_an_angle_and_the_extension_is_drawn_as_before() {
    let (mut doc, names, rounded, _) = plate();
    // The right edge and the chamfer, picked by clicks in the Auto.
    let clicks = json!([on_top(&doc, [100.0, 25.0]), on_top(&doc, [4.0, 4.0])]);
    let angle = dimension(&mut doc, "dimension", None, clicks);
    assert_eq!(angle["type"], "angle", "{angle}");
    // The edges' picks are the edges, not a crossing.
    for pick in angle["picks"].as_array().unwrap() {
        assert!(pick.get("drawn").is_none(), "{angle}");
    }
    // The extension draws its two lines to 2 mm past the corner (100, 60)
    // on the sheet at 1:1, as before.
    let extension = annotation(&doc, &rounded);
    assert_eq!(extension["broken"], false, "{extension}");
    assert_eq!(extension["picks"][0]["edge"], names[RIGHT].as_str());
}
