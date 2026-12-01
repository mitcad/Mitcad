// SPDX-License-Identifier: MIT
//! Circuit boards linked from their `.kicad_pcb` files (mitcad#2648) with
//! the mock kernel, on the reader's sample board (written for the tests:
//! `core/pcb/testdata/sample.kicad_pcb`): `insert_board` makes the board's
//! component with its outline, holes and the three parts (R1, R2 and J1;
//! the mounting holes are no parts) placed as the file has them, their
//! references, values and part numbers as properties; the header's STEP
//! model is read and boxes stand for the resistors' models, said in words.
//! The file changed (a part moved, a value changed) is noticed by the
//! `links` query and read again by `update_link`, keeping the board's
//! placement and its options; `set_board_options` reads it again with
//! other holes and the copper. Through the application:
//! `tools/ui-board-import-test.sh` and its Windows and macOS wrappers.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::ImportBody;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The sample board in a folder of its own with the header's model file,
/// and a design whose mock kernel reads that file.
fn setup(name: &str) -> (Document<MockKernel>, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("3d")).unwrap();
    std::fs::write(dir.join("sample.kicad_pcb"), mitcad_pcb::SAMPLE_BOARD).unwrap();
    std::fs::write(dir.join("3d").join("PinHeader_1x02.step"), "a model").unwrap();
    let doc = Document::new(MockKernel::default());
    let model = format!("{}/3d/PinHeader_1x02.step", base(&dir)).replace('\\', "/");
    doc.kernel().files.borrow_mut().insert(
        model,
        vec![ImportBody {
            name: Some("Header".to_owned()),
            color: None,
            shape: MockShape::imported("header", 6),
            face_colors: Vec::new(),
        }],
    );
    (doc, dir)
}

fn insert(doc: &mut Document<MockKernel>, dir: &Path) -> Value {
    run(
        doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base(dir)}),
    )
}

/// The placement of the one occurrence of the component named `name`.
fn placed(doc: &Document<MockKernel>, name: &str) -> [f64; 3] {
    let a = doc.assembly();
    let c = a
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"));
    let o = a.occurrences_of(c.uid).next().unwrap();
    o.transform.translation
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// A component's stored property, as text.
fn property(doc: &Document<MockKernel>, component: &str, set: &str, key: &str) -> Option<String> {
    let answer = query(
        doc,
        json!({"query": "property_sets", "component": component}),
    );
    let levels = answer["levels"].as_array()?;
    let level = levels.iter().find(|l| l["level"] == "component")?;
    level["sets"]
        .as_array()?
        .iter()
        .filter(|s| s["name"] == set)
        .flat_map(|s| s["properties"].as_array().cloned().unwrap_or_default())
        .find(|p| p["key"] == key && p["standing"] != true)
        .and_then(|p| p["value"].as_str().map(str::to_owned))
}

#[test]
fn insert_board_links_the_board_with_its_parts_where_the_file_places_them() {
    let (mut doc, dir) = setup("board-insert");
    let reply = insert(&mut doc, &dir);
    assert_eq!(reply["name"], "sample", "{reply}");
    assert_eq!(reply["holes"], 5, "{reply}");
    assert_eq!(reply["boxes"], 2, "{reply}");
    let names: Vec<&str> = reply["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["R1", "R2", "J1"], "{reply}");
    assert!(!reply["bodies"].as_array().unwrap().is_empty(), "{reply}");
    assert_eq!(
        reply["messages"],
        json!([
            "R1: its 3D model's file is not found, so a box of its courtyard stands for it",
            "R2: its 3D model's file is not found, so a box of its courtyard stands for it"
        ])
    );
    assert_eq!(
        reply["options"],
        json!({"holes": "all", "copper": false, "silkscreen": false})
    );
    // On the board's top face, and J1 on its bottom face.
    assert!(near(placed(&doc, "R1"), [20.0, 15.0, 1.6]));
    assert!(near(placed(&doc, "R2"), [30.0, 15.0, 1.6]));
    assert!(near(placed(&doc, "J1"), [10.0, 12.0, 0.0]));
    // The references, values and part numbers for the parts list.
    assert_eq!(
        property(&doc, "R1", "Board", "Reference").as_deref(),
        Some("R1")
    );
    assert_eq!(
        property(&doc, "R1", "Board", "Value").as_deref(),
        Some("10k")
    );
    assert_eq!(
        property(&doc, "R1", "Identity", "Part number").as_deref(),
        Some("RES-0603-10K")
    );
    assert_eq!(
        property(&doc, "J1", "Board", "Side").as_deref(),
        Some("bottom")
    );
    // A linked board: read only, its options asked for by component.
    let options = query(
        &doc,
        json!({"query": "board_options", "component": "sample"}),
    );
    assert_eq!(options["holes"], "all", "{options}");
    assert_eq!(options["file"], "sample.kicad_pcb", "{options}");
    let edit = command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "sample"}),
    );
    assert!(edit.is_err(), "{edit:?}");
    // One undo step takes it all out.
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.assembly().components.iter().all(|c| c.name != "R1"));
}

