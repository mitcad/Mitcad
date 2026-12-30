// SPDX-License-Identifier: MIT
//! Dimensions of a Circle or an Arc drawn in a view (mitcad#6705, GitHub
//! mitcad/Mitcad#1929), on the mock kernel: a flange with six holes on a
//! 60 mm circle about a central hole, seen from the top, and a circle drawn
//! in the view from the central hole's centre to one hole's centre.
//!
//! Auto, Radius and Diameter pick the circle and its text After makes it
//! `Ø60 PCD`; it follows the pattern's radius, is saved, copied with its
//! sheet onto the copy's own circle and exported, and is broken in words
//! when the circle is deleted or refers to nothing any more. An arc's
//! radius, the centres of drawn circles and their tangent points are
//! dimensioned too; what refers to nothing is not offered, and other kinds
//! refuse it with the reason.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The flange's centre, and its holes' radius.
const CENTER: [f64; 2] = [50.0, 50.0];
const HOLE: f64 = 4.0;

/// The block's front edge and the central hole's rim among its edges; the
/// six holes' are 0 to 5.
const FRONT: usize = 6;
const MIDDLE: usize = 7;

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

/// The sheet `index` as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": index}),
    )["sheets"][index]
        .clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc, 0)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A dimension's value now, not broken.
fn value_now(doc: &Document<MockKernel>, id: &Value) -> f64 {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("no value: {entry}"))
}

/// Why an annotation is broken.
fn broken(doc: &Document<MockKernel>, id: &Value) -> String {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], true, "{entry}");
    entry["error"].as_str().unwrap_or_default().to_owned()
}

/// A point at an angle (degrees) and a distance from the flange's centre.
fn polar(degrees: f64, radius: f64) -> [f64; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [CENTER[0] + radius * c, CENTER[1] + radius * s]
}

/// A whole circle on the block's top.
fn rim(center: [f64; 2], radius: f64) -> CurveGeometry {
    let start = [center[0] + radius, center[1], 20.0];
    CurveGeometry::Circle {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        radius,
        start,
        end: start,
    }
}

fn place(doc: &Document<MockKernel>, name: &str, curve: CurveGeometry) {
    doc.kernel()
        .edge_curves
        .borrow_mut()
        .insert(name.to_owned(), curve);
}

/// The six holes on a circle of `radius` about the flange's centre, from 0
/// degrees every 60.
fn place_holes(doc: &Document<MockKernel>, names: &[String], radius: f64) {
    for (k, name) in names.iter().take(6).enumerate() {
        place(doc, name, rim(polar(60.0 * k as f64, radius), HOLE));
    }
}

/// The block's front edge along x at `y`.
fn place_front(doc: &Document<MockKernel>, names: &[String], y: f64) {
    place(
        doc,
        &names[FRONT],
        CurveGeometry::Line {
            start: [0.0, y, 20.0],
            end: [100.0, y, 20.0],
        },
    );
}

/// A 100 x 100 x 20 block (F2.b0) whose top has six holes of radius 4 on a
/// circle of 60 about a central hole of radius 5 at (50, 50); a drawing
/// whose view 1 looks at the top at 1:1. With the edges' names.
fn flange() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 100},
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
    assert!(names.len() > MIDDLE, "{names:?}");
    place_holes(&doc, &names, 30.0);
    place(&doc, &names[MIDDLE], rim(CENTER, 5.0));
    place_front(&doc, &names, 0.0);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    (doc, names)
}

/// Where a point of the block's top is on the sheet.
fn on_top(doc: &Document<MockKernel>, at: [f64; 2]) -> [f64; 2] {
    let place = point(&sheet(doc, 0)["views"][0]["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

/// The centre of an edge's circle as a point's reference.
fn centre(name: &str) -> Value {
    json!({"body": "F2.b0", "edge": name, "point": "center"})
}

/// An arc drawn in the view through points of the top (its centre, start
/// and end; a circle's end its start) with their references: its id.
fn drawn(doc: &mut Document<MockKernel>, points: [[f64; 2]; 3], refs: [Value; 3]) -> Value {
    let points = points.map(|p| on_top(doc, p));
    let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                           "type": "arc", "points": points});
    if refs.iter().any(|r| !r.is_null()) {
        asked["refs"] = json!(refs);
    }
    command(doc, asked)["annotation"].clone()
}

/// The pitch circle: from the central hole's centre to the centre of the
/// hole at 0 degrees, as the Circle tool draws it.
fn pitch_circle(doc: &mut Document<MockKernel>, names: &[String]) -> Value {
    let (c, h) = (centre(&names[MIDDLE]), centre(&names[0]));
    let on = polar(0.0, 30.0);
    drawn(doc, [CENTER, on, on], [c, h.clone(), h])
}

/// The drawn circle or arc `id` as a dimension's pick.
fn whole(names: &[String], id: &Value) -> Value {
    json!({"body": "F2.b0", "edge": names[MIDDLE], "drawn": {"kind": "view_arc", "arc": id}})
}

/// What a click at a point of the top picks for an annotation `type` (none:
/// the Dimension tool's Auto).
fn pick_at(doc: &Document<MockKernel>, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                           "at": on_top(doc, at)});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

