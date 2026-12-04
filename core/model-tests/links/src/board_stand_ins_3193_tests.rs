// SPDX-License-Identifier: MIT
//! A linked circuit board's stand-ins and its parts left out of the bill
//! of materials (mitcad#3193), with the mock kernel, on the stand-ins
//! board (written for the tests: `core/pcb/testdata/stand_ins.kicad_pcb`):
//! `insert_board` and `set_board_options` take `stand_ins` and
//! `bom_excluded`, the link keeps them through reopening and Update Link,
//! a change of an included part's model is noticed, a board linked before
//! them reads with stand-ins and without those parts, and an included part
//! is not counted in the bill of materials. The stand-ins' outlines:
//! `core/pcb/src/stand_in_tests.rs` and `board_design.rs`'s tests; with the
//! real kernel on the reported board: `core.board_layers.reported_stand_ins`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::exchange::ImportBody;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let answer = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// R1's and C1's model files, which `doc`'s mock kernel reads (C2's is
/// not there).
fn models(doc: &Document<MockKernel>, dir: &Path) {
    for (model, name) in [("Part.step", "Part"), ("Capacitor.step", "Capacitor")] {
        let path = format!("{}/3d/{model}", base(dir)).replace('\\', "/");
        doc.kernel().files.borrow_mut().insert(
            path,
            vec![ImportBody {
                name: Some(name.to_owned()),
                color: None,
                shape: MockShape::imported(name, 6),
                face_colors: Vec::new(),
            }],
        );
    }
}

/// The stand-ins board in a folder of its own with R1's and C1's model
/// files, and a design whose mock kernel reads them.
fn setup(name: &str) -> (Document<MockKernel>, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("3d")).unwrap();
    std::fs::write(dir.join("stand_ins.kicad_pcb"), mitcad_pcb::STAND_INS_BOARD).unwrap();
    for model in ["Part.step", "Capacitor.step"] {
        std::fs::write(dir.join("3d").join(model), "a model").unwrap();
    }
    let doc = Document::new(MockKernel::default());
    models(&doc, &dir);
    (doc, dir)
}

fn insert(doc: &mut Document<MockKernel>, dir: &Path, options: Value) -> Value {
    let mut command = json!({"cmd": "insert_board", "path": "stand_ins.kicad_pcb",
                             "base": base(dir)});
    for (key, value) in options.as_object().unwrap() {
        command[key] = value.clone();
    }
    run(doc, command)
}

fn names(reply: &Value) -> Vec<String> {
    reply["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_owned())
        .collect()
}

fn options(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "board_options", "component": "stand_ins"}),
    )
}

/// Whether the `links` query finds the board changed.
fn changed(doc: &Document<MockKernel>, dir: &Path) -> bool {
    let links = query(doc, json!({"query": "links", "base": base(dir)}));
    links["links"][0]["changed"].as_bool().unwrap()
}

fn component_names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.assembly()
        .components
        .iter()
        .map(|c| c.name.clone())
        .collect()
}

