// SPDX-License-Identifier: MIT
//! A revision table added to a template that has none, its columns'
//! headings and widths, through `edit_drawing_title_block` (mitcad#5159,
//! GitHub #1698): a company's title block imported without a table gets
//! one, drawn above the block on the sheet and in the PDF, SVG, DXF and
//! DWG files once the drawing has a revision, kept in the design file, by
//! Save as Template… and by a new drawing made from that template; cleared
//! again, one step to undo; the headings and widths typed drawn and kept;
//! a table that does not fit refused; and Import Template… keeping a
//! drawing's own headings and column lines.

use serde_json::{Value, json};

use mitcad_dxf::{Drawing as Dxf, Geometry, Point2, Text, Units, WriteOptions, write_string};
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn line(d: &mut Dxf, a: [f64; 2], b: [f64; 2]) {
    d.push(
        "0",
        Geometry::Line {
            start: Point2::new(a[0], a[1]),
            end: Point2::new(b[0], b[1]),
        },
    );
}

fn rect(d: &mut Dxf, lo: [f64; 2], hi: [f64; 2]) {
    line(d, lo, [hi[0], lo[1]]);
    line(d, [hi[0], lo[1]], hi);
    line(d, hi, [lo[0], hi[1]]);
    line(d, [lo[0], hi[1]], lo);
}

fn text(d: &mut Dxf, at: [f64; 2], height: f64, content: &str) {
    d.push(
        "0",
        Geometry::Text(Text {
            position: Point2::new(at[0], at[1]),
            height,
            rotation: 0.0,
            content: content.to_owned(),
            ..Default::default()
        }),
    );
}

/// A company's A3 template as a drawing, as the report's: the sheet's
/// edge, a frame 20/10/10/10 and a 180 x 40 block in its lower right
/// corner (230 to 410 by 10 to 50) with the company's name, the title and
/// a REV cell, and no revision table above it.
fn company_without_table() -> Dxf {
    let mut d = Dxf::new(Units::Millimeters);
    rect(&mut d, [0.0, 0.0], [420.0, 297.0]);
    rect(&mut d, [20.0, 10.0], [410.0, 287.0]);
    rect(&mut d, [230.0, 10.0], [410.0, 50.0]);
    line(&mut d, [230.0, 30.0], [410.0, 30.0]);
    line(&mut d, [290.0, 10.0], [290.0, 50.0]);
    line(&mut d, [370.0, 10.0], [370.0, 30.0]);
    text(&mut d, [232.0, 37.0], 5.0, "ACME WORKS");
    text(&mut d, [292.0, 45.0], 2.0, "TITLE");
    text(&mut d, [292.0, 33.0], 4.0, "<Title>");
    text(&mut d, [372.0, 25.0], 2.0, "REV");
    d
}

fn dxf_bytes(d: &Dxf) -> Vec<u8> {
    write_string(d, &WriteOptions::default())
        .expect("a DXF")
        .into_bytes()
}

fn drawing(doc: &Document<MockKernel>, id: &Value) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": id, "title": "Bracket"}),
    )
}

/// The items of a sheet's group of this class.
fn items(sheet: &Value, class: &str) -> Vec<Value> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect()
}

