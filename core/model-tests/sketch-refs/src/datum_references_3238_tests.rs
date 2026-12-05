// SPDX-License-Identifier: MIT
//! Construction planes, axes and points as sketch references (mitcad#3238),
//! with the mock kernel (datums and sketches need no kernel), as the
//! reported case: a construction point off the sketch's plane, an oblique
//! construction axis and a construction plane crossing the plane, used in
//! a later sketch.
//!
//! - Project of the point places a projected point at its orthogonal
//!   projection; of the axis a construction guide line along it (a point
//!   where the axis is normal to the sketch).
//! - Intersect of the plane places a construction guide along the line
//!   where it crosses the sketch's plane; a parallel plane and the
//!   sketch's own are refused in words, as are a plane projected and a
//!   point intersected.
//! - The references drive a constraint and a dimension; linked they follow
//!   the construction features' parameters and survive saving and
//!   reopening; unlinked they stay where they were made.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "sketch", "uid": uid});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn xy(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

fn uid(result: &Value) -> String {
    result["uid"].as_str().unwrap().to_owned()
}

fn parameter(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    uid(&command(doc, json!({"cmd": "add_feature", "def": def})))
}

fn offset(doc: &mut Document<MockKernel>, plane: &str, distance: Value) -> String {
    add(
        doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": plane, "distance": distance}}),
    )
}

/// A sketch on `plane` ("xy" or a construction plane's uid).
fn new_sketch(doc: &mut Document<MockKernel>, plane: &str) -> String {
    uid(&command(
        doc,
        json!({"cmd": "sketch.create", "plane": plane}),
    ))
}

/// The sketch's entities of a type.
fn of_type(s: &Value, kind: &str) -> Vec<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .cloned()
        .collect()
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn ends(line: &Value) -> ([f64; 2], [f64; 2]) {
    (xy(&line["geometry"]["start"]), xy(&line["geometry"]["end"]))
}

fn length(line: &Value) -> f64 {
    let (a, b) = ends(line);
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// A free point of the sketch at `at`; its id.
fn free_point(doc: &mut Document<MockKernel>, sketch_uid: &str, at: [f64; 2]) -> String {
    let added = command(
        doc,
        json!({"cmd": "sketch.add_point", "sketch": sketch_uid, "at": at}),
    );
    added["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().to_owned())
        .find(|e| e.starts_with('p'))
        .unwrap()
}

fn project(
    doc: &mut Document<MockKernel>,
    sketch_uid: &str,
    datum: &str,
    linked: bool,
    section: bool,
) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.project", "sketch": sketch_uid, "source": {"datum": datum},
               "linked": linked, "section": section}),
    )
}

/// A construction point at (a, b, 30): where offsets of YZ by `a`, of XZ
/// by `b` and of XY by 30 meet.
fn point_at_a_b(doc: &mut Document<MockKernel>) -> String {
    let x = offset(doc, "yz", json!("a"));
    let y = offset(doc, "xz", json!("b"));
    let z = offset(doc, "xy", json!(30));
    add(
        doc,
        json!({"type": "construction_point",
               "definition": {"type": "three_planes", "plane1": x, "plane2": y, "plane3": z}}),
    )
}

