// SPDX-License-Identifier: MIT
//! Printable Circle (mitcad#3791, GitHub mitcad/Mitcad#1305):
//! `sketch.printable_circle` makes a major arc and two flanks tangent to
//! it that meet at a tip along the sketch's +Y, with a driving Diameter
//! and Cap Angle. The reported example (Ø12 mm, 120° at the tip) has the
//! outline of its picture; the angle changed to 90° and the diameter
//! changed keep a closed, symmetric loop with two tangent joins; the
//! values survive save and reopen; one undo takes the whole shape back;
//! invalid values are refused before anything is added; and on an upright
//! vertical sketch the profile cuts a horizontal bore with its tip up.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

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

fn sketch_of(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    sketch_of(doc, "F1")
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: [f64; 2]) -> f64 {
    dot(a, a).sqrt()
}

/// The ids a command made (`made`) and the dimensions it added.
struct Made {
    arc: String,
    right: String,
    left: String,
    diameter: String,
    cap_angle: String,
    /// The rotation's angle dimension, when it has one (mitcad#5821).
    rotation: Option<String>,
}

fn printable(doc: &mut Document<MockKernel>, extra: Value) -> Made {
    let mut cmd = json!({"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0]});
    for (k, v) in extra.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    let result = command(doc, cmd);
    let made: Vec<String> = result["made"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(made.len(), 3, "{result}");
    let dimensions = result["dimensions"].as_array().unwrap();
    // Without a rotation (or with one along an axis) the two driving
    // dimensions only (mitcad#5821).
    if extra.get("rotation").is_none() {
        assert_eq!(dimensions.len(), 2, "{result}");
    }
    Made {
        arc: made[0].clone(),
        right: made[1].clone(),
        left: made[2].clone(),
        diameter: dimensions[0].as_str().unwrap().to_owned(),
        cap_angle: dimensions[1].as_str().unwrap().to_owned(),
        rotation: dimensions.get(2).and_then(Value::as_str).map(str::to_owned),
    }
}

/// The area of a printable circle of radius `r` and cap angle `angle`: the
/// major sector and the kite of the centre, the tangent points and the tip.
fn area(r: f64, angle: f64) -> f64 {
    let half = angle / 2.0;
    0.5 * r * r * (PI + 2.0 * half) + r * r / half.tan()
}

fn dimension<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {}", s["dimensions"]))
}

/// The shape as the sketch has it: a closed loop of the arc and the two
/// flanks sharing their points, each flank square to the arc's radius
/// where they meet (tangent), the tip on the vertical through the centre,
/// mirrored about it, `angle` between the flanks at the tip, the arc of
/// diameter `d`, one profile of the expected area and two driving
/// dimensions of these values.
#[track_caller]
fn check_shape(s: &Value, m: &Made, d: f64, angle: f64) {
    let r = d / 2.0;
    let arc = entity(s, &m.arc);
    let right = entity(s, &m.right);
    let left = entity(s, &m.left);
    assert_eq!(arc["type"], "arc", "{arc}");
    assert_eq!(right["type"], "line", "{right}");
    // Shared points: a closed loop with one tip.
    assert_eq!(right["start"], left["start"], "one tip: {right} {left}");
    assert_eq!(arc["end"], right["end"], "{arc} {right}");
    assert_eq!(arc["start"], left["end"], "{arc} {left}");
    let g = &arc["geometry"];
    let center = xy(&g["center"]);
    assert!(close(g["radius"].as_f64().unwrap(), r), "{g}");
    let tip = xy(&right["geometry"]["start"]);
    let (tr, tl) = (xy(&right["geometry"]["end"]), xy(&left["geometry"]["end"]));
    // Tangent joins.
    assert!(dot(sub(tip, tr), sub(tr, center)).abs() < 1e-6, "{right}");
    assert!(dot(sub(tip, tl), sub(tl, center)).abs() < 1e-6, "{left}");
    // Symmetric about the vertical through the centre, the tip up.
    assert!(
        close(tip[0], center[0]) && tip[1] > center[1] + r,
        "tip {tip:?}"
    );
    assert!(close(tr[0] - center[0], center[0] - tl[0]) && close(tr[1], tl[1]));
    assert!(close(length(sub(tip, center)), r / (angle / 2.0).sin()));
    // The angle at the tip.
    let (a, b) = (sub(tr, tip), sub(tl, tip));
    let between = (dot(a, b) / (length(a) * length(b))).acos();
    assert!(close(between, angle), "{}°", between.to_degrees());
    // The major arc: 180° plus the cap angle.
    let sweep = (g["end_angle"].as_f64().unwrap() - g["start_angle"].as_f64().unwrap())
        .rem_euclid(2.0 * PI);
    assert!(close(sweep, PI + angle), "sweep {}°", sweep.to_degrees());
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{regions:?}");
    let got = regions[0]["area"].as_f64().unwrap().abs();
    assert!(
        close(got, area(r, angle)),
        "area {got} != {}",
        area(r, angle)
    );
    let k_d = dimension(s, &m.diameter);
    assert_eq!(k_d["type"], "diameter", "{k_d}");
    assert!(close(k_d["measured"].as_f64().unwrap(), d), "{k_d}");
    let k_a = dimension(s, &m.cap_angle);
    assert_eq!(k_a["type"], "angle", "{k_a}");
    assert!(close(k_a["measured"].as_f64().unwrap(), angle), "{k_a}");
    assert!(k_d["driven"] != true && k_a["driven"] != true);
}

/// Only the centre is free: placed, the shape has nothing left to move.
#[track_caller]
fn check_only_the_centre_free(s: &Value) {
    assert_eq!(s["dof"], 2, "{s}");
    for key in ["redundant", "conflicts"] {
        assert!(
            s[key].as_array().is_none_or(Vec::is_empty),
            "{key}: {}",
            s[key]
        );
    }
}

#[test]
fn the_reported_example_has_the_outline_of_its_picture() {
    let mut d = with_sketch();
    let m = printable(&mut d, json!({"diameter": 12, "cap_angle": "120 deg"}));
    let s = sketch(&d);
    check_shape(&s, &m, 12.0, 120f64.to_radians());
    check_only_the_centre_free(&s);
    // The picture: the tip 12/√3 mm above the centre, the flanks touching
    // the circle 3 mm to each side of the axis.
    let tip = xy(&entity(&s, &m.right)["geometry"]["start"]);
    assert!(close(tip[1], 12.0 / 3f64.sqrt()), "{tip:?}");
    let tr = xy(&entity(&s, &m.right)["geometry"]["end"]);
    assert!(
        close(tr[0], 3.0) && close(tr[1], 3.0 * 3f64.sqrt()),
        "{tr:?}"
    );
    // A construction axis from the centre to the tip, vertical.
    let axes: Vec<&Value> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line" && e["construction"] == true)
        .collect();
    assert_eq!(axes.len(), 1, "{s}");
    let verticals = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "vertical" && c["line"] == axes[0]["id"])
        .count();
    assert_eq!(verticals, 1, "{}", s["constraints"]);
    let tangents = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "tangent")
        .count();
    assert_eq!(tangents, 2, "{}", s["constraints"]);
}

