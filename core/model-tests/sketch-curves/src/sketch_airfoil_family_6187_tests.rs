// SPDX-License-Identifier: MIT
//! The NACA families of a sketch's airfoil (mitcad#6187) through the JSON
//! api: each closes one region with every trailing edge, its values are
//! parameters that take formulas and drive a dimension elsewhere, through a
//! rename, undo, redo and the file, a change of family keeps the curves and
//! what both families have and names the formulas it leaves out, and
//! refusals in words with nothing changed. The shapes are
//! `airfoil/families_tests.rs`'s; the solids are OCCT's in
//! `cli.airfoil_families`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A code of each family, as the answers write it.
const CODES: [&str; 6] = [
    "NACA 23012",
    "NACA 23112",
    "NACA 0012-64",
    "NACA 2409-34",
    "NACA 65-415 a=0.5",
    "NACA 63A409",
];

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

/// A value of the airfoil's profile now.
fn shape(doc: &Document<MockKernel>, field: &str) -> f64 {
    airfoil(doc)["values"]["profile"][field]
        .as_f64()
        .unwrap_or_else(|| panic!("no {field}"))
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

/// A sketch (F1) with an airfoil of `fields`, and the answer.
fn drawn(fields: Value) -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(&mut doc, with("sketch.airfoil", fields));
    (doc, made)
}

/// The command on the sketch F1 with `fields`.
fn with(cmd: &str, fields: Value) -> Value {
    let mut all = json!({"cmd": cmd, "sketch": "F1"});
    for (field, value) in fields.as_object().unwrap() {
        all[field.as_str()] = value.clone();
    }
    all
}

fn edit(doc: &mut Document<MockKernel>, mut fields: Value) -> Value {
    fields["airfoil"] = airfoil(doc)["id"].clone();
    command(doc, with("sketch.edit_airfoil", fields))
}

/// A line of a sketch of its own, `value` its length.
fn dimension(doc: &mut Document<MockKernel>, value: &str) {
    let made = command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let uid = made["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": uid, "start": [0, 0], "end": [30, 0]}),
    );
    command(
        doc,
        json!({"cmd": "sketch.add_dimension", "sketch": uid,
               "dimension": {"type": "length", "line": "c1"}, "value": value}),
    );
}

#[test]
fn every_family_closes_one_region_with_every_trailing_edge() {
    for code in CODES {
        for edge in [
            json!({"type": "standard"}),
            json!({"type": "sharp"}),
            json!({"type": "custom", "thickness": "0.5 mm"}),
        ] {
            let (doc, made) = drawn(json!({"designation": code, "trailing_edge": edge}));
            let s = sketch(&doc, "F1");
            assert_eq!(s["error"], Value::Null, "{code} {edge}");
            assert_eq!(s["dof"], 0, "{code} {edge}");
            assert_eq!(s["regions"].as_array().unwrap().len(), 1, "{code} {edge}");
            let listed = &s["airfoils"][0];
            assert_eq!(listed["designation"], code);
            // A 6-series section ends in a point by its definition.
            let pointed = edge["type"] == "sharp"
                || (edge["type"] == "standard" && code.starts_with("NACA 65-"));
            assert_eq!(listed["trailing_edge"].is_null(), pointed, "{code} {edge}");
            assert_eq!(made["airfoil"]["upper"], listed["upper"]);
            assert!(made["airfoil"]["deviation"].as_f64().unwrap() <= 100.0 * 2e-6);
        }
    }
}

