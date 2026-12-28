// SPDX-License-Identifier: MIT
//! Tables' formats kept in the sheet template (mitcad#5676, GitHub #1780)
//! on the mock kernel: a Bill of Materials formatted on a sheet (its own
//! Portuguese headers, another column order, widths, Center alignment, Row
//! Height, Header Row Bottom, a Bold header, docked on the title block's
//! top) is kept by Save Format to Template, carried by Save as Template…
//! to a project's library, and a drawing of another design made with that
//! template starts its Bill of Materials with the same format and that
//! design's rows, also in its SVG, DXF and DWG files; the same for a Hole
//! Table and a Bend Table. Apply Template Format gives a table placed
//! before the template's format in one undo step; a template without
//! formats, and the built-in ones, behave and save as before.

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A table's settings without its place.
fn format_of(doc: &Document<MockKernel>, id: u64) -> Value {
    let mut table = annotation(doc, id)["table"].clone();
    table.as_object_mut().unwrap().remove("place");
    table
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A fresh folder of a test's own beside the test program in the build
/// tree, not in the system's temporary folder.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An assembly of two placements of `first` and one of `second`, its
/// drawing (an ISO A3 sheet) and the drawing's top view; `template` the
/// drawing's template (a built-in one's id or a template's data).
fn assembly(first: &str, second: &str, template: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let placed = command(&mut doc, json!({"cmd": "create_component", "name": first}))["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": placed,
               "transform": {"translation": [50, 0, 0]}}),
    );
    command(&mut doc, json!({"cmd": "create_component", "name": second}));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 40], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": template}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 170], "scale": "1:1"}),
    );
    doc
}

/// A table of this type on view 1 at `at`, with these settings (none:
/// as its sheet's template starts it).
fn add_table(doc: &mut Document<MockKernel>, kind: &str, at: [f64; 2], table: Value) -> u64 {
    let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                       "type": kind, "at": at});
    if !table.is_null() {
        c["table"] = table;
    }
    command(doc, c)["annotation"].as_u64().unwrap()
}

/// The sheet's template saved to the project's library as `name`, and
/// its data as `drawing_templates` lists it (without its `choice`), as
/// Create Drawing chooses it.
fn carried(
    doc: &mut Document<MockKernel>,
    project: &std::path::Path,
    name: &str,
) -> (Value, Value) {
    let folder = project.to_string_lossy().into_owned();
    let saved = command(
        doc,
        json!({"cmd": "save_drawing_template", "drawing": "D1", "library": "project",
               "project": folder, "name": name}),
    );
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(saved["path"].as_str().unwrap()).unwrap())
            .unwrap();
    let listed = query(
        doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let mut ours = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == saved["choice"])
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    ours.as_object_mut().unwrap().remove("choice");
    (file, ours)
}

/// The texts of an exported SVG, DXF and DWG of the drawing.
fn exported_texts(doc: &mut Document<MockKernel>, dir: &std::path::Path) -> [String; 3] {
    let svg = dir.join("sheet.svg");
    let dxf = dir.join("sheet.dxf");
    let dwg = dir.join("sheet.dwg");
    for path in [&svg, &dxf, &dwg] {
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
    }
    let file = mitcad_dwg::read(&std::fs::read(&dwg).unwrap()).unwrap();
    let texts: Vec<String> = mitcad_dwg::flat::drawing(&file)
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    [
        std::fs::read_to_string(&svg).unwrap(),
        String::from_utf8_lossy(&std::fs::read(&dxf).unwrap()).into_owned(),
        texts.join("\n"),
    ]
}

/// The reporter's Bill of Materials: Portuguese headers, the description
/// first, widths, Center alignment, Row Height, the header row at the
/// bottom in Bold, docked on the title block's top, letters 3 mm high.
fn formatted() -> Value {
    json!({"columns": ["description", "item", "quantity", "name", "Vendor"],
           "column_formats": {
               "item": {"align": "center", "header": "ITEM", "width": 12},
               "quantity": {"align": "center", "header": "QTD"},
               "name": {"header": "DENOMINAÇÃO", "width": 40},
               "description": {"header": "DESCRIÇÃO", "width": 50},
               "Vendor": {"header": "Fornecedor"}},
           "row_height": 8,
           "header_row": "bottom",
           "header_style": {"bold": true},
           "dock": {"outline": "title_block", "at": "top"}})
}

