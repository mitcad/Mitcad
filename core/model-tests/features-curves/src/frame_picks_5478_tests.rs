// SPDX-License-Identifier: MIT
//! Straight curve features as lines, points as axis directions, a Y Axis
//! and sketch circles for Coordinate System (mitcad#5478, MitCad Cloud
//! report #2114), with the mock kernel, on the reported case rebuilt with
//! commands: Point1 to Point3 of Points from Coordinates driven by the
//! parameters d1 to d9, CurveThroughPoints1 from Point1 to Point2 and
//! CurveThroughPoints2 from Point1 to Point3, both Straight.
//!
//! - Plane Through Two Edges takes the two curves (`{"feature": "F4"}`):
//!   the plane through the three points, moved when d4 or d9 changes; the
//!   design written and read again keeps the references.
//! - Coordinate System with Origin Point1, Z Axis CurveThroughPoints1 and
//!   X Axis CurveThroughPoints2: Z from Point1 towards Point2; the same
//!   frame from Z Axis Point2 and X Axis Point3 (points as directions).
//! - Origin Point1, X Axis Point2, Y Axis Point3 and no Z: right-handed, X
//!   towards Point2, Z = X × Y; Flip X and Flip Y turn Z with them; Z Axis
//!   and Y Axis without X give X = Y × Z.
//! - A 2D and a 3D sketch's circle as Origin (its center) and Z Axis (its
//!   axis), X towards a point.
//! - Refused in words: a Straight Curve Through Points of three points and
//!   a spline one as a line, a feature that makes no curve, all three axes,
//!   a flip of the axis that follows, a point at the origin as an axis.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::{FeatureError, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-7;

type V = [f64; 3];

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(feature.parse::<FeatureUid>().unwrap())
        .cloned()
        .expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, feature: &str) {
    let now = status(doc, feature);
    assert_eq!(now, FeatureStatus::Ok, "{feature}: {now:?}");
}

fn failure(doc: &Document<MockKernel>, feature: &str) -> FeatureError {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure of {feature}, got {other:?}"),
    }
}

/// A failure's message for a person: in words, no ids or coordinates.
fn said(error: &FeatureError) -> String {
    let message = error.message.clone();
    assert!(user_text_leaks(&message).is_none(), "{message}");
    assert!(!message.contains('('), "{message}");
    message
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// What adding `def` is refused with.
fn refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    let value = json!({"cmd": "add_feature", "def": def});
    doc.command(&value.to_string())
        .map(|r| panic!("{value} was added: {r}"))
        .unwrap_err()
        .to_string()
}

fn vector(value: &Value) -> V {
    let v: Vec<f64> = value
        .as_array()
        .unwrap_or_else(|| panic!("no vector: {value}"))
        .iter()
        .map(|c| c.as_f64().unwrap())
        .collect();
    [v[0], v[1], v[2]]
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V) -> V {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

fn scale(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn assert_near(what: &str, found: V, expected: V) {
    assert!(
        (0..3).all(|k| (found[k] - expected[k]).abs() <= TOL),
        "{what}: {found:?}, expected {expected:?}"
    );
}

/// The reported design's points (d1 to d9 as stored).
const POINT1: V = [10.0, 10.0, 10.0];
const POINT2: V = [100.0, 20.0, 15.0];
const POINT3: V = [20.0, 50.0, 40.0];

/// The reported case: d1 to d9, Point1 to Point3 (F1 to F3) and the two
/// Straight curves (F4: Point1 to Point2, F5: Point1 to Point3).
fn reported() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (i, v) in POINT1.iter().chain(&POINT2).chain(&POINT3).enumerate() {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": format!("d{}", i + 1),
                   "expression": format!("{v} mm")}),
        );
    }
    for k in 0..3 {
        let point = add(
            &mut doc,
            json!({"type": "construction_point",
                   "definition": {"type": "coordinates", "frame": "origin",
                                  "x": format!("d{}", 3 * k + 1),
                                  "y": format!("d{}", 3 * k + 2),
                                  "z": format!("d{}", 3 * k + 3)}}),
        );
        assert_eq!(point, format!("F{}", k + 1));
    }
    for (to, uid) in [("F2", "F4"), ("F3", "F5")] {
        let curve = add(
            &mut doc,
            json!({"type": "curve_through_points", "form": "straight",
                   "points": [{"at": "F1"}, {"at": to}]}),
        );
        assert_eq!(curve, uid);
        ok(&doc, uid);
    }
    doc
}

