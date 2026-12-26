// SPDX-License-Identifier: MIT
//! A Bambu-family project as its loader reads it (mitcad#2008), with a
//! synthetic slicer data folder the tests write (never a real slicer's
//! presets): a preset's metadata in the project's own form (a filament
//! preset's `filament_id` as the project's `filament_ids`, none of a
//! preset's bookkeeping, every value a text or a list of texts), templates
//! a preset includes resolved and those not found reported, and a printer
//! of two extruders with nozzle variants whose lists keep their shape, with
//! two materials whose values per nozzle variant give one entry per slot.
//! The checks are of the file the receiver gets; what the slicer then makes
//! of it is a manual check of the receiver.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::print_files_tests::{command, export_to, small_block};
use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::print_files::{STALE_PRESET, read_file};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;

fn write(path: &Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

/// A preset's bookkeeping, which the family's loader reads as one text of a
/// preset and a project never holds.
const PRESET_ONLY: &[&str] = &[
    "name",
    "version",
    "from",
    "type",
    "instantiation",
    "setting_id",
    "base_id",
    "user_id",
    "updated_time",
    "is_custom_defined",
    "url",
    "description",
    "renamed_from",
    "inherits",
    "include",
    "filament_id",
];

/// A synthetic Bambu Studio data folder: a vendor Acme with a printer of
/// two extruders (two nozzle variants each) that includes its machine
/// G-code templates, and two filaments with values per nozzle variant that
/// include a template of their own. `filament_template`: whether the
/// filaments' template is there.
fn slicer_folder(name: &str, filament_template: bool) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_path(&format!("project-form-{name}"));
    let slicer = dir.join("BambuStudio");
    let machine = slicer.join("system/Acme/machine");
    let filament = slicer.join("system/Acme/filament");
    write(
        &machine.join("acme_common.json"),
        &json!({"type": "machine", "name": "acme_common", "instantiation": "false",
                "nozzle_diameter": ["0.4"], "printable_height": "250",
                "machine_start_gcode": "G28 ; generic start",
                "machine_end_gcode": "M84 ; generic end"}),
    );
    write(
        &machine.join("Acme Duo template start.json"),
        &json!({"name": "Acme Duo template start", "instantiation": "false",
                "machine_start_gcode": ";===== machine: Acme Duo\nG28"}),
    );
    write(
        &machine.join("Acme Duo template end.json"),
        &json!({"name": "Acme Duo template end", "instantiation": "false",
                "machine_end_gcode": ";===== Acme Duo end\nM84"}),
    );
    write(
        &machine.join("Acme Duo 0.4 nozzle.json"),
        &json!({"type": "machine", "name": "Acme Duo 0.4 nozzle", "inherits": "acme_common",
                "setting_id": "AM01", "from": "system", "instantiation": "true",
                "include": ["Acme Duo template start", "Acme Duo template end"],
                "printable_area": ["0x0", "300x0", "300x250", "0x250"],
                "nozzle_diameter": ["0.4", "0.6"],
                "extruder_type": ["Direct Drive", "Direct Drive"],
                "default_nozzle_volume_type": ["Standard", "Standard"],
                "extruder_printable_area": ["0x0,280x0,280x250,0x250",
                                            "20x0,300x0,300x250,20x250"],
                "printer_extruder_id": ["1", "1", "2", "2"],
                "printer_extruder_variant": ["Direct Drive Standard", "Direct Drive High Flow",
                                             "Direct Drive Standard", "Direct Drive High Flow"],
                "nozzle_volume": ["100", "110", "120", "130"],
                "retraction_length": ["0.8", "1.0", "0.8", "1.0"]}),
    );
    if filament_template {
        write(
            &filament.join("acme_filament_template.json"),
            &json!({"name": "acme_filament_template", "instantiation": "false",
                    "type": "filament", "filament_acme_template_value": ["t1"]}),
        );
    }
    write(
        &filament.join("Acme PLA.json"),
        &json!({"type": "filament", "name": "Acme PLA", "from": "system",
                "filament_id": "GFX01", "setting_id": "GFSX01",
                "description": "A synthetic filament", "instantiation": "true",
                "include": ["acme_filament_template"],
                "compatible_printers": ["Acme Duo 0.4 nozzle"],
                "filament_type": ["PLA"],
                "filament_extruder_variant": ["Direct Drive Standard", "Direct Drive High Flow"],
                "filament_acme_variant_value": ["0", "5"],
                "filament_acme_note": ["only the PLA keeps it"]}),
    );
    write(
        &filament.join("Acme PETG.json"),
        &json!({"type": "filament", "name": "Acme PETG", "from": "system",
                "filament_id": "GFX02", "setting_id": "GFSX02", "instantiation": "true",
                "include": ["acme_filament_template"],
                "filament_type": ["PETG"],
                "filament_extruder_variant": ["Direct Drive High Flow", "Direct Drive Standard"],
                "filament_acme_variant_value": ["7", "9"]}),
    );
    slicer
}

