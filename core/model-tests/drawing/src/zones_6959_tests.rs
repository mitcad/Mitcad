// SPDX-License-Identifier: MIT
//! A sheet's zones (mitcad#6959, cloud report #2489) on the mock kernel:
//! `edit_drawing_title_block` with `zones` marks the frame with letters and
//! numbers (ISO 5457 on A3, ASME Y14.1 on ANSI B), in the PDF, SVG, DXF and
//! DWG files as on the sheet; a saved template keeps them; a section's and a
//! detail's label names the sheet and the zone of its line and its circle,
//! and follows them; nothing of it is written while it is off.

use std::sync::atomic::{AtomicUsize, Ordering};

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A fresh folder of a test's own beside the test program in the build
/// tree, not in the system's temporary folder; another one at each call, as
/// the tests run side by side.
fn own_folder(name: &str) -> std::path::PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let made = MADE.fetch_add(1, Ordering::Relaxed);
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}-{made}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The first sheet of a drawing as the `drawing` query gives it.
fn sheet(doc: &Document<MockKernel>, id: &str) -> Value {
    query(doc, json!({"query": "drawing", "drawing": id}))["sheets"][0].clone()
}

/// The sheet's title block stored again with these options.
fn options(doc: &mut Document<MockKernel>, id: &str, options: Value) -> Value {
    let mut edit = json!({"cmd": "edit_drawing_title_block", "drawing": id,
                          "title_block": sheet(doc, id)["title_block_layout"]});
    for (key, value) in options.as_object().unwrap() {
        edit[key] = value.clone();
    }
    command(doc, edit)
}

/// The texts of the sheet's groups of a class.
fn texts(sheet: &Value, class: &str) -> Vec<String> {
    items(sheet, class)
        .iter()
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn items(sheet: &Value, class: &str) -> Vec<Value> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .collect()
}

/// A view of the first sheet.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc, "D1")["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// How often the sheet's PDF, SVG, DXF and DWG files write a text.
fn written(doc: &mut Document<MockKernel>, id: &str, text: &str) -> [usize; 4] {
    let dir = own_folder("zones-export");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.pdf", "sheet.svg", "sheet.dxf", "sheet.dwg"] {
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": id, "path": path(name)}),
        );
    }
    let pdf = String::from_utf8_lossy(&std::fs::read(path("sheet.pdf")).unwrap()).into_owned();
    let svg = std::fs::read_to_string(path("sheet.svg")).unwrap();
    let dxf = mitcad_dxf::read_file(path("sheet.dxf")).unwrap();
    let dwg = mitcad_dwg::read(&std::fs::read(path("sheet.dwg")).unwrap()).unwrap();
    let dwg = mitcad_dwg::flat::drawing(&dwg);
    std::fs::remove_dir_all(&dir).ok();
    let count = |drawing: &mitcad_dxf::Drawing| {
        drawing
            .entities
            .iter()
            .filter(|e| matches!(&e.geometry, Geometry::Text(t) if t.content == text))
            .count()
    };
    // A PDF writes a bracket of a text after a backslash.
    let in_pdf = text.replace('(', "\\(").replace(')', "\\)");
    [
        pdf.matches(&format!("({in_pdf}) Tj")).count(),
        svg.matches(&format!(">{text}</text>")).count(),
        count(&dxf),
        count(&dwg),
    ]
}

/// A drawing D1 of a 40 x 30 x 20 block in this template, with nothing on
/// its sheet.
fn drawing(template: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "template": template},
        ]),
    );
    doc.kernel().cuts_sections.set(true);
    doc
}

