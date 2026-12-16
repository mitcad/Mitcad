// SPDX-License-Identifier: MIT
//! A line drawn in a view whose ends lie on a hole's axis, and dimensions to
//! a drawn line and its ends (mitcad#5003), on the mock kernel: a block
//! whose sides are round faces about one axis (a bore seen from the side in
//! a front view at 1:1, as mitcad#4289's tests build it).
//!
//! A drawn item's snap on the bore's axis, away from every point of the
//! model, picks that point by its distance along the axis (`along`); a line
//! between two such points keeps them as its references, is saved with
//! them, and follows the axis when the block gets longer and the bore moves
//! sideways. A dimension's clicks pick the line's ends (`line_end`) and a
//! linear dimension measures between them and from the whole line; both
//! follow the line, and are broken in words when the line is deleted. A
//! point along an axis is no pick of an annotation.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The bore whose axis the line lies on.
const BORE: &str = "F2:side(c3[c2,c4])";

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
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

/// The line the drawn line `id` draws, on the sheet.
fn drawn_line(doc: &Document<MockKernel>, id: &Value) -> ([f64; 2], [f64; 2]) {
    let group = sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"));
    let line = group["items"][0]["line"].clone();
    (point(&line[0]), point(&line[1]))
}

/// Its value now, not broken.
fn value_now(doc: &Document<MockKernel>, id: &Value) -> f64 {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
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

/// The block's three sides as round faces about the axis at `x`, y 15
/// along z: a step of radius 5 and a bore of radius 4 from z 0 to 4, and
/// the bore [`BORE`] of radius 3 from z 2 to `top`.
fn round_sides(doc: &Document<MockKernel>, x: f64, top: f64) {
    let names = edge_names(doc);
    let half = |z: f64, radius: f64| CurveGeometry::Circle {
        center: [x, 15.0, z],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: [x + radius, 15.0, z],
        end: [x - radius, 15.0, z],
    };
    for (side, radius, low, high) in [
        ("F2:side(c1[c4,c2])", 5.0, 0.0, 4.0),
        ("F2:side(c2[c1,c3])", 4.0, 0.0, 4.0),
        (BORE, 3.0, 2.0, top),
    ] {
        let find = |with: &str| {
            names
                .iter()
                .find(|n| n.contains(side) && n.contains(with))
                .cloned()
                .unwrap_or_else(|| panic!("no edge of {side} and {with}: {names:?}"))
        };
        let (upper, lower) = (find(":end("), find(":start("));
        {
            let mut curves = doc.kernel().edge_curves.borrow_mut();
            curves.insert(lower, half(low, radius));
            curves.insert(upper, half(high, radius));
        }
        doc.kernel().surfaces.borrow_mut().insert(
            side.to_owned(),
            SurfaceGeometry::Cylinder {
                origin: [x, 15.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius,
            },
        );
    }
}

/// A 40 x 30 x 60 block (F2.b0) with its round sides about x 20 (the bore
/// from z 2 to 60), seen from the front at 1:1 on A3 with hidden lines.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 60}, "operation": "new_body"}},
        ]),
    );
    round_sides(&doc, 20.0, 60.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    doc
}

/// Where the front view puts the model's (x, z) on the sheet: its place
/// plus the point (1:1).
fn on_front(doc: &Document<MockKernel>, x: f64, z: f64) -> [f64; 2] {
    let place = point(&sheet(doc)["views"][0]["place"]);
    [place[0] + x, place[1] + z]
}

/// What a drawn line's click at a sheet point snaps to.
fn snap(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at, "want": "snap",
               "quadrants": true}),
    )
}

/// What a click of an annotation `type` (none: the Dimension tool's Auto)
/// picks at a sheet point.
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": at});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// A line on the bore's axis from z 20 to z 40, each end snapped onto the
/// axis beside it: the line's id and the two snaps.
fn axis_line(doc: &mut Document<MockKernel>) -> (Value, Value, Value) {
    let low = on_front(doc, 20.0, 20.0);
    let high = on_front(doc, 20.0, 40.0);
    let first = snap(doc, [low[0] + 0.4, low[1]]);
    let second = snap(doc, [high[0] - 0.4, high[1]]);
    for (answer, at) in [(&first, low), (&second, high)] {
        assert_eq!(answer["pick"]["face"], BORE, "{answer}");
        assert!(answer["pick"]["along"].is_f64(), "{answer}");
        assert!(answer["pick"].get("point").is_none(), "{answer}");
        assert!(same(point(&answer["at"]), at), "{answer}");
        assert_eq!(answer["center_line"], true, "{answer}");
    }
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [first["at"], second["at"]], "refs": [first["pick"], second["pick"]],
               "pattern": "chain"}),
    );
    let line = added["annotation"].clone();
    let entry = annotation(doc, &line);
    assert_eq!(entry["from_ref"], first["pick"], "{entry}");
    assert_eq!(entry["to_ref"], second["pick"], "{entry}");
    assert_eq!(entry["broken"], false, "{entry}");
    (line, first, second)
}

/// The block 80 long and its round sides moved to x 25: a change of the
/// model, so the view takes its geometry afresh.
fn longer_and_moved(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 80}, "operation": "new_body"}}),
    );
    round_sides(doc, 25.0, 80.0);
}

