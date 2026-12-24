// SPDX-License-Identifier: MIT
//! Parametric sketches under a drawing view (mitcad#5811), on the mock
//! kernel: a plate 40 x 30 x 5 (its length the parameter `length`) seen in
//! the top view of Drawing1, the kernel giving each edge its curve by the
//! faces it lies between (as `view_sketch_follow_tests`).
//!
//! - True size: in a 2:1 view a line held to a projected edge's corner,
//!   parallel to it and 10 mm long plots 20 mm long; at 1:2 it plots 5 mm
//!   with the driving value still 10 mm; another unit, the view moved, the
//!   model changed (the projected edge follows) and the view turned.
//! - A constraint the others hold already, or one that contradicts them,
//!   is refused in words and changes nothing.
//! - A hatch closed by a hidden side and with a circle as its hole fills
//!   without the side on the sheet and in the SVG, DXF, PDF and DWG; a
//!   second view stays as it was.
//! - Every width with every pattern on a sketch's own line and on a
//!   projected edge (the view's line style of the edge), each set alone.
//! - A driving dimension changed recomputes the geometry and the hatch;
//!   the steps merged and undone (Cancel) leave the saved version; Redo
//!   brings the change back; the file keeps everything.
//! - A delete click in a hatched area, away from the sketch's points and
//!   lines, deletes that hatch (mitcad#6157).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::drawing::trim_number;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The plate's width (y) and thickness, mm.
const WIDE: f64 = 30.0;
const THICK: f64 = 5.0;

type P2 = [f64; 2];
type Line = (P2, P2);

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

fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
fn at(p: P2, q: P2) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

fn length((a, b): Line) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// The items of the group `id`.
fn items(doc: &Document<MockKernel>, id: &str) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == id)
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_default()
}

/// The lines of the group `id` drawn with a pen other than the hatch's.
fn lines(doc: &Document<MockKernel>, id: &str) -> Vec<(Line, String)> {
    items(doc, id)
        .iter()
        .filter(|item| item["line"].is_array() && item["pen"] != "hatch")
        .map(|item| {
            (
                (point(&item["line"][0]), point(&item["line"][1])),
                item["pen"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The hatch lines of the group `id`.
fn hatch_lines(doc: &Document<MockKernel>, id: &str) -> Vec<Line> {
    items(doc, id)
        .iter()
        .filter(|item| item["pen"] == "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// Where the top view puts the model's origin on the sheet.
fn origin(doc: &Document<MockKernel>) -> P2 {
    point(&sheet(doc)["views"][0]["place"])
}

/// Where a view at `scale` from `origin` puts the model's (x, y).
fn on(origin: P2, scale: f64, p: P2) -> P2 {
    [origin[0] + scale * p[0], origin[1] + scale * p[1]]
}

fn edge_names(doc: &Document<MockKernel>) -> Vec<String> {
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// Each edge's curve for a plate `length` long: its sides by the
/// rectangle's lines c1 to c4 (c1 along y 0 from the origin,
/// counter-clockwise), at its top, its bottom or upright where two sides
/// meet.
fn set_geometry(doc: &Document<MockKernel>, length: f64) {
    let corners = [[0.0, 0.0], [length, 0.0], [length, WIDE], [0.0, WIDE]];
    let names = edge_names(doc);
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    curves.clear();
    for name in names {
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

/// The plate 40 x 30 x 5, the top view of Drawing1 (view 1) at `scale`.
fn plate(scale: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "length", "value": "40 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "length",
             "height": WIDE},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": THICK}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    set_geometry(&doc, 40.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": scale}),
    );
    doc
}

fn edit(doc: &mut Document<MockKernel>, edits: Value) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": edits}),
    )
}

fn edit_refused(doc: &mut Document<MockKernel>, edits: Value) -> String {
    refused(
        doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "edits": edits}),
    )
}

fn sketch_query(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
    )
}

/// The last entity an edit made (the curve after its points).
fn last_made(answer: &Value) -> String {
    answer["entities"]
        .as_array()
        .and_then(|e| e.last())
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{answer}"))
        .to_owned()
}

/// The id of the sketch's point at `p` (its own coordinates).
fn point_at(doc: &Document<MockKernel>, p: P2) -> String {
    let answer = sketch_query(doc);
    answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| at(point(&q["at"]), p))
        .and_then(|q| q["id"].as_str())
        .unwrap_or_else(|| panic!("no point at {p:?}: {answer}"))
        .to_owned()
}

