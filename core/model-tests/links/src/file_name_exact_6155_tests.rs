// SPDX-License-Identifier: MIT
//! The computed File name keeps the file's name exactly as it is on disk
//! (mitcad#6155, a follow-up of mitcad#6006) on the mock kernel: spaces at
//! its start and end, several dots, a `.mitcad` before the extension and
//! symbols, for the design given, saved, saved as and opened.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::{FileFormat, SaveStamp};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Names every platform's file system takes, without the extension.
const NAMES: [&str; 5] = [
    " BR-100 bracket",
    "BR-100 bracket ",
    "A.mitcad",
    "BR-1.2.3 rev.B",
    "#7 (50%) & Ø8+_=@!",
];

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

/// The text a component's Property Sets show for a property, none without
/// it.
fn shown(doc: &Document<MockKernel>, component: &str, set: &str, key: &str) -> Option<String> {
    let answer = query(
        doc,
        json!({"query": "property_sets", "computed": true, "component": component}),
    );
    let named = |list: &Value, field: &str, name: &str| {
        list.as_array()?.iter().find(|v| v[field] == name).cloned()
    };
    let group = named(&answer["levels"][0]["sets"], "name", set)?;
    let property = named(&group["properties"], "key", key)?;
    Some(property["text"].as_str().unwrap().to_owned())
}

/// Checks a component's File name and its Part number `{File name}`.
fn check(doc: &Document<MockKernel>, component: &str, name: &str, when: &str) {
    let file_name = shown(doc, component, "Computed", "File name");
    assert_eq!(file_name.as_deref(), Some(name), "{when}");
    let part_number = shown(doc, component, "Identity", "Part number");
    assert_eq!(part_number.as_deref(), Some(name), "{when}: Part number");
}

/// A design of one plate whose Part number is `{File name}`.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "set_property", "owner": "C0", "set": "Identity",
             "key": "Part number", "value": "{File name}"},
        ]),
    );
    doc
}

fn stamp() -> SaveStamp {
    SaveStamp {
        time: "2026-12-22T09:00:00Z".to_owned(),
        by: "tester".to_owned(),
        with: "MitCad 9.8.7".to_owned(),
    }
}

#[test]
fn the_designs_file_name_is_exactly_the_name_on_disk() {
    let dir = unique_temp_dir("6155-exact-file-name");
    let mut doc = plate();
    let mut previous = dir.join("First.mitcad");
    doc.save_file_stamped(&previous, FileFormat::Single, &stamp())
        .unwrap();
    for name in NAMES {
        // Given by the application, which left the extension out.
        let answer = command(&mut doc, json!({"cmd": "set_file_name", "name": name}));
        assert_eq!(answer["file_name"], name);
        check(&doc, "C0", name, "given");

        // Saved, over a name given before.
        command(&mut doc, json!({"cmd": "set_file_name", "name": "Before"}));
        let file = dir.join(format!("{name}.mitcad"));
        doc.save_file_stamped(&file, FileFormat::Single, &stamp())
            .unwrap();
        check(&doc, "C0", name, "saved");

        // Saved as.
        command(&mut doc, json!({"cmd": "set_file_name", "name": "Before"}));
        doc.save_file_as_previewed(&previous, &file, FileFormat::Single, &stamp(), None)
            .unwrap();
        check(&doc, "C0", name, "saved as");

        // Opened.
        let opened = Document::load_design(&file, MockKernel::default()).unwrap();
        check(&opened, "C0", name, "opened");
        previous = file;
    }

    // An empty name and one of spaces only: none.
    for name in ["", "   "] {
        let answer = command(&mut doc, json!({"cmd": "set_file_name", "name": name}));
        assert_eq!(answer["file_name"], Value::Null, "“{name}”");
        assert_eq!(shown(&doc, "C0", "Computed", "File name"), None, "“{name}”");
    }
}
