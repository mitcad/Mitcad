// SPDX-License-Identifier: MIT
//! The computed File name (mitcad#6006) on the mock kernel: the root's and
//! its bodies' the name the application gives (`set_file_name`), the saved
//! file's after a stamped save and Save As, the opened file's; a linked
//! component's, its occurrence's and its bodies' its linked file's; none
//! for a component kept in the design. `{File name}` fills in a Part
//! number in Property Sets, the Bill of Materials and a drawing's parts
//! list, and a title block field on a drawing made in the linked file
//! itself (the assembly refuses a drawing of a linked component); a stored
//! property named File name is read first, as before; no file name is
//! written into the design file.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::{FileFormat, SaveStamp};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The first level `property_sets` gives for `field` = `owner`, computed
/// values included.
fn level(doc: &Document<MockKernel>, field: &str, owner: &str) -> Value {
    let mut asked = json!({"query": "property_sets", "computed": true});
    asked[field] = json!(owner);
    query(doc, asked)["levels"][0].clone()
}

/// A property of a level, by set and key.
fn find(level: &Value, set: &str, key: &str) -> Option<Value> {
    level["sets"]
        .as_array()?
        .iter()
        .find(|s| s["name"] == set)?["properties"]
        .as_array()?
        .iter()
        .find(|p| p["key"] == key)
        .cloned()
}

/// The computed File name a level shows, checked to be read-only and
/// computed; none when it shows none.
fn file_name(level: &Value) -> Option<String> {
    let shown = find(level, "Computed", "File name")?;
    assert_eq!(shown["read_only"], true, "{shown}");
    assert_eq!(shown["source"], "computed", "{shown}");
    assert_eq!(shown["type"], "text", "{shown}");
    Some(shown["text"].as_str().unwrap().to_owned())
}

/// The text a level shows for its `Identity/Part number`.
fn part_number(level: &Value) -> String {
    find(level, "Identity", "Part number")
        .unwrap_or_else(|| panic!("no Part number: {level}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn set_part_number(doc: &mut Document<MockKernel>, owner: &str, value: &str) -> Value {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Identity",
               "key": "Part number", "value": value}),
    )
}

/// A 40 × 30 × 5 plate in the active component.
fn plate(doc: &mut Document<MockKernel>, sketch: &str) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
}

fn stamp() -> SaveStamp {
    SaveStamp {
        time: "2026-12-22T09:00:00Z".to_owned(),
        by: "tester".to_owned(),
        with: "MitCad 9.8.7".to_owned(),
    }
}

