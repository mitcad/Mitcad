// SPDX-License-Identifier: MIT
//! `drafting_match_properties` copies the special properties of the
//! command line's Match Properties too (mitcad#5324): a text's style and
//! height, a hatch's pattern and scale, each only between entities of
//! the kinds that have it, one undo step; the named ones no entity took
//! are said in the answer, never passed over in silence.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The model space's entity of a handle, as the JSON writes it.
fn entity(doc: &Document<MockKernel>, handle: &Value) -> Value {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no entity {handle}"))
        .clone()
}

/// A text style's handle by its name.
fn text_style(doc: &Document<MockKernel>, name: &str) -> Value {
    let list = query(
        doc,
        json!({"query": "drafting_text_styles", "drawing": "D1"}),
    );
    list["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no text style {name}: {list}"))["handle"]
        .clone()
}

/// A hatch of a square of 10 at `x`.
fn hatch(x: f64, pattern: &str, scale: f64) -> Value {
    json!({"type": "HATCH", "pattern": pattern, "pattern_type": 1, "scale": scale,
           "loops": [{"boundary": {"form": "polyline", "closed": true,
               "vertices": [{"at": [x, 0]}, {"at": [x + 10.0, 0]},
                            {"at": [x + 10.0, 10]}, {"at": [x, 10]}]}}]})
}

#[test]
fn text_and_hatch_properties_are_copied_through_the_json_command() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_text_style", "drawing": "D1", "name": "Notes"}),
    );
    let notes = text_style(&doc, "Notes");
    let standard = text_style(&doc, "Standard");
    assert_ne!(notes, standard);
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "TEXT", "at": [0, 0], "height": 5.0, "text": "Source",
             "style": notes, "width_factor": 0.8},
            {"type": "TEXT", "at": [0, 20], "height": 2.5, "text": "Target",
             "style": standard},
            hatch(50.0, "ANSI37", 2.0),
            hatch(70.0, "ANSI31", 1.0),
        ]}),
    );
    let h = added["handles"].as_array().unwrap().clone();
    let (text_from, text_to, hatch_from, hatch_to) = (&h[0], &h[1], &h[2], &h[3]);

    // Told nothing: the general properties only, as before.
    command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1",
               "source": text_from, "handles": [text_to]}),
    );
    let text = entity(&doc, text_to);
    assert_eq!(text["height"], 2.5, "{text}");
    assert_eq!(text["style"], standard, "{text}");

    // Text: the style, the height and the width factor; the text stays.
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1",
               "source": text_from, "handles": [text_to], "properties": ["text", "hatch"]}),
    );
    let text = entity(&doc, text_to);
    assert_eq!(text["style"], notes, "{text}");
    assert_eq!(text["height"], 5.0, "{text}");
    assert_eq!(text["width_factor"], 0.8, "{text}");
    assert_eq!(text["text"], "Target", "{text}");
    assert_eq!(answer["not_copied"], json!(["hatch"]), "{answer}");
    assert_eq!(
        undo_label(&doc),
        "Match the properties of an entity of the model space of Drawing1"
    );

    // Hatch: the pattern and the scale; the boundary stays.
    let before = entity(&doc, hatch_to);
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1",
               "source": hatch_from, "handles": [hatch_to], "properties": ["text", "hatch"]}),
    );
    let after = entity(&doc, hatch_to);
    assert_eq!(after["pattern"], "ANSI37", "{after}");
    assert_eq!(after["scale"], 2.0, "{after}");
    assert_eq!(after["loops"], before["loops"], "{after}");
    assert_eq!(answer["not_copied"], json!(["text"]), "{answer}");

    // One undo step each.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = entity(&doc, hatch_to);
    assert_eq!(undone["pattern"], "ANSI31", "{undone}");
    assert_eq!(entity(&doc, text_to)["height"], 5.0);
    command(&mut doc, json!({"cmd": "undo"}));
    let text = entity(&doc, text_to);
    assert_eq!(text["height"], 2.5, "{text}");
    assert_eq!(text["style"], standard, "{text}");

    // A mixed selection: each entity takes what its kind has, and
    // nothing is left unsaid.
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1",
               "source": hatch_from, "handles": [text_to, hatch_to],
               "properties": ["color", "hatch"]}),
    );
    assert!(answer.get("not_copied").is_none(), "{answer}");
    assert_eq!(entity(&doc, hatch_to)["pattern"], "ANSI37");
    assert_eq!(entity(&doc, text_to)["height"], 2.5);
}