/// The texts of a sheet's revision table, none without one.
fn table_texts(sheet: &Value) -> Vec<String> {
    items(sheet, "revision-table")
        .iter()
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// The x of a sheet's revision table's upright lines and outline, sorted.
fn table_columns(sheet: &Value) -> Vec<f64> {
    let mut xs = Vec::new();
    for item in items(sheet, "revision-table") {
        if let Some(l) = item["line"].as_array() {
            let (a, b) = (l[0][0].as_f64().unwrap(), l[1][0].as_f64().unwrap());
            if (a - b).abs() < 1e-9 {
                xs.push(a);
            }
        }
        if let Some(p) = item["polyline"].as_array() {
            xs.push(p[0][0].as_f64().unwrap());
            xs.push(p[1][0].as_f64().unwrap());
        }
    }
    xs.sort_by(f64::total_cmp);
    xs
}

/// The bottom of a sheet's revision table's outline.
fn table_bottom(sheet: &Value) -> f64 {
    items(sheet, "revision-table")
        .iter()
        .find_map(|i| i["polyline"][0][1].as_f64())
        .expect("the revision table's outline")
}

/// The texts of an exported DXF or DWG drawing.
fn file_texts(drawing: &mitcad_dxf::Drawing) -> Vec<String> {
    drawing
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn a_revision_table_is_added_to_a_template_without_one() {
    let mut doc = Document::new(MockKernel::default());
    let files = own_folder("revision-table-files");
    let project = own_folder("revision-table-project");
    let folder = project.to_string_lossy().into_owned();
    let source = files.join("company.dxf");
    std::fs::write(&source, dxf_bytes(&company_without_table())).unwrap();

    // The company's block imported: no revision table, as reported.
    let imported = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": source.to_string_lossy(),
               "library": "project", "project": folder}),
    );
    let listed = query(
        &doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let mut ours = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == imported["choice"])
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    assert!(ours.get("revision_table").is_none(), "{ours}");
    ours.as_object_mut().unwrap().remove("choice");
    let added = command(&mut doc, json!({"cmd": "add_drawing", "template": ours}));
    let id = added["drawing"].clone();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_revision", "drawing": id, "description": "First release",
               "author": "JD"}),
    );
    let answer = drawing(&doc, &id);
    let sheet = &answer["sheets"][0];
    assert!(sheet["revision_table_layout"].is_null(), "{sheet}");
    assert!(sheet["template"]["revision_table"].is_null(), "{sheet}");
    assert!(table_texts(sheet).is_empty());

    // Edit Title Block's Revision table checked: the block as it is, the
    // table of four rows. One undo step.
    let layout = sheet["title_block_layout"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
               "revision_table": {"rows": 4}}),
    );
    assert_eq!(undo_label(&doc), "Edit title block of Sheet1 of Drawing1");
    let answer = drawing(&doc, &id);
    let sheet = &answer["sheets"][0];
    assert_eq!(sheet["revision_table_layout"], json!({"rows": 4}));
    assert_eq!(sheet["template"]["revision_table"], json!({"rows": 4}));
    let texts = table_texts(sheet);
    for expected in [
        "REV",
        "DESCRIPTION",
        "DATE",
        "BY",
        "A",
        "First release",
        "JD",
    ] {
        assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
    }
    // Above the block (its top at 50), across it: MitCad's columns.
    assert_eq!(table_bottom(sheet), 50.0);
    assert_eq!(table_columns(sheet), [230.0, 242.0, 358.0, 382.0, 410.0]);
    // The title block's fields as before.
    assert_eq!(sheet["title_block_layout"], layout);

    // The exported files draw it.
    let out = own_folder("revision-table-exports");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = out.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": id, "path": path.to_string_lossy()}),
        );
        path
    };
    let svg = std::fs::read_to_string(export(&mut doc, "sheet.svg")).unwrap();
    for t in ["DESCRIPTION", "First release"] {
        assert!(svg.contains(&format!(">{t}</text>")), "{t} in the SVG");
    }
    let pdf = String::from_utf8_lossy(&std::fs::read(export(&mut doc, "sheet.pdf")).unwrap())
        .into_owned();
    for t in ["DESCRIPTION", "First release"] {
        assert!(pdf.contains(t), "{t} in the PDF");
    }
    let dxf = mitcad_dxf::read_file(export(&mut doc, "sheet.dxf")).unwrap();
    let dwg_bytes = std::fs::read(export(&mut doc, "sheet.dwg")).unwrap();
    let dwg = mitcad_dwg::flat::drawing(&mitcad_dwg::read(&dwg_bytes).unwrap());
    for (what, file) in [("DXF", &dxf), ("DWG", &dwg)] {
        let texts = file_texts(file);
        for t in ["DESCRIPTION", "First release"] {
            assert!(texts.iter().any(|x| x == t), "{t} in the {what}: {texts:?}");
        }
    }

    // Kept in the design file, in the sheet's copy of its template.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["template"]["revision_table"],
        json!({"rows": 4})
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let reopened = drawing(&loaded, &id);
    assert_eq!(
        table_texts(&reopened["sheets"][0]),
        table_texts(&answer["sheets"][0])
    );

    // Save as Template… keeps it, and a new drawing made from that
    // template draws it once it has a revision.
    let saved = command(
        &mut doc,
        json!({"cmd": "save_drawing_template", "drawing": id, "library": "project",
               "name": "Company with revisions", "project": folder}),
    );
    let file: Value =
        serde_json::from_slice(&std::fs::read(saved["path"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(file["revision_table"], json!({"rows": 4}));
    let listed = query(
        &doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let mut with_table = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == saved["choice"])
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    with_table.as_object_mut().unwrap().remove("choice");
    let second = command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": with_table}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_revision", "drawing": second["drawing"],
               "description": "Second drawing"}),
    );
    let texts = table_texts(&drawing(&doc, &second["drawing"])["sheets"][0]);
    assert!(texts.iter().any(|t| t == "Second drawing"), "{texts:?}");

    // Cleared: no table; undone in one step, the table back.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
               "revision_table": null}),
    );
    let sheet = drawing(&doc, &id)["sheets"][0].clone();
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["template"];
    assert!(kept.get("revision_table").is_none(), "{kept}");
    assert!(sheet["revision_table_layout"].is_null());
    assert!(table_texts(&sheet).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    let sheet = drawing(&doc, &id)["sheets"][0].clone();
    assert_eq!(sheet["revision_table_layout"], json!({"rows": 4}));
    assert!(table_texts(&sheet).iter().any(|t| t == "First release"));

    // Left out, the table stays as it is.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
               "show_frame": false}),
    );
    let sheet = drawing(&doc, &id)["sheets"][0].clone();
    assert_eq!(sheet["revision_table_layout"], json!({"rows": 4}));
    std::fs::remove_dir_all(&files).ok();
    std::fs::remove_dir_all(&project).ok();
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn a_revision_tables_headings_and_widths_are_drawn_and_kept() {
    let mut doc = Document::new(MockKernel::default());
    let added = command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    let id = added["drawing"].clone();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_revision", "drawing": id, "description": "First release"}),
    );
    let before = drawing(&doc, &id)["sheets"][0].clone();
    // The built-in ISO table without columns: MitCad's, as before.
    assert_eq!(before["revision_table_layout"], json!({"rows": 4}));
    assert_eq!(table_columns(&before), [230.0, 242.0, 358.0, 382.0, 410.0]);
    let layout = before["title_block_layout"].clone();

    // A company's headings and widths, the description the rest, three
    // rows.
    let table = json!({"rows": 3, "columns": [
        {"heading": "REV.", "width": 15},
        {"heading": "CHANGE"},
        {"heading": "DATE", "width": 30},
        {"heading": "APPROVED", "width": 35}]});
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
               "revision_table": table}),
    );
    let sheet = drawing(&doc, &id)["sheets"][0].clone();
    let texts = table_texts(&sheet);
    for expected in ["REV.", "CHANGE", "DATE", "APPROVED", "First release"] {
        assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
    }
    assert!(!texts.iter().any(|t| t == "DESCRIPTION"), "{texts:?}");
    assert_eq!(table_columns(&sheet), [230.0, 245.0, 345.0, 375.0, 410.0]);
    // The views keep clear of three rows and the header now.
    assert_eq!(table_bottom(&sheet), 46.0);

    // Kept in the design file as typed.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["template"]["revision_table"]["columns"][3],
        json!({"heading": "APPROVED", "width": 35.0})
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        table_columns(&drawing(&loaded, &id)["sheets"][0]),
        table_columns(&sheet)
    );

    // The description's width given: the table as wide as its columns,
    // its right edge on the block's.
    let narrow = json!({"rows": 3, "columns": [
        {"heading": "REV.", "width": 15},
        {"heading": "CHANGE", "width": 60},
        {"heading": "DATE", "width": 30},
        {"heading": "APPROVED", "width": 35}]});
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
               "revision_table": narrow}),
    );
    let sheet = drawing(&doc, &id)["sheets"][0].clone();
    assert_eq!(table_columns(&sheet), [270.0, 285.0, 345.0, 375.0, 410.0]);

    // Refused, the sheet as it was: rows out of range, three columns, a
    // width of none, a table wider than the frame.
    let undo = undo_label(&doc);
    for (bad, message) in [
        (json!({"rows": 0}), "1 to 50 rows"),
        (json!({"rows": 51}), "1 to 50 rows"),
        (
            json!({"rows": 2, "columns": [{"heading": "A"}, {"heading": "B"}, {"heading": "C"}]}),
            "four columns",
        ),
        (
            json!({"rows": 2, "columns": [{"heading": "A", "width": 0}, {"heading": "B"},
                                          {"heading": "C"}, {"heading": "D"}]}),
            "more than 0",
        ),
        (
            json!({"rows": 2, "columns": [{"heading": "A"}, {"heading": "B", "width": 600},
                                          {"heading": "C"}, {"heading": "D"}]}),
            "does not fit in its frame",
        ),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": layout,
                   "revision_table": bad}),
        );
        assert!(error.contains(message), "{error}");
    }
    assert_eq!(undo_label(&doc), undo);
    assert_eq!(
        drawing(&doc, &id)["sheets"][0]["revision_table_layout"]["columns"][1]["width"],
        60.0
    );
}

