// SPDX-License-Identifier: MIT
//! Edges a detail view's circle cuts (mitcad#4411, GitHub
//! mitcad/Mitcad#1522) on the mock kernel: a dimension to an edge the
//! circle cuts starts its extension line at the end the view draws, not at
//! the edge's end far outside the circle; where the circle cuts a drawn
//! edge is a point a click picks and a dimension measures to, found again
//! from the edge and the circle, so it follows a moved circle; an arc is
//! the piece the view draws (its extreme points too); an edge wholly
//! outside the circle is no pick there; a detail of a section cuts what
//! lies behind its plane.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The group an annotation draws on the sheet.
fn group(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

/// Whether a group has a line with an end at `at` (sheet): an extension
/// line starting there.
fn has_line_from(group: &Value, at: [f64; 2]) -> bool {
    group["items"].as_array().unwrap().iter().any(|i| {
        i.get("line")
            .is_some_and(|l| same(point(&l[0]), at) || same(point(&l[1]), at))
    })
}

fn pick_at(doc: &Document<MockKernel>, view: u64, at: [f64; 2], want: &str) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view, "at": at, "want": want}),
    )
}

/// A dimension added on a view, not broken.
fn added(
    doc: &mut Document<MockKernel>,
    view: u64,
    picks: Value,
    along: &str,
    at: [f64; 2],
) -> Value {
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view, "type": "linear",
               "along": along, "picks": picks, "at": at}),
    );
    let entry = annotation(doc, &added["annotation"]);
    assert_eq!(entry["broken"], false, "{entry}");
    entry
}

