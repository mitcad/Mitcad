// SPDX-License-Identifier: MIT
//! Linked Convert to Curve and Edit Convert to Curve through the JSON api
//! (mitcad#4153, GitHub mitcad/Mitcad#1372), on the reporter's fixture: the
//! record in the `sketch` query; a changed length refits the spline with
//! the same id; a drag of the spline moves the pieces; constraints and
//! dimensions on the spline refused; Delete of a piece, Trim and Convert to
//! Unlinked Sketch Geometry unlink in one undo step; Edit Convert to
//! Curve's tolerance and refusal; save and reopen keep the link. Undo and
//! Redo of each step.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const FOLLOWS: &str = "the spline follows its original pieces: edit them, or unlink it";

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "sketch", "uid": "F1"}).to_string())
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

fn made(answer: &Value) -> String {
    answer["made"][0].as_str().unwrap().to_owned()
}

/// Where a point of the sketch is.
fn at(s: &Value, point: &str) -> [f64; 2] {
    let p = &entity(s, point)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// The spline's first and last control points.
fn ends(s: &Value, spline: &str) -> (String, String) {
    let control = entity(s, spline)["control"].as_array().unwrap().clone();
    (
        control[0].as_str().unwrap().to_owned(),
        control[control.len() - 1].as_str().unwrap().to_owned(),
    )
}

/// The reporter's fixture: line A (0, 0)–(40, 0); an arc of radius 20
/// about (40, 20) from A's end point to (60, 20), Tangent to A; line C
/// from the arc's end point to (60, 60), Tangent to the arc. Constrained:
/// A Horizontal, its start Fixed, a driving length of 40; the arc's radius
/// 20; C Vertical with a driving length of 40.
struct Base {
    a: String,
    arc: String,
    c: String,
    origin: String,
    join: String,
    arc_end: String,
    top: String,
    /// A's length dimension, when constrained.
    length: Option<String>,
}

fn base(d: &mut Document<MockKernel>, constrained: bool) -> Base {
    let a = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]}),
    ));
    let s = sketch(d);
    let origin = entity(&s, &a)["start"].as_str().unwrap().to_owned();
    let join = entity(&s, &a)["end"].as_str().unwrap().to_owned();
    let arc = made(&command(
        d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [40, 20],
               "start": join, "end": [60, 20]}),
    ));
    let arc_end = entity(&sketch(d), &arc)["end"].as_str().unwrap().to_owned();
    let c = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": arc_end, "end": [60, 60]}),
    ));
    let top = entity(&sketch(d), &c)["end"].as_str().unwrap().to_owned();
    for k in [
        json!({"type": "tangent", "a": a, "b": arc, "at": join}),
        json!({"type": "tangent", "a": arc, "b": c, "at": arc_end}),
    ] {
        command(
            d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": k}),
        );
    }
    let mut length = None;
    if constrained {
        for k in [
            json!({"type": "horizontal", "line": a}),
            json!({"type": "vertical", "line": c}),
        ] {
            command(
                d,
                json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": k}),
            );
        }
        command(
            d,
            json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [origin]}),
        );
        let added = command(
            d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "length", "line": a}, "value": 40}),
        );
        length = Some(added["dimensions"][0].as_str().unwrap().to_owned());
        command(
            d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "radius", "curve": arc}, "value": 20}),
        );
        command(
            d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "length", "line": c}, "value": 40}),
        );
    }
    Base {
        a,
        arc,
        c,
        origin,
        join,
        arc_end,
        top,
        length,
    }
}

/// A, the arc and C converted with Keep Originals and Linked: the answer.
fn convert_linked(d: &mut Document<MockKernel>, b: &Base) -> Value {
    command(
        d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [b.a, b.arc, b.c],
               "keep_originals": true, "linked": true}),
    )
}

