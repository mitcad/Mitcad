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
//! other holes, the copper and the silkscreen with its texts, and the
//! `components` query gives a board's options. Through the application:
//! `tools/ui-board-import-test.sh` and its Windows and macOS wrappers.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::exchange::{FaceColor, ImportBody};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FileFormat};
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
        json!({"holes": "all", "copper": false, "silkscreen": false, "stand_ins": true,
               "bom_excluded": false})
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
        json!({"holes": "all", "copper": true, "silkscreen": false, "stand_ins": true,
               "bom_excluded": false})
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
    // The components query gives a linked board's options, which the
    // application's Board Options… shows (mitcad#2847); a part has none.
    let components = query(&doc, json!({"query": "components"}));
    let listed = |name: &str| {
        components["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("no component {name}: {components}"))
    };
    assert_eq!(
        listed("sample")["board"],
        json!({"holes": "all", "copper": true, "silkscreen": false, "stand_ins": true,
               "bom_excluded": false})
    );
    assert!(listed("R1").get("board").is_none());
    // The silkscreen of both sides: the bottom's is J1's reference, a
    // text (mitcad#2847).
    let silkscreen = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "silkscreen": true,
               "base": base(&dir)}),
    );
    assert_eq!(silkscreen["changed"], true, "{silkscreen}");
    // Its texts are drawn: no line says one is left out.
    assert!(
        silkscreen["messages"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| !m.as_str().unwrap().contains("text")),
        "{silkscreen}"
    );
    assert_eq!(doc.component_bodies(component).len(), before + 4);
    // Another component has none.
    let refused = command(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "R1", "copper": true}),
    );
    assert!(refused.unwrap_err().contains("not a linked circuit board"));
}

/// The copper and the silkscreen are made after the drills, with the holes
/// taken out of their outlines (mitcad#3006): the drills cut the board
/// alone, so each side's copper and the top silkscreen stay one body each
/// with their looks (a drill that split a silkscreen line used to leave
/// its pieces grey), and no message says an outline is missing. The real
/// kernel: `core.board_layers` (core/tests/test_board_layers.cpp).
#[test]
fn copper_and_silkscreen_are_one_body_each_with_their_looks() {
    let (mut doc, dir) = setup("board-thin-bodies");
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base(&dir),
               "copper": true, "silkscreen": true}),
    );
    let messages = reply["messages"].to_string();
    assert!(!messages.contains("is missing"), "{messages}");
    assert!(!messages.contains("could not be built"), "{messages}");
    let bodies = query(&doc, json!({"query": "bodies"}));
    let looks = |prefix: &str| -> Vec<Value> {
        bodies
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["name"].as_str().is_some_and(|n| n.starts_with(prefix)))
            .map(|b| b["appearance"].clone())
            .collect()
    };
    assert_eq!(
        looks("Copper"),
        vec![json!("copper"), json!("copper")],
        "{bodies}"
    );
    // The top's lines and texts, the bottom's text (J1's reference,
    // mitcad#2847).
    assert_eq!(
        looks("Silkscreen"),
        vec![json!("paint_white"), json!("paint_white")],
        "{bodies}"
    );
    // Each named after its layer (the link carries the names the board's
    // design gives them), kept when the board is read again.
    let names = |doc: &Document<MockKernel>| -> Vec<String> {
        let bodies = query(doc, json!({"query": "bodies"}));
        bodies
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["name"].as_str().map(str::to_owned))
            .filter(|n| n.starts_with("Copper") || n.starts_with("Silkscreen"))
            .collect()
    };
    let layers = [
        "Copper top",
        "Copper bottom",
        "Silkscreen top",
        "Silkscreen bottom",
    ];
    assert_eq!(names(&doc), layers);
    run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "holes": "mounting",
               "base": base(&dir)}),
    );
    assert_eq!(names(&doc), layers);
    // Without the copper, the silkscreen's bodies move up and keep their
    // own names.
    run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "copper": false,
               "base": base(&dir)}),
    );
    assert_eq!(names(&doc), ["Silkscreen top", "Silkscreen bottom"]);
}