/// The one line the sketch draws on the sheet.
fn drawn_line(doc: &Document<MockKernel>) -> Line {
    let drawn = lines(doc, "V1S1");
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    drawn[0].0
}

#[test]
fn a_driving_length_is_true_size_at_every_scale() {
    let mut doc = plate("2:1");
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    assert_eq!(added["sketch"], 1, "{added}");
    assert_eq!(added["name"], "Sketch1", "{added}");
    // Listed under its view.
    let listed = &sheet(&doc)["views"][0]["sketches"];
    assert_eq!(
        listed,
        &json!([{"id": 1, "name": "Sketch1", "shown": true}])
    );
    let o = origin(&doc);
    // The plate's edge along y 0, projected.
    let projected = edit(
        &mut doc,
        json!([{"op": "project", "at": on(o, 2.0, [20.0, 0.0])}]),
    );
    let edge = last_made(&projected);
    let corner = point_at(&doc, [40.0, 0.0]);
    // A line drawn anywhere, then held to the corner, along the edge and
    // 10 mm long.
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [5.0, 5.0]), on(o, 2.0, [12.0, 6.0])]}]),
    );
    let line = last_made(&drawn);
    let start = drawn["entities"][0].as_str().unwrap().to_owned();
    let held = edit(
        &mut doc,
        json!([
            {"op": "constraint", "constraint": {"type": "coincident", "point": start, "entity": corner}},
            {"op": "constraint", "constraint": {"type": "parallel", "a": line, "b": edge}},
            {"op": "dimension", "dimension": {"type": "length", "line": line}, "value": "10 mm"},
        ]),
    );
    assert_eq!(held["dof"], 0, "{held}");
    // At 2:1 it plots 20 mm, from the corner along the edge.
    let (a, b) = drawn_line(&doc);
    assert!((length((a, b)) - 20.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((a[1] - b[1]).abs() < 1e-6, "{a:?} {b:?}");
    assert!(
        at(a, on(o, 2.0, [40.0, 0.0])) || at(b, on(o, 2.0, [40.0, 0.0])),
        "{a:?} {b:?}"
    );

    // At 1:2 it plots 5 mm; the driving value stays 10 mm.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "1:2"}),
    );
    let o = origin(&doc);
    let (a, b) = drawn_line(&doc);
    assert!((length((a, b)) - 5.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!(at(a, on(o, 0.5, [40.0, 0.0])) || at(b, on(o, 0.5, [40.0, 0.0])));
    let dimension = sketch_query(&doc)["dimensions"][0].clone();
    assert_eq!(dimension["value"], "10 mm", "{dimension}");
    assert!((dimension["measured"].as_f64().unwrap() - 10.0).abs() < 1e-6);
    let k = dimension["id"].as_str().unwrap().to_owned();

    // In another unit: half an inch, 12.7 mm, 6.35 mm on the sheet.
    edit(
        &mut doc,
        json!([{"op": "set_value", "dimension": k, "value": "0.5 in"}]),
    );
    assert!((length(drawn_line(&doc)) - 6.35).abs() < 1e-6);
    edit(
        &mut doc,
        json!([{"op": "set_value", "dimension": k, "value": 10}]),
    );
    assert_eq!(sketch_query(&doc)["dimensions"][0]["value"], "10 mm");
    assert!((length(drawn_line(&doc)) - 5.0).abs() < 1e-6);

    // The view moved: the line with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "place": [180, 160]}),
    );
    let o = origin(&doc);
    assert!(at(o, [180.0, 160.0]), "{o:?}");
    let (a, b) = drawn_line(&doc);
    assert!(at(a, on(o, 0.5, [40.0, 0.0])) || at(b, on(o, 0.5, [40.0, 0.0])));

    // The model changed: the projected edge follows, the line with it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "length", "value": 60}),
    );
    set_geometry(&doc, 60.0);
    let (a, b) = drawn_line(&doc);
    assert!(
        at(a, on(o, 0.5, [60.0, 0.0])) || at(b, on(o, 0.5, [60.0, 0.0])),
        "{a:?} {b:?}"
    );
    assert!((length((a, b)) - 5.0).abs() < 1e-6);
    // Nothing of the sketch reached the model.
    assert_eq!(doc.features().count(), 2);

    // The view turned a quarter: the line turns with it, still 5 mm.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let (a, b) = drawn_line(&doc);
    assert!((a[0] - b[0]).abs() < 1e-6, "{a:?} {b:?}");
    assert!((length((a, b)) - 5.0).abs() < 1e-6);
    assert_eq!(sketch_query(&doc)["dimensions"][0]["value"], "10 mm");
    assert!(sheet(&doc)["warnings"].as_array().is_none_or(|w| {
        w.iter()
            .all(|w| !w.as_str().unwrap_or("").contains("Sketch1"))
    }));
}

