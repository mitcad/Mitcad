// SPDX-License-Identifier: MIT
//! The sketch's component in the `profiles` query (mitcad#3642, GitHub
//! mitcad/Mitcad#1234): the profile commands take a region by themselves
//! only of the active component's sketches, so every row says whose sketch
//! it is, `C0` for the root's. The reported case: a closed sketch in the
//! root and a newer one in a component that is not active.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

#[test]
fn each_profile_row_names_its_sketchs_component() {
    let mut doc = Document::new(MockKernel::default());
    // The root's rectangle (F1).
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 40, "height": 30}),
    );
    // A component made active, its own rectangle (F2), the newest sketch;
    // then the root active again, as in the report.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [100, 0],
               "width": 20, "height": 10}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let components = query(&doc, json!({"query": "components"}));
    assert_eq!(components["active"], "C0", "{components}");
    let profiles = query(&doc, json!({"query": "profiles"}));
    let rows = profiles.as_array().unwrap();
    assert_eq!(rows.len(), 2, "{profiles}");
    let root = rows.iter().find(|r| r["sketch"] == "F1").unwrap();
    assert_eq!(root["component"], "C0", "{profiles}");
    let other = rows.iter().find(|r| r["sketch"] == "F2").unwrap();
    assert_ne!(other["component"], "C0", "{profiles}");
    assert!(
        other["component"].as_str().unwrap().starts_with('C'),
        "{profiles}"
    );
    // The newest sketch is the other component's: the application's
    // automatic pick of the active component (ProfilePicks) passes it by.
    assert_eq!(rows.last().unwrap()["sketch"], "F2", "{profiles}");
    // A sketch's own rows, asked by name, say the same.
    let only = query(&doc, json!({"query": "profiles", "sketch": "F2"}));
    assert_eq!(only[0]["component"], other["component"], "{only}");
}
