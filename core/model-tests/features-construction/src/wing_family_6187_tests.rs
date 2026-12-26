// SPDX-License-Identifier: MIT
//! A wing whose ends are of the NACA five-digit, modified four-digit,
//! 6-series and 6A-series families (mitcad#6187), with the mock kernel: a
//! family of its own at either end, a tip that follows the root by formulas,
//! through a rename, undo, redo and the file, a change of family that keeps
//! the faces and the parameters, and values that make no wing. The solids
//! are OCCT's in `cli.airfoil_families`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn feature(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "feature", "uid": "F1"}))
}

/// The wing's definition; it must be good.
#[track_caller]
fn wing(doc: &Document<MockKernel>) -> Value {
    let feature = feature(doc);
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": "F1.b0"}))
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|face| face["names"].as_array().unwrap().clone())
        .map(|name| name.as_str().unwrap().to_owned())
        .collect();
    names.sort_unstable();
    names
}

const FACES: [&str; 5] = [
    "F1:lower",
    "F1:root",
    "F1:tip",
    "F1:trailing_edge",
    "F1:upper",
];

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

/// What a value of the tip's profile gives now.
fn tip(doc: &Document<MockKernel>, field: &str) -> f64 {
    let def = feature(doc)["def"].clone();
    value(doc, def["tip_profile"][field].as_str().unwrap())
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

/// The inputs a designation gives, as a panel or an agent gets them.
fn profile(doc: &Document<MockKernel>, designation: &str) -> Value {
    query(
        doc,
        json!({"query": "airfoil_profile", "designation": designation}),
    )["profile"]
        .clone()
}

fn panel(root: Value, tip: Value) -> Value {
    json!({"type": "wing", "plane": "xy", "span": "Span = 800 mm", "root_chord": "Chord = 300 mm",
           "tip_chord": "Chord * 0.6", "twist_angle": "-2 deg", "root_profile": root,
           "tip_profile": tip, "operation": "new_body"})
}

fn add(def: &Value) -> Value {
    json!({"cmd": "add_feature", "def": def})
}

/// A 23012 root and a 63A210 tip that is thinner and lifts less, both by the
/// root's values.
fn linked() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let def = panel(
        json!({"type": "naca_five_digit", "design_lift_coefficient": "Lift = 0.3",
               "camber_position_ratio": "15 %", "thickness_ratio": "Thick = 12 %"}),
        json!({"type": "naca_six_a_series", "series": "63A",
               "design_lift_coefficient": "Lift - 0.1", "thickness_ratio": "Thick - 0.02"}),
    );
    command(&mut doc, add(&def));
    doc
}

#[test]
fn each_end_has_a_family_of_its_own() {
    let codes = ["2412", "23112", "2409-34", "64A210"];
    for (root, tip) in codes.iter().zip(codes.iter().cycle().skip(1)) {
        let mut doc = Document::new(MockKernel::default());
        let def = panel(profile(&doc, root), profile(&doc, tip));
        command(&mut doc, add(&def));
        let stored = wing(&doc);
        for end in ["root_profile", "tip_profile"] {
            assert_eq!(stored[end]["type"], def[end]["type"], "{root} to {tip}");
        }
        assert_eq!(faces(&doc), FACES, "{root} to {tip}");
    }
}

/// A 6-series section ends in a point: beside a finite trailing edge the
/// wing asks for one edge for both.
#[test]
fn a_pointed_end_and_a_finite_one_need_one_trailing_edge() {
    let mut doc = Document::new(MockKernel::default());
    let mut def = panel(profile(&doc, "63-212"), profile(&doc, "2412"));
    let error = run(&mut doc, add(&def)).unwrap_err();
    assert!(
        error.contains("a sharp or a custom trailing edge"),
        "{error}"
    );
    assert!(doc.bodies().is_empty());
    def["trailing_edge"] = json!({"type": "custom", "thickness": "1 mm"});
    command(&mut doc, add(&def));
    assert_eq!(faces(&doc), FACES);

    let mut doc = Document::new(MockKernel::default());
    let both = panel(profile(&doc, "63-212"), profile(&doc, "65-415 a=0.5"));
    command(&mut doc, add(&both));
    wing(&doc);
    assert_eq!(faces(&doc).len(), 4);
}

#[test]
fn a_tip_follows_the_root_by_formulas() {
    let mut doc = linked();
    near(tip(&doc, "thickness_ratio"), 0.1);
    near(tip(&doc, "design_lift_coefficient"), 0.2);
    let set = |doc: &mut Document<MockKernel>, name: &str, expression: &str| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": name, "expression": expression}),
        );
    };
    set(&mut doc, "Thick", "15 / 100");
    near(tip(&doc, "thickness_ratio"), 0.13);
    command(&mut doc, json!({"cmd": "undo"}));
    near(tip(&doc, "thickness_ratio"), 0.1);
    command(&mut doc, json!({"cmd": "redo"}));
    near(tip(&doc, "thickness_ratio"), 0.13);
    assert_eq!(faces(&doc), FACES);

    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Lift", "new_name": "Cruise"}),
    );
    let before = wing(&doc);
    assert_eq!(before["root_profile"]["design_lift_coefficient"], "Cruise");
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(doc.to_json(), saved);
    assert_eq!(wing(&doc), before);
    set(&mut doc, "Cruise", "0.45");
    near(tip(&doc, "design_lift_coefficient"), 0.35);
    wing(&doc);

    // A tip that is left out is the root's, whatever its family.
    let mut same = before;
    same.as_object_mut().unwrap().remove("tip_profile");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": same}),
    );
    assert!(wing(&doc).get("tip_profile").is_none());
    assert_eq!(faces(&doc), FACES);
}