#[test]
fn a_construction_point_is_projected_orthogonally_and_follows_when_linked() {
    let mut doc = Document::new(MockKernel::default());
    parameter(&mut doc, "a", "12 mm");
    parameter(&mut doc, "b", "7 mm");
    let point = point_at_a_b(&mut doc);
    let linked = new_sketch(&mut doc, "xy");
    project(&mut doc, &linked, &point, true, false);
    let unlinked = new_sketch(&mut doc, "xy");
    project(&mut doc, &unlinked, &point, false, false);
    for target in [&linked, &unlinked] {
        let s = sketch(&doc, target);
        let points = of_type(&s, "point");
        assert_eq!(points.len(), 1, "{s}");
        assert!(near(xy(&points[0]["at"]), [12.0, 7.0]), "{s}");
        assert_eq!(points[0]["reference"], true, "{s}");
        assert!(of_type(&s, "line").is_empty(), "{s}");
    }
    let s = sketch(&doc, &linked);
    assert_eq!(s["projections"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(
        s["projections"][0]["source"],
        json!({"datum": point}),
        "{s}"
    );
    assert_eq!(
        sketch(&doc, &unlinked)["projections"],
        json!([]),
        "unlinked: no record"
    );

    // A point of the sketch held at the projected point by a constraint.
    let projected = of_type(&s, "point")[0]["id"].as_str().unwrap().to_owned();
    let held = free_point(&mut doc, &linked, [1.0, 1.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": linked,
               "constraint": {"type": "coincident", "point": held, "entity": projected}}),
    );
    assert!(near(
        xy(&entity(&sketch(&doc, &linked), &held)["at"]),
        [12.0, 7.0]
    ));

    // The construction point moves: the linked projection and the point
    // held at it follow; the unlinked one stays.
    set(&mut doc, "a", "20 mm");
    let s = sketch(&doc, &linked);
    assert!(near(xy(&entity(&s, &projected)["at"]), [20.0, 7.0]), "{s}");
    assert!(near(xy(&entity(&s, &held)["at"]), [20.0, 7.0]), "{s}");
    assert_eq!(s["warnings"], json!([]), "{s}");
    let s = sketch(&doc, &unlinked);
    assert!(near(xy(&of_type(&s, "point")[0]["at"]), [12.0, 7.0]), "{s}");

    // Saved and opened again: still linked, still following.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    let s = sketch(&loaded, &linked);
    assert_eq!(
        s["projections"][0]["source"],
        json!({"datum": point}),
        "{s}"
    );
    assert!(near(xy(&entity(&s, &projected)["at"]), [20.0, 7.0]), "{s}");
    set(&mut loaded, "b", "-4 mm");
    let s = sketch(&loaded, &linked);
    assert!(near(xy(&entity(&s, &projected)["at"]), [20.0, -4.0]), "{s}");
    assert!(near(xy(&entity(&s, &held)["at"]), [20.0, -4.0]), "{s}");
}

#[test]
fn an_oblique_axis_is_a_construction_guide_that_drives_constraints_and_follows() {
    let mut doc = Document::new(MockKernel::default());
    parameter(&mut doc, "a", "30 mm");
    parameter(&mut doc, "b", "0 mm");
    let point = point_at_a_b(&mut doc);
    // From the origin up to (a, b, 30): oblique to XY.
    let axis = add(
        &mut doc,
        json!({"type": "construction_axis",
               "definition": {"type": "two_points", "point1": "origin", "point2": point}}),
    );
    let target = new_sketch(&mut doc, "xy");
    project(&mut doc, &target, &axis, true, false);
    let s = sketch(&doc, &target);
    let lines = of_type(&s, "line");
    assert_eq!(lines.len(), 1, "{s}");
    let guide = lines[0]["id"].as_str().unwrap().to_owned();
    // Along the axis's direction in the plane (+x), centred where its
    // origin falls, 100 mm long; a guide that bounds no profile.
    let (start, end) = ends(&lines[0]);
    assert!(close(start[1], 0.0) && close(end[1], 0.0), "{s}");
    assert!(close(start[0] + end[0], 0.0), "{s}");
    assert!(close(length(&lines[0]), 100.0), "{s}");
    assert_eq!(lines[0]["construction"], true, "{s}");
    assert_eq!(lines[0]["reference"], true, "{s}");
    assert_eq!(s["regions"], json!([]), "{s}");

    // A point of the sketch held on the guide by a constraint.
    let held = free_point(&mut doc, &target, [10.0, 5.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": target,
               "constraint": {"type": "coincident", "point": held, "entity": guide}}),
    );
    let at = xy(&entity(&sketch(&doc, &target), &held)["at"]);
    assert!(close(at[1], 0.0), "{at:?}");

    // The axis turns to the diagonal: the guide turns with it, the point
    // stays on it.
    set(&mut doc, "b", "30 mm");
    let s = sketch(&doc, &target);
    let line = entity(&s, &guide);
    let (start, end) = ends(&line);
    assert!(close(start[0], start[1]) && close(end[0], end[1]), "{s}");
    assert!(close(length(&line), 100.0), "{s}");
    assert_eq!(line["construction"], true, "{s}");
    let at = xy(&entity(&s, &held)["at"]);
    assert!((at[0] - at[1]).abs() < 1e-6, "{at:?}");
    assert_eq!(s["warnings"], json!([]), "{s}");

    // An axis normal to the sketch is a point where it crosses the plane.
    let normal = add(
        &mut doc,
        json!({"type": "construction_axis",
               "definition": {"type": "fixed", "origin": [7, -2, 40], "direction": [0, 0, 1]}}),
    );
    let other = new_sketch(&mut doc, "xy");
    project(&mut doc, &other, &normal, true, false);
    let s = sketch(&doc, &other);
    assert!(of_type(&s, "line").is_empty(), "{s}");
    let points = of_type(&s, "point");
    assert_eq!(points.len(), 1, "{s}");
    assert!(near(xy(&points[0]["at"]), [7.0, -2.0]), "{s}");

    // Intersect of the oblique axis: the point where it crosses a plane
    // 15 above XY, (a, b) / 2 there.
    let above = offset(&mut doc, "xy", json!(15));
    let raised = new_sketch(&mut doc, &above);
    project(&mut doc, &raised, &axis, true, true);
    let s = sketch(&doc, &raised);
    let points = of_type(&s, "point");
    assert_eq!(points.len(), 1, "{s}");
    assert!(near(xy(&points[0]["at"]), [15.0, 15.0]), "{s}");
}

