// SPDX-License-Identifier: MIT
//! A page of the Notebook on a drawing's sheet (mitcad#8137), on the mock
//! kernel: a placed section follows its page, its heading and a parameter it
//! shows, and is in the PDF and DXF exports; what does not fit its frame is
//! told, not cut silently.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Doc, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn sheet(doc: &Doc) -> Value {
    let query = json!({"query": "drawing", "drawing": "D1", "sheet": 0});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["sheets"][0].clone()
}

fn entry(doc: &Doc, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The words the page `id` draws on the sheet, from the top down.
fn words(doc: &Doc, id: &Value) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .unwrap_or_else(|| panic!("nothing drawn for {id}"))["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// A folder of the test's own beside the test program.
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

fn exported(doc: &mut Doc, dir: &std::path::Path, file: &str) -> Vec<u8> {
    let path = dir.join(file);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    std::fs::read(&path).unwrap()
}

fn has(bytes: &[u8], needle: &str) -> bool {
    bytes
        .windows(needle.len())
        .any(|part| part == needle.as_bytes())
}

/// A drawing, the parameter `width` and a page of three sections, whose
/// second is on the sheet: the design and the annotation's id.
fn placed() -> (Doc, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "width", "value": "20 mm"},
            {"cmd": "add_drawing", "size": "A3", "template": "iso"},
            {"cmd": "add_page", "name": "Notes", "text":
             "# General\nBreak all edges.\n## Rib\nRib is ![[width]] wide.\n- [ ] weigh it\n\
              # Delivery\nIn one box."},
        ]),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "notebook_page",
               "at": [20, 250], "notebook_page": {"page": "N1", "section": "Rib"}}),
    );
    (doc, made["annotation"].clone())
}

#[test]
fn a_placed_section_follows_its_page_and_a_parameter_and_is_exported() {
    let (mut doc, id) = placed();
    assert_eq!(words(&doc, &id), ["Rib", "Rib is 20 mm wide.", "weigh it"]);
    let shown = entry(&doc, &id);
    assert_eq!(shown["type"], "notebook_page");
    assert_eq!(
        shown["notebook_page"]["headings"],
        json!(["General", "Rib", "Delivery"])
    );
    assert!(shown.get("overflows").is_none(), "{shown}");

    // The parameter, the page's words and the section's own heading.
    command(
        &mut doc,
        json!([
            {"cmd": "set_parameter", "name": "width", "expression": "25 mm"},
            {"cmd": "edit_page", "id": "N1", "find": "weigh it", "replace": "weigh it twice"},
            {"cmd": "edit_page", "id": "N1", "find": "## Rib", "replace": "## Foot"},
        ]),
    );
    let now = ["Foot", "Rib is 25 mm wide.", "weigh it twice"];
    assert_eq!(words(&doc, &id), now);
    assert_eq!(entry(&doc, &id)["notebook_page"]["section"], "Foot");

    // As the sheet has it, in the files too.
    let dir = own_folder("notebook-page");
    for file in ["page.pdf", "page.dxf", "page.svg"] {
        let bytes = exported(&mut doc, &dir, file);
        assert!(has(&bytes, "Rib is 25 mm wide."), "{file}");
        assert!(!has(&bytes, "In one box."), "{file}");
    }
    std::fs::remove_dir_all(&dir).ok();

    // Saved and read back, and moved and deleted as the other sheet texts.
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(words(&doc, &id), now);
    let before = entry(&doc, &id)["box"].clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "move": [5, -10]}),
    );
    let after = entry(&doc, &id)["box"].clone();
    for corner in 0..2 {
        for (axis, by) in [(0, 5.0), (1, -10.0)] {
            let at = |b: &Value| b[corner][axis].as_f64().unwrap();
            assert!((at(&after) - at(&before) - by).abs() < 1e-9);
        }
    }
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": id}),
    );
    let left = sheet(&doc)["annotations"].clone();
    assert!(left.as_array().is_none_or(Vec::is_empty), "{left}");
}

#[test]
fn what_does_not_fit_or_is_not_there_is_told() {
    let (mut doc, id) = placed();
    let edit = |doc: &mut Doc, page: Value| {
        command(
            doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "notebook_page": page}),
        )
    };
    // One line has room: the rest is left out, and the sheet says so.
    edit(&mut doc, json!({"size": [90, 10]}));
    let shown = entry(&doc, &id);
    assert_eq!(shown["overflows"], true, "{shown}");
    assert!(shown["warning"].as_str().unwrap().contains("frame"));
    let warnings = sheet(&doc)["warnings"].to_string();
    assert!(warnings.contains("page Notes"), "{warnings}");
    assert!(words(&doc, &id).len() < 3);
    // The whole page, in a frame it fits.
    edit(&mut doc, json!({"section": null, "size": [120, 100]}));
    assert!(entry(&doc, &id).get("overflows").is_none());
    assert_eq!(words(&doc, &id).len(), 7);

    // A section and a page that are not there are refused, not guessed.
    for page in [
        json!({"section": "Paint"}),
        json!({"page": "N9"}),
        json!({"size": [5, 60]}),
    ] {
        refused(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "notebook_page": page}),
        );
    }
    // A page deleted under it: the frame stays with a warning.
    command(&mut doc, json!({"cmd": "delete_page", "id": "N1"}));
    let shown = entry(&doc, &id);
    assert!(
        shown["warning"].as_str().unwrap().contains("Notebook"),
        "{shown}"
    );
    assert_eq!(words(&doc, &id), Vec::<String>::new());
}
