// SPDX-License-Identifier: MIT
//! Show Zone in Label of a view on another sheet than its parent
//! (mitcad#7114, cloud report #2492) on the mock kernel: a section's and a
//! detail's label names the parent's sheet and the zone its line and its
//! circle are in there, by that sheet's grid; it follows them, the parent
//! and the parent's sheet; the PDF, SVG, DXF and DWG files write it; of the
//! parent's sheet only the parent is worked out.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The `drawing` query's answer with this sheet drawn.
fn answer(doc: &Document<MockKernel>, sheet: usize) -> Value {
    let query = json!({"query": "drawing", "drawing": "D1", "sheet": sheet});
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn drawn(doc: &Document<MockKernel>, sheet: usize) -> Value {
    answer(doc, sheet)["sheets"][sheet].clone()
}

/// The labels a sheet draws under its views.
fn labels(doc: &Document<MockKernel>, sheet: usize) -> Vec<String> {
    drawn(doc, sheet)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view-label")
        .flat_map(|g| g["items"].as_array().unwrap())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn view(doc: &Document<MockKernel>, sheet: usize, id: u64) -> Value {
    drawn(doc, sheet)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} on sheet {sheet}"))
}

/// A sheet's frame marked with zones, or not.
fn zones(doc: &mut Document<MockKernel>, sheet: usize, on: bool) {
    let block = drawn(doc, sheet)["title_block_layout"].clone();
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "sheet": sheet,
               "title_block": block, "zones": on}),
    );
}

fn edit(doc: &mut Document<MockKernel>, view: u64, fields: Value) {
    let mut edit = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view});
    for (key, value) in fields.as_object().unwrap() {
        edit[key] = value.clone();
    }
    command(doc, edit);
}

fn move_views(doc: &mut Document<MockKernel>, views: &[u64], sheet: usize) {
    command(
        doc,
        json!({"cmd": "move_drawing_views", "drawing": "D1", "views": views, "sheet": sheet}),
    );
}

fn undo(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "undo"}));
}

/// A 40 x 30 x 20 block and a drawing of two A3 sheets without zones.
/// Sheet1: its front view (1) about (100, 120), a view from above (4) and,
/// with Show Zone in Label on, a section A-A of the front view along x = 95
/// (2) and a detail B of it about (115, 125) (3). Sheet2 is empty.
fn designed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "template": "iso", "size": "A3"},
        ]),
    );
    doc.kernel().cuts_sections.set(true);
    for step in [
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [115, 125], "radius": 6, "at": [200, 220]}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [340, 220], "scale": "1:1"}),
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    ] {
        command(&mut doc, step);
    }
    edit(&mut doc, 2, json!({"show_zone": true}));
    edit(&mut doc, 3, json!({"show_zone": true}));
    doc
}

#[test]
fn a_label_names_the_zone_on_its_parents_sheet_and_follows_it() {
    let mut doc = designed();
    zones(&mut doc, 0, true);
    let beside = ["SECTION A-A (SHEET 1 D2)", "DETAIL B (2:1) (SHEET 1 D3)"];
    assert_eq!(labels(&doc, 0), beside);
    // On the other sheet, which has no zones itself, the same.
    move_views(&mut doc, &[2, 3], 1);
    assert_eq!(labels(&doc, 1), beside);
    let detail = view(&doc, 1, 3);
    assert_eq!(detail["zone"], "D3");
    assert_eq!(detail["parent_sheet"], 0);
    assert_eq!(detail["label"], "DETAIL B (2:1) (SHEET 1)");
    // The circle and the line moved to other fields.
    edit(&mut doc, 3, json!({"center": [100, 125]}));
    edit(&mut doc, 2, json!({"line": [[115, 105], [115, 135]]}));
    assert_eq!(
        labels(&doc, 1),
        ["SECTION A-A (SHEET 1 D3)", "DETAIL B (2:1) (SHEET 1 D2)"]
    );
    // The parent moved on its sheet.
    edit(&mut doc, 1, json!({"move": [50, 50]}));
    assert_eq!(
        labels(&doc, 1),
        ["SECTION A-A (SHEET 1 C4)", "DETAIL B (2:1) (SHEET 1 C3)"]
    );
    // Its sheet given another size, and then the views' own sheet zones: the
    // grid is the parent's sheet's.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "size": "A2"}),
    );
    let on_a2 = ["SECTION A-A (SHEET 1 E4)", "DETAIL B (2:1) (SHEET 1 E4)"];
    assert_eq!(labels(&doc, 1), on_a2);
    zones(&mut doc, 1, true);
    assert_eq!(labels(&doc, 1), on_a2);

    // Without zones on the parent's sheet, the sheet alone: another
    // template, the zones turned off, the parent hidden.
    let plain = ["SECTION A-A (SHEET 1)", "DETAIL B (2:1) (SHEET 1)"];
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "template": "iso"}),
    );
    assert_eq!(labels(&doc, 1), plain);
    assert!(view(&doc, 1, 3)["zone"].is_null());
    undo(&mut doc);
    assert_eq!(labels(&doc, 1), on_a2);
    zones(&mut doc, 0, false);
    assert_eq!(labels(&doc, 1), plain);
    undo(&mut doc);
    edit(&mut doc, 1, json!({"hidden": true}));
    assert_eq!(labels(&doc, 1), plain);
    undo(&mut doc);

    // A label of the user's names it too; without the option, the sheet
    // alone.
    edit(&mut doc, 2, json!({"label": "CUT"}));
    edit(&mut doc, 3, json!({"show_zone": false}));
    assert_eq!(
        labels(&doc, 1),
        ["CUT (SHEET 1 E4)", "DETAIL B (2:1) (SHEET 1)"]
    );
}

