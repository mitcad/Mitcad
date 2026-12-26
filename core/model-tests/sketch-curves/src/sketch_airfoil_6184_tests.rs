// SPDX-License-Identifier: MIT
//! Airfoils of sketches (mitcad#6184) through the JSON api: a 0012 and a
//! 2412 close one region each, a named chord and thickness drive a
//! dimension of another sketch through a rename, undo, redo and the file,
//! a designation keeps formulas, one undo step an edit, a cancelled preview
//! leaves nothing, and refusals in words with nothing changed.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::spatial_sketch::SpatialCurveKind;
use mitcad_model::sketch::EntityKind;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn parameter(doc: &Document<MockKernel>, name: &str) -> f64 {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .and_then(|p| p["value"].as_f64())
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

fn parameter_count(doc: &Document<MockKernel>) -> usize {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .len()
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

fn place(s: &Value, id: &Value) -> [f64; 2] {
    let at = &s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))["at"];
    [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), json, "saving again gives the same file");
    loaded.recompute();
    loaded
}

/// A sketch (F1) with an airfoil of `fields`, and the answer.
fn airfoil(fields: Value) -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let mut add = json!({"cmd": "sketch.airfoil", "sketch": "F1"});
    for (field, value) in fields.as_object().unwrap() {
        add[field.as_str()] = value.clone();
    }
    let made = command(&mut doc, add);
    (doc, made)
}

#[test]
fn a_symmetric_and_a_cambered_section_close_one_region_each() {
    for (code, standard) in [("0012", "NACA 0012"), ("NACA 2412", "NACA 2412")] {
        for edge in [
            json!({"type": "standard"}),
            json!({"type": "sharp"}),
            json!({"type": "custom", "thickness": "0.5 mm"}),
        ] {
            let (doc, made) = airfoil(json!({"designation": code, "trailing_edge": edge}));
            let s = sketch(&doc, "F1");
            assert_eq!(s["error"], Value::Null);
            assert_eq!(s["regions"].as_array().unwrap().len(), 1, "{code} {edge}");
            assert_eq!(s["dof"], 0);
            let listed = &s["airfoils"][0];
            assert_eq!(listed["designation"], standard);
            // The query names what the command answered.
            for name in [
                "id",
                "upper",
                "lower",
                "trailing_edge",
                "chord",
                "leading_edge",
                "upper_end",
                "lower_end",
                "chord_end",
                "pivot",
                "quarter_chord",
            ] {
                assert_eq!(listed[name], made["airfoil"][name], "{name}");
            }
            let sharp = edge["type"] == "sharp";
            assert_eq!(listed["trailing_edge"].is_null(), sharp);
            assert_eq!(listed["upper_end"] == listed["lower_end"], sharp);
            let curves = if sharp { 3 } else { 4 };
            assert_eq!(made["made"].as_array().unwrap().len(), curves, "{made}");
        }
    }
}

/// The acceptance case of mitcad#6183: 300 mm and 0.12 give 36 mm, 400 mm
/// gives 48.
#[test]
fn a_named_chord_and_thickness_drive_an_unrelated_dimension() {
    let (mut doc, made) = airfoil(json!({
        "designation": "2412", "chord": "Chord = 300 mm",
        "profile": {"thickness_ratio": "Thickness = 12 %"}
    }));
    let end = made["airfoil"]["chord_end"].clone();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 0], "end": [30, 0]}),
    );
    let line = line["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e.as_str().is_some_and(|e| e.starts_with('c')))
        .unwrap()
        .clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F2",
               "dimension": {"type": "length", "line": line},
               "value": "Depth = Chord * Thickness"}),
    );
    near(parameter(&doc, "Depth"), 36.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Chord", "expression": "400 mm"}),
    );
    near(parameter(&doc, "Depth"), 48.0);
    near(place(&sketch(&doc, "F1"), &end)[0], 400.0);
    // One undo step back, and forth.
    command(&mut doc, json!({"cmd": "undo"}));
    near(parameter(&doc, "Depth"), 36.0);
    near(place(&sketch(&doc, "F1"), &end)[0], 300.0);
    command(&mut doc, json!({"cmd": "redo"}));
    near(parameter(&doc, "Depth"), 48.0);
    // A rename goes into the airfoil and into the dimension.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Chord", "new_name": "Root"}),
    );
    // And all of it through the file.
    let mut doc = reopened(&doc);
    let listed = sketch(&doc, "F1")["airfoils"][0].clone();
    assert_eq!(listed["section"]["placement"]["chord"], "Root");
    assert_eq!(listed["parameters"]["placement.chord"]["parameter"], "Root");
    assert_eq!(
        listed["parameters"]["profile.thickness_ratio"]["parameter"],
        "Thickness"
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Root", "expression": "300 mm"}),
    );
    near(parameter(&doc, "Depth"), 36.0);
    near(place(&sketch(&doc, "F1"), &end)[0], 300.0);
}

