// SPDX-License-Identifier: MIT
//! Options of inserted components (mitcad#801) with the mock kernel and a
//! library in memory: a board with the options Color and Length, the rule
//! "Black is short" and the row Standard, inserted with `parameters` bound
//! to the design's parameters or constant; the cascade's moves, a bound
//! value that breaks a rule, the `configure` query and an insert without
//! values.
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, Folder, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A shelf board `W` wide, 20 mm thick and `Length` long, with the options
/// Color (a text) and Length (300 mm to 2000 mm by 10 mm), the rule "Black
/// is short" and the row Standard (White, 1200 mm, with a designation of
/// its own).
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("W", "200 mm"), ("Color", "'White'")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        )
        .unwrap();
    }
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "1200 mm",
               "min": "300 mm", "max": "2000 mm", "step": "10 mm"}),
    )
    .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("W".into()),
            &ValueInput::Number(20.0),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "Length"}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Color", "Length"],
            "default": "Standard",
            "rows": [{"name": "Standard", "values": {"Color": "'White'", "Length": "1200 mm"},
                      "designation": "Shelf board standard"}],
            "rules": [{"name": "Black is short", "when": "Color == 'Black'",
                       "then": [{"option": "Length", "max": "1000 mm"}]}]}}),
    )
    .unwrap();
    doc
}

/// The library in memory: the board at one version, its designation
/// pattern `Board {Color} {Length}`.
struct Library {
    text: String,
}

impl Library {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            text: board().to_json(),
        })
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 && request.rev != "v1.0.0" {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-shelves".to_owned(),
            url: "https://example.org/shelves.git".to_owned(),
            library_name: "Test shelves".to_owned(),
            component: request.component.clone(),
            authors: vec!["Shelf makers".to_owned()],
            path: "boards/board.mitcad".to_owned(),
            name: "Shelf board".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Board {Color} {Length}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A design with the library and the parameters Shelf_W (800 mm), Wall
/// (20 mm), Finish (`'White'`) and Long (1500 mm).
fn shelf() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Library::new()));
    for (name, expression) in [
        ("Shelf_W", "800 mm"),
        ("Wall", "20 mm"),
        ("Finish", "'White'"),
        ("Long", "1500 mm"),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        )
        .unwrap();
    }
    doc
}

/// Inserts the board with options; the answer.
fn insert(doc: &mut Document<MockKernel>, parameters: Value) -> Value {
    command(
        doc,
        json!({"cmd": "insert_component", "library": {"id": "test-shelves",
               "url": "https://example.org/shelves.git", "rev": V1, "component": "board"},
               "parameters": parameters}),
    )
    .unwrap()
}