/// The tip's family changed as a panel does it: `airfoil_profile` with the
/// wing as the owner of its parameters, and the answer sent back.
#[test]
fn a_change_of_family_keeps_the_faces_and_the_parameters() {
    let mut doc = linked();
    let first = wing(&doc);
    let before = doc.to_json();
    let ask = |doc: &Document<MockKernel>, more: Value| {
        let mut asked = json!({"query": "airfoil_profile", "owner": "F1",
                                "profile": first["tip_profile"]});
        for (key, item) in more.as_object().unwrap() {
            asked[key.as_str()] = item.clone();
        }
        query(doc, asked)
    };
    let edit = |doc: &mut Document<MockKernel>, tip: &Value| {
        let mut def = first.clone();
        def["tip_profile"] = tip.clone();
        command(doc, json!({"cmd": "edit_feature", "uid": "F1", "def": def}));
    };
    // The lift and the thickness are the 5-digit family's too.
    let five = ask(&doc, json!({"family": "naca_five_digit"}));
    assert_eq!(five["dropped"], json!([]));
    edit(&mut doc, &five["profile"]);
    let now = wing(&doc);
    assert_eq!(now["tip_profile"]["type"], "naca_five_digit");
    for slot in ["thickness_ratio", "design_lift_coefficient"] {
        assert_eq!(now["tip_profile"][slot], first["tip_profile"][slot]);
    }
    assert_eq!(now["root_profile"], first["root_profile"]);
    assert_eq!(faces(&doc), FACES);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);

    // The lift has no place in a four-digit profile, and is named.
    let four = ask(&doc, json!({"designation": "2410"}));
    assert_eq!(
        four["dropped"],
        json!([{"field": "design_lift_coefficient", "formula": "Lift - 0.1"}])
    );
    assert_eq!(four["kept"], json!([]));
    edit(&mut doc, &four["profile"]);
    near(tip(&doc, "camber_ratio"), 0.02);
    near(tip(&doc, "thickness_ratio"), 0.1);
    assert_eq!(faces(&doc), FACES);
}

#[test]
fn a_value_out_of_a_family_s_range_fails_the_wing_until_it_is_good() {
    let mut doc = linked();
    let good = wing(&doc);
    let set = |doc: &mut Document<MockKernel>, name: &str, value: f64| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": name, "value": value}),
        );
    };
    // The tip's lift is below zero, the root's is not.
    set(&mut doc, "Lift", 0.05);
    let failed = feature(&doc);
    assert_eq!(failed["status"], "error");
    assert!(failed.to_string().contains("tip profile"), "{failed}");
    assert!(failed.to_string().contains("lift coefficient"), "{failed}");
    set(&mut doc, "Lift", 0.3);
    assert_eq!(wing(&doc), good);
    // Too thick for the 6A-series, not for the five-digit root.
    set(&mut doc, "Thick", 0.35);
    let failed = feature(&doc);
    assert!(failed.to_string().contains("1 % to 30 %"), "{failed}");
    set(&mut doc, "Thick", 0.12);
    assert_eq!(wing(&doc), good);
}

/// A 6A-series profile's own trailing edge is thin, 0.0042 of the thickness:
/// it is there on ordinary wings, and refused in words where the wing is
/// thousands of times larger than its edge.
#[test]
fn a_6a_series_edge_is_thick_enough_for_ordinary_wings() {
    let panel = |doc: &Document<MockKernel>, code: &str, span: f64, chords: [f64; 2]| {
        let mut def = panel(profile(doc, code), Value::Null);
        def.as_object_mut().unwrap().remove("tip_profile");
        def["span"] = json!(span);
        def["root_chord"] = json!(chords[0]);
        def["tip_chord"] = json!(chords[1]);
        add(&def)
    };
    for (code, span, chords) in [
        ("63A010", 800.0, [300.0, 180.0]),
        ("64A006", 3000.0, [200.0, 80.0]),
        ("65A008", 60.0, [12.0, 5.0]),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let added = panel(&doc, code, span, chords);
        command(&mut doc, added);
        wing(&doc);
        assert_eq!(faces(&doc), FACES, "{code}");
    }
    let mut doc = Document::new(MockKernel::default());
    let thin = panel(&doc, "63A001", 2000.0, [60.0, 60.0]);
    let error = run(&mut doc, thin).unwrap_err();
    assert!(error.contains("trailing edge is too thin"), "{error}");
}