/// The texts drawn on a drawing's first sheet.
fn sheet_texts(doc: &Document<MockKernel>, drawing: &str) -> Vec<String> {
    query(
        doc,
        json!({"query": "drawing", "drawing": drawing, "sheet": 0}),
    )["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// A drawing's first sheet's TITLE field given `text`, as the title block
/// editor sends it; the field's text then.
fn title_field(doc: &mut Document<MockKernel>, drawing: &str, text: &str) -> String {
    let sheet = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "drawing", "drawing": drawing, "sheet": 0}),
        )["sheets"][0]
            .clone()
    };
    let mut layout = sheet(doc)["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!(text);
        }
    }
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": drawing, "title_block": layout}),
    );
    let fields = sheet(doc)["title_fields"].clone();
    fields
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == "TITLE")
        .unwrap_or_else(|| panic!("no TITLE field: {fields}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

#[test]
fn the_roots_file_name_is_the_name_given_then_the_saved_files() {
    let mut doc = Document::new(MockKernel::default());
    plate(&mut doc, "F1");
    // Never saved, never told: no File name.
    assert_eq!(file_name(&level(&doc, "component", "C0")), None);
    set_part_number(&mut doc, "C0", "{File name}");
    let root = level(&doc, "component", "C0");
    assert_eq!(part_number(&root), "{File name}");

    // The window's name of a design never saved, as its drawing's {name}.
    let answer = command(
        &mut doc,
        json!({"cmd": "set_file_name", "name": "Untitled 2"}),
    );
    assert_eq!(answer["file_name"], "Untitled 2");
    let root = level(&doc, "component", "C0");
    assert_eq!(file_name(&root).as_deref(), Some("Untitled 2"));
    assert_eq!(part_number(&root), "Untitled 2");
    // The root's body shows the design's too; no undo step was made.
    let body = level(&doc, "body", "F2.b0");
    assert_eq!(file_name(&body).as_deref(), Some("Untitled 2"), "{body}");
    // Undo takes back the Part number's step, never the name.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        file_name(&level(&doc, "component", "C0")).as_deref(),
        Some("Untitled 2")
    );
    command(&mut doc, json!({"cmd": "redo"}));

    // Saved: the file's name, without its folder and extension.
    let dir = unique_temp_dir("6006-file-name");
    let first = dir.join("Bracket plate.mitcad");
    doc.save_file_stamped(&first, FileFormat::Single, &stamp())
        .unwrap();
    let root = level(&doc, "component", "C0");
    assert_eq!(file_name(&root).as_deref(), Some("Bracket plate"));
    assert_eq!(part_number(&root), "Bracket plate");

    // Save As: the new file's name at once.
    let second = dir.join("BR-200.mitcad");
    doc.save_file_as_previewed(&first, &second, FileFormat::Single, &stamp(), None)
        .unwrap();
    let root = level(&doc, "component", "C0");
    assert_eq!(file_name(&root).as_deref(), Some("BR-200"));
    assert_eq!(part_number(&root), "BR-200");
    // Find in Design compares the value worked out.
    let matches = query(
        &doc,
        json!({"query": "property_search", "text": "File name = BR-200"}),
    )["matches"]
        .clone();
    assert!(
        matches
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["level"] == "component" && m["owner"] == "C0"),
        "{matches}"
    );

    // No file name is written into the file: the Part number as written.
    let text = std::fs::read_to_string(&second).unwrap();
    assert!(text.contains("{File name}"), "the Part number as written");
    assert!(!text.contains("BR-200"), "no file name in the file");
    assert!(!text.contains("Bracket plate"), "no file name in the file");

    // Opened: its file's name.
    let opened = Document::load_design(&second, MockKernel::default()).unwrap();
    let root = level(&opened, "component", "C0");
    assert_eq!(file_name(&root).as_deref(), Some("BR-200"));
    assert_eq!(part_number(&root), "BR-200");

    // The application's name over it (a rename, a move), which it gives
    // without `.mitcad`; none takes it away.
    let answer = command(&mut doc, json!({"cmd": "set_file_name", "name": "BR-300"}));
    assert_eq!(answer["file_name"], "BR-300");
    assert_eq!(part_number(&level(&doc, "component", "C0")), "BR-300");
    let answer = command(&mut doc, json!({"cmd": "set_file_name", "name": null}));
    assert_eq!(answer["file_name"], Value::Null);
    assert_eq!(file_name(&level(&doc, "component", "C0")), None);
}

#[test]
fn a_component_kept_in_the_design_has_none_and_a_stored_file_name_comes_first() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "set_file_name", "name": "Frame assembly"}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let component = made["component"].as_str().unwrap().to_owned();
    let occurrence = made["occurrence"].as_str().unwrap().to_owned();
    plate(&mut doc, "F1");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );

    // A component kept in the design: no File name on it, its occurrence
    // or its body; its Part number = {File name} names nothing.
    let kept = level(&doc, "component", &component);
    assert_eq!(file_name(&kept), None, "{kept}");
    assert_eq!(file_name(&level(&doc, "occurrence", &occurrence)), None);
    assert_eq!(file_name(&level(&doc, "body", "F2.b0")), None);
    let answer = set_part_number(&mut doc, &component, "{File name}");
    assert_eq!(answer["missing"], json!(["File name"]), "{answer}");
    let kept = level(&doc, "component", &component);
    assert_eq!(part_number(&kept), "{File name}");

    // A stored property named File name is read first, as before; the
    // computed one stays beside it.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": component, "set": "Identity",
               "key": "File name", "value": "BR-7"}),
    );
    assert_eq!(part_number(&level(&doc, "component", &component)), "BR-7");
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity",
               "key": "File name", "value": "Stored name"}),
    );
    set_part_number(&mut doc, "C0", "{File name}");
    let root = level(&doc, "component", "C0");
    assert_eq!(part_number(&root), "Stored name");
    assert_eq!(file_name(&root).as_deref(), Some("Frame assembly"));
    // {Computed/File name} names the computed one.
    set_part_number(&mut doc, "C0", "{Computed/File name}");
    assert_eq!(
        part_number(&level(&doc, "component", "C0")),
        "Frame assembly"
    );

    // The other computed keys keep their order, File name the last.
    let keys: Vec<Value> = level(&doc, "component", "C0")["sets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Computed")
        .unwrap()["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].clone())
        .collect();
    assert_eq!(keys.last(), Some(&json!("File name")), "{keys:?}");
}