/// The design: the folder's printer and filaments imported, the printer
/// chosen, a body of each filament in a component of its own; and the
/// import's answer.
fn design_of_presets(slicer: &Path) -> (Document<MockKernel>, Value) {
    let presets: Vec<Value> = [
        "machine/Acme Duo 0.4 nozzle.json",
        "filament/Acme PLA.json",
        "filament/Acme PETG.json",
    ]
    .iter()
    .map(|p| json!({"path": slicer.join("system/Acme").join(p), "same_name": "copy"}))
    .collect();
    let mut doc = Document::new(MockKernel::default());
    let imported = command(
        &mut doc,
        json!({"cmd": "import_slicer_presets", "dialect": "bambu_studio", "folder": slicer,
               "into": "design", "presets": presets}),
    );
    let printer = imported["printers"][0]["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
               "value": printer}),
    );
    let materials: Vec<String> = imported["materials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(materials.len(), 2, "{imported}");
    bodies_of(&mut doc, &materials);
    (doc, imported)
}

/// A body of each material, each in a component of its own.
fn bodies_of(doc: &mut Document<MockKernel>, materials: &[String]) {
    for (i, material) in materials.iter().enumerate() {
        let name = format!("Slot {}", i + 1);
        doc.create_component(
            Some(name.as_str()),
            Transform::translation([20.0 * i as f64, 0.0, 0.0]),
            true,
        )
        .unwrap();
        small_block(doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        command(
            doc,
            json!({"cmd": "set_component_material", "component": name, "material": material}),
        );
    }
}

/// The project settings of an exported 3MF.
fn project_settings(data: &[u8]) -> Map<String, Value> {
    let package = mitcad_3mf::read_package(data).unwrap();
    serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap()
}

fn warnings_of(result: &Value) -> Vec<String> {
    strings(&result["warnings"])
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("no list: {value}"))
        .iter()
        .map(|w| w.as_str().unwrap().to_owned())
        .collect()
}

/// The warnings as the application shows them (mitcad#4397): each plain
/// message (`warning_messages`) with the keys it is about (`warning_keys`,
/// the same length), none at all when the export gives no keyed warning.
fn shown_warnings(result: &Value) -> Vec<(String, Vec<String>)> {
    let messages = strings(&result["warning_messages"]);
    let keys: Vec<Vec<String>> = result["warning_keys"]
        .as_array()
        .unwrap_or_else(|| panic!("no warning_keys: {result}"))
        .iter()
        .map(strings)
        .collect();
    assert_eq!(messages.len(), keys.len(), "{result}");
    assert_eq!(messages.len(), warnings_of(result).len(), "{result}");
    messages.into_iter().zip(keys).collect()
}

/// Every value of a project is a text or a list of texts, and no preset's
/// bookkeeping is among its keys: what the family's loader reads.
fn assert_loader_types(settings: &Map<String, Value>) {
    for key in PRESET_ONLY {
        assert!(!settings.contains_key(*key), "{key}: {:?}", settings[*key]);
    }
    for (key, value) in settings {
        let ok = match value {
            Value::String(_) => true,
            Value::Array(items) => items.iter().all(Value::is_string),
            _ => false,
        };
        assert!(ok, "{key}: {value}");
    }
}

