// SPDX-License-Identifier: MIT
//! A wing's values in parameters and an aircraft study linked to a wing
//! (mitcad#7785), with the mock kernel: each value at its place in the
//! timeline, of one half and of both; a later feature that follows the wing
//! and a material; what comes before the parameter and may not use it; what is
//! refused in words; and the link of a study's surface through its commands.
//!
//! The wing's chord is 200 mm everywhere over 600 mm, so its values are plain:
//! area 120 000 mm², aspect ratio 1200² / 240 000 = 6, mean chord 200 mm. The
//! real kernel's numbers are in `tools/cli/wing-aircraft-link-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, value: &Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    run(doc, &value).unwrap_or_else(|e| panic!("{value}: {e}"))
}

/// The command is refused with these words among its own.
#[track_caller]
fn refused(doc: &mut Document<MockKernel>, value: Value, words: &str) {
    match run(doc, &value) {
        Ok(answer) => panic!("{value} was done: {answer}"),
        Err(e) => assert!(e.contains(words), "{e:?} without {words:?}"),
    }
}

#[track_caller]
fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[track_caller]
fn value_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let all = query(doc, json!({"query": "parameters"}));
    let mut rows = all.as_array().unwrap().iter();
    let found = rows.find(|p| p["name"] == name);
    let found = found.unwrap_or_else(|| panic!("no parameter {name}"));
    found["value"].as_f64().unwrap()
}

#[track_caller]
fn near(found: f64, expected: f64, within: f64) {
    assert!(
        (found - expected).abs() <= within,
        "{found}, not {expected}"
    );
}

/// The wing F1, its root chord `Chord`, and its structure F2: a rib every
/// 100 mm and a rod.
fn design(symmetry: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().stitch_closes.set(true);
    doc.kernel().physical.set(true);
    let profile = json!({"type": "naca_four_digit", "camber_ratio": "2 %",
                         "camber_position_ratio": "40 %", "thickness_ratio": "12 %"});
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "wing", "plane": "xy", "root_chord": "Chord = 200 mm", "root_profile": profile,
            "symmetry": symmetry, "sections": [{"id": "p1", "span": "600 mm", "chord": "Chord"}],
            "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "wing_structure", "source": "F1",
            "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "100 mm"},
                      "thickness": "2 mm", "material": "wood_balsa"}],
            "spars": [{"id": "s1", "section": {"type": "rod", "diameter": "6 mm"},
                       "start": {"panel": "p1", "at_ratio": "0 %", "chord_ratio": "30 %"},
                       "end": {"panel": "p1", "at_ratio": "100 %", "chord_ratio": "30 %"},
                       "clearance": "0.1 mm", "material": "carbon_fiber"}]}}),
    );
    for uid in ["F1", "F2"] {
        let made = query(&doc, json!({"query": "feature", "uid": uid}));
        assert_eq!(made["status"], "ok", "{made}");
    }
    doc
}

fn measured(value: &str, wing: &str) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "measured_parameter",
           "parameter": format!("{value}1 = 0"), "value": value, "wing": wing}})
}

#[test]
fn a_wings_values_in_parameters() {
    for (symmetry, halves) in [("half", 1.0), ("both", 2.0)] {
        let mut doc = design(symmetry);
        let weighed = query(&doc, json!({"query": "properties"}))["total"].clone();
        for (value, wing) in [
            ("wingspan", "F1"),
            ("planform_area", "F2"),
            ("aspect_ratio", "F1"),
            ("mean_aerodynamic_chord", "F1"),
            ("rib_count", "F2"),
            ("spar_length", "F2"),
            ("structure_volume", "F2"),
            ("structure_mass", "F2"),
            ("center_of_gravity_x", "F2"),
            ("center_of_gravity_z", "F2"),
        ] {
            command(&mut doc, measured(value, wing));
        }
        near(value_of(&doc, "wingspan1"), 600.0 * halves, 1e-6);
        near(value_of(&doc, "planform_area1"), 120_000.0 * halves, 1e-3);
        near(value_of(&doc, "aspect_ratio1"), 6.0, 1e-9);
        near(value_of(&doc, "mean_aerodynamic_chord1"), 200.0, 1e-6);
        // Both halves have the root's rib as one.
        near(value_of(&doc, "rib_count1"), 6.0 * halves + 1.0, 0.0);
        near(value_of(&doc, "spar_length1"), 600.0 * halves, 1.0);
        // The structure's bodies each once, without the wing itself.
        let total = |key: &str| weighed[key].as_f64().unwrap();
        near(
            value_of(&doc, "structure_volume1"),
            total("volume"),
            1e-9 * total("volume"),
        );
        near(
            value_of(&doc, "structure_mass1"),
            total("mass"),
            1e-9 * total("mass"),
        );
        for (name, k) in [("center_of_gravity_x1", 0), ("center_of_gravity_z1", 2)] {
            let center = weighed["center_of_mass"][k].as_f64().unwrap();
            near(value_of(&doc, name), center, 1e-6);
        }
    }
}