/// The scale a section says where it is not its sheet's (mitcad#6965) stays
/// after the parent's sheet, with the zone and without, in the drawing's
/// decimal separator; beside its parent the zone comes last, as before.
#[test]
fn the_zone_stands_with_the_sheet_before_a_scale() {
    let mut doc = designed();
    zones(&mut doc, 0, true);
    edit(&mut doc, 2, json!({"scale": "1:2.5"}));
    assert_eq!(labels(&doc, 0)[0], "SECTION A-A (1:2.5) (SHEET 1 D2)");
    move_views(&mut doc, &[2], 1);
    // The sheet's scale is this view's.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base",
               "direction": "top", "at": [100, 200], "scale": "1:1"}),
    );
    assert_eq!(labels(&doc, 1), ["SECTION A-A (SHEET 1 D2) (1:2.5)"]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": "comma"}),
    );
    assert_eq!(labels(&doc, 1), ["SECTION A-A (SHEET 1 D2) (1:2,5)"]);
    edit(&mut doc, 2, json!({"show_zone": false}));
    assert_eq!(labels(&doc, 1), ["SECTION A-A (SHEET 1) (1:2,5)"]);
}

#[test]
fn a_parent_moved_on_to_a_third_sheet_takes_the_zone_along() {
    let mut doc = designed();
    zones(&mut doc, 0, true);
    // A detail C of the section, which stays on Sheet1 as the section goes.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 2,
               "center": [250, 120], "radius": 5, "at": [260, 220]}),
    );
    edit(&mut doc, 5, json!({"show_zone": true}));
    move_views(&mut doc, &[2, 3], 1);
    let of_the_section = "DETAIL C (2:1) (SHEET 2)";
    assert_eq!(labels(&doc, 0), [of_the_section]);
    zones(&mut doc, 1, true);
    let of_the_section = "DETAIL C (2:1) (SHEET 2 D5)";
    assert_eq!(labels(&doc, 0), [of_the_section]);

    // The front view to a third sheet, with Sheet2's zones: the section is
    // drawn from there, and its own detail names the section's sheet still.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    move_views(&mut doc, &[1], 2);
    assert_eq!(
        labels(&doc, 1),
        ["SECTION A-A (SHEET 3 D2)", "DETAIL B (2:1) (SHEET 3 D3)"]
    );
    assert_eq!(labels(&doc, 0), [of_the_section]);
}

#[test]
fn only_the_parent_is_worked_out_of_its_sheet() {
    let mut doc = designed();
    zones(&mut doc, 0, true);
    move_views(&mut doc, &[2, 3], 1);
    let _ = (answer(&doc, 0), answer(&doc, 1));
    let projections = answer(&doc, 1)["projections"].as_array().unwrap().clone();
    let views: BTreeSet<u64> = projections
        .iter()
        .map(|p| p["view"].as_u64().unwrap())
        .collect();
    assert_eq!(views, BTreeSet::from([1, 2, 3]), "not the view from above");
    assert!(projections.iter().all(|p| p["cached"] == true));
}

/// How often a file writes a text.
fn count(path: &Path, text: &str) -> usize {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let in_drawing = |drawing: &mitcad_dxf::Drawing| {
        drawing
            .entities
            .iter()
            .filter(|e| matches!(&e.geometry, Geometry::Text(t) if t.content == text))
            .count()
    };
    match path.extension().and_then(|e| e.to_str()) {
        // A PDF writes a bracket of a text after a backslash.
        Some("pdf") => {
            let text = text.replace('(', "\\(").replace(')', "\\)");
            String::from_utf8_lossy(&bytes)
                .matches(&format!("({text}) Tj"))
                .count()
        }
        Some("svg") => String::from_utf8_lossy(&bytes)
            .matches(&format!(">{text}</text>"))
            .count(),
        Some("dxf") => in_drawing(&mitcad_dxf::read_file(path).unwrap()),
        _ => in_drawing(&mitcad_dwg::flat::drawing(
            &mitcad_dwg::read(&bytes).unwrap(),
        )),
    }
}

#[test]
fn every_file_writes_it_in_the_words_of_the_drawings_standard() {
    let mut doc = designed();
    zones(&mut doc, 0, true);
    move_views(&mut doc, &[2, 3], 1);
    let dir = mitcad_model::testing::unique_temp_dir("zone-apart-7114");
    for (standard, text) in [
        ("iso", "DETAIL B (2:1) (SHEET 1 D3)"),
        ("asme", "DETAIL B (2:1) SEE SHEET 1 D3"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing", "drawing": "D1", "standard": standard}),
        );
        assert_eq!(labels(&doc, 1)[1], text);
        for format in ["pdf", "svg", "dxf", "dwg"] {
            // Every sheet: a PDF of them all, else a file of each.
            let all = dir.join(format!("{standard}-all.{format}"));
            command(
                &mut doc,
                json!({"cmd": "export_drawing", "drawing": "D1", "path": all.to_string_lossy()}),
            );
            let second = if format == "pdf" {
                all
            } else {
                assert_eq!(count(&all, text), 0, "{format}: the parent's sheet");
                dir.join(format!("{standard}-all-2.{format}"))
            };
            assert_eq!(count(&second, text), 1, "{format}: all sheets, {standard}");
            // The view's sheet alone.
            let one = dir.join(format!("{standard}-one.{format}"));
            command(
                &mut doc,
                json!({"cmd": "export_drawing", "drawing": "D1", "sheet": 1,
                       "path": one.to_string_lossy()}),
            );
            assert_eq!(count(&one, text), 1, "{format}: one sheet, {standard}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}