fn value(entry: &Value) -> f64 {
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

fn edge(names: &[String], i: usize) -> Value {
    json!({"body": "F2.b0", "edge": names[i]})
}

fn cut(names: &[String], i: usize, point: &str) -> Value {
    json!({"body": "F2.b0", "edge": names[i], "point": point})
}

/// A 40 x 30 x 20 block at the origin (F2.b0) and a smaller one beside it,
/// with seven edges of given curves: 0 the front's left upright side, 1
/// its right one, 2 the back's bottom edge, 3 the front's bottom edge, 4
/// its top edge, 5 a whole circle of radius 5 on the top, 6 an arc of
/// radius 8 about it (its half towards +y); a drawing with a front view at
/// 1:1 (the block's front 65..105 x 110..130 on the sheet) and the top
/// view above it.
fn block() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [50, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    doc.kernel().cuts_sections.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 7, "{names:?}");
    let curves = [
        line([0.0, 0.0, 0.0], [0.0, 0.0, 20.0]),
        line([40.0, 0.0, 0.0], [40.0, 0.0, 20.0]),
        line([0.0, 30.0, 0.0], [40.0, 30.0, 0.0]),
        line([0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        line([0.0, 0.0, 20.0], [40.0, 0.0, 20.0]),
        CurveGeometry::Circle {
            center: [20.0, 15.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            radius: 5.0,
            start: [25.0, 15.0, 20.0],
            end: [25.0, 15.0, 20.0],
        },
        CurveGeometry::Circle {
            center: [20.0, 15.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            radius: 8.0,
            start: [28.0, 15.0, 20.0],
            end: [12.0, 15.0, 20.0],
        },
    ];
    {
        let mut edge_curves = doc.kernel().edge_curves.borrow_mut();
        for (name, curve) in names.iter().zip(curves) {
            edge_curves.insert(name.clone(), curve);
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    (doc, names)
}

/// Where a point of the front view (the model's x and z) is on the sheet.
fn on_front(x: f64, z: f64) -> [f64; 2] {
    [65.0 + x, 110.0 + z]
}

/// A detail of the front view about the block's front's middle (x 20,
/// z 10) of radius 20.5, at [330, 60]: it cuts the front's uprights at
/// z 5.5 and 14.5 and leaves the block's corners out. With the function
/// putting a point of the front view (x, z) on the sheet in the detail.
fn front_detail(doc: &mut Document<MockKernel>) -> (u64, impl Fn(f64, f64) -> [f64; 2] + use<>) {
    let center = on_front(20.0, 10.0);
    let detail = command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": center, "radius": 20.5, "at": [330, 60]}),
    )["view"]
        .as_u64()
        .unwrap();
    let scale = view(doc, detail)["scale"].as_f64().unwrap();
    let in_detail = move |x: f64, z: f64| {
        let p = on_front(x, z);
        [
            330.0 + scale * (p[0] - center[0]),
            60.0 + scale * (p[1] - center[1]),
        ]
    };
    (detail, in_detail)
}

/// The reporter's case: a horizontal dimension below the detail between
/// two long upright edges the circle cuts has its extension lines start
/// 1 mm below where the view draws the edges end, not below the edges'
/// ends far outside the circle.
#[test]
fn a_dimension_to_edges_a_detail_cuts_starts_at_the_ends_it_draws() {
    let (mut doc, names) = block();
    let (detail, in_detail) = front_detail(&mut doc);
    let below = in_detail(20.0, -15.0);
    let entry = added(
        &mut doc,
        detail,
        json!([edge(&names, 0), edge(&names, 1)]),
        "horizontal",
        below,
    );
    assert!(near(value(&entry), 40.0), "{entry}");
    let drawn = group(&doc, &entry["id"]);
    for x in [0.0, 40.0] {
        let end = in_detail(x, 5.5);
        assert!(
            has_line_from(&drawn, [end[0], end[1] - 1.0]),
            "x {x}: {drawn}"
        );
        // Not from the edge's own end, outside the circle.
        let outside = in_detail(x, 0.0);
        assert!(
            !has_line_from(&drawn, [outside[0], outside[1] - 1.0]),
            "x {x}: {drawn}"
        );
    }
    // Above the detail: from where the view draws their upper ends.
    let above = in_detail(20.0, 35.0);
    let entry = added(
        &mut doc,
        detail,
        json!([edge(&names, 0), edge(&names, 1)]),
        "horizontal",
        above,
    );
    let drawn = group(&doc, &entry["id"]);
    for x in [0.0, 40.0] {
        let end = in_detail(x, 14.5);
        assert!(
            has_line_from(&drawn, [end[0], end[1] + 1.0]),
            "x {x}: {drawn}"
        );
    }
}

/// Where the circle cuts a drawn edge is a point: a click near it picks it
/// (the edge with `detail_start` or `detail_end`), the sheet's corners show
/// it, a dimension measures to it, and it follows the circle when the
/// circle moves or changes its radius.
#[test]
fn where_a_detail_cuts_an_edge_is_a_point_that_follows_the_circle() {
    let (mut doc, names) = block();
    let (detail, in_detail) = front_detail(&mut doc);
    // A click beside the lower cut of the left upright: that point, where
    // the edge enters the circle from its start.
    let lower = in_detail(0.0, 5.5);
    let picked = pick_at(&doc, detail, [lower[0] + 0.3, lower[1] - 0.3], "point");
    assert_eq!(picked["pick"]["edge"], names[0].as_str(), "{picked}");
    assert_eq!(picked["pick"]["point"], "detail_start", "{picked}");
    assert_eq!(picked["seen"], "point", "{picked}");
    let upper = in_detail(0.0, 14.5);
    let picked = pick_at(&doc, detail, [upper[0] + 0.3, upper[1] + 0.3], "point");
    assert_eq!(picked["pick"]["edge"], names[0].as_str(), "{picked}");
    assert_eq!(picked["pick"]["point"], "detail_end", "{picked}");
    // The sheet's corners show them, as the ends of other edges.
    let corners = query(&doc, json!({"query": "drawing_corners", "drawing": "D1"}));
    let points: Vec<[f64; 2]> = corners["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["view"] == detail)
        .map(|v| v["points"].as_array().unwrap().iter().map(point).collect())
        .unwrap_or_default();
    for at in [lower, upper, in_detail(40.0, 5.5), in_detail(40.0, 14.5)] {
        assert!(points.iter().any(|p| same(*p, at)), "{at:?}: {corners}");
    }
    // A dimension between the two cuts of the left upright: 9; from the
    // lower cut to the bottom edge: 5.5.
    let between = added(
        &mut doc,
        detail,
        json!([cut(&names, 0, "detail_start"), cut(&names, 0, "detail_end")]),
        "vertical",
        in_detail(-25.0, 10.0),
    );
    assert!(near(value(&between), 9.0), "{between}");
    let to_bottom = added(
        &mut doc,
        detail,
        json!([cut(&names, 0, "detail_start"), edge(&names, 3)]),
        "vertical",
        in_detail(-30.0, 5.0),
    );
    assert!(near(value(&to_bottom), 5.5), "{to_bottom}");
    // The circle moved up 2 mm: the cuts with it.
    let center = on_front(20.0, 12.0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "center": center}),
    );
    let moved = annotation(&doc, &between["id"]);
    assert_eq!(moved["broken"], false, "{moved}");
    assert!(near(value(&moved), 9.0), "{moved}");
    let moved = annotation(&doc, &to_bottom["id"]);
    assert_eq!(moved["broken"], false, "{moved}");
    assert!(near(value(&moved), 7.5), "{moved}");
    // A larger circle cuts the upright farther apart: half its chord at x 0
    // is now the root of 21.5² - 20².
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "radius": 21.5}),
    );
    let grown = annotation(&doc, &between["id"]);
    let half = (21.5f64 * 21.5 - 400.0).sqrt();
    assert!(near(value(&grown), 2.0 * half), "{grown}");
    // A circle grown past the upright's ends: no cut there any more, so
    // the dimension measures to the ends, not broken.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "radius": 30}),
    );
    let grown = annotation(&doc, &between["id"]);
    assert_eq!(grown["broken"], false, "{grown}");
    assert!(near(value(&grown), 20.0), "{grown}");
    // Shrunk so that the upright lies wholly outside: broken, as no piece
    // of it is seen.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "radius": 5}),
    );
    let gone = annotation(&doc, &between["id"]);
    assert_eq!(gone["broken"], true, "{gone}");
}

