// SPDX-License-Identifier: MIT
//! What a 3MF project written for a slicer says of the user's own presets
//! (mitcad#6767): the system preset each is based on, never itself, and as
//! differing from it only the keys the user preset sets and those the
//! design changed. The slicer's data folder is made by the test: a vendor's
//! printer, process and filament, and one of the user's of each, which sets
//! one key.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use super::print_files_tests::{command, export_to, small_block};

const SYSTEM_PROCESS: &str = "0.20mm Standard @Bench X";
const SYSTEM_FILAMENT: &str = "Shop PLA @Bench X";
const SYSTEM_PRINTER: &str = "Bench X 0.4 nozzle";

const MY_PRINTER: &str = "user/default/machine/My Bench X.json";
const MY_PROCESS: &str = "user/default/process/My Strong.json";
const MY_FILAMENT: &str = "user/default/filament/My PLA.json";

fn write(folder: &Path, path: &str, value: &Value) {
    let path = folder.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

/// A preset of the folder with some of its fields set anew.
fn set(folder: &Path, path: &str, fields: &Value) {
    let text = std::fs::read_to_string(folder.join(path)).unwrap();
    let mut preset: Map<String, Value> = serde_json::from_str(&text).unwrap();
    preset.extend(fields.as_object().unwrap().clone());
    write(folder, path, &Value::Object(preset));
}

/// A slicer's data folder: the vendor's three presets and the user's.
fn slicer_folder() -> PathBuf {
    let folder = unique_temp_dir("user-preset-parent");
    write(
        &folder,
        "system/ACME/machine/Bench X 0.4 nozzle.json",
        &json!({"type": "machine", "name": SYSTEM_PRINTER, "from": "system",
                "instantiation": "true", "printer_model": "Bench X", "printer_variant": "0.4",
                "nozzle_diameter": ["0.4"], "printable_height": "200", "gcode_flavor": "klipper",
                "printable_area": ["0x0", "200x0", "200x200", "0x200"],
                "printer_settings_id": SYSTEM_PRINTER}),
    );
    write(
        &folder,
        "system/ACME/process/0.20mm Standard @Bench X.json",
        &json!({"type": "process", "name": SYSTEM_PROCESS, "from": "system",
                "instantiation": "true", "layer_height": "0.2", "wall_loops": "2",
                "compatible_printers": [SYSTEM_PRINTER], "print_settings_id": SYSTEM_PROCESS}),
    );
    write(
        &folder,
        "system/ACME/filament/Shop PLA @Bench X.json",
        &json!({"type": "filament", "name": SYSTEM_FILAMENT, "from": "system",
                "instantiation": "true", "filament_type": ["PLA"],
                "nozzle_temperature": ["210"], "filament_flow_ratio": ["0.98"],
                "compatible_printers": [SYSTEM_PRINTER],
                "filament_settings_id": [SYSTEM_FILAMENT]}),
    );
    write(
        &folder,
        MY_PRINTER,
        &json!({"type": "machine", "name": "My Bench X", "from": "User",
                "inherits": SYSTEM_PRINTER, "printer_settings_id": "My Bench X",
                "printable_height": "195"}),
    );
    write(
        &folder,
        MY_PROCESS,
        &json!({"type": "process", "name": "My Strong", "from": "User",
                "inherits": SYSTEM_PROCESS, "print_settings_id": "My Strong",
                "wall_loops": "4"}),
    );
    write(
        &folder,
        MY_FILAMENT,
        &json!({"type": "filament", "name": "My PLA", "from": "User",
                "inherits": SYSTEM_FILAMENT, "filament_settings_id": ["My PLA"],
                "filament_flow_ratio": ["0.95"]}),
    );
    folder
}

/// The printer, process and material read from a file, chosen for a block.
fn choose(doc: &mut Document<MockKernel>, read: &Value) {
    let id = |kind: &str| read[kind][0]["id"].clone();
    let body = small_block(doc);
    command(
        doc,
        json!([
            {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
             "value": id("printers")},
            {"cmd": "set_property", "owner": "C0", "set": "Print Process", "key": "profile",
             "value": id("processes")},
            {"cmd": "set_body_material", "uid": body.to_string(), "material": id("materials")},
        ]),
    );
}

/// A block with a printer, a process and a filament preset of `folder`.
fn design_with(folder: &Path, dialect: &str, presets: [&str; 3]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let paths: Vec<Value> = presets
        .iter()
        .map(|path| json!({"path": folder.join(path)}))
        .collect();
    let read = command(
        &mut doc,
        json!({"cmd": "import_slicer_presets", "dialect": dialect, "folder": folder,
               "presets": paths}),
    );
    choose(&mut doc, &read);
    doc
}

fn mine(folder: &Path, dialect: &str) -> Document<MockKernel> {
    design_with(folder, dialect, [MY_PRINTER, MY_PROCESS, MY_FILAMENT])
}

/// The project settings of a Bambu-family export.
fn settings(doc: &mut Document<MockKernel>, dialect: &str) -> Map<String, Value> {
    let (_, data) = export_to(doc, "user-presets.3mf", dialect);
    let package = mitcad_3mf::read_package(&data).unwrap();
    serde_json::from_slice(package.file("Metadata/project_settings.config").unwrap()).unwrap()
}

/// An entry of the keys that differ: 0 the process's, 1 the filament's, 2
/// the printer's.
fn differing(settings: &Map<String, Value>, entry: usize) -> BTreeSet<String> {
    settings["different_settings_to_system"][entry]
        .as_str()
        .unwrap()
        .split(';')
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect()
}

fn keys(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|key| (*key).to_owned()).collect()
}