#[test]
fn a_line_on_a_holes_axis_follows_the_hole() {
    let mut doc = block();
    let (line, _, _) = axis_line(&mut doc);
    let (from, to) = drawn_line(&doc, &line);
    assert!(same(from, on_front(&doc, 20.0, 20.0)), "{from:?}");
    assert!(same(to, on_front(&doc, 20.0, 40.0)), "{to:?}");
    // Kept by a save.
    let saved = doc.to_json();
    assert!(saved.contains("\"along\""), "the references were not saved");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The block longer and the bore moved sideways: the line's ends stay
    // on its axis, as far along it from its start as before.
    longer_and_moved(&mut doc);
    let entry = annotation(&doc, &line);
    assert_eq!(entry["broken"], false, "{entry}");
    let (from, to) = drawn_line(&doc, &line);
    assert!(same(from, on_front(&doc, 25.0, 20.0)), "{from:?}");
    assert!(same(to, on_front(&doc, 25.0, 40.0)), "{to:?}");
}

#[test]
fn a_point_along_an_axis_is_checked_and_is_no_annotations_pick() {
    let mut doc = block();
    let (_, first, second) = axis_line(&mut doc);
    // Not where its end is: refused in words.
    let away = on_front(&doc, 30.0, 30.0);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [away, [away[0] + 10.0, away[1]]], "refs": [first["pick"], null]}),
    );
    assert!(error.contains("not at the point it refers to"), "{error}");
    // Along an edge's end: no centre line.
    let mut wrong = first["pick"].clone();
    wrong["point"] = json!("center");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [first["at"], [away[0] + 10.0, away[1]]], "refs": [wrong, null]}),
    );
    assert!(error.contains("picked by the line alone"), "{error}");
    // An annotation's pick: refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "vertical", "picks": [first["pick"], second["pick"]]}),
    );
    assert!(error.contains("along a center line"), "{error}");
}

#[test]
fn dimensions_to_a_drawn_line_and_its_ends_follow_it() {
    let mut doc = block();
    let (line, _, _) = axis_line(&mut doc);
    let low = on_front(&doc, 20.0, 20.0);
    let high = on_front(&doc, 20.0, 40.0);
    // A linear dimension's click by an end picks that end of the line.
    let end = pick_at(&doc, [low[0] + 0.3, low[1] - 0.3], Some("linear"));
    assert_eq!(end["seen"], "point", "{end}");
    assert_eq!(end["drawn_line"], "line_end", "{end}");
    assert_eq!(end["pick"]["drawn"]["kind"], "view_line", "{end}");
    assert_eq!(end["pick"]["drawn"]["line"], line, "{end}");
    assert_eq!(end["pick"]["point"], "start", "{end}");
    assert!(same(point(&end["at"]), low), "{end}");
    // The Auto's too; an angle's, which takes lines, does not.
    let auto = pick_at(&doc, [high[0] + 0.3, high[1] + 0.3], None);
    assert_eq!(auto["pick"]["point"], "end", "{auto}");
    let angle = pick_at(&doc, [high[0] + 0.3, high[1] + 0.3], Some("angle"));
    assert_ne!(angle["drawn_line"], "line_end", "{angle}");

    // Between its two ends, by clicks.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "vertical",
               "picks": [[low[0] + 0.3, low[1] - 0.3], [high[0] + 0.3, high[1] + 0.3]],
               "at": [low[0] + 30.0, (low[1] + high[1]) / 2.0]}),
    );
    let between = added["annotation"].clone();
    assert!((value_now(&doc, &between) - 20.0).abs() < 1e-6);
    let entry = annotation(&doc, &between);
    for pick in entry["picks"].as_array().unwrap() {
        assert_eq!(pick["drawn"]["kind"], "view_line", "{entry}");
    }
    // Aligned, between its ends given as picks.
    let whole =
        json!({"body": "F2.b0", "face": BORE, "drawn": {"kind": "view_line", "line": line}});
    let end_pick = |end: &str| {
        json!({"body": "F2.b0", "face": BORE, "point": end,
               "drawn": {"kind": "view_line", "line": line}})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "along": "aligned", "picks": [end_pick("start"), end_pick("end")]}),
    );
    let aligned = added["annotation"].clone();
    assert!((value_now(&doc, &aligned) - 20.0).abs() < 1e-6);
    // The line alone, Auto: its length.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "dimension",
               "picks": [whole]}),
    );
    let length = added["annotation"].clone();
    assert_eq!(annotation(&doc, &length)["type"], "linear");
    assert!((value_now(&doc, &length) - 20.0).abs() < 1e-6);

    // The model changed: they follow the line, which follows the axis.
    longer_and_moved(&mut doc);
    assert!((value_now(&doc, &between) - 20.0).abs() < 1e-6);
    assert!((value_now(&doc, &length) - 20.0).abs() < 1e-6);
    assert!((value_now(&doc, &aligned) - 20.0).abs() < 1e-6);
    let (from, _) = drawn_line(&doc, &line);
    assert!(same(from, on_front(&doc, 25.0, 20.0)), "{from:?}");

    // The line deleted: broken, in words.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": line}),
    );
    let entry = annotation(&doc, &between);
    assert_eq!(entry["broken"], true, "{entry}");
    let error = entry["error"].as_str().unwrap_or_default();
    assert!(error.contains("line drawn in the view is gone"), "{entry}");
    assert!(!error.contains("F2") && !error.contains("E{"), "{error}");
}