fn uid(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

/// The length of a component's body along z.
fn length(doc: &Document<MockKernel>, component: ComponentUid) -> f64 {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let shape = doc.body_shape(bodies[0]).unwrap();
    if let Some(bounds) = shape.bounds {
        return bounds.max[2] - bounds.min[2];
    }
    let at = shape.history.find("prism(").unwrap();
    let range = &shape.history[at..];
    let range = &range[range.find(':').unwrap() + 1..range.find(')').unwrap()];
    let (start, end) = range.split_once("..").unwrap();
    end.parse::<f64>().unwrap() - start.parse::<f64>().unwrap()
}

/// The error of a component's derived part, if it failed.
fn part_error(doc: &Document<MockKernel>, component: ComponentUid) -> Option<String> {
    let part = doc.component_options(component).unwrap().part;
    doc.status(part)
        .and_then(|s| s.error().map(|e| e.to_string()))
}

#[test]
fn a_library_part_bound_to_the_design_follows_its_parameters() {
    let mut doc = shelf();
    let answer = insert(
        &mut doc,
        json!({"Length": "Shelf_W - 2 * Wall", "Color": "Finish"}),
    );
    let board = uid(&answer);
    assert_eq!(answer["moves"], json!([]));
    assert_eq!(answer["refused"], Value::Null);
    // 800 - 2 * 20 mm: a multiple of the source's 10 mm step (a value
    // between steps would be snapped by Length's own limits, mitcad#665).
    assert!((length(&doc, board) - 760.0).abs() < 1e-6);
    // Linked and read only; made by a derived part of a source the design
    // keeps.
    let c = doc.assembly().component(board).unwrap().clone();
    let link = c.link.unwrap();
    assert!(matches!(
        doc.feature(link.feature).unwrap().def,
        FeatureDef::DerivedPart(_)
    ));
    assert_eq!(doc.state().library_sources.0.len(), 1);
    assert!(doc.activate_component(board).is_err());

    // The design's parameter changes, the board follows.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Shelf_W", "expression": "900 mm"}),
    )
    .unwrap();
    assert!((length(&doc, board) - 860.0).abs() < 1e-6);
    assert_eq!(part_error(&doc, board), None);

    // The options as written and as the pickers see them.
    let options = doc.component_options(board).unwrap();
    assert_eq!(options.parameters["Length"], "Shelf_W - 2 * Wall");
    assert_eq!(options.parameters["Color"], "Finish");
    assert!(options.bound.contains("Length") && options.bound.contains("Color"));
    let parts = query(&doc, json!({"query": "library_parts"}))["parts"].clone();
    let shown = &parts[0]["options"];
    assert_eq!(shown["parameters"]["Length"], "Shelf_W - 2 * Wall");
    let length_option = shown["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "Length")
        .unwrap()
        .clone();
    assert_eq!(length_option["bound"], true);
    assert_eq!(length_option["driven"], true);

    // Saved and opened again: no library needed, the binding stays.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!((length(&reopened, board) - 860.0).abs() < 1e-6);
    command(
        &mut reopened,
        json!({"cmd": "set_parameter", "name": "Wall", "expression": "25 mm"}),
    )
    .unwrap();
    assert!((length(&reopened, board) - 850.0).abs() < 1e-6);
}

#[test]
fn a_constant_the_rules_do_not_allow_is_moved_with_a_move_entry() {
    let mut doc = shelf();
    let answer = insert(&mut doc, json!({"Color": "'Black'", "Length": "1500 mm"}));
    let board = uid(&answer);
    let moves = answer["moves"].as_array().unwrap();
    assert_eq!(moves.len(), 1, "{answer}");
    assert_eq!(moves[0]["option"], "Length");
    assert_eq!(moves[0]["rule"], "Black is short");
    assert_eq!(moves[0]["to_expression"], "1000 mm");
    assert!(
        moves[0]["text"]
            .as_str()
            .unwrap()
            .contains("Black is short"),
        "{answer}"
    );
    assert_eq!(answer["refused"], Value::Null);
    // The part keeps the moved value.
    assert!((length(&doc, board) - 1000.0).abs() < 1e-6);
    let options = doc.component_options(board).unwrap();
    assert_eq!(options.parameters["Length"], "1000 mm");
    assert!(options.bound.is_empty());
    assert_eq!(part_error(&doc, board), None);

    // Changed afterwards: a constant moved again, as one undo step.
    let changed = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": board,
               "parameters": {"Length": "1800 mm"}}),
    )
    .unwrap();
    assert_eq!(changed["moves"][0]["to_expression"], "1000 mm");
    assert_eq!(
        doc.undo_label().map(str::to_owned),
        Some(format!("Change Options of {}", doc.assembly().name(board)))
    );
    let changed = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": board,
               "parameters": {"Color": "'White'", "Length": "1800 mm"}}),
    )
    .unwrap();
    assert_eq!(changed["moves"], json!([]));
    assert!((length(&doc, board) - 1800.0).abs() < 1e-6);
    doc.undo().unwrap();
    assert!((length(&doc, board) - 1000.0).abs() < 1e-6);
}

