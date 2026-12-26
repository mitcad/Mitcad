// SPDX-License-Identifier: MIT
//! Lines and arcs drawn in a view that follow what their clicks snapped
//! to, and hatches of a view's closed areas (mitcad#3323), on the mock
//! kernel: a plate (F2.b0, its length the parameter `length`) with a hole
//! (F3) seen in the top view of Drawing1 at 1:1, the kernel giving each
//! edge its curve by the faces it lies between.
//!
//! A line from a corner to a straight edge's middle and an arc about the
//! hole's centre follow the plate's length and the hole's place; with the
//! edge gone the line is drawn where it was placed, broken, with a warning
//! in words. Lines and arcs without references load, draw and save as
//! before. Scaled and turned, the view keeps the referenced ends on their
//! edges. A hatch fills the plate's outline without its hole, an area two
//! view edges and two drawn lines close, and is broken where no area
//! closes; its lines are in the SVG and DXF files on the hatch pen.
//!
//! Circle, Rectangle and the quadrant snap (mitcad#4685): a snap of a
//! drawn item takes a circle's quadrants (not a snap without
//! `quadrants`, Section View's and Break's); a line from a quadrant and a
//! circle (a whole arc) about the hole's centre through a corner follow
//! the hole; a circle stays whole when edited; a rectangle is four lines
//! in one undo step, a snapped corner's reference kept by its two lines;
//! circle and rectangle are in the SVG, DXF, PDF and DWG files.
//!
//! References that lead back to their own line (mitcad#6719): refused by
//! the commands, broken in words when a file holds them; a line on another
//! line's end follows it.

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::drawing::trim_number;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::annotate::SketchItem;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The plate's width (y) and thickness, the hole's radius, mm.
pub(super) const WIDE: f64 = 30.0;
const THICK: f64 = 5.0;
const HOLE: f64 = 3.0;

pub(super) type Line = ([f64; 2], [f64; 2]);

pub(super) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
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

pub(super) fn added(doc: &mut Document<MockKernel>, cmd: Value) -> u64 {
    let result = command(doc, cmd);
    result["annotation"]
        .as_u64()
        .unwrap_or_else(|| panic!("{result}"))
}

pub(super) fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
pub(super) fn at(p: [f64; 2], q: [f64; 2]) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

pub(super) fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The items of the group `A<id>`.
fn items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_default()
}

/// The line `id` draws, on the sheet.
fn drawn_line(doc: &Document<MockKernel>, id: u64) -> Line {
    let line = items(doc, id)[0]["line"].clone();
    (point(&line[0]), point(&line[1]))
}

/// The hatch lines of the group `A<id>`, or of the whole sheet.
fn hatch_lines(doc: &Document<MockKernel>, id: Option<u64>) -> Vec<Line> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| id.is_none_or(|id| g["id"] == format!("A{id}").as_str()))
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item["pen"] == "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// Where the top view puts the model's origin on the sheet: its place,
/// which stays when the design changes.
pub(super) fn origin(doc: &Document<MockKernel>) -> [f64; 2] {
    point(&sheet(doc)["views"][0]["place"])
}

/// Where the top view at 1:1 from `origin` puts the model's (x, y).
pub(super) fn on(origin: [f64; 2], p: [f64; 2]) -> [f64; 2] {
    [origin[0] + p[0], origin[1] + p[1]]
}

/// What a click of Line or Arc at a sheet point snaps to.
fn snap(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at, "want": "snap"}),
    )
}

fn hole_def(center: [f64; 2]) -> Value {
    json!({"type": "hole",
        "placement": {"type": "face", "body": "F2.b0", "face": format!("F2:end({R})"),
                      "points": [[center[0], center[1], THICK]]},
        "diameter": 2.0 * HOLE, "extent": {"type": "distance", "depth": THICK}})
}

