// SPDX-License-Identifier: MIT
//! A centerline between circles seen edge on (mitcad#5416) on the mock
//! kernel: a turned part's end faces' rims seen from the side, or in a
//! section through its axis, are drawn as parallel straight lines, and
//! Centerline on two of them draws the line halfway between those lines,
//! square to the axis and over both (the larger rim sets its length), not
//! the axis through their centres. A rim and a parallel straight edge, or
//! a section's cut line beside a rim, do the same. The line follows the
//! part's length, its Start Offset and End Offset move its ends (and the
//! dimension from them), and a pick under the pointer says it is a circle
//! seen edge on. Unchanged: two circles seen end on, and two circles
//! drawn on one line, give the line through their centres.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// How far a centerline runs past its line (paper mm).
const BEYOND: f64 = 2.5;

/// The turned part's axis: x 20, y 15, along z.
const AXIS: [f64; 2] = [20.0, 15.0];

/// The end faces' rims' radii: the low end's the larger one.
const LOW_RIM: f64 = 15.0;
const HIGH_RIM: f64 = 12.0;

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

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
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

/// Where a point of a view at 1:1 is on the sheet: its place (where it
/// draws the model's origin) plus the point (the front view draws x to
/// the right and z upward, the top view x and y).
fn on_view(doc: &Document<MockKernel>, id: u64, at: [f64; 2]) -> [f64; 2] {
    let place = point(&view(doc, id)["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// The edges of the turned part, by their names.
struct Edges {
    /// The low end face's outer rim (z 0, radius [`LOW_RIM`]).
    low_rim: String,
    /// The high end face's outer rim (z `length`, radius [`HIGH_RIM`]).
    high_rim: String,
    /// A straight edge on the high end face across the axis (x 6 to 34).
    high_edge: String,
    /// A small hole's rim on the high end face off the axis (centre x 12,
    /// radius 2).
    hole: String,
}

/// A 40 x 30 block (F2.b0) `length` long along z standing for a turned
/// part about [`AXIS`]: its edges at z 0 are the low end face's rim and a
/// bore's (radius 6), at z `length` the high end face's rim, a straight
/// edge across the axis and a small hole's rim off it; all whole circles
/// square to the axis. Given a document, its edges set again (after an
/// edit of the block); else a drawing on A3 with a front view (view 1)
/// and a top view (view 2), both at 1:1.
fn turned(doc: Option<Document<MockKernel>>, length: f64) -> (Document<MockKernel>, Edges) {
    let fresh = doc.is_none();
    let mut doc = doc.unwrap_or_else(|| {
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                  "extent": {"type": "distance", "distance": length}, "operation": "new_body"}},
            ]),
        );
        doc
    });
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let find = |side: &str, with: &str| {
        names
            .iter()
            .find(|n| n.contains(side) && n.contains(with))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {side} and {with}: {names:?}"))
    };
    let circle = |center: [f64; 2], z: f64, radius: f64| CurveGeometry::Circle {
        center: [center[0], center[1], z],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [center[0] + radius, center[1], z],
        end: [center[0] + radius, center[1], z],
    };
    let edges = Edges {
        low_rim: find("F2:side(c1[c4,c2])", ":start("),
        high_rim: find("F2:side(c3[c2,c4])", ":end("),
        high_edge: find("F2:side(c1[c4,c2])", ":end("),
        hole: find("F2:side(c2[c1,c3])", ":end("),
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(edges.low_rim.clone(), circle(AXIS, 0.0, LOW_RIM));
        curves.insert(
            find("F2:side(c3[c2,c4])", ":start("),
            circle(AXIS, 0.0, 6.0),
        );
        curves.insert(edges.high_rim.clone(), circle(AXIS, length, HIGH_RIM));
        curves.insert(
            edges.high_edge.clone(),
            CurveGeometry::Line {
                start: [6.0, AXIS[1], length],
                end: [34.0, AXIS[1], length],
            },
        );
        curves.insert(edges.hole.clone(), circle([12.0, AXIS[1]], length, 2.0));
    }
    // The end faces are planes.
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        surfaces.insert(
            format!("F2:start({R})"),
            SurfaceGeometry::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, -1.0],
            },
        );
        surfaces.insert(
            format!("F2:end({R})"),
            SurfaceGeometry::Plane {
                origin: [0.0, 0.0, length],
                normal: [0.0, 0.0, 1.0],
            },
        );
    }
    if fresh {
        command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
                   "at": [100, 90], "scale": "1:1"}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
                   "at": [100, 210], "scale": "1:1"}),
        );
    }
    (doc, edges)
}

