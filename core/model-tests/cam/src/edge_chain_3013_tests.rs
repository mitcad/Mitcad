// SPDX-License-Identifier: MIT
//! Select Chain (mitcad#3013, GitHub mitcad/Mitcad#1025): the
//! `cam_edge_chain` query on the mock kernel. One picked edge stands for
//! the loop of the level face beside it that holds it, from the edge round
//! the loop counterclockwise seen from above the work plane, however the
//! kernel lists and turns the boundary's curves:
//!
//! - a 40 x 30 x 10 box whose top's boundary holds the outside (listed
//!   clockwise), a slot's loop (listed from its third edge) and a round
//!   hole: an edge of the slot gives the slot's four edges, one of the
//!   outside the outside's four, the hole's edge the hole alone;
//! - a vertical edge, an edge between two level faces, a loop that meets
//!   another at a corner and a loop that does not close are refused in
//!   words, without ids or coordinates;
//! - a component placed twice, once turned a quarter about X: the same
//!   edge gives the loop of its side face in the turned placement (level
//!   there) and of its top in the other one, each by its occurrence.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::{Curve3, Plane};
use mitcad_model::notice::user_text_leaks;
use mitcad_model::testing::MockKernel;
use mitcad_model::{EdgeName, FaceName};
use mitcad_model_api::DocumentApi;

const TOP: &str = "F1:top";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A router on grbl with a 6 mm flat end mill.
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

fn face(name: &str) -> FaceName {
    name.parse().unwrap()
}

fn edge(a: &str, b: &str) -> EdgeName {
    EdgeName::new(face(a), face(b))
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The edges of a loop of lines through `points` (at their own heights),
/// edge `i` from point `i` to the next named `names[i]`.
fn loop_lines(points: &[[f64; 3]], names: &[EdgeName]) -> Vec<(EdgeName, Curve3)> {
    let n = points.len();
    (0..n)
        .map(|i| (names[i].clone(), line(points[i], points[(i + 1) % n])))
        .collect()
}

/// The planes of the box F1's faces (40 x 30 x 10 from the origin), with
/// their normals out of the material, in its component's coordinates.
fn box_planes(kernel: &MockKernel) {
    kernel.measures_selections.set(true);
    let mut planes = kernel.side_planes.borrow_mut();
    for (name, origin, normal) in [
        ("F1:top", [20.0, 15.0, 10.0], [0.0, 0.0, 1.0]),
        ("F1:bottom", [20.0, 15.0, 0.0], [0.0, 0.0, -1.0]),
        ("F1:side0", [20.0, 0.0, 5.0], [0.0, -1.0, 0.0]),
        ("F1:side1", [40.0, 15.0, 5.0], [1.0, 0.0, 0.0]),
        ("F1:side2", [20.0, 30.0, 5.0], [0.0, 1.0, 0.0]),
        ("F1:side3", [0.0, 15.0, 5.0], [-1.0, 0.0, 0.0]),
    ] {
        planes.insert(name.to_owned(), Plane { origin, normal });
    }
}

fn box_feature() -> Value {
    json!({"cmd": "add_feature", "def": {"type": "box",
        "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 40, "width": 30, "height": 10, "operation": "new_body"}})
}

/// The edges of the box's outside round its top, the outside's own.
fn outside() -> Vec<EdgeName> {
    (0..4).map(|i| edge(TOP, &format!("F1:side{i}"))).collect()
}

/// The slot's edges round the top: the top and the slot's walls (F9).
fn slot() -> Vec<EdgeName> {
    (0..4).map(|i| edge(TOP, &format!("F9:side{i}"))).collect()
}

fn hole() -> EdgeName {
    edge(TOP, "F7:side0")
}

/// The box with its top's boundary: the outside listed clockwise (each
/// line turned back), the slot from (10, 10) to (30, 20) listed from its
/// third edge, and a round hole of 4 mm at (34, 6) between them.
fn plate() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    box_planes(&kernel);
    let z = 10.0;
    let corners = [
        [0.0, 0.0, z],
        [40.0, 0.0, z],
        [40.0, 30.0, z],
        [0.0, 30.0, z],
    ];
    let mut boundary: Vec<(EdgeName, Curve3)> = loop_lines(&corners, &outside())
        .into_iter()
        .map(|(name, curve)| match curve {
            Curve3::Line { start, end } => (name, line(end, start)),
            other => (name, other),
        })
        .collect();
    let slot_corners = [
        [10.0, 10.0, z],
        [30.0, 10.0, z],
        [30.0, 20.0, z],
        [10.0, 20.0, z],
    ];
    let mut slot_edges = loop_lines(&slot_corners, &slot());
    slot_edges.rotate_left(2);
    boundary.splice(2..2, slot_edges);
    boundary.insert(
        1,
        (
            hole(),
            Curve3::Conic {
                center: [34.0, 6.0, z],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 2.0,
                minor: 2.0,
                start: 0.0,
                end: std::f64::consts::TAU,
                closed: true,
            },
        ),
    );
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(TOP.into(), boundary);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            box_feature(),
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"machine": "router"}},
        ]),
    );
    doc
}

