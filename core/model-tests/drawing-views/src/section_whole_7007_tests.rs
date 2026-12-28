// SPDX-License-Identifier: MIT
//! A body a straight section, or one limited to its line, leaves whole is
//! shaded whole, and its edges are picked and dimensioned at their full
//! length, on both sides of the plane, unless it lies wholly on the side the
//! section takes away: then it is neither drawn, shaded nor picked
//! (mitcad#7007).
//!
//! Four boxes on the ground, seen from the front (x to the right, z up),
//! and the section along x 20 that keeps what lies past it. Its view looks
//! along +x: y from the far end at its left, z up.
//!
//! | body | x | y | z |
//! |---|---|---|---|
//! | F2.b0, the shaft | 10 to 30 | 0 to 80 | 0 to 10 |
//! | F4.b0, the housing | 0 to 40 | 100 to 120 | 0 to 20 |
//! | F6.b0, the pin, up to the plane | 5 to 20 | 140 to 160 | 0 to 8 |
//! | F8.b0, the plate behind | 30 to 35 | 180 to 200 | 0 to 6 |

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const SHAFT: &str = "F2.b0";
const HOUSING: &str = "F4.b0";
const PIN: &str = "F6.b0";

/// The section's line past all the bodies' heights, and one that starts
/// above the pin's foot.
const LINE: [[f64; 2]; 2] = [[20.0, -5.0], [20.0, 25.0]];
const RAISED: [[f64; 2]; 2] = [[20.0, 5.0], [20.0, 25.0]];

/// Where the view draws the bodies: from and to along its x and its y,
/// from the lower left corner of its lines.
type Rect = [f64; 4];
const SHAFT_AT: Rect = [120.0, 200.0, 0.0, 10.0];
const PIN_AT: Rect = [40.0, 60.0, 0.0, 8.0];
const PLATE_AT: Rect = [0.0, 20.0, 0.0, 6.0];
/// What `RAISED` leaves of the housing's face in front of the plane.
const HOUSING_FOOT_AT: Rect = [80.0, 100.0, 0.0, 5.0];

type Line = ([f64; 2], [f64; 2]);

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