#[test]
fn an_edit_changes_what_it_names_and_is_one_undo_step() {
    let (mut doc, made) = airfoil(json!({
        "designation": "2412", "chord": "Chord = 120 mm", "incidence_angle": "4 deg",
        "pivot_ratio": "37.5 %", "x": 10, "y": -5
    }));
    let before = sketch(&doc, "F1");
    let id = made["airfoil"]["id"].clone();
    let answer = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id,
               "profile": {"thickness_ratio": "Chord / 1000 mm"}, "x": 20}),
    );
    assert_eq!(answer["airfoil"]["upper"], made["airfoil"]["upper"]);
    let s = sketch(&doc, "F1");
    let values = &s["airfoils"][0]["values"];
    near(values["profile"]["thickness_ratio"].as_f64().unwrap(), 0.12);
    near(values["placement"]["pivot_ratio"].as_f64().unwrap(), 0.375);
    let pivot = place(&s, &made["airfoil"]["pivot"]);
    near(pivot[0], 20.0);
    near(pivot[1], -5.0);
    // A designation keeps the formula and tells it; asked to, it replaces.
    let kept = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id,
               "designation": "NACA 4415"}),
    );
    assert_eq!(kept["kept"][0]["field"], "thickness_ratio", "{kept}");
    let shape =
        |doc: &Document<MockKernel>| sketch(doc, "F1")["airfoils"][0]["values"]["profile"].clone();
    near(shape(&doc)["thickness_ratio"].as_f64().unwrap(), 0.12);
    near(shape(&doc)["camber_ratio"].as_f64().unwrap(), 0.04);
    let replaced = command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": id,
               "designation": "NACA 4415", "replace_formulas": true}),
    );
    assert_eq!(replaced.get("kept"), None);
    assert_eq!(
        sketch(&doc, "F1")["airfoils"][0]["designation"],
        "NACA 4415"
    );
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(sketch(&doc, "F1"), before);
}

#[test]
fn what_uses_the_airfoil_stays_across_changes_and_the_file() {
    let (mut doc, made) = airfoil(json!({"designation": "2412"}));
    let key = sketch(&doc, "F1")["regions"][0]["key"].clone();
    // A line of the sketch's own from the quarter chord, dimensioned to
    // the trailing edge's upper end.
    let quarter = made["airfoil"]["quarter_chord"].clone();
    let upper_end = made["airfoil"]["upper_end"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": quarter, "end": [40, 60],
               "construction": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "distance", "a": quarter, "b": upper_end},
               "driven": true}),
    );
    let mut doc = reopened(&doc);
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
               "designation": "NACA 4421", "chord": 200, "incidence_angle": "3 deg",
               "trailing_edge": {"type": "custom", "thickness": 1}}),
    );
    let s = sketch(&doc, "F1");
    assert_eq!(s["error"], Value::Null, "{}", s["error"]);
    assert_eq!(s["regions"].as_array().unwrap().len(), 1);
    assert_eq!(s["regions"][0]["key"], key, "the profile keeps its key");
    assert_eq!(s["dimensions"].as_array().unwrap().len(), 1);
    // The line's start went along with the quarter chord.
    let turned = 3f64.to_radians();
    let at = place(&s, &quarter);
    near(at[0], 50.0 * turned.cos());
    near(at[1], -50.0 * turned.sin());
}

#[test]
fn a_cancelled_or_refused_airfoil_leaves_nothing() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let before = doc.to_json();
    let parameters = parameter_count(&doc);
    for (fields, words) in [
        (json!({}), "designation"),
        (json!({"designation": "241"}), "four digits"),
        (json!({"designation": "2400"}), "thickness in percent"),
        (json!({"designation": "2412", "chord": 0}), "chord length"),
        (json!({"designation": "2412", "chord": "10 deg"}), ""),
        (json!({"designation": "2412", "chord": "Missing"}), ""),
        (
            json!({"designation": "2412", "profile": {"thickness_ratio": 12}}),
            "thickness of an airfoil",
        ),
        (
            json!({"designation": "2412", "chord": "C = 100 mm",
                   "trailing_edge": {"type": "custom", "thickness": 90}}),
            "thinner than the airfoil",
        ),
    ] {
        let mut add = json!({"cmd": "sketch.airfoil", "sketch": "F1"});
        for (field, value) in fields.as_object().unwrap() {
            add[field.as_str()] = value.clone();
        }
        let error = refused(&mut doc, add);
        assert!(error.contains(words), "{fields}: {error}");
        assert_eq!(doc.to_json(), before, "{fields}");
    }
    // The panel's preview, made and taken back.
    command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "chord": "C = 100 mm"}),
    );
    assert!(parameter_count(&doc) > parameters);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(parameter_count(&doc), parameters);
    assert_eq!(sketch(&doc, "F1")["entities"], json!([]));
}