pub(super) fn edge_names(doc: &Document<MockKernel>) -> Vec<String> {
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// Each edge's curve as a kernel gives it for a plate `length` long with
/// its hole at `hole`: the plate's sides by the rectangle's lines c1 to c4
/// (c1 along y 0 from the origin, counter-clockwise), at its top (`end`),
/// its bottom (`start`) or upright where two sides meet; the hole's edges
/// its rim.
pub(super) fn set_geometry(doc: &Document<MockKernel>, length: f64, hole: [f64; 2]) {
    let corners = [[0.0, 0.0], [length, 0.0], [length, WIDE], [0.0, WIDE]];
    let names = edge_names(doc);
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    curves.clear();
    for name in names {
        if name.contains("F3:") {
            curves.insert(
                name,
                CurveGeometry::Circle {
                    center: [hole[0], hole[1], THICK],
                    normal: [0.0, 0.0, 1.0],
                    radius: HOLE,
                    start: [hole[0] + HOLE, hole[1], THICK],
                    end: [hole[0] + HOLE, hole[1], THICK],
                },
            );
            continue;
        }
        let sides: Vec<usize> = (1..=4)
            .filter(|k| name.contains(&format!("side(c{k}[")))
            .collect();
        let curve = match sides.as_slice() {
            [k] => {
                let z = if name.contains(":end(") { THICK } else { 0.0 };
                let (a, b) = (corners[k - 1], corners[k % 4]);
                CurveGeometry::Line {
                    start: [a[0], a[1], z],
                    end: [b[0], b[1], z],
                }
            }
            [k1, k2] => {
                // Lines k and k + 1 meet at corner k, lines 4 and 1 at 0.
                let c = if *k1 == 1 && *k2 == 4 {
                    corners[0]
                } else {
                    corners[*k1 % 4]
                };
                CurveGeometry::Line {
                    start: [c[0], c[1], 0.0],
                    end: [c[0], c[1], THICK],
                }
            }
            _ => continue,
        };
        curves.insert(name, curve);
    }
}

/// The plate 40 x 30 x 5 with its hole at (20, 15), the top view of
/// Drawing1 (view 1) at 1:1; with `drawn_hole` the view draws the hole's
/// rim too (the mock's projection draws the boxes' edges only).
pub(super) fn plate(drawn_hole: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    if drawn_hole {
        let rim: Vec<[f64; 3]> = (0..=64i32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 64.0;
                [20.0 + HOLE * a.cos(), 15.0 + HOLE * a.sin(), THICK]
            })
            .collect();
        doc.kernel().drawn_curves.borrow_mut().push(rim);
    }
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "length", "value": "40 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "length",
             "height": WIDE},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": THICK}, "operation": "new_body"}},
            {"cmd": "add_feature", "def": hole_def([20.0, 15.0])},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    set_geometry(&doc, 40.0, [20.0, 15.0]);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    doc
}

/// A line in the top view from the plate's corner at (0, 30) to the middle
/// of its edge along y 0, each end snapped: the line and the two snaps.
pub(super) fn referenced_line(doc: &mut Document<MockKernel>) -> (u64, Value, Value) {
    let o = origin(doc);
    let corner = snap(doc, on(o, [0.4, WIDE - 0.4]));
    let middle = snap(doc, on(o, [20.3, 0.4]));
    for (answer, kinds) in [(&corner, ["start", "end"]), (&middle, ["center", "center"])] {
        let kind = &answer["pick"]["point"];
        assert!(kind == kinds[0] || kind == kinds[1], "{answer}");
        assert!(answer["pick"]["edge"].is_string(), "{answer}");
    }
    let line = added(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [corner["at"], middle["at"]], "refs": [corner["pick"], middle["pick"]]}),
    );
    (line, corner, middle)
}

#[test]
fn lines_and_arcs_follow_the_points_they_snapped_to() {
    let mut doc = plate(false);
    let o = origin(&doc);
    let (line, corner, middle) = referenced_line(&mut doc);
    // An arc about the hole's centre, from 8 mm right of it to above it.
    let centre = snap(&doc, on(o, [20.0, 15.0]));
    assert_eq!(centre["pick"]["point"], "center", "{centre}");
    assert!(
        centre["pick"]["edge"].as_str().unwrap().contains("F3:"),
        "{centre}"
    );
    let arc = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [centre["at"], on(o, [28.0, 15.0]), on(o, [20.0, 23.0])],
               "refs": [centre["pick"], null, null]}),
    );
    // The query lists the references, the file keeps them.
    let entry = annotation(&doc, line);
    assert_eq!(entry["from_ref"], corner["pick"], "{entry}");
    assert_eq!(entry["to_ref"], middle["pick"], "{entry}");
    assert_eq!(entry["broken"], false);
    let entry = annotation(&doc, arc);
    assert_eq!(entry["center_ref"], centre["pick"], "{entry}");
    assert!(entry.get("start_ref").is_none() && entry.get("end_ref").is_none());
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The plate made 60 long and the hole moved to (30, 20): the line from
    // the corner to the edge's new middle, the arc about the new centre
    // through its start, which keeps its place.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": hole_def([30.0, 20.0])}),
    );
    set_geometry(&doc, 60.0, [30.0, 20.0]);
    let (from, to) = drawn_line(&doc, line);
    assert!(at(from, on(o, [0.0, WIDE])), "{from:?}");
    assert!(at(to, on(o, [30.0, 0.0])), "{to:?}");
    assert_eq!(annotation(&doc, line)["broken"], false);
    let drawn = items(&doc, arc)[0]["arc"].clone();
    assert!(at(point(&drawn["center"]), on(o, [30.0, 20.0])), "{drawn}");
    let radius = drawn["radius"].as_f64().unwrap();
    assert!((radius - 2.0f64.hypot(5.0)).abs() < 1e-6, "{drawn}");
    assert_eq!(annotation(&doc, arc)["broken"], false);

    // The edge along y 0 gone (its side face taken away by the hole's
    // cut): the line is drawn where it was placed, broken, with a warning
    // in words; the arc still follows the hole.
    let side = edge_names(&doc)
        .iter()
        .find(|n| n.contains("side(c1["))
        .and_then(|n| {
            n.trim_start_matches("E{")
                .trim_end_matches('}')
                .split('|')
                .find(|f| f.contains("side(c1["))
                .map(str::to_owned)
        })
        .expect("the side along y 0");
    doc.kernel().lose.borrow_mut().push(side.parse().unwrap());
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 61}),
    );
    set_geometry(&doc, 61.0, [30.0, 20.0]);
    assert!(edge_names(&doc).iter().all(|n| !n.contains("side(c1[")));
    let entry = annotation(&doc, line);
    assert_eq!(entry["broken"], true, "{entry}");
    assert_eq!(entry["level"], "warning", "{entry}");
    let error = entry["error"].as_str().unwrap();
    assert!(error.contains("no longer in the view"), "{error}");
    assert!(
        !error.contains("F2")
            && !error.contains("E{")
            && !error.chars().any(|c| c.is_ascii_digit()),
        "{error}"
    );
    let (from, to) = drawn_line(&doc, line);
    assert!(at(from, on(o, [0.0, WIDE])), "{from:?}");
    assert!(at(to, on(o, [20.0, 0.0])), "{to:?}");
    assert_eq!(annotation(&doc, arc)["broken"], false);
    // Refused: a reference that is no point, or not where its end is.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [on(o, [5.0, 5.0]), centre["at"]],
               "refs": [null, {"body": "F2.b0", "edge": centre["pick"]["edge"]}]}),
    );
    assert!(error.contains("refers to a point of the model"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [on(o, [5.0, 5.0]), on(o, [9.0, 9.0])],
               "refs": [null, centre["pick"]]}),
    );
    assert!(error.contains("not at the point it refers to"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[5, 5], [9, 9]], "refs": [null, centre["pick"]]}),
    );
    assert!(error.contains("drawn in a view"), "{error}");
}

