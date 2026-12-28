// SPDX-License-Identifier: MIT
//! What a design's copy of a library item changes from it (mitcad#7111):
//! `library_items`' `changes` for changed, added, cleared and restored
//! settings, for a library item edited afterwards, a declined version and
//! a deleted library item, and the reset to the library's values as one
//! undo step of the editing commands there are.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use mitcad_model::Document;
use mitcad_model::print_library::project_library;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The rows of `library_items` of a kind.
fn rows(doc: &Document<MockKernel>, kind: &str, project: &Path, by_place: bool) -> Vec<Value> {
    let query = json!({"query": "library_items", "kind": kind, "by_place": by_place,
                       "project": project.to_string_lossy()});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["items"].as_array().unwrap().clone()
}

fn row(rows: &[Value], place: &str, id: &str) -> Value {
    rows.iter()
        .find(|r| r["place"] == place && r["id"] == id)
        .unwrap_or_else(|| panic!("no {place} row {id}: {rows:?}"))
        .clone()
}

/// The `changes` of the design's copy, by place (`"none"` when the row has
/// no such field), which the picker's row says alike.
fn changes(doc: &Document<MockKernel>, kind: &str, project: &Path, id: &str) -> Value {
    let row = row(&rows(doc, kind, project, true), "design", id);
    if row["source"].is_null() {
        assert!(row.get("changes").is_none(), "{row}");
        return json!("none");
    }
    let picker = rows(doc, kind, project, false);
    let picker = picker
        .iter()
        .find(|r| r["in_design"] == id)
        .unwrap_or_else(|| panic!("no picker row of {id}: {picker:?}"));
    assert_eq!(picker["changes"], row["changes"]);
    row["changes"].clone()
}

fn changed_keys(changes: &Value) -> Vec<String> {
    changes
        .as_array()
        .unwrap_or_else(|| panic!("no changes: {changes}"))
        .iter()
        .map(|c| c["key"].as_str().unwrap().to_owned())
        .collect()
}

/// The library's values of all changes, as an editing command takes them.
fn library_values(changes: &Value) -> Map<String, Value> {
    changes
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["key"].as_str().unwrap().to_owned(), c["library"].clone()))
        .collect()
}

/// A design with its copy of the project library's process Shop.
fn with_copy(name: &str) -> (Document<MockKernel>, PathBuf) {
    let project = mitcad_model::testing::unique_temp_path(name).join("project");
    std::fs::create_dir_all(&project).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let path = project.to_string_lossy().to_string();
    let made = command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "process", "name": "Shop",
               "library": "project", "project": path,
               "values": {"layer_height": 0.2, "perimeters": 2, "fill_density": 15}}),
    );
    assert_eq!(made["id"], "shop");
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Print Process",
               "key": "profile", "value": "shop", "library": "project", "project": path}),
    );
    (doc, project)
}

fn edit(doc: &mut Document<MockKernel>, values: Value) {
    command(
        doc,
        json!({"cmd": "edit_print_profile", "id": "shop", "values": values}),
    );
}

