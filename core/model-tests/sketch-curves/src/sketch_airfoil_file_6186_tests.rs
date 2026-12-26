// SPDX-License-Identifier: MIT
//! Airfoils of sketches from a file's text (mitcad#6186) through the JSON
//! api: the two layouts give one section, the chord, the incidence and the
//! pivot are parameters that drive what is elsewhere, through a rename,
//! undo, redo and the design's file without the airfoil's; another file in
//! its place keeps the parameters and the curves, a refused one changes
//! nothing. The sections are made up; the solids are OCCT's in
//! `cli.airfoil_file`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const UPPER: [&str; 7] = [
    "0.0000 0.0000",
    "0.0250 0.0410",
    "0.1000 0.0780",
    "0.2500 0.1000",
    "0.5000 0.0890",
    "0.7500 0.0540",
    "1.0000 0.0010",
];
const LOWER: [&str; 7] = [
    "0.0000 0.0000",
    "0.0250 -0.0300",
    "0.1000 -0.0440",
    "0.2500 -0.0490",
    "0.5000 -0.0400",
    "0.7500 -0.0220",
    "1.0000 -0.0010",
];

fn selig() -> String {
    let mut lines = vec!["ROOT SECTION"];
    lines.extend(UPPER.iter().rev());
    lines.extend(&LOWER[1..]);
    lines.join("\n")
}

fn lednicer() -> String {
    let (upper, lower) = (UPPER.join("\n"), LOWER.join("\n"));
    format!("ROOT SECTION\n7. 7.\n\n{upper}\n\n{lower}\n")
}

/// Another section, symmetric.
fn other() -> String {
    let heights = [0.001, 0.039, 0.065, 0.073, 0.056, 0.032, 0.0];
    let places = [1.0, 0.75, 0.5, 0.25, 0.1, 0.025, 0.0];
    let line = |i: usize, sign: f64| format!("{:.4} {:.4}", places[i], sign * heights[i]);
    let mut lines: Vec<String> = (0..7).map(|i| line(i, 1.0)).collect();
    lines.extend((0..6).rev().map(|i| line(i, -1.0)));
    format!("SECOND SECTION\n{}\n", lines.join("\n"))
}

/// The surfaces swapped behind the middle: they cross.
fn crossing() -> String {
    selig()
        .replace("0.7500 0.0540", "0.7500 -0.0540")
        .replace("0.7500 -0.0220", "0.7500 0.0220")
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} was not refused: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

fn airfoil(doc: &Document<MockKernel>) -> Value {
    sketch(doc, "F1")["airfoils"][0].clone()
}

fn parameter(doc: &Document<MockKernel>, name: &str) -> f64 {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .and_then(|p| p["value"].as_f64())
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

/// Where a point that the airfoil names lies.
fn place(doc: &Document<MockKernel>, name: &str) -> [f64; 2] {
    let id = airfoil(doc)[name].clone();
    let s = sketch(doc, "F1");
    let at = &s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {name}"))["at"];
    [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
}

/// A sketch (F1) with the airfoil of `text` and named values, and what the
/// command answered.
fn drawn(text: &str) -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "chord": "Chord = 300 mm",
               "incidence_angle": "Angle = 0 deg", "pivot_ratio": "Pivot = 25 %",
               "profile": {"type": "file", "text": text}}),
    );
    (doc, made)
}

#[test]
fn both_layouts_give_one_closed_section() {
    let (doc, made) = drawn(&selig());
    assert_eq!(made["file"]["name"], "ROOT SECTION");
    assert_eq!(made["file"]["points"], 13);
    assert_eq!(made["file"]["layout"], "selig");
    assert!(made["file"]["deviation"].as_f64().unwrap() < 2e-4, "{made}");
    let s = sketch(&doc, "F1");
    assert_eq!(s["error"], Value::Null);
    assert_eq!(s["dof"], 0);
    assert_eq!(s["regions"].as_array().unwrap().len(), 1);
    let listed = &s["airfoils"][0];
    assert_eq!(listed["designation"], Value::Null);
    assert_eq!(listed["section"]["profile"]["type"], "file");
    assert!(listed["section"]["profile"]["upper"].is_array());
    assert!(listed["values"]["profile"].get("upper").is_none());

    let (doc, made) = drawn(&lednicer());
    assert_eq!(made["file"]["layout"], "lednicer");
    assert_eq!(
        airfoil(&doc)["section"]["profile"],
        listed["section"]["profile"]
    );
}