fn assert_mine_over_the_vendor_s(settings: &Map<String, Value>) {
    assert_eq!(settings["print_settings_id"], "My Strong");
    assert_eq!(settings["filament_settings_id"], json!(["My PLA"]));
    assert_eq!(settings["printer_settings_id"], "My Bench X");
    assert_eq!(
        settings["inherits_group"],
        json!([SYSTEM_PROCESS, SYSTEM_FILAMENT, SYSTEM_PRINTER])
    );
    assert_eq!(
        settings["different_settings_to_system"],
        json!(["wall_loops", "filament_flow_ratio", "printable_height"])
    );
}

#[test]
fn user_presets_name_their_system_presets_and_their_own_keys() {
    let folder = slicer_folder();
    for dialect in ["orcaslicer", "bambu_studio"] {
        let mut doc = mine(&folder, dialect);
        let written = settings(&mut doc, dialect);
        assert_mine_over_the_vendor_s(&written);
        // Every value is written, the inherited ones too.
        assert_eq!(written["layer_height"], "0.2");
        assert_eq!(written["wall_loops"], "4");
        assert_eq!(written["printable_height"], "195");

        // So does the design saved and opened again.
        let saved = doc.to_json();
        let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
        assert_eq!(opened.to_json(), saved);
        opened.recompute();
        assert_mine_over_the_vendor_s(&settings(&mut opened, dialect));

        // What is kept for it is no answer of the queries.
        for name in ["print_profiles", "materials"] {
            let answer = doc.query(&json!({ "query": name }).to_string()).unwrap();
            assert!(!answer.contains("user_presets"), "{name}: {answer}");
        }
    }
}

