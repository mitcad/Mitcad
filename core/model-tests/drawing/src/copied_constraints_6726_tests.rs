// SPDX-License-Identifier: MIT
//! The dimensional constraints of a copied component's drawing read the
//! design as before (mitcad#6726), with the mock kernel: the parameter and
//! the table that only they read come along into another design (Insert
//! Component as a copy, Save Component as Design), under free names where
//! that design has others of theirs, and a copy within the design follows
//! the copy's own parameters.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// Sets the table `name`: one column Long with these lengths (mm).
fn set_table(doc: &mut Doc, name: &str, lengths: [f64; 2]) {
    run(
        doc,
        json!({"cmd": "set_table", "name": name, "table": {
            "columns": [{"name": "Long", "unit": "mm"}],
            "rows": [[lengths[0]], [lengths[1]]]}}),
    );
}

fn set_parameter(doc: &mut Doc, name: &str, expression: &str) {
    run(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

fn parameter_names(doc: &Doc) -> Vec<String> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The name of the box's length in a component, the parameter its feature
/// holds.
fn box_length(doc: &Doc, except: Option<&str>) -> String {
    let listed = query(doc, json!({"query": "parameters"}));
    let mut named = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["value"] == json!(40.0))
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .filter(|name| Some(name.as_str()) != except);
    let name = named.next().unwrap_or_else(|| panic!("{listed}"));
    assert_eq!(named.next(), None, "{listed}");
    name
}

/// The design copied from: the component Unit, a box with a drawing of its
/// own, whose 2D drafting has two level lines.
struct Source {
    doc: Doc,
    placed: OccurrenceUid,
    /// The lines' handles, the same in a copy.
    lines: [Value; 2],
}

/// The [`Source`], its lines' lengths held by constraints on these
/// expressions; the design has the parameter `width` (30 mm) and the table
/// Sizes (12 and 20 mm), which no feature reads.
fn source(expressions: impl FnOnce(&Doc) -> [String; 2]) -> Source {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "30 mm"}),
    );
    set_table(&mut doc, "Sizes", [12.0, 20.0]);
    let (unit, placed) = doc
        .create_component(Some("Unit"), Transform::IDENTITY, true)
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 25, "height": 10, "operation": "new_body"}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_drawing", "component": unit.to_string(), "size": "A3"}),
    );
    let drawing = last_drawing(&doc);
    let added = run(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": drawing, "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]},
            {"type": "LINE", "start": [0, 50], "end": [10, 50]}]}),
    );
    let lines = [added["handles"][0].clone(), added["handles"][1].clone()];
    let expressions = expressions(&doc);
    for (i, name) in ["line_a", "line_b"].into_iter().enumerate() {
        run(
            &mut doc,
            json!({"cmd": "drafting_add_constraint", "drawing": drawing, "kind": "aligned",
                   "refs": [{"entity": lines[i]}], "name": name,
                   "expression": expressions[i]}),
        );
    }
    Source { doc, placed, lines }
}

/// The source with a constraint on the parameter and one on the table.
fn on_parameter_and_table() -> Source {
    let source = source(|_| ["width / 2".to_owned(), "INDEX(Sizes.Long; 2)".to_owned()]);
    check(&source.doc, &source.lines, [15.0, 20.0]);
    source
}

/// The id of the drawing added last.
fn last_drawing(doc: &Doc) -> String {
    doc.drawings().last().expect("a drawing").uid.to_string()
}

/// Asserts the lengths of the two lines in the drawing added last.
#[track_caller]
fn check(doc: &Doc, lines: &[Value; 2], wanted: [f64; 2]) {
    check_in(doc, &last_drawing(doc), lines, wanted);
}

