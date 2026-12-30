// SPDX-License-Identifier: MIT
//! The side that a body's print bed face puts down stays down on the body
//! that a command makes of it as it lies (mitcad#7680), on the mock kernel:
//! Save Component as Design with Replace, of a rack that holds the board's
//! component turned; Discard History with Flatten of the same, where the
//! face is in pieces by then; Discard History of a board split in halves
//! that both lie on the cut face; and the board that Save Component as
//! Design freezes. (The pieces of a Split for the print bed:
//! `split_for_bed_tests` in the print tests.)

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, PrintOrientation};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A board 40 × 10 × 5 of the active component, its top face (+Z) the
/// print bed face: the body and the face.
fn board(doc: &mut Doc) -> (BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(10.0))
        .unwrap()
        .region;
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    let board = BodyUid::new(made.uid, 0);
    let top = format!("{}:end({region})", made.uid);
    run(
        doc,
        json!({"cmd": "set_print_bed_face", "uid": board, "face": top}),
    );
    (board, top)
}

/// `Rack` with `Shelf` placed in it a quarter turn about X (Z goes to -Y),
/// a board in `Shelf`.
fn rack() -> (Doc, BodyUid, String) {
    let turn = Transform {
        linear: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        translation: [100.0, 0.0, 0.0],
    };
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Rack"), Transform::IDENTITY, true)
        .unwrap();
    doc.create_component(Some("Shelf"), turn, true).unwrap();
    let (board, top) = board(&mut doc);
    (doc, board, top)
}

/// The design's only body is a new one with this side down, a direction.
#[track_caller]
fn assert_side_down(doc: &Doc, old: BodyUid, expected: [f64; 3]) {
    let bodies = doc.bodies();
    assert_eq!(bodies.len(), 1);
    let body = bodies[0].uid;
    assert_ne!(body, old);
    let bed = doc.print_bed_down(body).expect("an orientation").unwrap();
    assert_eq!(bed.face, None);
    let near = (0..3).all(|i| (bed.down[i] - expected[i]).abs() < 1e-9);
    assert!(near, "{:?} is not {expected:?}", bed.down);
}

#[test]
fn a_replaced_component_s_board_keeps_the_side_of_its_print_bed_face_down() {
    let dir = unique_temp_dir("7680-replaced");
    let (mut doc, board, _) = rack();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let saved = run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Rack",
               "path": dir.join("Rack.mitcad"), "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    assert_side_down(&doc, board, [0.0, -1.0, 0.0]);
    remove_temp(&dir);
}

#[test]
fn a_flattened_board_keeps_the_side_of_a_print_bed_face_in_pieces_down() {
    let (mut doc, board, top) = rack();
    // The face is in two pieces: no face of the board has its name now.
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "split_face", "body": board, "faces": [top],
            "tool": {"type": "plane", "origin": [20, 0, 0], "normal": [1, 0, 0]}}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    run(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Rack", "flatten": true}),
    );
    assert_side_down(&doc, board, [0.0, -1.0, 0.0]);
}

#[test]
fn both_halves_of_a_split_board_keep_the_cut_face_on_the_bed() {
    let mut doc = Document::new(MockKernel::default());
    let (board, _) = board(&mut doc);
    let split = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "split_body", "bodies": [board],
            "tool": {"type": "plane", "origin": [20, 0, 0], "normal": [1, 0, 0]}}}),
    );
    // Each half has a cut face, both of the same name.
    let cut = format!("{}:split", split["uid"].as_str().unwrap());
    doc.kernel().surfaces.borrow_mut().insert(
        cut.clone(),
        SurfaceGeometry::Plane {
            origin: [20.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
        },
    );
    let halves: Vec<BodyUid> = doc.bodies().iter().map(|b| b.uid).collect();
    assert_eq!(halves.len(), 2);
    for half in &halves {
        run(
            &mut doc,
            json!({"cmd": "set_print_bed_face", "uid": half, "face": cut}),
        );
    }
    run(&mut doc, json!({"cmd": "discard_history"}));
    let bodies: Vec<BodyUid> = doc.bodies().iter().map(|b| b.uid).collect();
    assert_eq!(bodies.len(), 2);
    let mut faces = Vec::new();
    for body in bodies {
        assert!(!halves.contains(&body));
        let bed = doc.print_bed_face(body).expect("a print bed face");
        assert_eq!(
            bed.faces,
            std::slice::from_ref(&bed.face),
            "{body} has its face"
        );
        faces.push(bed.face);
    }
    assert_ne!(faces[0], faces[1]);
}

#[test]
fn a_frozen_board_keeps_its_print_bed_face() {
    let dir = unique_temp_dir("7680-frozen");
    let mut doc = Document::new(MockKernel::default());
    let (board, _) = board(&mut doc);
    // The component's board is the root's until the component is saved.
    let component = doc.components_from_bodies(&[board]).unwrap()[0].1;
    let path = dir.join("Board.mitcad");
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let frozen = opened.bodies()[0].uid;
    let Some(PrintOrientation::Face(face)) = opened.print_orientation(frozen) else {
        panic!("no print bed face");
    };
    let faces = opened.print_bed_face(frozen).unwrap().faces;
    assert_eq!(faces, [face], "the frozen board has the face");
    remove_temp(&dir);
}