/// A dimension of clicks on the top, placed at a point of it: its id.
fn added(
    doc: &mut Document<MockKernel>,
    kind: &str,
    along: Option<&str>,
    clicks: &[[f64; 2]],
    placed: [f64; 2],
) -> Value {
    let picks: Vec<[f64; 2]> = clicks.iter().map(|c| on_top(doc, *c)).collect();
    let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                           "type": kind, "picks": picks, "at": on_top(doc, placed)});
    if let Some(along) = along {
        asked["along"] = json!(along);
    }
    command(doc, asked)["annotation"].clone()
}

/// Its text After made `PCD`.
fn pcd(doc: &mut Document<MockKernel>, id: &Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "format": {"after": "PCD"}}),
    );
}

#[test]
fn a_pitch_circles_diameter_follows_the_holes() {
    let (mut doc, names) = flange();
    let circle = pitch_circle(&mut doc, &names);
    // Between two holes, no model edge within reach: the drawn circle, for
    // Auto, for the types that measure it and for a linear dimension.
    let on_circle = polar(30.0, 30.0);
    for kind in [None, Some("diameter"), Some("radius"), Some("linear")] {
        let hovered = pick_at(&doc, on_circle, kind);
        assert_eq!(hovered["seen"], "circle", "{kind:?}: {hovered}");
        assert_eq!(hovered["drawn_line"], "circle", "{kind:?}: {hovered}");
        assert_eq!(hovered["pick"], whole(&names, &circle), "{hovered}");
        assert!(hovered.get("feature").is_none(), "{hovered}");
        let mark = &hovered["items"][0];
        assert_eq!(mark["pen"], "thin", "{hovered}");
        assert!(near(mark["circle"]["radius"].as_f64().unwrap(), 30.0));
    }
    assert_eq!(pick_at(&doc, on_circle, None)["alone"], true);
    // A center mark, an angle and a note take none.
    for kind in ["center_mark", "angle", "note"] {
        let none = pick_at(&doc, on_circle, Some(kind));
        assert!(none["pick"].is_null(), "{kind}: {none}");
    }

    // Auto and Diameter: 60, no suffix of its own; Radius 30.
    let auto = added(&mut doc, "dimension", None, &[on_circle], [95.0, 95.0]);
    assert_eq!(annotation(&doc, &auto)["type"], "diameter");
    assert_eq!(annotation(&doc, &auto)["label"], "Ø60");
    let diameter = added(&mut doc, "diameter", None, &[on_circle], [5.0, 95.0]);
    assert_eq!(annotation(&doc, &diameter)["label"], "Ø60");
    pcd(&mut doc, &diameter);
    assert_eq!(annotation(&doc, &diameter)["label"], "Ø60 PCD");
    let radius = added(&mut doc, "radius", None, &[on_circle], [95.0, 5.0]);
    assert!(near(value_now(&doc, &radius), 30.0));

    // The holes moved out onto a circle of 80.
    place_holes(&doc, &names, 40.0);
    assert!(near(value_now(&doc, &auto), 80.0));
    assert!(near(value_now(&doc, &radius), 40.0));
    assert_eq!(annotation(&doc, &diameter)["label"], "Ø80 PCD");

    // Saved and read back: the same.
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    kernel
        .edge_curves
        .borrow_mut()
        .clone_from(&doc.kernel().edge_curves.borrow());
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    let reopened = annotation(&loaded, &diameter);
    assert_eq!(reopened["broken"], false, "{reopened}");
    assert_eq!(reopened["label"], "Ø80 PCD", "{reopened}");
    assert_eq!(reopened["picks"], annotation(&doc, &diameter)["picks"]);

    // A copy of the sheet: its dimensions are of its own circle.
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    let of_copy = |doc: &Document<MockKernel>, kind: &str| {
        sheet(doc, 1)["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["type"] == kind)
            .cloned()
            .collect::<Vec<Value>>()
    };
    let own = of_copy(&doc, "arc")[0]["id"].clone();
    assert_ne!(own, circle);
    let copied = of_copy(&doc, "diameter");
    assert_eq!(copied.len(), 2, "{copied:?}");
    for entry in &copied {
        assert_eq!(entry["broken"], false, "{entry}");
        assert_eq!(entry["picks"][0]["drawn"]["arc"], own, "{entry}");
    }
    assert!(copied.iter().any(|a| a["label"] == "Ø80 PCD"));

    // The circle deleted: its dimensions broken in words; the copy's stay.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": circle}),
    );
    for id in [&auto, &diameter, &radius] {
        let why = broken(&doc, id);
        assert!(
            why.contains("the circle or arc drawn in the view is gone"),
            "{why}"
        );
    }
    assert!(
        of_copy(&doc, "diameter")
            .iter()
            .all(|a| a["broken"] == false)
    );
}