fn edge(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name})
}

/// A centerline of `picks` on a view: its id, not broken.
fn centerline(doc: &mut Document<MockKernel>, view: u64, picks: Value) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
               "type": "centerline", "picks": picks}),
    );
    let id = added["annotation"].clone();
    let entry = annotation(doc, &id);
    assert_eq!(entry["broken"], false, "{entry}");
    id
}

/// The lines annotation `id` draws, all level at one sheet y: that y and
/// the lowest and highest sheet x they reach.
fn level_span(doc: &Document<MockKernel>, id: &Value) -> (f64, f64, f64) {
    let group = sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"));
    let lines: Vec<([f64; 2], [f64; 2])> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            Some((point(&line[0]), point(&line[1])))
        })
        .collect();
    assert!(!lines.is_empty(), "{group}");
    let y = lines[0].0[1];
    for (a, b) in &lines {
        assert!(near(a[1], y) && near(b[1], y), "not level: {group}");
    }
    let low = lines
        .iter()
        .flat_map(|(a, b)| [a[0], b[0]])
        .fold(f64::INFINITY, f64::min);
    let high = lines
        .iter()
        .flat_map(|(a, b)| [a[0], b[0]])
        .fold(f64::NEG_INFINITY, f64::max);
    (y, low, high)
}

fn assert_span(span: (f64, f64, f64), y: f64, low: f64, high: f64) {
    assert!(
        near(span.0, y) && near(span.1, low) && near(span.2, high),
        "{span:?}, want y {y}, x {low} to {high}"
    );
}

/// A pick as the view shows it now (the words under the pointer come from
/// this answer).
fn pick_answer(doc: &Document<MockKernel>, view: u64, pick: Value) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view, "pick": pick}),
    )
}

#[test]
fn two_rims_seen_from_the_side_give_the_halfway_centerline_that_follows_the_part() {
    let (mut doc, edges) = turned(None, 20.0);
    let id = centerline(
        &mut doc,
        1,
        json!([edge(&edges.low_rim), edge(&edges.high_rim)]),
    );
    // Halfway between the rims' lines (z 10), square to the axis, over
    // the larger rim (x 5 to 35) and run on past it: not the axis.
    let left = on_view(&doc, 1, [AXIS[0] - LOW_RIM - BEYOND, 10.0]);
    let right = on_view(&doc, 1, [AXIS[0] + LOW_RIM + BEYOND, 10.0]);
    assert_span(level_span(&doc, &id), left[1], left[0], right[0]);

    // Its ends are points a dimension measures from: 35 apart.
    let end = |point: &str| {
        json!({"body": "F2.b0", "edge": edges.low_rim, "point": point,
               "drawn": {"kind": "centerline", "centerline": id}})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [end("start"), end("end")]}),
    );
    let dimension = added["annotation"].clone();
    let value = |doc: &Document<MockKernel>| {
        let entry = annotation(doc, &dimension);
        assert_eq!(entry["broken"], false, "{entry}");
        entry["value"].as_f64().unwrap()
    };
    assert!(near(value(&doc), 2.0 * (LOW_RIM + BEYOND)));

    // Start Offset 1 and End Offset 3 (paper mm at 1:1): 4 longer, still
    // halfway, and the dimension from its ends follows.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "reach": {"start": 1, "end": 3}}),
    );
    let (y, low, high) = level_span(&doc, &id);
    assert!(near(y, left[1]), "{y}");
    assert!(
        near(high - low, 2.0 * (LOW_RIM + BEYOND) + 4.0),
        "{low} {high}"
    );
    assert!(near(value(&doc), 2.0 * (LOW_RIM + BEYOND) + 4.0));

    // The part 30 long: halfway is now z 15.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    let (doc, _) = turned(Some(doc), 30.0);
    assert_eq!(annotation(&doc, &id)["broken"], false);
    let (y, low, high) = level_span(&doc, &id);
    assert!(near(y, on_view(&doc, 1, [0.0, 15.0])[1]), "{y}");
    assert!(
        near(high - low, 2.0 * (LOW_RIM + BEYOND) + 4.0),
        "{low} {high}"
    );
}