#[test]
fn a_crossing_plane_is_intersected_as_a_guide_that_follows_its_angle() {
    let mut doc = Document::new(MockKernel::default());
    parameter(&mut doc, "tilt", "45 deg");
    // Through the X axis, tilted from XY.
    let tilted = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "angle", "line": "x", "angle": "tilt", "plane": "xy"}}),
    );
    let above = offset(&mut doc, "xy", json!(10));
    let linked = new_sketch(&mut doc, &above);
    project(&mut doc, &linked, &tilted, true, true);
    let unlinked = new_sketch(&mut doc, &above);
    project(&mut doc, &unlinked, &tilted, false, true);
    // 10 above XY the tilted plane is 10 / tan(45°) = 10 from the X axis:
    // a guide parallel to x, 100 mm long, that bounds no profile.
    let guide_y = |s: &Value| {
        let lines = of_type(s, "line");
        assert_eq!(lines.len(), 1, "{s}");
        let (start, end) = ends(&lines[0]);
        assert!(close(start[1], end[1]), "{s}");
        assert!(close(length(&lines[0]), 100.0), "{s}");
        assert_eq!(lines[0]["construction"], true, "{s}");
        assert_eq!(s["regions"], json!([]), "{s}");
        start[1]
    };
    let s = sketch(&doc, &linked);
    let y = guide_y(&s);
    assert!(close(y.abs(), 10.0), "{s}");
    assert_eq!(
        s["projections"][0]["source"],
        json!({"datum": tilted}),
        "{s}"
    );
    assert_eq!(s["projections"][0]["section"], true, "{s}");
    assert!(close(guide_y(&sketch(&doc, &unlinked)), y));

    // A point 20 mm from the guide, by a driving dimension.
    let guide = of_type(&s, "line")[0]["id"].as_str().unwrap().to_owned();
    let side = y.signum();
    let held = free_point(&mut doc, &linked, [5.0, y + side * 15.0]);
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": linked,
               "dimension": {"type": "point_line_distance", "point": held, "line": guide},
               "value": 20}),
    );
    let at = xy(&entity(&sketch(&doc, &linked), &held)["at"]);
    assert!(close(at[1], y + side * 20.0), "{at:?}");

    // Steeper: the linked guide comes nearer the X axis, the point keeps
    // its 20 mm; the unlinked guide stays.
    set(&mut doc, "tilt", "60 deg");
    let s = sketch(&doc, &linked);
    let moved = guide_y(&s);
    assert!(close(moved.abs(), 10.0 / 60f64.to_radians().tan()), "{s}");
    assert!(close(moved.signum(), side), "{s}");
    let at = xy(&entity(&s, &held)["at"]);
    assert!(close(at[1], moved + side * 20.0), "{at:?}");
    assert_eq!(s["warnings"], json!([]), "{s}");
    assert!(close(guide_y(&sketch(&doc, &unlinked)), y));

    // Saved and opened again: the guide still follows.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    set(&mut loaded, "tilt", "45 deg");
    assert!(close(guide_y(&sketch(&loaded, &linked)), y));
}

#[test]
fn planes_without_one_crossing_line_and_wrong_kinds_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let parallel = offset(&mut doc, "xy", json!(15));
    let point = add(
        &mut doc,
        json!({"type": "construction_point",
               "definition": {"type": "fixed", "point": [1, 2, 3]}}),
    );
    let target = new_sketch(&mut doc, "xy");
    let intersect = |doc: &mut Document<MockKernel>, datum: &str| {
        rejected(
            doc,
            json!({"cmd": "sketch.project", "sketch": target, "source": {"datum": datum},
                   "linked": true, "section": true}),
        )
    };
    let error = intersect(&mut doc, &parallel);
    assert!(
        error.contains("parallel to the sketch's plane, so they do not cross"),
        "{error}"
    );
    // The sketch's own plane, an origin datum.
    let error = intersect(&mut doc, "xy");
    assert!(
        error.contains("lies on the sketch's plane, so there is no single line"),
        "{error}"
    );
    let error = intersect(&mut doc, &point);
    assert!(error.contains("use Project"), "{error}");
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"datum": parallel},
               "linked": true}),
    );
    assert!(error.contains("use Intersect"), "{error}");
    // Nothing was added.
    let s = sketch(&doc, &target);
    assert_eq!(s["entities"], json!([]), "{s}");
    // An origin axis lying in the plane: Project gives a guide along it,
    // Intersect refuses.
    project(&mut doc, &target, "y", false, false);
    let lines = of_type(&sketch(&doc, &target), "line");
    assert_eq!(lines.len(), 1);
    let (start, end) = ends(&lines[0]);
    assert!(close(start[0], 0.0) && close(end[0], 0.0));
    let error = intersect(&mut doc, "y");
    assert!(error.contains("lies in the sketch's plane"), "{error}");
    // A feature that is no datum, and one after the sketch.
    let error = rejected(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"datum": target},
               "linked": true}),
    );
    assert!(
        error.contains("only a construction plane, axis or point"),
        "{error}"
    );
    let later = offset(&mut doc, "yz", json!(5));
    let error = intersect(&mut doc, &later);
    assert!(error.contains("comes after the sketch"), "{error}");
}
