// SPDX-License-Identifier: MIT
//! `export_quote_package` (mitcad#2043) on the mock kernel: a Zip with a
//! STEP file of each body in millimetres, named after the body, the
//! drawings that show only bodies that are sent, and a sheet-metal body's
//! Flat Pattern; what a service cannot take refused in words, with nothing
//! written; nothing changed in the design. The real kernel's Zip is the UI
//! test's (`ui-send-to-service-test.sh`).

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::{BaseInput, ExportFormat, ImportBody, LengthUnit};
use mitcad_model::features::SketchPlane;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::{MockKernel, MockShape, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn try_command(doc: &mut Document<MockKernel>, command: &Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Document<MockKernel>, given: Value) -> Value {
    try_command(doc, &given).unwrap_or_else(|e| panic!("{given}: {e}"))
}

/// A document whose kernel makes the files it writes, of this many bytes.
fn document(bytes: usize) -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().written_file_bytes.set(Some(bytes));
    doc
}

/// A box as a new body with this name; its uid.
fn block(doc: &mut Document<MockKernel>, x: f64, name: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
               "length": 30, "width": 20, "height": 10, "operation": "new_body"}}),
    );
    let body = format!("{}.b0", added["uid"].as_str().unwrap());
    command(
        doc,
        json!({"cmd": "rename_body", "uid": body, "name": name}),
    );
    body
}

/// A base view of these bodies on a sheet of a drawing.
fn view(doc: &mut Document<MockKernel>, drawing: &str, sheet: usize, bodies: &[&str]) {
    let bodies: Vec<Value> = bodies.iter().map(|b| json!({"body": b})).collect();
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": drawing, "sheet": sheet, "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1",
               "subject": {"type": "bodies", "bodies": bodies}}),
    );
}

fn package(zip: &Path, bodies: &[&str]) -> Value {
    json!({"cmd": "export_quote_package", "path": zip.to_str().unwrap(), "bodies": bodies,
           "max_bytes": 100_000_000})
}

