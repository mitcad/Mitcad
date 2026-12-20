// SPDX-License-Identifier: MIT
//! Optional constraints of 2D drafting (mitcad#4753) through the JSON
//! commands: `drafting_add_constraint` adds geometric and dimensional
//! constraints, solved group by group; a dimensional constraint's
//! expression follows a design parameter's value and its rename; a move on
//! `drafting_command_line` drags the entities joined to the one moved;
//! Erase there removes the constraints on what it erased and says how many;
//! `drafting_constraints` lists them with their groups' standing; undo
//! puts them back; `drafting_delete_constraints` frees the entities.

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
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn line_input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    let r = line_input(doc, json!({"input": "text", "text": text}));
    assert!(r.get("message").is_none(), "{text}: {r}");
    r
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

/// A line's ends, by its handle.
fn line(doc: &Document<MockKernel>, handle: &Value) -> ([f64; 2], [f64; 2]) {
    let r = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    let e = r["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no {handle} in {r}"))
        .clone();
    let p = |v: &Value| [number(&v[0]), number(&v[1])];
    (p(&e["start"]), p(&e["end"]))
}

fn length((a, b): ([f64; 2], [f64; 2])) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn constraints(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    )
}

#[test]
fn constraints_are_solved_kept_through_edits_and_driven_by_parameters() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "30 mm"}),
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 1]},
            {"type": "LINE", "start": [10, 1], "end": [10, 10]}
        ]}),
    );
    let a = r["handles"][0].clone();
    let b = r["handles"][1].clone();

    // Horizontal on a: a level line keeps three degrees of freedom.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal",
               "refs": [{"entity": a}]}),
    );
    assert_eq!(r["groups"][0]["dof"], 3, "{r}");
    let (s, e) = line(&doc, &a);
    assert!(near(s[1], e[1]), "{s:?} {e:?}");
    // The same again is held already.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal",
               "refs": [{"entity": a}]}),
    );
    assert!(why.contains("held already"), "{why}");

    // b's start on a's end, at right angles; a as long as the parameter.
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "coincident",
               "refs": [{"entity": a, "part": "end"}, {"entity": b, "part": "start"}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "perpendicular",
               "refs": [{"entity": a}, {"entity": b}]}),
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
               "refs": [{"entity": a}], "expression": "width"}),
    );
    assert_eq!(r["constraint"]["dimensional"]["name"], "d1", "{r}");
    assert!(near(length(line(&doc, &a)), 30.0));
    assert!(near(line(&doc, &a).1[0], line(&doc, &b).0[0]));

    // The parameter's value drives it, and its rename follows.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "width", "expression": "50 mm"}),
    );
    assert!(near(length(line(&doc, &a)), 50.0));
    let (ae, bs) = (line(&doc, &a).1, line(&doc, &b).0);
    assert!(near(ae[0], bs[0]) && near(ae[1], bs[1]), "{ae:?} {bs:?}");
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "width", "new_name": "breadth"}),
    );
    let listed = constraints(&doc);
    let d1 = listed["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["dimensional"]["name"] == "d1")
        .unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(d1["dimensional"]["expression"], "breadth", "{listed}");
    assert_eq!(listed["constraints"].as_array().unwrap().len(), 4);

    // An expression edited: the length follows.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1",
               "expression": "breadth - 10"}),
    );
    assert!(near(length(line(&doc, &a)), 40.0));

    // Move a up on the command line: b comes along, still joined. The
    // constraints solved so far moved a's ends off y 0 (each solve moves
    // what it holds as little as it can), so the move is measured from
    // where they are.
    let (s0, e0) = line(&doc, &a);
    typed(&mut doc, "m");
    line_input(&mut doc, json!({"input": "selection", "handles": [a]}));
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "0,5");
    assert_eq!(r["ended"], "finished", "{r}");
    let (s, e) = line(&doc, &a);
    assert!(
        near(s[0], s0[0])
            && near(e[0], e0[0])
            && near(s[1], s0[1] + 5.0)
            && near(e[1], e0[1] + 5.0),
        "{s0:?} {e0:?} moved to {s:?} {e:?}"
    );
    let bs = line(&doc, &b).0;
    assert!(near(bs[0], e[0]) && near(bs[1], e[1]), "{bs:?} {e:?}");

    // Erase b: the two constraints on it go, and the line says so.
    typed(&mut doc, "e");
    let r = line_input(&mut doc, json!({"input": "selection", "handles": [b]}));
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(
        r["message"], "2 constraints were removed with what they held.",
        "{r}"
    );
    assert_eq!(
        constraints(&doc)["constraints"].as_array().unwrap().len(),
        2
    );
    // Undo brings b back with its constraints.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        constraints(&doc)["constraints"].as_array().unwrap().len(),
        4
    );

    // Delete the constraints on a: a and b are free.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_delete_constraints", "drawing": "D1", "entities": [a]}),
    );
    assert_eq!(r["removed"], 4, "{r}");
    assert!(
        constraints(&doc)["constraints"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn constraints_are_made_on_the_command_line() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 2]}
        ]}),
    );
    let a = r["handles"][0].clone();
    typed(&mut doc, "gcon");
    typed(&mut doc, "vertical");
    let r = line_input(
        &mut doc,
        json!({"input": "pick", "handle": a, "at": [5, 1]}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["message"], "3 degrees of freedom.", "{r}");
    let (s, e) = line(&doc, &a);
    assert!(near(s[0], e[0]), "{s:?} {e:?}");

    typed(&mut doc, "dcon");
    typed(&mut doc, "aligned");
    typed(&mut doc, "object");
    let r = line_input(
        &mut doc,
        json!({"input": "pick", "handle": a, "at": [s[0], 1]}),
    );
    assert_eq!(r["prompt"]["prompt"], "Value or expression", "{r}");
    let r = line_input(&mut doc, json!({"input": "text", "text": "25"}));
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["message"], "2 degrees of freedom.", "{r}");
    assert!(near(length(line(&doc, &a)), 25.0));
    let listed = constraints(&doc);
    assert_eq!(listed["groups"][0]["dof"], 2, "{listed}");
}
