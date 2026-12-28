// SPDX-License-Identifier: MIT
//! The print orientation of inserted components (mitcad#2910) with the mock
//! kernel: a design of two blocks, one printed on its +X side (a
//! direction), the other on its bottom face, is inserted from a file
//! linked and as a copy. A linked body takes its source body's orientation
//! as a direction in its own coordinates (its faces are named anew); one
//! set on it in the holding design stays when the link is read again. A
//! copy keeps the orientations as they are. A design linked with its
//! components brings them too, with options of its own and without
//! (mitcad#6473).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, PrintOrientation};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// The bodies of a component, in the order of their ids.
fn bodies(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<BodyUid> {
    let mut bodies = doc.component_bodies(component);
    bodies.sort();
    bodies
}

/// The source design: two blocks 10 × 10 × 5, F2.b0 printed with its +X
/// side down (`side`), F4.b0 on its bottom face.
fn source(side: [f64; 3]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [20, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "set_print_orientation", "uid": "F2.b0", "down": side},
            {"cmd": "set_print_orientation", "uid": "F4.b0", "face": format!("F4:start({R})")},
        ]),
    );
    doc
}

/// A folder with the source design saved as `parts/blocks.mitcad`.
fn saved_source(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    save_source(&dir, [1.0, 0.0, 0.0]);
    dir
}

fn save_source(dir: &Path, side: [f64; 3]) {
    source(side)
        .save_file(&dir.join("parts").join("blocks.mitcad"), FileFormat::Auto)
        .unwrap();
}

fn from(dir: &Path, link: bool) -> InsertOptions {
    InsertOptions {
        link,
        base: Some(dir.to_path_buf()),
        ..InsertOptions::default()
    }
}

fn down(doc: &Document<MockKernel>, body: BodyUid) -> Option<PrintOrientation> {
    doc.print_orientation(body)
}

#[test]
fn a_linked_design_brings_its_print_orientations_as_directions() {
    let dir = saved_source("inserted-print-orientation-linked");
    let mut doc = Document::new(MockKernel::default());
    let (first, _) = doc
        .insert_component("parts/blocks.mitcad", &from(&dir, true))
        .unwrap();
    let first = bodies(&doc, first);
    assert_eq!(first.len(), 2, "{first:?}");
    assert_eq!(
        down(&doc, first[0]),
        Some(PrintOrientation::Down([1.0, 0.0, 0.0]))
    );
    // The bottom face by its outward normal.
    assert_eq!(
        down(&doc, first[1]),
        Some(PrintOrientation::Down([0.0, 0.0, -1.0]))
    );
    // One set here stays when the link is read again; the other keeps
    // the one it has.
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": first[0].to_string(), "down": [0, 0, 1]}),
    );
    save_source(&dir, [0.0, 1.0, 0.0]);
    let messages = doc.update_links(Some(&dir)).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("is updated from"), "{messages:?}");
    assert_eq!(
        down(&doc, first[0]),
        Some(PrintOrientation::Down([0.0, 0.0, 1.0]))
    );
    assert_eq!(
        down(&doc, first[1]),
        Some(PrintOrientation::Down([0.0, 0.0, -1.0]))
    );
    // A new link takes the source's new direction.
    let (second, _) = doc
        .insert_component("parts/blocks.mitcad", &from(&dir, true))
        .unwrap();
    let second = bodies(&doc, second);
    assert_eq!(
        down(&doc, second[0]),
        Some(PrintOrientation::Down([0.0, 1.0, 0.0]))
    );
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_copied_design_keeps_its_print_orientations() {
    let dir = saved_source("inserted-print-orientation-copied");
    let mut doc = Document::new(MockKernel::default());
    // A feature of the holder's own first, so that the copy's features have
    // other ids than the source's.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let (copy, _) = doc
        .insert_component("parts/blocks.mitcad", &from(&dir, false))
        .unwrap();
    let copy = bodies(&doc, copy);
    assert_eq!(copy.len(), 2, "{copy:?}");
    assert_eq!(
        down(&doc, copy[0]),
        Some(PrintOrientation::Down([1.0, 0.0, 0.0]))
    );
    // The bottom face, named after the copy's feature, not the source's F4.
    let maker = copy[1].feature.to_string();
    assert_ne!(maker, "F4");
    match down(&doc, copy[1]) {
        Some(PrintOrientation::Face(face)) => {
            assert!(face.starts_with(&format!("{maker}:start(")), "{face}");
            assert!(doc.print_bed_down(copy[1]).is_some_and(|bed| bed.is_ok()));
        }
        other => panic!("not the bottom face: {other:?}"),
    }
    mitcad_model::testing::remove_temp(&dir);
}

/// A design of components: Arm with a block printed on its +X side, Foot
/// with one on its bottom face, both turned a quarter about X where they
/// are placed (a linked component's bodies keep their own coordinates); a
/// block of the root printed on its +Y side; the option Width.
fn source_of_components() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "10 mm"}),
    );
    let block = |doc: &mut Document<MockKernel>, sketch: &str| {
        command(
            doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
                 "width": "Width", "height": 10},
                {"cmd": "add_feature", "def": {"type": "extrude",
                 "profiles": [{"sketch": sketch, "region": R}],
                 "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            ]),
        );
    };
    block(&mut doc, "F1");
    for (name, sketch) in [("Arm", "F3"), ("Foot", "F5")] {
        doc.create_component(
            Some(name),
            Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2).unwrap(),
            true,
        )
        .unwrap();
        block(&mut doc, sketch);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    command(
        &mut doc,
        json!([
            {"cmd": "set_print_orientation", "uid": "F2.b0", "down": [0, 1, 0]},
            {"cmd": "set_print_orientation", "uid": "F4.b0", "down": [1, 0, 0]},
            {"cmd": "set_print_orientation", "uid": "F6.b0", "face": format!("F6:start({R})")},
        ]),
    );
    doc
}

#[test]
fn a_design_linked_with_its_components_brings_its_print_orientations() {
    let dir = mitcad_model::testing::unique_temp_dir("inserted-print-orientation-tree");
    std::fs::write(dir.join("stand.mitcad"), source_of_components().to_json()).unwrap();
    // As it is, and with an option of its own.
    for options in [json!({}), json!({"parameters": {"Width": "20 mm"}})] {
        let mut doc = Document::new(MockKernel::default());
        let mut insert = json!({"cmd": "insert_component", "path": "stand.mitcad",
                                "base": dir.to_string_lossy()});
        for (key, value) in options.as_object().unwrap() {
            insert[key] = value.clone();
        }
        let reply = command(&mut doc, insert);
        let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
        let tree = doc
            .assembly()
            .component(linked)
            .and_then(|c| c.link.clone())
            .and_then(|l| l.tree)
            .expect("linked with its components");
        let of = |name: &str| {
            tree.components
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("no {name}: {tree:?}"))
                .component
        };
        for (component, direction) in [
            (linked, [0.0, 1.0, 0.0]),
            (of("Arm"), [1.0, 0.0, 0.0]),
            (of("Foot"), [0.0, 0.0, -1.0]),
        ] {
            let bodies = bodies(&doc, component);
            assert_eq!(bodies.len(), 1, "{options}: {bodies:?}");
            assert_eq!(
                down(&doc, bodies[0]),
                Some(PrintOrientation::Down(direction)),
                "{options}"
            );
        }
    }
    mitcad_model::testing::remove_temp(&dir);
}