/// The header's model file with its colours, as a STEP file has them
/// (mitcad#3007): the housing dark grey with two gold faces (and one of
/// its own grey, which is no face of its own), the pins of no colour of
/// their own with one red face.
fn colored_header(doc: &Document<MockKernel>, dir: &Path) {
    let model = format!("{}/3d/PinHeader_1x02.step", base(dir)).replace('\\', "/");
    let gold = [1.0, 0.8, 0.0];
    let grey = [0.2, 0.2, 0.2];
    doc.kernel().files.borrow_mut().insert(
        model,
        vec![
            ImportBody {
                name: Some("Housing".to_owned()),
                color: Some(grey),
                shape: MockShape::imported("housing", 6),
                face_colors: vec![
                    FaceColor {
                        face: 1,
                        color: gold,
                    },
                    FaceColor {
                        face: 4,
                        color: gold,
                    },
                    FaceColor {
                        face: 5,
                        color: grey,
                    },
                ],
            },
            ImportBody {
                name: Some("Pins".to_owned()),
                color: None,
                shape: MockShape::imported("pins", 4),
                face_colors: vec![FaceColor {
                    face: 2,
                    color: [1.0, 0.0, 0.0],
                }],
            },
        ],
    );
}

/// A body's look by its appearance's name, and its faces with looks of
/// their own by their places among the body's faces.
type BodyLooks = (Option<String>, Vec<(usize, String)>);

/// The appearance names of a component's bodies.
fn component_looks(doc: &Document<MockKernel>, name: &str) -> Vec<BodyLooks> {
    let component = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .uid;
    let named = |id: &str| {
        doc.appearance(id)
            .map_or_else(|| id.to_owned(), |a| a.name.clone())
    };
    doc.component_bodies(component)
        .into_iter()
        .map(|body| {
            let faces: Vec<String> = doc
                .body_shape(body)
                .unwrap()
                .faces
                .iter()
                .map(ToString::to_string)
                .collect();
            let mut painted = Vec::new();
            for assigned in doc.face_appearances(body) {
                for face in &assigned.faces {
                    let at = faces
                        .iter()
                        .position(|f| f == face)
                        .unwrap_or_else(|| panic!("{face} is no face of {body}: {faces:?}"));
                    painted.push((at, named(&assigned.appearance)));
                }
            }
            painted.sort();
            let own = doc.body_attributes(body).appearance.map(|id| named(&id));
            (own, painted)
        })
        .collect()
}

#[test]
fn a_parts_model_keeps_its_step_colors_on_its_bodies_and_faces() {
    // The header's model is turned 90° in its footprint: its faces keep
    // their colours through the placement (mitcad#3007).
    let (mut doc, dir) = setup("board-colors");
    colored_header(&doc, &dir);
    let reply = insert(&mut doc, &dir);
    assert_eq!(reply["boxes"], 2, "{reply}");
    let gold = "Imported color 255 204 0".to_owned();
    let expected = vec![
        (
            Some("Imported color 51 51 51".to_owned()),
            vec![(1, gold.clone()), (4, gold)],
        ),
        (None, vec![(2, "Imported color 255 0 0".to_owned())]),
    ];
    assert_eq!(component_looks(&doc, "J1"), expected);
    // Read again (the board changed): the same.
    let file = dir.join("sample.kicad_pcb");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("(at 30 15)", "(at 35 15)")).unwrap();
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    assert!(near(placed(&doc, "R2"), [35.0, 15.0, 1.6]));
    assert_eq!(component_looks(&doc, "J1"), expected);
    // Other options read it again too.
    run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "holes": "mounting",
               "base": base(&dir)}),
    );
    assert_eq!(component_looks(&doc, "J1"), expected);
    // Saved and opened again as the application opens a design: its
    // links followed (the board unchanged), then evaluated (a design read
    // from its text has no bodies until then).
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    colored_header(&again, &dir);
    again.update_links(Some(&dir)).unwrap();
    again.recompute();
    assert_eq!(component_looks(&again, "J1"), expected);
}