/// Undo of the last step (its label `label`) gives `before`'s entities and
/// records back; Redo gives `after`'s.
fn undo_and_redo(d: &mut Document<MockKernel>, label: &str, before: &Value) {
    let after = sketch(d);
    let undone = command(d, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], label, "{undone}");
    let s = sketch(d);
    assert_eq!(s["entities"], before["entities"]);
    assert_eq!(s["curve_fits"], before["curve_fits"]);
    command(d, json!({"cmd": "redo"}));
    let s = sketch(d);
    assert_eq!(s["entities"], after["entities"]);
    assert_eq!(s["curve_fits"], after["curve_fits"]);
}

#[test]
fn a_linked_spline_follows_a_changed_length_with_the_same_id() {
    let mut d = with_sketch();
    let b = base(&mut d, true);
    let before = sketch(&d);
    let answer = convert_linked(&mut d, &b);
    let spline = made(&answer);
    let fit = answer["fit"].as_str().unwrap().to_owned();
    assert!((answer["tolerance"].as_f64().unwrap() - 2.0).abs() < 1e-12);
    let s = sketch(&d);
    let record = &s["curve_fits"][0];
    assert_eq!(record["id"], fit.as_str(), "{s}");
    let sources: Vec<&str> = record["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["curve"].as_str().unwrap())
        .collect();
    assert_eq!(sources, vec![b.a.as_str(), b.arc.as_str(), b.c.as_str()]);
    assert_eq!(record["settings"]["tolerance"], "auto");
    assert_eq!(record["state"], "current");
    assert_eq!(record["results"][0]["spline"], spline.as_str());
    assert_eq!(entity(&s, &spline)["fitted"], true);
    assert_eq!(ends(&s, &spline), (b.origin.clone(), b.top.clone()));
    undo_and_redo(&mut d, "Convert to Curve in Sketch1", &before);

    // A's length 50: the arc from (50, 0) to (70, 20), C up to (70, 60),
    // the spline fitted again from (0, 0) to (70, 60), the same id.
    let before = sketch(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1",
               "dimension": b.length.as_ref().unwrap(), "value": 50}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, &b.join), [50.0, 0.0]), "{s}");
    assert!(near(at(&s, &b.arc_end), [70.0, 20.0]));
    assert!(near(at(&s, &b.top), [70.0, 60.0]));
    assert!(near(at(&s, &b.origin), [0.0, 0.0]));
    assert_eq!(ends(&s, &spline), (b.origin.clone(), b.top.clone()));
    assert_eq!(s["curve_fits"][0]["state"], "current", "{s}");
    assert_eq!(s["curve_fits"][0]["results"][0]["spline"], spline.as_str());
    assert!(
        !s["warning_messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("no longer follows")),
        "{s}"
    );
    let undone = command(&mut d, json!({"cmd": "undo"}));
    assert!(undone["label"].as_str().is_some());
    assert_eq!(sketch(&d)["entities"], before["entities"]);
    command(&mut d, json!({"cmd": "redo"}));
    assert!(near(at(&sketch(&d), &b.top), [70.0, 60.0]));
}

#[test]
fn dragging_the_spline_moves_its_pieces() {
    let mut d = with_sketch();
    let b = base(&mut d, false);
    let spline = made(&convert_linked(&mut d, &b));
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": spline, "by": [5, 5]}),
    );
    let s = sketch(&d);
    for (p, expected) in [
        (&b.origin, [5.0, 5.0]),
        (&b.join, [45.0, 5.0]),
        (&b.arc_end, [65.0, 25.0]),
        (&b.top, [65.0, 65.0]),
    ] {
        assert!(near(at(&s, p), expected), "{p}: {s}");
    }
    assert_eq!(s["curve_fits"][0]["state"], "current");
}