#[test]
fn an_arc_about_a_hole_takes_a_radius_that_follows_the_hole() {
    let (mut doc, names) = flange();
    // About the hole at 0 degrees from the flange's centre round to below
    // the hole.
    let hole = polar(0.0, 30.0);
    let arc = drawn(
        &mut doc,
        [hole, CENTER, [hole[0], hole[1] - 30.0]],
        [centre(&names[0]), centre(&names[MIDDLE]), Value::Null],
    );
    let (s, c) = 210f64.to_radians().sin_cos();
    let on_arc = [hole[0] + 30.0 * c, hole[1] + 30.0 * s];
    let hovered = pick_at(&doc, on_arc, None);
    assert_eq!(hovered["drawn_line"], "arc", "{hovered}");
    assert_eq!(hovered["pick"]["drawn"]["arc"], arc, "{hovered}");
    assert_eq!(hovered["pick"]["edge"], names[0].as_str(), "{hovered}");
    let auto = added(&mut doc, "dimension", None, &[on_arc], [60.0, 10.0]);
    assert_eq!(annotation(&doc, &auto)["type"], "radius");
    let radius = added(&mut doc, "radius", None, &[on_arc], [55.0, 10.0]);
    for id in [&auto, &radius] {
        assert!(near(value_now(&doc, id), 30.0));
        assert_eq!(annotation(&doc, id)["label"], "R30");
    }
    // The hole moved out: the arc's centre with it.
    place_holes(&doc, &names, 40.0);
    for id in [&auto, &radius] {
        assert!(near(value_now(&doc, id), 40.0));
    }
}

#[test]
fn a_drawn_circles_centre_is_dimensioned_to_edges_and_centres() {
    let (mut doc, names) = flange();
    let circle = pitch_circle(&mut doc, &names);
    let (on_circle, on_front) = (polar(30.0, 30.0), [70.0, 0.5]);
    // Its rim and the front edge: from its centre, square to the edge.
    let linear = added(
        &mut doc,
        "linear",
        Some("vertical"),
        &[on_circle, on_front],
        [110.0, 25.0],
    );
    let entry = annotation(&doc, &linear);
    assert_eq!(entry["picks"][0], whole(&names, &circle), "{entry}");
    assert!(near(value_now(&doc, &linear), 50.0));
    // Auto on the two is a linear dimension too.
    let auto = added(
        &mut doc,
        "dimension",
        None,
        &[on_circle, on_front],
        [110.0, 25.0],
    );
    assert_eq!(annotation(&doc, &auto)["type"], "linear");
    assert!(near(value_now(&doc, &auto), 50.0));

    // A circle whose centre lies on no point of the model: from (20, 70)
    // through the centre of the hole at 180 degrees.
    let at = [20.0, 70.0];
    let on = polar(180.0, 30.0);
    let hole = centre(&names[3]);
    let other = drawn(&mut doc, [at, on, on], [Value::Null, hole.clone(), hole]);
    let beside = [at[0] + 0.3, at[1] + 0.2];
    for kind in [None, Some("linear"), Some("ordinate")] {
        let hovered = pick_at(&doc, beside, kind);
        assert_eq!(hovered["seen"], "point", "{kind:?}: {hovered}");
        assert_eq!(hovered["drawn_line"], "circle_center", "{hovered}");
        assert_eq!(hovered["pick"]["point"], "center", "{hovered}");
        assert_eq!(hovered["pick"]["drawn"]["arc"], other, "{hovered}");
    }
    // A point alone measures nothing.
    assert_eq!(pick_at(&doc, beside, None)["alone"], false);
    // To the other drawn circle's centre.
    let between = added(
        &mut doc,
        "linear",
        Some("horizontal"),
        &[on_circle, beside],
        [35.0, 110.0],
    );
    assert!(near(value_now(&doc, &between), 30.0));
    // An ordinate to a hole's centre, by the hole's rim: no centre mark is
    // drawn at the centre itself, and it lies on the pitch circle, which a
    // click there picks.
    let (s, c) = 60f64.to_radians().sin_cos();
    let hole = polar(0.0, 30.0);
    let on_rim = [hole[0] + HOLE * c, hole[1] + HOLE * s];
    let ordinate = added(
        &mut doc,
        "ordinate",
        Some("horizontal"),
        &[beside, on_rim],
        [80.0, 110.0],
    );
    let entry = annotation(&doc, &ordinate);
    let to = &entry["picks"][1];
    assert_eq!(to["edge"], names[0].as_str(), "{entry}");
    assert_eq!(to["point"], "center", "{entry}");
    assert!(to["drawn"].is_null(), "{entry}");
    assert!(near(value_now(&doc, &ordinate), 60.0));

    // The central hole and the front edge moved: both followed.
    place(&doc, &names[MIDDLE], rim([50.0, 60.0], 5.0));
    assert!(near(value_now(&doc, &linear), 60.0));
    place_front(&doc, &names, 5.0);
    assert!(near(value_now(&doc, &linear), 55.0));
    assert!(near(value_now(&doc, &auto), 55.0));
}

