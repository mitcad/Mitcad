// SPDX-License-Identifier: MIT
//! The drawing panel's defaults without a selection (mitcad#5543): what
//! new entities take, read from `drafting_layers`' `variables` and set by
//! `drafting_set_variables` in one undo step, checked as the command
//! line's Variable checks it; a line drawn next takes them, and its type
//! is named for the Properties section's type filter.

use serde_json::{Value, json};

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
        Ok(answer) => panic!("{command} answered {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn variables(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drafting_layers", "drawing": "D1"}))["variables"].clone()
}

#[test]
fn the_defaults_are_read_set_in_one_step_and_taken_by_a_new_line() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let before = variables(&doc);
    for (name, shown) in [
        ("CLAYER", "0"),
        ("CECOLOR", "ByLayer"),
        ("CELTYPE", "ByLayer"),
        ("CELTSCALE", "1"),
        ("CELWEIGHT", "ByLayer"),
        ("CETRANSPARENCY", "ByLayer"),
        ("TEXTSTYLE", "Standard"),
        ("DIMSTYLE", "Standard"),
        ("CPLOTSTYLE", "ByColor"),
    ] {
        assert_eq!(before[name], shown, "{name}: {before}");
    }
    assert!(before["TEXTSIZE"].is_string(), "{before}");

    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_set_variables", "drawing": "D1",
               "variables": {"clayer": "Walls", "CECOLOR": "Red", "CELWEIGHT": "0.35 mm",
                             "CETRANSPARENCY": "40", "CELTYPE": "HIDDEN", "CELTSCALE": "2"}}),
    );
    assert_eq!(answer["variables"]["CECOLOR"], "Red", "{answer}");
    assert_eq!(answer["variables"]["CLAYER"], "Walls", "{answer}");
    let after = variables(&doc);
    assert_eq!(after["CELWEIGHT"], "0.35 mm");
    assert_eq!(after["CETRANSPARENCY"], "40");
    assert_eq!(after["CELTYPE"], "HIDDEN");
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert_eq!(layers["current"], "Walls");
    assert_eq!(layers["new_rgb"], "#ff0000");
    assert_eq!(layers["new_color"], 1);
    // The change is one undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(variables(&doc)["CECOLOR"], "ByLayer");
    assert_eq!(variables(&doc)["CLAYER"], "0");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(variables(&doc)["CECOLOR"], "Red");

    // One refused sets none.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_set_variables", "drawing": "D1",
               "variables": {"CECOLOR": "Blue", "CELWEIGHT": "0.33"}}),
    );
    assert!(why.contains("CELWEIGHT"), "{why}");
    assert_eq!(variables(&doc)["CECOLOR"], "Red");
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_set_variables", "drawing": "D1", "variables": {}}),
    );
    assert!(why.contains("a variable at least"), "{why}");

    // A line drawn next takes them.
    for text in ["line", "0,0", "@50,0"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "all"}),
    );
    let line = query(
        &doc,
        json!({"query": "drafting_properties", "drawing": "D1", "selected": true}),
    );
    assert_eq!(line["count"], 1, "{line}");
    assert_eq!(line["layer"], "Walls", "{line}");
    assert_eq!(line["color_name"], "Red", "{line}");
    assert_eq!(line["linetype"], "HIDDEN", "{line}");
    assert_eq!(line["lineweight_name"], "0.35 mm", "{line}");
    assert_eq!(line["linetype_scale"], 2.0, "{line}");
    assert_eq!(line["transparency_name"], "40", "{line}");
    // Its type named as Quick Select names it, for the type filter.
    assert_eq!(
        line["types"],
        json!([{"type": "LINE", "name": "Line", "count": 1}]),
        "{line}"
    );
}