#[test]
fn a_copper_layer_that_cannot_be_built_leaves_the_board_without_it() {
    // mitcad#3009: the top copper cannot be built; the board comes in
    // with its holes, its parts and the bottom copper, and the answer says
    // which layer is left out and why.
    let (mut doc, dir) = setup("board-layer-left-out");
    doc.kernel().extrude_fail_starts.borrow_mut().push(1.6);
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base(&dir),
               "copper": true}),
    );
    assert_eq!(reply["holes"], 5, "{reply}");
    assert_eq!(reply["components"].as_array().unwrap().len(), 3, "{reply}");
    assert_eq!(reply["layers_left_out"], json!(["copper_top"]), "{reply}");
    assert!(
        reply["messages"].as_array().unwrap().iter().any(|m| m
            == "the copper of the board's top could not be built, so it is left out: the profile \
                produced an invalid shape"),
        "{reply}"
    );
    // One body fewer than with both sides' copper: the top's.
    let (mut whole, dir) = setup("board-layer-kept");
    let full = run(
        &mut whole,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base(&dir),
               "copper": true}),
    );
    assert_eq!(full["layers_left_out"], json!([]), "{full}");
    assert_eq!(
        reply["bodies"].as_array().unwrap().len() + 1,
        full["bodies"].as_array().unwrap().len(),
        "{reply} {full}"
    );
    assert!(near(placed(&doc, "R1"), [20.0, 15.0, 1.6]));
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

/// The variable naming the header's model folder in the test below: no
/// environment sets it, and no other test uses it.
const PARTS_VARIABLE: &str = "MITCAD_TEST_3110_PARTS";

