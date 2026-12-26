// SPDX-License-Identifier: MIT
//! My Library of the Symbol Library (mitcad#6225): a symbol of a sketch
//! placed from it in another design's sketch, Model tab and sheet,
//! replaced, updated on request, copied into This Design and deleted. Its
//! folder is one for the process (`set_user_library`), so the test has a
//! group, and so a process, of its own; the other tests of the library are
//! `src/symbols_6225_tests.rs`.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::print_library::{set_user_library, user_library};
use mitcad_model::sketch::EntityKind;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;
// The api's commands for the mock kernel, compiled there once
// (mitcad#2867).
use mitcad_model_tests_support as _;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Doc, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} ran: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Doc, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn undo_label(doc: &Doc) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A design with Sketch1 (F1), empty, and the drawing D1 in a unit
/// (`millimeters`, `inches`).
fn design(unit: &str) -> Doc {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": unit}),
    );
    doc
}

/// A line of Sketch1; its curve.
fn sketch_line(doc: &mut Doc, start: [f64; 2], end: [f64; 2]) -> String {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The ends of Sketch1's lines that are no construction, in micrometers,
/// sorted.
fn points(doc: &Doc) -> Vec<(i64, i64)> {
    let FeatureDef::Sketch(def) = &doc.feature(FeatureUid(1)).unwrap().def else {
        panic!("Sketch1");
    };
    let mut out: Vec<(i64, i64)> = def
        .entities
        .iter()
        .filter(|e| e.axis.is_none() && !e.construction && !e.is_point())
        .flat_map(|e| e.kind.points())
        .filter_map(|id| match def.entity(id)?.kind {
            EntityKind::Point { at } => Some((
                (at[0] * 1000.0).round() as i64,
                (at[1] * 1000.0).round() as i64,
            )),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[test]
fn a_symbol_of_a_sketch_goes_from_my_library_into_another_design() {
    struct Restore(Option<std::path::PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_user_library(self.0.take());
        }
    }
    let dir = unique_temp_dir("symbols-6225-my");
    let _restore = Restore(user_library());
    set_user_library(Some(dir.clone()));

    // An angle of two lines, 20 by 10, its base point at its corner.
    let mut doc = design("millimeters");
    let level = sketch_line(&mut doc, [10.0, 10.0], [30.0, 10.0]);
    let upright = sketch_line(&mut doc, [10.0, 10.0], [10.0, 20.0]);
    let before = points(&doc);
    let seen = query(
        &doc,
        json!({"query": "symbol_selection", "sketch": "F1", "items": [level, upright]}),
    );
    assert_eq!(seen["base"], json!([20.0, 15.0]), "its middle: {seen}");
    let step = undo_label(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "symbol.add", "library": "my", "name": "Angle 6225", "group": "Marks / Corners",
               "words": "bracket", "sketch": "F1", "items": [level, upright], "base": [10, 10]}),
    );
    assert_eq!(made["group"], "Marks/Corners", "{made}");
    assert_eq!(points(&doc), before, "what was drawn stays");
    assert_eq!(undo_label(&doc), step, "no step of the design");

    // Another design, in inches; the library read from its folder.
    let mut other = design("inches");
    let found = query(&other, json!({"query": "symbols", "text": "bracket"}));
    assert_eq!(found["symbols"][0]["name"], "Angle 6225", "{found}");
    assert_eq!(found["symbols"][0]["library"], "my");
    command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:angle 6225", "sketch": "F1",
               "at": [100, 0], "angle": std::f64::consts::FRAC_PI_2}),
    );
    assert_eq!(undo_label(&other), "Add Symbol Angle 6225");
    assert_eq!(
        points(&other),
        [(90_000, 0), (100_000, 0), (100_000, 20_000)],
        "turned about its base point"
    );
    // On the Model tab in inches and on the sheet in millimeters.
    let on_model = command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:Angle 6225", "drawing": "D1", "at": [1, 2]}),
    );
    let model = query(
        &other,
        json!({"query": "drafting_query", "drawing": "D1", "window": [[-9, -9], [9, 9]],
               "crossing": true}),
    );
    let reference = &model["entities"][0];
    assert_eq!(reference["handle"], on_model["handle"], "{model}");
    assert_eq!(reference["at"], json!([1.0, 2.0]), "{model}");
    let scale = reference["scale"][0].as_f64().unwrap();
    assert!(near(scale * 25.4, 1.0), "{reference}");
    command(
        &mut other,
        json!({"cmd": "symbol.place", "symbol": "my:Angle 6225", "drawing": "D1", "sheet": 0,
               "at": [100, 100]}),
    );

    // Replaced: refused without asking, then a new version; what is placed
    // stays until it is updated.
    let long = sketch_line(&mut doc, [0.0, 0.0], [40.0, 0.0]);
    let again = json!({"cmd": "symbol.add", "library": "my", "name": "angle 6225",
                       "sketch": "F1", "items": [long], "base": [0, 0]});
    let why = refused(&mut doc, again.clone());
    assert!(why.contains("already"), "{why}");
    let mut replace = again;
    replace["replace"] = json!(true);
    let made = command(&mut doc, replace);
    assert_eq!(
        (&made["version"], &made["replaced"]),
        (&json!(2), &json!(true))
    );
    assert_eq!(
        (&made["group"], &made["words"]),
        (&json!("Marks/Corners"), &json!("bracket")),
        "what was not given stays: {made}"
    );
    let placed = points(&other);
    let FeatureDef::Sketch(def) = &other.feature(FeatureUid(1)).unwrap().def else {
        panic!("Sketch1");
    };
    let instance = json!(def.blocks[0].id);
    let origin = query(
        &other,
        json!({"query": "symbol_origin", "sketch": "F1", "instances": [instance]}),
    );
    assert_eq!(origin["placed"][0]["version"], 1, "{origin}");
    assert_eq!(origin["placed"][0]["latest"], 2, "{origin}");
    let updated = command(
        &mut other,
        json!({"cmd": "symbol.update", "sketch": "F1", "instance": instance}),
    );
    assert_eq!(updated["updated"], true, "{updated}");
    assert_eq!(points(&other), [(100_000, 0), (100_000, 40_000)]);
    command(&mut other, json!({"cmd": "undo"}));
    assert_eq!(points(&other), placed);

    // Into This Design as a symbol of its own, and out of My Library.
    let id = made["id"].clone();
    let copied = command(
        &mut other,
        json!({"cmd": "symbol.copy", "from": "my", "ids": [id], "to": "design"}),
    );
    assert_eq!(copied["added"], 1, "{copied}");
    assert_ne!(json!(other.symbols()[0].id), id);
    command(
        &mut other,
        json!({"cmd": "symbol.delete", "library": "my", "ids": [id]}),
    );
    let left = query(&other, json!({"query": "symbols", "libraries": ["my"]}));
    assert_eq!(left["found"], 0, "{left}");
}