fn bodies() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let boxes = [
        ([10, 0], [20, 80, 10]),
        ([0, 100], [40, 20, 20]),
        ([5, 140], [15, 20, 8]),
        ([30, 180], [5, 20, 6]),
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
    let kernel = doc.kernel();
    kernel.cuts_sections.set(true);
    kernel.lists_geometry.set(true);
    doc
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

/// The shaft's upper edge in front of the plane.
fn front_edge(doc: &Document<MockKernel>) -> String {
    edge(doc, SHAFT, 0, [10.0, 0.0, 10.0], [10.0, 80.0, 10.0])
}

/// One over the shaft's top across the plane, 60 along the view.
fn across_edge(doc: &Document<MockKernel>) -> String {
    edge(doc, SHAFT, 1, [10.0, 0.0, 10.0], [30.0, 60.0, 10.0])
}

/// The pin's upper edge.
fn pin_edge(doc: &Document<MockKernel>) -> String {
    edge(doc, PIN, 0, [5.0, 140.0, 8.0], [5.0, 160.0, 8.0])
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

/// A shaded section of the front view along this line (the model's x and
/// z), limited to it or not, with these fields too; its id.
fn section(
    doc: &mut Document<MockKernel>,
    line: [[f64; 2]; 2],
    bounded: bool,
    fields: Value,
) -> u64 {
    let place = point(&view(doc, 1)["place"]);
    let line = line.map(|c| [place[0] + c[0], place[1] + c[1]]);
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "at": [300, 150], "line": line, "bounded": bounded,
                         "style": {"shaded": true}});
    for (k, v) in fields.as_object().unwrap() {
        add[k] = v.clone();
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// Sets bodies not sectioned on the sheet.
fn leave_whole(doc: &mut Document<MockKernel>, id: u64, bodies: &[&str]) {
    for body in bodies {
        command(
            doc,
            json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": id, "body": body,
                   "sectioned": false}),
        );
    }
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

/// The lower left corner of the lines a view draws of the bodies, and the
/// lines from there.
fn lines(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], Vec<Line>) {
    let drawn: Vec<Line> = items(doc, id)
        .iter()
        .filter(|item| item.get("line").is_some() && item["pen"] != "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect();
    let mut low = [f64::INFINITY; 2];
    for p in drawn.iter().flat_map(|(a, b)| [a, b]) {
        low = [low[0].min(p[0]), low[1].min(p[1])];
    }
    let from = |p: [f64; 2]| [p[0] - low[0], p[1] - low[1]];
    let drawn = drawn.into_iter().map(|(a, b)| (from(a), from(b))).collect();
    (low, drawn)
}

/// Whether a view draws a line within a rectangle.
fn draws_in(doc: &Document<MockKernel>, id: u64, [x0, x1, y0, y1]: Rect) -> bool {
    let within =
        |p: &[f64; 2]| p[0] > x0 - 1e-6 && p[0] < x1 + 1e-6 && p[1] > y0 - 1e-6 && p[1] < y1 + 1e-6;
    lines(doc, id).1.iter().any(|(a, b)| within(a) && within(b))
}

/// That a view's shading covers these rectangles and nothing else.
fn assert_shaded(doc: &Document<MockKernel>, id: u64, wanted: &[Rect]) {
    let (low, _) = lines(doc, id);
    let mut covered = vec![0.0; wanted.len()];
    for item in items(doc, id) {
        let Some(polygon) = item.get("shade") else {
            continue;
        };
        let polygon: Vec<[f64; 2]> = polygon
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let p = point(p);
                [p[0] - low[0], p[1] - low[1]]
            })
            .collect();
        let of = wanted.iter().position(|[x0, x1, y0, y1]| {
            polygon.iter().all(|p| {
                p[0] > x0 - 1e-6 && p[0] < x1 + 1e-6 && p[1] > y0 - 1e-6 && p[1] < y1 + 1e-6
            })
        });
        let Some(of) = of else {
            panic!("color outside {wanted:?}: {polygon:?}");
        };
        let n = polygon.len();
        covered[of] += (0..n)
            .map(|i| {
                let (p, q) = (polygon[i], polygon[(i + 1) % n]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum::<f64>()
            .abs()
            / 2.0;
    }
    for ([x0, x1, y0, y1], covered) in wanted.iter().zip(&covered) {
        let whole = (x1 - x0) * (y1 - y0);
        assert!(
            (covered - whole).abs() < 1e-3,
            "{covered} of {whole} at {x0} to {x1}, {y0} to {y1}"
        );
    }
}

/// From where to where along the view's x a pick of an edge is marked; None
/// when the view shows nothing of it.
fn marked(doc: &Document<MockKernel>, id: u64, body: &str, edge: &str) -> Option<[f64; 2]> {
    let answer = query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": id,
               "pick": {"body": body, "edge": edge}}),
    );
    if answer["pick"].is_null() {
        return None;
    }
    assert_eq!(answer["seen"], "line", "{answer}");
    let (low, _) = lines(doc, id);
    let mut x = [0usize, 1].map(|k| point(&answer["items"][0]["line"][k])[0] - low[0]);
    x.sort_by(f64::total_cmp);
    Some(x)
}

fn assert_marked(doc: &Document<MockKernel>, id: u64, body: &str, edge: &str, wanted: [f64; 2]) {
    let found = marked(doc, id, body, edge);
    assert!(
        found.is_some_and(|x| near(x[0], wanted[0]) && near(x[1], wanted[1])),
        "{edge} of {body}: {found:?}, not {wanted:?}"
    );
}