/// The id of the curve (`c<n>`) among what a command made.
fn curve_made(result: &Value) -> String {
    result["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with('c'))
        .unwrap_or_else(|| panic!("no curve in {result}"))
        .to_owned()
}

/// The reference: the reported Ø12 mm, 120° example drawn with the
/// sketch's existing commands (Center Point Arc, two Lines from the tip,
/// Tangent, a Diameter and an angle Sketch Dimension) has the profile and
/// the points the command makes.
#[test]
fn the_existing_commands_draw_the_same_outline() {
    let (r, angle) = (6.0, 120f64.to_radians());
    let half: f64 = angle / 2.0;
    let tip = [0.0, r / half.sin()];
    let tr = [r * half.cos(), r * half.sin()];
    let tl = [-tr[0], tr[1]];
    let mut d = with_sketch();
    let arc = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [0, 0],
               "start": tl, "end": tr}),
    ));
    let s = sketch(&d);
    let (arc_start, arc_end) = (
        entity(&s, &arc)["start"].as_str().unwrap().to_owned(),
        entity(&s, &arc)["end"].as_str().unwrap().to_owned(),
    );
    let right = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": tip, "end": arc_end}),
    ));
    let tip_point = entity(&sketch(&d), &right)["start"]
        .as_str()
        .unwrap()
        .to_owned();
    let left = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": tip_point, "end": arc_start}),
    ));
    for line in [&right, &left] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "tangent", "a": line, "b": arc}}),
        );
    }
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": arc}, "value": 12}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "angle", "a": right, "b": left,
                             "reverse_a": false, "reverse_b": false},
               "value": "120 deg"}),
    );
    let by_hand = sketch(&d);
    let regions = by_hand["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{by_hand}");
    let hand_area = regions[0]["area"].as_f64().unwrap().abs();
    assert!(close(hand_area, area(r, angle)), "{hand_area}");
    let hand_tip = xy(&entity(&by_hand, &right)["geometry"]["start"]);
    // The command's outline at the same centre.
    let mut e = with_sketch();
    let m = printable(&mut e, json!({"diameter": 12, "cap_angle": "120 deg"}));
    let made = sketch(&e);
    check_shape(&made, &m, 12.0, angle);
    let made_area = made["regions"][0]["area"].as_f64().unwrap().abs();
    assert!(close(made_area, hand_area), "{made_area} != {hand_area}");
    let made_tip = xy(&entity(&made, &m.right)["geometry"]["start"]);
    assert!(close(made_tip[0], hand_tip[0]) && close(made_tip[1], hand_tip[1]));
}