#[test]
fn a_bill_of_materials_format_goes_with_the_template_to_another_designs_drawing() {
    let mut first = assembly("Plate", "Pin", json!("iso"));
    let list = add_table(&mut first, "parts_list", [250.0, 280.0], formatted());
    command(
        &mut first,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "height": 3.0}),
    );
    let wanted = format_of(&first, list);
    assert_eq!(
        wanted["dock"],
        json!({"outline": "title_block", "at": "top"})
    );
    assert!(sheet(&first)["template"]["table_formats"]["parts_list"].is_null());

    // Save Format to Template: kept for a Bill of Materials in the
    // sheet's copy of its template, without its place; one undo step.
    let saved = command(
        &mut first,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": list}),
    );
    assert_eq!(saved["type"], "parts_list");
    assert_eq!(
        undo_label(&first),
        "Save table format to template of Sheet1 of Drawing1"
    );
    let mut kept = sheet(&first)["template"]["table_formats"]["parts_list"].clone();
    assert!(kept.get("place").is_none(), "{kept}");
    assert_eq!(kept["height"], 3.0);
    kept.as_object_mut().unwrap().remove("height");
    assert_eq!(kept, wanted);
    // The table itself is as it was.
    assert_eq!(format_of(&first, list), wanted);

    // Save as Template… to the project's library: the file keeps it.
    let project = own_folder("table-formats-project");
    let (file, ours) = carried(&mut first, &project, "Portuguese BOM");
    let in_file = &file["table_formats"]["parts_list"];
    assert_eq!(in_file["header_row"], "bottom", "{file}");
    assert!(in_file.get("place").is_none(), "{file}");
    assert!(file["table_formats"].get("hole_table").is_none());

    // A drawing of another design with that template: its Bill of
    // Materials starts with the format, its rows its own.
    let mut second = assembly("Bracket", "Bolt", ours);
    let other = add_table(&mut second, "parts_list", [60.0, 200.0], Value::Null);
    assert_eq!(format_of(&second, other), wanted);
    let entry = annotation(&second, other);
    assert_eq!(entry["height"], 3.0, "{entry}");
    let label = entry["label"].as_str().unwrap();
    assert!(
        label.contains("Bracket x2") && label.contains("Bolt x1") && !label.contains("Plate"),
        "{label}"
    );
    // Docked on the title block's top: the sheet works its place out.
    assert_eq!(entry["table"]["dock"]["outline"], "title_block");
    // What the tool's options give still wins over the format.
    let grouped = add_table(
        &mut second,
        "parts_list",
        [60.0, 250.0],
        json!({"levels": "parts"}),
    );
    let grouped = format_of(&second, grouped);
    assert_eq!(grouped["levels"], "parts");
    assert_eq!(grouped["columns"], wanted["columns"]);

    // Its files write what the sheet shows.
    let dir = own_folder("table-formats-export");
    for (what, text) in ["svg", "dxf", "dwg"]
        .iter()
        .zip(exported_texts(&mut second, &dir))
    {
        for shown in ["QTD", "Fornecedor", "Bracket", "Bolt"] {
            assert!(text.contains(shown), "{what}: {shown}");
        }
        assert!(!text.contains("Plate"), "{what}");
        // A header's accents as they are typed.
        if *what == "svg" {
            assert!(text.contains("DENOMINAÇÃO"), "{text}");
        }
    }
}

#[test]
fn a_hole_tables_and_a_bend_tables_formats_go_with_the_template_too() {
    // A hole table.
    let holes = |size: f64, template: Value| {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().box_holes.set(Some(size));
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
                {"cmd": "add_drawing", "size": "A3", "template": template},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
                 "at": [100, 150], "scale": "1:1"},
            ]),
        );
        doc
    };
    let mut first = holes(6.6, json!("iso"));
    let table = add_table(
        &mut first,
        "hole_table",
        [250.0, 270.0],
        json!({"columns": ["tag", "size", "x", "y"], "tags": "numbers", "origin": "model",
               "title": "FUROS (mm)", "header_row": "bottom",
               "column_formats": {"size": {"width": 25, "align": "center", "header": "Ø"}},
               "header_style": {"italic": true},
               "dock": {"outline": "frame", "at": "upper_right"}}),
    );
    let wanted = format_of(&first, table);
    command(
        &mut first,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": table}),
    );
    let project = own_folder("table-formats-holes");
    let (_, ours) = carried(&mut first, &project, "Holes");
    let mut second = holes(8.0, ours);
    let other = add_table(&mut second, "hole_table", [200.0, 200.0], Value::Null);
    assert_eq!(format_of(&second, other), wanted);
    let dir = own_folder("table-formats-holes-export");
    for text in exported_texts(&mut second, &dir) {
        assert!(text.contains("FUROS (mm)"));
    }

    // A bend table of a Flat Pattern view.
    let bends = |width: f64, template: Value| {
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!([
                {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
                  "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
                  "bend_relief": {"type": "round", "width": 1, "depth": 3},
                  "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": width, "height": 20},
                {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
                  "profiles": [{"sketch": "F2", "region": R}]}},
                {"cmd": "add_drawing", "size": "A3", "template": template},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
                 "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150],
                 "scale": "1:1"},
            ]),
        );
        doc
    };
    let mut first = bends(40.0, json!("iso"));
    let table = add_table(
        &mut first,
        "bend_table",
        [100.0, 120.0],
        json!({"columns": ["order", "angle", "radius", "direction"],
               "column_formats": {"angle": {"header": "ÂNGULO", "align": "right"}},
               "title": "DOBRAS", "row_height": 7, "header_style": {"bold": true}}),
    );
    let wanted = format_of(&first, table);
    command(
        &mut first,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": table}),
    );
    let project = own_folder("table-formats-bends");
    let (file, ours) = carried(&mut first, &project, "Bends");
    assert!(file["table_formats"].get("parts_list").is_none(), "{file}");
    let mut second = bends(60.0, ours);
    let other = add_table(&mut second, "bend_table", [100.0, 120.0], Value::Null);
    assert_eq!(format_of(&second, other), wanted);
    let dir = own_folder("table-formats-bends-export");
    for text in exported_texts(&mut second, &dir) {
        assert!(text.contains("DOBRAS"));
    }
}