#[test]
fn redundant_and_contradicting_constraints_are_refused_in_words() {
    let mut doc = plate("1:1");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    let o = origin(&doc);
    let drawn = edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [12.0, 6.0])]}]),
    );
    let line = last_made(&drawn);
    edit(
        &mut doc,
        json!([{"op": "constraint", "constraint": {"type": "horizontal", "line": line}}]),
    );
    let before = doc.to_json();
    let error = edit_refused(
        &mut doc,
        json!([{"op": "constraint", "constraint": {"type": "horizontal", "line": line}}]),
    );
    assert!(error.contains("already hold"), "{error}");
    let error = edit_refused(
        &mut doc,
        json!([{"op": "constraint", "constraint": {"type": "vertical", "line": line}}]),
    );
    assert!(
        error.contains("contradicts") || error.contains("cannot be solved"),
        "{error}"
    );
    assert!(!error.contains(&line) && !error.contains("k1"), "{error}");
    let error = edit_refused(
        &mut doc,
        json!([{"op": "dimension", "dimension": {"type": "length", "line": line}, "value": "-3 mm"}]),
    );
    assert!(error.contains("more than zero"), "{error}");
    assert_eq!(doc.to_json(), before);
}

/// A sketch on view 1 of the 1:1 plate: a rectangle from (5, 5) to (15, 25)
/// with its bottom side hidden, a circle of radius 2 about (10, 15) and a
/// hatch at (6, 10). The ids of the rectangle's bottom side and the
/// circle.
fn hatched(doc: &mut Document<MockKernel>) -> (String, String) {
    command(
        doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    let o = origin(doc);
    let rectangle = edit(
        doc,
        json!([{"op": "rectangle", "corners": [on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [15.0, 25.0])]}]),
    );
    let bottom = rectangle["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    let circle = edit(
        doc,
        json!([{"op": "circle", "center": on(o, 1.0, [10.0, 15.0]),
                "through": on(o, 1.0, [12.0, 15.0])}]),
    );
    let circle = last_made(&circle);
    let answer = edit(
        doc,
        json!([
            {"op": "hide", "curves": [bottom]},
            {"op": "hatch", "at": on(o, 1.0, [6.0, 10.0]), "angle": 45, "spacing": 1.5},
        ]),
    );
    assert_eq!(answer["hatches"], json!(["h1"]), "{answer}");
    (bottom, circle)
}

/// The least distance of `c` from a segment.
fn distance_from(c: P2, (a, b): Line) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let t = (((c[0] - a[0]) * d[0] + (c[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]))
        .clamp(0.0, 1.0);
    (a[0] + t * d[0] - c[0]).hypot(a[1] + t * d[1] - c[1])
}

