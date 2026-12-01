// SPDX-License-Identifier: MIT
//! Sketch Scale's Angle (mitcad#2811, GitHub mitcad/Mitcad#802):
//! `sketch.scale` with `angle` scales and turns the selection about the
//! same point in one edit; its horizontal and vertical constraints turn by
//! Move/Copy's rotation rules; `dimensions` and `copy` work as without a
//! turn; an angle of 0 is the scale alone.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn find<'a>(list: &'a Value, id: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {list}"))
}

/// Where a point is.
fn at(s: &Value, point: &str) -> [f64; 2] {
    let p = &find(&s["entities"], point)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn start(s: &Value, line: &str) -> String {
    find(&s["entities"], line)["start"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn end(s: &Value, line: &str) -> String {
    find(&s["entities"], line)["end"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn length(s: &Value, line: &str) -> f64 {
    let a = at(s, &start(s, line));
    let b = at(s, &end(s, line));
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// A line's direction from its start to its end, radians.
fn direction(s: &Value, line: &str) -> f64 {
    let a = at(s, &start(s, line));
    let b = at(s, &end(s, line));
    (b[1] - a[1]).atan2(b[0] - a[0])
}

fn measured(s: &Value, dimension: &str) -> f64 {
    find(&s["dimensions"], dimension)["measured"]
        .as_f64()
        .unwrap()
}

fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-6, "{what}: {a}, expected {b}");
}

fn near2(a: [f64; 2], b: [f64; 2], what: &str) {
    assert!(
        (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6,
        "{what}: {a:?}, expected {b:?}"
    );
}

fn strings(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect()
}

/// The types of the sketch's constraints or dimensions.
fn types(s: &Value, field: &str) -> Vec<String> {
    s[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap().to_owned())
        .collect()
}

fn count(types: &[String], wanted: &str) -> usize {
    types.iter().filter(|t| *t == wanted).count()
}

/// The messages a person reads.
fn shown(result: &Value) -> String {
    result["note_messages"].to_string()
}

/// `center + factor · turn(p − center)`.
fn mapped(p: [f64; 2], center: [f64; 2], factor: f64, angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    let d = [p[0] - center[0], p[1] - center[1]];
    [
        center[0] + factor * (c * d[0] - s * d[1]),
        center[1] + factor * (s * d[0] + c * d[1]),
    ]
}

/// Sketch1 with two rectangles, each held horizontal and vertical: A from
/// (10, 10) to (20, 15), its width (10 mm) and, with `height`, its height
/// (5 mm) dimensioned; B from (40, 10) to (50, 15), its width dimensioned.
/// The lines of a rectangle: bottom, right, top, left.
struct Two {
    d: Document<MockKernel>,
    a: Vec<String>,
    b: Vec<String>,
    width: String,
    height: Option<String>,
    b_width: String,
}

fn rectangle(d: &mut Document<MockKernel>, a: [f64; 2], b: [f64; 2]) -> Vec<String> {
    let made = command(
        d,
        json!({"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point", "a": a, "b": b}),
    );
    strings(&made["made"])
}

fn dimension(d: &mut Document<MockKernel>, line: &str, value: f64) -> String {
    let added = command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": line}, "value": value}),
    );
    added["dimensions"][0].as_str().unwrap().to_owned()
}

fn two_rectangles(height: bool) -> Two {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let a = rectangle(&mut d, [10.0, 10.0], [20.0, 15.0]);
    let b = rectangle(&mut d, [40.0, 10.0], [50.0, 15.0]);
    let width = dimension(&mut d, &a[0], 10.0);
    let height = height.then(|| dimension(&mut d, &a[1], 5.0));
    let b_width = dimension(&mut d, &b[0], 10.0);
    Two {
        d,
        a,
        b,
        width,
        height,
        b_width,
    }
}

/// B as it was drawn.
fn b_untouched(s: &Value, two: &Two) {
    near2(at(s, &start(s, &two.b[0])), [40.0, 10.0], "B's corner");
    near2(at(s, &end(s, &two.b[1])), [50.0, 15.0], "B's far corner");
    near(measured(s, &two.b_width), 10.0, "B's width dimension");
}

/// `sketch.scale` of rectangle A's lines; `center` left out with None.
fn scale_a(two: &Two, factor: f64, angle: Option<f64>, center: Option<&str>) -> Value {
    let mut cmd = json!({"cmd": "sketch.scale", "sketch": "F1", "entities": two.a,
                         "factor": factor});
    if let Some(angle) = angle {
        cmd["angle"] = json!(angle);
    }
    if let Some(center) = center {
        cmd["center"] = json!(center);
    }
    cmd
}

#[test]
fn an_angle_of_zero_is_the_scale_alone() {
    let mut without = two_rectangles(true);
    let mut zero = two_rectangles(true);
    let corner = start(&sketch(&without.d), &without.a[0]);
    let cmd = scale_a(&without, 2.0, None, Some(&corner));
    let plain = command(&mut without.d, cmd);
    let cmd = scale_a(&zero, 2.0, Some(0.0), Some(&corner));
    let turned = command(&mut zero.d, cmd);
    assert_eq!(plain["notes"], turned["notes"], "the same notes");
    let (a, b) = (sketch(&without.d), sketch(&zero.d));
    assert_eq!(a["entities"], b["entities"], "the same geometry");
    assert_eq!(a["constraints"], b["constraints"], "the same constraints");
    assert_eq!(a["dimensions"], b["dimensions"], "the same dimensions");
    near(length(&b, &zero.a[0]), 20.0, "A's width doubled");
    near(
        measured(&b, &zero.width),
        20.0,
        "A's width dimension doubled",
    );
}

#[test]
fn three_quarters_and_thirty_degrees_about_a_corner_in_one_edit() {
    let mut two = two_rectangles(true);
    let s = sketch(&two.d);
    let corner = start(&s, &two.a[0]);
    let far = end(&s, &two.a[1]);
    let right = end(&s, &two.a[0]);
    near2(at(&s, &far), [20.0, 15.0], "A's far corner");

    let cmd = scale_a(&two, 0.75, Some(FRAC_PI_6), Some(&corner));
    let result = command(&mut two.d, cmd);
    // The constraints that held A to the axes turned by the rotation
    // rules, said in the notes the panel shows.
    assert!(
        shown(&result).contains(
            "the rotation turned 4 constraints off the sketch's axes: their lines held \
             parallel or perpendicular to the first line instead"
        ),
        "{result}"
    );
    let s = sketch(&two.d);
    near2(at(&s, &corner), [10.0, 10.0], "the base point stays");
    near2(
        at(&s, &right),
        mapped([20.0, 10.0], [10.0, 10.0], 0.75, FRAC_PI_6),
        "A's right corner",
    );
    near2(
        at(&s, &far),
        mapped([20.0, 15.0], [10.0, 10.0], 0.75, FRAC_PI_6),
        "A's far corner",
    );
    near(length(&s, &two.a[0]), 7.5, "A's width");
    near(length(&s, &two.a[1]), 3.75, "A's height");
    near(direction(&s, &two.a[0]), FRAC_PI_6, "A's bottom turned");
    // Scale with Geometry: the dimensions scaled with it.
    near(measured(&s, &two.width), 7.5, "A's width dimension");
    near(
        measured(&s, two.height.as_ref().unwrap()),
        3.75,
        "A's height dimension",
    );
    // A's horizontal and vertical constraints became parallel and
    // perpendicular ones; B keeps its own.
    let constraints = types(&s, "constraints");
    assert_eq!(count(&constraints, "horizontal"), 2, "{constraints:?}");
    assert_eq!(count(&constraints, "vertical"), 2, "{constraints:?}");
    assert_eq!(count(&constraints, "parallel"), 1, "{constraints:?}");
    assert_eq!(count(&constraints, "perpendicular"), 2, "{constraints:?}");
    b_untouched(&s, &two);

    // One undo step restores the original.
    command(&mut two.d, json!({"cmd": "undo"}));
    let s = sketch(&two.d);
    near2(at(&s, &far), [20.0, 15.0], "undone: the far corner");
    near(length(&s, &two.a[0]), 10.0, "undone: the width");
    near(
        measured(&s, &two.width),
        10.0,
        "undone: the width dimension",
    );
    let constraints = types(&s, "constraints");
    assert_eq!(count(&constraints, "horizontal"), 4, "{constraints:?}");
    assert_eq!(count(&constraints, "vertical"), 4, "{constraints:?}");
}

#[test]
fn a_quarter_turn_about_the_origin_swaps_horizontal_and_vertical() {
    let mut two = two_rectangles(true);
    let s = sketch(&two.d);
    let corner = start(&s, &two.a[0]);
    let far = end(&s, &two.a[1]);
    let constraints = s["constraints"].as_array().unwrap().len();

    // No center: the sketch origin.
    let cmd = scale_a(&two, 0.75, Some(FRAC_PI_2), None);
    command(&mut two.d, cmd);
    let s = sketch(&two.d);
    near2(at(&s, &corner), [-7.5, 7.5], "A's corner about the origin");
    near2(
        at(&s, &far),
        [-11.25, 15.0],
        "A's far corner about the origin",
    );
    near(length(&s, &two.a[0]), 7.5, "A's width");
    near(measured(&s, &two.width), 7.5, "A's width dimension");
    // A's bottom is now held vertical, its sides horizontal; nothing
    // removed.
    assert_eq!(
        s["constraints"].as_array().unwrap().len(),
        constraints,
        "{}",
        s["constraints"]
    );
    let bottom = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["line"] == two.a[0].as_str())
        .unwrap_or_else(|| panic!("no constraint on A's bottom in {}", s["constraints"]));
    assert_eq!(bottom["type"], "vertical", "{bottom}");
    b_untouched(&s, &two);
}

#[test]
fn kept_values_hold_while_the_rest_scales_and_turns() {
    // The width alone kept: it stays 10 mm, the height scales to 3.75 mm,
    // and the rectangle turns by 30 degrees about its corner.
    let mut two = two_rectangles(false);
    let corner = start(&sketch(&two.d), &two.a[0]);
    let mut cmd = scale_a(&two, 0.75, Some(FRAC_PI_6), Some(&corner));
    cmd["dimensions"] = json!("keep");
    let result = command(&mut two.d, cmd);
    assert!(
        shown(&result).contains("off the sketch's axes"),
        "the turned constraints said: {result}"
    );
    let s = sketch(&two.d);
    near(length(&s, &two.a[0]), 10.0, "A's width kept");
    near(measured(&s, &two.width), 10.0, "A's width dimension kept");
    near(length(&s, &two.a[1]), 3.75, "A's height scaled");
    let turned = direction(&s, &two.a[0]);
    assert!(
        (turned - FRAC_PI_6).abs() <= 1e-4,
        "A's bottom turned by 30 degrees: {turned}"
    );
    b_untouched(&s, &two);
}

#[test]
fn create_copy_scales_and_turns_the_copy_and_leaves_the_selection() {
    let mut two = two_rectangles(true);
    let s = sketch(&two.d);
    let corner = start(&s, &two.a[0]);
    let far = end(&s, &two.a[1]);
    let mut cmd = scale_a(&two, 0.75, Some(FRAC_PI_6), Some(&corner));
    cmd["copy"] = json!(true);
    let made = strings(&command(&mut two.d, cmd)["made"]);
    assert_eq!(made.len(), 4, "{made:?}");
    let s = sketch(&two.d);
    near(length(&s, &two.a[0]), 10.0, "A stays");
    near2(at(&s, &far), [20.0, 15.0], "A's far corner stays");
    near(measured(&s, &two.width), 10.0, "A's width dimension stays");
    near(length(&s, &made[0]), 7.5, "the copy's width");
    near(length(&s, &made[1]), 3.75, "the copy's height");
    near(direction(&s, &made[0]), FRAC_PI_6, "the copy turned");
    near2(
        at(&s, &start(&s, &made[0])),
        [10.0, 10.0],
        "the copy's corner at the base point",
    );
    near2(
        at(&s, &end(&s, &made[1])),
        mapped([20.0, 15.0], [10.0, 10.0], 0.75, FRAC_PI_6),
        "the copy's far corner",
    );
    // The turned copy is not held horizontal or vertical, as Move/Copy's
    // turned copies; A and B keep theirs.
    let constraints = types(&s, "constraints");
    assert_eq!(count(&constraints, "horizontal"), 4, "{constraints:?}");
    assert_eq!(count(&constraints, "vertical"), 4, "{constraints:?}");
    b_untouched(&s, &two);
}

#[test]
fn a_free_text_turns_with_its_place_about_the_base_point() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let circle = strings(
        &command(
            &mut d,
            json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                   "center": [10, 0], "radius": 5}),
        )["made"],
    )[0]
    .clone();
    let text = strings(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "A", "at": [10, 10],
                   "height": 2}),
        )["texts"],
    )[0]
    .clone();
    let center = find(&sketch(&d)["entities"], &circle)["center"]
        .as_str()
        .unwrap()
        .to_owned();

    command(
        &mut d,
        json!({"cmd": "sketch.scale", "sketch": "F1", "entities": [circle, text],
               "factor": 1.5, "center": center, "angle": FRAC_PI_2}),
    );
    let s = sketch(&d);
    near(
        find(&s["entities"], &circle)["radius"].as_f64().unwrap(),
        7.5,
        "radius",
    );
    near2(at(&s, &center), [10.0, 0.0], "the center stays");
    let t = find(&s["texts"], &text);
    near(t["height"].as_f64().unwrap(), 3.0, "text height");
    near2(
        [t["at"][0].as_f64().unwrap(), t["at"][1].as_f64().unwrap()],
        [-5.0, 0.0],
        "text place turned",
    );
    near(t["angle"].as_f64().unwrap(), FRAC_PI_2, "text turned");
}
