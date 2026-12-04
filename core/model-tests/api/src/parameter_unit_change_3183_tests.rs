// SPDX-License-Identifier: MIT
//! A user parameter's unit changed to another kind keeps the number the
//! table shows (mitcad#3183, GitHub #1105): `0.2 mm` to Number is 0.2,
//! to deg 0.2 deg, in one undo step. A unit of the same kind (mm to cm)
//! keeps the expression and its value; a formula stays and is refused
//! while it gives a length, with a hint that works when followed.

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

fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    let all: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parameters"}).to_string())
            .unwrap(),
    )
    .unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

/// The saved expression, the unit and the value's text.
fn saved(doc: &Document<MockKernel>, name: &str) -> (String, String, String) {
    let p = parameter(doc, name);
    (
        p["expression"].as_str().unwrap().to_owned(),
        p["unit"].as_str().unwrap().to_owned(),
        p["text"].as_str().unwrap().to_owned(),
    )
}

fn owned(expression: &str, unit: &str, text: &str) -> (String, String, String) {
    (expression.to_owned(), unit.to_owned(), text.to_owned())
}

fn add(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression, "unit": "mm"}),
    );
}

fn set_unit(doc: &mut Document<MockKernel>, name: &str, unit: &str) -> Result<String, String> {
    doc.command(&json!({"cmd": "set_parameter", "name": name, "unit": unit}).to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn millimetres_to_number_keep_the_number_in_one_undo_step() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "gap", "0.2 mm");
    assert_eq!(parameter(&doc, "gap")["shown_expression"], "0.2");
    // Number is the empty unit, as Edit Parameters sends it.
    set_unit(&mut doc, "gap", "").unwrap();
    assert_eq!(saved(&doc, "gap"), owned("0.2", "", "0.2"));
    assert_eq!(parameter(&doc, "gap")["value"], 0.2);
    // One step: Undo brings back the expression and the unit.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(saved(&doc, "gap"), owned("0.2 mm", "mm", "0.2 mm"));
    assert_eq!(
        command(&mut doc, json!({"cmd": "undo"}))["label"],
        "Add Parameter gap"
    );
    // A negative number, and one written without a space, too.
    add(&mut doc, "shift", "-3mm");
    set_unit(&mut doc, "shift", "").unwrap();
    assert_eq!(saved(&doc, "shift"), owned("-3", "", "-3"));
}

#[test]
fn a_length_to_an_angle_keeps_the_number() {
    // The maintainers' decision (3.12.2026): every unit change keeps the
    // number shown, also from a length to an angle.
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "gap", "0.2 mm");
    set_unit(&mut doc, "gap", "deg").unwrap();
    assert_eq!(saved(&doc, "gap"), owned("0.2", "deg", "0.2 deg"));
    assert_eq!(parameter(&doc, "gap")["shown_expression"], "0.2");
}

#[test]
fn a_unit_of_the_same_kind_keeps_the_expression_and_its_value() {
    // As before mitcad#3183: 10 mm in centimetres is still 10 mm.
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "width", "10 mm");
    set_unit(&mut doc, "width", "cm").unwrap();
    assert_eq!(saved(&doc, "width"), owned("10 mm", "cm", "1 cm"));
    assert_eq!(parameter(&doc, "width")["value"], 10.0);
    // A number in another unit than the parameter's is no number shown
    // alone: it stays, and a length is refused as Number.
    add(&mut doc, "plate_inch", "1 in");
    let error = set_unit(&mut doc, "plate_inch", "").unwrap_err();
    assert!(error.contains("for a count write `1`"), "{error}");
    assert_eq!(saved(&doc, "plate_inch"), owned("1 in", "mm", "25.4 mm"));
}

#[test]
fn a_formula_that_gives_a_length_is_refused_with_a_hint_that_works() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "w", "8 mm");
    add(&mut doc, "quarter", "w / 4");
    let error = set_unit(&mut doc, "quarter", "").unwrap_err();
    assert!(error.contains("for a count write `w / 4 mm`"), "{error}");
    assert_eq!(saved(&doc, "quarter"), owned("w / 4", "mm", "2 mm"));
    // Following the hint in the Expression cell (the table sends a formula
    // as typed), then Number again.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "quarter", "expression": "w / 4 mm"}),
    );
    set_unit(&mut doc, "quarter", "").unwrap();
    assert_eq!(saved(&doc, "quarter"), owned("w / 4 mm", "", "2"));
    // A length parameter's own number changes, its user's formula stays:
    // w as Number makes `w / 4 mm` no number, so it is refused.
    let error = set_unit(&mut doc, "w", "").unwrap_err();
    assert_eq!(saved(&doc, "w"), owned("8 mm", "mm", "8 mm"), "{error}");
}