#[test]
fn a_footprint_s_model_folder_from_mitcad_s_setting_holds_on_update_and_reopening() {
    // The header's model in a folder of its own, its path naming a
    // variable that MitCad's setting gives (mitcad#3110).
    let (mut doc, dir) = setup("board-model-folders");
    let parts = dir.join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    let model_file = parts.join("PinHeader_1x02.step");
    std::fs::write(&model_file, "a model").unwrap();
    let header = |doc: &Document<MockKernel>| {
        let model = format!("{}/PinHeader_1x02.step", base(&parts)).replace('\\', "/");
        doc.kernel().files.borrow_mut().insert(
            model,
            vec![ImportBody {
                name: Some("Header".to_owned()),
                color: None,
                shape: MockShape::imported("header", 6),
                face_colors: Vec::new(),
            }],
        );
    };
    header(&doc);
    let text = mitcad_pcb::SAMPLE_BOARD.replace(
        "${KIPRJMOD}/3d/PinHeader_1x02.step",
        &format!("${{{PARTS_VARIABLE}}}/PinHeader_1x02.step"),
    );
    std::fs::write(dir.join("sample.kicad_pcb"), text).unwrap();
    let folders = || {
        [(PARTS_VARIABLE.to_owned(), base(&parts))]
            .into_iter()
            .collect()
    };
    mitcad_model::set_board_model_folders(folders());
    let says_j1 = |messages: &Value| {
        messages
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m.as_str().unwrap().contains("J1:"))
    };
    // Insert Board finds it, and the links' check finds it unchanged.
    let reply = insert(&mut doc, &dir);
    assert_eq!(reply["boxes"], 2, "{reply}");
    assert!(!says_j1(&reply["messages"]), "{reply}");
    let links = |doc: &Document<MockKernel>| {
        let links = query(doc, json!({"query": "links", "base": base(&dir)}));
        links["links"][0]["changed"].as_bool().unwrap()
    };
    assert!(!links(&doc));
    // The model changed in that folder: noticed and read again from it.
    std::fs::write(&model_file, "a changed model, longer").unwrap();
    assert!(links(&doc));
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    assert!(!says_j1(&reply["messages"]), "{reply}");
    assert!(!links(&doc));
    // Reopened: unchanged, its model found the same way.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    header(&reopened);
    assert!(!links(&reopened));
    let messages = reopened.update_links(Some(&dir)).unwrap();
    assert!(!messages.iter().any(|m| m.contains("J1:")), "{messages:?}");
    // Without the setting the variable is not set: the change is noticed,
    // and Update Link puts a box in the model's place, said in words.
    mitcad_model::set_board_model_folders(Default::default());
    assert!(links(&reopened));
    let reply = run(
        &mut reopened,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert!(
        reply["messages"].as_array().unwrap().iter().any(|m| {
            m.as_str().unwrap().contains(
                "J1: its 3D model's path uses a variable that is not set on this computer, so a \
                 box of its courtyard stands for it",
            )
        }),
        "{reply}"
    );
    // Set again: found again.
    mitcad_model::set_board_model_folders(folders());
    assert!(links(&reopened));
    let reply = run(
        &mut reopened,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert!(!says_j1(&reply["messages"]), "{reply}");
    mitcad_model::set_board_model_folders(Default::default());
}

/// The header's model read by `doc`'s mock kernel, as `setup` gives it.
fn header_model(doc: &Document<MockKernel>, dir: &Path) {
    let model = format!("{}/3d/PinHeader_1x02.step", base(dir)).replace('\\', "/");
    doc.kernel().files.borrow_mut().insert(
        model,
        vec![ImportBody {
            name: Some("Header".to_owned()),
            color: None,
            shape: MockShape::imported("header", 6),
            face_colors: Vec::new(),
        }],
    );
}

/// The sample board's file with R2 moved along x from `from` to `to`.
fn move_r2(dir: &Path, from: u32, to: u32) {
    let file = dir.join("sample.kicad_pcb");
    let text = std::fs::read_to_string(&file).unwrap();
    let moved = text.replace(&format!("(at {from} 15)"), &format!("(at {to} 15)"));
    assert_ne!(moved, text);
    std::fs::write(&file, moved).unwrap();
}

/// The lines of an answer's `messages` that say a layer could not be
/// built.
fn layer_lines(reply: &Value) -> Vec<String> {
    reply["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .filter(|m| m.contains("could not be built"))
        .collect()
}

#[test]
fn a_board_read_again_without_a_layer_that_cannot_be_built_says_which() {
    // mitcad#3161: a linked board read again after its file changed, the
    // top copper failing now: the update is taken without that layer (the
    // board, its parts and the bottom copper kept), and the answers of
    // update_link, update_links and set_board_options name the side and
    // the layer, as insert_board's does (mitcad#3009).
    let (mut doc, dir) = setup("board-update-layer-left-out");
    let inserted = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "sample.kicad_pcb", "base": base(&dir),
               "copper": true}),
    );
    assert_eq!(inserted["layers_left_out"], json!([]), "{inserted}");
    let component = inserted["component"].as_str().unwrap().parse().unwrap();
    let whole = doc.component_bodies(component).len();
    let top_copper = "sample: the copper of the board's top could not be built, so it is left \
                      out: the profile produced an invalid shape";
    let left_out = json!([{"component": inserted["component"], "name": "sample",
                           "layers": ["copper_top"]}]);
    // Update Link.
    move_r2(&dir, 30, 35);
    doc.kernel().extrude_fail_starts.borrow_mut().push(1.6);
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([inserted["component"]]), "{reply}");
    assert_eq!(reply["layers_left_out"], left_out, "{reply}");
    assert_eq!(layer_lines(&reply), [top_copper], "{reply}");
    assert!(near(placed(&doc, "R2"), [35.0, 15.0, 1.6]));
    for name in ["R1", "R2", "J1"] {
        assert!(
            doc.assembly().components.iter().any(|c| c.name == name),
            "{name}"
        );
    }
    // The top copper's body alone is gone.
    assert_eq!(doc.component_bodies(component).len(), whole - 1);
    // Read again with every layer built: none left out, no line about one.
    doc.kernel().extrude_fail_starts.borrow_mut().clear();
    move_r2(&dir, 35, 40);
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "sample", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([inserted["component"]]), "{reply}");
    assert_eq!(reply["layers_left_out"], json!([]), "{reply}");
    assert!(layer_lines(&reply).is_empty(), "{reply}");
    assert_eq!(doc.component_bodies(component).len(), whole);
    // Other options read it again: the same of the one board.
    doc.kernel().extrude_fail_starts.borrow_mut().push(1.6);
    let reply = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "holes": "mounting",
               "base": base(&dir)}),
    );
    assert_eq!(reply["changed"], true, "{reply}");
    assert_eq!(reply["layers_left_out"], json!(["copper_top"]), "{reply}");
    assert_eq!(layer_lines(&reply), [top_copper], "{reply}");
    doc.kernel().extrude_fail_starts.borrow_mut().clear();
    let reply = run(
        &mut doc,
        json!({"cmd": "set_board_options", "component": "sample", "holes": "all",
               "base": base(&dir)}),
    );
    assert_eq!(reply["layers_left_out"], json!([]), "{reply}");
    assert!(layer_lines(&reply).is_empty(), "{reply}");
    // Opened again after the file changed (update_links): the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    header_model(&reopened, &dir);
    reopened.kernel().extrude_fail_starts.borrow_mut().push(1.6);
    move_r2(&dir, 40, 45);
    let reply = run(
        &mut reopened,
        json!({"cmd": "update_links", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([inserted["component"]]), "{reply}");
    assert_eq!(reply["layers_left_out"], left_out, "{reply}");
    assert_eq!(layer_lines(&reply), [top_copper], "{reply}");
    reopened.recompute();
    assert!(near(placed(&reopened, "R2"), [45.0, 15.0, 1.6]));
    assert_eq!(reopened.component_bodies(component).len(), whole - 1);
    // Opened again with the file unchanged: nothing read, nothing left out.
    let reply = run(
        &mut reopened,
        json!({"cmd": "update_links", "base": base(&dir)}),
    );
    assert_eq!(reply["layers_left_out"], json!([]), "{reply}");
    assert!(layer_lines(&reply).is_empty(), "{reply}");
}

/// The markings board (mitcad#3192, `core/pcb/testdata/markings.kicad_pcb`):
/// with the silkscreen, the artwork on each side's solder mask is a body
/// of its own in its own look beside the silkscreen's, the two logos that
/// are only artwork on the mask make no components (R1, whose model is
/// missing, keeps its box), and all of it holds on Update Link (the file
/// changed) and on reopening.
#[test]
fn the_solder_mask_s_artwork_and_no_logo_components_hold_on_update_and_reopening() {
    let dir = mitcad_model::testing::unique_temp_dir("board-markings");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("markings.kicad_pcb");
    std::fs::write(&file, mitcad_pcb::MARKINGS_BOARD).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_board", "path": "markings.kicad_pcb", "base": base(&dir),
               "silkscreen": true}),
    );
    let names: Vec<&str> = reply["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["R1"], "{reply}");
    assert_eq!(reply["boxes"], 1, "{reply}");
    assert_eq!(reply["layers_left_out"], json!([]), "{reply}");
    assert!(!reply["messages"].to_string().contains("LOGO"), "{reply}");
    let layers = |doc: &Document<MockKernel>| -> Vec<(String, Value)> {
        let bodies = query(doc, json!({"query": "bodies"}));
        bodies
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| {
                let name = b["name"].as_str()?;
                (name.starts_with("Silkscreen") || name.starts_with("Mask"))
                    .then(|| (name.to_owned(), b["appearance"].clone()))
            })
            .collect()
    };
    let expected: Vec<(String, Value)> = [
        ("Silkscreen top", "paint_white"),
        ("Silkscreen bottom", "paint_white"),
        ("Mask openings top", "gold_polished"),
        ("Mask openings bottom", "gold_polished"),
    ]
    .into_iter()
    .map(|(n, a)| (n.to_owned(), json!(a)))
    .collect();
    let no_logos = |doc: &Document<MockKernel>| {
        let a = doc.assembly();
        a.components.iter().all(|c| !c.name.starts_with("LOGO"))
            && a.components.iter().any(|c| c.name == "R1")
    };
    assert_eq!(layers(&doc), expected);
    assert!(no_logos(&doc));
    // The file changed (R1 moved): read again, the same markings.
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("(at 30 10)", "(at 31 10)", 1)).unwrap();
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "markings", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"].as_array().unwrap().len(), 1, "{reply}");
    assert!(near(placed(&doc, "R1"), [31.0, -10.0, 1.6]));
    assert_eq!(layers(&doc), expected);
    assert!(no_logos(&doc));
    // Saved and opened again, its links followed, then evaluated.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.update_links(Some(&dir)).unwrap();
    again.recompute();
    assert_eq!(layers(&again), expected);
    assert!(no_logos(&again));
}
