// SPDX-License-Identifier: MIT
//! A drawing's Extension Line Gap and extension lines from a marked hole
//! centre (mitcad#4359, GitHub mitcad/Mitcad#1463) on the mock kernel: a
//! 100 x 60 plate with a 10 mm hole seen from the top at 1:1. `edit_drawing`
//! sets `extension_gap` (0 to 10 mm, refused outside, `null` the 1 mm of
//! before, one undo step); a horizontal dimension from the hole's centre
//! to the plate's top right corner, placed above, has its extension line
//! from the hole start past the upper arm of the view's automatic centre
//! mark (or of an added Center Mark, its own top offset and the drawing's
//! Center Line Reach counted) plus the gap, and the corner's the gap off
//! the corner; its value stays the centre's. An aligned dimension, whose
//! extension lines run along no arm, and a centre without a mark start
//! the gap off the centre.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hole's centre on the plate's top, and its radius.
const HOLE_AT: [f64; 2] = [50.0, 30.0];
const HOLE_RADIUS: f64 = 5.0;

/// The plate's edges among its block's: their places in `names`; the rest
/// lie on the hole's circle.
const RIGHT: usize = 0;
const TOP: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;
const HOLE_EDGE: usize = 4;

/// How far a centre mark's arm runs past its circle (paper mm).
const BEYOND: f64 = 2.5;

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

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn drawing(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    drawing(doc)["sheets"][0].clone()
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

/// The group `A<id>` of the sheet.
fn group(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

/// Its value now, not broken.
fn value_now(doc: &Document<MockKernel>, id: &Value) -> f64 {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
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

/// The plate's top, 100 x 60, with the hole at [`HOLE_AT`].
fn shape(doc: &Document<MockKernel>, names: &[String]) {
    let hole = CurveGeometry::Circle {
        center: [HOLE_AT[0], HOLE_AT[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius: HOLE_RADIUS,
        start: [HOLE_AT[0] + HOLE_RADIUS, HOLE_AT[1], 20.0],
        end: [HOLE_AT[0] + HOLE_RADIUS, HOLE_AT[1], 20.0],
    };
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(RIGHT, line([100.0, 0.0], [100.0, 60.0]));
    set(TOP, line([100.0, 60.0], [0.0, 60.0]));
    set(BOTTOM, line([0.0, 0.0], [100.0, 0.0]));
    set(LEFT, line([0.0, 60.0], [0.0, 0.0]));
    for i in HOLE_EDGE..names.len() {
        set(i, hole.clone());
    }
}

/// The edges' names of the block F2.b0, its geometry listed.
fn edge_names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

/// A 100 x 60 x 20 plate (F2.b0) with the hole; a drawing whose view 1
/// looks at its top at 1:1, its automatic center marks on.
fn plate() -> (Document<MockKernel>, Vec<String>) {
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
    let names = edge_names(&doc);
    assert!(names.len() > HOLE_EDGE, "{names:?}");
    shape(&doc, &names);
    // The hole's circle is drawn: an automatic center mark is of what the
    // view shows (mitcad#1286).
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [
                    HOLE_AT[0] + HOLE_RADIUS * a.cos(),
                    HOLE_AT[1] + HOLE_RADIUS * a.sin(),
                    20.0,
                ]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": true}),
    );
    (doc, names)
}

/// Where a point of the plate's top is on the sheet: view 1's place plus
/// the point (1:1).
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("view 1");
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

fn centre(names: &[String]) -> Value {
    json!({"body": "F2.b0", "edge": names[HOLE_EDGE], "point": "center"})
}

/// The plate's top right corner, (100, 60).
fn corner(names: &[String]) -> Value {
    json!({"body": "F2.b0", "edge": names[TOP], "point": "start"})
}

/// The horizontal dimension from the hole's centre to the plate's top
/// right corner, its line at y 80 above the plate; its id, its value 50.
fn centre_to_corner(doc: &mut Document<MockKernel>, names: &[String]) -> Value {
    let above = on_top(doc, [75.0, 80.0]);
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "horizontal", "picks": [centre(names), corner(names)], "at": above}),
    );
    let id = added["annotation"].clone();
    assert!(near(value_now(doc, &id), 50.0));
    id
}

/// The lines of a group, each from its start to its end (sheet).
fn lines(group: &Value) -> Vec<([f64; 2], [f64; 2])> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i.get("line"))
        .map(|l| (point(&l[0]), point(&l[1])))
        .collect()
}

/// Whether a line of the group starts (or ends) at `at`: an extension
/// line from there.
fn has_line_from(group: &Value, at: [f64; 2]) -> bool {
    lines(group)
        .iter()
        .any(|(a, b)| same(*a, at) || same(*b, at))
}

