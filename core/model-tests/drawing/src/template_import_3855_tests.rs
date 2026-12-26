// SPDX-License-Identifier: MIT
//! Import Template… (mitcad#3855): a company's title block drawn in a DXF
//! drawing, and the same drawing in a template file's zip archive, made
//! into a template of the project's library through
//! `import_drawing_template`; what it cannot keep listed before it is
//! saved; the template then chosen in Create Drawing (`add_drawing`) and in
//! Sheet… (`edit_drawing_sheet`), its frame, title block and mapped fields
//! drawn; files that hold no drawing refused in words with the library left
//! as it was, and a second import of the same name saved beside the first.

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

/// A company's A3 template as a drawing: the sheet's edge, a frame
/// 20/10/10/10, a 180 x 40 block with the company's name (fixed text), the
/// title, part number, scale and a field of the company's own (linked
/// texts under their labels), a revision table of three rows above it, a
/// logo's circle in the block and a zone mark outside it.
fn company_a3() -> Vec<u8> {
    let mut d = Dxf::new(Units::Millimeters);
    rect(&mut d, [0.0, 0.0], [420.0, 297.0]);
    rect(&mut d, [20.0, 10.0], [410.0, 287.0]);
    rect(&mut d, [230.0, 10.0], [410.0, 50.0]);
    line(&mut d, [230.0, 30.0], [410.0, 30.0]);
    line(&mut d, [290.0, 10.0], [290.0, 50.0]);
    line(&mut d, [350.0, 10.0], [350.0, 30.0]);
    text(&mut d, [232.0, 37.0], 5.0, "ACME WORKS");
    text(&mut d, [292.0, 45.0], 2.0, "TITLE");
    text(&mut d, [292.0, 33.0], 4.0, "<Title>");
    text(&mut d, [232.0, 25.0], 2.0, "PART NUMBER");
    text(&mut d, [232.0, 13.0], 3.5, "[Part Number]");
    text(&mut d, [292.0, 25.0], 2.0, "SCALE");
    text(&mut d, [352.0, 25.0], 2.0, "CHECKED");
    text(&mut d, [352.0, 13.0], 3.5, "<Checked By>");
    for y in [55.0, 60.0, 65.0, 70.0] {
        line(&mut d, [230.0, y], [410.0, y]);
    }
    line(&mut d, [230.0, 50.0], [230.0, 70.0]);
    line(&mut d, [410.0, 50.0], [410.0, 70.0]);
    text(&mut d, [232.0, 51.0], 2.5, "REV");
    text(&mut d, [250.0, 51.0], 2.5, "DESCRIPTION");
    d.push(
        "0",
        Geometry::Circle {
            center: Point2::new(270.0, 20.0),
            radius: 3.0,
        },
    );
    line(&mut d, [120.0, 287.0], [120.0, 297.0]);
    write_string(&d, &WriteOptions::default())
        .expect("a DXF")
        .into_bytes()
}

/// The files of a folder with their contents, sorted.
fn contents(folder: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        std::fs::read(e.path()).unwrap(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn drawing(doc: &Document<MockKernel>, id: &Value) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": id, "title": "Bracket"}),
    )
}

fn field<'a>(sheet: &'a Value, label: &str) -> &'a str {
    sheet["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {sheet}"))["text"]
        .as_str()
        .unwrap()
}

