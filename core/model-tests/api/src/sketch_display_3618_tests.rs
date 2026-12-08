// SPDX-License-Identifier: MIT
//! The sketch display beside the places of sketch lengths (mitcad#3618) on
//! the mock kernel: whether decimal lengths drop their trailing zeros, the
//! places of angles and whether angles drop theirs, set by `set_units` in
//! one undo step, answered by the `document` query, saved with the design
//! and read back; fixed places, four for angles, by default and in designs
//! saved before; a new design that starts with a display as its initial
//! state.

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::policy::DesignPreset;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, SketchDisplay};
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

fn document(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "document"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn units(doc: &Document<MockKernel>) -> Value {
    document(doc)["units"].clone()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    document(doc)["undo_depth"].as_u64().unwrap()
}

/// The display the reporter asked for: two places, trailing zeros dropped,
/// for lengths and angles.
fn short_display() -> SketchDisplay {
    SketchDisplay::from_json(&json!({
        "sketch_length_decimals": {"mm": 2, "in": 4, "cm": 4},
        "sketch_length_trim": true,
        "sketch_angle_decimals": 2,
        "sketch_angle_trim": true,
    }))
    .unwrap()
}

#[test]
fn fixed_places_and_four_for_angles_by_default() {
    let doc = Document::new(MockKernel::default());
    let units = units(&doc);
    assert_eq!(units["sketch_length_trim"], false);
    assert_eq!(units["sketch_angle_decimals"], 4);
    assert_eq!(units["sketch_angle_trim"], false);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for field in [
        "sketch_length_trim",
        "sketch_angle_decimals",
        "sketch_angle_trim",
    ] {
        assert!(file.get(field).is_none(), "{field}: {file}");
    }
    assert_eq!(doc.sketch_display(), SketchDisplay::default());
}

#[test]
fn each_setting_is_one_undo_step_and_saved_with_the_design() {
    let mut doc = Document::new(MockKernel::default());
    let depth = undo_depth(&doc);

    // The angles alone.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_angle_decimals": 2,
               "sketch_angle_trim": true}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_eq!(document(&doc)["undo"], "Sketch Angle Decimal Places");
    assert_eq!(units(&doc)["sketch_angle_decimals"], 2);
    assert_eq!(units(&doc)["sketch_angle_trim"], true);
    assert_eq!(units(&doc)["sketch_length_trim"], false);

    // The lengths' trailing zeros with their places: one step.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_decimals": {"mm": 2},
               "sketch_length_trim": true}),
    );
    assert_eq!(undo_depth(&doc), depth + 2);
    assert_eq!(document(&doc)["undo"], "Sketch Decimal Places");
    assert_eq!(units(&doc)["sketch_length_decimals"], 2);
    assert_eq!(units(&doc)["sketch_length_trim"], true);

    // The same again is no step.
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_trim": true,
               "sketch_angle_decimals": 2, "sketch_angle_trim": true}),
    );
    assert_eq!(undo_depth(&doc), depth + 2);

    // Another unit keeps the one trailing-zero choice and its own places.
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    assert_eq!(units(&doc)["sketch_length_decimals"], 4);
    assert_eq!(units(&doc)["sketch_length_trim"], true);
    command(&mut doc, json!({"cmd": "set_units", "length": "mm"}));
    assert_eq!(units(&doc)["sketch_length_decimals"], 2);

    // Saved and read back.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["sketch_length_trim"], true);
    assert_eq!(file["sketch_angle_decimals"], 2);
    assert_eq!(file["sketch_angle_trim"], true);
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(units(&loaded)["sketch_length_trim"], true);
    assert_eq!(units(&loaded)["sketch_angle_decimals"], 2);
    assert_eq!(units(&loaded)["sketch_angle_trim"], true);

    // Undo takes each step back.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(units(&doc)["sketch_length_trim"], false);
    assert_eq!(units(&doc)["sketch_length_decimals"], 4);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(units(&doc)["sketch_angle_decimals"], 4);
    assert_eq!(units(&doc)["sketch_angle_trim"], false);
    assert_eq!(undo_depth(&doc), depth);
}