fn names(answer: &Value) -> Vec<&str> {
    answer["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect()
}

fn unpacked(zip: &Path) -> mitcad_zip::Archive {
    mitcad_zip::Archive::new(std::fs::read(zip).unwrap()).unwrap()
}

/// The words a person reads of a refusal: before its places and detail.
fn shown(error: &str) -> &str {
    error.split("\n[placed: ").next().unwrap_or_default()
}

/// A refusal of the package; nothing was written.
fn refusal(doc: &mut Document<MockKernel>, zip: &Path, given: &Value) -> String {
    let error = try_command(doc, given).unwrap_err();
    assert!(!zip.exists(), "{given}: a Zip was written");
    error
}

#[test]
fn a_zip_has_each_body_s_step_file_and_its_own_drawings() {
    let mut doc = document(500);
    let bracket = block(&mut doc, 0.0, "Bracket");
    let lid = block(&mut doc, 100.0, "Lid/top");
    let other = block(&mut doc, 200.0, "Not sent");
    // D1: the bracket alone. D2: both bodies sent. D3: a sheet of the lid
    // and one of the body that is not sent. D4: the bracket beside that
    // body, on one sheet.
    for name in ["First", "Pair", "Parts", "Assembly"] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing", "name": name, "size": "A3"}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D3"}),
    );
    view(&mut doc, "D1", 0, &[&bracket]);
    view(&mut doc, "D2", 0, &[&bracket, &lid]);
    view(&mut doc, "D3", 0, &[&lid]);
    view(&mut doc, "D3", 1, &[&other]);
    view(&mut doc, "D4", 0, &[&bracket, &other]);
    let depth = doc.undo_depth();
    let folder = unique_temp_dir("quote-package-2043");
    let zip = folder.join("Bracket.zip");

    // A body given twice, by its uid and by its name, is one part.
    let answer = command(&mut doc, package(&zip, &[&bracket, &lid, "Bracket"]));
    assert_eq!(
        names(&answer),
        [
            "Bracket.step",
            "Lid-top.step",
            "Bracket.pdf",
            "Pair.pdf",
            "Lid-top.pdf"
        ],
        "{answer}"
    );
    let files = &answer["files"];
    assert_eq!(files[0]["kind"], "step");
    assert_eq!(files[0]["body"], json!(bracket));
    assert_eq!(files[2]["drawing"], "D1");
    assert!(files[2]["sheet"].is_null(), "every sheet of it");
    // The lid's sheet alone, not the one of the body that stays.
    assert_eq!(files[4]["drawing"], "D3");
    assert_eq!(files[4]["sheet"], 0);
    assert_eq!(
        answer["size"].as_u64().unwrap(),
        std::fs::metadata(&zip).unwrap().len()
    );

    // The Zip holds those files and nothing else.
    let archive = unpacked(&zip);
    let entries: Vec<&str> = archive.entries().iter().map(|e| e.name.as_str()).collect();
    assert_eq!(entries, names(&answer));
    assert_eq!(archive.read_by_name("Bracket.step").unwrap().len(), 500);
    for pdf in ["Bracket.pdf", "Pair.pdf", "Lid-top.pdf"] {
        assert!(archive.read_by_name(pdf).unwrap().starts_with(b"%PDF"));
    }

    // Two STEP files in millimetres, each of its own body; the folder they
    // were written into is gone.
    let written = doc.kernel().written.borrow().clone();
    let bodies: Vec<&str> = written.iter().map(|w| w.2[0].0.as_str()).collect();
    assert_eq!(bodies, ["Bracket", "Lid/top"]);
    for (path, format, of) in &written {
        assert_eq!((*format, of.len()), (ExportFormat::Step, 1));
        assert!(!Path::new(path).parent().unwrap().exists(), "{path}");
    }
    assert_eq!(
        *doc.kernel().write_units.borrow(),
        [LengthUnit::Millimeter, LengthUnit::Millimeter]
    );

    // Written over by the next one; no undo step.
    let one = command(&mut doc, package(&zip, &[&lid]));
    assert_eq!(names(&one), ["Lid-top.step", "Lid-top.pdf"]);
    assert_eq!(unpacked(&zip).entries().len(), 2);
    assert_eq!(doc.undo_depth(), depth);

    // A service without drawings gets none.
    let mut plain = package(&zip, &[&bracket]);
    plain["formats"] = json!(["step"]);
    assert_eq!(names(&command(&mut doc, plain)), ["Bracket.step"]);
    remove_temp(&folder);
}

#[test]
fn bodies_of_one_name_and_a_body_placed_twice_are_a_file_each() {
    let mut doc = document(100);
    let first = block(&mut doc, 0.0, "Plate");
    command(&mut doc, json!({"cmd": "create_component", "name": "Arm"}));
    let second = block(&mut doc, 0.0, "Plate");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "O1",
               "transform": {"translation": [0, 0, 50]}}),
    );
    // The second Plate's drawing takes the name of the second STEP file.
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    view(&mut doc, "D1", 0, &[&second]);
    let folder = unique_temp_dir("quote-package-2043-names");
    let zip = folder.join("Plates.zip");
    let answer = command(&mut doc, package(&zip, &[&first, &second]));
    assert_eq!(
        names(&answer),
        ["Plate.step", "Plate (2).step", "Plate (2).pdf"],
        "{answer}"
    );
    // One part to quote, however many times the design places it.
    for placements in doc.kernel().written_placements.borrow().iter() {
        assert!(placements.iter().all(|p| p.len() <= 1), "{placements:?}");
    }
    remove_temp(&folder);
}