/// The Dimension tool's Auto on one straight edge the circle cuts: the
/// length of the piece the view draws, between the points where the
/// circle cuts it, its extension lines from there; an edge wholly inside
/// the circle keeps its whole length between its ends.
#[test]
fn one_edge_a_detail_cuts_measures_the_piece_it_draws() {
    let (mut doc, names) = block();
    let (detail, in_detail) = front_detail(&mut doc);
    let auto = |doc: &mut Document<MockKernel>| {
        let added = command(
            doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": detail,
                   "type": "dimension", "picks": [edge(&names, 0)],
                   "at": in_detail(-25.0, 10.0)}),
        );
        let entry = annotation(doc, &added["annotation"]);
        assert_eq!(entry["broken"], false, "{entry}");
        entry
    };
    let entry = auto(&mut doc);
    assert!(near(value(&entry), 9.0), "{entry}");
    let points: Vec<&Value> = entry["picks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["point"])
        .collect();
    assert_eq!(
        points,
        [&json!("detail_start"), &json!("detail_end")],
        "{entry}"
    );
    let drawn = group(&doc, &entry["id"]);
    for z in [5.5, 14.5] {
        let end = in_detail(0.0, z);
        assert!(
            has_line_from(&drawn, [end[0] - 1.0, end[1]]),
            "z {z}: {drawn}"
        );
    }
    // A circle round the whole block: the upright's whole length, from
    // its start to its end.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail, "radius": 30}),
    );
    let entry = auto(&mut doc);
    assert!(near(value(&entry), 20.0), "{entry}");
    let points: Vec<&Value> = entry["picks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["point"])
        .collect();
    assert_eq!(points, [&json!("start"), &json!("end")], "{entry}");
}

