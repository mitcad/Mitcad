// SPDX-License-Identifier: MIT
//! How a Bambu-family project's filaments are mapped to the printer's
//! extruders (mitcad#6656): `filament_map_mode` is one text of the whole
//! project, through the import, the saved design and the written 3MF, and
//! `filament_map` beside it a list of an entry per written filament slot.
//! The reported project has five filaments on a printer of two extruders.

use serde_json::{Map, Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::print_files::read_file;
use mitcad_model::print_profile::ProfileKind;
use mitcad_model::testing::MockKernel;

use super::print_files_tests::{command, design_of, export_to, project};

const MODE: &str = "filament_map_mode";
const FIVE: [usize; 5] = [0, 1, 2, 3, 4];

/// A project of five filaments on a printer of two extruders, written by
/// `application`, with each filament's extruder and the mode (None: the
/// project has none).
fn five_filaments(application: &str, map: [&str; 5], mode: Option<Value>) -> Vec<u8> {
    let mut settings = json!({
        "printer_settings_id": "Bench Duo 0.4 nozzle",
        "printable_area": ["0x0", "256x0", "256x256", "0x256"],
        "nozzle_diameter": ["0.4", "0.4"],
        "print_settings_id": "0.20mm Standard",
        "layer_height": "0.2",
        "filament_settings_id":
            ["Shop PLA", "Shop PETG", "Shop ABS", "Shop TPU", "Shop ASA"],
        "filament_type": ["PLA", "PETG", "ABS", "TPU", "ASA"],
        "filament_colour": ["#FF0000", "#00FF00", "#0000FF", "#FFFFFF", "#000000"],
        "filament_map": map,
    });
    if let Some(mode) = mode {
        settings[MODE] = mode;
    }
    project(
        application,
        vec![(
            "Metadata/project_settings.config",
            settings.to_string().into_bytes(),
        )],
        Vec::new(),
    )
}

/// The reporter's slicer.
const BAMBU: &str = "BambuStudio-02.09.02.65";

/// The written project's settings and the export's result.
fn exported(doc: &mut Document<MockKernel>, dialect: &str) -> (Value, Map<String, Value>) {
    let (result, data) = export_to(doc, "mapped.3mf", dialect);
    (result, project_settings(&data))
}

fn project_settings(data: &[u8]) -> Map<String, Value> {
    let package = mitcad_3mf::read_package(data).unwrap();
    serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap()
}

/// Whether an export's warning is about the mode.
fn warns(result: &Value) -> bool {
    result["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains(MODE))
}

/// Gives the materials of the design's components (`design_of` makes them
/// in order) each its own mode, as an older import copied the project's
/// and as a person sets it per material.
fn set_on_materials(doc: &mut Document<MockKernel>, modes: &[&str]) {
    for (i, mode) in modes.iter().enumerate() {
        let id = doc
            .component_material(ComponentUid(i as u32 + 1))
            .unwrap()
            .to_owned();
        command(
            doc,
            json!({"cmd": "edit_material", "id": id, "slicer": {"bambu_studio": {MODE: mode}}}),
        );
    }
}

/// The mode the design's process keeps for Bambu Studio, and its id.
fn process_mode(doc: &Document<MockKernel>) -> (String, Option<String>) {
    let process = doc
        .print_profiles()
        .iter()
        .find(|p| p.kind == ProfileKind::Process)
        .unwrap();
    let mode = process
        .slicer
        .get("bambu_studio")
        .and_then(|keys| keys.get(MODE))
        .cloned();
    (process.id.clone(), mode)
}

/// One and five slots, both modes: the mode is a text and the map a list
/// of an entry per slot; the import keeps the mode with the process and
/// no material has a copy, also in the saved design opened again.
#[test]
fn the_mode_is_one_text_for_one_and_five_slots() {
    for mode in ["Auto For Flush", "Manual"] {
        let data = five_filaments(BAMBU, ["1"; 5], Some(json!(mode)));
        for used in [&FIVE[..1], &FIVE[..]] {
            let mut doc = design_of("mapped-five.3mf", &data, used);
            assert_eq!(process_mode(&doc).1.as_deref(), Some(mode));
            for i in 0..used.len() {
                let id = doc.component_material(ComponentUid(i as u32 + 1)).unwrap();
                let keys = &doc.material(id).unwrap().slicer["bambu_studio"];
                assert!(!keys.contains_key(MODE), "{id}: {keys:?}");
                assert_eq!(keys["filament_map"], "1");
            }
            let (result, written) = exported(&mut doc, "bambu_studio");
            assert_eq!(written[MODE], Value::String(mode.to_owned()));
            assert_eq!(written["filament_map"], json!(vec!["1"; used.len()]));
            assert!(!warns(&result), "{result}");

            let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
            command(&mut opened, json!({"cmd": "recompute"}));
            assert_eq!(process_mode(&opened).1.as_deref(), Some(mode));
            let (_, written) = exported(&mut opened, "bambu_studio");
            assert_eq!(written[MODE], Value::String(mode.to_owned()));
            assert_eq!(written["filament_map"], json!(vec!["1"; used.len()]));
        }
    }
}

/// Some of the project's filaments in another order: the map follows the
/// slots, the mode stays one text.
#[test]
fn the_map_follows_the_slots_and_the_mode_does_not() {
    let map = ["1", "2", "1", "2", "2"];
    let data = five_filaments(BAMBU, map, Some(json!("Manual")));
    for used in [&[3, 0, 2][..], &[2, 4], &[4, 3, 2, 1, 0]] {
        let mut doc = design_of("mapped-subset.3mf", &data, used);
        let (_, written) = exported(&mut doc, "bambu_studio");
        let expected: Vec<&str> = used.iter().map(|&i| map[i]).collect();
        assert_eq!(written["filament_map"], json!(expected), "{used:?}");
        assert_eq!(written[MODE], Value::String("Manual".to_owned()));
    }
}

/// The other slicers of the family share the writer and the form.
#[test]
fn the_family_s_other_slicers_get_one_text_too() {
    for (application, dialect) in [
        ("OrcaSlicer-2.3.0", "orcaslicer"),
        ("QIDIStudio-02.00.00.00", "qidi_studio"),
    ] {
        let data = five_filaments(application, ["1"; 5], Some(json!("Manual")));
        let mut doc = design_of("mapped-sibling.3mf", &data, &FIVE);
        let (_, written) = exported(&mut doc, dialect);
        assert_eq!(written[MODE], Value::String("Manual".to_owned()));
        assert_eq!(written["filament_map"], json!(["1", "1", "1", "1", "1"]));
    }
}

/// A project without the mode: none is made up, and nothing is warned of.
/// Then the modes a design keeps in its materials, as an older import left
/// them: one they agree on is the project's text; different ones leave it
/// out with a warning, until the process says one, which wins.
#[test]
fn modes_kept_by_the_materials_give_the_project_one_text() {
    let data = five_filaments(BAMBU, ["1"; 5], None);
    let mut doc = design_of("mapped-old.3mf", &data, &FIVE);
    let (result, written) = exported(&mut doc, "bambu_studio");
    assert!(!written.contains_key(MODE), "{written:?}");
    assert!(!warns(&result), "{result}");
    assert_eq!(written["filament_map"], json!(["1", "1", "1", "1", "1"]));

    // Only some of the materials keep one: the others have no say.
    set_on_materials(&mut doc, &["Manual", "Manual"]);
    let (result, written) = exported(&mut doc, "bambu_studio");
    assert_eq!(written[MODE], Value::String("Manual".to_owned()));
    assert!(!warns(&result), "{result}");

    for mode in ["Auto For Flush", "Manual"] {
        set_on_materials(&mut doc, &[mode; 5]);
        let (result, written) = exported(&mut doc, "bambu_studio");
        assert_eq!(written[MODE], Value::String(mode.to_owned()));
        assert_eq!(written["filament_map"], json!(["1", "1", "1", "1", "1"]));
        assert!(!warns(&result), "{result}");
    }

    set_on_materials(&mut doc, &["Auto For Flush"]);
    let (result, written) = exported(&mut doc, "bambu_studio");
    assert!(!written.contains_key(MODE), "{written:?}");
    assert!(warns(&result), "{result}");
    assert_eq!(written["filament_map"], json!(["1", "1", "1", "1", "1"]));

    // The project's own choice over the materials' old copies, sent as
    // Send to Slicer sends the bodies.
    let (process, none) = process_mode(&doc);
    assert_eq!(none, None);
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": process,
               "slicer": {"bambu_studio": {MODE: "Manual"}}}),
    );
    let dir = mitcad_model::testing::unique_temp_dir("print-map-mode");
    let path = dir.join("sent.3mf").to_str().unwrap().to_owned();
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": path, "format": "3mf", "refinement": "medium",
               "on_bed": true, "dialect": "bambu_studio"}),
    );
    let written = project_settings(&std::fs::read(&path).unwrap());
    assert_eq!(written[MODE], Value::String("Manual".to_owned()));
    assert!(!warns(&result), "{result}");
}