#[test]
fn the_cap_angle_is_90_degrees_by_default() {
    let mut d = with_sketch();
    let m = printable(&mut d, json!({"diameter": 12}));
    check_shape(&sketch(&d), &m, 12.0, PI / 2.0);
}

#[test]
fn changed_values_keep_a_closed_symmetric_tangent_loop() {
    let mut d = with_sketch();
    let m = printable(&mut d, json!({"diameter": 12, "cap_angle": "120 deg"}));
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": m.cap_angle, "value": "90 deg"}),
    );
    let s = sketch(&d);
    check_shape(&s, &m, 12.0, PI / 2.0);
    check_only_the_centre_free(&s);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": m.diameter, "value": 20}),
    );
    let s = sketch(&d);
    check_shape(&s, &m, 20.0, PI / 2.0);
    check_only_the_centre_free(&s);
}

/// A centre held where it was placed (here on the sketch's fixed origin
/// point, as a click snapped to the origin places it) stays there while
/// the values change, and the shape is then fully defined. A free centre
/// is only kept by the solve's least move, as an Arc's centre is, so it
/// may shift when the diameter changes.
#[test]
fn a_held_centre_stays_where_it_was_placed_when_the_values_change() {
    let mut d = with_sketch();
    let origin = command(
        &mut d,
        json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "origin"}),
    )["entity"]
        .as_str()
        .unwrap()
        .to_owned();
    let m = printable(
        &mut d,
        json!({"center": origin, "diameter": 12, "cap_angle": "120 deg"}),
    );
    for (dimension, value, diameter, angle) in [
        (&m.cap_angle, json!("90 deg"), 12.0, PI / 2.0),
        (&m.diameter, json!(20), 20.0, PI / 2.0),
    ] {
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension, "value": value}),
        );
        let s = sketch(&d);
        check_shape(&s, &m, diameter, angle);
        assert_eq!(entity(&s, &m.arc)["center"], origin.as_str());
        let center = xy(&entity(&s, &m.arc)["geometry"]["center"]);
        assert!(close(center[0], 0.0) && close(center[1], 0.0), "{center:?}");
        assert_eq!(s["dof"], 0, "{s}");
        for key in ["redundant", "conflicts"] {
            assert!(
                s[key].as_array().is_none_or(Vec::is_empty),
                "{key}: {}",
                s[key]
            );
        }
    }
}

#[test]
fn the_values_follow_parameters_and_survive_save_and_reopen() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "hole", "expression": "12 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "roof", "expression": "120 deg"}),
    );
    let m = printable(&mut d, json!({"diameter": "hole", "cap_angle": "roof"}));
    check_shape(&sketch(&d), &m, 12.0, 120f64.to_radians());
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "roof", "expression": "100 deg"}),
    );
    check_shape(&sketch(&d), &m, 12.0, 100f64.to_radians());
    let again = reopened(&d);
    let s = sketch(&again);
    check_shape(&s, &m, 12.0, 100f64.to_radians());
    check_only_the_centre_free(&s);
}

#[test]
fn one_undo_takes_the_shape_back_and_redo_brings_it_again() {
    let mut d = with_sketch();
    let before = sketch(&d);
    let m = printable(&mut d, json!({"diameter": 12, "cap_angle": "120 deg"}));
    assert_eq!(d.undo_label(), Some("Add Printable Circle to Sketch1"));
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(s["entities"], before["entities"]);
    assert_eq!(s["constraints"], before["constraints"]);
    assert_eq!(s["dimensions"], before["dimensions"]);
    command(&mut d, json!({"cmd": "redo"}));
    check_shape(&sketch(&d), &m, 12.0, 120f64.to_radians());
}

