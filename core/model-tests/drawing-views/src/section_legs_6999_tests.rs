// SPDX-License-Identifier: MIT
//! A section view along a line of more than one leg shades, picks,
//! dimensions and marks each leg by its own plane, and an angled section's
//! legs where the view draws them, turned about their bends (mitcad#6999):
//! an offset section, an angled one of one bend and one of three.
//!
//! Five boxes on the ground, seen from the front (x to the right, z up):
//!
//! | body | x | y | z |
//! |---|---|---|---|
//! | F2.b0, the block | 0 to 40 | 0 to 30 | 0 to 20 |
//! | F4.b0, the plate | 0 to 15 | 30 to 50 | 0 to 5 |
//! | F6.b0, the step | 25 to 35 | 30 to 50 | 0 to 8 |
//! | F8.b0, the strip | 22 to 28 | 60 to 80 | 0 to 2 |
//! | F10.b0, the tower | 25 to 35 | 90 to 110 | 0 to 30 |
//!
//! The angled lines bend at right angles, so that every length is a whole
//! number: along z 12 to x 20 and down it (one bend, on x - z = 8), or
//! down it to z 6, along that to x 30 and down that (three bends, on
//! x - z = 8, 14 and 24). They keep what lies below. Laid in one line, a
//! point of the legs lies at x on the first, at 20 + (12 - z) on the
//! second, at 26 + (x - 20) on the third and at 36 + (6 - z) on the fourth.
//!
//! The mock kernel draws a box's edges and its cut faces leg by leg
//! (`cuts_along_legs`), as the kernel does.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder, Kernel};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const PLATE: &str = "F4.b0";
const STEP: &str = "F6.b0";
const STRIP: &str = "F8.b0";
const TOWER: &str = "F10.b0";

const ONE_BEND: [[f64; 2]; 3] = [[5.0, 12.0], [20.0, 12.0], [20.0, 2.0]];
const THREE_BENDS: [[f64; 2]; 5] = [
    [5.0, 12.0],
    [20.0, 12.0],
    [20.0, 6.0],
    [30.0, 6.0],
    [30.0, 1.0],
];
/// Up x 20 to z 15, across to x 30 and up it.
const OUTWARD: [[f64; 2]; 4] = [[20.0, 5.0], [20.0, 15.0], [30.0, 15.0], [30.0, 35.0]];
/// Up x 30 to z 15, back to x 20 and up it.
const INWARD: [[f64; 2]; 4] = [[30.0, 5.0], [30.0, 15.0], [20.0, 15.0], [20.0, 35.0]];

type Line = ([f64; 2], [f64; 2]);
/// A rectangle of a view: from and to along its x and its y.
type Rect = [f64; 4];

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The five boxes, the kernel cutting them leg by leg.
fn bodies() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let boxes = [
        ([0, 0], [40, 30, 20]),
        ([0, 30], [15, 20, 5]),
        ([25, 30], [10, 20, 8]),
        ([22, 60], [6, 20, 2]),
        ([25, 90], [10, 20, 30]),
    ];
    for (k, (corner, size)) in boxes.into_iter().enumerate() {
        let sketch = format!("F{}", 2 * k + 1);
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner,
                 "width": size[0], "height": size[1]},
                {"cmd": "add_feature", "def": {"type": "extrude",
                  "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": size[2]}, "operation": "new_body"}},
            ]),
        );
    }
    cut_leg_by_leg(&doc);
    doc
}

fn cut_leg_by_leg(doc: &Document<MockKernel>) {
    let kernel = doc.kernel();
    kernel.cuts_sections.set(true);
    kernel.cuts_along_legs.set(true);
    kernel.lists_geometry.set(true);
}

