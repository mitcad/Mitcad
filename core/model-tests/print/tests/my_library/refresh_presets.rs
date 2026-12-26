// SPDX-License-Identifier: MIT
//! Filament presets of an installed slicer refreshed into My library and a
//! design's linked copy of its item: the update reviewed, applied to the
//! chosen settings only, undone in both, refused when the presets changed
//! since the review, and a preset of several nozzles. The mock kernel and a
//! synthetic Bambu Studio data folder the test writes (never a real
//! slicer's).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::appearance::Appearance;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::BodyUid;
use mitcad_model::material::MaterialVariant;
use mitcad_model::print_library::{ItemData, ItemKind, Libraries, LibraryKind, set_user_library};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A 10 x 10 x 5 block in the active component.
fn small_block(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn write(path: &Path, value: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, value.to_string()).unwrap();
}

/// A user filament preset's file.
fn preset(slicer: &Path, name: &str) -> PathBuf {
    slicer
        .join("user")
        .join("default")
        .join("filament")
        .join(format!("{name}.json"))
}

/// The test's folder and a Bambu Studio data folder in it. System presets
/// of a vendor Acme: `fdm_filament_common` (density, temperatures, a plate
/// temperature), and `Acme PLA Basic @base` and `Acme PETG` inheriting it;
/// the user's `My PETG`.
fn slicer_folder() -> (PathBuf, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir("my-library-refresh");
    let slicer = dir.join("BambuStudio");
    let system = slicer.join("system").join("Acme").join("filament");
    write(
        &system.join("fdm_filament_common.json"),
        &json!({"type": "filament", "name": "fdm_filament_common", "instantiation": "false",
                "filament_density": ["1.24"], "nozzle_temperature": ["200"],
                "nozzle_temperature_initial_layer": ["205"], "hot_plate_temp": ["55"]}),
    );
    write(
        &system.join("Acme PLA Basic @base.json"),
        &json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
                "inherits": "fdm_filament_common", "filament_type": ["PLA"],
                "filament_colour": ["#FF8000"], "nozzle_temperature": ["220"]}),
    );
    write(
        &system.join("Acme PETG.json"),
        &json!({"type": "filament", "name": "Acme PETG", "instantiation": "true",
                "inherits": "fdm_filament_common", "filament_type": ["PETG"],
                "default_filament_colour": [""], "nozzle_temperature": ["240"]}),
    );
    write(
        &preset(&slicer, "My PETG"),
        &json!({"name": "My PETG", "inherits": "Acme PETG", "from": "User",
                "nozzle_temperature": ["245"]}),
    );
    (dir, slicer)
}