/// The cut points are of an edge alone, and only on a detail.
#[test]
fn a_cut_point_is_an_edges_on_a_detail_only() {
    let (mut doc, names) = block();
    // On the front view, which has no circle.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "vertical",
               "picks": [cut(&names, 0, "detail_start"), cut(&names, 0, "detail_end")]}),
    );
    assert!(error.contains("detail view's circle"), "{error}");
    // With a face.
    let (detail, _) = front_detail(&mut doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": detail, "type": "linear",
               "picks": [{"body": "F2.b0", "face": format!("F2:end({R})"), "point": "detail_start"},
                         cut(&names, 0, "detail_end")]}),
    );
    assert!(error.contains("by the edge alone"), "{error}");
}

/// A detail of the top view at the arc's top, radius 4: the arc is the
/// piece the view draws, so its extreme points along x are where the
/// circle cuts it; the cut points measure the same; an edge wholly outside
/// the circle is no pick there.
#[test]
fn an_arc_a_detail_cuts_is_the_piece_it_draws() {
    let (mut doc, names) = block();
    let top = point(&view(&doc, 2)["place"]);
    let on_top = |x: f64, y: f64| [top[0] + x, top[1] + y];
    let center = on_top(20.0, 23.0);
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 2,
               "center": center, "radius": 4, "at": [330, 220]}),
    )["view"]
        .as_u64()
        .unwrap();
    let scale = view(&doc, detail)["scale"].as_f64().unwrap();
    let in_detail = |x: f64, y: f64| {
        let p = on_top(x, y);
        [
            330.0 + scale * (p[0] - center[0]),
            220.0 + scale * (p[1] - center[1]),
        ]
    };
    // The circles cross at y 22, x 20 ± √15: the arc (from +x over +y to
    // -x) enters the detail at x 20 + √15 and leaves it at 20 - √15.
    let width = 2.0 * 15f64.sqrt();
    let extremes = json!([
        {"body": "F2.b0", "edge": names[6], "extreme": [1, 0, 0]},
        {"body": "F2.b0", "edge": names[6], "extreme": [-1, 0, 0]},
    ]);
    let entry = added(
        &mut doc,
        detail,
        extremes,
        "horizontal",
        in_detail(20.0, 28.0),
    );
    assert!(near(value(&entry), width), "{entry}");
    let entry = added(
        &mut doc,
        detail,
        json!([cut(&names, 6, "detail_start"), cut(&names, 6, "detail_end")]),
        "horizontal",
        in_detail(20.0, 29.0),
    );
    assert!(near(value(&entry), width), "{entry}");
    // The front's bottom edge lies wholly outside the circle.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": detail, "type": "linear",
               "along": "vertical", "picks": [edge(&names, 3), cut(&names, 6, "detail_start")]}),
    );
    assert!(error.contains("outside the detail's circle"), "{error}");
}

/// A detail of a section: what lies in front of the section's plane is
/// still no pick, and the circle cuts what lies behind it.
#[test]
fn a_detail_of_a_section_cuts_what_lies_behind_its_plane() {
    let (mut doc, names) = block();
    // A section at x 20 of the front view, looking along +x: its x the
    // model's -y, its y the model's z; the block's front (y 0) at its
    // right.
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[85, 105], [85, 135]], "at": [300, 120]}),
    )["view"]
        .as_u64()
        .unwrap();
    let shown = view(&doc, section);
    let [lo, hi] = [point(&shown["box"][0]), point(&shown["box"][1])];
    // About 6 mm left of the front's right upright, at its middle, radius
    // 7.5: it cuts the upright at z 5.5 and 14.5.
    let center = [hi[0] - 6.0, lo[1] + 10.0];
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": section,
               "center": center, "radius": 7.5, "at": [330, 220]}),
    )["view"]
        .as_u64()
        .unwrap();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": detail, "type": "linear",
               "along": "vertical", "picks": [edge(&names, 0), edge(&names, 1)]}),
    );
    assert!(error.contains("in front of the section's plane"), "{error}");
    let scale = view(&doc, detail)["scale"].as_f64().unwrap();
    let entry = added(
        &mut doc,
        detail,
        json!([cut(&names, 1, "detail_start"), cut(&names, 1, "detail_end")]),
        "vertical",
        [330.0 + scale * 12.0, 220.0],
    );
    assert!(near(value(&entry), 9.0), "{entry}");
}