/// The body's edge `k` given these ends; its name.
fn edge(
    doc: &Document<MockKernel>,
    body: &str,
    k: usize,
    start: [f64; 3],
    end: [f64; 3],
) -> String {
    let uid: BodyUid = body.parse().unwrap();
    let name = doc
        .kernel()
        .edges(doc.body_shape(uid).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .nth(k)
        .unwrap_or_else(|| panic!("{body} has no edge {k}"));
    doc.kernel()
        .edge_curves
        .borrow_mut()
        .insert(name.clone(), CurveGeometry::Line { start, end });
    name
}

/// A drawing with the bodies' front view at 1:1.
fn draw_front(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 200], "scale": "1:1"}),
    );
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

/// A section of the front view with these fields; its id.
fn section(doc: &mut Document<MockKernel>, fields: Value) -> u64 {
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "at": [300, 150]});
    for (k, v) in fields.as_object().unwrap() {
        add[k] = v.clone();
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// The sheet points of these places (the model's x and z) on the front
/// view.
fn on_front(doc: &Document<MockKernel>, corners: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let place = point(&view(doc, 1)["place"]);
    corners
        .iter()
        .map(|c| [place[0] + c[0], place[1] + c[1]])
        .collect()
}

/// A shaded section of the front view along these corners.
fn along(doc: &mut Document<MockKernel>, cut: &str, corners: &[[f64; 2]]) -> u64 {
    let path = on_front(doc, corners);
    section(
        doc,
        json!({"path": path, "cut": cut, "style": {"shaded": true}}),
    )
}

/// The items of a view on the sheet.
fn items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    let name = view(doc, id)["group"].clone();
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == name)
        .unwrap_or_else(|| panic!("no group {name} of view {id}"))["items"]
        .as_array()
        .unwrap()
        .clone()
}

/// The straight lines a view draws of the bodies, on the sheet.
fn lines(doc: &Document<MockKernel>, id: u64) -> Vec<Line> {
    items(doc, id)
        .iter()
        .filter(|item| item.get("line").is_some() && item["pen"] != "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// The box of a view's lines: its lower left and its upper right corner.
fn extent(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], [f64; 2]) {
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (a, b) in lines(doc, id) {
        for p in [a, b] {
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    (low, high)
}

/// The shaded polygons of a view, measured from the lower left corner of
/// its lines.
fn shades(doc: &Document<MockKernel>, id: u64) -> Vec<Vec<[f64; 2]>> {
    let (low, _) = extent(doc, id);
    items(doc, id)
        .iter()
        .filter_map(|item| item.get("shade"))
        .map(|polygon| {
            polygon
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let p = point(p);
                    [p[0] - low[0], p[1] - low[1]]
                })
                .collect()
        })
        .collect()
}

fn area(polygon: &[[f64; 2]]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// That a view's shading covers these rectangles (measured from the lower
/// left corner of its lines) and nothing else.
fn assert_shaded(doc: &Document<MockKernel>, id: u64, wanted: &[Rect]) {
    let polygons = shades(doc, id);
    let mut covered = vec![0.0; wanted.len()];
    for polygon in &polygons {
        let of = wanted.iter().position(|[x0, x1, y0, y1]| {
            polygon.iter().all(|p| {
                p[0] > x0 - 1e-6 && p[0] < x1 + 1e-6 && p[1] > y0 - 1e-6 && p[1] < y1 + 1e-6
            })
        });
        let Some(of) = of else {
            panic!("color outside {wanted:?}: {polygon:?}");
        };
        covered[of] += area(polygon);
    }
    for ([x0, x1, y0, y1], covered) in wanted.iter().zip(&covered) {
        let whole = (x1 - x0) * (y1 - y0);
        assert!(
            (covered - whole).abs() < 1e-3,
            "{covered} of {whole} at {x0} to {x1}, {y0} to {y1}: {polygons:?}"
        );
    }
}

/// How a view marks a pick of an edge, measured from the lower left corner
/// of its lines, its ends in order; None when the view shows nothing of
/// it. The mark lies on a line the view draws.
fn marked(doc: &Document<MockKernel>, id: u64, pick: Value) -> Option<Line> {
    let answer = query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id, "pick": pick}),
    );
    if answer["pick"].is_null() {
        return None;
    }
    assert_eq!(answer["seen"], "line", "{answer}");
    let ends = answer["items"][0]["line"].clone();
    let (a, b) = (point(&ends[0]), point(&ends[1]));
    let on = |(p, q): &Line| {
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let length = dx.hypot(dy);
        length > 1e-6
            && [a, b].iter().all(|m| {
                let (ex, ey) = (m[0] - p[0], m[1] - p[1]);
                let t = (ex * dx + ey * dy) / length;
                ((ex * dy - ey * dx) / length).abs() < 1e-6 && t > -1e-6 && t < length + 1e-6
            })
    };
    assert!(lines(doc, id).iter().any(on), "on no line: {answer}");
    let (low, _) = extent(doc, id);
    let mut ends = [a, b].map(|p| [p[0] - low[0], p[1] - low[1]]);
    ends.sort_by(|p, q| p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1])));
    Some((ends[0], ends[1]))
}