#[test]
fn a_linked_components_file_name_fills_its_part_number_bom_and_title_block() {
    // The part's own Part number refers to its File name.
    let mut part = Document::new(MockKernel::default());
    plate(&mut part, "F1");
    set_part_number(&mut part, "C0", "{File name}");
    let dir = unique_temp_dir("6006-linked-file-name");
    std::fs::write(dir.join("BR-100 bracket.mitcad"), part.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "set_file_name", "name": "Frame"}));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "BR-100 bracket.mitcad", "base": base(&dir),
               "name": "Bracket", "link": true}),
    );
    let linked = answer["component"].as_str().unwrap().to_owned();
    let occurrence = answer["occurrence"].as_str().unwrap().to_owned();

    // Property Sets: the linked file's name under Computed, on the
    // component, its occurrence (inherited) and its bodies; the Part
    // number the part gives, filled in with it.
    let shown = level(&doc, "component", &linked);
    assert_eq!(file_name(&shown).as_deref(), Some("BR-100 bracket"));
    assert_eq!(part_number(&shown), "BR-100 bracket");
    let on_occurrence = level(&doc, "occurrence", &occurrence);
    assert_eq!(file_name(&on_occurrence).as_deref(), Some("BR-100 bracket"));
    for body in answer["bodies"].as_array().unwrap() {
        let body = level(&doc, "body", body.as_str().unwrap());
        assert_eq!(file_name(&body).as_deref(), Some("BR-100 bracket"));
    }
    // The assembly's own name stays the root's.
    assert_eq!(
        file_name(&level(&doc, "component", "C0")).as_deref(),
        Some("Frame")
    );

    // The Bill of Materials: the Part Number and a File name column.
    let rows = query(
        &doc,
        json!({"query": "parts_list", "properties": ["File name"]}),
    )["rows"]
        .clone();
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["component"] == linked.as_str())
        .unwrap_or_else(|| panic!("no Bracket row: {rows}"));
    assert_eq!(row["part_number"], "BR-100 bracket", "{row}");
    assert_eq!(row["properties"]["File name"], "BR-100 bracket", "{row}");

    // A drawing's parts list.
    let added = command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    let drawing = added["drawing"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": drawing, "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "part_number", "File name", "quantity"]}}),
    );
    let texts = sheet_texts(&doc, &drawing);
    assert!(
        texts.iter().filter(|t| *t == "BR-100 bracket").count() >= 2,
        "the Part Number and File name cells: {texts:?}"
    );

    // A linked component changes only in its own file (the assembly
    // refuses a drawing of it), so its drawing is made there: opened, the
    // linked file's title block field {File name} shows the file's name.
    let refused = doc.command(
        &json!({"cmd": "add_drawing", "component": linked, "template": "iso"}).to_string(),
    );
    assert!(refused.is_err(), "{refused:?}");
    let mut own =
        Document::load_design(&dir.join("BR-100 bracket.mitcad"), MockKernel::default()).unwrap();
    let added = command(&mut own, json!({"cmd": "add_drawing", "template": "iso"}));
    let drawing = added["drawing"].as_str().unwrap().to_owned();
    assert_eq!(
        title_field(&mut own, &drawing, "{File name}"),
        "BR-100 bracket"
    );
}