#[test]
fn a_changed_board_file_is_read_again_keeping_its_placement_and_options() {
    let (mut doc, dir) = setup("board-update");
    insert(&mut doc, &dir);
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": "sample:1",
               "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "holes": "mounting",
               "base": base(&dir)}),
    );
    let links = query(&doc, json!({"query": "links", "base": base(&dir)}));
    assert_eq!(links["links"][0]["changed"], false, "{links}");
    // R2 moved 5 mm along x, R1's value changed.
    let file = dir.join("sample.kicad_pcb");
    let text = std::fs::read_to_string(&file).unwrap();
    let changed = text.replace("(at 30 15)", "(at 35 15)").replacen(
        "\"Value\" \"10k\"",
        "\"Value\" \"22k\"",
        1,
    );
    assert_ne!(changed, text);
    std::fs::write(&file, changed).unwrap();
    let links = query(&doc, json!({"query": "links", "base": base(&dir)}));
    assert_eq!(links["links"][0]["changed"], true, "{links}");
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    assert!(near(placed(&doc, "R2"), [35.0, 15.0, 1.6]));
    assert!(near(placed(&doc, "R1"), [20.0, 15.0, 1.6]));
    assert_eq!(
        property(&doc, "R1", "Board", "Value").as_deref(),
        Some("22k")
    );
    // The board stays where it was put, read with its options.
    assert!(near(placed(&doc, "sample"), [100.0, 0.0, 0.0]));
    let options = query(
        &doc,
        json!({"query": "board_options", "component": "sample"}),
    );
    assert_eq!(options["holes"], "mounting", "{options}");
    let links = query(&doc, json!({"query": "links", "base": base(&dir)}));
    assert_eq!(links["links"][0]["changed"], false, "{links}");
}

#[test]
fn board_options_read_the_board_again_with_the_copper() {
    let (mut doc, dir) = setup("board-options");
    let reply = insert(&mut doc, &dir);
    let before = reply["bodies"].as_array().unwrap().len();
    let changed = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "copper": true,
               "base": base(&dir)}),
    );
    assert_eq!(changed["changed"], true, "{changed}");
    assert_eq!(
        changed["options"],
        json!({"holes": "all", "copper": true, "silkscreen": false})
    );
    let component = reply["component"].as_str().unwrap().parse().unwrap();
    // The copper of both sides beside the board.
    assert_eq!(doc.component_bodies(component).len(), before + 2);
    // The same options again change nothing.
    let same = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "copper": true,
               "base": base(&dir)}),
    );
    assert_eq!(same["changed"], false, "{same}");
    // Another component has none.
    let refused = command(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "R1", "copper": true}),
    );
    assert!(refused.unwrap_err().contains("not a linked circuit board"));
}

#[test]
fn a_file_that_is_not_a_board_is_refused_in_words() {
    let (mut doc, dir) = setup("board-refused");
    std::fs::write(
        dir.join("empty.kicad_pcb"),
        "(kicad_pcb (version 20240108))",
    )
    .unwrap();
    let error = command(
        &mut doc,
        json!({"cmd": "insert_board", "path": "empty.kicad_pcb", "base": base(&dir)}),
    )
    .unwrap_err();
    assert!(error.contains("no closed outline"), "{error}");
    let error = command(
        &mut doc,
        json!({"cmd": "insert_board", "path": "board.step", "base": base(&dir)}),
    )
    .unwrap_err();
    assert!(error.contains(".kicad_pcb"), "{error}");
    assert!(
        doc.assembly()
            .components
            .iter()
            .all(|c| c.name != "empty" && c.name != "board")
    );
}