fn length_of(id: u64, body: &str, edge: &str) -> Value {
    json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id, "type": "linear",
           "along": "horizontal",
           "picks": [{"body": body, "edge": edge, "point": "start"},
                     {"body": body, "edge": edge, "point": "end"}]})
}

/// An edge dimensioned from its start to its end measures this.
fn assert_length(doc: &mut Document<MockKernel>, id: u64, body: &str, edge: &str, wanted: f64) {
    let added = command(doc, length_of(id, body, edge));
    let entry = sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == added["annotation"])
        .cloned()
        .unwrap_or_else(|| panic!("no annotation of {added}"));
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(entry["value"].as_f64().unwrap(), wanted), "{entry}");
    assert!(entry["picks"][0].get("leg").is_none(), "{entry}");
}

/// That the view shows nothing of an edge and takes no dimension on it.
fn assert_gone(doc: &mut Document<MockKernel>, id: u64, body: &str, edge: &str, why: &str) {
    let found = marked(doc, id, body, edge);
    assert!(found.is_none(), "{edge} of {body}: {found:?}");
    let error = refused(doc, length_of(id, body, edge));
    assert!(error.contains(why), "{error}");
}

const IN_FRONT: &str = "in front of the section's plane";

/// The case the ticket reports, on a straight section or one limited to its
/// line: cut, then left whole.
fn whole_across_the_plane(bounded: bool) {
    let mut doc = bodies();
    let front = front_edge(&doc);
    let across = across_edge(&doc);
    let pin = pin_edge(&doc);
    let cut = edge(&doc, HOUSING, 0, [0.0, 100.0, 20.0], [0.0, 120.0, 20.0]);
    draw_front(&mut doc);
    let id = section(&mut doc, LINE, bounded, json!({}));
    // Cut, what lies in front is gone.
    assert_shaded(&doc, id, &[PLATE_AT]);
    assert_gone(&mut doc, id, SHAFT, &front, IN_FRONT);

    leave_whole(&mut doc, id, &[SHAFT, PIN]);
    assert_shaded(&doc, id, &[PLATE_AT, SHAFT_AT]);
    assert_marked(&doc, id, SHAFT, &front, [120.0, 200.0]);
    assert_marked(&doc, id, SHAFT, &across, [140.0, 200.0]);
    assert_length(&mut doc, id, SHAFT, &front, 80.0);
    assert_length(&mut doc, id, SHAFT, &across, 60.0);
    // The pin lies wholly in front, up to the plane.
    assert!(draws_in(&doc, id, SHAFT_AT) && !draws_in(&doc, id, PIN_AT));
    assert_gone(&mut doc, id, PIN, &pin, IN_FRONT);
    // What is sectioned stays cut.
    assert_gone(&mut doc, id, HOUSING, &cut, IN_FRONT);
}

#[test]
fn a_body_left_whole_on_a_straight_section_is_shaded_and_measured_whole() {
    whole_across_the_plane(false);
}

#[test]
fn a_body_left_whole_on_a_limited_section_is_shaded_and_measured_whole() {
    whole_across_the_plane(true);
}

#[test]
fn a_body_that_reaches_past_a_limited_sections_line_is_drawn_whole() {
    let mut doc = bodies();
    let pin = pin_edge(&doc);
    draw_front(&mut doc);
    // Below z 5 the section takes nothing: the pin's foot stays, and so all
    // of a pin left whole. Of the housing, which is cut, only the foot stays:
    // its face's color ends at the line's end (mitcad#7142).
    let id = section(&mut doc, RAISED, true, json!({}));
    leave_whole(&mut doc, id, &[SHAFT, PIN]);
    assert_shaded(&doc, id, &[PLATE_AT, PIN_AT, HOUSING_FOOT_AT, SHAFT_AT]);
    assert!(draws_in(&doc, id, PIN_AT));
    assert_marked(&doc, id, PIN, &pin, [40.0, 60.0]);
    assert_length(&mut doc, id, PIN, &pin, 20.0);
}