/// A user parameter gives the lift coefficient, the lift a dimension of
/// another sketch, through a rename, undo, redo and the design's file.
#[test]
fn a_family_s_values_take_formulas_and_are_used_elsewhere() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Cruise", "expression": "0.2"}),
    );
    let made = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let uid = made["uid"].clone();
    assert_eq!(uid, "F1");
    command(
        &mut doc,
        with(
            "sketch.airfoil",
            json!({"designation": "64-212",
                   "profile": {"design_lift_coefficient": "Lift = Cruise * 2",
                               "uniform_load_ratio": "Load = 60 %"}}),
        ),
    );
    dimension(&mut doc, "Depth = Lift * 100 mm");
    near(shape(&doc, "design_lift_coefficient"), 0.4);
    near(shape(&doc, "uniform_load_ratio"), 0.6);
    near(parameter(&doc, "Depth"), 40.0);

    set(&mut doc, "Cruise", "0.3");
    near(shape(&doc, "design_lift_coefficient"), 0.6);
    near(parameter(&doc, "Depth"), 60.0);
    command(&mut doc, json!({"cmd": "undo"}));
    near(shape(&doc, "design_lift_coefficient"), 0.4);
    near(parameter(&doc, "Depth"), 40.0);
    command(&mut doc, json!({"cmd": "redo"}));
    near(parameter(&doc, "Depth"), 60.0);
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Lift", "new_name": "Section"}),
    );

    let text = doc.to_json();
    let mut doc = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(doc.to_json(), text);
    doc.recompute();
    let listed = airfoil(&doc);
    assert_eq!(listed["section"]["profile"]["type"], "naca_six_series");
    assert_eq!(listed["section"]["profile"]["series"], "64");
    assert_eq!(
        listed["parameters"]["profile.design_lift_coefficient"]["parameter"],
        "Section"
    );
    set(&mut doc, "Cruise", "0.25");
    near(shape(&doc, "design_lift_coefficient"), 0.5);
    near(parameter(&doc, "Depth"), 50.0);
    // No length is a lift coefficient, an index or a share.
    let before = doc.to_json();
    for (field, value) in [
        ("design_lift_coefficient", "0.3 mm"),
        ("uniform_load_ratio", "5 deg"),
        ("thickness_ratio", "12 mm"),
    ] {
        refused(
            &mut doc,
            json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": listed["id"],
                   "profile": {field: value}}),
        );
        assert_eq!(doc.to_json(), before, "{field}");
    }
}