#[test]
fn an_end_dragged_to_a_new_place_drops_its_reference() {
    let mut doc = plate(false);
    let o = origin(&doc);
    let (line, corner, middle) = referenced_line(&mut doc);
    // Its pen changed: both references kept.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": line,
               "width": "thick"}),
    );
    let entry = annotation(&doc, line);
    assert_eq!(entry["from_ref"], corner["pick"]);
    assert_eq!(entry["to_ref"], middle["pick"]);
    // Its second end given a new place: the first keeps its reference.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": line,
               "points": [corner["at"], on(o, [10.0, 10.0])]}),
    );
    let entry = annotation(&doc, line);
    assert_eq!(entry["from_ref"], corner["pick"], "{entry}");
    assert!(entry.get("to_ref").is_none(), "{entry}");
    // Moved as a whole: none is left.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": line,
               "move": [5, 0]}),
    );
    let entry = annotation(&doc, line);
    assert!(entry.get("from_ref").is_none(), "{entry}");
    let (from, _) = drawn_line(&doc, line);
    assert!(at(from, on(o, [5.0, WIDE])), "{from:?}");
}

#[test]
fn lines_and_arcs_without_references_load_draw_and_save_unchanged() {
    let mut doc = plate(false);
    let o = origin(&doc);
    let line = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [on(o, [0.4, 29.6]), on(o, [20.0, 0.4])],
               "width": "thick", "pattern": "dashed"}),
    );
    let arc = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [on(o, [20.0, 15.0]), on(o, [28.0, 15.0]),
                          on(o, [20.0, 23.0])]}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    for item in file["drawings"][0]["sheets"][0]["views"][0]["sketch"]
        .as_array()
        .unwrap()
    {
        for key in ["from_ref", "to_ref", "center_ref", "start_ref", "end_ref"] {
            assert!(item.get(key).is_none(), "{item}");
        }
    }
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // Drawn where they were placed, whatever the design does.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    set_geometry(&doc, 60.0, [20.0, 15.0]);
    let (from, to) = drawn_line(&doc, line);
    assert!(at(from, on(o, [0.4, 29.6])), "{from:?}");
    assert!(at(to, on(o, [20.0, 0.4])), "{to:?}");
    for id in [line, arc] {
        assert_eq!(annotation(&doc, id)["broken"], false);
    }
    // An item of a file of before reads and writes as it was.
    let old = json!({"type": "line", "id": 7, "from": [0.0, 30.0], "to": [20.0, 0.0],
                     "width": "thick", "pattern": "dashed"});
    let item: SketchItem = serde_json::from_value(old.clone()).unwrap();
    assert!(!item.refers());
    assert_eq!(serde_json::to_value(&item).unwrap(), old);
    let old = json!({"type": "arc", "id": 8, "center": [20.0, 15.0], "radius": 8.0,
                     "start": 0.0, "end": 1.5, "pen": "chain"});
    let item: SketchItem = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(&item).unwrap(), old);
}

