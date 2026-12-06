// SPDX-License-Identifier: MIT
//! A title block's `{release}` field (mitcad#3548): the release of the
//! version history that the design shown is, as the application binds it
//! to the saved state (`set_version_release`); blank for a design with
//! unsaved changes, after any change and with none bound; beside the
//! drawing's own revision, on the sheet and in its exported files. The
//! built-in templates have no such field.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// A release name that nothing else on a sheet has.
const RELEASE: &str = "REL-2026-A";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A title block field's text by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Bracket"}),
    );
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A fresh folder of the test's own beside the test program.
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

/// A block with a drawing whose ISO title block has a RELEASE field in
/// place of the drawing number.
fn released_drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "20 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    let templates = query(&doc, json!({"query": "drawing_templates"}))["templates"].clone();
    let iso = templates
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "iso")
        .unwrap();
    // The built-in template has no release field: it is opted into.
    assert!(!iso.to_string().contains("{release}"), "{iso}");
    let mut ours = iso.clone();
    ours["id"] = json!("ours");
    ours["name"] = json!("Ours");
    ours["library"] = json!("user");
    ours.as_object_mut().unwrap().remove("choice");
    ours["title_block"]["fields"][1]["label"] = json!("RELEASE");
    ours["title_block"]["fields"][1]["text"] = json!("{release}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "template": ours}),
    );
    doc
}

#[test]
fn the_release_field_shows_the_release_bound_to_the_saved_state() {
    let mut doc = released_drawing();
    assert_eq!(field(&doc, "RELEASE"), "", "none bound");
    // Unsaved changes: no release's content.
    let answer = command(
        &mut doc,
        json!({"cmd": "set_version_release", "release": RELEASE}),
    );
    assert_eq!(answer["release"], Value::Null, "{answer}");
    assert_eq!(field(&doc, "RELEASE"), "");

    // Saved, then bound: shown, beside the drawing's own revision.
    command(&mut doc, json!({"cmd": "mark_saved"}));
    let undo_before = query(&doc, json!({"query": "document"}))["undo"].clone();
    let answer = command(
        &mut doc,
        json!({"cmd": "set_version_release", "release": RELEASE}),
    );
    // The answer's own fields (every command's answer adds `error` and
    // `recomputed`).
    assert_eq!(
        (&answer["changed"], &answer["release"]),
        (&json!(true), &json!(RELEASE)),
        "{answer}"
    );
    assert_eq!(field(&doc, "RELEASE"), RELEASE);
    assert_eq!(field(&doc, "REV"), "-");
    // Binding it changes nothing to save and makes no undo step.
    assert!(!doc.is_modified());
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        undo_before
    );
    let again = command(
        &mut doc,
        json!({"cmd": "set_version_release", "release": RELEASE}),
    );
    assert_eq!(again["changed"], false);

    // In the exported files too.
    let dir = own_folder("release-field");
    for name in ["sheet.svg", "sheet.dxf"] {
        let path = dir.join(name);
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy(),
                   "title": "Bracket"}),
        );
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        assert!(text.contains(RELEASE), "{name}");
        assert!(text.contains("RELEASE"), "{name}");
    }

    // A change of the design: no release's content any more; undone, the
    // same state is the release again.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "height", "value": "25 mm"}),
    );
    assert_eq!(field(&doc, "RELEASE"), "", "in development");
    let path = dir.join("changed.svg");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy(),
               "title": "Bracket"}),
    );
    let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    assert!(
        !text.contains(RELEASE),
        "a changed design's export has no release"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(field(&doc, "RELEASE"), RELEASE);

    // The drawing's revision stays its own: a new one is a change of the
    // design, which no release has.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_revision", "drawing": "D1", "description": "First issue"}),
    );
    assert_eq!(field(&doc, "REV"), "A");
    assert_eq!(field(&doc, "RELEASE"), "");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(field(&doc, "RELEASE"), RELEASE);

    // Cleared: blank.
    let cleared = command(
        &mut doc,
        json!({"cmd": "set_version_release", "release": null}),
    );
    assert_eq!(
        (&cleared["changed"], &cleared["release"]),
        (&json!(true), &Value::Null),
        "{cleared}"
    );
    assert_eq!(field(&doc, "RELEASE"), "");
    std::fs::remove_dir_all(&dir).ok();
}
