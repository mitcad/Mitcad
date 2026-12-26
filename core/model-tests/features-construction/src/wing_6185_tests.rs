// SPDX-License-Identifier: MIT
//! Wing (mitcad#6185) in the timeline: its values as parameters and in
//! formulas, its face names through every change, its tip's own profile,
//! its operations, undo, redo and saving, a preview that leaves nothing, and
//! refusals that leave the design as it was, with the mock kernel. The
//! sections' numbers are `features/wing/tests.rs`'s; the solid is OCCT's:
//! `cli.wing` (`tools/cli/tests/wing.json`).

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

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// The ticket's panel with named chords and a named thickness; the fields
/// of `extra` instead of or beside its own (null takes one away).
fn wing(extra: Value) -> Value {
    let mut def = json!({"type": "wing", "plane": "xy", "span": "800 mm",
        "root_chord": "RootChord = 300 mm", "tip_chord": "RootChord * 0.6",
        "sweep_angle": "12 deg", "dihedral_angle": "5 deg",
        "incidence_angle": "2 deg", "twist_angle": "-3 deg", "twist_axis_ratio": "25 %",
        "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                         "camber_position_ratio": "40 %", "thickness_ratio": "Thick = 12 %"},
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        if item.is_null() {
            def.as_object_mut().unwrap().remove(key);
        } else {
            def[key] = item.clone();
        }
    }
    def
}

/// The same with the parameters it made, as Edit Feature sends it.
fn edited(extra: Value) -> Value {
    let mut def = wing(json!({"root_chord": "RootChord",
        "root_profile": {"type": "naca_four_digit", "camber_ratio": "2 %",
                         "camber_position_ratio": "40 %", "thickness_ratio": "Thick"}}));
    for (key, item) in extra.as_object().unwrap() {
        def[key] = item.clone();
    }
    def
}

fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let mut names: Vec<String> = query(doc, json!({"query": "faces", "body": body}))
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

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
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

/// How many sections and matching points the last loft was given.
fn loft(doc: &Document<MockKernel>) -> (usize, usize) {
    let specs = doc.kernel().specs.borrow();
    let last = specs
        .iter()
        .rev()
        .find(|s| s.starts_with("loft "))
        .expect("a loft");
    (
        last.matches("region ").count(),
        last.matches(" match ").count(),
    )
}

#[test]
fn a_wing_needs_no_sketch_and_its_values_are_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let uid = add(&mut doc, wing(json!({})));
    let feature = status(&doc, &uid);
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(feature["name"], "Wing1");
    assert_eq!(faces(&doc, "F1.b0"), FACES);
    // Six sections for the twist, matched at the leading edge and at both
    // corners of the trailing edge.
    assert_eq!(loft(&doc), (6, 3));

    let def = &feature["def"];
    for (slot, expected) in [
        ("span", 800.0),
        ("root_chord", 300.0),
        ("tip_chord", 180.0),
        ("sweep_angle", 12f64.to_radians()),
        ("dihedral_angle", 5f64.to_radians()),
        ("incidence_angle", 2f64.to_radians()),
        ("twist_angle", (-3f64).to_radians()),
        ("twist_axis_ratio", 0.25),
    ] {
        let found = value(&doc, def[slot].as_str().unwrap());
        assert!((found - expected).abs() < 1e-12, "{slot}: {found}");
    }
    assert_eq!(def["root_profile"]["thickness_ratio"], "Thick");
    assert!((value(&doc, "Thick") - 0.12).abs() < 1e-15);
    assert!(def.get("tip_profile").is_none(), "{def}");
    assert!(def.get("trailing_edge").is_none(), "{def}");
}

