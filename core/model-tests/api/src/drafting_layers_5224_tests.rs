// SPDX-License-Identifier: MIT
//! Layer delete and merge, layer states and the all-layers tools of 2D
//! drafting (mitcad#5224) as JSON: `drafting_delete_layers` (a used layer
//! only with its entities moved or erased, the layers that cannot go
//! refused in words), `drafting_merge_layers` across spaces,
//! `drafting_layer_state` (save with a viewport's VP Freeze, restore with
//! chosen properties, rename, describe, delete, import from a drawing
//! file relative to the design's folder), `drafting_all_layers`,
//! `drafting_edit_layer`'s transparency, each one undo step; what
//! `drafting_layers` answers; and the Layer command and Layer Freeze in a
//! model space viewport through `drafting_command_line`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes::{ApiClass, command_class_with};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn layers(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drafting_layers", "drawing": "D1"}))
}

/// A layer of the `drafting_layers` answer by name.
fn layer(answer: &Value, name: &str) -> Option<Value> {
    answer["layers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == name)
        .cloned()
}

fn add_layers(doc: &mut Document<MockKernel>, names: &[&str]) {
    for name in names {
        command(
            doc,
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": name}),
        );
    }
}

/// Adds a line on a layer to the model space, or to sheet 0's paper
/// space: its handle.
fn line_on(doc: &mut Document<MockKernel>, layer: &str, sheet: bool) -> Value {
    let mut c = json!({"cmd": "drafting_add", "drawing": "D1",
                       "entities": [{"type": "LINE", "layer": layer,
                                     "start": [0, 0], "end": [100, 0]}]});
    if sheet {
        c["sheet"] = json!(0);
    }
    command(doc, c)["handles"][0].clone()
}

/// The layer of an entity, by name.
fn layer_of(doc: &Document<MockKernel>, handle: &Value, sheet: bool) -> Value {
    let mut q = json!({"query": "drafting_properties", "drawing": "D1", "handles": [handle]});
    if sheet {
        q["sheet"] = json!(0);
    }
    query(doc, q)["layer"].clone()
}

fn count(doc: &Document<MockKernel>, handle: &Value) -> Value {
    query(
        doc,
        json!({"query": "drafting_properties", "drawing": "D1", "handles": [handle]}),
    )["count"]
        .clone()
}

/// A model space viewport on sheet 0: its view id.
fn viewport(doc: &mut Document<MockKernel>) -> u64 {
    let subject = json!({"type": "model_space",
                         "window": {"min": [-5.0, -5.0], "max": [105.0, 25.0]},
                         "scale": 0.5});
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": subject, "at": [100, 100]}),
    )["view"]
        .as_u64()
        .unwrap()
}

fn typed(doc: &mut Document<MockKernel>, text: &str, view: Option<u64>) -> Value {
    let mut c = json!({"cmd": "drafting_command_line", "drawing": "D1",
                       "input": {"input": "text", "text": text}});
    if let Some(v) = view {
        c["sheet"] = json!(0);
        c["view"] = json!(v);
    }
    command(doc, c)
}

#[test]
fn an_unused_layer_is_deleted_and_a_used_one_only_with_its_entities_moved_or_erased() {
    let mut doc = drawing();
    add_layers(&mut doc, &["Spare", "Walls", "Target"]);
    let deleted = command(
        &mut doc,
        json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Spare"]}),
    );
    assert_eq!(deleted["message"], "Deleted layer “Spare”.");
    assert_eq!(undo_label(&doc), "Delete layer Spare of Drawing1");
    assert!(layer(&layers(&doc), "Spare").is_none());
    let m = line_on(&mut doc, "Walls", false);
    let p = line_on(&mut doc, "Walls", true);
    // Counted in every space, as Delete Layer asks.
    assert_eq!(layer(&layers(&doc), "Walls").unwrap()["entities"], 2);
    assert_eq!(layer(&layers(&doc), "Target").unwrap()["entities"], 0);
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Walls"]}),
    );
    assert!(
        error.contains(
            "The layer has 2 entities: move them to another layer or erase them with it."
        ),
        "{error}"
    );
    // Moved, to layer 0 when no layer is named.
    let moved = command(
        &mut doc,
        json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Walls"],
               "entities": "move"}),
    );
    assert_eq!(moved["entities"], 2);
    assert_eq!(
        moved["message"],
        "Deleted layer “Walls” and moved 2 entities to layer “0”."
    );
    assert_eq!(layer_of(&doc, &m, false), "0");
    assert_eq!(layer_of(&doc, &p, true), "0");
    // One undo step gives the layer and its entities back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(layer(&layers(&doc), "Walls").is_some());
    assert_eq!(layer_of(&doc, &m, false), "Walls");
    // To a layer named.
    command(
        &mut doc,
        json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Walls"],
               "entities": "move", "to": "Target"}),
    );
    assert_eq!(layer_of(&doc, &m, false), "Target");
    // Erased with it.
    let erased = command(
        &mut doc,
        json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Target"],
               "entities": "erase"}),
    );
    assert_eq!(
        erased["message"],
        "Deleted layer “Target” and erased 2 entities."
    );
    assert_eq!(count(&doc, &m), 0);
}