#[test]
fn installed_presets_reach_the_project_in_its_own_form() {
    let slicer = slicer_folder("whole", true);
    let (mut doc, imported) = design_of_presets(&slicer);
    assert_eq!(imported["report"]["problems"], json!([]), "{imported}");
    let left_out = imported["report"]["left_out"].to_string();
    assert!(!left_out.contains("template"), "{left_out}");

    // Twice: an export changes nothing it writes the next time.
    for file in ["bambu.3mf", "bambu-again.3mf"] {
        let (result, data) = export_to(&mut doc, file, "bambu_studio");
        let settings = project_settings(&data);
        assert_loader_types(&settings);
        // The filaments' ids as the project's list, an entry each.
        assert_eq!(
            settings["filament_ids"],
            json!(["GFX01", "GFX02"]),
            "{file}"
        );
        // The printers a filament preset is for are not a slot's setting.
        assert!(!settings.contains_key("compatible_printers"), "{file}");
        // The printer's templates, not its base's.
        assert_eq!(
            settings["machine_start_gcode"],
            ";===== machine: Acme Duo\nG28"
        );
        assert_eq!(settings["machine_end_gcode"], ";===== Acme Duo end\nM84");
        // The filaments' template, for both slots.
        assert_eq!(
            settings["filament_acme_template_value"],
            json!(["t1", "t1"])
        );
        // Two extruders, two nozzle variants each, as the printer has them.
        assert_eq!(settings["nozzle_diameter"], json!(["0.4", "0.6"]));
        assert_eq!(
            settings["extruder_type"],
            json!(["Direct Drive", "Direct Drive"])
        );
        assert_eq!(
            settings["nozzle_volume_type"],
            json!(["Standard", "Standard"])
        );
        assert_eq!(settings["printer_extruder_id"], json!(["1", "1", "2", "2"]));
        assert_eq!(
            settings["nozzle_volume"],
            json!(["100", "110", "120", "130"])
        );
        assert_eq!(
            settings["retraction_length"],
            json!(["0.8", "1.0", "0.8", "1.0"])
        );
        // Each slot's value of the printer's nozzle variant.
        assert_eq!(
            settings["filament_extruder_variant"],
            json!(["Direct Drive Standard", "Direct Drive Standard"])
        );
        assert_eq!(settings["filament_acme_variant_value"], json!(["0", "9"]));
        // Two materials, two slots.
        assert_eq!(settings["filament_type"], json!(["PLA", "PETG"]));
        assert_eq!(result["filaments"], json!([1, 2]));
        let warnings = warnings_of(&result);
        let said = |part: &str| warnings.iter().any(|w| w.contains(part));
        // A key only one slot's material keeps: left to the slicer, said.
        assert!(!settings.contains_key("filament_acme_note"));
        assert!(said("filament_acme_note"), "{warnings:?}");
        // The values per nozzle variant reduced to one per slot: said.
        assert!(said("filament_acme_variant_value"), "{warnings:?}");
        assert!(said("Direct Drive Standard"), "{warnings:?}");
        // The printer's structure is whole: no warning of it.
        assert!(!said("different lengths"), "{warnings:?}");
        assert!(!said("does not have"), "{warnings:?}");
        // Imported after the templates were read (mitcad#4397): no
        // stale-preset warning; the keys as data, none in the messages.
        assert!(!said("imported before"), "{warnings:?}");
        let shown = shown_warnings(&result);
        assert!(
            shown
                .iter()
                .any(|(message, keys)| keys == &["filament_acme_note".to_owned()]
                    && message.starts_with("kept by the materials of only some filament slots")),
            "{shown:?}"
        );
        assert!(
            shown
                .iter()
                .all(|(message, _)| !message.contains("filament_acme")),
            "{shown:?}"
        );
    }

    // Read back: the printer keeps its lists, the filaments their ids.
    let (_, data) = export_to(&mut doc, "back.3mf", "bambu_studio");
    let back = read_file("back.3mf", &data, None).unwrap();
    let raw = &back.printers[0].raw["bambu_studio"];
    assert_eq!(raw["nozzle_diameter"], json!(["0.4", "0.6"]));
    assert_eq!(raw["printer_extruder_id"], json!(["1", "1", "2", "2"]));
    let ids: Vec<&str> = back
        .materials
        .iter()
        .map(|(m, _)| m.slicer["bambu_studio"]["filament_ids"].as_str())
        .collect();
    assert_eq!(ids, ["GFX01", "GFX02"]);

    // A nozzle diameter changed in MitCad is written for every extruder,
    // and said.
    let printer = imported["printers"][0]["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": printer,
               "values": {"nozzle_diameter": 0.6}}),
    );
    let (result, data) = export_to(&mut doc, "changed.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_eq!(settings["nozzle_diameter"], json!(["0.6", "0.6"]));
    assert!(
        warnings_of(&result)
            .iter()
            .any(|w| w.contains("nozzle_diameter") && w.contains("every one")),
        "{result}"
    );
}