fn assert_marked(doc: &Document<MockKernel>, id: u64, body: &str, edge: &str, wanted: Line) {
    let (a, b) = marked(doc, id, json!({"body": body, "edge": edge}))
        .unwrap_or_else(|| panic!("nothing of the edge {edge} of {body}"));
    let ok = |p: [f64; 2], q: [f64; 2]| near(p[0], q[0]) && near(p[1], q[1]);
    assert!(
        ok(a, wanted.0) && ok(b, wanted.1),
        "{edge} of {body}: {a:?} to {b:?}, not {wanted:?}"
    );
}

fn length_of(id: u64, body: &str, edge: &str, along: &str) -> Value {
    json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id, "type": "linear",
           "along": along,
           "picks": [{"body": body, "edge": edge, "point": "start"},
                     {"body": body, "edge": edge, "point": "end"}]})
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

/// An edge dimensioned end to end along the view's x or y; its entry.
fn dimensioned(
    doc: &mut Document<MockKernel>,
    id: u64,
    body: &str,
    edge: &str,
    along: &str,
) -> Value {
    let added = command(doc, length_of(id, body, edge, along));
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn assert_length(
    doc: &mut Document<MockKernel>,
    id: u64,
    (body, edge, along): (&str, &str, &str),
    wanted: f64,
) {
    let entry = dimensioned(doc, id, body, edge, along);
    let value = entry["value"].as_f64().unwrap();
    assert!(near(value, wanted), "{value}, not {wanted}: {entry}");
}

/// That the view shows nothing of an edge and takes no dimension on it.
fn assert_cut_away(doc: &mut Document<MockKernel>, id: u64, body: &str, edge: &str) {
    let found = marked(doc, id, json!({"body": body, "edge": edge}));
    assert!(found.is_none(), "{edge} of {body}: {found:?}");
    let error = refused(doc, length_of(id, body, edge, "horizontal"));
    assert!(error.contains("in front of the section's plane"), "{error}");
}

#[test]
fn an_angled_section_shades_each_leg_where_it_draws_it() {
    // One bend: the plate's top left of the bend, and its end, which the
    // second leg looks at. The strip, the step and the tower lie in front
    // of the second leg, behind the first one's plane or not.
    let mut doc = bodies();
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    let (low, high) = extent(&doc, id);
    assert!(near(high[0] - low[0], 32.0), "{low:?} {high:?}");
    assert!(near(high[1] - low[1], 50.0), "{low:?} {high:?}");
    assert_shaded(
        &doc,
        id,
        &[[0.0, 13.0, 30.0, 50.0], [27.0, 32.0, 30.0, 50.0]],
    );

    // Three: the end of the plate as far as the second bend, the strip's
    // top on the third leg and its end on the fourth.
    let mut doc = bodies();
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &THREE_BENDS);
    let (low, high) = extent(&doc, id);
    assert!(near(high[0] - low[0], 42.0), "{low:?} {high:?}");
    assert!(near(high[1] - low[1], 110.0), "{low:?} {high:?}");
    assert_shaded(
        &doc,
        id,
        &[
            [0.0, 13.0, 30.0, 50.0],
            [27.0, 31.0, 30.0, 50.0],
            [28.0, 32.0, 60.0, 80.0],
            [40.0, 42.0, 60.0, 80.0],
        ],
    );
}