#[test]
fn referenced_ends_stay_on_their_edges_when_the_view_is_scaled_and_turned() {
    let mut doc = plate(false);
    let (line, _, _) = referenced_line(&mut doc);
    for (edit, scale) in [
        (json!({"scale": "2:1"}), 2.0),
        (json!({"rotation": 90}), 2.0),
    ] {
        let mut cmd = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1});
        for (key, value) in edit.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        command(&mut doc, cmd);
        let (from, to) = drawn_line(&doc, line);
        // Each end is where a snap there finds the corner and the middle:
        // on its edge as the view sees it now.
        for end in [from, to] {
            let found = snap(&doc, end);
            assert!(at(point(&found["at"]), end), "{end:?}: {found}");
        }
        let length = (to[0] - from[0]).hypot(to[1] - from[1]);
        assert!(
            (length - scale * 20.0f64.hypot(WIDE)).abs() < 1e-6,
            "{length}"
        );
        assert_eq!(annotation(&doc, line)["broken"], false);
    }
}

#[test]
fn a_hatch_fills_the_closed_area_around_its_point() {
    let mut doc = plate(true);
    let o = origin(&doc);
    let near_hole = |p: [f64; 2]| {
        let c = on(o, [20.0, 15.0]);
        (p[0] - c[0]).hypot(p[1] - c[1])
    };
    // Inside the plate's outline: 45 degrees at 2.5 mm, the hole left out.
    let plate_hatch = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hatch",
               "at": on(o, [5.0, 25.0])}),
    );
    let entry = annotation(&doc, plate_hatch);
    assert_eq!(entry["type"], "hatch");
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["angle"], 45);
    assert_eq!(entry["spacing"], 2.5);
    let lines = hatch_lines(&doc, Some(plate_hatch));
    assert!(lines.len() > 10, "{lines:?}");
    let low = on(o, [0.0, 0.0]);
    let high = on(o, [40.0, WIDE]);
    let mut offsets: Vec<f64> = Vec::new();
    let mut at_hole = 0;
    for (a, b) in &lines {
        // Rising to the right.
        assert!(((b[1] - a[1]) - (b[0] - a[0])).abs() < 1e-6, "{a:?} {b:?}");
        for p in [a, b] {
            assert!(
                p[0] >= low[0] - 1e-6
                    && p[0] <= high[0] + 1e-6
                    && p[1] >= low[1] - 1e-6
                    && p[1] <= high[1] + 1e-6,
                "{p:?}"
            );
            // Not into the hole (its rim drawn as 64 chords).
            assert!(near_hole(*p) > HOLE - 0.01, "{p:?}");
            if near_hole(*p) < HOLE + 0.01 {
                at_hole += 1;
            }
        }
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        assert!(near_hole(middle) > HOLE - 0.01, "{a:?} {b:?}");
        offsets.push((a[1] - a[0]) / 2.0f64.sqrt());
    }
    assert!(at_hole >= 4, "lines end at the hole's rim");
    offsets.sort_by(f64::total_cmp);
    offsets.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    for pair in offsets.windows(2) {
        assert!((pair[1] - pair[0] - 2.5).abs() < 1e-6, "{offsets:?}");
    }

    // A corner closed by two of the view's edges and two drawn lines,
    // hatched at 135 degrees: within it, and the plate's hatch out of it.
    for (from, to) in [([10.0, 0.0], [10.0, 10.0]), ([10.0, 10.0], [0.0, 10.0])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
                   "points": [on(o, from), on(o, to)]}),
        );
    }
    let corner_hatch = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hatch",
               "at": on(o, [5.0, 5.0]), "angle": 135}),
    );
    let corner = hatch_lines(&doc, Some(corner_hatch));
    assert!(!corner.is_empty());
    let top = on(o, [10.0, 10.0]);
    for (a, b) in &corner {
        assert!(((b[1] - a[1]) + (b[0] - a[0])).abs() < 1e-6, "{a:?} {b:?}");
        for p in [a, b] {
            assert!(
                p[0] >= low[0] - 1e-6
                    && p[0] <= top[0] + 1e-6
                    && p[1] >= low[1] - 1e-6
                    && p[1] <= top[1] + 1e-6,
                "{p:?}"
            );
        }
    }
    for (a, b) in hatch_lines(&doc, Some(plate_hatch)) {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        assert!(
            !(m[0] < top[0] - 1e-6 && m[1] < top[1] - 1e-6),
            "{a:?} {b:?}"
        );
    }

    // Where no area closes: broken, in words, nothing hatched.
    let outside = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hatch",
               "at": on(o, [-5.0, 5.0])}),
    );
    let entry = annotation(&doc, outside);
    assert_eq!(entry["broken"], true, "{entry}");
    assert!(
        entry["error"].as_str().unwrap().contains("no closed area"),
        "{entry}"
    );
    assert!(hatch_lines(&doc, Some(outside)).is_empty());

    // Edited: its angle and spacing.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": plate_hatch,
               "angle": 135, "spacing": 4}),
    );
    let entry = annotation(&doc, plate_hatch);
    assert_eq!(entry["angle"], 135);
    assert_eq!(entry["spacing"], 4.0);
    // Refused: on the sheet, a spacing out of range, a pen.
    for (cmd, message) in [
        (
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "hatch", "sheet": 0,
                   "at": [10, 10]}),
            "drawn in a view",
        ),
        (
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hatch",
                   "at": on(o, [5.0, 25.0]), "spacing": 50}),
            "spacing",
        ),
        (
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": plate_hatch,
                   "width": "thick"}),
            "no pen",
        ),
    ] {
        let error = refused(&mut doc, cmd);
        assert!(error.contains(message), "{error}");
    }

    // Saved and read again.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = file["drawings"][0]["sheets"][0]["views"][0]["sketch"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == corner_hatch)
        .cloned()
        .unwrap();
    assert_eq!(kept["type"], "hatch");
    assert_eq!(kept["angle"], 135);
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The hatch lines in the SVG and on the DXF's hatch layer.
    let lines = hatch_lines(&doc, None);
    let dir = own_folder("view-hatch");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.svg", "sheet.dxf"] {
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(name)}),
        );
    }
    let svg = std::fs::read_to_string(path("sheet.svg")).unwrap();
    let height = 297.0;
    for (a, b) in &lines {
        let n3 = |v: f64| trim_number(v, 3);
        let in_svg = format!(
            r#"x1="{}" y1="{}" x2="{}" y2="{}""#,
            n3(a[0]),
            n3(height - a[1]),
            n3(b[0]),
            n3(height - b[1])
        );
        assert!(svg.contains(&in_svg), "{in_svg}");
    }
    let dxf = mitcad_dxf::read_file(path("sheet.dxf")).unwrap();
    let hatched: Vec<Line> = dxf
        .entities
        .iter()
        .filter(|e| e.layer == "HATCH")
        .filter_map(|e| match &e.geometry {
            Geometry::Line { start, end } => Some(([start.x, start.y], [end.x, end.y])),
            _ => None,
        })
        .collect();
    assert_eq!(hatched.len(), lines.len());
    for (a, b) in &lines {
        assert!(
            hatched.iter().any(|(c, d)| at(*a, *c) && at(*b, *d)),
            "{a:?} {b:?}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A folder of this test's own beside the test program.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What a click of Line, Arc, Circle or Rectangle at a sheet point snaps
/// to (mitcad#4685): circles' and arcs' quadrants too.
fn sketch_snap(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at, "want": "snap",
               "quadrants": true}),
    )
}