#[test]
fn a_bound_value_that_breaks_a_rule_fails_the_part_and_the_design_changes() {
    let mut doc = shelf();
    let answer = insert(&mut doc, json!({"Color": "Finish", "Length": "Long"}));
    let board = uid(&answer);
    assert!((length(&doc, board) - 1500.0).abs() < 1e-6);
    assert_eq!(part_error(&doc, board), None);

    // Black is short, and Length is bound: the part fails with the rule,
    // and the design's parameter changes all the same.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Finish", "expression": "'Black'"}),
    )
    .unwrap();
    let finish = doc.parameters().find("Finish").unwrap();
    assert_eq!(doc.parameters().text(finish), Some("Black"));
    let error = part_error(&doc, board).unwrap();
    assert!(error.contains("Black is short"), "{error}");
    let options = doc.component_options(board).unwrap();
    assert!(
        options
            .error
            .as_deref()
            .is_some_and(|e| e.contains("Black is short")),
        "{:?}",
        options.error
    );
    // The parameter is not moved.
    assert_eq!(options.parameters["Length"], "Long");

    // Short enough again: the part is made.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Long", "expression": "900 mm"}),
    )
    .unwrap();
    assert_eq!(part_error(&doc, board), None);
    assert!((length(&doc, board) - 900.0).abs() < 1e-6);
}

#[test]
fn the_parts_list_names_a_combination_by_its_row_else_by_the_pattern() {
    let mut doc = shelf();
    // The row Standard's combination: its own designation.
    let standard = uid(&insert(
        &mut doc,
        json!({"Color": "'White'", "Length": "1200 mm"}),
    ));
    // No row has Black at 800 mm: the pattern with the option values.
    let black = uid(&insert(
        &mut doc,
        json!({"Color": "'Black'", "Length": "800 mm"}),
    ));
    let rows = query(&doc, json!({"query": "parts_list"}))["rows"].clone();
    let row = |c: ComponentUid| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| r["component"] == json!(c))
            .unwrap()
            .clone()
    };
    assert_eq!(row(standard)["designation"], "Shelf board standard");
    assert_eq!(row(standard)["config"], "Standard");
    assert_eq!(row(black)["designation"], "Board Black 800");
    assert_eq!(row(black)["config"], Value::Null);
    assert_eq!(row(black)["options"]["row"], Value::Null);
    // The component takes its designation as its name.
    assert_eq!(doc.assembly().name(black), "Board Black 800");
    // Its record follows a change of its options; the name too, as it was
    // the designation.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": black,
               "parameters": {"Color": "'White'", "Length": "1200 mm"}}),
    )
    .unwrap();
    let record = doc
        .assembly()
        .component(black)
        .unwrap()
        .library
        .clone()
        .unwrap();
    assert_eq!(record.designation, "Shelf board standard");
    assert_eq!(record.config.as_deref(), Some("Standard"));
    assert!(
        doc.assembly()
            .name(black)
            .starts_with("Shelf board standard")
    );
    // Bound to a parameter of the design, both follow the parameter
    // (mitcad#7601), as the parts list does.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": black,
               "parameters": {"Length": "Long"}}),
    )
    .unwrap();
    assert_eq!(doc.assembly().name(black), "Board White 1500");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Long", "expression": "900 mm"}),
    )
    .unwrap();
    assert_eq!(doc.assembly().name(black), "Board White 900");
    let c = doc.assembly().component(black).unwrap();
    let record = c.library.as_ref().unwrap();
    assert_eq!(record.designation, "Board White 900");
    assert_eq!(record.config, None);
    let rows = query(&doc, json!({"query": "parts_list"}))["rows"].clone();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|r| r["designation"] == "Board White 900"),
        "{rows}"
    );
}