fn chain_request(edge: &EdgeName) -> Value {
    json!({"query": "cam_edge_chain", "setup": 1, "body": "F1.b0", "edge": edge.to_string()})
}

fn chain(doc: &Document<MockKernel>, edge: &EdgeName) -> Value {
    query(doc, chain_request(edge))
}

fn names(edges: &[EdgeName], order: &[usize]) -> Value {
    json!(
        order
            .iter()
            .map(|&i| edges[i].to_string())
            .collect::<Vec<_>>()
    )
}

/// The query's refusal of `request`, checked to be plain words.
fn refusal(doc: &Document<MockKernel>, request: &Value) -> String {
    let message = match doc.query(&request.to_string()) {
        Ok(answer) => panic!("{request} was answered: {answer}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(user_text_leaks(&message), None, "{message}");
    message
}

#[test]
fn a_slot_edge_gives_the_slot_and_an_outside_edge_the_outside() {
    let doc = plate();
    // The slot's right edge: the slot's four, counterclockwise from it.
    let answer = chain(&doc, &slot()[1]);
    assert_eq!(answer["face"], TOP, "{answer}");
    assert_eq!(answer["edges"], names(&slot(), &[1, 2, 3, 0]), "{answer}");
    // Its left edge: the same loop from there.
    let answer = chain(&doc, &slot()[3]);
    assert_eq!(answer["edges"], names(&slot(), &[3, 0, 1, 2]), "{answer}");
    // An outside edge: the outside's four, counterclockwise though the
    // kernel lists them clockwise; neither the slot nor the hole.
    let answer = chain(&doc, &outside()[3]);
    assert_eq!(answer["face"], TOP, "{answer}");
    assert_eq!(
        answer["edges"],
        names(&outside(), &[3, 0, 1, 2]),
        "{answer}"
    );
    // The hole's one round edge is its own loop.
    let answer = chain(&doc, &hole());
    assert_eq!(answer["edges"], json!([hole().to_string()]), "{answer}");
}

#[test]
fn an_edge_beside_no_level_face_or_two_is_refused() {
    let doc = plate();
    // A vertical edge: both its faces are walls.
    let message = refusal(&doc, &chain_request(&edge("F1:side0", "F1:side1")));
    assert_eq!(
        message,
        "The edge borders no face level with the work plane: pick its edges one by one."
    );
    // Between the top and the bottom (two level faces): which loop is
    // meant cannot be told.
    let message = refusal(&doc, &chain_request(&edge("F1:bottom", TOP)));
    assert_eq!(
        message,
        "The edge lies between two faces level with the work plane: pick its edges one by one."
    );
}

/// The box with `boundary` as its top's.
fn plate_with(boundary: Vec<(EdgeName, Curve3)>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    box_planes(&kernel);
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(TOP.into(), boundary);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            box_feature(),
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"machine": "router"}},
        ]),
    );
    doc
}

