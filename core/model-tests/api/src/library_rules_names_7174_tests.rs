// SPDX-License-Identifier: MIT
//! The name of sheet rules copied from a library (mitcad#7174): the one
//! `default_feature_name` gives for the panel's name field is the one
//! `add_feature` gives the copy.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn asked(doc: &Doc, def: &Value, uid: Option<&str>) -> Value {
    let mut query = json!({"query": "default_feature_name", "def": def});
    if let Some(uid) = uid {
        query["uid"] = json!(uid);
    }
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Asks for the name of `def`, adds it and checks that the feature has it.
fn added_as_asked(doc: &mut Doc, def: &Value, wanted: &str) {
    let shown = asked(doc, def, None)["name"].clone();
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    assert_eq!(added["name"], shown, "{def}");
    assert_eq!(shown, wanted, "{def}");
}

fn aluminum() -> Value {
    json!({"type": "sheet_rules",
           "library_rules": {"library": "built_in", "id": "mitcad-aluminum-20"}})
}

fn values() -> Value {
    json!({"thickness": 1.5, "bend_radius": 2,
           "allowance": {"type": "k_factor", "k": 0.4},
           "reference_side": "front",
           "bend_relief": {"type": "round", "width": 1.5, "depth": 3.5},
           "corner_relief": {"type": "round", "width": 1.5, "depth": 3.5}})
}

fn plain() -> Value {
    let mut def = values();
    def["type"] = json!("sheet_rules");
    def
}

#[test]
fn the_default_name_of_library_rules_is_the_one_add_feature_gives() {
    let mut doc = Document::new(MockKernel::default());
    added_as_asked(&mut doc, &plain(), "SheetRules1");
    added_as_asked(&mut doc, &aluminum(), "Aluminum 2 mm");
    // The name taken: by a copy, then by any feature.
    added_as_asked(&mut doc, &aluminum(), "Aluminum 2 mm (2)");
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F1", "name": "Aluminum 2 mm (3)"}),
    );
    added_as_asked(&mut doc, &aluminum(), "Aluminum 2 mm (4)");
    // Rules of the design's own go on by their type.
    let by_type = asked(&doc, &json!({"type": "sheet_rules"}), None);
    assert_eq!(by_type, asked(&doc, &plain(), None));
    added_as_asked(&mut doc, &plain(), "SheetRules5");
}

#[test]
fn the_rules_of_a_project_are_asked_for_with_its_folder() {
    let project = unique_temp_dir("sheet-rules-default-name");
    let folder = project.to_string_lossy().into_owned();
    let mut doc = Document::new(MockKernel::default());
    let made = command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.new", "library": "project", "project": folder,
               "rules": {"name": "Shop 1.5", "rules": values()}}),
    );
    let shop = json!({"type": "sheet_rules", "library_rules":
        {"library": "project", "id": made["id"], "project": folder}});
    let depth = doc.undo_depth();
    assert_eq!(asked(&doc, &shop, None), json!({"name": "Shop 1.5"}));
    assert_eq!(doc.undo_depth(), depth, "asking changes nothing");
    added_as_asked(&mut doc, &shop, "Shop 1.5");
    // Rules that are not there have no name: refused, as the command is.
    let gone = json!({"type": "sheet_rules", "library_rules":
        {"library": "project", "id": "nowhere", "project": folder}});
    doc.query(&json!({"query": "default_feature_name", "def": gone}).to_string())
        .unwrap_err();
}

#[test]
fn a_copy_whose_name_is_taken_away_takes_the_library_s_again() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_feature", "def": aluminum()}));
    command(&mut doc, json!({"cmd": "add_feature", "def": aluminum()}));
    let edited = json!({"type": "sheet_rules"});
    // Both are default names, which stay.
    for (uid, name) in [("F1", "Aluminum 2 mm"), ("F2", "Aluminum 2 mm (2)")] {
        assert_eq!(
            asked(&doc, &edited, Some(uid)),
            json!({"name": name, "after_edit": name})
        );
    }
    command(
        &mut doc,
        json!({"cmd": "rename_feature", "uid": "F2", "name": "Lid"}),
    );
    assert_eq!(
        asked(&doc, &edited, Some("F2")),
        json!({"name": "Aluminum 2 mm (2)", "after_edit": "Lid"})
    );
    // Detached, it is one of the design's own.
    command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.detach", "feature": "F2"}),
    );
    assert_eq!(
        asked(&doc, &edited, Some("F2"))["name"],
        json!("SheetRules2")
    );
}