/// mitcad#2008: templates a preset includes that are not there are
/// reported: the import is not complete, and says so.
#[test]
fn templates_not_found_are_reported() {
    let slicer = slicer_folder("missing", false);
    let (mut doc, imported) = design_of_presets(&slicer);
    let left_out: Vec<&str> = imported["report"]["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    assert!(
        left_out
            .iter()
            .any(|l| l.contains("templates acme_filament_template")),
        "{left_out:?}"
    );
    // The project names no template.
    let (_, data) = export_to(&mut doc, "missing.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_loader_types(&settings);
    assert!(!settings.contains_key("filament_acme_template_value"));
}

/// mitcad#2008: a design imported before keeps a preset's `filament_id`,
/// its bookkeeping and the printer's `include`, and its printer one nozzle
/// diameter beside lists of two extruders: the project gets the ids as
/// `filament_ids`, none of the bookkeeping, a diameter for each extruder,
/// and warnings that say so; lists of the printer that disagree are
/// warnings, never a silent fix.
#[test]
fn a_design_imported_before_writes_a_project_the_loader_reads() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "printer", "id": "duo", "name": "Duo",
             "choose": true,
             "values": {"nozzle_diameter": 0.4,
                        "printer_settings_id": {"bambu_studio": "Acme Duo 0.4 nozzle"}},
             "slicer": {"bambu_studio": {
                 "extruder_type": "[\"Direct Drive\",\"Direct Drive\"]",
                 "include": "[\"Acme Duo template start\"]",
                 "printer_extruder_id": "[\"1\",\"3\"]",
                 "printer_extruder_variant": "[\"Direct Drive Standard\"]"}}},
            {"cmd": "create_material", "id": "old-pla", "name": "Old PLA",
             "filament": {"filament_type": "PLA"},
             "slicer": {"bambu_studio": {"filament_id": "GFA00", "setting_id": "GFSA00",
                                         "description": "kept before"}}},
            {"cmd": "create_material", "id": "old-petg", "name": "Old PETG",
             "filament": {"filament_type": "PETG"},
             "slicer": {"bambu_studio": {"filament_id": "GFG00"}}},
        ]),
    );
    bodies_of(&mut doc, &["old-pla".to_owned(), "old-petg".to_owned()]);
    let (result, data) = export_to(&mut doc, "before.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_loader_types(&settings);
    assert_eq!(settings["filament_ids"], json!(["GFA00", "GFG00"]));
    assert_eq!(settings["nozzle_diameter"], json!(["0.4", "0.4"]));
    let warnings = warnings_of(&result);
    let said = |parts: &[&str]| {
        warnings
            .iter()
            .any(|w| parts.iter().all(|part| w.contains(part)))
    };
    assert!(said(&["nozzle_diameter", "2 extruders"]), "{warnings:?}");
    // The preset's include says that it is stale (mitcad#4397).
    assert!(warnings.iter().any(|w| w == STALE_PRESET), "{warnings:?}");
    assert!(
        said(&["per nozzle variant", "different lengths"]),
        "{warnings:?}"
    );
    assert!(
        said(&["printer_extruder_id", "does not have"]),
        "{warnings:?}"
    );
}