/// The chord and the thickness drive what is drawn elsewhere, and a chord
/// follows a formula (mitcad#6183's and mitcad#6185's examples).
#[test]
fn a_wings_values_drive_a_sketch_and_follow_formulas() {
    let mut doc = Document::new(MockKernel::default());
    let uid = add(&mut doc, wing(json!({})));
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let sketch = sketch["uid"].as_str().unwrap().to_owned();
    for (from, to) in [([0, 0], [50, 0]), ([0, 40], [70, 40])] {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": sketch, "start": from, "end": to}),
        );
    }
    for (line, formula) in [
        ("c1", "Rib = RootChord * Thick"),
        ("c4", "Spar = RootChord * 0.3"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "sketch.add_dimension", "sketch": sketch,
                   "dimension": {"type": "length", "line": line}, "value": formula}),
        );
    }
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
    near(value(&doc, "Rib"), 36.0);
    near(value(&doc, "Spar"), 90.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "RootChord", "value": 400}),
    );
    near(value(&doc, "Rib"), 48.0);
    near(value(&doc, "Spar"), 120.0);
    let def = status(&doc, &uid)["def"].clone();
    near(value(&doc, def["tip_chord"].as_str().unwrap()), 240.0);
    assert_eq!(status(&doc, &uid)["status"], "ok");
    assert_eq!(faces(&doc, "F1.b0"), FACES);
}

/// The tip with a profile of its own and back, each kind of trailing edge,
/// no twist: the feature and its faces stay.
#[test]
fn an_edited_wing_keeps_its_faces_and_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let uid = add(&mut doc, wing(json!({})));
    let before = status(&doc, &uid)["def"].clone();
    let edit = |doc: &mut Document<MockKernel>, extra: Value| {
        command(
            doc,
            json!({"cmd": "edit_feature", "uid": "F1", "def": edited(extra)}),
        );
        let feature = status(doc, "F1");
        assert_eq!(feature["status"], "ok", "{feature}");
        feature["def"].clone()
    };
    let tip = json!({"type": "naca_four_digit", "camber_ratio": 0,
                     "camber_position_ratio": 0, "thickness_ratio": "Thick * 0.75"});
    let def = edit(&mut doc, json!({"tip_profile": tip}));
    assert_eq!(def["span"], before["span"]);
    assert_eq!(def["twist_angle"], before["twist_angle"]);
    let thin = def["tip_profile"]["thickness_ratio"].as_str().unwrap();
    assert!((value(&doc, thin) - 0.09).abs() < 1e-12);
    assert_eq!(faces(&doc, "F1.b0"), FACES);
    // Thinner at the root, thinner at the tip.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thick", "value": 0.2}),
    );
    assert!((value(&doc, thin) - 0.15).abs() < 1e-12);

    let def = edit(
        &mut doc,
        json!({"trailing_edge": {"type": "custom", "thickness": "1.5 mm"}}),
    );
    assert!(def.get("tip_profile").is_none(), "{def}");
    assert!((value(&doc, def["trailing_edge"]["thickness"].as_str().unwrap()) - 1.5).abs() < 1e-12);
    assert_eq!(faces(&doc, "F1.b0"), FACES);

    // A sharp edge has no trailing face; the others are the same.
    edit(
        &mut doc,
        json!({"trailing_edge": {"type": "sharp"}, "twist_angle": 0}),
    );
    assert_eq!(
        faces(&doc, "F1.b0"),
        ["F1:lower", "F1:root", "F1:tip", "F1:upper"]
    );
    assert_eq!(loft(&doc), (2, 2));
}

#[test]
fn undo_redo_and_saving_keep_the_wing() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let uid = add(&mut doc, wing(json!({})));
    let made = doc.to_json();
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), empty);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(doc.to_json(), made);
    assert_eq!(faces(&doc, "F1.b0"), FACES);

    let mut opened = Document::from_json(&made, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), made);
    assert_eq!(status(&opened, &uid)["def"], status(&doc, &uid)["def"]);
    assert_eq!(status(&opened, &uid)["status"], "ok");
    assert_eq!(faces(&opened, "F1.b0"), FACES);
}

/// What a panel's live preview does: evaluated, nothing left behind.
#[test]
fn a_preview_leaves_no_geometry_and_no_parameters() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let text = json!({"cmd": "add_feature", "def": wing(json!({}))}).to_string();
    let shown: Value = serde_json::from_str(&doc.preview(&text).unwrap()).unwrap();
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_eq!(doc.to_json(), empty);
    assert!(doc.bodies().is_empty());

    add(&mut doc, wing(json!({})));
    let made = doc.to_json();
    let text = json!({"cmd": "edit_feature", "uid": "F1", "def": edited(json!({"span": 500}))})
        .to_string();
    let shown: Value = serde_json::from_str(&doc.preview(&text).unwrap()).unwrap();
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_eq!(doc.to_json(), made);
}