#[test]
fn a_body_whose_listed_edges_lie_in_front_is_told_by_its_faces() {
    // Of the shaft's edges only the one in front is known, as a ball's one
    // edge can lie there: its faces reach behind the plane.
    let mut doc = bodies();
    let front = front_edge(&doc);
    draw_front(&mut doc);
    let id = section(&mut doc, LINE, false, json!({}));
    leave_whole(&mut doc, id, &[SHAFT]);
    assert_shaded(&doc, id, &[PLATE_AT, SHAFT_AT]);
    assert_length(&mut doc, id, SHAFT, &front, 80.0);
}

#[test]
fn a_body_left_whole_ends_at_the_sections_depth() {
    let mut doc = bodies();
    let front = front_edge(&doc);
    let across = across_edge(&doc);
    let back = edge(&doc, SHAFT, 2, [30.0, 0.0, 10.0], [30.0, 80.0, 10.0]);
    draw_front(&mut doc);
    // Up to x 25: the plate is gone. The pin is left whole too, and so is
    // gone (the mock kernel outlines the end a cut one has in the plane):
    // the view starts at the housing.
    let id = section(&mut doc, LINE, false, json!({"depth": 5}));
    leave_whole(&mut doc, id, &[SHAFT, HOUSING, PIN]);
    assert_shaded(
        &doc,
        id,
        &[[0.0, 20.0, 0.0, 20.0], [40.0, 120.0, 0.0, 10.0]],
    );
    assert_length(&mut doc, id, SHAFT, &front, 80.0);
    // Three quarters of the way across.
    assert_marked(&doc, id, SHAFT, &across, [75.0, 120.0]);
    assert_gone(&mut doc, id, SHAFT, &back, "beyond the section's depth");
}

#[test]
fn a_free_form_edge_of_a_body_left_whole_is_picked_along_its_curve() {
    // The shaft's upper edge in front of the plane, sagging to z 5 halfway:
    // no line and no circle in the view.
    let mut doc = bodies();
    let name = front_edge(&doc);
    let points: Vec<[f64; 3]> = (0..=10)
        .map(|i| {
            let t = f64::from(i) / 10.0;
            let sag = 5.0 * (std::f64::consts::PI * t).sin();
            [10.0, 80.0 * t, 10.0 - sag]
        })
        .collect();
    {
        let kernel = doc.kernel();
        let curve = CurveGeometry::Other {
            kind: "bspline".to_owned(),
            start: points[0],
            end: points[10],
        };
        kernel.edge_curves.borrow_mut().insert(name.clone(), curve);
        kernel
            .curve_points
            .borrow_mut()
            .insert(name.clone(), points.clone());
        kernel.drawn_curves.borrow_mut().push(points);
    }
    draw_front(&mut doc);
    let id = section(&mut doc, LINE, false, json!({}));
    // What Edit Line and Hide Edge take at the curve's middle.
    let click = |doc: &Document<MockKernel>| {
        let (low, _) = lines(doc, id);
        let answer = query(
            doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": id, "want": "edge",
                   "at": [low[0] + 160.0, low[1] + 5.0]}),
        );
        (low, answer)
    };
    let (_, cut) = click(&doc);
    assert_ne!(cut["pick"]["edge"], name.as_str(), "{cut}");

    leave_whole(&mut doc, id, &[SHAFT]);
    let (low, whole) = click(&doc);
    assert_eq!(whole["pick"]["edge"], name.as_str(), "{whole}");
    assert_eq!(whole["seen"], "curve", "{whole}");
    let marked = whole["items"][0]["polyline"].as_array().unwrap();
    assert_eq!(marked.len(), 11, "{whole}");
    let ends = [&marked[0], &marked[10]].map(|p| point(p)[0] - low[0]);
    assert!(near(ends[0], 200.0) && near(ends[1], 120.0), "{whole}");
}