#[test]
fn invalid_values_are_refused_before_anything_is_added() {
    let mut d = with_sketch();
    let before = sketch(&d);
    for (extra, words) in [
        (
            json!({"diameter": 0}),
            "the diameter must be more than 0 mm",
        ),
        (
            json!({"diameter": -5}),
            "the diameter must be more than 0 mm",
        ),
        (
            json!({"diameter": 12, "cap_angle": "180 deg"}),
            "the cap angle must be more than 0° and less than 180°",
        ),
        (
            json!({"diameter": 12, "cap_angle": "0 deg"}),
            "the cap angle must be more than 0° and less than 180°",
        ),
        (
            json!({"diameter": 12, "cap_angle": "200 deg"}),
            "the cap angle must be more than 0° and less than 180°",
        ),
    ] {
        let mut cmd = json!({"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0]});
        for (k, v) in extra.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        let error = rejected(&mut d, cmd);
        assert!(error.contains(words), "{extra}: {error}");
        let s = sketch(&d);
        assert_eq!(s["entities"], before["entities"], "{extra}");
        assert_eq!(s["dimensions"], before["dimensions"], "{extra}");
    }
}

#[test]
fn a_construction_printable_circle_makes_no_profile() {
    let mut d = with_sketch();
    let m = printable(&mut d, json!({"diameter": 12, "construction": true}));
    let s = sketch(&d);
    for c in [&m.arc, &m.right, &m.left] {
        assert_eq!(entity(&s, c)["construction"], true, "{c}");
    }
    assert_eq!(s["regions"].as_array().unwrap().len(), 0, "{s}");
}

#[test]
fn an_existing_point_is_the_centre() {
    let mut d = with_sketch();
    let added = command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [5, 7]}),
    );
    let point = added["entities"][0].as_str().unwrap().to_owned();
    let m = printable(&mut d, json!({"center": point, "diameter": 8}));
    let s = sketch(&d);
    assert_eq!(entity(&s, &m.arc)["center"], point.as_str());
    check_shape(&s, &m, 8.0, PI / 2.0);
}

/// On a vertical sketch oriented upright (its +Y the design's +Z, up from
/// a print bed on XY), the tip points up, and the profile cuts a bore
/// through a block along the horizontal Y.
#[test]
fn an_upright_vertical_sketch_cuts_a_horizontal_bore_with_the_tip_up() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -20], "width": 40, "height": 40}),
    );
    let block = sketch_of(&d, "F1")["regions"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": block}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "xz", "upright": true}),
    );
    let result = command(
        &mut d,
        json!({"cmd": "sketch.printable_circle", "sketch": "F3", "center": [0, 15],
               "diameter": 12, "cap_angle": "120 deg"}),
    );
    let s = sketch_of(&d, "F3");
    let y = &s["frame"]["y_axis"];
    assert!(
        (0..3).all(|i| (y[i].as_f64().unwrap() - [0.0, 0.0, 1.0][i]).abs() < 1e-9),
        "the sketch's +Y is up: {y}"
    );
    let right = entity(&s, result["made"][1].as_str().unwrap());
    let tip = xy(&right["geometry"]["start"]);
    assert!(tip[1] > 15.0 + 6.0, "the tip points up: {tip:?}");
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{s}");
    let key = regions[0]["key"].as_str().unwrap().to_owned();
    let cut = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F3", "region": key}],
               "extent": {"type": "through_all"}, "operation": "cut"}}),
    );
    assert!(cut["error"].is_null(), "{cut}");
}

// ---------------------------------------------------------------------------
// Rotation (mitcad#5821, GitHub mitcad/Mitcad#1824): the whole shape turned
// about its centre, counter-clockwise from the sketch's +Y, its direction
// held by Vertical or Horizontal along an axis and by a driving angle
// dimension from the sketch's y axis otherwise.

/// The rotations the ticket names, in degrees, and what holds each: up,
/// left, right, down and two oblique ones.
const TURNS: [(f64, &str); 6] = [
    (0.0, "vertical"),
    (90.0, "horizontal"),
    (-90.0, "horizontal"),
    (180.0, "vertical"),
    (30.0, "angle"),
    (-135.0, "angle"),
];

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

fn xyz(v: &Value) -> [f64; 3] {
    [
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    ]
}

