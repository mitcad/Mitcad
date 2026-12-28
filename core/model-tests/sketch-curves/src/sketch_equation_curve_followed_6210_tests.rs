// SPDX-License-Identifier: MIT
//! An Equation Curve after a change of a parameter alone, with no edit of
//! its sketch (mitcad#6210), through the JSON api: the stored definition
//! keeps the curve as the last edit left it, and what reads the sketch reads
//! the curve as it is drawn now: a copy pasted into another sketch, the copy
//! into a drawing with its base point, a double-click's loop, the conversion
//! to a 3D sketch, and the offsets of the curve, made again or only moved.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::EntityUid;
use mitcad_model::sketch::{EntityKind, Ref};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let result = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

fn entity<'a>(entities: &'a Value, id: &str) -> &'a Value {
    entities
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {entities}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

/// The curve's height at `x` with `h` mm: from (0, h) to (10, 2 h).
fn height(h: f64, x: f64) -> f64 {
    h * (1.0 + x * x / 100.0)
}

/// The points of the one Equation Curve sketch F1 stores.
fn stored(doc: &Document<MockKernel>) -> Vec<[f64; 2]> {
    let FeatureDef::Sketch(def) = &doc.feature("F1".parse().unwrap()).unwrap().def else {
        panic!("F1 is not a sketch");
    };
    let at = |id: &EntityUid| match def.entity(*id).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => *at,
        other => panic!("{id:?} is no point: {other:?}"),
    };
    match def.entity(def.equations[0].curve).map(|e| &e.kind) {
        Some(EntityKind::FittedSpline { points, .. }) => points.iter().map(at).collect(),
        other => panic!("no equation curve: {other:?}"),
    }
}

/// `points` lie on the curve with `h` mm, its ends at 0 and 10.
#[track_caller]
fn drawn_with(points: &[[f64; 2]], h: f64) {
    assert!(points.len() >= 8, "{points:?}");
    for p in points {
        assert!(near(*p, [p[0], height(h, p[0])]), "{p:?} with h = {h}");
    }
    assert!(near(points[0], [0.0, h]), "{points:?}");
    assert!(
        near(points[points.len() - 1], [10.0, 2.0 * h]),
        "{points:?}"
    );
}

/// Sketch F1 with the Equation Curve of the parameter `h`, drawn with 4 mm,
/// and what made it.
fn design() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "4 mm"}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "h * (1 + x^2 / 100)",
               "start": 0, "end": 10}),
    );
    drawn_with(&stored(&doc), 4.0);
    (doc, made)
}

/// `h` set to 8 mm, the stored curve still the one of 4 mm.
fn change(doc: &mut Document<MockKernel>) {
    set(doc, "h", "8 mm");
    drawn_with(&stored(doc), 4.0);
}

/// The reported case: the copy is the curve as it is drawn now, its base
/// point with it.
#[test]
fn a_copy_is_the_curve_as_drawn_after_a_parameter_change() {
    let (mut doc, made) = design();
    change(&mut doc);
    let copied = query(
        &doc,
        json!({"query": "sketch_fragment", "sketch": "F1", "items": [made["curve"]]}),
    );
    assert!(near(xy(&copied["base"]), [0.0, 8.0]), "{copied}");
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.paste", "sketch": "F2", "fragment": copied["fragment"]}),
    );
    let pasted = sketch(&doc, "F2");
    let curve = pasted["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "fitted_spline")
        .unwrap_or_else(|| panic!("no curve in {pasted}"));
    let points: Vec<[f64; 2]> = names(&curve["points"])
        .iter()
        .map(|p| xy(&entity(&pasted["entities"], p)["at"]))
        .collect();
    drawn_with(&points, 8.0);
}

/// Copied into a drawing with a line from its start: both land at the place
/// asked, by the start as it is now.
#[test]
fn a_copy_into_a_drawing_takes_its_base_point_from_the_curve_as_drawn() {
    let (mut doc, made) = design();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": made["points"][0],
               "end": [-5, 0]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    change(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1",
               "items": [line["made"][0], made["curve"]], "at": [100, 100]}),
    );
    let found = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    let of = |kind: &str| {
        found["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["type"] == kind)
            .unwrap_or_else(|| panic!("no {kind} in {found}"))
    };
    let line = of("LINE");
    assert!(near(xy(&line["start"]), [100.0, 100.0]), "{line}");
    assert!(near(xy(&line["end"]), [95.0, 92.0]), "{line}");
    let control = of("SPLINE")["control"].as_array().unwrap().clone();
    assert!(near(xy(&control[0]), [100.0, 100.0]), "{control:?}");
    assert!(
        near(xy(&control[control.len() - 1]), [110.0, 108.0]),
        "{control:?}"
    );
}

/// The sketch turned into a 3D sketch has the curve's points where they are
/// drawn now.
#[test]
fn a_3d_sketch_is_the_curve_as_drawn_after_a_parameter_change() {
    let (mut doc, made) = design();
    change(&mut doc);
    command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    let FeatureDef::SpatialSketch(def) = &doc.feature("F1".parse().unwrap()).unwrap().def else {
        panic!("F1 is not a 3D sketch");
    };
    let points: Vec<[f64; 2]> = names(&made["points"])
        .iter()
        .map(|p| {
            let id = p.parse::<Ref>().unwrap().uid();
            let point = def.points.iter().find(|q| q.id == id);
            let at = point.unwrap_or_else(|| panic!("no {p}")).at;
            assert!(at[2].abs() < 1e-9, "{at:?}");
            [at[0], at[1]]
        })
        .collect();
    drawn_with(&points, 8.0);
    let status = doc.status("F1".parse().unwrap());
    assert!(status.is_some_and(|s| s.is_ok()), "{status:?}");
}