#[test]
fn constraints_and_dimensions_on_the_spline_are_refused() {
    let mut d = with_sketch();
    let b = base(&mut d, true);
    let spline = made(&convert_linked(&mut d, &b));
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": spline}, "value": 80}),
    );
    assert!(error.contains(FOLLOWS), "{error}");
    let point = command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [30, 30]}),
    )["entities"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": point, "entity": spline}}),
    );
    assert!(error.contains(FOLLOWS), "{error}");
    assert_eq!(sketch(&d)["curve_fits"], before["curve_fits"]);
}

#[test]
fn deleting_the_arc_leaves_an_ordinary_spline_in_one_undo_step() {
    let mut d = with_sketch();
    let b = base(&mut d, false);
    let spline = made(&convert_linked(&mut d, &b));
    let before = sketch(&d);
    let control = entity(&before, &spline)["control"].clone();
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [b.arc]}),
    );
    let s = sketch(&d);
    assert!(s["curve_fits"].is_null(), "{s}");
    assert_eq!(entity(&s, &spline)["control"], control);
    assert!(entity(&s, &spline)["fitted"].is_null());
    assert!(!entity(&s, &b.a).is_null() && !entity(&s, &b.c).is_null());
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["curve_fits"], before["curve_fits"]);
    command(&mut d, json!({"cmd": "redo"}));
    assert!(sketch(&d)["curve_fits"].is_null());
}

#[test]
fn trimming_the_spline_unlinks_it_in_one_undo_step() {
    let mut d = with_sketch();
    let b = base(&mut d, false);
    let spline = made(&convert_linked(&mut d, &b));
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, 10], "end": [100, 10]}),
    );
    let before = sketch(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": spline, "at": [10, 0]}),
    );
    let s = sketch(&d);
    assert!(s["curve_fits"].is_null(), "{s}");
    let undone = command(&mut d, json!({"cmd": "undo"}));
    assert!(undone["label"].as_str().is_some());
    assert_eq!(sketch(&d)["curve_fits"], before["curve_fits"]);
    assert_eq!(sketch(&d)["entities"], before["entities"]);
}

#[test]
fn convert_to_unlinked_sketch_geometry_keeps_the_spline() {
    let mut d = with_sketch();
    let b = base(&mut d, true);
    let answer = convert_linked(&mut d, &b);
    let spline = made(&answer);
    let fit = answer["fit"].as_str().unwrap().to_owned();
    let before = sketch(&d);
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.convert_projected", "sketch": "F1", "entities": [spline]}),
    );
    assert_eq!(answer["curve_fits"], json!([fit]), "{answer}");
    let s = sketch(&d);
    assert!(s["curve_fits"].is_null());
    assert_eq!(
        entity(&s, &spline)["control"],
        entity(&before, &spline)["control"]
    );
    undo_and_redo(
        &mut d,
        "Convert to Unlinked Sketch Geometry in Sketch1",
        &before,
    );
}

#[test]
fn edit_convert_to_curve_refits_within_a_new_tolerance() {
    let mut d = with_sketch();
    let b = base(&mut d, true);
    let answer = convert_linked(&mut d, &b);
    let spline = made(&answer);
    let fit = answer["fit"].as_str().unwrap().to_owned();
    let before = sketch(&d);
    // Tolerance 0.5 with room for the control points it needs (the
    // pieces' own budget is seven).
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": fit,
               "tolerance": 0.5, "max_control_points": 20}),
    );
    assert_eq!(answer["made"], json!([spline]), "{answer}");
    assert_eq!(answer["tolerance"], 0.5);
    assert!(answer["deviation"].as_f64().unwrap() <= 0.5, "{answer}");
    let s = sketch(&d);
    assert_eq!(s["curve_fits"][0]["settings"]["tolerance"], 0.5);
    assert_eq!(s["curve_fits"][0]["state"], "current");
    undo_and_redo(&mut d, "Edit Convert to Curve in Sketch1", &before);

    // A change the fit cannot meet: refused, nothing changed.
    let before = sketch(&d);
    rejected(
        &mut d,
        json!({"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": fit,
               "tolerance": 0.0001, "max_control_points": 4}),
    );
    let s = sketch(&d);
    assert_eq!(s["curve_fits"], before["curve_fits"]);
    assert_eq!(s["entities"], before["entities"]);
    // Out of range: refused before anything is looked at.
    rejected(
        &mut d,
        json!({"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": fit,
               "max_control_points": 61}),
    );
    // Back to Auto.
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": fit,
               "tolerance": "auto", "max_control_points": "auto"}),
    );
    assert!((answer["tolerance"].as_f64().unwrap() - 2.0).abs() < 1e-12);
    assert_eq!(sketch(&d)["curve_fits"][0]["settings"]["tolerance"], "auto");
}