#[test]
fn apply_template_format_gives_a_table_placed_before_the_templates_format() {
    let mut doc = assembly("Plate", "Pin", json!("iso"));
    let before = add_table(&mut doc, "parts_list", [60.0, 280.0], Value::Null);
    let original = annotation(&doc, before)["table"].clone();
    // No format kept yet: refused in words, nothing changes.
    let none = refused(
        &mut doc,
        json!({"cmd": "apply_drawing_table_format", "drawing": "D1", "annotation": before}),
    );
    assert!(
        none.contains("keeps no format for a Bill of Materials"),
        "{none}"
    );
    let gone = refused(
        &mut doc,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": 99}),
    );
    assert!(gone.contains("has no annotation 99"), "{gone}");

    let mut free = formatted();
    free.as_object_mut().unwrap().remove("dock");
    let source = add_table(&mut doc, "parts_list", [250.0, 280.0], free);
    command(
        &mut doc,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": source}),
    );
    // Saving the format changes no table already placed.
    assert_eq!(annotation(&doc, before)["table"], original);

    command(
        &mut doc,
        json!({"cmd": "apply_drawing_table_format", "drawing": "D1", "annotation": before}),
    );
    assert_eq!(
        undo_label(&doc),
        "Apply template format to Bill of Materials 1 of Drawing1"
    );
    assert_eq!(format_of(&doc, before), format_of(&doc, source));
    // A free format leaves the table free where it was.
    assert!(annotation(&doc, before)["table"].get("dock").is_none());

    // Undo restores it.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, before)["table"], original);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(format_of(&doc, before), format_of(&doc, source));

    // Choosing another template in Sheet… changes no table placed; its
    // new tables then start with MitCad's defaults.
    let applied = annotation(&doc, before)["table"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "template": "iso"}),
    );
    assert_eq!(annotation(&doc, before)["table"], applied);
    assert!(sheet(&doc)["template"]["table_formats"]["parts_list"].is_null());
    let plain = add_table(&mut doc, "parts_list", [60.0, 220.0], Value::Null);
    assert_eq!(format_of(&doc, plain), json!({}));
}

#[test]
fn templates_without_formats_behave_and_save_as_before() {
    let mut doc = assembly("Plate", "Pin", json!("iso"));
    // The built-in templates keep no formats.
    let listed = query(&doc, json!({"query": "drawing_templates"}));
    let built_in: Vec<&Value> = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["library"] == "builtin")
        .collect();
    assert!(built_in.len() >= 3, "{listed}");
    for t in built_in {
        assert!(t.get("table_formats").is_none(), "{t}");
    }
    assert_eq!(sheet(&doc)["template"]["table_formats"], json!({}));
    // A new table: MitCad's defaults, as before.
    let list = add_table(&mut doc, "parts_list", [250.0, 280.0], Value::Null);
    assert_eq!(format_of(&doc, list), json!({}));
    // Saved: no table_formats in the file.
    let project = own_folder("table-formats-none");
    let (file, ours) = carried(&mut doc, &project, "Plain");
    assert!(file.get("table_formats").is_none(), "{file}");
    assert!(ours.get("table_formats").is_none(), "{ours}");

    // A template's format with a place, or of columns its kind has not:
    // refused as a template.
    let mut placed = ours.clone();
    placed["table_formats"] = json!({"parts_list": {"place": [0, 0]}});
    let why = refused(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": placed}),
    );
    assert!(why.contains("has no place"), "{why}");
    let mut wrong = ours;
    wrong["table_formats"] = json!({"hole_table": {"columns": ["Vendor"]}});
    let why = refused(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": wrong}),
    );
    assert!(why.contains("hole_table format"), "{why}");

    // Edit Title Block's command replaces the formats when given.
    let layout = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]
        ["title_block_layout"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout,
               "table_formats": {"parts_list": {"columns": ["item", "name"], "height": 2.5}}}),
    );
    let kept = &sheet(&doc)["template"]["table_formats"]["parts_list"];
    assert_eq!(kept["columns"], json!(["item", "name"]));
    let next = add_table(&mut doc, "parts_list", [60.0, 220.0], Value::Null);
    assert_eq!(format_of(&doc, next), json!({"columns": ["item", "name"]}));
    assert_eq!(annotation(&doc, next)["height"], 2.5);
}