/// Refused in words, the design as it was; a parameter changed into such a
/// value fails the wing alone, and a good one mends it.
#[test]
fn what_makes_no_wing_leaves_the_design_as_it_was() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    for (extra, says) in [
        (json!({"span": 0}), "span is zero"),
        (
            json!({"root_chord": "0 mm", "tip_chord": "180 mm"}),
            "root chord",
        ),
        (json!({"tip_chord": "-180 mm"}), "tip chord"),
        (json!({"sweep_angle": "90 deg"}), "sweep"),
        (json!({"twist_angle": "100 deg"}), "tip is the wrong way"),
        (json!({"twist_axis_ratio": "120 %"}), "twist axis"),
        (json!({"twist_axis_ratio": "25 mm"}), "twist_axis_ratio"),
        (
            json!({"trailing_edge": {"type": "custom", "thickness": 0}}),
            "trailing edge",
        ),
        (json!({"plane": null}), "needs a plane or a placement"),
        (
            json!({"at": {"axis": "z"}}),
            "a wing placed by at takes no plane",
        ),
        (json!({"participants": ["F9.b0"]}), "bod"),
        (json!({"paint": "red"}), "paint"),
    ] {
        let error = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": wing(extra.clone())}),
        )
        .unwrap_err();
        assert!(error.contains(says), "{extra}: {error}");
        assert_eq!(doc.to_json(), empty, "{extra}");
    }

    add(&mut doc, wing(json!({})));
    let box_def = json!({"type": "box", "plane": "xy", "corner": [500, 0], "length": 10,
                         "width": 10, "height": 10, "operation": "new_body"});
    let block = add(&mut doc, box_def);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "RootChord", "value": 0}),
    );
    let failed = status(&doc, "F1");
    assert_eq!(failed["status"], "error", "{failed}");
    assert!(failed.to_string().contains("root chord"), "{failed}");
    assert_eq!(status(&doc, &block)["status"], "ok");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "RootChord", "value": 250}),
    );
    assert_eq!(status(&doc, "F1")["status"], "ok");
    assert_eq!(faces(&doc, "F1.b0"), FACES);
}

/// Placed as the primitives: at a point of the plane or by a pick, and
/// combined with bodies as they are.
#[test]
fn a_wing_is_placed_and_combined_as_a_primitive() {
    let mut doc = Document::new(MockKernel::default());
    let first = add(&mut doc, wing(json!({"center": [10, "Up = 5 mm"]})));
    assert_eq!(status(&doc, &first)["status"], "ok");
    assert!((value(&doc, "Up") - 5.0).abs() < 1e-12);
    let mut doc = Document::new(MockKernel::default());
    let block = add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 100,
               "width": 100, "height": 100, "operation": "new_body"}),
    );
    let body = format!("{block}.b0");
    for (i, operation) in ["join", "cut", "intersect"].into_iter().enumerate() {
        let uid = add(
            &mut doc,
            wing(
                json!({"plane": null, "at": {"axis": "z", "offset": "10 mm"},
                        "root_chord": "200 mm", "tip_chord": "120 mm",
                        "root_profile": {"type": "naca_four_digit", "camber_ratio": 0,
                            "camber_position_ratio": 0, "thickness_ratio": 0.12},
                        "operation": operation, "participants": [body]}),
            ),
        );
        let feature = status(&doc, &uid);
        assert_eq!(feature["status"], "ok", "{operation}: {feature}");
        assert_eq!(doc.bodies().len(), 1, "{operation}");
        assert_eq!(uid, format!("F{}", i + 2));
    }
    // A new component of its own.
    add(&mut doc, wing(json!({"operation": "new_component"})));
    let tree = query(&doc, json!({"query": "components"}));
    assert!(tree["occurrences"][0].is_object(), "{tree}");
    assert_eq!(doc.bodies().len(), 2);
}