#[track_caller]
fn check_in(doc: &Doc, drawing: &str, lines: &[Value; 2], wanted: [f64; 2]) {
    let drawn = query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    for (handle, wanted) in lines.iter().zip(wanted) {
        let line = drawn["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["handle"] == *handle)
            .unwrap_or_else(|| panic!("no {handle} in {drawn}"));
        let at = |end: &str, i: usize| line[end][i].as_f64().unwrap();
        let length = (at("end", 0) - at("start", 0)).hypot(at("end", 1) - at("start", 1));
        assert!((length - wanted).abs() < 1e-6, "{length}, not {wanted}");
    }
}

/// The constraints' expressions in the drawing added last.
fn expressions(doc: &Doc) -> [String; 2] {
    let listed = query(
        doc,
        json!({"query": "drafting_constraints", "drawing": last_drawing(doc)}),
    );
    ["line_a", "line_b"].map(|name| {
        listed["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["dimensional"]["name"] == name)
            .unwrap_or_else(|| panic!("no {name}: {listed}"))["dimensional"]["expression"]
            .as_str()
            .unwrap()
            .to_owned()
    })
}

/// Inserts the source into `other` as a copy, from a file.
fn insert(other: &mut Doc, source: &Source, folder: &str) {
    let dir = mitcad_model::testing::unique_temp_dir(folder);
    let path = dir.join("unit.mitcad");
    std::fs::write(&path, source.doc.to_json()).unwrap();
    run(
        other,
        json!({"cmd": "insert_component", "path": path.to_string_lossy(), "link": false}),
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_empty_design_gets_the_parameter_and_table_the_constraints_read() {
    let source = on_parameter_and_table();
    let mut other = Document::new(MockKernel::default());
    insert(&mut other, &source, "6726-empty");
    assert_eq!(expressions(&other), ["width / 2", "INDEX(Sizes.Long; 2)"]);
    check(&other, &source.lines, [15.0, 20.0]);

    // Both changed there: the constraints follow. The table first: an edit
    // of a table alone is mitcad#6720's.
    set_table(&mut other, "Sizes", [12.0, 26.0]);
    set_parameter(&mut other, "width", "50 mm");
    check(&other, &source.lines, [25.0, 26.0]);
    // The design copied from is as it was.
    check(&source.doc, &source.lines, [15.0, 20.0]);
}

#[test]
fn others_of_the_same_names_there_are_not_what_the_constraints_read() {
    let source = on_parameter_and_table();
    let mut other = Document::new(MockKernel::default());
    run(
        &mut other,
        json!({"cmd": "add_parameter", "name": "width", "expression": "100 mm"}),
    );
    set_table(&mut other, "Sizes", [1.0, 2.0]);
    insert(&mut other, &source, "6726-taken");
    assert_eq!(
        expressions(&other),
        ["width_1 / 2", "INDEX(Sizes_1.Long; 2)"]
    );
    check(&other, &source.lines, [15.0, 20.0]);

    // The design's own change nothing in the copy.
    set_table(&mut other, "Sizes", [3.0, 4.0]);
    set_parameter(&mut other, "width", "200 mm");
    check(&other, &source.lines, [15.0, 20.0]);
    // Those that came along do.
    set_table(&mut other, "Sizes_1", [12.0, 26.0]);
    set_parameter(&mut other, "width_1", "50 mm");
    check(&other, &source.lines, [25.0, 26.0]);
}

#[test]
fn a_component_saved_as_a_design_has_what_its_drawing_reads() {
    let mut source = on_parameter_and_table();
    let dir = mitcad_model::testing::unique_temp_dir("6726-saved");
    let path = dir.join("Unit.mitcad");
    run(
        &mut source.doc,
        json!({"cmd": "save_component_as_design", "component": "Unit",
               "path": path.to_string_lossy()}),
    );
    let saved = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let mut saved = Document::from_json(&saved, MockKernel::default()).unwrap();
    check(&saved, &source.lines, [15.0, 20.0]);
    set_table(&mut saved, "Sizes", [12.0, 26.0]);
    set_parameter(&mut saved, "width", "50 mm");
    check(&saved, &source.lines, [25.0, 26.0]);
}

#[test]
fn a_copy_within_the_design_follows_its_own_dimension() {
    let mut source = source(|doc| {
        let length = box_length(doc, None);
        [format!("{length} / 2"), "width".to_owned()]
    });
    check(&source.doc, &source.lines, [20.0, 30.0]);
    let original = last_drawing(&source.doc);
    let length = box_length(&source.doc, None);
    source.doc.paste_new(source.placed, None).unwrap();
    let copied = box_length(&source.doc, Some(&length));
    // The box's length is the copy's own; the user parameter is shared.
    assert_ne!(last_drawing(&source.doc), original);
    assert_eq!(
        expressions(&source.doc),
        [format!("{copied} / 2"), "width".to_owned()]
    );
    let names = parameter_names(&source.doc);
    assert!(!names.contains(&"width_1".to_owned()), "{names:?}");

    set_parameter(&mut source.doc, &copied, "60 mm");
    check(&source.doc, &source.lines, [30.0, 30.0]);
    check_in(&source.doc, &original, &source.lines, [20.0, 30.0]);
    set_parameter(&mut source.doc, &length, "80 mm");
    check(&source.doc, &source.lines, [30.0, 30.0]);
    check_in(&source.doc, &original, &source.lines, [40.0, 30.0]);
}
