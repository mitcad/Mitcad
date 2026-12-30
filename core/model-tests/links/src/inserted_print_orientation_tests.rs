// SPDX-License-Identifier: MIT
//! The print orientation of inserted components (mitcad#2910) with the mock
//! kernel: a design of two blocks, one printed on its +X side (a
//! direction), the other on its bottom face, is inserted from a file
//! linked. A linked body takes its source body's orientation as a direction
//! in its own coordinates (its faces are named anew); one set on it in the
//! holding design stays when the link is read again. A design linked with
//! its components brings them too, with options of its own and without
//! (mitcad#6473). A component saved as a design and replaced by a link to
//! it keeps the side down of the bodies placed turned in it: a direction
//! (mitcad#7671) and a print bed face (mitcad#7672). The pieces of a Split
//! for the print bed keep the split body's side down in both links, and a
//! body that Create Components from Bodies put into the saved component
//! keeps its own in the saved design (mitcad#7674).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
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
    // As a Move of the source turned it (mitcad#7673): +X down is −Z down.
    let mut moved = source([1.0, 0.0, 0.0]);
    command(
        &mut moved,
        json!({"cmd": "add_feature", "def": {"type": "move", "bodies": ["F2.b0"],
            "transform": {"type": "rotate", "axis": "y", "angle": "90 deg"}}}),
    );
    moved
        .save_file(&dir.join("parts").join("blocks.mitcad"), FileFormat::Auto)
        .unwrap();
    let (third, _) = doc
        .insert_component("parts/blocks.mitcad", &from(&dir, true))
        .unwrap();
    let third = bodies(&doc, third);
    let Some(PrintOrientation::Down(turned)) = down(&doc, third[0]) else {
        panic!("no direction down");
    };
    assert!(turned[2] < -1.0 + 1e-9, "{turned:?}");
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

/// A quarter-turn about `axis`, with a move that a direction must not take.
fn quarter(axis: [f64; 3]) -> Transform {
    let mut turn = Transform::rotation([0.0; 3], axis, std::f64::consts::FRAC_PI_2).unwrap();
    turn.translation = [50.0, 7.0, 100.0];
    turn
}

/// Asserts that the design's bodies are printed with their sides towards
/// `expected`, in the design's coordinates, down.
fn assert_down_in_design(doc: &Document<MockKernel>, expected: &[[f64; 3]], when: &str) {
    let instances = doc.instances();
    assert_eq!(instances.len(), expected.len(), "{when}");
    for (instance, expected) in instances.iter().zip(expected) {
        let body = instance.body;
        let Some(Ok(bed)) = doc.print_bed_down(body) else {
            panic!("{when}: {body} has no side down");
        };
        let found = instance.transform.apply_vector(bed.down);
        assert!(
            found
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-9),
            "{when}: {body} {found:?}, not {expected:?}"
        );
    }
}

#[test]
fn a_component_replaced_by_a_link_keeps_the_side_a_turned_body_is_printed_on() {
    let dir = mitcad_model::testing::unique_temp_dir("saved-print-orientation");
    // Board, a quarter-turn about Y in Frame, which is a quarter-turn about
    // X in the design. One block is printed on its +X side, which is Frame's
    // -Z and the design's +Y; the other on its face at -X, the design's -Y.
    let mut doc = Document::new(MockKernel::default());
    for (name, axis) in [("Frame", [1.0, 0.0, 0.0]), ("Board", [0.0, 1.0, 0.0])] {
        doc.create_component(Some(name), quarter(axis), true)
            .unwrap();
    }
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
            {"cmd": "set_print_orientation", "uid": "F2.b0", "down": [1, 0, 0]},
        ]),
    );
    let left = |doc: &Document<MockKernel>, face: &str| {
        let plane = SurfaceGeometry::Plane {
            origin: [20.0, 5.0, 2.5],
            normal: [-1.0, 0.0, 0.0],
        };
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        surfaces.insert(face.to_owned(), plane);
    };
    let face = "F4:side(c4[c3,c1])";
    left(&doc, face);
    // A fillet in the sketch gives the face another name, by which the body
    // still finds it.
    command(
        &mut doc,
        json!([
            {"cmd": "set_print_orientation", "uid": "F4.b0", "face": face},
            {"cmd": "sketch.fillet", "sketch": "F3", "a": "c3", "b": "c4", "radius": 3},
        ]),
    );
    let bed = doc.print_bed_face("F4.b0".parse().unwrap()).unwrap();
    assert_eq!((bed.face.as_str(), bed.faces.len()), (face, 1), "{bed:?}");
    assert_ne!(bed.faces[0], face);
    left(&doc, &bed.faces[0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sides = [[0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    assert_down_in_design(&doc, &sides, "before");

    let file = dir.join("frame.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Frame", "replace": true,
               "path": file.to_string_lossy(), "base": dir.to_string_lossy()}),
    );
    assert_down_in_design(&doc, &sides, "replaced by the link");

    // The saved design changed, so that the link is read again.
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved = Document::from_json(&text, MockKernel::default()).unwrap();
    saved.recompute();
    command(
        &mut saved,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "10 mm"}),
    );
    saved.save_file(&file, FileFormat::Auto).unwrap();
    let messages = doc.update_link(None, Some(&dir)).unwrap().messages;
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("is updated from"), "{messages:?}");
    assert_down_in_design(&doc, &sides, "after Update Link");
    mitcad_model::testing::remove_temp(&dir);
}

