// SPDX-License-Identifier: MIT
//! The user's hatch pattern file (mitcad#4746) through the JSON commands:
//! `drafting_hatch_patterns` reads a `.pat` file, says each line it cannot
//! read in words, and Hatch typed on `drafting_command_line` then fills an
//! area with one of its patterns, a custom pattern.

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

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

/// The pattern file's pattern: a name no other test uses, as the user's
/// patterns are the application's.
const NAME: &str = "MITCAD_TEST_BRICKS_4746";

#[test]
fn the_users_pattern_file_gives_a_pattern_hatch_takes() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [100, 0], "end": [100, 60]},
            {"type": "LINE", "start": [100, 60], "end": [0, 60]},
            {"type": "LINE", "start": [0, 60], "end": [0, 0]}
        ]}),
    );
    let undo_before = query(&doc, json!({"query": "document"}))["undo"].clone();
    let file = format!(
        "; the user's bricks\n*{NAME}, bricks\n0, 0,0, 0,6\nnot a pattern line\n90, 0,0, 6,6, 6,-6\n"
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_hatch_patterns", "text": file}),
    );
    // The line that cannot be read, said in words; the rest read.
    let problems = r["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{r}");
    assert!(
        problems[0]
            .as_str()
            .is_some_and(|p| p.starts_with("Line 4 ")),
        "{r}"
    );
    assert_eq!(r["user"], json!([NAME]), "{r}");
    let names = r["patterns"].as_array().unwrap();
    assert!(names.iter().any(|n| n == NAME), "{r}");
    assert!(
        names.iter().any(|n| n == "ANSI31"),
        "MitCad's own stay: {r}"
    );
    // Nothing in the design changed.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        undo_before
    );

    // Hatch with it, its name typed in any case.
    let r = typed(&mut doc, "hatch");
    assert_eq!(r["command"], "hatch", "{r}");
    let r = typed(&mut doc, "pattern");
    assert!(r.get("message").is_none(), "{r}");
    let r = typed(&mut doc, &NAME.to_lowercase());
    assert!(r.get("message").is_none(), "{r}");
    let r = typed(&mut doc, "10,10");
    assert!(r.get("message").is_none(), "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    let all = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "HATCH")
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 1, "{all:?}");
    let h = &all[0];
    assert_eq!(h["pattern"], NAME, "{h}");
    // A custom pattern, its two line families.
    assert_eq!(h["pattern_type"], 2, "{h}");
    assert_eq!(h["pattern_lines"].as_array().unwrap().len(), 2, "{h}");

    // A name the file does not have is refused in words.
    typed(&mut doc, "hatch");
    typed(&mut doc, "pattern");
    let r = typed(&mut doc, "NO_SUCH_PATTERN_4746");
    assert!(
        r["message"]
            .as_str()
            .is_some_and(|m| m.contains("No hatch pattern is called")),
        "{r}"
    );
}