/// A turned printable circle as the sketch has it: a closed loop of the arc
/// and the two flanks sharing their points, each flank tangent to the arc,
/// the tip `rotation` (radians) counter-clockwise from +Y of the centre at
/// `r / sin(angle / 2)`, the shape mirrored about the axis with the right
/// flank on the right looking from the centre to the tip, `angle` between
/// the flanks, the major arc, one profile of the expected area and the two
/// driving dimensions of these values. Gives the centre and the tip.
#[track_caller]
fn check_turned(s: &Value, m: &Made, d: f64, angle: f64, rotation: f64) -> ([f64; 2], [f64; 2]) {
    let (r, half) = (d / 2.0, angle / 2.0);
    let arc = entity(s, &m.arc);
    let right = entity(s, &m.right);
    let left = entity(s, &m.left);
    assert_eq!(right["start"], left["start"], "one tip: {right} {left}");
    assert_eq!(arc["end"], right["end"], "{arc} {right}");
    assert_eq!(arc["start"], left["end"], "{arc} {left}");
    let g = &arc["geometry"];
    let center = xy(&g["center"]);
    assert!(close(g["radius"].as_f64().unwrap(), r), "{g}");
    let tip = xy(&right["geometry"]["start"]);
    let (tr, tl) = (xy(&right["geometry"]["end"]), xy(&left["geometry"]["end"]));
    let degrees = rotation.to_degrees();
    let reach = r / half.sin();
    let u = [-rotation.sin(), rotation.cos()];
    let want = [center[0] + reach * u[0], center[1] + reach * u[1]];
    assert!(near(tip, want), "{degrees}°: tip {tip:?}, want {want:?}");
    assert!(
        dot(sub(tip, tr), sub(tr, center)).abs() < 1e-6,
        "{degrees}°: {right}"
    );
    assert!(
        dot(sub(tip, tl), sub(tl, center)).abs() < 1e-6,
        "{degrees}°: {left}"
    );
    // Mirrored about the axis; the right flank to the right of it.
    let to_right = [u[1], -u[0]];
    let (vr, vl) = (sub(tr, center), sub(tl, center));
    assert!(close(dot(vr, u), dot(vl, u)), "{degrees}°: {tr:?} {tl:?}");
    assert!(close(dot(vr, to_right), -dot(vl, to_right)), "{degrees}°");
    assert!(
        dot(vr, to_right) > 0.0,
        "{degrees}°: the right flank is right"
    );
    let (a, b) = (sub(tr, tip), sub(tl, tip));
    let between = (dot(a, b) / (length(a) * length(b))).acos();
    assert!(
        close(between, angle),
        "{degrees}°: {}°",
        between.to_degrees()
    );
    let sweep = (g["end_angle"].as_f64().unwrap() - g["start_angle"].as_f64().unwrap())
        .rem_euclid(2.0 * PI);
    assert!(
        close(sweep, PI + angle),
        "{degrees}°: sweep {}°",
        sweep.to_degrees()
    );
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{degrees}°: {regions:?}");
    let got = regions[0]["area"].as_f64().unwrap().abs();
    assert!(close(got, area(r, angle)), "{degrees}°: area {got}");
    let k_d = dimension(s, &m.diameter);
    assert!(close(k_d["measured"].as_f64().unwrap(), d), "{k_d}");
    let k_a = dimension(s, &m.cap_angle);
    assert!(close(k_a["measured"].as_f64().unwrap(), angle), "{k_a}");
    (center, tip)
}

/// What holds the construction axis (from the centre to the tip) of a
/// rotation of `rotation` radians: Vertical or Horizontal alone (`hold`
/// "vertical" or "horizontal"), or ("angle") only the rotation's driving
/// angle dimension from the sketch's y axis to the axis, of the rotation's
/// size within a half turn.
#[track_caller]
fn check_hold(s: &Value, m: &Made, rotation: f64, hold: &str) {
    let center = entity(s, &m.arc)["center"].clone();
    // The shape's own axis; the sketch's y axis (an `axis` entity) starts
    // at the centre too when the centre is held on the origin point.
    let axes: Vec<&Value> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| {
            e["type"] == "line"
                && e["construction"] == true
                && e["start"] == center
                && e["axis"].is_null()
        })
        .collect();
    assert_eq!(axes.len(), 1, "one axis from the centre: {s}");
    let axis = &axes[0]["id"];
    let on_axis = |kind: &str| {
        s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["type"] == kind && c["line"] == *axis)
            .count()
    };
    let angles: Vec<&Value> = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|k| k["a"] == *axis || k["b"] == *axis)
        .collect();
    let degrees = rotation.to_degrees();
    match hold {
        "vertical" | "horizontal" => {
            assert_eq!(on_axis(hold), 1, "{degrees}°: {}", s["constraints"]);
            assert_eq!(on_axis("vertical") + on_axis("horizontal"), 1, "{degrees}°");
            assert!(angles.is_empty(), "{degrees}°: {angles:?}");
            assert!(m.rotation.is_none(), "{degrees}°: {:?}", m.rotation);
        }
        _ => {
            assert_eq!(on_axis("vertical") + on_axis("horizontal"), 0, "{degrees}°");
            assert_eq!(angles.len(), 1, "{degrees}°: {}", s["dimensions"]);
            let k = angles[0];
            assert_eq!(
                Some(k["id"].as_str().unwrap()),
                m.rotation.as_deref(),
                "{k}"
            );
            assert_eq!(k["type"], "angle", "{k}");
            assert_eq!(k["b"], *axis, "{k}");
            let from = entity(s, k["a"].as_str().unwrap());
            assert_eq!(from["axis"], "y", "from the sketch's y axis: {from}");
            assert!(k["driven"] != true, "{k}");
            let within = rotation - (rotation / (2.0 * PI)).round() * 2.0 * PI;
            assert!(
                close(k["measured"].as_f64().unwrap(), within.abs()),
                "{degrees}°: {k}"
            );
        }
    }
}