/// The ticket's case: 300 mm gives a dimension elsewhere 75 mm, 400 mm
/// 100, with no airfoil file read again.
#[test]
fn its_values_are_parameters_and_the_design_needs_no_file() {
    let (mut doc, _) = drawn(&selig());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 0], "end": [30, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F2",
               "dimension": {"type": "length", "line": "c1"}, "value": "Rib = Chord * 0.25"}),
    );
    near(parameter(&doc, "Rib"), 75.0);
    // The pivot, a quarter of the chord behind the leading edge, stays.
    let (nose, end) = (place(&doc, "leading_edge"), place(&doc, "chord_end"));
    near(nose[0], -75.0);
    near(end[0], 225.0);

    set(&mut doc, "Chord", "400 mm");
    near(parameter(&doc, "Rib"), 100.0);
    near(place(&doc, "chord_end")[0], 300.0);
    command(&mut doc, json!({"cmd": "undo"}));
    near(parameter(&doc, "Rib"), 75.0);
    near(place(&doc, "chord_end")[0], 225.0);
    command(&mut doc, json!({"cmd": "redo"}));
    near(parameter(&doc, "Rib"), 100.0);

    set(&mut doc, "Angle", "90 deg");
    near(place(&doc, "chord_end")[0], 0.0);
    near(place(&doc, "chord_end")[1], -300.0);
    set(&mut doc, "Pivot", "1");
    near(place(&doc, "leading_edge")[1], 400.0);
    near(place(&doc, "chord_end")[1], 0.0);
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Chord", "new_name": "Root"}),
    );

    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(doc.to_json(), saved, "saving again gives the same file");
    doc.recompute();
    assert_eq!(sketch(&doc, "F1")["error"], Value::Null);
    assert_eq!(airfoil(&doc)["section"]["placement"]["chord"], "Root");
    set(&mut doc, "Root", "200 mm");
    near(parameter(&doc, "Rib"), 50.0);
    near(place(&doc, "leading_edge")[1], 200.0);
}

#[test]
fn another_file_keeps_the_parameters_the_curves_and_the_solid() {
    let (mut doc, made) = drawn(&selig());
    let region = sketch(&doc, "F1")["regions"][0]["key"].clone();
    let solid = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    let solid = solid["uid"].clone();
    let ok = |doc: &Document<MockKernel>| {
        let feature = query(doc, json!({"query": "feature", "uid": solid}));
        assert_eq!(feature["status"], "ok", "{feature}");
    };
    ok(&doc);
    let before = airfoil(&doc);

    // Previewed as the panel does: made and taken back.
    let replace = json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
                         "profile": {"text": other(), "name": "Second"}});
    command(&mut doc, replace.clone());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(airfoil(&doc), before);

    let changed = command(&mut doc, replace);
    assert_eq!(changed["file"]["name"], "Second");
    assert_eq!(changed["airfoil"]["upper"], made["airfoil"]["upper"]);
    let after = airfoil(&doc);
    assert_eq!(after["parameters"], before["parameters"]);
    assert_eq!(
        after["section"]["placement"],
        before["section"]["placement"]
    );
    assert_ne!(after["section"]["profile"], before["section"]["profile"]);
    for name in ["upper", "lower", "trailing_edge", "chord", "pivot"] {
        assert_eq!(after[name], before[name], "{name}");
    }
    ok(&doc);

    // To a generated profile and back, one undo step each.
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
               "designation": "NACA 2412"}),
    );
    assert_eq!(airfoil(&doc)["designation"], "NACA 2412");
    assert_eq!(airfoil(&doc)["upper"], before["upper"]);
    ok(&doc);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(airfoil(&doc), after);
}

#[test]
fn a_refused_file_leaves_the_design_as_it_was() {
    let (mut doc, _) = drawn(&selig());
    let before = doc.to_json();
    for (text, words) in [
        ("", "no points"),
        ("0 0\n10 0\n10 5\n", "not an airfoil"),
        (crossing().as_str(), "touches or crosses itself"),
    ] {
        for (name, extra) in [
            ("sketch.edit_airfoil", json!({"airfoil": "k1"})),
            ("sketch.airfoil", json!({"chord": "Other = 10 mm"})),
        ] {
            let mut change = json!({"cmd": name, "sketch": "F1",
                                    "profile": {"type": "file", "text": text}});
            for (field, value) in extra.as_object().unwrap() {
                change[field.as_str()] = value.clone();
            }
            let error = refused(&mut doc, change);
            assert!(error.contains(words), "{text}: {error}");
            assert_eq!(doc.to_json(), before);
        }
    }
}