/// The arc `id` draws, on the sheet: its centre, radius and turn.
fn drawn_arc(doc: &Document<MockKernel>, id: u64) -> ([f64; 2], f64, f64) {
    let arc = items(doc, id)[0]["arc"].clone();
    let turn = arc["end"].as_f64().unwrap() - arc["start"].as_f64().unwrap();
    (point(&arc["center"]), arc["radius"].as_f64().unwrap(), turn)
}

fn listed(doc: &Document<MockKernel>, id: u64) -> bool {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["id"] == id)
}

#[test]
fn a_drawn_items_snap_takes_circles_quadrants_which_it_follows() {
    let mut doc = plate(false);
    let o = origin(&doc);
    // Near the hole's top: a quadrant for a drawn item, not for a snap
    // without `quadrants` (Section View's, Break's).
    let near_top = on(o, [20.3, 18.2]);
    let plain = snap(&doc, near_top);
    assert!(plain["pick"]["extreme"].is_null(), "{plain}");
    let top = sketch_snap(&doc, near_top);
    assert!(top["pick"]["extreme"].is_array(), "{top}");
    assert!(
        top["pick"]["edge"].as_str().unwrap().contains("F3:"),
        "{top}"
    );
    assert!(at(point(&top["at"]), on(o, [20.0, 18.0])), "{top}");
    let left = sketch_snap(&doc, on(o, [16.8, 15.2]));
    assert!(left["pick"]["extreme"].is_array(), "{left}");
    assert!(at(point(&left["at"]), on(o, [17.0, 15.0])), "{left}");
    // The centre and a corner as before.
    let centre = sketch_snap(&doc, on(o, [20.2, 15.1]));
    assert_eq!(centre["pick"]["point"], "center", "{centre}");
    let corner = sketch_snap(&doc, on(o, [0.4, 0.4]));
    assert!(at(point(&corner["at"]), o), "{corner}");
    assert!(corner["pick"]["extreme"].is_null(), "{corner}");

    // A line from the top quadrant; a circle about the hole's centre
    // through the corner, as the Circle tool sends it: a whole arc whose
    // point on it is its start and its end.
    let line = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [top["at"], on(o, [20.0, 28.0])], "refs": [top["pick"], null]}),
    );
    let circle = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [centre["at"], corner["at"], corner["at"]], "width": "thick",
               "pattern": "chain",
               "refs": [centre["pick"], corner["pick"], corner["pick"]]}),
    );
    let entry = annotation(&doc, circle);
    assert_eq!(entry["circle"], true, "{entry}");
    assert_eq!(entry["type"], "arc", "{entry}");
    assert_eq!(entry["center_ref"], centre["pick"], "{entry}");
    assert_eq!(entry["start_ref"], corner["pick"], "{entry}");
    assert_eq!(entry["width"], "thick", "{entry}");
    assert_eq!(entry["pattern"], "chain", "{entry}");
    assert!(annotation(&doc, line).get("circle").is_none());
    let (c, r, turn) = drawn_arc(&doc, circle);
    assert!(at(c, on(o, [20.0, 15.0])), "{c:?}");
    assert!((r - 25.0).abs() < 1e-6, "{r}");
    assert!((turn - TAU).abs() < 1e-9, "{turn}");
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The hole moved to (30, 20): the line's end on the new top, the
    // circle about the new centre through the corner, still whole.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": hole_def([30.0, 20.0])}),
    );
    set_geometry(&doc, 40.0, [30.0, 20.0]);
    let (from, _) = drawn_line(&doc, line);
    assert!(at(from, on(o, [30.0, 23.0])), "{from:?}");
    assert_eq!(annotation(&doc, line)["broken"], false);
    let (c, r, turn) = drawn_arc(&doc, circle);
    assert!(at(c, on(o, [30.0, 20.0])), "{c:?}");
    assert!((r - 30.0f64.hypot(20.0)).abs() < 1e-6, "{r}");
    assert!((turn - TAU).abs() < 1e-9, "{turn}");
    assert_eq!(annotation(&doc, circle)["broken"], false);

    // Its point given a new place, its end left: still a circle.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": circle,
               "points": [on(o, [30.0, 20.0]), on(o, [40.0, 20.0]), corner["at"]]}),
    );
    let entry = annotation(&doc, circle);
    assert_eq!(entry["circle"], true, "{entry}");
    let (_, r, turn) = drawn_arc(&doc, circle);
    assert!(
        (r - 10.0).abs() < 1e-6 && (turn - TAU).abs() < 1e-9,
        "{r} {turn}"
    );
    // An arc drawn by Arc stays an arc.
    let arc = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [on(o, [5.0, 5.0]), on(o, [8.0, 5.0]), on(o, [5.0, 8.0])]}),
    );
    assert!(annotation(&doc, arc).get("circle").is_none());
    let (_, _, turn) = drawn_arc(&doc, arc);
    assert!((turn - TAU / 4.0).abs() < 1e-9, "{turn}");
}