/// mitcad#4397: a Bambu Studio send of a design whose print settings were
/// imported before their templates were read (a stored printer preset
/// with `include` and bookkeeping, a material with `filament_dev_ams_*`
/// keys the other slot's material does not keep): the warnings give their
/// keys as data (`warning_keys`), none in the plain messages
/// (`warning_messages`), and the stale-preset warning in plain words with
/// its next step; the agents' `warnings` still name the keys. What is
/// written is as before: none of the bookkeeping, every value of a type
/// the loader reads.
#[test]
fn send_warnings_give_their_keys_as_data() {
    let ams = [
        "filament_dev_ams_drying_ams_limitations",
        "filament_dev_ams_drying_heat_distortion_temperature",
        "filament_dev_ams_drying_temperature",
    ];
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "printer", "id": "duo", "name": "Duo",
             "choose": true,
             "values": {"nozzle_diameter": 0.4,
                        "printer_settings_id": {"bambu_studio": "Acme Duo 0.4 nozzle"}},
             "slicer": {"bambu_studio": {
                 "extruder_type": "[\"Direct Drive\",\"Direct Drive\"]",
                 "include": "[\"Acme Duo template start\"]",
                 "description": "kept before",
                 "setting_id": "GM00"}}},
            {"cmd": "create_material", "id": "ams-pla", "name": "AMS PLA",
             "filament": {"filament_type": "PLA"},
             "slicer": {"bambu_studio": {"filament_id": "GFA00", "setting_id": "GFSA00",
                 ams[0]: "[\"1\"]", ams[1]: "[\"45\"]", ams[2]: "[\"55\"]"}}},
            {"cmd": "create_material", "id": "plain-petg", "name": "Plain PETG",
             "filament": {"filament_type": "PETG"},
             "slicer": {"bambu_studio": {"filament_id": "GFG00"}}},
        ]),
    );
    bodies_of(&mut doc, &["ams-pla".to_owned(), "plain-petg".to_owned()]);
    let (result, data) = export_to(&mut doc, "stale.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_loader_types(&settings);
    for key in ams {
        assert!(!settings.contains_key(key), "{key}");
    }

    // For agents: the keys named.
    let warnings = warnings_of(&result);
    assert!(
        warnings
            .iter()
            .any(|w| ams.iter().all(|key| w.contains(key))),
        "{warnings:?}"
    );

    // As shown: each message without keys, its keys beside it.
    let shown = shown_warnings(&result);
    let keys_of = |start: &str| {
        shown
            .iter()
            .find(|(message, _)| message.starts_with(start))
            .map(|(_, keys)| keys.clone())
            .unwrap_or_else(|| panic!("no warning {start}: {shown:?}"))
    };
    assert_eq!(
        keys_of("kept by the materials of only some filament slots"),
        ams.map(str::to_owned).to_vec()
    );
    assert_eq!(
        keys_of("the printer has 2 extruders and the design one nozzle diameter"),
        ["nozzle_diameter".to_owned()]
    );
    // The stale preset: plain words with the next step, about no key.
    assert_eq!(keys_of(STALE_PRESET), Vec::<String>::new());
    assert!(STALE_PRESET.contains("Import from Slicer…"));
    for (message, _) in &shown {
        for raw in ams
            .iter()
            .chain(&["include", "description", "setting_id", "nozzle_diameter"])
        {
            assert!(!message.contains(raw), "{raw} in {message}");
        }
    }
}

