// SPDX-License-Identifier: MIT
//! The decimal places of sketch lengths (mitcad#3401) on the mock kernel:
//! one choice for each length unit, set by `set_units` with the design's
//! unit in one undo step, answered by the `document` query, saved with the
//! design and read back; four places for a unit without a choice, also in
//! designs saved before; values and expressions untouched.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_api::script_export::export_script;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn units(doc: &Document<MockKernel>) -> Value {
    let document: Value = serde_json::from_str(
        &doc.query(&json!({"query": "document"}).to_string())
            .unwrap(),
    )
    .unwrap();
    document["units"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    let document: Value = serde_json::from_str(
        &doc.query(&json!({"query": "document"}).to_string())
            .unwrap(),
    )
    .unwrap();
    document["undo"].clone()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    let document: Value = serde_json::from_str(
        &doc.query(&json!({"query": "document"}).to_string())
            .unwrap(),
    )
    .unwrap();
    document["undo_depth"].as_u64().unwrap()
}

/// The places the document query gives `unit`.
fn places(doc: &Document<MockKernel>, unit: &str) -> Value {
    units(doc)["sketch_length_decimals_by_unit"][unit].clone()
}

#[test]
fn every_unit_starts_at_four_places() {
    let doc = Document::new(MockKernel::default());
    let units = units(&doc);
    assert_eq!(units["length"], "mm");
    assert_eq!(units["sketch_length_decimals"], 4);
    for unit in ["mm", "cm", "m", "in", "ft"] {
        assert_eq!(units["sketch_length_decimals_by_unit"][unit], 4, "{unit}");
    }
    // No choice of its own: left out of the file.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("sketch_length_decimals").is_none(), "{file}");
}

#[test]
fn each_unit_keeps_its_own_places_through_unit_changes_undo_and_the_file() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "w", "expression": "12.3456"}),
    );
    let depth = undo_depth(&doc);

    // A precision-only edit: one undo step of its own, the unit unchanged.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_decimals": {"mm": 5}}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_eq!(undo_label(&doc), "Sketch Length Decimal Places");
    assert_eq!(units(&doc)["length"], "mm");
    assert_eq!(units(&doc)["sketch_length_decimals"], 5);

    // The unit and its places together: one undo step.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "in", "sketch_length_decimals": {"in": 6}}),
    );
    assert_eq!(undo_depth(&doc), depth + 2);
    assert_eq!(undo_label(&doc), "Change Units to in");
    assert_eq!(units(&doc)["length"], "in");
    assert_eq!(units(&doc)["sketch_length_decimals"], 6);
    assert_eq!(places(&doc, "mm"), 5);

    // A third unit, then back: each unit shows its own places again.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "m", "sketch_length_decimals": {"m": 2}}),
    );
    assert_eq!(units(&doc)["sketch_length_decimals"], 2);
    command(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    assert_eq!(units(&doc)["sketch_length_decimals"], 5);
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    assert_eq!(units(&doc)["sketch_length_decimals"], 6);
    assert_eq!(places(&doc, "cm"), 4);
    assert_eq!(places(&doc, "ft"), 4);

    // The same places again are no step.
    let before = undo_depth(&doc);
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "in", "sketch_length_decimals": {"in": 6, "cm": 4}}),
    );
    assert_eq!(undo_depth(&doc), before);

    // Saved and read back: all three choices, nothing for the others.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["sketch_length_decimals"],
        json!({"in": 6, "m": 2, "mm": 5})
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(units(&loaded)["length"], "in");
    assert_eq!(units(&loaded)["sketch_length_decimals"], 6);
    assert_eq!(places(&loaded, "mm"), 5);
    assert_eq!(places(&loaded, "m"), 2);
    assert_eq!(places(&loaded, "cm"), 4);
    command(&mut loaded, json!({"cmd": "set_units", "length": "mm"}));
    assert_eq!(units(&loaded)["sketch_length_decimals"], 5);

    // Undo takes the unit and its places back as one step.
    command(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "cm", "sketch_length_decimals": {"cm": 1}}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(units(&doc)["length"], "mm");
    assert_eq!(places(&doc, "cm"), 4);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(units(&doc)["length"], "cm");
    assert_eq!(units(&doc)["sketch_length_decimals"], 1);

    // Values and expressions are untouched by the places.
    let parameters: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parameters"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let w = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "w")
        .unwrap();
    assert!(
        (w["value"].as_f64().unwrap() - 12.3456).abs() < 1e-12,
        "{w}"
    );
}

#[test]
fn places_beyond_twelve_and_damaged_files_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    // 0 and 12 are taken.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_decimals": {"mm": 0, "in": 12}}),
    );
    assert_eq!(units(&doc)["sketch_length_decimals"], 0);
    assert_eq!(places(&doc, "in"), 12);
    let depth = undo_depth(&doc);
    // 13 is refused in words and changes nothing, also not the unit.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_units", "length": "in", "sketch_length_decimals": {"in": 13}}),
    );
    assert!(error.contains("0 to 12 decimal places"), "{error}");
    assert_eq!(units(&doc)["length"], "mm");
    assert_eq!(undo_depth(&doc), depth);
    // A unit that is no length unit is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_decimals": {"deg": 2}}),
    );
    assert!(error.contains("not a length unit"), "{error}");

    // A damaged file is refused: places beyond 12, a key that is no unit.
    let saved = doc.to_json();
    assert!(saved.contains("\"sketch_length_decimals\""), "{saved}");
    let file: Value = serde_json::from_str(&saved).unwrap();
    for damaged in [
        json!({"mm": 13}),
        json!({"deg": 2}),
        json!({"mm": "4"}),
        json!(4),
    ] {
        let mut bad = file.clone();
        bad["sketch_length_decimals"] = damaged.clone();
        assert!(
            Document::from_json(&bad.to_string(), MockKernel::default()).is_err(),
            "{damaged}"
        );
    }
    // A file saved before: no field, every unit at four.
    let mut older = file.clone();
    older
        .as_object_mut()
        .unwrap()
        .remove("sketch_length_decimals");
    let loaded = Document::from_json(&older.to_string(), MockKernel::default()).unwrap();
    assert_eq!(units(&loaded)["sketch_length_decimals"], 4);
    assert_eq!(places(&loaded, "in"), 4);
}

#[test]
fn an_exported_script_sets_the_places_again() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "in", "sketch_length_decimals": {"in": 6, "mm": 3}}),
    );
    let exported = export_script(&doc, None).unwrap();
    let set = exported
        .script
        .iter()
        .find(|step| step["cmd"] == "set_units")
        .unwrap_or_else(|| panic!("no set_units in {:?}", exported.script));
    assert_eq!(set["length"], "in");
    assert_eq!(set["sketch_length_decimals"], json!({"in": 6, "mm": 3}));
    let mut replayed = Document::new(MockKernel::default());
    command(&mut replayed, set.clone());
    assert_eq!(units(&replayed)["sketch_length_decimals"], 6);
    assert_eq!(places(&replayed, "mm"), 3);
}
