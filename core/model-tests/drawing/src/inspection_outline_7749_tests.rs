// SPDX-License-Identifier: MIT
//! A dimension's inspection outline through the commands (mitcad#7749), on
//! the mock kernel: `inspection_outline` of `add_drawing_annotation` and
//! `edit_drawing_annotation` draws it around the value of a dimension of a
//! view and of one of what is drawn on the sheet, one undo step, redone,
//! saved and opened again; it numbers nothing and leaves the value and the
//! dimension beside it as they were; what is no dimension is refused one.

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// What the sheet draws of annotation `id`.
fn drawn(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_else(|| panic!("annotation {id} is not drawn"))
}

/// The arcs of annotation `id`, which has none but its outline's.
fn arcs(doc: &Document<MockKernel>, id: u64) -> usize {
    drawn(doc, id)
        .iter()
        .filter(|item| item.get("arc").is_some())
        .count()
}

/// An A3 sheet with a rectangle 159.337 wide drawn on it and two dimensions
/// of its width with deviations, the second outlined; and their ids.
fn drawing() -> (Document<MockKernel>, u64, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "rectangle", "points": [[60, 60], [219.337, 120]]}),
    );
    let mut add = |y: f64, outlined: bool| {
        let mut new = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
            "type": "linear", "picks": [[60, 90], [219.337, 91]], "at": [140, y],
            "tolerance": {"type": "deviations", "upper": 0.1, "lower": -0.1}});
        if outlined {
            new["inspection_outline"] = json!(true);
        }
        command(&mut doc, new)["annotation"].as_u64().unwrap()
    };
    let (plain, outlined) = (add(140.0, false), add(160.0, true));
    (doc, plain, outlined)
}

#[test]
fn an_inspection_outline_is_set_undone_and_kept_in_the_file() {
    let (mut doc, id, other) = drawing();
    let before = annotation(&doc, id);
    assert!(before.get("inspection_outline").is_none(), "{before}");
    assert_eq!((arcs(&doc, id), arcs(&doc, other)), (0, 2));
    let beside = drawn(&doc, other);

    let set = |on: bool| {
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "inspection_outline": on})
    };
    command(&mut doc, set(true));
    let after = annotation(&doc, id);
    assert_eq!(after["inspection_outline"], true, "{after}");
    assert_eq!(arcs(&doc, id), 2);
    // Its value and label, and the other dimension, as they were.
    for key in ["value", "label", "tolerance"] {
        assert_eq!(after[key], before[key], "{key}");
    }
    assert!(
        after.get("inspected").is_none(),
        "no inspection item: {after}"
    );
    assert_eq!(drawn(&doc, other), beside);

    // One undo step, and redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!((arcs(&doc, id), arcs(&doc, other)), (0, 2));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(arcs(&doc, id), 2);

    // Saved and opened: drawn the same.
    let saved = doc.to_json();
    let opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(drawn(&opened, id), drawn(&doc, id));

    // Off again: nothing left of it in the file.
    command(&mut doc, set(false));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": other,
               "inspection_outline": false}),
    );
    assert!(!doc.to_json().contains("inspection_outline"));

    // A note on the sheet takes none.
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "note", "picks": [[60, 120]], "at": [40, 150], "text": "CHECK"}),
    )["annotation"]
        .clone();
    let refused = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
                         "inspection_outline": true});
    assert!(doc.command(&refused.to_string()).is_err());
}