#[test]
fn the_configure_query_of_a_component_tries_its_values() {
    let mut doc = shelf();
    let board = uid(&insert(
        &mut doc,
        json!({"Color": "Finish", "Length": "900 mm"}),
    ));
    let answer = query(
        &doc,
        json!({"query": "configure", "component": board,
               "parameters": {"Color": "'Black'", "Length": "1500 mm"}}),
    );
    assert_eq!(answer["component"], json!(board));
    let options = answer["options"].as_array().unwrap();
    assert_eq!(options[0]["name"], "Color");
    assert_eq!(options[1]["name"], "Length");
    // The constant tried moves; nothing changed in the design.
    assert_eq!(answer["moves"][0]["option"], "Length");
    // The source's rows for a part's edit panel (mitcad#1812): inserted
    // without a row, the part's own is null and the source's default named.
    assert_eq!(answer["rows"], json!(["Standard"]));
    assert_eq!(answer["config"], Value::Null);
    assert_eq!(answer["default_row"], "Standard");
    // An open table (mitcad#1950): the edit panel offers its options
    // beside its rows.
    assert_eq!(answer["closed"], false);
    // Its source's design for Open Source Design (mitcad#1812): the text
    // the design keeps; an unknown source is refused.
    let source = doc.component_options(board).unwrap().source;
    let design = query(
        &doc,
        json!({"query": "library_source", "source": source.to_string()}),
    );
    assert_eq!(design["source"], json!(source.to_string()));
    assert_eq!(design["library"], "test-shelves");
    assert!(design["text"].as_str().is_some_and(|text| !text.is_empty()));
    assert!(design["sha256"].as_str().is_some_and(|sha| !sha.is_empty()));
    assert!(
        doc.query(&json!({"query": "library_source", "source": "S99"}).to_string())
            .is_err()
    );
    let options = doc.component_options(board).unwrap();
    assert_eq!(options.parameters["Length"], "900 mm");
    // A component without options has none.
    let plain = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plain"}),
    )
    .unwrap();
    let error = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": plain["component"],
               "parameters": {"Length": "1 mm"}}),
    )
    .unwrap_err();
    assert!(error.contains("has no options"), "{error}");
    // A name its source does not have.
    let error = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": board,
               "parameters": {"Depth": "1 mm"}}),
    )
    .unwrap_err();
    assert!(error.contains("no parameter Depth"), "{error}");
}

#[test]
fn a_linked_design_with_options_outside_the_project_is_not_read() {
    // mitcad#929: a link out of the design's folder (in no project) is not
    // followed; the design saved with the project stays.
    let dir = mitcad_model::testing::unique_temp_dir("929-options");
    std::fs::write(dir.join("board.mitcad"), board().to_json()).unwrap();
    let mut doc = shelf();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": dir.join("board.mitcad").to_string_lossy(),
               "base": dir.to_string_lossy(), "parameters": {"Length": "Shelf_W / 2"}}),
    )
    .unwrap();
    let board_uid = uid(&answer);
    // Recorded from the design's folder.
    let link = doc
        .assembly()
        .component(board_uid)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(link.path, "board.mitcad");
    let mut value: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for c in value["components"].as_array_mut().unwrap() {
        if c["name"] == "board" {
            c["link"]["path"] = json!("../../outside.mitcad");
        }
    }
    let mut reopened = Document::from_json(&value.to_string(), MockKernel::default()).unwrap();
    let messages = reopened.update_links(Some(&dir)).unwrap();
    let refused = "board: the file is outside the project, so the link is not followed and \
                   it keeps the design saved with the project; to follow it, move the file into \
                   the project, or make the folder that holds both a project (File › New \
                   Project…), then Update Link";
    assert_eq!(messages, [refused]);
    mitcad_model::testing::remove_temp(&dir);
}