/// Zones turned on: the marks on the sheet and, twice each, these two names
/// in every file; the frame, the title block and all else as before; one
/// Undo takes them away.
fn marks(template: &str, count: usize, ticks: usize, names: [&str; 2]) -> Value {
    let mut doc = drawing(template);
    let before = sheet(&doc, "D1");
    assert_eq!(before["template"]["zones"], false, "{before}");
    assert!(!doc.to_json().contains("\"zones\""));
    let files = names.map(|name| written(&mut doc, "D1", name));
    options(&mut doc, "D1", json!({"zones": true}));
    let after = sheet(&doc, "D1");
    assert_eq!(after["template"]["zones"], true);
    assert_eq!(texts(&after, "zones").len(), count, "{after}");
    assert_eq!(items(&after, "zones").len(), count + ticks);
    for class in ["frame", "title-block", "revision-table"] {
        assert_eq!(items(&after, class), items(&before, class), "{class}");
    }
    for (name, was) in names.iter().zip(files) {
        assert_eq!(
            written(&mut doc, "D1", name),
            was.map(|n| n + 2),
            "{name} in the PDF, SVG, DXF and DWG"
        );
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(texts(&sheet(&doc, "D1"), "zones").is_empty());
    assert!(!doc.to_json().contains("\"zones\""));
    after
}

#[test]
fn an_iso_a3_sheet_is_marked_by_iso_5457_on_the_sheet_and_in_every_file() {
    // 1 to 8 along both level edges, A to F along both upright ones.
    let after = marks("iso", 28, 24, ["8", "F"]);
    let near = |v: &Value, to: f64| (v.as_f64().unwrap() - to).abs() < 1e-6;
    // A at the top: its letter over the field's middle, right of the frame.
    let a: Vec<Value> = items(&after, "zones")
        .into_iter()
        .filter(|i| i["text"] == "A")
        .collect();
    assert_eq!(a.len(), 2);
    assert!(
        near(&a[0]["at"][0], 412.5) && near(&a[1]["at"][0], 17.5),
        "{a:?}"
    );
    assert!(a.iter().all(|i| near(&i["at"][1], 266.0)), "{a:?}");
}

#[test]
fn an_ansi_b_sheet_is_marked_by_asme_y14_1_on_the_sheet_and_in_every_file() {
    // 4 to 1 along both level edges, A and B along both upright ones.
    let after = marks("ansi", 12, 8, ["4", "B"]);
    let numbers = texts(&after, "zones");
    assert_eq!(&numbers[..4], ["4", "3", "2", "1"], "{numbers:?}");
    let ends = &numbers[8..];
    assert_eq!(ends, ["A", "B", "A", "B"]);
}

#[test]
fn a_saved_template_keeps_the_zones_and_none_stay_without_the_frame() {
    let mut doc = drawing("iso");
    let folder = own_folder("zones-template");
    let project = folder.to_string_lossy().into_owned();
    // Saves the sheet's template; its file and its choice.
    let save = |doc: &mut Document<MockKernel>, name: &str| -> (Value, Value) {
        let saved = command(
            doc,
            json!({"cmd": "save_drawing_template", "drawing": "D1", "library": "project",
                   "name": name, "project": project}),
        );
        let file = std::fs::read(saved["path"].as_str().unwrap()).unwrap();
        (
            serde_json::from_slice(&file).unwrap(),
            saved["choice"].clone(),
        )
    };
    // Off, its file has no such key.
    let (plain, _) = save(&mut doc, "Plain");
    assert!(plain.get("zones").is_none(), "{plain}");
    options(&mut doc, "D1", json!({"zones": true}));
    let (file, choice) = save(&mut doc, "Zoned");
    assert_eq!(file["zones"], true);
    let listed = query(
        &doc,
        json!({"query": "drawing_templates", "project": project}),
    );
    let mut template = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == choice)
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    template.as_object_mut().unwrap().remove("choice");
    let second = command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": template}),
    );
    let second = second["drawing"].as_str().unwrap().to_owned();
    assert_eq!(texts(&sheet(&doc, &second), "zones").len(), 28);
    std::fs::remove_dir_all(&folder).ok();
    // The design keeps them.
    let kept = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(texts(&sheet(&kept, "D1"), "zones").len(), 28);

    // Without the frame there are none, nor when it is drawn again.
    options(&mut doc, "D1", json!({"show_frame": false}));
    let bare = sheet(&doc, "D1");
    assert_eq!(bare["template"]["zones"], false);
    assert!(items(&bare, "zones").is_empty() && items(&bare, "frame").is_empty());
    options(&mut doc, "D1", json!({"show_frame": true}));
    assert_eq!(sheet(&doc, "D1")["template"]["zones"], false);
}

#[test]
fn a_label_names_the_zone_of_the_circle_and_the_line_and_follows_them() {
    let mut doc = drawing("iso");
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
             "line": [[95, 105], [95, 135]], "at": [250, 120]},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
             "center": [115, 125], "radius": 6, "at": [200, 220]},
        ]),
    );
    let labels = |doc: &Document<MockKernel>| texts(&sheet(doc, "D1"), "view-label");
    let plain = ["SECTION A-A", "DETAIL B (2:1)"];
    let show = |doc: &mut Document<MockKernel>, view: u64, on: bool| {
        command(
            doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view, "show_zone": on}),
        );
    };
    // Off, and on while the sheet has no zones: the labels as ever.
    assert_eq!(labels(&doc), plain);
    assert!(!doc.to_json().contains("show_zone"));
    show(&mut doc, 2, true);
    show(&mut doc, 3, true);
    assert_eq!(labels(&doc), plain);
    assert!(view(&doc, 3)["zone"].is_null());
    // The zones on, the options off: as ever too.
    options(&mut doc, "D1", json!({"zones": true}));
    show(&mut doc, 2, false);
    assert_eq!(labels(&doc), ["SECTION A-A", "DETAIL B (2:1) (SHEET 1 D3)"]);
    show(&mut doc, 2, true);
    assert_eq!(
        labels(&doc),
        ["SECTION A-A (SHEET 1 D2)", "DETAIL B (2:1) (SHEET 1 D3)"]
    );
    // Its label's box is as wide as it is drawn; the label its panel edits
    // is without the zone.
    let detail = view(&doc, 3);
    assert_eq!(detail["label"], "DETAIL B (2:1)");
    assert_eq!(
        (&detail["show_zone"], &detail["zone"]),
        (&json!(true), &json!("D3"))
    );
    let wide =
        |v: &Value| v["label_box"][1][0].as_f64().unwrap() - v["label_box"][0][0].as_f64().unwrap();
    assert!(wide(&detail) > 60.0, "{detail}");
    // In the files as on the sheet.
    assert_eq!(
        written(&mut doc, "D1", "SECTION A-A (SHEET 1 D2)"),
        [1, 1, 1, 1]
    );
    // The circle moved to the next field.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 3, "center": [100, 125]}),
    );
    assert_eq!(labels(&doc)[1], "DETAIL B (2:1) (SHEET 1 D2)");
    // The parent moved up and to the right: both follow.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [50, 50]}),
    );
    assert_eq!(
        labels(&doc),
        ["SECTION A-A (SHEET 1 C3)", "DETAIL B (2:1) (SHEET 1 C3)"]
    );
    // A label of the user's own names it too.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 3, "label": "BOSS"}),
    );
    assert_eq!(labels(&doc)[1], "BOSS (SHEET 1 C3)");
    // The parent hidden: no circle and no line to find.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "hidden": true}),
    );
    assert_eq!(labels(&doc), ["SECTION A-A", "BOSS"]);
    // Only a section and a detail have a zone to name.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "show_zone": true}),
    );
    assert!(error.contains("only a section or a detail view"), "{error}");
}