/// mitcad#5785: a print project of a printer of two extruders with two
/// nozzle variants each, whose process keeps its values per variant: the
/// project names a bed surface every filament prints on (the slicer's
/// own default is the cool plate, on which the PETG keeps 0 and does not
/// print, and the slicer refused to slice), numbers its filaments
/// (`filament_self_index`) and writes the process's values for every
/// nozzle variant. The bed surface the printer sets is written as the
/// slicer names it, is no preset's setting, and comes back on import; a
/// surface a filament does not print on is a warning with its keys.
#[test]
fn a_two_extruder_project_names_its_bed_surface_filaments_and_variants() {
    let variants = "[\"Direct Drive Standard\",\"Direct Drive High Flow\",\
                    \"Direct Drive Standard\",\"Direct Drive High Flow\"]";
    let ids = "[\"1\",\"1\",\"2\",\"2\"]";
    // Each surface's temperature (others and first layer) of a material.
    let plates = |cool: u32, engineering: u32, high: u32, textured: u32, adhesive: u32| {
        json!({"cool_plate_temp": cool, "cool_plate_temp_initial_layer": cool,
               "eng_plate_temp": engineering, "eng_plate_temp_initial_layer": engineering,
               "hot_plate_temp": high, "hot_plate_temp_initial_layer": high,
               "textured_plate_temp": textured, "textured_plate_temp_initial_layer": textured,
               "adhesive_cool_plate_temp": adhesive,
               "adhesive_cool_plate_temp_initial_layer": adhesive})
    };
    let mut petg = plates(0, 70, 70, 70, 60);
    petg["filament_type"] = json!("PETG");
    let mut pla = plates(35, 55, 55, 55, 50);
    pla["filament_type"] = json!("PLA");
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "printer", "id": "duo", "name": "Duo",
             "choose": true,
             "values": {"nozzle_diameter": 0.4,
                        "printer_settings_id": {"bambu_studio": "Acme Duo 0.4 nozzle"}},
             "slicer": {"bambu_studio": {
                 "extruder_type": "[\"Direct Drive\",\"Direct Drive\"]",
                 "default_nozzle_volume_type": "[\"Standard\",\"Standard\"]",
                 "printer_extruder_id": ids,
                 "printer_extruder_variant": variants}}},
            {"cmd": "create_print_profile", "kind": "process", "id": "duo-standard",
             "name": "Duo Standard", "choose": true,
             "values": {"layer_height": 0.2, "perimeter_speed": 300, "travel_speed": 500},
             "slicer": {"bambu_studio": {
                 "print_extruder_id": ids,
                 "print_extruder_variant": variants}}},
            {"cmd": "create_material", "id": "duo-petg", "name": "Duo PETG", "filament": petg},
            {"cmd": "create_material", "id": "duo-pla", "name": "Duo PLA", "filament": pla},
        ]),
    );
    bodies_of(&mut doc, &["duo-petg".to_owned(), "duo-pla".to_owned()]);

    // No bed surface set: the first that both filaments print on.
    let (result, data) = export_to(&mut doc, "duo.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_loader_types(&settings);
    assert_eq!(settings["curr_bed_type"], "Textured PEI Plate", "{result}");
    assert_eq!(settings["textured_plate_temp"], json!(["70", "55"]));
    assert_eq!(settings["cool_plate_temp"], json!(["0", "35"]));
    // The filaments numbered, an entry each in the lists across them.
    assert_eq!(settings["filament_self_index"], json!(["1", "2"]));
    assert_eq!(settings["filament_type"], json!(["PETG", "PLA"]));
    assert_eq!(settings["filament_colour"].as_array().unwrap().len(), 2);
    // The process's values for each of its four nozzle variants.
    assert_eq!(settings["print_extruder_id"], json!(["1", "1", "2", "2"]));
    assert_eq!(
        settings["inner_wall_speed"],
        json!(["300", "300", "300", "300"])
    );
    assert_eq!(
        settings["travel_speed"],
        json!(["500", "500", "500", "500"])
    );
    // The purge multiplier stays a list per extruder.
    assert_eq!(settings["flush_multiplier"], json!(["1", "1"]));
    // The bed surface is no preset's setting.
    let listed = |settings: &Map<String, Value>| {
        settings["different_settings_to_system"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e.as_str().unwrap().split(';').any(|k| k == "curr_bed_type"))
    };
    assert!(!listed(&settings));
    let warnings = warnings_of(&result);
    assert!(
        warnings
            .iter()
            .all(|w| !w.contains("bed surface") && !w.contains("per nozzle variant")),
        "{warnings:?}"
    );

    // The printer's own bed surface: as the slicer names it, and back.
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "duo",
               "values": {"bed_type": "adhesive_cool"}}),
    );
    let (result, data) = export_to(&mut doc, "duo-adhesive.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_eq!(settings["curr_bed_type"], "Supertack Plate", "{result}");
    assert!(!listed(&settings));
    let model = String::from_utf8(
        mitcad_3mf::read_package(&data)
            .unwrap()
            .file("Metadata/model_settings.config")
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!model.contains("curr_bed_type"), "{model}");
    let back = read_file("duo-adhesive.3mf", &data, None).unwrap();
    assert_eq!(back.printers[0].values["bed_type"], json!("adhesive_cool"));
    // OrcaSlicer names it the same; QIDI Studio has no such surface: said,
    // and the slicer keeps its own.
    let (_, data) = export_to(&mut doc, "duo-adhesive-orca.3mf", "orcaslicer");
    assert_eq!(project_settings(&data)["curr_bed_type"], "Supertack Plate");
    let (result, data) = export_to(&mut doc, "duo-adhesive-qidi.3mf", "qidi_studio");
    assert!(!project_settings(&data).contains_key("curr_bed_type"));
    assert!(
        warnings_of(&result).iter().any(|w| w.contains("bed_type")),
        "{result}"
    );

    // A surface the PETG does not print on: a warning with its keys.
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "duo", "values": {"bed_type": "cool"}}),
    );
    let (result, data) = export_to(&mut doc, "duo-cool.3mf", "bambu_studio");
    assert_eq!(project_settings(&data)["curr_bed_type"], "Cool Plate");
    let shown = shown_warnings(&result);
    let cool = shown
        .iter()
        .find(|(message, _)| message.starts_with("a filament has no bed temperature"))
        .unwrap_or_else(|| panic!("no bed surface warning: {shown:?}"));
    assert_eq!(
        cool.1,
        ["cool_plate_temp", "cool_plate_temp_initial_layer"].map(str::to_owned)
    );
    assert!(!cool.0.contains("cool_plate_temp"), "{}", cool.0);
}