#[test]
fn a_loop_that_meets_another_or_stays_open_is_refused() {
    let z = 10.0;
    // Two squares that share the corner (10, 10).
    let first: Vec<EdgeName> = (0..4).map(|i| edge(TOP, &format!("F5:side{i}"))).collect();
    let second: Vec<EdgeName> = (0..4).map(|i| edge(TOP, &format!("F6:side{i}"))).collect();
    let mut boundary = loop_lines(
        &[
            [0.0, 0.0, z],
            [10.0, 0.0, z],
            [10.0, 10.0, z],
            [0.0, 10.0, z],
        ],
        &first,
    );
    boundary.extend(loop_lines(
        &[
            [10.0, 10.0, z],
            [20.0, 10.0, z],
            [20.0, 20.0, z],
            [10.0, 20.0, z],
        ],
        &second,
    ));
    let doc = plate_with(boundary);
    let message = refusal(&doc, &chain_request(&first[0]));
    assert_eq!(
        message,
        "The outline round the edge meets another outline at a corner: pick its edges one by one."
    );
    // A square with an edge missing.
    let mut boundary = loop_lines(
        &[
            [0.0, 0.0, z],
            [10.0, 0.0, z],
            [10.0, 10.0, z],
            [0.0, 10.0, z],
        ],
        &first,
    );
    boundary.remove(2);
    let doc = plate_with(boundary);
    let message = refusal(&doc, &chain_request(&first[0]));
    assert_eq!(
        message,
        "The outline round the edge does not close: pick its edges one by one."
    );
    // An edge of a face the edge does not bound.
    let message = refusal(&doc, &chain_request(&edge(TOP, "F8:side0")));
    assert_eq!(
        message,
        "The edge is not found round the level face beside it: pick its edges one by one."
    );
}

#[test]
fn a_placed_occurrence_gives_the_loop_level_in_its_placement() {
    let kernel = MockKernel::default();
    box_planes(&kernel);
    // The side F1:side0 (y 0) and the top (z 10), in the component.
    let (l, w, h) = (40.0, 30.0, 10.0);
    let side_edges = [
        edge("F1:bottom", "F1:side0"),
        edge("F1:side0", "F1:side1"),
        edge("F1:side0", TOP),
        edge("F1:side0", "F1:side3"),
    ];
    kernel.face_boundaries.borrow_mut().insert(
        "F1:side0".into(),
        loop_lines(
            &[[0.0, 0.0, 0.0], [l, 0.0, 0.0], [l, 0.0, h], [0.0, 0.0, h]],
            &side_edges,
        ),
    );
    kernel.face_boundaries.borrow_mut().insert(
        TOP.into(),
        loop_lines(
            &[[0.0, 0.0, h], [l, 0.0, h], [l, w, h], [0.0, w, h]],
            &outside(),
        ),
    );
    let mut doc = Document::new(kernel);
    // Placed turned a quarter about X (its side y 0 faces down, level),
    // then copied unturned.
    let created = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Block",
               "transform": {"translation": [0, 0, 40],
                             "rotation": {"axis": [1, 0, 0], "angle": FRAC_PI_2}}}),
    );
    command(
        &mut doc,
        json!([
            box_feature(),
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    let copied = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Block:1",
               "transform": {"translation": [100, 0, 0]}}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"machine": "router"}},
        ]),
    );
    let turned = created["occurrence"].as_str().unwrap();
    let plain = copied["occurrence"].as_str().unwrap();
    let picked = edge("F1:side0", TOP);
    let in_occurrence = |occurrence: &str| {
        json!({"query": "cam_edge_chain", "setup": 1, "body": "F1.b0",
               "edge": picked.to_string(), "occurrence": occurrence})
    };
    // Turned: the side is the level face; seen from above its corners
    // (0, 0), (40, 0), (40, -10), (0, -10) go clockwise as listed, so the
    // loop goes on from the top edge to the side1 edge.
    let answer = query(&doc, in_occurrence(turned));
    assert_eq!(answer["face"], "F1:side0", "{answer}");
    let side: Vec<EdgeName> = side_edges.to_vec();
    assert_eq!(answer["edges"], names(&side, &[2, 1, 0, 3]), "{answer}");
    // Unturned: the top, its outside from the same edge.
    let answer = query(&doc, in_occurrence(plain));
    assert_eq!(answer["face"], TOP, "{answer}");
    assert_eq!(
        answer["edges"],
        names(&outside(), &[0, 1, 2, 3]),
        "{answer}"
    );
    // Without the occurrence the placement cannot be told.
    let request = json!({"query": "cam_edge_chain", "setup": 1, "body": "F1.b0",
                         "edge": picked.to_string()});
    let message = refusal(&doc, &request);
    assert!(message.contains("placed more than once"), "{message}");
}