/// A mock kernel that splits a body at the cuts of a Split for the print
/// bed.
fn splitting() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.split_bounds.set(true);
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.copies_by_size.set(true);
    kernel
}

/// A board, F2.b0, printed on its top face and split for a 220 mm bed by F3
/// into two pieces with two pins, which have no orientation of their own.
fn split_board(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 400, "height": 120},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "set_print_orientation", "uid": "F2.b0", "face": format!("F2:end({R})")},
            {"cmd": "add_feature", "def": {"type": "split_for_bed", "body": "F2.b0",
              "bed_x": 220, "bed_y": 220}},
        ]),
    );
}

#[test]
fn the_pieces_of_a_split_for_the_print_bed_keep_its_side_down_in_a_link() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-bed-pieces");
    // The board's top is Frame's +Z, the design's -Y.
    let mut doc = Document::new(splitting());
    doc.create_component(Some("Frame"), quarter([1.0, 0.0, 0.0]), true)
        .unwrap();
    split_board(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sides = [[0.0, -1.0, 0.0]; 4];
    assert_down_in_design(&doc, &sides, "split");
    doc.save_file(&dir.join("shelf.mitcad"), FileFormat::Auto)
        .unwrap();

    let inserted = |file: &str| {
        let mut holder = Document::new(splitting());
        holder.insert_component(file, &from(&dir, true)).unwrap();
        holder
    };
    assert_down_in_design(&inserted("shelf.mitcad"), &sides, "inserted as a link");

    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Frame", "replace": true,
               "path": dir.join("frame.mitcad").to_string_lossy(), "base": dir.to_string_lossy()}),
    );
    assert_down_in_design(&doc, &sides, "replaced by the link");
    // The saved design is Frame, in its own coordinates.
    let sides = [[0.0, 0.0, 1.0]; 4];
    assert_down_in_design(&inserted("frame.mitcad"), &sides, "the saved design");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_component_made_from_a_body_keeps_its_side_down_in_the_saved_design() {
    let dir = mitcad_model::testing::unique_temp_dir("saved-made-body-orientation");
    // A block printed on its top face, and a piece of a board split for the
    // print bed, which lies as the board does: each made a component.
    let mut doc = Document::new(splitting());
    split_board(&mut doc);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [0, 200], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F4", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
            {"cmd": "set_print_orientation", "uid": "F5.b0", "face": format!("F5:end({R})")},
        ]),
    );
    let bodies: [BodyUid; 2] = ["F5.b0", "F3.b0"].map(|body| body.parse().unwrap());
    let made = doc.components_from_bodies(&bodies).unwrap();
    for (body, (_, component)) in bodies.into_iter().zip(made) {
        let faces = &doc.body_shape(body).unwrap().faces;
        let top = faces
            .iter()
            .position(|face| face.to_string().contains(":end("))
            .unwrap();
        let file = dir.join(format!("{component}.mitcad"));
        command(
            &mut doc,
            json!({"cmd": "save_component_as_design", "component": component.to_string(),
                   "path": file.to_string_lossy()}),
        );
        let text = std::fs::read_to_string(&file).unwrap();
        let mut saved = Document::from_json(&text, splitting()).unwrap();
        saved.recompute();
        // The copy's faces are numbered in the body's order; its top is the
        // one that points up.
        let copy = saved.bodies()[0].uid;
        saved.kernel().surfaces.borrow_mut().insert(
            format!("{}:import({top})", copy.feature),
            SurfaceGeometry::Plane {
                origin: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
            },
        );
        assert_down_in_design(&saved, &[[0.0, 0.0, 1.0]], &body.to_string());
    }
    mitcad_model::testing::remove_temp(&dir);
}