#[test]
fn a_rectangle_is_four_lines_in_one_undo_step() {
    let mut doc = plate(false);
    let o = origin(&doc);
    // On the sheet: four lines around from the first corner, the sheet's
    // axes along their sides, each with the pen given.
    let result = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]], "width": "thick",
               "pattern": "dashed"}),
    );
    let ids: Vec<u64> = result["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 4, "{result}");
    assert_eq!(result["annotation"], ids[0]);
    assert!(ids.windows(2).all(|w| w[1] == w[0] + 1), "{ids:?}");
    let sides = [
        ([20.0, 30.0], [60.0, 30.0]),
        ([60.0, 30.0], [60.0, 50.0]),
        ([60.0, 50.0], [20.0, 50.0]),
        ([20.0, 50.0], [20.0, 30.0]),
    ];
    for (id, (a, b)) in ids.iter().zip(sides) {
        let entry = annotation(&doc, *id);
        assert_eq!(entry["type"], "line", "{entry}");
        assert!(entry["view"].is_null(), "{entry}");
        assert_eq!(entry["width"], "thick", "{entry}");
        assert_eq!(entry["pattern"], "dashed", "{entry}");
        let (from, to) = drawn_line(&doc, *id);
        assert!(at(from, a) && at(to, b), "{id}: {from:?} {to:?}");
    }
    let label = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert!(
        label.as_str().unwrap().starts_with("Add rectangle"),
        "{label}"
    );
    // One undo takes all four away.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(ids.iter().all(|id| !listed(&doc, *id)));
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(ids.iter().all(|id| listed(&doc, *id)));

    // In the top view, from the plate's corner (snapped) to a free point:
    // the corner's two lines keep its reference and follow it.
    let corner = sketch_snap(&doc, on(o, [0.4, 0.4]));
    let free = on(o, [10.0, 8.0]);
    let result = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "rectangle", "points": [corner["at"], free],
               "refs": [corner["pick"], null]}),
    );
    let ids: Vec<u64> = result["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 4, "{result}");
    let refs: Vec<(Value, Value)> = ids
        .iter()
        .map(|id| {
            let entry = annotation(&doc, *id);
            assert_eq!(entry["view"], 1, "{entry}");
            (entry["from_ref"].clone(), entry["to_ref"].clone())
        })
        .collect();
    assert_eq!(refs[0], (corner["pick"].clone(), Value::Null));
    assert_eq!(refs[1], (Value::Null, Value::Null));
    assert_eq!(refs[2], (Value::Null, Value::Null));
    assert_eq!(refs[3], (Value::Null, corner["pick"].clone()));
    let (from, to) = drawn_line(&doc, ids[0]);
    assert!(at(from, o) && at(to, on(o, [10.0, 0.0])), "{from:?} {to:?}");

    // Refused, in words: no height, three references, a text's fields.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 30]]}),
    );
    assert!(error.contains("a width and a height"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "rectangle", "points": [corner["at"], free],
               "refs": [corner["pick"], null, null]}),
    );
    assert!(error.contains("two corners"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30]]}),
    );
    assert!(error.contains("opposite corners"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [60, 50]], "text": "A"}),
    );
    assert!(error.contains("opposite corners"), "{error}");
}