/// The ticket's case at Ø12 mm and 120°: 0°, +90° (left), −90° (right),
/// 180° (down) and oblique ones, each on a horizontal sketch, an upright
/// vertical one and a sketch on YZ. The tip lies where the rotation puts it
/// about the picked centre in the sketch, whose axes are the plane's, the
/// shape stays a closed symmetric tangent loop with one profile, and only
/// the centre's two degrees of freedom are left, nothing redundant.
#[test]
fn a_rotation_turns_the_tip_about_the_centre_on_any_sketch_plane() {
    // Each plane with the sketch's x and y axes in the design: an upright
    // sketch on XZ is seen from the front, its y up along Z.
    for (plane, x_axis, y_axis) in [
        (json!({}), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        (
            json!({"plane": "xz", "upright": true}),
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        ),
        (json!({"plane": "yz"}), [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
    ] {
        for (degrees, hold) in TURNS {
            let mut d = Document::new(MockKernel::default());
            let mut create = json!({"cmd": "sketch.create"});
            for (k, v) in plane.as_object().unwrap() {
                create[k] = v.clone();
            }
            command(&mut d, create);
            let rotation = degrees.to_radians();
            let m = printable(
                &mut d,
                json!({"center": [4, -3], "diameter": 12, "cap_angle": "120 deg",
                       "rotation": format!("{degrees} deg")}),
            );
            let s = sketch(&d);
            let (center, _) = check_turned(&s, &m, 12.0, 120f64.to_radians(), rotation);
            assert!(near(center, [4.0, -3.0]), "{plane} {degrees}°: {center:?}");
            check_hold(&s, &m, rotation, hold);
            check_only_the_centre_free(&s);
            // The sketch lies in the design as its plane does.
            for (name, want) in [("x_axis", x_axis), ("y_axis", y_axis)] {
                let got = xyz(&s["frame"][name]);
                assert!(
                    (0..3).all(|i| (got[i] - want[i]).abs() < 1e-6),
                    "{plane} {degrees}°: {name} {got:?}, want {want:?}"
                );
            }
        }
    }
}

/// A rotation given as a number is in radians, as the cap angle's is; a
/// rotation of 0 is the shape without one.
#[test]
fn a_rotation_as_a_number_is_in_radians() {
    for (rotation, hold) in [
        (-PI / 2.0, "horizontal"),
        (0.0, "vertical"),
        (PI / 4.0, "angle"),
        (-2.5, "angle"),
    ] {
        let mut d = with_sketch();
        let m = printable(
            &mut d,
            json!({"diameter": 12, "cap_angle": "120 deg", "rotation": rotation}),
        );
        let s = sketch(&d);
        check_turned(&s, &m, 12.0, 120f64.to_radians(), rotation);
        check_hold(&s, &m, rotation, hold);
        check_only_the_centre_free(&s);
    }
}

/// Around `changed_values_keep_a_closed_symmetric_tangent_loop`: on a turned
/// shape a new Cap Angle and a new Diameter keep the direction, the
/// tangent joins, the symmetry and the one profile.
#[test]
fn changed_values_keep_the_turned_direction_and_a_closed_symmetric_tangent_loop() {
    for (degrees, hold) in TURNS {
        let rotation = degrees.to_radians();
        let mut d = with_sketch();
        let m = printable(
            &mut d,
            json!({"diameter": 12, "cap_angle": "120 deg", "rotation": format!("{degrees} deg")}),
        );
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": m.cap_angle, "value": "90 deg"}),
        );
        let s = sketch(&d);
        check_turned(&s, &m, 12.0, PI / 2.0, rotation);
        check_hold(&s, &m, rotation, hold);
        check_only_the_centre_free(&s);
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": m.diameter, "value": 20}),
        );
        let s = sketch(&d);
        check_turned(&s, &m, 20.0, PI / 2.0, rotation);
        check_hold(&s, &m, rotation, hold);
        check_only_the_centre_free(&s);
    }
}

/// A centre held on the sketch's origin point (a snapped centre) stays put
/// while a turned shape's values change, and the shape is fully defined;
/// a new rotation value turns it there.
#[test]
fn a_held_centre_stays_put_under_a_turned_shape() {
    for (degrees, hold) in [(-90.0, "horizontal"), (30.0, "angle")] {
        let rotation = f64::to_radians(degrees);
        let mut d = with_sketch();
        let origin = command(
            &mut d,
            json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "origin"}),
        )["entity"]
            .as_str()
            .unwrap()
            .to_owned();
        let m = printable(
            &mut d,
            json!({"center": origin, "diameter": 12, "cap_angle": "120 deg",
                   "rotation": format!("{degrees} deg")}),
        );
        for (dimension, value, diameter, angle) in [
            (&m.cap_angle, json!("90 deg"), 12.0, PI / 2.0),
            (&m.diameter, json!(20), 20.0, PI / 2.0),
        ] {
            command(
                &mut d,
                json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension, "value": value}),
            );
            let s = sketch(&d);
            let (center, _) = check_turned(&s, &m, diameter, angle, rotation);
            check_hold(&s, &m, rotation, hold);
            assert_eq!(entity(&s, &m.arc)["center"], origin.as_str());
            assert!(near(center, [0.0, 0.0]), "{center:?}");
            assert_eq!(s["dof"], 0, "{s}");
            for key in ["redundant", "conflicts"] {
                assert!(
                    s[key].as_array().is_none_or(Vec::is_empty),
                    "{key}: {}",
                    s[key]
                );
            }
        }
        if let Some(turn) = &m.rotation {
            command(
                &mut d,
                json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": turn, "value": "60 deg"}),
            );
            let s = sketch(&d);
            let (center, _) = check_turned(&s, &m, 20.0, PI / 2.0, 60f64.to_radians());
            assert!(near(center, [0.0, 0.0]), "{center:?}");
        }
    }
}