#[test]
fn an_offset_section_shades_behind_each_legs_plane() {
    // The view looks along +x: y from 110 at its left, z up. The first leg
    // shows the step, the strip and the tower up to z 15, where the second
    // cuts the tower.
    let step = [60.0, 80.0, 0.0, 8.0];
    let strip = [30.0, 50.0, 0.0, 2.0];
    let mut doc = bodies();
    draw_front(&mut doc);
    let id = along(&mut doc, "offset", &OUTWARD);
    assert_shaded(&doc, id, &[step, strip, [0.0, 20.0, 0.0, 15.0]]);

    // The other way round the first leg cuts the tower and takes the step
    // and the strip away, and the second shows the tower above z 15.
    let mut doc = bodies();
    draw_front(&mut doc);
    let id = along(&mut doc, "offset", &INWARD);
    assert_shaded(&doc, id, &[[0.0, 20.0, 15.0, 30.0]]);
}

#[test]
fn each_leg_of_an_angled_section_measures_what_it_keeps() {
    // One bend.
    let mut doc = bodies();
    let across = edge(&doc, PLATE, 0, [0.0, 30.0, 5.0], [0.0, 50.0, 5.0]);
    let end = edge(&doc, PLATE, 1, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    let top = edge(&doc, PLATE, 2, [0.0, 50.0, 5.0], [15.0, 50.0, 5.0]);
    let gone = edge(&doc, STEP, 0, [25.0, 50.0, 8.0], [35.0, 50.0, 8.0]);
    let foot = edge(&doc, STEP, 1, [35.0, 30.0, 0.0], [35.0, 50.0, 0.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    assert_marked(&doc, id, PLATE, &across, ([0.0, 30.0], [0.0, 50.0]));
    assert_marked(&doc, id, PLATE, &end, ([27.0, 50.0], [32.0, 50.0]));
    // An edge that runs on past the bend, where it is seen on end.
    assert_marked(&doc, id, PLATE, &top, ([0.0, 50.0], [13.0, 50.0]));
    assert_length(&mut doc, id, (PLATE, &across, "vertical"), 20.0);
    assert_length(&mut doc, id, (PLATE, &end, "horizontal"), 5.0);
    assert_cut_away(&mut doc, id, STEP, &gone);
    assert_cut_away(&mut doc, id, STEP, &foot);

    // Three bends.
    let mut doc = bodies();
    let across = edge(&doc, PLATE, 0, [0.0, 30.0, 5.0], [0.0, 50.0, 5.0]);
    let end = edge(&doc, PLATE, 1, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    let side = edge(&doc, STRIP, 0, [22.0, 60.0, 2.0], [22.0, 80.0, 2.0]);
    let tip = edge(&doc, STRIP, 1, [28.0, 60.0, 0.0], [28.0, 60.0, 2.0]);
    let gone = edge(&doc, STEP, 0, [25.0, 50.0, 8.0], [35.0, 50.0, 8.0]);
    let foot = edge(&doc, STEP, 1, [35.0, 30.0, 0.0], [35.0, 50.0, 0.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &THREE_BENDS);
    assert_marked(&doc, id, PLATE, &across, ([0.0, 30.0], [0.0, 50.0]));
    // Up to the second bend, on x - z = 14.
    assert_marked(&doc, id, PLATE, &end, ([27.0, 50.0], [31.0, 50.0]));
    assert_marked(&doc, id, STRIP, &side, ([28.0, 60.0], [28.0, 80.0]));
    assert_marked(&doc, id, STRIP, &tip, ([40.0, 60.0], [42.0, 60.0]));
    assert_length(&mut doc, id, (PLATE, &across, "vertical"), 20.0);
    assert_length(&mut doc, id, (STRIP, &side, "vertical"), 20.0);
    assert_length(&mut doc, id, (STRIP, &tip, "horizontal"), 2.0);
    assert_cut_away(&mut doc, id, STEP, &gone);
    assert_cut_away(&mut doc, id, STEP, &foot);
}

#[test]
fn each_leg_of_an_offset_section_measures_what_it_keeps() {
    let mut doc = bodies();
    let step = edge(&doc, STEP, 0, [25.0, 30.0, 0.0], [25.0, 30.0, 8.0]);
    let near_side = edge(&doc, TOWER, 0, [25.0, 90.0, 0.0], [25.0, 90.0, 30.0]);
    let far_side = edge(&doc, TOWER, 1, [35.0, 110.0, 0.0], [35.0, 110.0, 30.0]);
    let plate = edge(&doc, PLATE, 0, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "offset", &OUTWARD);
    assert_marked(&doc, id, STEP, &step, ([80.0, 0.0], [80.0, 8.0]));
    assert_length(&mut doc, id, (STEP, &step, "vertical"), 8.0);
    // The tower's near side as far as the jog, its far one whole.
    assert_marked(&doc, id, TOWER, &near_side, ([20.0, 0.0], [20.0, 15.0]));
    let error = refused(&mut doc, length_of(id, TOWER, &near_side, "vertical"));
    assert!(error.contains("in front of the section's plane"), "{error}");
    assert_length(&mut doc, id, (TOWER, &far_side, "vertical"), 30.0);
    assert_cut_away(&mut doc, id, PLATE, &plate);

    // The other way round: above the jog, and no step.
    let back = along(&mut doc, "offset", &INWARD);
    assert_marked(&doc, back, TOWER, &near_side, ([20.0, 15.0], [20.0, 30.0]));
    assert_length(&mut doc, back, (TOWER, &far_side, "vertical"), 30.0);
    assert_cut_away(&mut doc, back, STEP, &step);
}

#[test]
fn an_edge_across_a_bend_is_picked_on_the_leg_it_was_clicked_on() {
    let mut doc = bodies();
    // Down the plate across x - z = 8 at (11, 3).
    let slant = edge(&doc, PLATE, 0, [8.0, 40.0, 4.0], [14.0, 40.0, 2.0]);
    let end = edge(&doc, PLATE, 1, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    let top = edge(&doc, PLATE, 2, [0.0, 50.0, 5.0], [15.0, 50.0, 5.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    let (low, _) = extent(&doc, id);
    let at = |x: f64, y: f64| [low[0] + x, low[1] + y];
    let picked = |doc: &Document<MockKernel>, pick: Value| {
        let answer = query(
            doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": id, "pick": pick}),
        );
        let ends = answer["items"][0]["line"].clone();
        let mut x = [0usize, 1].map(|k| point(&ends[k])[0] - low[0]);
        x.sort_by(f64::total_cmp);
        x
    };
    let first = picked(&doc, json!({"body": PLATE, "edge": slant}));
    assert!(near(first[0], 8.0) && near(first[1], 11.0), "{first:?}");
    let second = picked(&doc, json!({"body": PLATE, "edge": slant, "leg": 1}));
    assert!(near(second[0], 29.0) && near(second[1], 30.0), "{second:?}");

    // A click finds the leg it is on.
    let click = |at: [f64; 2]| {
        query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": id, "at": at}),
        )["pick"]
            .clone()
    };
    let on_first = click(at(5.0, 50.0));
    assert_eq!(on_first["edge"], top.as_str(), "{on_first}");
    assert!(on_first.get("leg").is_none(), "{on_first}");
    let on_second = click(at(29.5, 50.0));
    assert_eq!(on_second["edge"], end.as_str(), "{on_second}");
    assert_eq!(on_second["leg"], 1, "{on_second}");

    // A dimension keeps it, given or not, in the file too.
    let entry = dimensioned(&mut doc, id, PLATE, &end, "horizontal");
    assert_eq!(entry["picks"][0]["leg"], 1, "{entry}");
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][1]["annotations"][0]["picks"];
    assert_eq!(kept[0]["leg"], 1, "{kept}");
}

#[test]
fn a_body_left_whole_is_shaded_and_picked_where_it_lies() {
    let mut doc = bodies();
    let end = edge(&doc, PLATE, 0, [15.0, 30.0, 5.0], [15.0, 50.0, 5.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    assert_marked(&doc, id, PLATE, &end, ([27.0, 30.0], [27.0, 50.0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": id, "body": PLATE,
               "sectioned": false}),
    );
    // Its whole top, and nothing of it turned.
    assert_shaded(&doc, id, &[[0.0, 15.0, 30.0, 50.0]]);
    assert_marked(&doc, id, PLATE, &end, ([15.0, 30.0], [15.0, 50.0]));
}

#[test]
fn an_edges_own_line_style_is_drawn_on_the_leg_that_shows_it() {
    let mut doc = bodies();
    let end = edge(&doc, PLATE, 0, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_line", "drawing": "D1", "view": id, "body": PLATE,
               "edge": end, "width": "thick", "pattern": "phantom"}),
    );
    let (low, _) = extent(&doc, id);
    let styled: Vec<Value> = items(&doc, id)
        .into_iter()
        .filter(|item| item["pen"] == "phantom_thick")
        .collect();
    assert_eq!(styled.len(), 1, "{styled:?}");
    let mut x = [0usize, 1].map(|k| point(&styled[0]["line"][k])[0] - low[0]);
    x.sort_by(f64::total_cmp);
    assert!(near(x[0], 27.0) && near(x[1], 32.0), "{styled:?}");
}

#[test]
fn a_free_form_edge_is_picked_and_styled_on_the_leg_that_shows_it() {
    let mut doc = bodies();
    // A wave along y at x 15 about z 2.5, which the second leg shows, at
    // 20 + (12 - z) across.
    let wave: Vec<[f64; 3]> = (0..=40)
        .map(|i| {
            let t = f64::from(i) / 40.0;
            let z = 2.5 + 2.0 * (std::f64::consts::TAU * t).sin();
            [15.0, 5.0 + 20.0 * t, z]
        })
        .collect();
    let name = edge(&doc, "F2.b0", 0, wave[0], wave[40]);
    {
        let kernel = doc.kernel();
        kernel.edge_curves.borrow_mut().insert(
            name.clone(),
            CurveGeometry::Other {
                kind: "bspline".to_owned(),
                start: wave[0],
                end: wave[40],
            },
        );
        kernel
            .sampled_edges
            .borrow_mut()
            .insert(name.clone(), wave.clone());
        // As the kernel draws it, turned with that leg.
        let drawn = wave.iter().map(|p| [32.0 - p[2], p[1], 0.0]).collect();
        kernel.body_curves.borrow_mut().push(drawn);
    }
    draw_front(&mut doc);
    let id = along(&mut doc, "angled", &ONE_BEND);
    let (low, _) = extent(&doc, id);
    // Its crest, a quarter of the way along: z 4.5.
    let at = [low[0] + 27.5, low[1] + 10.0];
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id, "at": at, "want": "edge"}),
    );
    assert_eq!(answer["pick"]["edge"], name.as_str(), "{answer}");
    assert_eq!(answer["pick"]["leg"], 1, "{answer}");
    assert_eq!(answer["seen"], "curve", "{answer}");
    // Marked along the curve drawn there, all of it.
    let marked: Vec<[f64; 2]> = answer["items"][0]["polyline"]
        .as_array()
        .unwrap_or_else(|| panic!("no curve: {answer}"))
        .iter()
        .map(point)
        .collect();
    assert_eq!(marked.len(), wave.len(), "{answer}");
    for (m, p) in marked.iter().zip(&wave) {
        assert!(near(m[0] - low[0], 32.0 - p[2]), "{answer}");
        assert!(near(m[1] - low[1], p[1]), "{answer}");
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_line", "drawing": "D1", "view": id, "body": "F2.b0",
               "edge": name, "width": "thick", "pattern": "phantom"}),
    );
    let styled = items(&doc, id)
        .iter()
        .filter(|item| item["pen"] == "phantom_thick")
        .count();
    assert_eq!(styled, 1);
}

/// The block's side that stands for a shaft of 10 along y about the axis
/// at x 15, z 4, which the second leg of the one bend shows.
const SHAFT: &str = "F2:side(c1[c4,c2])";

#[test]
fn a_thread_is_drawn_and_dimensioned_on_the_leg_that_shows_it() {
    let mut doc = bodies();
    let (origin, axis) = ([15.0, 0.0, 4.0], [0.0, 1.0, 0.0]);
    let block: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(block).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    {
        let kernel = doc.kernel();
        // Its end circles: they tell how far the round face runs along its
        // axis, without which no view picks it.
        for (end, y) in [(":start(", 0.0), (":end(", 30.0)] {
            let name = names
                .iter()
                .find(|n| n.contains(SHAFT) && n.contains(end))
                .unwrap_or_else(|| panic!("no edge of {SHAFT} and {end}: {names:?}"));
            let rim = [15.0, y, 9.0];
            kernel.edge_curves.borrow_mut().insert(
                name.clone(),
                CurveGeometry::Circle {
                    center: [15.0, y, 4.0],
                    normal: axis,
                    radius: 5.0,
                    start: rim,
                    end: rim,
                },
            );
        }
        kernel.surfaces.borrow_mut().insert(
            SHAFT.to_owned(),
            SurfaceGeometry::Cylinder {
                origin,
                axis,
                radius: 5.0,
            },
        );
        kernel.face_cylinders.borrow_mut().insert(
            SHAFT.to_owned(),
            Cylinder {
                axis: Axis {
                    origin,
                    direction: axis,
                },
                radius: 5.0,
                length: 30.0,
                internal: false,
            },
        );
        // Its outline as the kernel draws it, turned with the second leg:
        // the axis at 20 + (12 - 4).
        for x in [23.0, 33.0] {
            kernel
                .drawn_curves
                .borrow_mut()
                .push(vec![[x, 0.0, 4.0], [x, 30.0, 4.0]]);
        }
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "thread",
               "faces": [{"body": "F2.b0", "face": SHAFT}],
               "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": false}}),
    );
    draw_front(&mut doc);
    let path = on_front(&doc, &ONE_BEND);
    let id = section(&mut doc, json!({"path": path, "cut": "angled"}));
    let (low, _) = extent(&doc, id);
    let roots: Vec<f64> = items(&doc, id)
        .iter()
        .filter(|item| item["pen"] == "thin" && item.get("line").is_some())
        .map(|item| {
            let (a, b) = (point(&item["line"][0]), point(&item["line"][1]));
            assert!(near(a[0], b[0]), "{item}");
            a[0] - low[0]
        })
        .collect();
    let [a, b] = roots.as_slice() else {
        panic!("two roots: {roots:?}");
    };
    assert!(near((a + b) / 2.0, 28.0), "{roots:?}");
    assert!((a - b).abs() > 8.0 && (a - b).abs() < 9.0, "{roots:?}");

    // The Dimension tool on a root there picks the thread, on that leg: the
    // left one, the other lies beside the cut line of the block's bottom,
    // which a click so near takes.
    let on_root = [low[0] + a.min(*b), low[1] + 15.0];
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id, "at": on_root}),
    );
    assert_eq!(answer["thread"], "M10x1.5", "{answer}");
    assert_eq!(answer["pick"]["leg"], 1, "{answer}");

    // Its diameter from its lines there.
    let at = [low[0] + 33.0, low[1] + 15.0];
    let answer = query(
        &doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id, "at": at,
               "type": "diameter"}),
    );
    let pick = answer["pick"].clone();
    assert_eq!(pick["leg"], 1, "{answer}");
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id,
               "type": "diameter", "picks": [pick]}),
    );
    let entry = annotation(&doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), 10.0), "{entry}");
}