#[test]
fn formulas_that_need_a_length_keep_it_or_refuse_the_unit() {
    // As Number, the number keeps every length it gives: a formula reads a
    // unitless operand of a length in the document's length unit
    // (`unify` in core/expr/src/eval.rs), and a parameter in mm reads a
    // unitless result in mm (`eval_as`). Nothing changes size.
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "gap", "0.2 mm");
    add(&mut doc, "rim", "gap + 1 mm");
    add(&mut doc, "twice", "gap * 2");
    set_unit(&mut doc, "gap", "").unwrap();
    assert_eq!(saved(&doc, "gap"), owned("0.2", "", "0.2"));
    assert_eq!(saved(&doc, "rim"), owned("gap + 1 mm", "mm", "1.2 mm"));
    assert_eq!(saved(&doc, "twice"), owned("gap * 2", "mm", "0.4 mm"));
    command(&mut doc, json!({"cmd": "undo"}));
    // As an angle, a formula that must stay a length cannot be worked
    // out: refused, in words naming that parameter, and nothing changes.
    let error = set_unit(&mut doc, "gap", "deg").unwrap_err();
    assert!(
        error.contains("The expression of rim") || error.contains("The expression of twice"),
        "{error}"
    );
    assert_eq!(saved(&doc, "gap"), owned("0.2 mm", "mm", "0.2 mm"));
    assert_eq!(saved(&doc, "rim"), owned("gap + 1 mm", "mm", "1.2 mm"));
}

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

#[test]
fn a_feature_length_keeps_its_size_as_number_and_refuses_an_angle() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "depth", "20 mm");
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    let extrude = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": "depth"}, "operation": "new_body"}}),
    );
    assert_eq!(extrude["name"], "Extrude1");
    // The extrude's own distance parameter, if it has one (`depth` there).
    let own = extrude["parameters"][0].as_str().map(str::to_owned);
    let distance = |doc: &Document<MockKernel>| {
        own.as_deref()
            .map(|name| parameter(doc, name)["value"].clone())
    };
    let before = distance(&doc);
    // As Number: a unitless parameter fits a length field and its number
    // is used as is, in mm (`fits_slot` in core/model-base/src/
    // parameters.rs); the extrude stays 20 mm and does not fail.
    set_unit(&mut doc, "depth", "").unwrap();
    assert_eq!(saved(&doc, "depth"), owned("20", "", "20"));
    assert_eq!(distance(&doc), before);
    let timeline: Value = serde_json::from_str(
        &doc.query(&json!({"query": "timeline"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(timeline["features"][1]["status"], "ok", "{timeline}");
    command(&mut doc, json!({"cmd": "undo"}));
    // As an angle: refused, naming the extrude or its distance parameter.
    let error = set_unit(&mut doc, "depth", "deg").unwrap_err();
    let names_user = error.contains("Extrude1")
        || own
            .as_deref()
            .is_some_and(|name| error.contains(&format!("The expression of {name}")));
    assert!(names_user, "{error}");
    assert_eq!(saved(&doc, "depth"), owned("20 mm", "mm", "20 mm"));
}

#[test]
fn a_kept_number_that_would_move_another_value_is_refused() {
    // In an inch design, `rim` in inches reads the bare number of `gap` as
    // Number in inches: 0.2 mm would become 0.2 in inside `gap + 1 mm`.
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    add(&mut doc, "gap", "0.2 mm");
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "rim", "expression": "gap + 1 mm", "unit": "in"}),
    );
    let rim = saved(&doc, "rim");
    let rim_value = parameter(&doc, "rim")["value"].clone();
    let depth = doc.undo_depth();
    let error = set_unit(&mut doc, "gap", "").unwrap_err();
    assert!(
        error.contains("gap cannot change to Number: rim would change from"),
        "{error}"
    );
    assert_eq!(saved(&doc, "gap"), owned("0.2 mm", "mm", "0.2 mm"));
    assert_eq!(saved(&doc, "rim"), rim);
    assert_eq!(parameter(&doc, "rim")["value"], rim_value);
    assert_eq!(doc.undo_depth(), depth);

    // The same in a millimetre design, `rim` in centimetres.
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "gap", "0.2 mm");
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "rim", "expression": "gap + 1 mm", "unit": "cm"}),
    );
    let error = set_unit(&mut doc, "gap", "").unwrap_err();
    assert!(
        error.contains("rim would change from 0.12 cm to 0.3 cm"),
        "{error}"
    );
    assert_eq!(saved(&doc, "gap"), owned("0.2 mm", "mm", "0.2 mm"));
}