#[test]
fn a_value_changed_after_the_import_is_listed() {
    let folder = slicer_folder();
    let mut doc = mine(&folder, "orcaslicer");
    let materials: Value =
        serde_json::from_str(&doc.query(r#"{"query": "materials"}"#).unwrap()).unwrap();
    let material = materials
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "My PLA")
        .unwrap()["id"]
        .clone();
    let layer_height = |value: f64| {
        json!({"cmd": "set_property", "owner": "C0", "set": "Print Process",
               "key": "layer_height", "value": value})
    };
    command(
        &mut doc,
        json!([
            layer_height(0.3),
            {"cmd": "edit_material", "id": material, "filament": {"temperature": 220}},
        ]),
    );
    let written = settings(&mut doc, "orcaslicer");
    assert_eq!(
        written["inherits_group"],
        json!([SYSTEM_PROCESS, SYSTEM_FILAMENT, SYSTEM_PRINTER])
    );
    assert_eq!(written["layer_height"], "0.3");
    assert_eq!(
        differing(&written, 0),
        keys(&["layer_height", "wall_loops"])
    );
    assert_eq!(
        differing(&written, 1),
        keys(&["filament_flow_ratio", "nozzle_temperature"])
    );
    assert_eq!(differing(&written, 2), keys(&["printable_height"]));

    // The imported value again differs no more.
    command(&mut doc, layer_height(0.2));
    let written = settings(&mut doc, "orcaslicer");
    assert_eq!(differing(&written, 0), keys(&["wall_loops"]));
}

#[test]
fn keys_only_the_slicer_knows_are_listed_when_the_user_preset_sets_them() {
    let folder = slicer_folder();
    set(
        &folder,
        "system/ACME/process/0.20mm Standard @Bench X.json",
        &json!({"slowdown_for_curled_perimeters": "1", "filename_format": "a.gcode"}),
    );
    set(&folder, MY_PROCESS, &json!({"filename_format": "b.gcode"}));
    set(
        &folder,
        "system/ACME/filament/Shop PLA @Bench X.json",
        &json!({"filament_notes": ["a"], "long_retractions_when_cut": ["1"]}),
    );
    set(&folder, MY_FILAMENT, &json!({"filament_notes": ["b"]}));
    let mut doc = mine(&folder, "orcaslicer");
    let written = settings(&mut doc, "orcaslicer");
    assert_eq!(written["filename_format"], "b.gcode");
    assert_eq!(written["slowdown_for_curled_perimeters"], "1");
    assert_eq!(
        differing(&written, 0),
        keys(&["filename_format", "wall_loops"])
    );
    assert_eq!(
        differing(&written, 1),
        keys(&["filament_flow_ratio", "filament_notes"])
    );
}

#[test]
fn a_user_preset_of_a_user_preset_names_the_system_preset_of_both() {
    let folder = slicer_folder();
    let finer = "user/default/process/My Finer.json";
    write(
        &folder,
        finer,
        &json!({"type": "process", "name": "My Finer", "from": "User", "inherits": "My Strong",
                "print_settings_id": "My Finer", "layer_height": "0.12"}),
    );
    let mut doc = design_with(&folder, "orcaslicer", [MY_PRINTER, finer, MY_FILAMENT]);
    let written = settings(&mut doc, "orcaslicer");
    assert_eq!(written["print_settings_id"], "My Finer");
    assert_eq!(written["inherits_group"][0], SYSTEM_PROCESS);
    assert_eq!(
        differing(&written, 0),
        keys(&["layer_height", "wall_loops"])
    );
}

#[test]
fn a_user_preset_without_a_known_system_preset_has_no_parent() {
    // One the folder does not have, and none at all.
    for base in ["Gone preset", ""] {
        let folder = slicer_folder();
        for path in [MY_PRINTER, MY_PROCESS, MY_FILAMENT] {
            set(&folder, path, &json!({ "inherits": base }));
        }
        set(&folder, MY_PROCESS, &json!({"layer_height": "0.24"}));
        set(&folder, MY_FILAMENT, &json!({"filament_type": ["PETG"]}));
        for dialect in ["orcaslicer", "bambu_studio"] {
            let mut doc = mine(&folder, dialect);
            let written = settings(&mut doc, dialect);
            assert_eq!(written["print_settings_id"], "My Strong", "{base:?}");
            assert_eq!(written["filament_settings_id"], json!(["My PLA"]));
            assert_eq!(written["printer_settings_id"], "My Bench X");
            assert_eq!(written["inherits_group"], json!(["", "", ""]), "{base:?}");
            // Every key written is listed.
            assert_eq!(
                differing(&written, 0),
                keys(&["layer_height", "wall_loops"])
            );
            let filament = differing(&written, 1);
            for key in [
                "filament_type",
                "filament_colour",
                "filament_density",
                "filament_flow_ratio",
            ] {
                assert!(filament.contains(key), "{key}: {filament:?}");
            }
            assert!(differing(&written, 2).contains("printable_height"));
        }
    }
}

#[test]
fn a_system_preset_chosen_itself_is_its_own_parent() {
    let folder = slicer_folder();
    let mut doc = design_with(
        &folder,
        "orcaslicer",
        [
            "system/ACME/machine/Bench X 0.4 nozzle.json",
            "system/ACME/process/0.20mm Standard @Bench X.json",
            "system/ACME/filament/Shop PLA @Bench X.json",
        ],
    );
    assert!(!doc.to_json().contains("user_presets"));
    let written = settings(&mut doc, "orcaslicer");
    assert_eq!(
        written["inherits_group"],
        json!([SYSTEM_PROCESS, SYSTEM_FILAMENT, SYSTEM_PRINTER])
    );
    assert_eq!(
        written["different_settings_to_system"],
        json!([
            "layer_height;wall_loops",
            "filament_type;filament_colour;filament_density;filament_flow_ratio;\
             nozzle_temperature",
            "printable_area;printable_height;printer_model;nozzle_diameter"
        ])
    );
}

/// Bambu Studio's preset of the same name may hold other values than the
/// one the design was given from OrcaSlicer.
#[test]
fn a_parent_lent_to_another_slicer_lists_every_key() {
    let folder = slicer_folder();
    let mut doc = mine(&folder, "orcaslicer");
    let written = settings(&mut doc, "bambu_studio");
    assert_eq!(
        written["inherits_group"],
        json!([SYSTEM_PROCESS, SYSTEM_FILAMENT, SYSTEM_PRINTER])
    );
    assert_eq!(
        differing(&written, 0),
        keys(&["layer_height", "wall_loops"])
    );
    assert!(differing(&written, 1).contains("nozzle_temperature"));
    assert!(differing(&written, 2).contains("printable_area"));
}

/// The parents a PrusaSlicer project names, None when it names none.
fn prusa_parents(doc: &mut Document<MockKernel>) -> Option<String> {
    let (_, data) = export_to(doc, "user-presets.3mf", "prusaslicer");
    let package = mitcad_3mf::read_package(&data).unwrap();
    std::str::from_utf8(package.file("Metadata/Slic3r_PE.config").unwrap())
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("; inherits_cummulative = "))
        .map(str::to_owned)
}

