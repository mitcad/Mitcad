// SPDX-License-Identifier: MIT
//! What a sheet draws itself of its paper space, its lines, arcs, circles
//! and texts, in the `drawing` query (mitcad#6137): faded, at half its
//! opacity, while a block is edited in place on that sheet and on a locked
//! layer, as the drafting renderer draws the rest of the space; not the
//! edit's own entities, another sheet's or anything in an exported file.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Entities drawn on a sheet of D1: their groups' ids there.
fn draw(doc: &mut Document<MockKernel>, sheet: usize, entities: Value) -> Vec<String> {
    let added = command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": sheet, "entities": entities}),
    );
    let handles = added["handles"].as_array().unwrap();
    handles
        .iter()
        .map(|h| u64::from_str_radix(h.as_str().unwrap(), 16).unwrap())
        .map(|id| format!("A{id}"))
        .collect()
}

/// The handle of D1's text style Standard, which a text names.
fn standard_text_style(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "drafting_text_styles", "drawing": "D1"});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Standard")
        .unwrap_or_else(|| panic!("no text style Standard: {answer}"))["handle"]
        .clone()
}

/// The opacity of each item a sheet of D1 draws itself, by its group's id
/// (null: opaque).
fn alphas(doc: &Document<MockKernel>, sheet: usize) -> BTreeMap<String, Value> {
    let query = json!({"query": "drawing", "drawing": "D1", "sheet": sheet});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["sheets"][sheet]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "sketch")
        .map(|g| (g["id"].as_str().unwrap().to_owned(), g["alpha"].clone()))
        .collect()
}

/// Each of `ids` with the opacity `alpha`.
fn all(ids: &[String], alpha: Value) -> BTreeMap<String, Value> {
    ids.iter().map(|id| (id.clone(), alpha.clone())).collect()
}

/// The groups of `ids` as D1's SVG file draws them.
fn exported(doc: &mut Document<MockKernel>, ids: &[String]) -> Vec<String> {
    let path = unique_temp_dir("sheet-faded-6137").join("sheet.svg");
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let svg = std::fs::read_to_string(&path).unwrap();
    ids.iter()
        .map(|id| {
            let start = svg
                .find(&format!(r#"id="{id}""#))
                .unwrap_or_else(|| panic!("{id} is not in the file"));
            let end = svg[start..].find("</g>").unwrap();
            svg[start..start + end].to_owned()
        })
        .collect()
}

/// D1 with one A3 sheet; on it a line, an arc, a circle and a text, whose
/// groups' ids are given.
fn sheet_drawn() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let mut ids = draw(
        &mut doc,
        0,
        json!([
            {"type": "LINE", "start": [50, 250], "end": [150, 250]},
            {"type": "ARC", "center": [80, 200], "radius": 10, "start_angle": 0.0, "end_angle": 3.0},
            {"type": "CIRCLE", "center": [120, 200], "radius": 10}
        ]),
    );
    let style = standard_text_style(&doc);
    ids.extend(draw(
        &mut doc,
        0,
        json!([{"type": "TEXT", "at": [50, 170], "height": 5.0, "text": "Note", "style": style}]),
    ));
    assert_eq!(ids.len(), 4);
    (doc, ids)
}

#[test]
fn a_sheets_own_items_fade_beside_a_block_edited_in_place_on_it() {
    let (mut doc, ids) = sheet_drawn();
    // The block Door of a line, a reference of it on the sheet.
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [40, 0]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Door",
               "base": [0, 0], "handles": [made["handles"][0]], "originals": "delete"}),
    );
    let door = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "sheet": 0,
               "block": "Door", "at": [250, 100]}),
    )["handle"]
        .clone();
    let opaque = all(&ids, Value::Null);
    assert_eq!(alphas(&doc, 0), opaque);
    let file = exported(&mut doc, &ids);

    // Edited in place: all fade but the block's own line and one drawn
    // meanwhile; the exported file draws them as before.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_block", "drawing": "D1", "sheet": 0, "reference": door}),
    );
    let new = draw(
        &mut doc,
        0,
        json!([{"type": "LINE", "start": [250, 110], "end": [290, 110]}]),
    );
    let during = alphas(&doc, 0);
    let (beside, working): (BTreeMap<_, _>, BTreeMap<_, _>) = during
        .clone()
        .into_iter()
        .partition(|(id, _)| ids.contains(id));
    assert_eq!(beside, all(&ids, json!(128)));
    assert_eq!(working.len(), 2, "the block's line and the new one");
    assert!(working.contains_key(&new[0]), "{working:?}");
    assert!(working.values().all(Value::is_null), "{working:?}");
    assert_eq!(exported(&mut doc, &ids), file);

    // Another sheet is not beside the edit.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let other = draw(
        &mut doc,
        1,
        json!([{"type": "LINE", "start": [50, 250], "end": [150, 250]}]),
    );
    assert_eq!(alphas(&doc, 1), all(&other, Value::Null));

    // Closed, and the closing undone: as before, and faded again.
    command(
        &mut doc,
        json!({"cmd": "drafting_close_block", "drawing": "D1", "save": true}),
    );
    assert_eq!(alphas(&doc, 0), opaque);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(alphas(&doc, 0), during);
}

#[test]
fn a_sheets_own_items_on_a_locked_layer_fade_on_the_screen_only() {
    let (mut doc, ids) = sheet_drawn();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let walls = draw(
        &mut doc,
        0,
        json!([{"type": "LINE", "layer": "Walls", "start": [50, 100], "end": [150, 100]}]),
    );
    let file = exported(&mut doc, &walls);
    let mut shown = all(&ids, Value::Null);
    shown.extend(all(&walls, Value::Null));
    assert_eq!(alphas(&doc, 0), shown);

    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "locked": true}),
    );
    shown.extend(all(&walls, json!(128)));
    assert_eq!(alphas(&doc, 0), shown, "only what is on the locked layer");
    assert_eq!(exported(&mut doc, &walls), file);

    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "locked": false}),
    );
    shown.extend(all(&walls, Value::Null));
    assert_eq!(alphas(&doc, 0), shown);
}