/// The start of the extension line running up from the hole's centre
/// (sheet x of the centre), its end nearer the centre.
fn from_hole(doc: &Document<MockKernel>, id: &Value) -> [f64; 2] {
    let c = on_top(doc, HOLE_AT);
    let g = group(doc, id);
    let up: Vec<[f64; 2]> = lines(&g)
        .into_iter()
        .filter(|(a, b)| near(a[0], c[0]) && near(b[0], c[0]) && !near(a[1], b[1]))
        .map(|(a, b)| if a[1] <= b[1] { a } else { b })
        .collect();
    assert_eq!(up.len(), 1, "{g}");
    up[0]
}

#[test]
fn the_extension_line_gap_is_set_refused_outside_its_range_and_undone() {
    let (mut doc, names) = plate();
    assert!(drawing(&doc)["extension_gap"].is_null());
    let id = centre_to_corner(&mut doc, &names);
    let top_right = on_top(&doc, [100.0, 60.0]);
    let hole = on_top(&doc, HOLE_AT);
    // Unset: the corner's 1 mm off, the hole's 1 mm past the upper arm's
    // tip.
    assert!(
        has_line_from(&group(&doc, &id), [top_right[0], top_right[1] + 1.0]),
        "{}",
        group(&doc, &id)
    );
    let tip = HOLE_RADIUS + BEYOND;
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + tip + 1.0]));
    // 2 mm: both 1 mm further off, the value the same.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": 2.0}),
    );
    assert_eq!(drawing(&doc)["extension_gap"], 2.0);
    assert!(
        has_line_from(&group(&doc, &id), [top_right[0], top_right[1] + 2.0]),
        "{}",
        group(&doc, &id)
    );
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + tip + 2.0]));
    assert!(near(value_now(&doc, &id), 50.0));
    // Outside 0 to 10 mm: refused in words.
    for wrong in [json!(-1.0), json!(10.5)] {
        let why = refused(
            &mut doc,
            json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": wrong}),
        );
        assert!(why.contains("extension line's gap"), "{why}");
    }
    assert_eq!(drawing(&doc)["extension_gap"], 2.0);
    // Zero: from the corner itself.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": 0.0}),
    );
    assert!(has_line_from(&group(&doc, &id), top_right));
    // One undo step back to 2 mm; null back to 1 mm, left out.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawing(&doc)["extension_gap"], 2.0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": null}),
    );
    assert!(drawing(&doc)["extension_gap"].is_null());
    assert!(
        has_line_from(&group(&doc, &id), [top_right[0], top_right[1] + 1.0]),
        "{}",
        group(&doc, &id)
    );
}

#[test]
fn an_added_center_marks_top_offset_and_the_drawings_reach_move_the_start_further() {
    let (mut doc, names) = plate();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "center_marks": false}),
    );
    let id = centre_to_corner(&mut doc, &names);
    let hole = on_top(&doc, HOLE_AT);
    // No mark drawn: from the centre, the gap off.
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + 1.0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": 2.0}),
    );
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + 2.0]));
    // A Center Mark added on the hole: past its upper arm's tip.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "center_mark", "picks": [{"body": "F2.b0", "edge": names[HOLE_EDGE]}]}),
    );
    let mark = added["annotation"].clone();
    let tip = HOLE_RADIUS + BEYOND;
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + tip + 2.0]));
    // Its top 3 mm longer: 3 mm further.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": mark,
               "reach": {"top": 3}}),
    );
    assert!(same(
        from_hole(&doc, &id),
        [hole[0], hole[1] + tip + 3.0 + 2.0]
    ));
    // The drawing's Center Line Reach 1 mm: 1 mm more.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_reach": 1.0}),
    );
    assert!(same(
        from_hole(&doc, &id),
        [hole[0], hole[1] + tip + 3.0 + 1.0 + 2.0]
    ));
    assert!(near(value_now(&doc, &id), 50.0));
    // The mark deleted: from the centre again.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": mark}),
    );
    assert!(same(from_hole(&doc, &id), [hole[0], hole[1] + 2.0]));
    assert!(near(value_now(&doc, &id), 50.0));
}

#[test]
fn an_extension_line_across_the_arms_starts_the_gap_off_the_centre() {
    let (mut doc, names) = plate();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "extension_gap": 2.0}),
    );
    // Aligned from the hole's centre to the top right corner: along
    // (50, 30), its extension lines square to it, along no arm.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "aligned", "picks": [centre(&names), corner(&names)]}),
    );
    let id = added["annotation"].clone();
    assert!(near(value_now(&doc, &id), 50.0f64.hypot(30.0)));
    let hole = on_top(&doc, HOLE_AT);
    let n = [-30.0 / 50.0f64.hypot(30.0), 50.0 / 50.0f64.hypot(30.0)];
    let g = group(&doc, &id);
    assert!(
        has_line_from(&g, [hole[0] + 2.0 * n[0], hole[1] + 2.0 * n[1]])
            || has_line_from(&g, [hole[0] - 2.0 * n[0], hole[1] - 2.0 * n[1]]),
        "{g}"
    );
}