/// The curves of the loop a double-click on `curve` of F2 selects.
fn loop_of(doc: &Document<MockKernel>, curve: &Value) -> Vec<String> {
    let answer = query(
        doc,
        json!({"query": "sketch_loop", "sketch": "F2", "curve": curve}),
    );
    names(&answer["curves"])
}

/// A sketch with a linked projection (which the query solves itself): the
/// loop of the projected line, a side and an Equation Curve that ends on the
/// side's end only with the new value; the same while it is suppressed.
#[test]
fn a_loop_is_found_with_the_curve_as_drawn_after_a_parameter_change() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let base = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "h", "expression": "8 mm"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F2",
               "source": {"sketch": "F1", "curve": base["made"][0]}, "linked": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [10, 0], "end": [10, 5]}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F2", "y": "h * x / 10",
               "start": 0, "end": 10}),
    );
    assert!(loop_of(&doc, &made["curve"]).is_empty(), "open with 8 mm");
    set(&mut doc, "h", "5 mm");
    let found = loop_of(&doc, &made["curve"]);
    assert_eq!(found.len(), 3, "{found:?}");
    set(&mut doc, "h", "8 mm");
    assert!(loop_of(&doc, &made["curve"]).is_empty(), "open again");
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F2"}));
    set(&mut doc, "h", "5 mm");
    let found = loop_of(&doc, &made["curve"]);
    assert_eq!(found.len(), 3, "suppressed: {found:?}");
}

/// The points of the copy of `items` of F1, each where the sketch shows it.
#[track_caller]
fn copied_as_shown(doc: &Document<MockKernel>, items: &[String]) {
    let shown = sketch(doc, "F1");
    let copied = query(
        doc,
        json!({"query": "sketch_fragment", "sketch": "F1", "items": items}),
    );
    let mut points = 0;
    for e in copied["fragment"]["entities"].as_array().unwrap() {
        if e["type"] != "point" {
            continue;
        }
        let there = &entity(&shown["entities"], e["id"].as_str().unwrap())["at"];
        assert!(near(xy(&e["at"]), xy(there)), "{e}, shown at {there}");
        points += 1;
    }
    assert!(points >= 2, "{copied}");
}

/// The offset of the curve follows it, and its copy is the offset as drawn.
#[test]
fn a_copy_of_the_curves_offset_is_the_offset_as_drawn() {
    let (mut doc, made) = design();
    command(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [made["curve"]],
               "distance": 1}),
    );
    let start = |doc: &Document<MockKernel>| {
        let s = sketch(doc, "F1");
        let result = names(&s["offsets"][0]["results"])[0].clone();
        let point = entity(&s["entities"], &result)["control"][0].clone();
        let at = xy(&entity(&s["entities"], point.as_str().unwrap())["at"]);
        (result, at)
    };
    let (_, before) = start(&doc);
    set(&mut doc, "h", "8 mm");
    let (result, after) = start(&doc);
    assert!((after[1] - before[1]).abs() > 3.0, "{before:?} {after:?}");
    copied_as_shown(&doc, &[result]);
}

/// Two lines and an Equation Curve between them, offset into their turn:
/// after the curve moved with its own parameter and then the distance grew
/// past the curve, both without a sketch edit, the offset is made again
/// without it, and the copy and the next edit have it so.
#[test]
fn an_offset_made_again_after_the_curve_moved_is_read_as_made() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "lift", "expression": "0 mm"}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "(0.75 * x^2 + 0.25) * 1 mm + lift",
               "start": -1, "end": 1}),
    );
    let points = names(&made["points"]);
    let curve = made["curve"].as_str().unwrap().to_owned();
    let mut line = |start: Value, end: Value| {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
        );
        made["made"][0].as_str().unwrap().to_owned()
    };
    let left = line(json!([-10, 10]), json!(points[0]));
    let right = line(json!(points[points.len() - 1]), json!([10, 10]));
    let offset = command(
        &mut doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [left, curve, right],
               "distance": -0.1}),
    );
    let distance = offset["parameters"][0].as_str().unwrap().to_owned();
    let s = sketch(&doc, "F1");
    assert_eq!(names(&s["offsets"][0]["results"]).len(), 3, "{s}");

    set(&mut doc, "lift", "0.5 mm");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": distance, "value": 3}),
    );
    let s = sketch(&doc, "F1");
    assert_eq!(names(&s["offsets"][0]["dropped"]), [curve], "{s}");
    let results = names(&s["offsets"][0]["results"]);
    assert_eq!(results.len(), 2, "{s}");
    // The lines from (-10, 10) and (10, 10) to the curve's ends (-1, 1.5)
    // and (1, 1.5): their offsets 3 mm above meet on the y axis.
    let slope = 8.5 / 9.0;
    let apex = [0.0, 1.5 - slope + 3.0 * f64::hypot(1.0, slope)];
    let end = entity(&s["entities"], &results[0])["end"].clone();
    let at = xy(&entity(&s["entities"], end.as_str().unwrap())["at"]);
    assert!(near(at, apex), "{at:?} instead of {apex:?}");
    copied_as_shown(&doc, &results);

    // The next edit starts from it: nothing of the offset moves or changes.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [30, 0], "end": [40, 0]}),
    );
    let s = sketch(&doc, "F1");
    assert_eq!(names(&s["offsets"][0]["results"]), results, "{s}");
    let at = xy(&entity(&s["entities"], end.as_str().unwrap())["at"]);
    assert!(near(at, apex), "{at:?} instead of {apex:?}");
}