/// A project an older export wrote, with an entry per filament: one mode
/// throughout is read as the project's text; different ones are left out,
/// which the import's report says.
#[test]
fn a_project_written_with_a_mode_per_filament_is_read_as_one() {
    let data = five_filaments(BAMBU, ["1"; 5], Some(json!(vec!["Auto For Flush"; 5])));
    let mut doc = design_of("mapped-listed.3mf", &data, &FIVE);
    assert_eq!(process_mode(&doc).1.as_deref(), Some("Auto For Flush"));
    let (_, written) = exported(&mut doc, "bambu_studio");
    assert_eq!(written[MODE], Value::String("Auto For Flush".to_owned()));

    let mixed = json!(["Manual", "Manual", "Auto For Flush", "Manual", "Manual"]);
    let data = five_filaments(BAMBU, ["1"; 5], Some(mixed));
    let read = read_file("mapped-mixed.3mf", &data, None).unwrap();
    assert!(!read.report.kept.contains(MODE));
    assert!(
        read.report
            .left_out
            .iter()
            .any(|t| t.contains("mapped to the extruders")),
        "{:?}",
        read.report.left_out
    );
    let mut doc = design_of("mapped-mixed.3mf", &data, &FIVE);
    let (_, written) = exported(&mut doc, "bambu_studio");
    assert!(!written.contains_key(MODE), "{written:?}");
}