#[test]
fn refresh_selected_filament_settings_in_my_library_and_linked_design() {
    let (dir, slicer) = slicer_folder();
    let library = dir.join("library");
    set_user_library(Some(library.clone()));

    let name4 = "Bench PLA @Bench X 0.4 nozzle";
    let name6 = "Bench PLA @Bench X 0.6 nozzle";
    let base = slicer.join("system/Acme/filament/Acme PLA Basic @base.json");
    for (name, nozzle) in [(name4, "0.4"), (name6, "0.6")] {
        write(
            &preset(&slicer, name),
            &json!({"name": name, "from": "User",
            "inherits": "Acme PLA Basic @base", "compatible_printers": [format!("Bench X {nozzle} nozzle")]}),
        );
    }
    let mut doc = Document::new(MockKernel::default());
    let presets: Vec<Value> = [name4, name6, "My PETG"]
        .iter()
        .map(|n| json!({"path": preset(&slicer, n), "same_name": "copy"}))
        .collect();
    let imported = command(
        &mut doc,
        json!({"cmd": "import_slicer_presets", "dialect": "bambu_studio", "folder": slicer,
               "into": "user", "project": dir, "presets": presets}),
    );
    let items = imported["items"].as_array().unwrap();
    let record = items
        .iter()
        .find(|item| item["name"] == "Bench PLA")
        .unwrap();
    let id = record["id"].as_str().unwrap();
    let path = PathBuf::from(record["path"].as_str().unwrap());
    let read = || {
        Libraries::load(Vec::new(), Some(&library), None)
            .find(Some(LibraryKind::User), ItemKind::Material, id)
            .unwrap()
            .data
            .clone()
    };
    let ItemData::Material { mut material, .. } = read() else {
        panic!("a material")
    };
    assert_eq!(material.variants.len(), 2);
    let custom = Appearance {
        id: "custom-green".to_owned(),
        name: "Custom Green".to_owned(),
        base_color: [0.0, 0.7, 0.2],
        ..Appearance::default()
    };
    let other = Appearance {
        id: "custom-red".to_owned(),
        name: "Custom Red".to_owned(),
        base_color: [0.8, 0.1, 0.0],
        ..Appearance::default()
    };
    material.appearance = Some(custom.id.clone());
    material.appearances = vec![other.id.clone()];
    material.density = 1.31;
    material.properties.youngs_modulus = Some(2_000.0);
    material.variants[0]
        .filament
        .insert("temperature".to_owned(), json!(227.0));
    material.variants[0]
        .slicer
        .entry("orcaslicer".to_owned())
        .or_default()
        .insert("local_option".to_owned(), "keep".to_owned());
    let mut local = MaterialVariant::new("Bench local", Some(0.8));
    local
        .filament
        .insert("temperature".to_owned(), json!(230.0));
    material.variants.push(local);
    let looks = vec![custom.clone(), other.clone()];
    let original = ItemData::Material {
        material: material.clone(),
        appearances: looks.clone(),
    };
    std::fs::write(&path, original.text()).unwrap();
    let body = small_block(&mut doc);
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_from_print_library", "kind": "material", "id": id, "library": "user"}),
    );
    let copy_id = copy["id"].as_str().unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": body, "material": copy_id}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": copy_id,
        "variant": {"printer": "Bench X", "nozzle": 0.4, "filament": {"temperature": 229.0}}}),
    );
    let design_before = doc.to_json();
    let depth = doc.undo_depth();
    let query = json!({"query": "slicer_presets", "into": "user", "review_updates": true,
        "folders": [{"dialect": "bambu_studio", "path": slicer}]});
    let refresh_base = |temperature: &str, colour: Option<&str>| {
        let mut data = json!({"type": "filament", "name": "Acme PLA Basic @base", "instantiation": "false",
            "filament_type": ["PLA"], "filament_density": ["1.09"], "nozzle_temperature": [temperature]});
        if let Some(colour) = colour {
            data["filament_colour"] = json!([colour]);
        }
        write(&base, &data);
    };
    refresh_base("238", Some("#0000FF"));
    let review = |doc: &Document<MockKernel>, name: &str| {
        let response: Value =
            serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
        response["slicers"][0]["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap()["update"]
            .clone()
    };
    let changed = review(&doc, name4);
    assert_eq!(changed["id"], id);
    let locations = &changed["variants"][0]["locations"];
    assert_eq!(locations[0]["changes"][0]["local"], 227.0);
    assert_eq!(locations[1]["changes"][0]["local"], 229.0);
    assert_eq!(locations[1]["changes"][0]["incoming"], 238.0);
    let same = review(&doc, "My PETG");
    assert_eq!(same["variants"][0]["locations"][0]["changes"], json!([]));
    let update = |a: Value, b: Value| {
        json!({"cmd": "import_slicer_presets", "dialect": "bambu_studio",
        "folder": slicer, "into": "user", "printers": [{"printer": "Bench X", "nozzle": 0.4}], "presets": [
          {"path": preset(&slicer, name4), "same_name": "update_print_settings", "review": a},
          {"path": preset(&slicer, name6), "same_name": "update_print_settings", "review": b},
          {"path": preset(&slicer, "My PETG"), "same_name": "update_print_settings", "review": same} ]})
    };
    let command_for = |doc: &Document<MockKernel>| update(review(doc, name4), review(doc, name6));
    let first = command_for(&doc);
    let result = command(&mut doc, first.clone());
    assert_eq!(result["updated"].as_array().unwrap().len(), 1);
    assert_eq!(doc.undo_depth(), depth + 1);
    let mut expected = material.clone();
    expected.version = Some(material.version.unwrap() + 1);
    expected.variants[0]
        .filament
        .insert("temperature".to_owned(), json!(238.0));
    assert_eq!(
        read(),
        ItemData::Material {
            material: expected.clone(),
            appearances: looks.clone()
        }
    );
    let loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(loaded.body_material(body, None).0.id, copy_id);
    let look = loaded.body_look(body, None).unwrap();
    assert_eq!(
        loaded.appearance(look).unwrap().base_color,
        custom.base_color
    );
    assert_eq!(
        loaded.material(copy_id).unwrap().variants,
        expected.variants
    );
    assert_eq!(command(&mut doc, first.clone())["updated"], json!([]));
    assert_eq!(doc.undo_depth(), depth + 1);
    assert!(doc.undo().is_some());
    assert_eq!(read(), original);
    assert_eq!(doc.to_json(), design_before);

    // Both the former review and a source colour are now stale. The old
    // review must never apply a different incoming temperature silently.
    refresh_base("239", None);
    assert!(doc.command(&first.to_string()).is_err());
    assert_eq!(read(), original);
    assert_eq!(doc.to_json(), design_before);
    let next = command_for(&doc);
    assert_eq!(
        command(&mut doc, next)["updated"].as_array().unwrap().len(),
        1
    );
    expected.variants[0]
        .filament
        .insert("temperature".to_owned(), json!(239.0));
    assert_eq!(
        read(),
        ItemData::Material {
            material: expected.clone(),
            appearances: looks.clone()
        }
    );

    // One preset can cover several nozzles. The new exact variant starts
    // with the settings that printing already gets from the nearest one.
    let multi = "Bench PLA @Bench X multi";
    write(
        &preset(&slicer, multi),
        &json!({"name": multi, "from": "User",
        "nozzle_temperature": ["242"], "compatible_prints": ["Ignored process"],
        "compatible_printers": ["Bench X 0.3 nozzle", "Bench X 0.5 nozzle"]}),
    );
    let reviewed = review(&doc, multi);
    assert_eq!(reviewed["variants"].as_array().unwrap().len(), 2);
    assert_eq!(
        reviewed["variants"][0]["locations"][0]["changes"][0]["local"],
        239.0
    );
    let multi_update = json!({"cmd": "import_slicer_presets", "dialect": "bambu_studio", "folder": slicer,
        "into": "user", "printers": [{"printer": "Bench X", "nozzle": 0.3}],
        "presets": [{"path": preset(&slicer, multi), "same_name": "update_print_settings", "review": reviewed}]});
    assert_eq!(
        command(&mut doc, multi_update)["updated"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let mut added = expected.variants[0].clone();
    added.nozzle = Some(0.3);
    added
        .filament
        .insert("temperature".to_owned(), json!(242.0));
    expected.variants.push(added);
    expected.version = Some(expected.version.unwrap() + 1);
    assert_eq!(
        read(),
        ItemData::Material {
            material: expected,
            appearances: looks
        }
    );
}