#[test]
fn layer_0_defpoints_and_the_current_layer_are_not_deleted() {
    let mut doc = drawing();
    add_layers(&mut doc, &["Defpoints", "Current"]);
    command(
        &mut doc,
        json!({"cmd": "drafting_current_layer", "drawing": "D1", "layer": "Current"}),
    );
    for (name, said) in [
        ("0", "Layer 0 cannot be deleted."),
        ("Defpoints", "Layer Defpoints cannot be deleted."),
        (
            "Current",
            "Layer “Current” is the current layer: make another layer current first.",
        ),
    ] {
        let error = refusal(
            &mut doc,
            json!({"cmd": "drafting_delete_layers", "drawing": "D1", "layers": [name]}),
        );
        assert!(error.contains(said), "{error}");
    }
    assert_eq!(undo_label(&doc), "Change the current layer of Drawing1");
}

#[test]
fn a_merge_moves_every_space_s_entities_and_a_viewport_forgets_the_layer() {
    let mut doc = drawing();
    add_layers(&mut doc, &["A", "B", "Into"]);
    let m = line_on(&mut doc, "A", false);
    let p = line_on(&mut doc, "B", true);
    let view = viewport(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": view,
               "freeze": ["A", "Into"]}),
    );
    let merged = command(
        &mut doc,
        json!({"cmd": "drafting_merge_layers", "drawing": "D1", "layers": ["A", "B"],
               "into": "Into"}),
    );
    assert_eq!(merged["entities"], 2);
    assert_eq!(
        merged["message"],
        "Merged layers “A” and “B” into layer “Into”: 2 entities moved."
    );
    assert_eq!(undo_label(&doc), "Merge layers into Into of Drawing1");
    assert_eq!(layer_of(&doc, &m, false), "Into");
    assert_eq!(layer_of(&doc, &p, true), "Into");
    let answer = query(
        &doc,
        json!({"query": "drafting_layers", "drawing": "D1", "view": view}),
    );
    assert!(layer(&answer, "A").is_none() && layer(&answer, "B").is_none());
    assert_eq!(layer(&answer, "Into").unwrap()["viewport_frozen"], true);
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_merge_layers", "drawing": "D1", "layers": ["Into"],
               "into": "Into"}),
    );
    assert!(error.contains("not merged into itself"), "{error}");
}

#[test]
fn a_layer_state_is_saved_restored_renamed_described_and_deleted() {
    let mut doc = drawing();
    add_layers(&mut doc, &["A", "B"]);
    let view = viewport(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A", "color": 1,
               "transparency": 50}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": view,
               "freeze": ["B"]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "save",
               "name": "Plan", "description": "For the plan", "view": view}),
    );
    assert_eq!(undo_label(&doc), "Save layer state Plan of Drawing1");
    let answer = layers(&doc);
    assert_eq!(layer(&answer, "A").unwrap()["transparency"], 50);
    let states = answer["states"].as_array().unwrap();
    assert_eq!(states.len(), 1, "{answer}");
    assert_eq!(states[0]["name"], "Plan");
    assert_eq!(states[0]["description"], "For the plan");
    assert_eq!(states[0]["current"], "0");
    assert_eq!(states[0]["layers"], 3);
    assert_eq!(states[0]["properties"].as_array().unwrap().len(), 10);
    // Changed, then restored with On alone: the color stays.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A", "color": 3,
               "on": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": view,
               "thaw": ["B"]}),
    );
    let restored = command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
               "name": "plan", "properties": ["on"], "view": view}),
    );
    assert_eq!(restored["layers"], 3);
    let a = layer(&layers(&doc), "A").unwrap();
    assert_eq!(a["on"], true);
    assert_eq!(a["color"], 3);
    // Every property, VP Freeze given to the viewport.
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
               "name": "Plan", "view": view}),
    );
    assert_eq!(undo_label(&doc), "Restore layer state Plan of Drawing1");
    let answer = query(
        &doc,
        json!({"query": "drafting_layers", "drawing": "D1", "view": view}),
    );
    assert_eq!(layer(&answer, "A").unwrap()["color"], 1);
    assert_eq!(layer(&answer, "B").unwrap()["viewport_frozen"], true);
    // Layer Previous gives back the restore's change.
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_previous", "drawing": "D1"}),
    );
    assert_eq!(layer(&layers(&doc), "A").unwrap()["color"], 3);
    // Turning off the layers not in it.
    add_layers(&mut doc, &["C"]);
    let restored = command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
               "name": "Plan", "turn_off_others": true}),
    );
    assert_eq!(restored["turned_off"], 1);
    assert_eq!(layer(&layers(&doc), "C").unwrap()["on"], false);
    // Renamed, described, deleted.
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "rename",
               "name": "Plan", "new_name": "Ground"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "describe",
               "name": "Ground", "description": "Floor"}),
    );
    let states = layers(&doc)["states"].clone();
    assert_eq!(states[0]["name"], "Ground");
    assert_eq!(states[0]["description"], "Floor");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
               "name": "Plan"}),
    );
    assert!(
        error.contains("The drawing has no layer state “Plan”."),
        "{error}"
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "delete",
               "name": "Ground"}),
    );
    assert_eq!(layers(&doc)["states"], json!([]));
}