#[test]
fn what_the_service_cannot_take_is_refused_in_words() {
    let mut doc = document(100);
    let solid = block(&mut doc, 0.0, "Block");
    let imported = |name: &str, history: &str| ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, 6),
        face_colors: Vec::new(),
    };
    doc.add_base_feature(BaseInput::new(vec![
        imported("Skin", "sheet"),
        imported("Scan", "mesh"),
    ]))
    .unwrap();
    let folder = unique_temp_dir("quote-package-2043-refused");
    let zip = folder.join("No.zip");

    let none: &[&str] = &[];
    let error = refusal(&mut doc, &zip, &package(&zip, none));
    assert_eq!(shown(&error), "select a body to send first");
    for (bodies, at_fault, words) in [
        (
            vec![solid.as_str(), "Skin"],
            "Skin",
            "a body to send is an open surface, and the service makes closed solids: thicken it \
             or stitch it closed first",
        ),
        (
            vec!["Scan", solid.as_str()],
            "Scan",
            "a body to send is a mesh, and the service makes solids: convert it to a solid first",
        ),
    ] {
        let error = refusal(&mut doc, &zip, &package(&zip, &bodies));
        assert_eq!(shown(&error), words);
        // Which body it is: its place for the view, its name for agents.
        assert!(error.contains("\"box\""), "{error}");
        assert!(error.contains(at_fault), "{error}");
    }
    // Not sheet metal.
    let mut sheet = package(&zip, &[&solid]);
    sheet["process"] = json!("sheet_metal");
    let error = refusal(&mut doc, &zip, &sheet);
    assert!(
        shown(&error).starts_with("a body to send is not sheet metal"),
        "{error}"
    );
    // Nothing was written on the way.
    assert!(doc.kernel().written.borrow().is_empty());

    // A Zip as large as the limit: the service takes smaller ones only.
    let size = command(&mut doc, package(&folder.join("Yes.zip"), &[&solid]))["size"]
        .as_u64()
        .unwrap();
    let mut limited = package(&zip, &[&solid]);
    limited["max_bytes"] = json!(size);
    let error = refusal(&mut doc, &zip, &limited);
    assert_eq!(
        shown(&error),
        "the Zip file would take 0.1 MB, and the service takes files under 0.1 MB: send fewer \
         bodies at a time"
    );
    limited["max_bytes"] = json!(size + 1);
    command(&mut doc, limited);
    assert!(zip.exists());

    // Not a Zip; no STEP among the formats.
    let step = folder.join("a.step");
    refusal(&mut doc, &step, &package(&step, &[&solid]));
    let bare = folder.join("b.zip");
    let mut no_step = package(&bare, &[&solid]);
    no_step["formats"] = json!(["pdf"]);
    refusal(&mut doc, &bare, &no_step);
    remove_temp(&folder);
}

#[test]
fn sheet_metal_goes_with_its_flat_pattern_in_millimetres() {
    let mut doc = document(100);
    let rules = json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
        "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
        "bend_relief": {"type": "round", "width": 1, "depth": 3},
        "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}});
    let rules = doc.add_feature(&def(rules), None).unwrap().uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let face = json!({"type": "sheet_face", "rules": rules,
                      "profiles": [{"sketch": sketch, "region": region}]});
    let uid = doc.add_feature(&def(face), None).unwrap().uid;
    let body = format!("{uid}.b0");
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": body, "name": "Tray"}),
    );
    // A design in inches: the file for the service stays in millimetres.
    doc.set_units(mitcad_model::expr::LengthUnit::Inch).unwrap();
    let folder = unique_temp_dir("quote-package-2043-sheet");
    let zip = folder.join("Tray.zip");
    let mut sheet = package(&zip, &[&body]);
    sheet["process"] = json!("sheet_metal");
    let answer = command(&mut doc, sheet);
    assert_eq!(names(&answer), ["Tray.step", "Tray.dxf"], "{answer}");
    assert_eq!(answer["files"][1]["kind"], "flat_pattern");
    let dxf = folder.join("Tray.dxf");
    std::fs::write(&dxf, unpacked(&zip).read_by_name("Tray.dxf").unwrap()).unwrap();
    let (min, max) = mitcad_dxf::read_file(&dxf).unwrap().bounds().unwrap();
    assert!((max.x - min.x - 40.0).abs() < 1e-6, "{min:?} {max:?}");
    assert!((max.y - min.y - 20.0).abs() < 1e-6, "{min:?} {max:?}");

    // The machining service takes the same body as a solid, without one.
    let machined = command(&mut doc, package(&zip, &[&body]));
    assert_eq!(names(&machined), ["Tray.step"]);
    remove_temp(&folder);
}