#[test]
fn both_choices_hold_through_reopening_and_update_link() {
    let (mut doc, dir) = setup("board-stand-ins-kept");
    let reply = insert(
        &mut doc,
        &dir,
        json!({"stand_ins": false, "bom_excluded": true}),
    );
    // Only the parts with a model that can be read: R1, and C1 left out
    // of the bill of materials; no stand-ins.
    assert_eq!(names(&reply), ["R1", "C1"], "{reply}");
    assert_eq!(reply["boxes"], 0, "{reply}");
    assert_eq!(reply["holes"], 2, "{reply}");
    assert_eq!(
        reply["options"],
        json!({"holes": "all", "copper": false, "silkscreen": false, "stand_ins": false,
               "bom_excluded": true})
    );
    let given = options(&doc);
    assert_eq!(given["stand_ins"], false, "{given}");
    assert_eq!(given["bom_excluded"], true, "{given}");
    assert!(!changed(&doc, &dir));

    // Reopened: the same options, nothing changed.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    models(&reopened, &dir);
    let given = options(&reopened);
    assert_eq!(given["stand_ins"], false, "{given}");
    assert_eq!(given["bom_excluded"], true, "{given}");
    assert!(!changed(&reopened, &dir));

    // The board's file changed: Update Link reads it with both choices.
    let file = dir.join("stand_ins.kicad_pcb");
    let text = std::fs::read_to_string(&file).unwrap();
    let edited = text.replace("\"Value\" \"1k\"", "\"Value\" \"2k\"");
    assert_ne!(edited, text);
    std::fs::write(&file, edited).unwrap();
    assert!(changed(&reopened, &dir));
    let reply = run(
        &mut reopened,
        json!({"cmd": "update_link", "component": "stand_ins", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    let given = options(&reopened);
    assert_eq!(given["stand_ins"], false, "{given}");
    assert_eq!(given["bom_excluded"], true, "{given}");
    let components = component_names(&reopened);
    assert!(components.contains(&"C1".to_owned()), "{components:?}");
    assert!(!components.contains(&"H1".to_owned()), "{components:?}");
    assert!(!changed(&reopened, &dir));

    // C1's model changed: noticed, as the models of the bill of
    // materials' parts are.
    std::fs::write(
        dir.join("3d").join("Capacitor.step"),
        "a changed model, longer",
    )
    .unwrap();
    assert!(changed(&reopened, &dir));
    run(
        &mut reopened,
        json!({"cmd": "update_link", "component": "stand_ins", "base": base(&dir)}),
    );
    assert!(!changed(&reopened, &dir));
}

#[test]
fn an_excluded_part_s_model_counts_for_the_link_only_when_it_comes_in() {
    let (mut doc, dir) = setup("board-stand-ins-digest");
    let reply = insert(&mut doc, &dir, json!({}));
    assert!(!names(&reply).contains(&"C1".to_owned()), "{reply}");
    // C1 does not come in: its model's change is no change of the board.
    std::fs::write(
        dir.join("3d").join("Capacitor.step"),
        "a changed model, longer",
    )
    .unwrap();
    assert!(!changed(&doc, &dir));
}

#[test]
fn a_board_linked_before_the_choices_reads_with_stand_ins_and_without_excluded_parts() {
    let (mut doc, dir) = setup("board-stand-ins-older");
    let reply = insert(&mut doc, &dir, json!({}));
    assert_eq!(
        reply["options"],
        json!({"holes": "all", "copper": false, "silkscreen": false, "stand_ins": true,
               "bom_excluded": false})
    );
    assert_eq!(
        names(&reply),
        ["U1", "U2", "U3", "U4", "H1", "H2", "R1"],
        "{reply}"
    );
    assert_eq!(reply["boxes"], 6, "{reply}");
    // The defaults are not written: the link is stored as one written
    // before the choices were asked for, and its digest is the same.
    let saved = doc.to_json();
    assert!(!saved.contains("\"stand_ins\":"), "the defaults are stored");
    assert!(
        !saved.contains("\"bom_excluded\":"),
        "the defaults are stored"
    );
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    models(&reopened, &dir);
    let given = options(&reopened);
    assert_eq!(given["stand_ins"], true, "{given}");
    assert_eq!(given["bom_excluded"], false, "{given}");
    assert!(!changed(&reopened, &dir));
    // Board Options turns the stand-ins off and on again.
    let mut doc = reopened;
    let off = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "stand_ins", "stand_ins": false,
               "base": base(&dir)}),
    );
    assert_eq!(off["changed"], true, "{off}");
    assert_eq!(off["options"]["stand_ins"], false, "{off}");
    let components = component_names(&doc);
    assert!(!components.contains(&"H1".to_owned()), "{components:?}");
    assert!(components.contains(&"R1".to_owned()), "{components:?}");
    let on = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "stand_ins", "stand_ins": true,
               "base": base(&dir)}),
    );
    assert_eq!(on["changed"], true, "{on}");
    assert!(component_names(&doc).contains(&"H1".to_owned()));
    // The components query gives them too.
    let components = query(&doc, json!({"query": "components"}));
    let board = components["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "stand_ins")
        .unwrap();
    assert_eq!(board["board"]["stand_ins"], true, "{board}");
    assert_eq!(board["board"]["bom_excluded"], false, "{board}");
}

#[test]
fn an_included_part_left_out_of_the_bill_of_materials_is_not_counted() {
    let (mut doc, dir) = setup("board-stand-ins-bom");
    insert(&mut doc, &dir, json!({"bom_excluded": true}));
    let parts = query(&doc, json!({"query": "parts_list", "view": "parts"}));
    let row = |name: &str| {
        parts["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("no row {name}: {parts}"))
    };
    let c1 = row("C1");
    assert_eq!(c1["bom_structure"], "Reference", "{c1}");
    assert_eq!(c1["quantity"], 0, "{c1}");
    assert!(c1["item"].is_null(), "{c1}");
    let r1 = row("R1");
    assert_eq!(r1["bom_structure"], "Normal", "{r1}");
    assert_eq!(r1["quantity"], 1, "{r1}");
    // Saved and opened as a design file, it stays so.
    let file = dir.join("holder.mitcad");
    doc.save_file(&file, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut opened = Document::from_json_at(&text, &file, MockKernel::default()).unwrap();
    models(&opened, &dir);
    opened.update_links(Some(&dir)).unwrap();
    opened.recompute();
    let parts = query(&opened, json!({"query": "parts_list", "view": "parts"}));
    let c1 = parts["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "C1")
        .cloned()
        .unwrap_or_else(|| panic!("no row C1: {parts}"));
    assert_eq!(c1["bom_structure"], "Reference", "{c1}");
    assert_eq!(c1["quantity"], 0, "{c1}");
}