#[test]
fn changed_added_and_cleared_settings_are_listed_and_restored() {
    let (mut doc, project) = with_copy("changes-edit");
    assert_eq!(changes(&doc, "process", &project, "shop"), json!([]));
    edit(&mut doc, json!({"perimeters": 3}));
    edit(&mut doc, json!({"top_solid_layers": 6}));
    edit(&mut doc, json!({"fill_density": null}));
    let listed = changes(&doc, "process", &project, "shop");
    let of = |key: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"] == key)
            .unwrap_or_else(|| panic!("no {key}: {listed}"))
            .clone()
    };
    assert_eq!(listed.as_array().unwrap().len(), 3, "{listed}");
    assert_eq!(
        of("perimeters"),
        json!({"key": "perimeters", "value": 3, "library": 2})
    );
    assert_eq!(
        of("top_solid_layers"),
        json!({"key": "top_solid_layers", "value": 6, "library": null})
    );
    let cleared = of("fill_density");
    assert_eq!(cleared["value"], Value::Null);
    assert_eq!(cleared["library"].as_f64(), Some(15.0));

    // The library's own row has none, and another item of the design (in
    // no library) has none either.
    let by_place = rows(&doc, "process", &project, true);
    assert!(row(&by_place, "project", "shop").get("changes").is_none());
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "process", "name": "Mine",
               "values": {"perimeters": 5}}),
    );
    assert_eq!(changes(&doc, "process", &project, "mine"), "none");

    // One setting back by hand to the library's value: no change any more,
    // however the number is written.
    edit(&mut doc, json!({"perimeters": 2.0}));
    assert_eq!(
        changed_keys(&changes(&doc, "process", &project, "shop")).len(),
        2
    );

    // All back in one command and one undo step.
    let before = changes(&doc, "process", &project, "shop");
    let depth = doc.undo_depth();
    edit(&mut doc, Value::Object(library_values(&before)));
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(changes(&doc, "process", &project, "shop"), json!([]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(changes(&doc, "process", &project, "shop"), before);
}

#[test]
fn changes_follow_the_library_item_declined_or_deleted() {
    let (mut doc, project) = with_copy("changes-follow");
    let path = project.to_string_lossy().to_string();
    edit(&mut doc, json!({"perimeters": 3}));

    // Another design writes the item: compared with the new one at once.
    let file = project_library(&project).join("print/processes/shop.json");
    let mut item: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let set = |item: &mut Value, version: u32, layer: f64, walls: u32| {
        // An item file holds one profile; its fields are found wherever the
        // format keeps them.
        fn visit(value: &mut Value, change: &dyn Fn(&mut Map<String, Value>)) {
            if let Value::Object(fields) = value {
                if fields.contains_key("values") {
                    change(fields);
                    return;
                }
                fields.values_mut().for_each(|v| visit(v, change));
            }
        }
        visit(item, &|fields| {
            fields.insert("version".to_owned(), json!(version));
            fields["values"]["layer_height"] = json!(layer);
            fields["values"]["perimeters"] = json!(walls);
        });
        std::fs::write(&file, serde_json::to_vec(&*item).unwrap()).unwrap();
    };
    set(&mut item, 7, 0.28, 2);
    let listed = changes(&doc, "process", &project, "shop");
    assert_eq!(changed_keys(&listed), ["layer_height", "perimeters"]);
    assert_eq!(library_values(&listed)["layer_height"], 0.28);

    // Declined: not asked about any more, and compared all the same.
    command(
        &mut doc,
        json!({"cmd": "decline_print_library_update", "kind": "process", "id": "shop",
               "project": path}),
    );
    let copy = row(&rows(&doc, "process", &project, true), "design", "shop");
    assert_eq!(copy["changed"], false);
    assert_eq!(changes(&doc, "process", &project, "shop"), listed);
    // The library's next value may be the copy's.
    set(&mut item, 8, 0.28, 3);
    assert_eq!(
        changed_keys(&changes(&doc, "process", &project, "shop")),
        ["layer_height"]
    );

    // An edit in the library reaches the copy too: the copy's other
    // differences stay.
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "shop", "library": "project",
               "project": path, "values": {"fill_density": 20}}),
    );
    assert_eq!(
        changed_keys(&changes(&doc, "process", &project, "shop")),
        ["layer_height"]
    );

    // Deleted from the library: the design's own item, with nothing to
    // compare with; undone, its changes are back.
    command(
        &mut doc,
        json!({"cmd": "delete_print_profile", "id": "shop", "library": "project",
               "project": path}),
    );
    assert_eq!(changes(&doc, "process", &project, "shop"), "none");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        changed_keys(&changes(&doc, "process", &project, "shop")),
        ["layer_height"]
    );
    // Its file gone by hand: the same.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(changes(&doc, "process", &project, "shop"), "none");
}

#[test]
fn a_materials_settings_are_compared_slicer_by_slicer_without_the_slicers_own() {
    let (mut doc, project) = with_copy("changes-material");
    let path = project.to_string_lossy().to_string();
    let made = command(
        &mut doc,
        json!({"cmd": "create_material", "name": "Shop PETG", "library": "project",
               "project": path, "density": 1.27,
               "filament": {"temperature": 240, "filament_settings_id":
                            {"bambu_studio": "Generic PETG", "qidi_studio": "PETG"}}}),
    );
    let id = made["id"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": id,
               "library": "project", "project": path}),
    );
    assert_eq!(changes(&doc, "material", &project, &id), json!([]));
    // A density, a name and a slicer's own key are no changed settings.
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "name": "Mine", "density": 1.3,
               "slicer": {"bambu_studio": {"filament_notes": "x"}}}),
    );
    assert_eq!(changes(&doc, "material", &project, &id), json!([]));
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "filament": {"temperature": 250,
               "filament_settings_id": {"bambu_studio": "Generic PETG", "qidi_studio": "PETG CF",
                                        "prusaslicer": "Shop PETG"}}}),
    );
    let listed = changes(&doc, "material", &project, &id);
    let by_slicer = |slicer: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["slicer"] == slicer)
            .cloned()
    };
    assert_eq!(listed.as_array().unwrap().len(), 3, "{listed}");
    assert_eq!(
        by_slicer("qidi_studio"),
        Some(
            json!({"key": "filament_settings_id", "slicer": "qidi_studio",
                    "value": "PETG CF", "library": "PETG"})
        )
    );
    assert_eq!(
        by_slicer("prusaslicer"),
        Some(
            json!({"key": "filament_settings_id", "slicer": "prusaslicer",
                    "value": "Shop PETG", "library": null})
        )
    );
    assert_eq!(by_slicer("bambu_studio"), None);
    // All back in one undo step.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "edit_material", "id": id, "filament": {"temperature": 240,
               "filament_settings_id": {"bambu_studio": "Generic PETG", "qidi_studio": "PETG"}}}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(changes(&doc, "material", &project, &id), json!([]));
}