#[test]
fn places_beyond_twelve_and_damaged_files_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_angle_decimals": 0}),
    );
    assert_eq!(units(&doc)["sketch_angle_decimals"], 0);
    let depth = undo_depth(&doc);
    let error = refused(
        &mut doc,
        json!({"cmd": "set_units", "length": "in", "sketch_angle_decimals": 13}),
    );
    assert!(error.contains("0 to 12 decimal places"), "{error}");
    assert_eq!(units(&doc)["length"], "mm");
    assert_eq!(undo_depth(&doc), depth);

    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_trim": true}),
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for (field, damaged) in [
        ("sketch_angle_decimals", json!(13)),
        ("sketch_angle_decimals", json!("2")),
        ("sketch_length_trim", json!("yes")),
        ("sketch_angle_trim", json!(1)),
    ] {
        let mut bad = file.clone();
        bad[field] = damaged.clone();
        assert!(
            Document::from_json(&bad.to_string(), MockKernel::default()).is_err(),
            "{field}: {damaged}"
        );
    }
    // A file saved before: none of the fields, as before.
    let mut older = file.clone();
    let fields = older.as_object_mut().unwrap();
    for field in [
        "sketch_length_trim",
        "sketch_angle_decimals",
        "sketch_angle_trim",
    ] {
        fields.remove(field);
    }
    let loaded = Document::from_json(&older.to_string(), MockKernel::default()).unwrap();
    assert_eq!(units(&loaded)["sketch_length_trim"], false);
    assert_eq!(units(&loaded)["sketch_angle_decimals"], 4);
    assert_eq!(units(&loaded)["sketch_angle_trim"], false);
}

#[test]
fn an_exported_script_sets_the_display_again() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_trim": true,
               "sketch_angle_decimals": 1, "sketch_angle_trim": true}),
    );
    let exported = export_script(&doc, None).unwrap();
    let set = exported
        .script
        .iter()
        .find(|step| step["cmd"] == "set_units")
        .unwrap_or_else(|| panic!("no set_units in {:?}", exported.script));
    assert_eq!(set["length"], "mm");
    assert_eq!(set["sketch_length_trim"], true);
    assert_eq!(set["sketch_angle_decimals"], 1);
    assert_eq!(set["sketch_angle_trim"], true);
    let mut replayed = Document::new(MockKernel::default());
    command(&mut replayed, set.clone());
    assert_eq!(replayed.sketch_display(), doc.sketch_display());

    // A design as before in mm has no set_units in its script.
    let plain = Document::new(MockKernel::default());
    let exported = export_script(&plain, None).unwrap();
    assert!(
        !exported
            .script
            .iter()
            .any(|step| step["cmd"] == "set_units"),
        "{:?}",
        exported.script
    );
}

#[test]
fn a_new_design_starts_with_the_display_given() {
    let display = short_display();
    for preset in [
        DesignPreset::Hybrid,
        DesignPreset::Assembly,
        DesignPreset::Component,
    ] {
        let doc = Document::new_design_with(
            MockKernel::default(),
            LengthUnit::Millimetre,
            preset,
            &display,
        );
        // Its initial state: no undo step, not modified.
        assert_eq!(undo_depth(&doc), 0, "{preset:?}");
        assert!(!doc.is_modified(), "{preset:?}");
        let units = units(&doc);
        assert_eq!(units["sketch_length_decimals"], 2);
        assert_eq!(units["sketch_length_decimals_by_unit"]["in"], 4);
        assert_eq!(units["sketch_length_trim"], true);
        assert_eq!(units["sketch_angle_decimals"], 2);
        assert_eq!(units["sketch_angle_trim"], true);
        // A unit whose places are the default is left out.
        let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
        assert_eq!(file["sketch_length_decimals"], json!({"mm": 2}));
        // The same file as the projects' new_design writes.
        assert_eq!(
            doc.to_json(),
            mitcad_model::file::empty_design_with(LengthUnit::Millimetre, preset, &display)
        );
    }
    // In inches: the inches' places of the display.
    let doc = Document::new_design_with(
        MockKernel::default(),
        LengthUnit::Inch,
        DesignPreset::Hybrid,
        &display,
    );
    assert_eq!(units(&doc)["length"], "in");
    assert_eq!(units(&doc)["sketch_length_decimals"], 4);
    // The default display is a new design as before.
    assert_eq!(
        Document::new_design_with(
            MockKernel::default(),
            LengthUnit::Inch,
            DesignPreset::Hybrid,
            &SketchDisplay::default(),
        )
        .to_json(),
        Document::new_design_in(MockKernel::default(), LengthUnit::Inch).to_json()
    );
    // Units… changes it afterwards in the design alone.
    let mut doc = Document::new_design_with(
        MockKernel::default(),
        LengthUnit::Millimetre,
        DesignPreset::Hybrid,
        &display,
    );
    command(
        &mut doc,
        json!({"cmd": "set_units", "length": "mm", "sketch_length_decimals": {"mm": 3},
               "sketch_angle_trim": false}),
    );
    assert_eq!(units(&doc)["sketch_length_decimals"], 3);
    assert_eq!(units(&doc)["sketch_angle_trim"], false);
    assert_eq!(undo_depth(&doc), 1);
}