#[test]
fn tangent_near_and_far_take_a_drawn_circle() {
    let (mut doc, names) = flange();
    let circle = pitch_circle(&mut doc, &names);
    let edge = pick_at(&doc, [70.0, 0.5], None);
    assert_eq!(edge["pick"]["edge"], names[FRONT].as_str(), "{edge}");
    let ends = [on_top(&doc, [0.0, 0.0]), on_top(&doc, [100.0, 0.0])];
    let placed = on_top(&doc, [110.0, 10.0]);
    let mut made = Vec::new();
    for (side, value) in [("near", 20.0), ("far", 80.0)] {
        // The round clicked second, as the right-click menu and the Types
        // Tangent Near and Tangent Far ask it.
        let picked = query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                   "at": on_top(&doc, polar(30.0, 30.0)), "from": edge["at"],
                   "from_edge": ends, "tangent": side}),
        );
        assert_eq!(picked["drawn_line"], "circle_point", "{picked}");
        assert_eq!(picked["tangent"], side, "{picked}");
        assert_eq!(picked["pick"]["drawn"]["arc"], circle, "{picked}");
        // Clicked first, against the edge after it: the same point.
        let stored = query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                   "pick": whole(&names, &circle), "from": edge["at"], "from_edge": ends,
                   "tangent": side}),
        );
        assert_eq!(stored["pick"], picked["pick"], "{stored}");
        let id = command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "dimension", "picks": [edge["pick"], picked["pick"]],
                   "at": placed}),
        )["annotation"]
            .clone();
        assert_eq!(annotation(&doc, &id)["along"], "vertical");
        assert!(near(value_now(&doc, &id), value), "{side}");
        made.push(id);
    }
    place_holes(&doc, &names, 40.0);
    assert!(near(value_now(&doc, &made[0]), 10.0));
    assert!(near(value_now(&doc, &made[1]), 90.0));
}

#[test]
fn a_held_press_lists_the_quadrants_of_drawn_circles_and_arcs() {
    let (mut doc, names) = flange();
    let circle = pitch_circle(&mut doc, &names);
    // An arc from 5 to 100 degrees: over its top, not over its right, its
    // start 1.7 mm from there, within a press's reach.
    let arc = drawn(
        &mut doc,
        [CENTER, polar(5.0, 20.0), polar(100.0, 20.0)],
        [centre(&names[MIDDLE]), Value::Null, Value::Null],
    );
    // What a press held still there lists of the circle or arc `of`, with no
    // pick before it.
    let held = |doc: &Document<MockKernel>, at: [f64; 2], of: &Value| -> Vec<Value> {
        let answer = query(
            doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1,
                   "at": on_top(doc, at), "choices": true}),
        );
        answer["choices"]
            .as_array()
            .unwrap_or_else(|| panic!("no list at {at:?}: {answer}"))
            .iter()
            .filter(|c| c["pick"]["drawn"]["arc"] == *of)
            .cloned()
            .collect()
    };
    let along_an_axis = |choice: &Value| choice["pick"]["extreme"].is_array();
    let front = json!({"body": "F2.b0", "edge": names[FRONT]});
    for (id, radius, word) in [(&circle, 30.0, "circle_point"), (&arc, 20.0, "arc_point")] {
        let listed = held(&doc, polar(90.0, radius), id);
        let top = listed
            .iter()
            .find(|c| along_an_axis(c))
            .unwrap_or_else(|| panic!("its top is not listed: {listed:?}"));
        assert_eq!(top["drawn_line"], word, "{top}");
        assert_eq!(top["seen"], "point", "{top}");
        let (at, want) = (point(&top["at"]), on_top(&doc, polar(90.0, radius)));
        assert!(near(at[0], want[0]) && near(at[1], want[1]), "{top}");
        let placed = on_top(&doc, [110.0, 10.0]);
        let made = command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                   "along": "vertical", "picks": [front, top["pick"]], "at": placed}),
        );
        assert!(near(
            value_now(&doc, &made["annotation"]),
            CENTER[1] + radius
        ));
    }
    // Beside its start the arc itself is listed, but no right side of it.
    let listed = held(&doc, polar(0.0, 20.0), &arc);
    assert!(
        listed.iter().any(|c| c["drawn_line"] == "arc"),
        "{listed:?}"
    );
    assert!(!listed.iter().any(along_an_axis), "{listed:?}");
}