#[test]
fn import_template_keeps_a_drawings_own_revision_headings_and_columns() {
    // A table of three rows above the block, its header cut into four
    // columns by upright lines, its own headings in them.
    let mut d = company_without_table();
    for y in [55.0, 60.0, 65.0, 70.0] {
        line(&mut d, [230.0, y], [410.0, y]);
    }
    line(&mut d, [230.0, 50.0], [230.0, 70.0]);
    line(&mut d, [410.0, 50.0], [410.0, 70.0]);
    for x in [242.0, 350.0, 380.0] {
        line(&mut d, [x, 50.0], [x, 70.0]);
    }
    text(&mut d, [232.0, 51.0], 2.5, "REV");
    text(&mut d, [244.0, 51.0], 2.5, "DESCRIPTION OF CHANGE");
    text(&mut d, [352.0, 51.0], 2.5, "DATE");
    text(&mut d, [382.0, 51.0], 2.5, "APPR.");
    let files = own_folder("revision-columns-files");
    let source = files.join("company.dxf");
    std::fs::write(&source, dxf_bytes(&d)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let checked = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": source.to_string_lossy(),
               "library": "project", "project": files.to_string_lossy(), "save": false}),
    );
    assert_eq!(
        checked["template"]["revision_table"],
        json!({"rows": 3, "columns": [
            {"heading": "REV", "width": 12.0},
            {"heading": "DESCRIPTION OF CHANGE"},
            {"heading": "DATE", "width": 30.0},
            {"heading": "APPR.", "width": 30.0}]})
    );
    // Drawn with them on a sheet.
    let mut template = checked["template"].clone();
    template["library"] = json!("project");
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": template}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_revision", "drawing": added["drawing"],
               "description": "First release"}),
    );
    let sheet = drawing(&doc, &added["drawing"])["sheets"][0].clone();
    assert!(
        table_texts(&sheet)
            .iter()
            .any(|t| t == "DESCRIPTION OF CHANGE")
    );
    assert_eq!(table_columns(&sheet), [230.0, 242.0, 350.0, 380.0, 410.0]);
    std::fs::remove_dir_all(&files).ok();
}