/// A box as long as a hundredth of the area and as high as the mass: it
/// follows the wing's chord and a rib's material, which recomputes nothing
/// else.
#[test]
fn a_later_feature_follows_the_wing_and_a_material() {
    let mut doc = design("half");
    command(&mut doc, measured("planform_area", "F1"));
    command(&mut doc, measured("structure_mass", "F2"));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [1000, 0],
               "length": "planform_area1 / (1000 mm)", "width": 10,
               "height": "structure_mass1 * 1000 mm", "operation": "new_body"}}),
    );
    let size = |doc: &Document<MockKernel>| {
        let shape = doc.body_shape("F5.b0".parse().unwrap()).expect("the box");
        let bounds = shape.bounds.expect("bounds");
        [0, 2].map(|k| bounds.max[k] - bounds.min[k])
    };
    let mass = value_of(&doc, "structure_mass1");
    near(size(&doc)[0], 120.0, 1e-6);
    near(size(&doc)[1], 1000.0 * mass, 1e-6);

    let rib = "F2.b1001001";
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": rib, "material": "plywood_birch"}),
    );
    let heavier = value_of(&doc, "structure_mass1");
    assert!(heavier > mass, "{heavier} after {mass}");
    near(size(&doc)[1], 1000.0 * heavier, 1e-6);
    command(&mut doc, json!({"cmd": "undo"}));
    near(value_of(&doc, "structure_mass1"), mass, 0.0);
    near(size(&doc)[1], 1000.0 * mass, 1e-6);

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Chord", "expression": "250 mm"}),
    );
    near(value_of(&doc, "planform_area1"), 150_000.0, 1e-3);
    near(size(&doc)[0], 150.0, 1e-6);
}

#[test]
fn what_a_wings_value_refuses() {
    let mut doc = design("half");
    command(&mut doc, measured("wingspan", "F1"));
    let of = |name: &str| format!("wingspan1 is what MeasuredParameter1 measures: {name}, before");
    refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Chord", "expression": "wingspan1 / 3"}),
        &of("Wing1"),
    );
    near(value_of(&doc, "Chord"), 200.0, 0.0);
    let used = |parameter: Value, value: &str, more: Value| {
        let mut def = json!({"type": "measured_parameter", "parameter": parameter, "value": value});
        for (key, field) in more.as_object().unwrap() {
            def[key] = field.clone();
        }
        json!({"cmd": "add_feature", "def": def})
    };
    refused(
        &mut doc,
        used(json!("n = 0"), "rib_count", json!({"wing": "F1"})),
        "choose a Wing Structure",
    );
    refused(
        &mut doc,
        used(json!("n = 0"), "wingspan", json!({})),
        "choose a Wing or a Wing Structure to measure",
    );
    refused(
        &mut doc,
        used(json!("n = 0"), "wingspan", json!({"wing": "F3"})),
        "choose a Wing or a Wing Structure to measure",
    );
    let pick = json!([{"geometry": {"body": "F1.b0"}}]);
    refused(
        &mut doc,
        used(
            json!("n = 0"),
            "wingspan",
            json!({"wing": "F1", "picks": pick}),
        ),
        "it takes no picks",
    );
    refused(
        &mut doc,
        used(
            json!("n = 0"),
            "volume",
            json!({"wing": "F1", "picks": pick}),
        ),
        "is measured on picks, not on a wing",
    );
}

/// The link of a surface as the commands take it and the study keeps it.
#[test]
fn a_surface_linked_to_a_wing() {
    let mut doc = design("half");
    let with = |wing: Value| json!({"surfaces": [{"name": "Wing", "role": "wing", "mirror": true, "wing": wing}]});
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "aerodynamics", "bodies": ["F2.b1000000"],
               "aerodynamics": with(json!("F2"))}),
    );
    let link = |doc: &Document<MockKernel>| {
        let studies = query(doc, json!({"query": "simulation_studies"}));
        studies[0]["aerodynamics"]["surfaces"][0]["wing"].clone()
    };
    assert_eq!(link(&doc)["feature"], "F2");
    let edit = |wing: Value| json!({"cmd": "edit_simulation_study", "name": "Aircraft1", "aerodynamics": with(wing)});
    command(
        &mut doc,
        edit(json!({"feature": "Wing Structure1", "controls": false})),
    );
    let kept = link(&doc);
    assert_eq!(
        (&kept["feature"], &kept["controls"]),
        (&json!("F2"), &json!(false))
    );
    command(&mut doc, edit(json!("Wing1")));
    assert_eq!(link(&doc)["feature"], "F1");

    command(&mut doc, measured("wingspan", "F1"));
    refused(&mut doc, edit(json!("MeasuredParameter1")), "is no wing");
    refused(&mut doc, edit(json!("Wing9")), "no feature is named Wing9");
    assert_eq!(link(&doc)["feature"], "F1");

    // A comparison needs two structures.
    let twice = json!({"query": "wing_structure_comparison", "structures": ["F2", "F2"]});
    let error = doc.query(&twice.to_string()).unwrap_err().to_string();
    assert!(error.contains("is given twice"), "{error}");
}