#[test]
fn a_weld_bead_is_drawn_on_the_leg_that_shows_it() {
    // A wall 10 thick from x 0, 200 across and 100 high, and a stem of 10
    // against it, 80 long; a fillet's toe runs up the wall at y -10.
    let mut doc = Document::new(MockKernel::default());
    {
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.copies_by_bounds.set(true);
    }
    cut_leg_by_leg(&doc);
    for (corner, size) in [([0, -100], [10, 200, 100]), ([-80, -5], [80, 10, 100])] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box",
                   "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "operation": "new_body"}}),
        );
    }
    draw_front(&mut doc);
    // Along z 60 to x -20 and up it: the second leg looks along +x, at
    // what lies past x + z = 40.
    let path = on_front(&doc, &[[-90.0, 60.0], [-20.0, 60.0], [-20.0, 90.0]]);
    let id = section(&mut doc, json!({"path": path, "cut": "angled"}));
    let (low, _) = extent(&doc, id);
    // The view's x from the stem's far end at -80; its y from the wall's
    // end at -100. The toe from z 40 to 100 on the second leg, z 60 its
    // bend.
    let toe = |doc: &Document<MockKernel>| {
        lines(doc, id)
            .into_iter()
            .filter(|(a, b)| near(a[1] - low[1], 90.0) && near(b[1] - low[1], 90.0))
            .map(|(a, b)| {
                let x = [a[0] - low[0], b[0] - low[0]];
                [x[0].min(x[1]), x[0].max(x[1])]
            })
            .collect::<Vec<_>>()
    };
    assert!(toe(&doc).is_empty(), "{:?}", toe(&doc));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "weld", "kind": "fillet", "body": "F2.b0",
               "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"], "size": 5,
               "bead": "cosmetic"}}),
    );
    let drawn = toe(&doc);
    let [[from, to]] = drawn.as_slice() else {
        panic!("one line: {drawn:?}");
    };
    assert!(near(*from, 40.0) && near(*to, 100.0), "{drawn:?}");
}