#[test]
fn a_failed_refit_warns_until_a_good_one() {
    // Two lines in line, converted at Tolerance 0.5 with at most four
    // control points; their far end then pulled up into a sharp bend that
    // four control points cannot follow.
    let mut d = with_sketch();
    let first = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    let s = sketch(&d);
    let mid = entity(&s, &first)["end"].as_str().unwrap().to_owned();
    let second = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": mid, "end": [40, 0]}),
    ));
    let end = entity(&sketch(&d), &second)["end"]
        .as_str()
        .unwrap()
        .to_owned();
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [first, second],
               "keep_originals": true, "linked": true, "tolerance": 0.5,
               "max_control_points": 4}),
    );
    let spline = made(&answer);
    let control = entity(&sketch(&d), &spline)["control"].clone();
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [40, 40]}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, &end), [40.0, 40.0]), "the edit stays: {s}");
    assert_eq!(s["curve_fits"][0]["state"], "out_of_date", "{s}");
    assert!(s["curve_fits"][0]["reason_message"].is_string());
    assert_eq!(entity(&s, &spline)["control"], control, "the same points");
    let messages = s["warning_messages"].as_array().unwrap();
    let k = messages
        .iter()
        .position(|w| w.as_str().unwrap().contains("no longer follows"))
        .unwrap_or_else(|| panic!("no warning: {s}"));
    assert_eq!(s["warning_entities"][k], json!([spline]));
    // In line again: fitted again, current, the warning gone.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [40, 0]}),
    );
    let s = sketch(&d);
    assert_eq!(s["curve_fits"][0]["state"], "current", "{s}");
    assert_eq!(s["curve_fits"][0]["results"][0]["spline"], spline.as_str());
    assert!(
        !s["warning_messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("no longer follows"))
    );
    // Undo gives the out-of-date state back.
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d)["curve_fits"][0]["state"], "out_of_date");
}

#[test]
fn save_and_reopen_keep_the_link() {
    let mut d = with_sketch();
    let b = base(&mut d, true);
    let spline = made(&convert_linked(&mut d, &b));
    let before = sketch(&d);
    let mut d = reopened(&d);
    let s = sketch(&d);
    assert_eq!(s["curve_fits"], before["curve_fits"]);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1",
               "dimension": b.length.as_ref().unwrap(), "value": 50}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, &b.top), [70.0, 60.0]), "{s}");
    assert_eq!(ends(&s, &spline), (b.origin.clone(), b.top.clone()));
    assert_eq!(s["curve_fits"][0]["state"], "current");
}

#[test]
fn linked_without_keep_originals_is_refused_with_nothing_changed() {
    let mut d = with_sketch();
    let b = base(&mut d, false);
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [b.a, b.arc, b.c],
               "linked": true}),
    );
    assert!(error.contains("Keep Originals"), "{error}");
    assert_eq!(sketch(&d)["entities"], before["entities"]);
    // Conversions without `linked` keep no record.
    convert_linked_off(&mut d, &b);
    assert!(sketch(&d)["curve_fits"].is_null());
}

fn convert_linked_off(d: &mut Document<MockKernel>, b: &Base) {
    let answer = command(
        d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [b.a, b.arc, b.c],
               "keep_originals": true}),
    );
    assert!(answer["fit"].is_null(), "{answer}");
}