/// The `components` query's entry of a component.
fn component_entry(doc: &Document<MockKernel>, component: ComponentUid) -> Value {
    let answer = query(doc, json!({"query": "components"}));
    answer["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(component))
        .cloned()
        .unwrap()
}

/// The board's library part as `insert_component` names it.
fn board_part() -> Value {
    json!({"id": "test-shelves", "url": "https://example.org/shelves.git",
           "rev": V1, "component": "board"})
}

#[test]
fn a_library_part_inserted_unchanged_keeps_its_options_5555() {
    // mitcad#5555: a library part whose design has options, inserted in its
    // row with no values of its own (Place Component's card left as it
    // opened: no `parameters`), has options to change as one inserted with
    // values: the Browser's gear and Edit Options.
    let mut doc = shelf();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": board_part()}),
    )
    .unwrap();
    let board = uid(&answer);
    assert!(doc.component_has_options(board));
    assert_eq!(component_entry(&doc, board)["has_options"], true);
    // Linked as its bodies in its row, as before: no derived part, the
    // library reference marks its options.
    assert!(doc.component_options(board).is_none());
    let library = doc.assembly().component(board).unwrap().library.clone();
    let library = library.expect("a library part");
    assert!(library.options);
    assert_eq!(library.config.as_deref(), Some("Standard"));
    // Edit Options' card: the library design's options in the row's values
    // and its rows, not "has no options"; no values of its own.
    let configure = query(&doc, json!({"query": "configure", "component": board}));
    assert_eq!(configure["component"], json!(board));
    assert_eq!(configure["parameters"], json!({}), "{configure}");
    assert_eq!(configure["error"], Value::Null, "{configure}");
    assert_eq!(configure["config"], "Standard", "{configure}");
    let names: Vec<&str> = configure["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Color", "Length"], "{configure}");
    assert!(
        (configure["options"][1]["value"].as_f64().unwrap() - 1200.0).abs() < 1e-6,
        "{configure}"
    );
    assert_eq!(configure["rows"], json!(["Standard"]));
    assert_eq!(configure["default_row"], "Standard");
    // With the occurrence of another component the change is refused, and
    // both stay as they were (mitcad#7608).
    let other = insert(&mut doc, json!({"Length": "700 mm"}));
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    let refused = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": board,
               "occurrence": other["occurrence"], "parameters": {"Length": "900 mm"}}),
    )
    .unwrap_err();
    assert!(refused.contains("is not an occurrence of"), "{refused}");
    assert_eq!(doc.to_json(), before);
    assert_eq!(doc.undo_depth(), depth);
    // A value tried is shown, nothing changes.
    let tried = query(
        &doc,
        json!({"query": "configure", "component": board,
               "parameters": {"Length": "1000 mm"}}),
    );
    assert!(
        (tried["options"][1]["value"].as_f64().unwrap() - 1000.0).abs() < 1e-6,
        "{tried}"
    );
    assert!(doc.component_options(board).is_none());
    // Edit Options changes it as one inserted with values, in its place,
    // one undo step.
    let occurrence = doc.assembly().occurrences_of(board).next().unwrap().uid;
    let depth = doc.undo_depth();
    let changed = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": board,
               "parameters": {"Length": "900 mm"}}),
    )
    .unwrap();
    let board = uid(&changed);
    assert_eq!(doc.undo_depth(), depth + 1);
    let label = doc.undo_label().unwrap_or_default().to_owned();
    assert!(label.starts_with("Change Options of "), "{label}");
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        board
    );
    assert!((length(&doc, board) - 900.0).abs() < 1e-6);
    // Its origins stay hidden, as its insert left them (mitcad#7602).
    assert!(!doc.folder_shown(board, Folder::Origins));
    let options = doc.component_options(board).expect("a part with options");
    assert_eq!(options.parameters["Length"], "900 mm");
    assert_eq!(options.config.as_deref(), Some("Standard"));
    assert!(doc.component_has_options(board));
    // Its name was its designation and follows it from the first change on
    // (mitcad#7601), its body's too.
    assert_eq!(changed["name"], "Board White 900", "{changed}");
    assert_eq!(
        doc.body_name(doc.component_bodies(board)[0]),
        "Board White 900"
    );

    // A copy has the design's own parameters: no options.
    let copy = uid(&command(
        &mut doc,
        json!({"cmd": "insert_component", "library": board_part(), "link": false}),
    )
    .unwrap());
    assert!(!doc.component_has_options(copy));
    assert!(doc.component_options(copy).is_none());
}