#[test]
fn a_circle_that_refers_to_nothing_is_not_offered() {
    let (mut doc, names) = flange();
    let on = polar(0.0, 20.0);
    drawn(
        &mut doc,
        [CENTER, on, on],
        [Value::Null, Value::Null, Value::Null],
    );
    for kind in [None, Some("diameter"), Some("radius"), Some("linear")] {
        let hovered = pick_at(&doc, polar(30.0, 20.0), kind);
        assert!(hovered["pick"].is_null(), "{kind:?}: {hovered}");
    }
    // One that no longer refers to the model: its dimension says so.
    let circle = pitch_circle(&mut doc, &names);
    let diameter = added(
        &mut doc,
        "diameter",
        None,
        &[polar(30.0, 30.0)],
        [95.0, 95.0],
    );
    let (c, r) = (on_top(&doc, CENTER), on_top(&doc, polar(0.0, 30.0)));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": circle,
               "points": [c, r, r], "refs": [null, null, null]}),
    );
    let why = broken(&doc, &diameter);
    assert!(why.contains("refers to the model any more"), "{why}");
}

#[test]
fn other_kinds_refuse_a_drawn_circle_with_the_reason() {
    let (mut doc, names) = flange();
    let circle = pitch_circle(&mut doc, &names);
    let picked = whole(&names, &circle);
    let front = json!({"body": "F2.b0", "edge": names[FRONT]});
    let mut center = picked.clone();
    center["point"] = json!("center");
    let mut start = picked.clone();
    start["point"] = json!("start");
    let mut tangent = picked.clone();
    tangent["extreme"] = json!([0.0, 1.0, 0.0]);
    let whole_only = "is a reference of a radius, a diameter, a linear or an ordinate dimension";
    for (kind, picks, why) in [
        ("angle", json!([picked, front]), whole_only),
        ("note", json!([picked]), whole_only),
        ("center_mark", json!([picked]), whole_only),
        (
            "diameter",
            json!([center]),
            "the center of a circle or an arc drawn in the view is a point",
        ),
        (
            "radius",
            json!([tangent]),
            "a tangent point of a circle or an arc drawn in the view is a point",
        ),
        ("linear", json!([start, front]), "whole or by its center"),
    ] {
        let mut asked = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                               "type": kind, "picks": picks});
        if kind == "note" {
            asked["text"] = json!("A");
        }
        let error = refused(&mut doc, asked);
        assert!(error.contains(why), "{kind}: {error}");
        assert!(!error.contains("F2") && !error.contains("E{"), "{error}");
    }
    // A circle follows the model, not another drawn circle.
    let (at, on) = (
        on_top(&doc, CENTER),
        on_top(&doc, [CENTER[0] + 10.0, CENTER[1]]),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [at, on, on], "refs": [center, null, null]}),
    );
    assert!(error.contains("refer to points of the model"), "{error}");

    // On an isometric view, which foreshortens it, a circle has no size.
    let iso = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [330, 220], "scale": "1:1"}),
    )["view"]
        .clone();
    let (c, h) = (centre(&names[MIDDLE]), centre(&names[0]));
    let seen = |pick: &Value| {
        query(
            &doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": iso, "pick": pick}),
        )["at"]
            .clone()
    };
    let (at, on) = (seen(&c), seen(&h));
    let tilted = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": iso, "type": "arc",
               "points": [at, on, on], "refs": [c, h, h]}),
    )["annotation"]
        .clone();
    for kind in ["diameter", "radius"] {
        let error = refused(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": iso,
                   "type": kind, "picks": [whole(&names, &tilted)]}),
        );
        assert!(error.contains("foreshortened"), "{kind}: {error}");
    }
}