/// Imports a PrusaSlicer file of `text`.
fn read_ini(doc: &mut Document<MockKernel>, file: &str, text: &str) -> Value {
    let path = unique_temp_dir("user-preset-ini").join(file);
    std::fs::write(&path, text).unwrap();
    command(doc, json!({"cmd": "import_print_profile", "path": path}))
}

#[test]
fn prusaslicer_user_presets_name_their_system_presets() {
    let bundle = |printer: &str, process: &str, filament: &str| {
        format!(
            "[printer:My Bench P]\ninherits = {printer}\nprinter_model = BENCHP\n\
             nozzle_diameter = 0.4\nmax_print_height = 195\n\n\
             [print:My Strong P]\ninherits = {process}\nlayer_height = 0.2\nperimeters = 4\n\n\
             [filament:My PLA P]\ninherits = {filament}\nfilament_type = PLA\n\
             extrusion_multiplier = 0.95\n"
        )
    };
    for (parents, written) in [
        (
            ["Bench P 0.4", "0.20mm Standard @Bench P", "Shop PLA"],
            Some("\"0.20mm Standard @Bench P\";\"Shop PLA\";\"Bench P 0.4\""),
        ),
        // Detached from their system presets: never their own parents.
        (["Bench P 0.4", "", ""], Some(";;\"Bench P 0.4\"")),
        (["", "", ""], None),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let [printer, process, filament] = parents;
        let text = bundle(printer, process, filament);
        let read = read_ini(&mut doc, "bundle.ini", &text);
        choose(&mut doc, &read);
        assert_eq!(prusa_parents(&mut doc).as_deref(), written, "{parents:?}");
    }
}

#[test]
fn a_prusaslicer_preset_s_own_file_is_one_preset_named_by_its_file() {
    let mut doc = Document::new(MockKernel::default());
    let printer = read_ini(
        &mut doc,
        "My Bench P.ini",
        "# generated by a slicer\ninherits = Bench P 0.4\nprinter_model = BENCHP\n\
         nozzle_diameter = 0.4\nmax_print_height = 195\n",
    );
    let process = read_ini(
        &mut doc,
        "My Strong P.ini",
        "# generated by a slicer\ninherits = 0.20mm Standard @Bench P\nlayer_height = 0.2\n\
         perimeters = 4\nfill_density = 15%\n",
    );
    let filament = read_ini(
        &mut doc,
        "My PLA P.ini",
        "# generated by a slicer\ninherits = Shop PLA\nfilament_type = PLA\n\
         extrusion_multiplier = 0.95\ntemperature = 210\n",
    );
    assert_eq!(printer["printers"][0]["name"], "My Bench P");
    assert_eq!(process["processes"][0]["name"], "My Strong P");
    assert_eq!(filament["materials"][0]["name"], "My PLA P");
    assert_eq!(process["printers"], json!([]));
    assert_eq!(process["materials"], json!([]));
    choose(
        &mut doc,
        &json!({"printers": printer["printers"], "processes": process["processes"],
                "materials": filament["materials"]}),
    );
    assert_eq!(
        prusa_parents(&mut doc).as_deref(),
        Some("\"0.20mm Standard @Bench P\";\"Shop PLA\";\"Bench P 0.4\"")
    );
}