/// Every family after another: one airfoil, its curves, region, chord and
/// thickness, one undo step a change.
#[test]
fn a_change_of_family_keeps_the_curves_and_what_uses_them() {
    let (mut doc, made) = drawn(json!({
        "designation": "2412", "chord": "Chord = 300 mm", "trailing_edge": {"type": "sharp"},
        "profile": {"thickness_ratio": "Thick = 12 %"}
    }));
    let region = sketch(&doc, "F1")["regions"][0]["key"].clone();
    dimension(&mut doc, "Depth = Chord * Thick");
    let first = doc.to_json();
    let families = [
        "naca_five_digit",
        "naca_four_digit_modified",
        "naca_six_series",
        "naca_six_a_series",
        "naca_four_digit",
    ];
    for family in families {
        let answer = edit(&mut doc, json!({"profile": {"type": family}}));
        assert!(answer.get("dropped").is_none(), "{family}: {answer}");
        let s = sketch(&doc, "F1");
        assert_eq!(s["error"], Value::Null, "{family}");
        assert_eq!(s["regions"].as_array().unwrap().len(), 1, "{family}");
        assert_eq!(s["regions"][0]["key"], region, "{family}");
        let listed = &s["airfoils"][0];
        assert_eq!(listed["section"]["profile"]["type"], family);
        for name in [
            "id",
            "upper",
            "lower",
            "chord",
            "upper_end",
            "quarter_chord",
        ] {
            assert_eq!(listed[name], made["airfoil"][name], "{family} {name}");
        }
        assert_eq!(listed["section"]["profile"]["thickness_ratio"], "Thick");
        near(parameter(&doc, "Depth"), 36.0);
    }
    for _ in families {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(doc.to_json(), first);
}

#[test]
fn a_change_of_family_names_the_formulas_it_leaves_out() {
    let (mut doc, _) = drawn(json!({
        "designation": "2412",
        "profile": {"camber_ratio": "Bend = 3 %", "thickness_ratio": "Bend * 4"}
    }));
    // The profile's own camber is used by a dimension elsewhere: it stays a
    // parameter when the airfoil has no field for it.
    dimension(&mut doc, "Rise = Bend * 300 mm");
    // A plain number goes without a word, the thickness's formula stays.
    let answer = edit(&mut doc, json!({"designation": "23012"}));
    assert!(answer.get("dropped").is_none(), "{answer}");
    assert!(answer.get("kept").is_none(), "{answer}");
    assert_eq!(airfoil(&doc)["designation"], "NACA 23012");
    near(parameter(&doc, "Rise"), 9.0);
    set(&mut doc, "Bend", "2.5 / 100");
    near(shape(&doc, "thickness_ratio"), 0.1);

    // A formula of a field the next family has not is named, whether a
    // type or a designation changes the family.
    edit(
        &mut doc,
        json!({"profile": {"design_lift_coefficient": "Bend * 10"}}),
    );
    near(shape(&doc, "design_lift_coefficient"), 0.25);
    let before = doc.to_json();
    let dropped = json!([{"field": "design_lift_coefficient", "formula": "Bend * 10"}]);
    for fields in [
        json!({"profile": {"type": "naca_four_digit"}}),
        json!({"designation": "4410"}),
    ] {
        let answer = edit(&mut doc, fields.clone());
        assert_eq!(answer["dropped"], dropped, "{fields}: {answer}");
        near(shape(&doc, "thickness_ratio"), 0.1);
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{fields}");
    }
    // Asked to replace the formulas, the one without a field is told all the
    // same; with a type alone the others become the numbers they give.
    for (fields, designation) in [
        (json!({"designation": "4412"}), "NACA 4412"),
        (
            json!({"profile": {"type": "naca_four_digit", "camber_position_ratio": "40 %"}}),
            "NACA 2410",
        ),
    ] {
        let mut fields = fields;
        fields["replace_formulas"] = json!(true);
        let answer = edit(&mut doc, fields);
        assert_eq!(answer["dropped"], dropped, "{designation}: {answer}");
        assert!(answer.get("kept").is_none(), "{designation}: {answer}");
        assert_eq!(airfoil(&doc)["designation"], designation);
        // No formula follows Bend any more.
        set(&mut doc, "Bend", "0.05");
        assert_eq!(airfoil(&doc)["designation"], designation);
        command(&mut doc, json!({"cmd": "undo"}));
        command(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{designation}");
    }
}

#[test]
fn what_is_no_profile_of_a_family_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let before = doc.to_json();
    for (fields, words) in [
        (json!({"designation": "23012-64"}), "modified five-digit"),
        (
            json!({"designation": "0012-6"}),
            "two digits after the hyphen",
        ),
        (json!({"designation": "0012-93"}), "leading edge index 9"),
        (json!({"designation": "65,3-218"}), "comma"),
        (json!({"designation": "747A315"}), "7-series"),
        (json!({"designation": "67-212"}), "63, 64, 65 and 66"),
        (json!({"designation": "66A212"}), "63A, 64A and 65A"),
        (json!({"designation": "63-2120"}), "three digits"),
        (
            json!({"designation": "23012", "profile": {"design_lift_coefficient": 3}}),
            "lift coefficient",
        ),
        (
            json!({"designation": "63-212", "profile": {"thickness_ratio": "40 %"}}),
            "thickness",
        ),
        (
            json!({"designation": "0012-64", "profile": {"leading_edge_index": 0}}),
            "leading edge index",
        ),
        // A field of another family.
        (
            json!({"designation": "63-212", "profile": {"camber_ratio": "2 %"}}),
            "camber_ratio",
        ),
    ] {
        let error = refused(&mut doc, with("sketch.airfoil", fields.clone()));
        assert!(error.contains(words), "{fields}: {error}");
        assert_eq!(doc.to_json(), before, "{fields}");
    }
}

/// A value changed elsewhere that is out of the family's range fails the
/// sketch with its reason; the definition stays and a good value mends it.
#[test]
fn a_value_out_of_range_fails_the_sketch_until_it_is_good() {
    let (mut doc, _) = drawn(json!({
        "designation": "23012", "profile": {"design_lift_coefficient": "Lift = 0.3"}
    }));
    let good = airfoil(&doc);
    set(&mut doc, "Lift", "2.5");
    let failed = sketch(&doc, "F1");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("lift coefficient"), "{error}");
    assert_eq!(failed["airfoils"][0]["section"], good["section"]);
    set(&mut doc, "Lift", "0.3");
    assert_eq!(airfoil(&doc), good);
    // Edited while it fails, with another family.
    set(&mut doc, "Lift", "2.5");
    edit(&mut doc, json!({"designation": "2412"}));
    let mended = sketch(&doc, "F1");
    assert_eq!(mended["error"], Value::Null);
    assert_eq!(mended["airfoils"][0]["designation"], "NACA 2412");
}