/// A rotation that names a parameter follows it, clockwise ones too, and
/// the turned shape survives save and reopen.
#[test]
fn a_rotation_follows_its_parameter_and_survives_save_and_reopen() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "tilt", "expression": "30 deg"}),
    );
    let ccw = printable(
        &mut d,
        json!({"center": [-20, 0], "diameter": 12, "cap_angle": "120 deg", "rotation": "tilt"}),
    );
    let cw = printable(
        &mut d,
        json!({"center": [20, 0], "diameter": 12, "cap_angle": "120 deg", "rotation": "-tilt"}),
    );
    let check = |doc: &Document<MockKernel>, degrees: f64| {
        let s = sketch(doc);
        // Two shapes: one profile each.
        assert_eq!(s["regions"].as_array().unwrap().len(), 2, "{s}");
        for (m, sign) in [(&ccw, 1.0), (&cw, -1.0)] {
            let r = 6.0;
            let tip = xy(&entity(&s, &m.right)["geometry"]["start"]);
            let center = xy(&entity(&s, &m.arc)["geometry"]["center"]);
            let turn = sign * f64::to_radians(degrees);
            let reach = r / 60f64.to_radians().sin();
            let want = [
                center[0] - reach * turn.sin(),
                center[1] + reach * turn.cos(),
            ];
            assert!(near(tip, want), "{degrees}° ({sign}): {tip:?} != {want:?}");
            assert!(m.rotation.is_some());
        }
        assert_eq!(s["dof"], 4, "two free centres: {s}");
        for key in ["redundant", "conflicts"] {
            assert!(
                s[key].as_array().is_none_or(Vec::is_empty),
                "{key}: {}",
                s[key]
            );
        }
    };
    check(&d, 30.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "tilt", "expression": "50 deg"}),
    );
    check(&d, 50.0);
    let again = reopened(&d);
    check(&again, 50.0);
}

/// One undo takes a turned shape back whole, with the sketch y axis its
/// angle dimension made; redo brings it again.
#[test]
fn one_undo_takes_a_turned_shape_back_and_redo_brings_it_again() {
    for (degrees, hold) in [(30.0, "angle"), (180.0, "vertical")] {
        let rotation = f64::to_radians(degrees);
        let mut d = with_sketch();
        let before = sketch(&d);
        let m = printable(
            &mut d,
            json!({"diameter": 12, "cap_angle": "120 deg", "rotation": format!("{degrees} deg")}),
        );
        assert_eq!(d.undo_label(), Some("Add Printable Circle to Sketch1"));
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert_eq!(s["entities"], before["entities"]);
        assert_eq!(s["constraints"], before["constraints"]);
        assert_eq!(s["dimensions"], before["dimensions"]);
        command(&mut d, json!({"cmd": "redo"}));
        let s = sketch(&d);
        check_turned(&s, &m, 12.0, 120f64.to_radians(), rotation);
        check_hold(&s, &m, rotation, hold);
    }
}