#[test]
fn layer_states_are_exported_in_dxf_and_imported_from_a_file_beside_the_design() {
    let dir = unique_temp_dir("drafting-layers-5224");
    let mut doc = drawing();
    add_layers(&mut doc, &["A", "Only"]);
    line_on(&mut doc, "A", false);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A", "locked": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "save",
               "name": "Locked A"}),
    );
    let path = dir.join("states.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1",
               "path": path.to_str().unwrap(), "version": "r2018"}),
    );
    // Read back as the file has them.
    let read = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "name": "Again"}),
    );
    let again = query(
        &doc,
        json!({"query": "drafting_layers", "drawing": read["drawing"]}),
    );
    assert_eq!(again["states"][0]["name"], "Locked A", "{again}");
    assert_eq!(again["states"][0]["layers"], 3);
    // Imported into another drawing, by a path relative to the design's
    // folder.
    let mut other = drawing();
    add_layers(&mut other, &["A"]);
    let import = json!({"cmd": "drafting_layer_state", "drawing": "D1",
                        "operation": "import", "path": "states.dxf",
                        "base": dir.to_str().unwrap()});
    assert_eq!(command_class_with(&import), Some(ApiClass::FileIo));
    let imported = command(&mut other, import);
    assert_eq!(imported["states"], json!(["Locked A"]));
    assert_eq!(imported["layers_left_out"], 1);
    assert_eq!(undo_label(&other), "Import layer states into Drawing1");
    command(
        &mut other,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
               "name": "Locked A"}),
    );
    assert_eq!(layer(&layers(&other), "A").unwrap()["locked"], true);
    let error = refusal(
        &mut other,
        json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "import",
               "path": "missing.dxf", "base": dir.to_str().unwrap()}),
    );
    assert!(error.contains("no .dxf or .dwg drawing file"), "{error}");
    // The other operations are the model's own.
    assert_eq!(
        command_class_with(&json!({"cmd": "drafting_layer_state", "drawing": "D1",
                                   "operation": "save", "name": "S"})),
        Some(ApiClass::Model)
    );
}

#[test]
fn the_all_layers_tools_and_a_layer_s_transparency_are_one_undo_step_each() {
    let mut doc = drawing();
    add_layers(&mut doc, &["A", "B"]);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A", "frozen": true,
               "locked": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "B", "on": false}),
    );
    for (operation, label, key, value) in [
        ("thaw", "Thaw all layers of Drawing1", "frozen", false),
        ("on", "Turn all layers on of Drawing1", "on", true),
        ("unlock", "Unlock all layers of Drawing1", "locked", false),
    ] {
        let changed = command(
            &mut doc,
            json!({"cmd": "drafting_all_layers", "drawing": "D1", "operation": operation}),
        );
        assert_eq!(
            changed["layers"].as_array().unwrap().len(),
            1,
            "{operation}"
        );
        assert_eq!(undo_label(&doc), label);
        let answer = layers(&doc);
        for name in ["A", "B"] {
            assert_eq!(
                layer(&answer, name).unwrap()[key],
                value,
                "{operation} {name}"
            );
        }
    }
    let transparency =
        |doc: &Document<MockKernel>| layer(&layers(doc), "A").unwrap()["transparency"].clone();
    let before = transparency(&doc);
    assert_ne!(before, 50);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A",
               "transparency": 50}),
    );
    assert_eq!(undo_label(&doc), "Edit layer A of Drawing1");
    assert_eq!(transparency(&doc), 50);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(transparency(&doc), before);
    assert_eq!(undo_label(&doc), "Unlock all layers of Drawing1");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "A",
               "transparency": 95}),
    );
    assert!(error.contains("0 to 90 percent"), "{error}");
}