fn datum(doc: &Document<MockKernel>, uid: &str) -> Value {
    ok(doc, uid);
    query(doc, json!({"query": "datum", "uid": uid}))
}

/// A coordinate system's frame: origin, X, Y and Z.
fn frame(doc: &Document<MockKernel>, uid: &str) -> [V; 4] {
    let d = datum(doc, uid);
    assert_eq!(d["type"], "plane", "{d}");
    [
        vector(&d["origin"]),
        vector(&d["x_axis"]),
        vector(&d["y_axis"]),
        vector(&d["normal"]),
    ]
}

fn coordinate_system(doc: &mut Document<MockKernel>, fields: Value) -> String {
    let mut def = fields;
    def["type"] = json!("coordinate_system");
    add(doc, def)
}

/// That a plane datum goes through each point.
fn through(doc: &Document<MockKernel>, plane: &str, points: &[V]) -> V {
    let d = datum(doc, plane);
    let (origin, normal) = (vector(&d["origin"]), unit(vector(&d["normal"])));
    for p in points {
        let off = dot(sub(*p, origin), normal);
        assert!(off.abs() <= 1e-6, "{p:?} lies {off} mm off {plane}: {d}");
    }
    normal
}

#[test]
fn a_plane_through_two_straight_curves_follows_their_points() {
    let mut doc = reported();
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "two_edges",
                              "line1": {"feature": "F4"}, "line2": {"feature": "F5"}}}),
    );
    let before = through(&doc, &plane, &[POINT1, POINT2, POINT3]);
    // Written as it was given, read again the same.
    let saved = query(&doc, json!({"query": "feature", "uid": plane}));
    assert_eq!(
        saved["def"]["definition"]["line1"],
        json!({"feature": "F4"}),
        "{saved}"
    );
    assert_eq!(
        saved["def"]["definition"]["line2"],
        json!({"feature": "F5"}),
        "{saved}"
    );
    // d4 (Point2's x) and d9 (Point3's z) move it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d4", "value": 130}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d9", "value": 70}),
    );
    let moved = [[10.0, 10.0, 10.0], [130.0, 20.0, 15.0], [20.0, 50.0, 70.0]];
    let after = through(&doc, &plane, &moved);
    assert!(
        dot(before, after).abs() < 1.0 - 1e-6,
        "the plane did not turn: {before:?}, {after:?}"
    );
    // The other Line inputs take them too: Axis Through Edge along
    // Point1 to Point2, Point at Edge and Plane where it meets a plane.
    let axis = add(
        &mut doc,
        json!({"type": "construction_axis",
               "definition": {"type": "edge", "edge": {"feature": "F4"}}}),
    );
    let a = datum(&doc, &axis);
    assert_near(
        "the axis",
        unit(vector(&a["direction"])),
        unit(sub(moved[1], moved[0])),
    );
    let point = add(
        &mut doc,
        json!({"type": "construction_point",
               "definition": {"type": "edge_and_plane", "line": {"feature": "F5"}, "plane": "xy"}}),
    );
    let p = vector(&datum(&doc, &point)["point"]);
    assert!(p[2].abs() <= 1e-6, "{p:?} is not on XY");
    assert!(
        cross(sub(p, moved[0]), sub(moved[2], moved[0]))
            .iter()
            .all(|c| c.abs() <= 1e-6),
        "{p:?} is not on the line"
    );
}

#[test]
fn straight_curves_and_points_give_the_frame_s_axes() {
    let mut doc = reported();
    let z = unit(sub(POINT2, POINT1));
    let across = sub(POINT3, POINT1);
    let x = unit(sub(across, scale(z, dot(across, z))));
    for fields in [
        json!({"origin": "F1", "z_axis": {"feature": "F4"}, "x_axis": {"feature": "F5"}}),
        // Points as directions: from Origin to each point.
        json!({"origin": "F1", "z_axis": "F2", "x_axis": "F3"}),
    ] {
        let uid = coordinate_system(&mut doc, fields.clone());
        let [origin, x_axis, y_axis, normal] = frame(&doc, &uid);
        assert_near(&format!("{fields} origin"), origin, POINT1);
        assert_near(&format!("{fields} Z"), normal, z);
        assert_near(&format!("{fields} X"), x_axis, x);
        assert_near(&format!("{fields} Y"), y_axis, cross(z, x));
        // Kept as given.
        let saved = query(&doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(saved["def"]["z_axis"], fields["z_axis"], "{saved}");
        assert_eq!(saved["def"]["x_axis"], fields["x_axis"], "{saved}");
    }
    // A point picked in a 3D sketch too.
    let sketch = command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_point", "sketch": sketch, "at": POINT2, "fixed": true}),
    );
    let point = made["made"][0].as_str().unwrap().to_owned();
    let uid = coordinate_system(
        &mut doc,
        json!({"origin": "F1", "z_axis": {"sketch": sketch, "point": point}, "x_axis": "F3"}),
    );
    let [_, x_axis, _, normal] = frame(&doc, &uid);
    assert_near("3D sketch point as Z", normal, z);
    assert_near("3D sketch point as Z: X", x_axis, x);
}