/// mitcad#5785, the nozzle: a printer of two extruders imported from a
/// preset that did not have `nozzle_type` keeps none. Bambu Studio up to
/// 02.08.03 reads the key, and without it takes an undefined nozzle of
/// hardness 0, softer than the PETG needs (`required_nozzle_HRC` 3); from
/// 02.08.04.57 on the loader drops it as obsolete and the presets do not
/// have it (mitcad#6448). With the slicer's own preset of the printer
/// installed (a synthetic data folder), the Bambu Studio project gets the
/// preset's `nozzle_type` as it is (an entry per nozzle variant), not
/// listed as the design's own; the bed surface every filament prints on
/// and the filaments' numbers are written beside it. Without the preset: a
/// warning with the key, in words. The preset found without the key (a
/// newer slicer's): no key and no warning. A printer that keeps its own
/// nozzle type keeps it, and another slicer's project gets nothing from
/// Bambu Studio's preset.
#[test]
fn a_two_extruder_project_gets_its_nozzle_type_from_the_slicers_preset() {
    use mitcad_model::print_files::installed::SlicerFolder;
    use mitcad_model::print_keys::Dialect;

    let variants = "[\"Direct Drive Standard\",\"Direct Drive High Flow\",\
                    \"Direct Drive Standard\",\"Direct Drive High Flow\"]";
    let ids = "[\"1\",\"1\",\"2\",\"2\"]";
    let preset_nozzles = json!([
        "hardened_steel",
        "hardened_steel",
        "hardened_steel",
        "hardened_steel"
    ]);
    let folder = mitcad_model::testing::unique_temp_dir("nozzle-preset").join("BambuStudio");
    let machine = folder.join("system").join("Acme").join("machine");
    write(
        &machine.join("fdm_acme_common.json"),
        &json!({"type": "machine", "name": "fdm_acme_common", "instantiation": "false",
                "nozzle_diameter": ["0.4", "0.4"], "printer_model": "Acme Duo",
                "nozzle_type": preset_nozzles}),
    );
    write(
        &machine.join("Acme Duo 0.4 nozzle.json"),
        &json!({"type": "machine", "name": "Acme Duo 0.4 nozzle",
                "inherits": "fdm_acme_common", "printer_extruder_id": ["1", "1", "2", "2"]}),
    );
    let installed = vec![SlicerFolder {
        dialect: Dialect::BambuStudio,
        folder: folder.clone(),
        flatpak: false,
    }];
    // A newer slicer's preset of the same printer: no `nozzle_type`
    // (mitcad#6448, as Bambu Studio 02.08.04.57 on ships it).
    let newer = mitcad_model::testing::unique_temp_dir("nozzle-preset-newer").join("BambuStudio");
    let newer_machine = newer.join("system").join("Acme").join("machine");
    write(
        &newer_machine.join("fdm_acme_common.json"),
        &json!({"type": "machine", "name": "fdm_acme_common", "instantiation": "false",
                "nozzle_diameter": ["0.4", "0.4"], "printer_model": "Acme Duo"}),
    );
    write(
        &newer_machine.join("Acme Duo 0.4 nozzle.json"),
        &json!({"type": "machine", "name": "Acme Duo 0.4 nozzle",
                "inherits": "fdm_acme_common", "printer_extruder_id": ["1", "1", "2", "2"]}),
    );
    let installed_newer = vec![SlicerFolder {
        dialect: Dialect::BambuStudio,
        folder: newer.clone(),
        flatpak: false,
    }];
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "printer", "id": "duo", "name": "Duo",
             "choose": true,
             "values": {"nozzle_diameter": 0.4,
                        "printer_settings_id": {"bambu_studio": "Acme Duo 0.4 nozzle"}},
             "slicer": {"bambu_studio": {
                 "extruder_type": "[\"Direct Drive\",\"Direct Drive\"]",
                 "default_nozzle_volume_type": "[\"Standard\",\"Standard\"]",
                 "printer_extruder_id": ids,
                 "printer_extruder_variant": variants}}},
            {"cmd": "create_print_profile", "kind": "process", "id": "duo-standard",
             "name": "Duo Standard", "choose": true,
             "values": {"layer_height": 0.2},
             "slicer": {"bambu_studio": {
                 "print_extruder_id": ids,
                 "print_extruder_variant": variants}}},
            {"cmd": "create_material", "id": "duo-petg", "name": "Duo PETG",
             "filament": {"filament_type": "PETG",
                          "cool_plate_temp": 0, "cool_plate_temp_initial_layer": 0,
                          "textured_plate_temp": 70,
                          "textured_plate_temp_initial_layer": 70},
             "slicer": {"bambu_studio": {"required_nozzle_HRC": "3"}}},
            {"cmd": "create_material", "id": "duo-petg-black", "name": "Duo PETG black",
             "filament": {"filament_type": "PETG",
                          "cool_plate_temp": 0, "cool_plate_temp_initial_layer": 0,
                          "textured_plate_temp": 70,
                          "textured_plate_temp_initial_layer": 70},
             "slicer": {"bambu_studio": {"required_nozzle_HRC": "3"}}},
        ]),
    );
    bodies_of(
        &mut doc,
        &["duo-petg".to_owned(), "duo-petg-black".to_owned()],
    );
    let listed = |settings: &Map<String, Value>, key: &str| {
        settings["different_settings_to_system"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e.as_str().unwrap().split(';').any(|k| k == key))
    };
    let nozzle_warning = |result: &Value| {
        shown_warnings(result)
            .into_iter()
            .find(|(_, keys)| keys.iter().any(|k| k == "nozzle_type"))
    };

    // The slicer's preset installed: its nozzle type, as it gives it.
    doc.set_slicer_folders(Some(installed.clone()));
    let (result, data) = export_to(&mut doc, "nozzle-preset.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_loader_types(&settings);
    // The printer: the slicer's preset by name, its two extruders.
    assert_eq!(settings["printer_settings_id"], "Acme Duo 0.4 nozzle");
    assert_eq!(settings["printer_extruder_id"], json!(["1", "1", "2", "2"]));
    // The nozzle rows: the preset's nozzle type, an entry per nozzle
    // variant as the printer's and the process's variants have.
    assert_eq!(settings["nozzle_type"], preset_nozzles, "{result}");
    assert!(!listed(&settings, "nozzle_type"));
    let rows = |key: &str| settings[key].as_array().map_or(0, Vec::len);
    assert_eq!(rows("printer_extruder_variant"), rows("nozzle_type"));
    assert_eq!(rows("print_extruder_variant"), rows("nozzle_type"));
    assert_eq!(settings["print_extruder_id"], json!(["1", "1", "2", "2"]));
    // The plate: a surface both filaments print on.
    assert_eq!(settings["curr_bed_type"], "Textured PEI Plate");
    assert!(!listed(&settings, "curr_bed_type"));
    // The filaments: numbered, an entry each, the hardness they need.
    assert_eq!(settings["filament_self_index"], json!(["1", "2"]));
    assert_eq!(settings["filament_colour"].as_array().unwrap().len(), 2);
    assert_eq!(settings["required_nozzle_HRC"], json!(["3", "3"]));
    assert!(nozzle_warning(&result).is_none(), "{result}");

    // No preset found: no nozzle type, and a warning in words.
    doc.set_slicer_folders(Some(Vec::new()));
    let (result, data) = export_to(&mut doc, "nozzle-none.3mf", "bambu_studio");
    assert!(!project_settings(&data).contains_key("nozzle_type"));
    let (message, keys) =
        nozzle_warning(&result).unwrap_or_else(|| panic!("no nozzle warning: {result}"));
    assert_eq!(keys, ["nozzle_type"]);
    assert!(message.contains("nozzle type"), "{message}");
    assert!(!message.contains("nozzle_type"), "{message}");

    // The preset found without `nozzle_type` (a slicer that no longer
    // reads it, mitcad#6448): no key written and no warning, though the
    // PETG needs a harder nozzle.
    doc.set_slicer_folders(Some(installed_newer));
    let (result, data) = export_to(&mut doc, "nozzle-newer.3mf", "bambu_studio");
    let settings = project_settings(&data);
    assert_eq!(settings["printer_settings_id"], "Acme Duo 0.4 nozzle");
    assert_eq!(settings["required_nozzle_HRC"], json!(["3", "3"]));
    assert!(!settings.contains_key("nozzle_type"), "{result}");
    assert!(nozzle_warning(&result).is_none(), "{result}");

    // The printer's own nozzle type stays its own, the preset installed.
    doc.set_slicer_folders(Some(installed));
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "duo",
               "slicer": {"bambu_studio": {
                   "nozzle_type": "[\"stainless_steel\",\"stainless_steel\",\
                                   \"stainless_steel\",\"stainless_steel\"]"}}}),
    );
    let (result, data) = export_to(&mut doc, "nozzle-own.3mf", "bambu_studio");
    assert_eq!(
        project_settings(&data)["nozzle_type"],
        json!([
            "stainless_steel",
            "stainless_steel",
            "stainless_steel",
            "stainless_steel"
        ]),
        "{result}"
    );
    assert!(nozzle_warning(&result).is_none(), "{result}");

    // Another slicer's project: nothing from Bambu Studio's preset.
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "duo",
               "slicer": {"bambu_studio": {"nozzle_type": null}}}),
    );
    let (_, data) = export_to(&mut doc, "nozzle-orca.3mf", "orcaslicer");
    assert!(!project_settings(&data).contains_key("nozzle_type"));
}
