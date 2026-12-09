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
    assert_eq!(dimensions.len(), 2, "{result}");
    Made {
        arc: made[0].clone(),
        right: made[1].clone(),
        left: made[2].clone(),
        diameter: dimensions[0].as_str().unwrap().to_owned(),
        cap_angle: dimensions[1].as_str().unwrap().to_owned(),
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