#[test]
fn circles_and_rectangles_are_in_the_exported_files() {
    let mut doc = plate(false);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "arc",
               "points": [[60, 60], [70, 60], [70, 60]]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[20, 30], [50, 45]]}),
    );
    let dir = own_folder("drawn-circle");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.svg", "sheet.dxf", "sheet.pdf", "sheet.dwg"] {
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(name)}),
        );
        let size = std::fs::metadata(path(name)).map(|m| m.len()).unwrap_or(0);
        assert!(size > 0, "{name} was not written");
    }
    let svg = std::fs::read_to_string(path("sheet.svg")).unwrap();
    assert!(
        svg.contains(r#"<circle cx="60" cy="237" r="10""#),
        "no circle in the SVG"
    );
    for (a, b) in [([20, 30], [50, 30]), ([50, 30], [50, 45])] {
        let in_svg = format!(
            r#"x1="{}" y1="{}" x2="{}" y2="{}""#,
            a[0],
            297 - a[1],
            b[0],
            297 - b[1]
        );
        assert!(svg.contains(&in_svg), "{in_svg}");
    }
    let dxf = mitcad_dxf::read_file(path("sheet.dxf")).unwrap();
    assert!(
        dxf.entities.iter().any(|e| matches!(&e.geometry,
            Geometry::Circle { center, radius }
                if (center.x - 60.0).abs() < 1e-6 && (center.y - 60.0).abs() < 1e-6
                    && (radius - 10.0).abs() < 1e-6)),
        "no circle in the DXF"
    );
    let corners: Vec<Line> = dxf
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Line { start, end } => Some(([start.x, start.y], [end.x, end.y])),
            _ => None,
        })
        .collect();
    for (a, b) in [
        ([20.0, 30.0], [50.0, 30.0]),
        ([50.0, 30.0], [50.0, 45.0]),
        ([50.0, 45.0], [20.0, 45.0]),
        ([20.0, 45.0], [20.0, 30.0]),
    ] {
        assert!(
            corners.iter().any(|(c, d)| at(a, *c) && at(b, *d)),
            "{a:?} {b:?}"
        );
    }
    // The DWG (the DXF's drawing) reads back whole.
    let bytes = std::fs::read(path("sheet.dwg")).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    std::fs::remove_dir_all(&dir).ok();
}

/// A reference to an end (`start` or `end`) of the drawn line `line`, on
/// the edge `of` refers to.
fn line_end(line: u64, end: &str, of: &Value) -> Value {
    json!({"body": of["pick"]["body"], "edge": of["pick"]["edge"], "point": end,
           "drawn": {"kind": "view_line", "line": line}})
}

/// The line of [`referenced_line`] and one from its second end, which it
/// refers to, to a free point; what the first line's ends snapped to.
fn line_on_a_line(doc: &mut Document<MockKernel>) -> (u64, u64, Value, Value) {
    let o = origin(doc);
    let (first, corner, middle) = referenced_line(doc);
    let second = added(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [middle["at"], on(o, [30.0, 10.0])],
               "refs": [line_end(first, "end", &middle), null]}),
    );
    (first, second, corner, middle)
}

/// Whether a message says that a line refers back to itself, in words.
fn says_back_to_itself(error: &str) -> bool {
    error.contains("refer")
        && error.contains("back to itself")
        && !error.contains("F2")
        && !error.contains("E{")
        && !error.chars().any(|c| c.is_ascii_digit())
}