/// A cycle is refused; a value changed elsewhere that gives no section
/// fails the sketch with its reason and keeps the definition.
#[test]
fn values_that_give_no_section_keep_the_definition() {
    let (mut doc, _) = airfoil(json!({
        "designation": "2412", "chord": "Chord = 300 mm",
        "profile": {"thickness_ratio": "Thickness = 0.12"}
    }));
    let good = sketch(&doc, "F1");
    let depth = json!({"cmd": "add_parameter", "name": "Depth", "expression": "Chord * Thickness"});
    command(&mut doc, depth);
    refused(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
               "chord": "Depth * 2"}),
    );
    assert_eq!(sketch(&doc, "F1"), good);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "value": 0}),
    );
    let failed = sketch(&doc, "F1");
    let error = failed["error"].as_str().unwrap_or_default().to_owned();
    assert!(error.contains("thickness of an airfoil"), "{error}");
    assert_eq!(
        failed["airfoils"][0]["section"],
        good["airfoils"][0]["section"]
    );
    let feature = query(&doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "error", "{feature}");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "value": 0.12}),
    );
    assert_eq!(sketch(&doc, "F1")["airfoils"], good["airfoils"]);
}

#[test]
fn it_is_deleted_whole_and_can_be_made_ordinary_geometry() {
    let (mut doc, made) =
        airfoil(json!({"designation": "0012", "trailing_edge": {"type": "sharp"}}));
    let upper = made["airfoil"]["upper"].clone();
    let done = command(
        &mut doc,
        json!({"cmd": "sketch.convert_projected", "sketch": "F1", "entities": [upper]}),
    );
    assert_eq!(done["airfoils"], json!([made["airfoil"]["id"]]));
    let s = sketch(&doc, "F1");
    assert_eq!(s.get("airfoils"), None);
    assert_eq!(s["regions"].as_array().unwrap().len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [upper]}),
    );
    let s = sketch(&doc, "F1");
    assert_eq!(s.get("airfoils"), None);
    assert_eq!(s["entities"], json!([]));
    // With its values.
    assert_eq!(parameter_count(&doc), 0);
    // By its own id too.
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [made["airfoil"]["id"]]}),
    );
    assert_eq!(sketch(&doc, "F1")["entities"], json!([]));
    assert_eq!(parameter_count(&doc), 0);
}

/// The number of control points of each spline in `curves`, whose knots
/// must fit them.
fn control_counts(curves: &Value) -> Vec<usize> {
    curves
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "spline")
        .map(|c| {
            let control = c["control"].as_array().unwrap().len();
            let degree = c["degree"].as_u64().unwrap() as usize;
            let knots = c["knots"].as_array().unwrap().len();
            assert_eq!(knots, control + degree + 1, "{c}");
            control
        })
        .collect()
}

/// The number of control points of each spline the sketch F1 stores.
fn stored_counts(doc: &Document<MockKernel>) -> Vec<usize> {
    let FeatureDef::Sketch(def) = &doc.feature("F1".parse().unwrap()).unwrap().def else {
        panic!("F1 is not a sketch");
    };
    def.entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Spline { control, .. } => Some(control.len()),
            _ => None,
        })
        .collect()
}

/// A thickness set outside the sketch draws the airfoil with other numbers
/// of control points while the stored definition keeps the old ones: a copy
/// of its curves and the sketch turned into a 3D sketch are the airfoil as
/// it is drawn now.
#[test]
fn a_copy_and_a_3d_sketch_are_the_airfoil_as_drawn_after_a_parameter_change() {
    let (mut doc, made) = airfoil(json!({
        "designation": "2412", "profile": {"thickness_ratio": "Thickness = 12 %"}
    }));
    let before = stored_counts(&doc);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Thickness", "value": 0.15}),
    );
    // No sketch edit: the stored curves are the old ones, the shown ones not.
    assert_eq!(stored_counts(&doc), before);
    let drawn = sketch(&doc, "F1");
    let after = control_counts(&drawn["entities"]);
    assert_ne!(after, before, "the case needs other numbers of points");

    let of = |name: &str| made["airfoil"][name].clone();
    let copied = query(
        &doc,
        json!({"query": "sketch_fragment", "sketch": "F1",
               "items": [of("upper"), of("lower"), of("trailing_edge")]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.paste", "sketch": "F2", "fragment": copied["fragment"]}),
    );
    let pasted = sketch(&doc, "F2");
    assert_eq!(pasted["error"], Value::Null, "{pasted}");
    assert_eq!(control_counts(&pasted["entities"]), after);
    let area = |s: &Value| s["regions"][0]["area"].as_f64().unwrap();
    assert_eq!(pasted["regions"].as_array().unwrap().len(), 1);
    let (copy, original) = (area(&pasted), area(&drawn));
    assert!(
        (copy - original).abs() < 1e-9 * original,
        "{copy} instead of {original}"
    );

    command(&mut doc, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    let FeatureDef::SpatialSketch(def) = &doc.feature("F1".parse().unwrap()).unwrap().def else {
        panic!("F1 is not a 3D sketch");
    };
    let spatial: Vec<usize> = def
        .curves
        .iter()
        .filter_map(|c| match &c.kind {
            SpatialCurveKind::Spline {
                degree,
                control,
                knots,
                ..
            } => {
                assert_eq!(knots.len(), control.len() + *degree as usize + 1);
                Some(control.len())
            }
            _ => None,
        })
        .collect();
    assert_eq!(spatial, after);
    let status = doc.status("F1".parse().unwrap());
    assert!(status.is_some_and(|s| s.is_ok()), "{status:?}");
}