#[test]
fn a_hidden_side_still_closes_a_hatch_with_a_hole() {
    let mut doc = plate("1:1");
    let o = origin(&doc);
    hatched(&mut doc);
    // Three sides drawn, the hidden bottom one not; the circle drawn.
    let drawn = lines(&doc, "V1S1");
    assert_eq!(drawn.len(), 3, "{drawn:?}");
    let bottom_y = o[1] + 5.0;
    assert!(
        drawn
            .iter()
            .all(|((a, b), _)| !((a[1] - bottom_y).abs() < 1e-6 && (b[1] - bottom_y).abs() < 1e-6)),
        "{drawn:?}"
    );
    assert!(drawn.iter().all(|(_, pen)| pen == "thin"));
    let arcs = items(&doc, "V1S1")
        .into_iter()
        .filter(|i| i["arc"].is_object())
        .count();
    assert_eq!(arcs, 1);
    // The hatch fills the rectangle up to the hidden side, around the
    // circle.
    let hatch = hatch_lines(&doc, "V1S1");
    assert!(hatch.len() > 5, "{hatch:?}");
    let center = on(o, 1.0, [10.0, 15.0]);
    for &(a, b) in &hatch {
        for p in [a, b] {
            assert!(
                p[0] > o[0] + 5.0 - 1e-6
                    && p[0] < o[0] + 15.0 + 1e-6
                    && p[1] > o[1] + 5.0 - 1e-6
                    && p[1] < o[1] + 25.0 + 1e-6,
                "{p:?}"
            );
        }
        // The circle is bounded by its chords.
        assert!(distance_from(center, (a, b)) > 2.0 - 0.05, "{a:?} {b:?}");
    }
    assert!(
        hatch
            .iter()
            .any(|(a, b)| (a[1] - bottom_y).abs() < 1e-6 || (b[1] - bottom_y).abs() < 1e-6),
        "the hidden side bounds the hatch"
    );
    assert!(sheet(&doc)["warnings"].as_array().is_none_or(|w| {
        w.iter()
            .all(|w| !w.as_str().unwrap_or("").contains("Sketch1"))
    }));

    // A second view stays as it was.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [300, 150], "scale": "1:1"}),
    );
    let views = sheet(&doc)["views"].clone();
    assert_eq!(views[1]["sketches"], json!([]), "{views}");
    assert!(items(&doc, "V2S1").is_empty());

    // In the files: the hatch lines, not the hidden side.
    let dir = folder("drawing-sketch-hatch");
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
    let height = 297.0;
    let n3 = |v: f64| trim_number(v, 3);
    let in_svg = |(a, b): Line| {
        format!(
            r#"x1="{}" y1="{}" x2="{}" y2="{}""#,
            n3(a[0]),
            n3(height - a[1]),
            n3(b[0]),
            n3(height - b[1])
        )
    };
    let hatch = hatch_lines(&doc, "V1S1");
    for line in &hatch {
        assert!(svg.contains(&in_svg(*line)), "{}", in_svg(*line));
    }
    let hidden = (on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [15.0, 5.0]));
    assert!(!svg.contains(&in_svg(hidden)));
    assert!(!svg.contains(&in_svg((hidden.1, hidden.0))));
    let dxf = mitcad_dxf::read_file(path("sheet.dxf")).unwrap();
    let hatched = dxf.entities.iter().filter(|e| e.layer == "HATCH").count();
    assert_eq!(hatched, hatch.len());
}

/// A folder of this test's own beside the test program.
fn folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The sheet's pen of a width and a pattern.
fn pen_name(width: &str, pattern: &str) -> String {
    let pattern = match pattern {
        "continuous" => "",
        "dashed" if width == "thin" => return "hidden".to_owned(),
        "dashed" => "dashed",
        "chain" => "chain",
        "phantom" => "phantom",
        "dotted" => "dotted",
        _ => "dash_dot",
    };
    match (pattern, width) {
        ("", w) => w.to_owned(),
        (p, "thin") => p.to_owned(),
        (p, w) => format!("{p}_{w}"),
    }
}

#[test]
fn every_width_and_pattern_on_a_line_and_on_a_projected_edge() {
    let mut doc = plate("1:1");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [300, 150], "scale": "1:1"}),
    );
    let o = origin(&doc);
    let line = last_made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 1.0, [5.0, 5.0]), on(o, 1.0, [12.0, 6.0])]}]),
    ));
    let edge = last_made(&edit(
        &mut doc,
        json!([{"op": "project", "at": on(o, 1.0, [20.0, 0.0])}]),
    ));
    let widths = ["thin", "thick", "extra_thick"];
    let patterns = [
        "continuous",
        "dashed",
        "chain",
        "phantom",
        "dotted",
        "dash_dotted",
    ];
    for width in widths {
        for pattern in patterns {
            edit(
                &mut doc,
                json!([{"op": "pen", "curves": [line, edge], "width": width, "pattern": pattern}]),
            );
            let drawn = lines(&doc, "V1S1");
            assert_eq!(drawn.len(), 1, "{drawn:?}");
            assert_eq!(drawn[0].1, pen_name(width, pattern), "{width} {pattern}");
            let styles = sheet(&doc)["views"][0]["lines"].clone();
            assert_eq!(styles.as_array().map(Vec::len), Some(1), "{styles}");
            assert_eq!(styles[0]["width"], width, "{styles}");
            assert_eq!(styles[0]["pattern"], pattern, "{styles}");
            assert!(styles[0]["edge"].is_string(), "{styles}");
            let answer = sketch_query(&doc);
            let curve = answer["curves"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["id"] == edge.as_str())
                .cloned()
                .unwrap();
            assert_eq!(curve["width"], width, "{curve}");
            assert_eq!(curve["pattern"], pattern, "{curve}");
        }
    }
    // Each alone: the width changes, the pattern stays.
    edit(
        &mut doc,
        json!([{"op": "pen", "curves": [line, edge], "width": "thin"}]),
    );
    assert_eq!(lines(&doc, "V1S1")[0].1, "dash_dot");
    assert_eq!(
        sheet(&doc)["views"][0]["lines"][0]["pattern"],
        "dash_dotted"
    );
    // The second view keeps its own lines.
    assert_eq!(sheet(&doc)["views"][1]["lines"], json!([]));
    // A projected line is not hidden: it is the view's own.
    let error = edit_refused(&mut doc, json!([{"op": "hide", "curves": [edge]}]));
    assert!(error.contains("view's own"), "{error}");
}