#[test]
fn a_section_of_one_leg_is_as_it_was() {
    let mut doc = bodies();
    let near_side = edge(&doc, TOWER, 0, [25.0, 90.0, 0.0], [25.0, 90.0, 30.0]);
    let plate = edge(&doc, PLATE, 0, [15.0, 50.0, 0.0], [15.0, 50.0, 5.0]);
    draw_front(&mut doc);
    let line = on_front(&doc, &[[20.0, 10.0], [20.0, 25.0]]);
    let shaded = json!({"line": line, "style": {"shaded": true}});
    let id = section(&mut doc, shaded.clone());
    // Everything behind x 20 that faces the eye.
    let step = [60.0, 80.0, 0.0, 8.0];
    let strip = [30.0, 50.0, 0.0, 2.0];
    let tower = [0.0, 20.0, 0.0, 30.0];
    assert_shaded(&doc, id, &[step, strip, tower]);
    let entry = dimensioned(&mut doc, id, TOWER, &near_side, "vertical");
    assert!(near(entry["value"].as_f64().unwrap(), 30.0), "{entry}");
    assert!(entry["picks"][0].get("leg").is_none(), "{entry}");
    assert_cut_away(&mut doc, id, PLATE, &plate);

    // Limited to its line, from z 10 to 25: what lies in front below it
    // stays.
    let mut limited = shaded;
    limited["bounded"] = json!(true);
    limited["at"] = json!([300, 60]);
    let id = section(&mut doc, limited);
    let entry = dimensioned(&mut doc, id, PLATE, &plate, "vertical");
    assert!(near(entry["value"].as_f64().unwrap(), 5.0), "{entry}");
    assert!(entry["picks"][0].get("leg").is_none(), "{entry}");
}