/// Shows or hides a component's origins, as its Show Origins and Hide
/// Origins do.
fn show_origins(doc: &mut Document<MockKernel>, component: ComponentUid, shown: bool) {
    command(
        doc,
        json!({"cmd": "set_folder_visible", "component": component, "folder": "origins",
               "visible": shown}),
    )
    .unwrap();
}

#[test]
fn a_change_of_options_leaves_show_origins_as_it_was_7602() {
    // mitcad#7602: a library part in its row is replaced by its first
    // change of options; its origins stay hidden or shown, as the insert
    // left them or as they were set by hand afterwards.
    let change = |doc: &mut Document<MockKernel>, component: ComponentUid, length: &str| {
        let depth = doc.undo_depth();
        let changed = command(
            doc,
            json!({"cmd": "set_component_parameters", "component": component,
                   "parameters": {"Length": length}}),
        )
        .unwrap();
        assert_eq!(doc.undo_depth(), depth + 1);
        uid(&changed)
    };
    for (at_insert, by_hand) in [
        (false, None),
        (true, None),
        (false, Some(true)),
        (true, Some(false)),
    ] {
        let shown = by_hand.unwrap_or(at_insert);
        let mut doc = shelf();
        let inserted = command(
            &mut doc,
            json!({"cmd": "insert_component", "library": board_part(),
                   "show_origins": at_insert}),
        )
        .unwrap();
        let plain = uid(&inserted);
        if let Some(visible) = by_hand {
            show_origins(&mut doc, plain, visible);
        }
        let copy = command(
            &mut doc,
            json!({"cmd": "copy_occurrence", "occurrence": inserted["occurrence"]}),
        )
        .unwrap();

        // One of its two places alone: a component of its own with the
        // setting of the one it came from, which keeps its own.
        let one = uid(&command(
            &mut doc,
            json!({"cmd": "set_component_parameters", "component": plain,
                   "occurrence": copy["occurrence"], "parameters": {"Length": "900 mm"}}),
        )
        .unwrap());
        assert_ne!(one, plain);
        assert_eq!(doc.folder_shown(one, Folder::Origins), shown);
        assert_eq!(doc.folder_shown(plain, Folder::Origins), shown);
        show_origins(&mut doc, one, !shown);

        // The component, its length bound to the design's: replaced, the
        // setting undone and redone with the size.
        let bound = change(&mut doc, plain, "Long");
        assert_ne!(bound, plain);
        assert!((length(&doc, bound) - 1500.0).abs() < 1e-6);
        assert_eq!(doc.folder_shown(bound, Folder::Origins), shown);
        assert_eq!(doc.folder_shown(one, Folder::Origins), !shown);
        doc.undo().unwrap();
        assert!(!doc.assembly().exists(bound));
        assert_eq!(doc.folder_shown(plain, Folder::Origins), shown);
        doc.redo().unwrap();
        assert!((length(&doc, bound) - 1500.0).abs() < 1e-6);
        assert_eq!(doc.folder_shown(bound, Folder::Origins), shown);
        command(
            &mut doc,
            json!({"cmd": "set_parameter", "name": "Long", "expression": "1600 mm"}),
        )
        .unwrap();
        assert!((length(&doc, bound) - 1600.0).abs() < 1e-6);
        assert_eq!(doc.folder_shown(bound, Folder::Origins), shown);

        // Saved, opened and changed again.
        let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        doc.set_link_resolver(Some(Library::new()));
        assert_eq!(doc.folder_shown(bound, Folder::Origins), shown);
        let again = change(&mut doc, bound, "700 mm");
        assert!((length(&doc, again) - 700.0).abs() < 1e-6);
        assert_eq!(doc.folder_shown(again, Folder::Origins), shown);
        assert_eq!(doc.folder_shown(one, Folder::Origins), !shown);
    }
}