#[test]
fn the_layer_command_and_layer_freeze_run_through_the_command_line() {
    let mut doc = drawing();
    for text in [
        "layer",
        "new",
        "Walls,Doors",
        "color",
        "1",
        "Walls",
        "off",
        "Doors",
    ] {
        let r = typed(&mut doc, text, None);
        assert!(r["message"].is_null() || !r["message"].as_str().unwrap().contains("no layer"));
    }
    let r = typed(&mut doc, "", None);
    assert_eq!(r["ended"], "finished", "{r}");
    let answer = layers(&doc);
    assert_eq!(layer(&answer, "Walls").unwrap()["color"], 1);
    assert_eq!(layer(&answer, "Doors").unwrap()["on"], false);
    assert_eq!(undo_label(&doc), "Layer in the model space of Drawing1");
    // Layer Freeze in a model space viewport freezes the layer there only.
    let line = line_on(&mut doc, "Walls", false);
    let view = viewport(&mut doc);
    typed(&mut doc, "layfrz", Some(view));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0, "view": view,
               "input": {"input": "selection", "handles": [line]}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    let answer = query(
        &doc,
        json!({"query": "drafting_layers", "drawing": "D1", "view": view}),
    );
    let walls = layer(&answer, "Walls").unwrap();
    assert_eq!(walls["viewport_frozen"], true, "{answer}");
    assert_eq!(walls["frozen"], false);
}

/// mitcad#5323: a `.dwg` file's own layer states (written by the DWG
/// writer in R2000 and R2018) are the opened drawing's
/// (`drafting_import_dwg`), and they import into another drawing from
/// the file beside the design (`drafting_layer_state` import).
#[test]
fn a_dwg_file_s_layer_states_are_read_when_it_is_opened_and_imported_from_it() {
    use mitcad_dwg::Version;
    use mitcad_model::drafting::dwg::write_file;
    use mitcad_model::drafting::dxf::WriteOptions;
    use mitcad_model::drafting::layers::{LayerEdit, save_layer_state};
    use mitcad_model::drafting::space::Drafting;

    let dir = unique_temp_dir("drafting-layers-5323");
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let a = d.tables_mut().add_layer(&mut seed, "A").unwrap();
    d.tables_mut().add_layer(&mut seed, "Only").unwrap();
    d.seed = seed;
    d.tables_mut()
        .edit_layer(
            a,
            &LayerEdit {
                locked: Some(true),
                ..LayerEdit::default()
            },
        )
        .unwrap();
    save_layer_state(&mut d, "Locked A", "For the plan", &[]).unwrap();
    for (version, file) in [
        (Version::R2000, "states-r2000.dwg"),
        (Version::R2018, "states-r2018.dwg"),
    ] {
        let path = dir.join(file);
        write_file(&d, &WriteOptions::default(), Some(version), &path)
            .unwrap_or_else(|e| panic!("{version}: {e}"));
        // Opened: the file's states are the drawing's.
        let mut doc = Document::new(MockKernel::default());
        let read = command(
            &mut doc,
            json!({"cmd": "drafting_import_dwg", "path": path.to_str().unwrap(),
                   "name": "Opened"}),
        );
        let opened = query(
            &doc,
            json!({"query": "drafting_layers", "drawing": read["drawing"]}),
        );
        let states = opened["states"].as_array().unwrap();
        assert_eq!(states.len(), 1, "{version}: {opened}");
        assert_eq!(states[0]["name"], "Locked A", "{version}");
        assert_eq!(states[0]["description"], "For the plan", "{version}");
        assert_eq!(states[0]["current"], "0", "{version}");
        assert_eq!(states[0]["layers"], 3, "{version}");
        // Imported into another drawing from the file.
        let mut other = drawing();
        add_layers(&mut other, &["A"]);
        let imported = command(
            &mut other,
            json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "import",
                   "path": file, "base": dir.to_str().unwrap()}),
        );
        assert_eq!(imported["states"], json!(["Locked A"]), "{version}");
        assert_eq!(imported["layers_left_out"], 1, "{version}");
        let states = layers(&other)["states"].clone();
        assert_eq!(states[0]["description"], "For the plan", "{version}");
        command(
            &mut other,
            json!({"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore",
                   "name": "Locked A"}),
        );
        assert_eq!(
            layer(&layers(&other), "A").unwrap()["locked"],
            true,
            "{version}"
        );
    }
}