#[test]
fn a_line_on_another_lines_end_follows_it() {
    let mut doc = plate(false);
    let o = origin(&doc);
    let (first, second, _, middle) = line_on_a_line(&mut doc);
    let entry = annotation(&doc, second);
    assert_eq!(entry["from_ref"], line_end(first, "end", &middle));
    assert_eq!(entry["broken"], false, "{entry}");
    // The plate longer: the first line's end on the edge's new middle, the
    // second line from there.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    set_geometry(&doc, 60.0, [20.0, 15.0]);
    for id in [first, second] {
        let entry = annotation(&doc, id);
        assert_eq!(entry["broken"], false, "{entry}");
    }
    let (from, to) = drawn_line(&doc, second);
    assert!(at(from, on(o, [30.0, 0.0])), "{from:?}");
    assert!(at(to, on(o, [30.0, 10.0])), "{to:?}");
}

#[test]
fn a_reference_that_leads_back_to_its_own_line_is_refused() {
    // mitcad#6719: following such a reference had no end.
    let mut doc = plate(false);
    let o = origin(&doc);
    let (first, second, corner, middle) = line_on_a_line(&mut doc);
    let before = doc.to_json();
    let to_ref = |to: Value| {
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": first,
               "points": [corner["at"], middle["at"]], "refs": [corner["pick"], to]})
    };
    // Its own end; the start of the line that refers to its end.
    for to in [
        line_end(first, "end", &middle),
        line_end(second, "start", &middle),
    ] {
        let error = refused(&mut doc, to_ref(to));
        assert!(says_back_to_itself(&error), "{error}");
        assert!(error.contains("second end"), "{error}");
    }
    // A new line's own end, and a new rectangle's corner on the end of its
    // own last side, by the numbers they are about to get.
    let new = second + 1;
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [middle["at"], on(o, [30.0, 20.0])],
               "refs": [line_end(new, "start", &middle), null]}),
    );
    assert!(says_back_to_itself(&error), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "rectangle", "points": [middle["at"], on(o, [30.0, 20.0])],
               "refs": [line_end(new + 3, "end", &middle), null]}),
    );
    assert!(says_back_to_itself(&error), "{error}");
    assert_eq!(
        doc.to_json(),
        before,
        "a refused reference changed something"
    );
}

/// A design's file with the references of drawn lines set by `edit`, which
/// gets the first view's drawn items, opened as saved.
fn opened_with(doc: &Document<MockKernel>, edit: impl Fn(&mut Vec<Value>)) -> Document<MockKernel> {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    edit(
        file["drawings"][0]["sheets"][0]["views"][0]["sketch"]
            .as_array_mut()
            .unwrap(),
    );
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    opened.kernel().measures_selections.set(true);
    command(&mut opened, json!({"cmd": "recompute"}));
    opened.kernel().lists_geometry.set(true);
    set_geometry(&opened, 40.0, [20.0, 15.0]);
    opened
}

#[test]
fn a_file_whose_lines_refer_back_to_themselves_opens_and_says_so() {
    // mitcad#6719: drawing such a sheet had no end.
    let mut doc = plate(false);
    let o = origin(&doc);
    let (first, second, _, middle) = line_on_a_line(&mut doc);
    // A third line on the first one's start.
    let third = added(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [on(o, [0.0, WIDE]), on(o, [10.0, 20.0])],
               "refs": [line_end(first, "start", &middle), null]}),
    );
    let placed = [first, second, third].map(|id| drawn_line(&doc, id));
    // The first line's second end on itself, then on the second line's
    // start, which is on it.
    for (to, broken) in [
        (line_end(first, "end", &middle), vec![first]),
        (line_end(second, "start", &middle), vec![first, second]),
    ] {
        let opened = opened_with(&doc, |items| {
            let item = items.iter_mut().find(|i| i["id"] == first).unwrap();
            item["to_ref"] = to.clone();
        });
        assert_eq!(annotation(&opened, first)["to_ref"], to, "read as written");
        for (id, (a, b)) in [first, second, third].into_iter().zip(placed) {
            // Each drawn where it was placed; only the loop's are broken.
            let (from, end) = drawn_line(&opened, id);
            assert!(at(from, a) && at(end, b), "{id}: {from:?} {end:?}");
            let entry = annotation(&opened, id);
            assert_eq!(entry["broken"], broken.contains(&id), "{entry}");
            if broken.contains(&id) {
                assert_eq!(entry["level"], "warning", "{entry}");
                let error = entry["error"].as_str().unwrap();
                assert!(says_back_to_itself(error), "{error}");
                assert!(error.contains("drawn where it was placed"), "{error}");
            }
        }
        // A dimension's click near the loop still finds what is there.
        let near = query(
            &opened,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "type": "linear",
                   "at": on(o, [20.3, 0.4])}),
        );
        assert!(near["pick"].is_object(), "{near}");
    }
}
