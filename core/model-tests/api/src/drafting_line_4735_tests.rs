// SPDX-License-Identifier: MIT
//! The drafting command line as a JSON command (mitcad#4735):
//! `drafting_command_line` runs a command typed by its alias on a
//! drawing's model space or a sheet's paper space, takes points, `U`,
//! Enter and Esc, and records each command as one undo step;
//! `drafting_aliases` reads the user's alias file and `drafting_commands`
//! gives the commands with their aliases.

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

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Types a text on the command line of D1 (the model space, or `sheet`'s
/// paper space for a command typed now).
fn typed(doc: &mut Document<MockKernel>, sheet: Option<usize>, text: &str) -> Value {
    let mut c = json!({"cmd": "drafting_command_line", "drawing": "D1",
                       "input": {"input": "text", "text": text}});
    if let Some(si) = sheet {
        c["sheet"] = json!(si);
    }
    command(doc, c)
}

fn key(doc: &mut Document<MockKernel>, input: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": input}}),
    )
}

/// The `LINE`s of a space, as start and end.
fn lines(doc: &Document<MockKernel>, sheet: Option<usize>) -> Vec<Value> {
    let mut q = json!({"query": "drafting_query", "drawing": "D1",
                       "window": [[-1000, -1000], [1000, 1000]]});
    if let Some(si) = sheet {
        q["sheet"] = json!(si);
    }
    query(doc, q)["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "LINE")
        .map(|e| json!([e["start"], e["end"]]))
        .collect()
}

#[test]
fn a_command_typed_by_its_alias_is_one_undo_step() {
    let mut doc = drawing();
    let before = undo_label(&doc);

    let r = typed(&mut doc, None, "l");
    assert_eq!(r["command"], "line", "{r}");
    assert_eq!(r["prompt"]["prompt"], "First point", "{r}");
    assert_eq!(r["drawing"], "D1");
    typed(&mut doc, None, "10,10");
    let r = typed(&mut doc, None, "50,10");
    assert_eq!(r["prompt"]["prompt"], "Next point", "{r}");
    assert_eq!(r["prompt"]["base"], json!([50.0, 10.0]), "{r}");
    typed(&mut doc, None, "@0,30");
    assert_eq!(lines(&doc, None).len(), 2);
    // U takes back the last segment, within the command.
    let r = typed(&mut doc, None, "u");
    assert!(r.get("message").is_none(), "{r}");
    assert_eq!(r["prompt"]["base"], json!([50.0, 10.0]), "{r}");
    assert_eq!(
        lines(&doc, None),
        [json!([[10.0, 10.0], [50.0, 10.0]])],
        "U took back the second segment"
    );
    typed(&mut doc, None, "50,40");
    // A point given twice is refused in words; the request stays.
    let r = typed(&mut doc, None, "50,40");
    assert!(
        r["message"]
            .as_str()
            .is_some_and(|m| m.contains("two different points")),
        "{r}"
    );
    assert_eq!(r["command"], "line");
    // Enter ends it: one undo step for the whole command.
    let r = key(&mut doc, "enter");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Line in the model space of Drawing1", "{r}");
    assert!(r.get("command").is_none(), "{r}");
    assert_eq!(undo_label(&doc), "Line in the model space of Drawing1");
    assert_eq!(lines(&doc, None).len(), 2);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        lines(&doc, None).is_empty(),
        "one undo takes the command back"
    );
    assert_eq!(undo_label(&doc), before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(lines(&doc, None).len(), 2);

    // Enter at an empty prompt starts the last command again; Esc ends it,
    // what it drew staying, one step.
    let r = key(&mut doc, "enter");
    assert_eq!(r["command"], "line", "{r}");
    typed(&mut doc, None, "0,0");
    typed(&mut doc, None, "0,20");
    let r = key(&mut doc, "cancel");
    assert_eq!(r["ended"], "cancelled", "{r}");
    assert_eq!(r["undo"], "Line in the model space of Drawing1", "{r}");
    assert_eq!(lines(&doc, None).len(), 3);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(lines(&doc, None).len(), 2);

    // A command that drew nothing makes no step.
    typed(&mut doc, None, "line");
    let r = key(&mut doc, "cancel");
    assert_eq!(r["ended"], "cancelled", "{r}");
    assert!(r.get("undo").is_none(), "{r}");
}

#[test]
fn a_command_typed_on_a_sheet_draws_in_its_paper_space() {
    let mut doc = drawing();
    typed(&mut doc, Some(0), "line");
    typed(&mut doc, Some(0), "20,20");
    typed(&mut doc, Some(0), "60,20");
    typed(&mut doc, Some(0), "60,50");
    // Close draws the last segment back to the first point and ends it.
    let r = typed(&mut doc, Some(0), "c");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Line in the paper space of Sheet1 of Drawing1");
    assert_eq!(lines(&doc, Some(0)).len(), 3);
    assert!(lines(&doc, None).is_empty());
    // The sheet's lines are its items too.
    let answer = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let groups = answer["sheets"][0]["groups"].as_array().unwrap();
    let paper = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "sheet": 0,
               "window": [[-1000, -1000], [1000, 1000]]}),
    );
    for entity in paper["entities"].as_array().unwrap() {
        let id = u64::from_str_radix(entity["handle"].as_str().unwrap(), 16).unwrap();
        assert!(
            groups.iter().any(|g| g["id"] == format!("A{id}").as_str()),
            "no group of {id}: {groups:?}"
        );
    }
}

#[test]
fn an_undo_while_a_command_runs_ends_it() {
    let mut doc = drawing();
    typed(&mut doc, None, "l");
    typed(&mut doc, None, "0,0");
    typed(&mut doc, None, "10,0");
    // Undo takes back the segment drawn; the command has ended.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(lines(&doc, None).is_empty());
    let r = typed(&mut doc, None, "20,0");
    assert!(r.get("command").is_none(), "{r}");
    assert!(r["message"].as_str().is_some(), "{r}");
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    assert!(commands["running"].is_null(), "{commands}");
    assert_eq!(commands["last"], "line");
}

#[test]
fn the_alias_file_gives_completion_its_aliases() {
    let mut doc = drawing();
    let before = undo_label(&doc);
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    let line = commands["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "line")
        .unwrap_or_else(|| panic!("no line: {commands}"))
        .clone();
    assert_eq!(line["name"], "Line");
    assert_eq!(line["aliases"], json!(["l"]));

    let read = command(
        &mut doc,
        json!({"cmd": "drafting_aliases", "text": "; mine\nln, line\nnot an alias line\n"}),
    );
    let problems = read["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{read}");
    assert!(
        problems[0].as_str().unwrap().starts_with("Line 3"),
        "{read}"
    );
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    let line = commands["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "line")
        .unwrap()
        .clone();
    assert_eq!(line["aliases"], json!(["l", "ln"]));
    // The user's alias starts the command; reading the file changed
    // nothing in the design.
    assert_eq!(undo_label(&doc), before);
    let r = typed(&mut doc, None, "LN");
    assert_eq!(r["command"], "line", "{r}");
}