fn groups(sheet: &Value) -> Vec<String> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|g| g["class"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_template_drawing_is_imported_and_used_in_create_drawing_and_sheet() {
    let mut doc = Document::new(MockKernel::default());
    let files = own_folder("template-import-files");
    let project = own_folder("template-import-project");
    let folder = project.to_string_lossy().into_owned();
    let source = files.join("Company A3.dxf");
    std::fs::write(&source, company_a3()).unwrap();
    let path = source.to_string_lossy().into_owned();
    let depth = doc.undo_depth();

    // Checked first: the template and its notes, nothing written.
    let checked = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": path, "library": "project",
               "project": folder, "save": false}),
    );
    assert_eq!(checked["id"], "company-a3");
    assert_eq!(checked["template"]["name"], "Company A3");
    assert_eq!(checked["template"]["size"], "A3");
    assert_eq!(checked["template"]["revision_table"]["rows"], 3);
    // No New Dimension Color of its own (mitcad#6704).
    assert!(checked["template"].get("dimension_color").is_none());
    assert_eq!(checked["properties"], json!(["Checked By"]));
    let notes = checked["notes"].to_string();
    assert!(
        notes.contains("arcs, circles or curves in the title block"),
        "{notes}"
    );
    assert!(
        notes.contains("outside the frame and the title block"),
        "{notes}"
    );
    assert!(checked.get("path").is_none(), "{checked}");
    let library = project.join("print-library").join("drawing-templates");
    assert!(contents(&library).is_empty());

    // Saved to the project's library; the design does not change.
    let saved = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": path, "library": "project",
               "project": folder}),
    );
    assert_eq!(saved["choice"], "project:company-a3");
    assert!(std::path::Path::new(saved["path"].as_str().unwrap()).is_file());
    assert_eq!(doc.undo_depth(), depth);

    // Listed, and chosen in Create Drawing: its own size, its frame, title
    // block and mapped fields drawn.
    let listed = query(
        &doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let mut ours = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == "project:company-a3")
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    ours.as_object_mut().unwrap().remove("choice");
    let added = command(&mut doc, json!({"cmd": "add_drawing", "template": ours}));
    let answer = drawing(&doc, &added["drawing"]);
    let sheet = &answer["sheets"][0];
    assert_eq!(sheet["size"], "A3");
    assert_eq!(sheet["template"]["name"], "Company A3");
    let drawn = groups(sheet);
    assert!(drawn.iter().any(|g| g == "frame"), "{drawn:?}");
    assert!(drawn.iter().any(|g| g == "title-block"), "{drawn:?}");
    assert_eq!(field(sheet, "TITLE"), "Bracket");
    assert!(field(sheet, "PART NUMBER").is_empty());
    // The company's own field: the component's property, none here.
    assert_eq!(field(sheet, "CHECKED"), "");
    assert_eq!(field(sheet, ""), "ACME WORKS");

    // Chosen in Sheet… for a sheet of the ISO template.
    let iso = command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": iso["drawing"], "sheet": 0,
               "size": "A3", "template": ours}),
    );
    let answer = drawing(&doc, &iso["drawing"]);
    assert_eq!(answer["sheets"][0]["template"]["name"], "Company A3");
    assert_eq!(field(&answer["sheets"][0], "TITLE"), "Bracket");

    // A second import of the same name is saved beside the first, which
    // stays as it was.
    let before = contents(&library);
    let again = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": path, "library": "project",
               "project": folder}),
    );
    assert_eq!(again["choice"], "project:company-a3-2");
    let after = contents(&library);
    assert_eq!(after.len(), 2);
    assert!(after.contains(&before[0]));

    // The drawing in a template file's archive is read as well.
    let archive = files.join("Company A3.f2t");
    let drawing_bytes = company_a3();
    std::fs::write(
        &archive,
        mitcad_zip::stored_zip(&[("TitleBlock.dxf", drawing_bytes.as_slice())]),
    )
    .unwrap();
    let from_archive = command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": archive.to_string_lossy(),
               "save": false}),
    );
    assert_eq!(from_archive["template"]["size"], "A3");
    std::fs::remove_dir_all(&files).ok();
    std::fs::remove_dir_all(&project).ok();
}

#[test]
fn files_without_a_drawing_are_refused_and_the_library_stays() {
    let mut doc = Document::new(MockKernel::default());
    let files = own_folder("template-import-refused");
    let project = own_folder("template-import-refused-project");
    let folder = project.to_string_lossy().into_owned();
    let good = files.join("Ours.dxf");
    std::fs::write(&good, company_a3()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": good.to_string_lossy(),
               "library": "project", "project": folder}),
    );
    let library = project.join("print-library").join("drawing-templates");
    let before = contents(&library);
    assert_eq!(before.len(), 1);

    // A template file whose title block is in a form MitCad does not
    // know, a file that is no drawing, a damaged archive, a missing file.
    let opaque = files.join("Ours.f2t");
    std::fs::write(
        &opaque,
        mitcad_zip::stored_zip(&[("Data.bin", [7u8, 1, 2, 3].as_slice())]),
    )
    .unwrap();
    let text = files.join("Ours.txt");
    std::fs::write(&text, "a note, no drawing").unwrap();
    let cut = files.join("Cut.f2t");
    std::fs::write(&cut, b"PK\x03\x04\x14\x00").unwrap();
    for (file, words) in [
        (&opaque, "stored in a form MitCad does not know"),
        (&text, "it is no DWG or DXF drawing"),
        (&cut, "damaged archive"),
        (&files.join("Missing.f2t"), "could not be opened"),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "import_drawing_template", "path": file.to_string_lossy(),
                   "library": "project", "project": folder, "name": "Ours"}),
        );
        assert!(error.contains(words), "{}: {error}", file.display());
    }
    assert_eq!(contents(&library), before);
    // Saving needs a library.
    let error = refused(
        &mut doc,
        json!({"cmd": "import_drawing_template", "path": good.to_string_lossy()}),
    );
    assert!(error.contains("library"), "{error}");
    std::fs::remove_dir_all(&files).ok();
    std::fs::remove_dir_all(&project).ok();
}