#[test]
fn a_rim_beside_a_parallel_straight_edge_gives_the_halfway_centerline() {
    let (mut doc, edges) = turned(None, 20.0);
    // The low rim (x 5 to 35 at z 0) and the straight edge (x 6 to 34 at
    // z 20): halfway, z 10, over both.
    let id = centerline(
        &mut doc,
        1,
        json!([edge(&edges.low_rim), edge(&edges.high_edge)]),
    );
    let left = on_view(&doc, 1, [AXIS[0] - LOW_RIM - BEYOND, 10.0]);
    let right = on_view(&doc, 1, [AXIS[0] + LOW_RIM + BEYOND, 10.0]);
    assert_span(level_span(&doc, &id), left[1], left[0], right[0]);

    // The pick under the pointer says which: a circle seen edge on, drawn
    // as a line; a straight edge and a circle seen end on do not.
    let rim = pick_answer(&doc, 1, edge(&edges.low_rim));
    assert_eq!(rim["seen"], "circle", "{rim}");
    assert_eq!(rim["edge_on"], true, "{rim}");
    let straight = pick_answer(&doc, 1, edge(&edges.high_edge));
    assert_eq!(straight["seen"], "line", "{straight}");
    assert!(straight.get("edge_on").is_none(), "{straight}");
    let end_on = pick_answer(&doc, 2, edge(&edges.high_rim));
    assert_eq!(end_on["seen"], "circle", "{end_on}");
    assert!(end_on.get("edge_on").is_none(), "{end_on}");
}

#[test]
fn circles_end_on_or_drawn_on_one_line_keep_the_line_through_their_centers() {
    let (mut doc, edges) = turned(None, 20.0);
    let picks = json!([edge(&edges.hole), edge(&edges.high_rim)]);
    // Seen end on from the top: through the hole's centre (x 12) and the
    // axis (x 20), run on past each rim.
    let id = centerline(&mut doc, 2, picks.clone());
    let left = on_view(&doc, 2, [12.0 - 2.0 - BEYOND, AXIS[1]]);
    let right = on_view(&doc, 2, [AXIS[0] + HIGH_RIM + BEYOND, AXIS[1]]);
    assert_span(level_span(&doc, &id), left[1], left[0], right[0]);
    // From the front both are drawn on the high end face's line (z 20):
    // still the line through their centres, run on past each.
    let id = centerline(&mut doc, 1, picks);
    let left = on_view(&doc, 1, [12.0 - BEYOND, 20.0]);
    let right = on_view(&doc, 1, [AXIS[0] + BEYOND, 20.0]);
    assert_span(level_span(&doc, &id), left[1], left[0], right[0]);
}

#[test]
fn in_a_section_rims_and_a_cut_line_give_the_halfway_centerline() {
    let (mut doc, edges) = turned(None, 20.0);
    // A section through the axis (y 15 of the top view), its cut face the
    // whole part's, x 0 to 40 and z 0 to 20.
    doc.kernel().cuts_sections.set(true);
    let at = |x: f64, z: f64| [x, AXIS[1], z];
    *doc.kernel().drawn_cuts.borrow_mut() = vec![vec![vec![
        at(0.0, 0.0),
        at(40.0, 0.0),
        at(40.0, 20.0),
        at(0.0, 20.0),
    ]]];
    let line = [
        on_view(&doc, 2, [-5.0, AXIS[1]]),
        on_view(&doc, 2, [45.0, AXIS[1]]),
    ];
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 2,
               "line": line, "flip": true, "at": [300, 150]}),
    )["view"]
        .as_u64()
        .unwrap();
    // The part is drawn from its box's low corner, z upward; the axis
    // (x 20) is 20 in from the box's side either way the section looks.
    let low = point(&view(&doc, section)["box"][0]);
    let (axis_x, middle) = (low[0] + AXIS[0], low[1] + 10.0);

    // The two rims: halfway (z 10), over the larger one.
    let id = centerline(
        &mut doc,
        section,
        json!([edge(&edges.low_rim), edge(&edges.high_rim)]),
    );
    assert_span(
        level_span(&doc, &id),
        middle,
        axis_x - LOW_RIM - BEYOND,
        axis_x + LOW_RIM + BEYOND,
    );

    // The low end face's cut line (z 0, x 0 to 40) under a click away
    // from the rims, beside the high rim: halfway, over the cut line.
    let cut = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": section, "type": "centerline",
               "at": [axis_x + 17.7, low[1] + 0.2]}),
    );
    assert!(cut["pick"]["on_cut"].is_array(), "{cut}");
    assert_eq!(cut["seen"], "line", "{cut}");
    let id = centerline(
        &mut doc,
        section,
        json!([edge(&edges.high_rim), cut["pick"]]),
    );
    assert_span(
        level_span(&doc, &id),
        middle,
        axis_x - 20.0 - BEYOND,
        axis_x + 20.0 + BEYOND,
    );
}