#[test]
fn x_and_y_axes_give_z_and_z_and_y_give_x() {
    let mut doc = reported();
    let x = unit(sub(POINT2, POINT1));
    let toward3 = sub(POINT3, POINT1);
    let y = unit(sub(toward3, scale(x, dot(toward3, x))));
    let z = cross(x, y);
    let uid = coordinate_system(
        &mut doc,
        json!({"origin": "F1", "x_axis": "F2", "y_axis": "F3"}),
    );
    let [origin, x_axis, y_axis, normal] = frame(&doc, &uid);
    assert_near("origin", origin, POINT1);
    assert_near("X towards Point2", x_axis, x);
    assert_near("Y towards Point3, square to X", y_axis, y);
    assert_near("Z = X × Y", normal, z);
    assert!((dot(cross(x_axis, y_axis), normal) - 1.0).abs() <= TOL);
    let saved = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(saved["def"]["y_axis"], "F3", "{saved}");
    assert!(saved["def"].get("z_axis").is_none(), "{saved}");
    // Flip X turns X and Z, Flip Y turns Y and Z.
    let flipped = coordinate_system(
        &mut doc,
        json!({"origin": "F1", "x_axis": "F2", "y_axis": "F3", "flip_x": true}),
    );
    let [_, fx, fy, fz] = frame(&doc, &flipped);
    assert_near("Flip X: X", fx, scale(x, -1.0));
    assert_near("Flip X: Y", fy, y);
    assert_near("Flip X: Z", fz, scale(z, -1.0));
    let flipped = coordinate_system(
        &mut doc,
        json!({"origin": "F1", "x_axis": {"feature": "F4"}, "y_axis": {"feature": "F5"},
               "flip_y": true}),
    );
    let [_, fx, fy, fz] = frame(&doc, &flipped);
    assert_near("Flip Y: X", fx, x);
    assert_near("Flip Y: Y", fy, scale(y, -1.0));
    assert_near("Flip Y: Z", fz, scale(z, -1.0));
    // Z Axis and Y Axis: Y turned square to Z, X = Y × Z.
    let zy = coordinate_system(
        &mut doc,
        json!({"origin": "F1", "z_axis": "F2", "y_axis": "F3"}),
    );
    let z2 = unit(sub(POINT2, POINT1));
    let y2 = unit(sub(toward3, scale(z2, dot(toward3, z2))));
    let [_, x_axis, y_axis, normal] = frame(&doc, &zy);
    assert_near("Z and Y: Z", normal, z2);
    assert_near("Z and Y: Y", y_axis, y2);
    assert_near("Z and Y: X", x_axis, cross(y2, z2));
    // Y Axis alone: with the component's Z.
    let y_alone = coordinate_system(&mut doc, json!({"origin": "F1", "y_axis": "F3"}));
    let [_, x_axis, y_axis, normal] = frame(&doc, &y_alone);
    let flat = unit([toward3[0], toward3[1], 0.0]);
    assert_near("Y alone: Z", normal, [0.0, 0.0, 1.0]);
    assert_near("Y alone: Y", y_axis, flat);
    assert_near("Y alone: X", x_axis, cross(flat, [0.0, 0.0, 1.0]));
}