/// The width of what the hatch lines span along the sheet's x.
fn hatch_span(doc: &Document<MockKernel>) -> f64 {
    let xs: Vec<f64> = hatch_lines(doc, "V1S1")
        .iter()
        .flat_map(|(a, b)| [a[0], b[0]])
        .collect();
    let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    max - min
}

#[test]
fn a_changed_dimension_recomputes_the_hatch_and_cancel_keeps_the_saved_one() {
    let mut doc = plate("1:1");
    let (bottom, _) = hatched(&mut doc);
    let set = edit(
        &mut doc,
        json!([{"op": "dimension", "dimension": {"type": "length", "line": bottom},
                "value": "10 mm"}]),
    );
    let k = set["constraints"][0].as_str().unwrap().to_owned();
    let span = hatch_span(&doc);
    assert!(span > 8.0 && span < 10.0 + 1e-6, "{span}");

    // The file keeps the sketch: its dimension as written, its hidden
    // side, its hatch.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["sketches"][0];
    assert_eq!(kept["name"], "Sketch1", "{kept}");
    assert_eq!(kept["hidden"], json!([bottom]), "{kept}");
    assert_eq!(kept["dimensions"][0]["value"], "10 mm", "{kept}");
    assert_eq!(kept["hatches"][0]["id"], 1, "{kept}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // Opened again for editing (a double-click on its row): a new value,
    // the rectangle and its hatch recomputed.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap();
    edit(
        &mut doc,
        json!([{"op": "set_value", "dimension": k, "value": "14 mm"}]),
    );
    let span = hatch_span(&doc);
    assert!(span > 12.0 && span < 14.0 + 1e-6, "{span}");
    // Cancel: the steps merged into one and undone.
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1"}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), saved);
    assert!(hatch_span(&doc) < 10.0 + 1e-6);
    // Redo brings the change back.
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sketch_query(&doc)["dimensions"][0]["value"], "14 mm");

    // Shown off and on again, and deleted.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "shown": false}),
    );
    assert!(items(&doc, "V1S1").is_empty());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1,
               "shown": true, "name": "Hatching"}),
    );
    assert!(!hatch_lines(&doc, "V1S1").is_empty());
    assert_eq!(sheet(&doc)["views"][0]["sketches"][0]["name"], "Hatching");
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
    );
    assert_eq!(sheet(&doc)["views"][0]["sketches"], json!([]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(sheet(&doc)["views"][0]["sketches"][0]["name"], "Hatching");
}

/// The middle of a line on the sheet.
fn middle((a, b): Line) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

#[test]
fn clicks_pick_what_constraints_dimensions_and_styles_take() {
    let mut doc = plate("2:1");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    let o = origin(&doc);
    edit(
        &mut doc,
        json!([{"op": "line", "points": [on(o, 2.0, [5.0, 5.0]), on(o, 2.0, [12.0, 6.0])]}]),
    );
    // A click on the line: Horizontal, then its length 8 mm (16 on the
    // sheet), then its pattern.
    let at = middle(drawn_line(&doc));
    edit(
        &mut doc,
        json!([{"op": "constrain", "kind": "horizontal", "at": [at]}]),
    );
    let at = middle(drawn_line(&doc));
    edit(
        &mut doc,
        json!([{"op": "dimension_at", "at": [at], "value": "8 mm"}]),
    );
    let (a, b) = drawn_line(&doc);
    assert!((a[1] - b[1]).abs() < 1e-6, "{a:?} {b:?}");
    assert!((length((a, b)) - 16.0).abs() < 1e-6, "{a:?} {b:?}");
    edit(
        &mut doc,
        json!([{"op": "pen", "at": middle((a, b)), "pattern": "dotted"}]),
    );
    assert_eq!(lines(&doc, "V1S1")[0].1, "dotted");
    // A click on nothing of the sketch picks nothing.
    let error = edit_refused(
        &mut doc,
        json!([{"op": "constrain", "kind": "horizontal", "at": [on(o, 2.0, [30.0, 25.0])]}]),
    );
    assert!(error.contains("nothing of the sketch"), "{error}");
    // A click on its end deletes the line with it.
    let removed = edit(&mut doc, json!([{"op": "delete", "at": a}]));
    assert!(lines(&doc, "V1S1").is_empty(), "{removed}");
}

/// The hatches the sketch has, by id.
fn hatch_ids(doc: &Document<MockKernel>) -> Vec<String> {
    sketch_query(doc)["hatches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["id"].as_str().unwrap().to_owned())
        .collect()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// Delete Sketch Item's click (mitcad#6157), in a 2:1 view: 3 mm on the
/// paper, a line's reach, is 1.5 mm of the sketch.
#[test]
fn a_delete_click_in_a_hatched_area_deletes_the_hatch() {
    let mut doc = plate("2:1");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    );
    let o = origin(&doc);
    // A rectangle around a circle, the area between them hatched (h1) and
    // the circle (h2).
    edit(
        &mut doc,
        json!([
            {"op": "rectangle", "corners": [on(o, 2.0, [5.0, 5.0]), on(o, 2.0, [15.0, 25.0])]},
            {"op": "circle", "center": on(o, 2.0, [10.0, 15.0]),
             "through": on(o, 2.0, [13.5, 15.0])},
            {"op": "hatch", "at": on(o, 2.0, [7.0, 8.0])},
            {"op": "hatch", "at": on(o, 2.0, [10.0, 13.4])},
        ]),
    );
    assert_eq!(hatch_ids(&doc), ["h1", "h2"]);
    let before = doc.to_json();
    let depth = undo_depth(&doc);

    // Far from the hatch's own point, 2 mm (4 on the paper) from the
    // rectangle's top side: h1 alone goes, in one undo step.
    let around = on(o, 2.0, [10.0, 23.0]);
    let answer = edit(&mut doc, json!([{"op": "delete", "at": around}]));
    assert_eq!(answer["removed"], json!(["h1"]), "{answer}");
    assert_eq!(hatch_ids(&doc), ["h2"]);
    assert_eq!(undo_depth(&doc), depth + 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_eq!(hatch_ids(&doc), ["h1", "h2"]);

    // A line within reach goes first, and so does a point.
    let near_top = on(o, 2.0, [10.0, 24.0]);
    let answer = edit(&mut doc, json!([{"op": "delete", "at": near_top}]));
    let removed = answer["removed"].to_string();
    assert!(removed.contains("\"c"), "{answer}");
    assert_eq!(hatch_ids(&doc), ["h1", "h2"]);
    command(&mut doc, json!({"cmd": "undo"}));
    let corner = point_at(&doc, [15.0, 25.0]);
    let near_corner = on(o, 2.0, [14.5, 24.5]);
    let answer = edit(&mut doc, json!([{"op": "delete", "at": near_corner}]));
    let removed = answer["removed"].as_array().unwrap();
    assert!(removed.contains(&json!(corner)), "{answer}");
    assert_eq!(hatch_ids(&doc), ["h1", "h2"]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    // In the circle, between its center and its edge: h2 alone. Then the
    // circle is only h1's hole, and a click there or outside every hatch
    // deletes nothing.
    let in_circle = on(o, 2.0, [11.5, 15.0]);
    let answer = edit(&mut doc, json!([{"op": "delete", "at": in_circle}]));
    assert_eq!(answer["removed"], json!(["h2"]), "{answer}");
    let without = doc.to_json();
    for p in [in_circle, on(o, 2.0, [30.0, 15.0])] {
        let error = edit_refused(&mut doc, json!([{"op": "delete", "at": p}]));
        assert!(error.contains("nothing of the sketch"), "{error}");
    }
    assert_eq!(doc.to_json(), without);

    // The view turned: the area is where the sheet draws it now.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let turned = point(&sketch_query(&doc)["hatches"][0]["at"]);
    let answer = edit(&mut doc, json!([{"op": "delete", "at": turned}]));
    assert_eq!(answer["removed"], json!(["h1"]), "{answer}");
    assert!(hatch_lines(&doc, "V1S1").is_empty());
}