/// An invalid rotation, or a valid one with an invalid other value, adds
/// nothing.
#[test]
fn an_invalid_rotation_adds_nothing() {
    let mut d = with_sketch();
    let before = sketch(&d);
    for (extra, words) in [
        (
            json!({"diameter": 12, "rotation": "nosuch"}),
            "unknown parameter nosuch",
        ),
        (
            json!({"diameter": 12, "rotation": "12 mm"}),
            "expected angle, found length",
        ),
        (
            json!({"diameter": 12, "rotation": "30 deg +"}),
            "found the end of the expression",
        ),
        (
            json!({"diameter": 0, "rotation": "30 deg"}),
            "the diameter must be more than 0 mm",
        ),
        (
            json!({"diameter": 12, "cap_angle": "180 deg", "rotation": "30 deg"}),
            "the cap angle must be more than 0° and less than 180°",
        ),
    ] {
        let mut cmd = json!({"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0]});
        for (k, v) in extra.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        let error = rejected(&mut d, cmd);
        assert!(error.contains(words), "{extra}: {error}");
        let s = sketch(&d);
        assert_eq!(s["entities"], before["entities"], "{extra}");
        assert_eq!(s["constraints"], before["constraints"], "{extra}");
        assert_eq!(s["dimensions"], before["dimensions"], "{extra}");
    }
}

/// A turned construction outline still makes no profile.
#[test]
fn a_turned_construction_outline_makes_no_profile() {
    let mut d = with_sketch();
    let m = printable(
        &mut d,
        json!({"diameter": 12, "construction": true, "rotation": "30 deg"}),
    );
    let s = sketch(&d);
    for c in [&m.arc, &m.right, &m.left] {
        assert_eq!(entity(&s, c)["construction"], true, "{c}");
    }
    assert_eq!(s["regions"].as_array().unwrap().len(), 0, "{s}");
}

/// On an upright vertical sketch a turned profile, its values changed,
/// still cuts a horizontal bore with its tip where the rotation puts it.
#[test]
fn a_turned_profile_cuts_a_bore_after_its_values_change() {
    for degrees in [-90.0, 30.0] {
        let rotation = f64::to_radians(degrees);
        let mut d = Document::new(MockKernel::default());
        command(&mut d, json!({"cmd": "sketch.create"}));
        command(
            &mut d,
            json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -20], "width": 40, "height": 40}),
        );
        let block = sketch_of(&d, "F1")["regions"][0]["key"]
            .as_str()
            .unwrap()
            .to_owned();
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "extrude",
                   "profiles": [{"sketch": "F1", "region": block}],
                   "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
        );
        command(
            &mut d,
            json!({"cmd": "sketch.create", "plane": "xz", "upright": true}),
        );
        let result = command(
            &mut d,
            json!({"cmd": "sketch.printable_circle", "sketch": "F3", "center": [0, 15],
                   "diameter": 12, "cap_angle": "120 deg", "rotation": format!("{degrees} deg")}),
        );
        let cap_angle = result["dimensions"][1].as_str().unwrap().to_owned();
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F3", "dimension": cap_angle, "value": "100 deg"}),
        );
        let s = sketch_of(&d, "F3");
        let right = entity(&s, result["made"][1].as_str().unwrap());
        let arc = entity(&s, result["made"][0].as_str().unwrap());
        let tip = xy(&right["geometry"]["start"]);
        let center = xy(&arc["geometry"]["center"]);
        let reach = 6.0 / 50f64.to_radians().sin();
        let want = [
            center[0] - reach * rotation.sin(),
            center[1] + reach * rotation.cos(),
        ];
        assert!(near(tip, want), "{degrees}°: {tip:?} != {want:?}");
        let regions = s["regions"].as_array().unwrap();
        assert_eq!(regions.len(), 1, "{s}");
        let key = regions[0]["key"].as_str().unwrap().to_owned();
        let cut = command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "extrude",
                   "profiles": [{"sketch": "F3", "region": key}],
                   "extent": {"type": "through_all"}, "operation": "cut"}}),
        );
        assert!(cut["error"].is_null(), "{degrees}°: {cut}");
    }
}