#[test]
fn sketch_circles_give_the_frame_s_origin_and_z() {
    let mut doc = reported();
    // A 2D sketch's circle on XY about (30, 20).
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let added = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [30, 20], "diameter": 20}),
    );
    let circle = added["curves"][0].as_str().unwrap().to_owned();
    let on = json!({"sketch": sketch, "curve": circle});
    let uid = coordinate_system(
        &mut doc,
        json!({"origin": on, "z_axis": on, "x_axis": "F2"}),
    );
    let [origin, x_axis, _, normal] = frame(&doc, &uid);
    assert_near("2D circle: origin", origin, [30.0, 20.0, 0.0]);
    assert_near("2D circle: Z", normal, [0.0, 0.0, 1.0]);
    let toward = sub(POINT2, [30.0, 20.0, 0.0]);
    assert_near("2D circle: X", x_axis, unit([toward[0], toward[1], 0.0]));
    // A 3D sketch's circle about (5, 0, 40) in a plane across X, X to a
    // point of the sketch on it.
    let spatial = command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_circle", "sketch": spatial, "center": [5, 0, 40],
               "radius": 4, "normal_axis": "x"}),
    );
    let ring = made["made"][0].as_str().unwrap().to_owned();
    let made = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_point", "sketch": spatial, "at": [5, 4, 40], "fixed": true}),
    );
    let start = made["made"][0].as_str().unwrap().to_owned();
    let on = json!({"sketch": spatial, "curve": ring});
    let uid = coordinate_system(
        &mut doc,
        json!({"origin": on, "z_axis": on, "x_axis": {"sketch": spatial, "point": start}}),
    );
    let [origin, x_axis, _, normal] = frame(&doc, &uid);
    assert_near("3D circle: origin", origin, [5.0, 0.0, 40.0]);
    assert!(
        (dot(normal, [1.0, 0.0, 0.0]).abs() - 1.0).abs() <= TOL,
        "3D circle: Z {normal:?} is not the circle's axis"
    );
    assert_near("3D circle: X", x_axis, [0.0, 1.0, 0.0]);
    // A point picks the circle's center anywhere a point is taken.
    let point = add(
        &mut doc,
        json!({"type": "construction_point", "definition": {"type": "point", "point": on}}),
    );
    assert_near(
        "a point at the 3D circle's center",
        vector(&datum(&doc, &point)["point"]),
        [5.0, 0.0, 40.0],
    );
}

#[test]
fn what_is_no_line_or_no_frame_is_refused_in_words() {
    let mut doc = reported();
    // Three points made Straight: two pieces; a spline: curved.
    let bent = add(
        &mut doc,
        json!({"type": "curve_through_points", "form": "straight",
               "points": [{"at": "F1"}, {"at": "F2"}, {"at": "F3"}]}),
    );
    let spline = add(
        &mut doc,
        json!({"type": "curve_through_points",
               "points": [{"at": "F1"}, {"at": "F2"}, {"at": "F3"}]}),
    );
    for curve in [&bent, &spline] {
        let name = query(&doc, json!({"query": "feature", "uid": curve}))["name"]
            .as_str()
            .unwrap()
            .to_owned();
        let plane = add(
            &mut doc,
            json!({"type": "construction_plane",
                   "definition": {"type": "two_edges",
                                  "line1": {"feature": curve}, "line2": {"feature": "F4"}}}),
        );
        let error = failure(&doc, &plane);
        assert_eq!(said(&error), format!("{name} is not one straight line"));
        let frame = coordinate_system(
            &mut doc,
            json!({"origin": "F1", "z_axis": {"feature": curve}}),
        );
        assert_eq!(
            said(&failure(&doc, &frame)),
            format!("{name} is not one straight line")
        );
    }
    // A feature that makes no curve.
    let error = refused(
        &mut doc,
        json!({"type": "construction_axis",
               "definition": {"type": "edge", "edge": {"feature": "F1"}}}),
    );
    assert!(error.contains("makes no curve"), "{error}");
    // All three axes; a flip of the axis that follows.
    let error = refused(
        &mut doc,
        json!({"type": "coordinate_system", "origin": "F1",
               "z_axis": {"feature": "F4"}, "x_axis": "F3", "y_axis": "F2"}),
    );
    assert!(error.contains("two of its Z, X and Y axes"), "{error}");
    let error = refused(
        &mut doc,
        json!({"type": "coordinate_system", "origin": "F1", "x_axis": "F2", "y_axis": "F3",
               "flip_z": true}),
    );
    assert!(error.contains("Z follows from the X and Y axes"), "{error}");
    let error = refused(
        &mut doc,
        json!({"type": "coordinate_system", "origin": "F1", "x_axis": "F2", "flip_y": true}),
    );
    assert!(error.contains("Y follows from the Z and X axes"), "{error}");
    // A point at the origin gives no direction.
    let frame = coordinate_system(&mut doc, json!({"origin": "F1", "z_axis": "F1"}));
    let message = said(&failure(&doc, &frame));
    assert!(message.contains("at the frame's origin"), "{message}");
}
