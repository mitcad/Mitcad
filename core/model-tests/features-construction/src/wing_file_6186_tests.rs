// SPDX-License-Identifier: MIT
//! A wing with an airfoil file's section at an end (mitcad#6186), with the
//! mock kernel: a file at the root and a generated profile at the tip, the
//! chord's parameter driving another one, the design without the file, a
//! file replaced and refused, a sharp end against a finite one and an edge
//! too thin. The solid is OCCT's: `cli.airfoil_file`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A made-up section with a finite trailing edge.
const ROOT: &str = "ROOT SECTION
1.0000 0.0010
0.7500 0.0540
0.5000 0.0890
0.2500 0.1000
0.1000 0.0780
0.0250 0.0410
0.0000 0.0000
0.0250 -0.0300
0.1000 -0.0440
0.2500 -0.0490
0.5000 -0.0400
0.7500 -0.0220
1.0000 -0.0010
";

/// One whose surfaces meet in a point.
const SHARP: &str = "SHARP SECTION
1.0000 0.0000
0.7500 0.0390
0.5000 0.0650
0.2500 0.0730
0.1000 0.0560
0.0250 0.0320
0.0000 0.0000
0.0250 -0.0320
0.1000 -0.0560
0.2500 -0.0730
0.5000 -0.0650
0.7500 -0.0390
1.0000 0.0000
";

fn run(doc: &mut Document<MockKernel>, value: Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let shown = value.to_string();
    run(doc, value).unwrap_or_else(|e| panic!("{shown}: {e}"))
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn wing(doc: &Document<MockKernel>) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

fn value(doc: &Document<MockKernel>, name: &str) -> f64 {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}"))["value"]
        .as_f64()
        .unwrap()
}

fn faces(doc: &Document<MockKernel>) -> usize {
    let faces = query(doc, json!({"query": "faces", "body": "F1.b0"}));
    faces.as_array().unwrap().len()
}

fn naca(code: [f64; 3]) -> Value {
    json!({"type": "naca_four_digit", "camber_ratio": code[0],
           "camber_position_ratio": code[1], "thickness_ratio": code[2]})
}

fn file(text: &str) -> Value {
    json!({"type": "file", "text": text})
}

/// A panel with these profiles at its ends and the root chord a parameter.
fn def(chord: &str, root: Value, tip: Value) -> Value {
    json!({"type": "wing", "plane": "xy", "span": "500 mm", "root_chord": chord,
           "tip_chord": "120 mm", "twist_angle": "-2 deg", "root_profile": root,
           "tip_profile": tip, "operation": "new_body"})
}

fn made(root: Value, tip: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": def("Chord = 300 mm", root, tip)}),
    );
    doc
}

#[test]
fn a_file_at_one_end_goes_with_a_generated_profile_at_the_other() {
    for (root, tip) in [
        (file(ROOT), naca([0.0, 0.0, 0.12])),
        (naca([0.02, 0.4, 0.12]), file(ROOT)),
    ] {
        let mut doc = made(root, tip);
        let before = wing(&doc);
        assert_eq!(faces(&doc), 5);
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Rib", "expression": "Chord * 0.25",
                   "unit": "mm"}),
        );
        assert!((value(&doc, "Rib") - 75.0).abs() < 1e-9);
        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "Chord", "expression": "400 mm"}),
        );
        assert!((value(&doc, "Rib") - 100.0).abs() < 1e-9);
        assert_eq!(wing(&doc), before);

        // The design has the section, not the text or a path.
        let saved = doc.to_json();
        assert!(!saved.contains("0.7500"), "the file's lines are not kept");
        let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), saved);
        assert_eq!(wing(&opened), before);
        command(
            &mut opened,
            json!({"cmd": "set_parameter", "name": "Chord", "expression": "300 mm"}),
        );
        assert!((value(&opened, "Rib") - 75.0).abs() < 1e-9);
        assert_eq!(wing(&opened), before);
    }
}

/// Another file by an edit: the values keep their parameters. The stored
/// section goes back unchanged, as Edit Feature sends it.
#[test]
fn a_file_is_replaced_and_a_refused_one_changes_nothing() {
    let mut doc = made(file(ROOT), naca([0.0, 0.0, 0.12]));
    let before = wing(&doc);
    let stored = before["root_profile"].clone();
    assert_eq!(stored["name"], "ROOT SECTION");
    let edit = |root: Value| {
        let mut def = before.clone();
        def["root_profile"] = root;
        json!({"cmd": "edit_feature", "uid": "F1", "def": def})
    };
    command(&mut doc, edit(stored));
    assert_eq!(wing(&doc), before);

    let saved = doc.to_json();
    let crossing = ROOT
        .replace("0.7500 0.0540", "0.7500 -0.0540")
        .replace("0.7500 -0.0220", "0.7500 0.0220");
    for (text, words) in [
        (crossing.as_str(), "touches or crosses itself"),
        ("0 0\n10 0\n10 5\n", "not an airfoil"),
    ] {
        let error = run(&mut doc, edit(file(text))).unwrap_err();
        assert!(error.contains(words), "{error}");
        assert_eq!(doc.to_json(), saved);
    }

    let second = SHARP
        .replacen("1.0000 0.0000", "1.0000 0.0010", 1)
        .replace("1.0000 0.0000", "1.0000 -0.0010");
    command(&mut doc, edit(file(&second)));
    let after = wing(&doc);
    assert_eq!(after["root_profile"]["name"], "SHARP SECTION");
    for slot in [
        "span",
        "root_chord",
        "tip_chord",
        "twist_angle",
        "tip_profile",
    ] {
        assert_eq!(after[slot], before[slot], "{slot}");
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(wing(&doc), before);
}

#[test]
fn both_ends_need_the_same_kind_of_trailing_edge() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let mut mixed = def("Chord = 300 mm", file(SHARP), naca([0.0, 0.0, 0.12]));
    let add = |def: &Value| json!({"cmd": "add_feature", "def": def});
    let error = run(&mut doc, add(&mixed)).unwrap_err();
    assert!(error.contains("one end of the wing has a sharp"), "{error}");
    assert_eq!(doc.to_json(), empty);
    mixed["trailing_edge"] = json!({"type": "sharp"});
    command(&mut doc, add(&mixed));
    wing(&doc);
    assert_eq!(faces(&doc), 4);

    let mut doc = Document::new(MockKernel::default());
    mixed["trailing_edge"] = json!({"type": "custom", "thickness": "1 mm"});
    command(&mut doc, add(&mixed));
    wing(&doc);
    assert_eq!(faces(&doc), 5);

    // Ends a thousandth of a thousandth of the chord apart are two points
    // of the file, but no edge that a wing of this size can have.
    let mut doc = Document::new(MockKernel::default());
    let almost = SHARP.replacen("1.0000 0.0000", "1.0000 0.000001", 1);
    let mut thin = def("Chord = 100 mm", file(&almost), naca([0.0, 0.0, 0.12]));
    let error = run(&mut doc, add(&thin)).unwrap_err();
    assert!(error.contains("trailing edge is too thin"), "{error}");
    thin["trailing_edge"] = json!({"type": "sharp"});
    command(&mut doc, add(&thin));
    wing(&doc);
}