/// The `components` query says of each component with options its row, its
/// values per occurrence and its variants, and configures it once for all
/// of them (mitcad#7018).
#[test]
fn the_components_query_configures_each_component_once() {
    let mut doc = shelf();
    let boards: Vec<ComponentUid> = ["1000 mm", "1200 mm", "1400 mm"]
        .iter()
        .map(|length| {
            uid(&insert(
                &mut doc,
                json!({"Length": length, "Color": "'White'"}),
            ))
        })
        .collect();
    let before = mitcad_model::part_options::configurations_made();
    let listed = query(&doc, json!({"query": "components"}));
    let made = mitcad_model::part_options::configurations_made() - before;
    assert_eq!(made, boards.len() as u64);
    for board in &boards {
        let shown = listed["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == board.to_string())
            .unwrap();
        assert_eq!(shown["has_options"], true, "{shown}");
        assert_eq!(shown["occurrences"], 1, "{shown}");
    }
}

/// A Display State that hides a part's origins hides those of the part its
/// options put in its place (mitcad#7607); a part the state knows keeps the
/// setting it was saved with.
#[test]
fn a_display_state_hides_the_origins_of_a_part_its_options_replace_7607() {
    let mut doc = shelf();
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": board_part()}),
    )
    .unwrap();
    let plain = uid(&inserted);
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": inserted["occurrence"]}),
    )
    .unwrap();
    let known = uid(&insert(&mut doc, json!({"Length": "1000 mm"})));
    doc.set_folder_visible(plain, Folder::Origins, false)
        .unwrap();
    doc.set_folder_visible(known, Folder::Origins, true)
        .unwrap();
    doc.add_display_state("Review", false).unwrap();
    let shown = |doc: &Document<MockKernel>, components: &[ComponentUid]| -> Vec<bool> {
        components
            .iter()
            .map(|c| doc.folder_shown(*c, Folder::Origins))
            .collect()
    };

    // One of its two places in another length, then the part itself.
    let one = uid(&command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": plain,
               "occurrence": copy["occurrence"], "parameters": {"Length": "900 mm"}}),
    )
    .unwrap());
    assert_ne!(one, plain);
    for component in [plain, one] {
        doc.set_folder_visible(component, Folder::Origins, true)
            .unwrap();
    }
    doc.apply_display_state("Review").unwrap();
    assert_eq!(shown(&doc, &[plain, one, known]), [false, false, true]);
    let whole = uid(&command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": plain,
               "parameters": {"Length": "700 mm"}}),
    )
    .unwrap());
    assert_ne!(whole, plain);
    // The change undone and redone: the state follows it.
    doc.undo().unwrap();
    assert!(doc.assembly().exists(plain) && !doc.assembly().exists(whole));
    doc.redo().unwrap();
    for component in [whole, one] {
        doc.set_folder_visible(component, Folder::Origins, true)
            .unwrap();
    }
    doc.apply_display_state("Review").unwrap();
    assert_eq!(shown(&doc, &[whole, one, known]), [false, false, true]);
    doc.undo().unwrap();
    assert_eq!(shown(&doc, &[whole, one, known]), [true, true, true]);
    doc.redo().unwrap();
    assert_eq!(shown(&doc, &[whole, one, known]), [false, false, true]);

    // The part the state shows, put in the place of one it hides.
    command(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": copy["occurrence"],
               "with": known.to_string()}),
    )
    .unwrap();
    doc.apply_display_state("Review").unwrap();
    assert_eq!(shown(&doc, &[whole, known]), [false, true]);
}
