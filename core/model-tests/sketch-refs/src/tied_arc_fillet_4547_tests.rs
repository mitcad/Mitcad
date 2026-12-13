// SPDX-License-Identifier: MIT
//! A fillet on an edge whose name a sketch change leaves tied between two
//! arcs of one circle (mitcad#4547, a follow-up of mitcad#4490), with the
//! mock kernel: when the fillet's name found its edge, the fillet kept
//! where the edge's middle was; tied, it takes the arc whose middle is
//! nearest to that place, with the warning of a renamed edge, also in the
//! design reopened from its file. Arcs equally near stay a question, and a
//! design saved without the place (an older one) keeps today's question.
//!
//! The block's front face stands for the side face of a circle a sketch
//! change cut into two pieces as like the old name each (the kernel names
//! it so, `MockKernel::renamed_faces`); the edges' curves are arcs of one
//! circle (`MockKernel::edge_curves`).

use serde_json::{Value, json};

use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const RECT: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The block's top (Extrude1's end) and its front face, which the fillet's
/// edge runs between.
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const FRONT: &str = "F2:side(c1[c4,c2])";
/// The front face's two pieces after the change, each as like its old
/// name: the same own curve, one of its curves shared, no end in place.
const PIECE_0: &str = "F2:side(c1[c5,c5]#0)";
const PIECE_1: &str = "F2:side(c1[c5,c5]#1)";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn face(text: &str) -> FaceName {
    text.parse().unwrap()
}

fn edge(side: &str) -> EdgeName {
    EdgeName::new(face(TOP), face(side))
}

/// An arc of the circle of radius 20 about (30, 0) in the top's plane
/// (z = 10), counter-clockwise from `start` to `end` degrees.
fn arc(start: f64, end: f64) -> CurveGeometry {
    let at = |angle: f64| {
        let a = angle.to_radians();
        [30.0 + 20.0 * a.cos(), 20.0 * a.sin(), 10.0]
    };
    CurveGeometry::Circle {
        center: [30.0, 0.0, 10.0],
        normal: [0.0, 0.0, 1.0],
        radius: 20.0,
        start: at(start),
        end: at(end),
    }
}

/// The front face named as its two pieces from the next extrusion on,
/// their edges with the top the arcs `pieces` (of PIECE_0, of PIECE_1).
fn cut_in_two(kernel: &MockKernel, pieces: [CurveGeometry; 2]) {
    kernel.renamed_faces.borrow_mut().insert(
        FRONT.to_owned(),
        vec![PIECE_0.to_owned(), PIECE_1.to_owned()],
    );
    let mut curves = kernel.edge_curves.borrow_mut();
    for (piece, curve) in [PIECE_0, PIECE_1].into_iter().zip(pieces) {
        curves.insert(edge(piece).to_string(), curve);
    }
}

/// Sketch1 (F1) with a 60 x 40 rectangle extruded 10 by Extrude1 (F2), and
/// Fillet1 (F3) on the edge between its top and its front face, an arc
/// whose middle is at 270 degrees. The fillet finds its edge by its name,
/// without a warning.
fn filleted_block() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel
        .edge_curves
        .borrow_mut()
        .insert(edge(FRONT).to_string(), arc(240.0, 300.0));
    let mut doc = Document::new(kernel);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": RECT}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, 2), FeatureStatus::Ok);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0",
               "edges": [edge(FRONT)], "radius": 1}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    assert!(doc.warnings(FeatureUid(3)).is_empty());
    doc
}

/// A change in Sketch1 (the rectangle 61 wide): Extrude1 and the fillet
/// are computed again.
fn change_the_sketch(doc: &mut Document<MockKernel>) {
    let parameters = query(doc, json!({"query": "parameters"}));
    let width = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["expression"]
                .as_str()
                .is_some_and(|e| e.starts_with("60"))
        })
        .unwrap_or_else(|| panic!("no width: {parameters}"));
    // (The reply names the first feature that fails after the change, if
    // any: the fillet where it cannot settle its tie.)
    let changed = command(
        doc,
        json!({"cmd": "set_parameter", "name": width["name"], "value": 61}),
    );
    assert_eq!(status(doc, 2), FeatureStatus::Ok, "{changed}");
    let value = query(doc, json!({"query": "parameters"}));
    assert!(
        value
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == width["name"] && p["value"] == 61.0),
        "{changed} {value}"
    );
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
}

/// The edges the fillet rounded, by the names of its faces.
fn filleted(doc: &Document<MockKernel>) -> Vec<FaceName> {
    doc.body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("the body")
        .faces
        .iter()
        .filter(|f| f.role == "fillet")
        .cloned()
        .collect()
}

/// The fillet is on the second piece's edge, the nearer to its old place,
/// and says what it found.
fn on_the_nearer_arc(doc: &Document<MockKernel>, when: &str) {
    assert_eq!(status(doc, 3), FeatureStatus::Ok, "{when}");
    assert_eq!(
        filleted(doc),
        [FaceName::fillet(FeatureUid(3), edge(PIECE_1))],
        "{when}"
    );
    assert_eq!(
        doc.warnings(FeatureUid(3)).to_vec(),
        [format!(
            "edge {} found as {} after a change in Sketch1",
            edge(FRONT),
            edge(PIECE_1)
        )],
        "{when}"
    );
}

/// The fillet fails as a tie: ambiguous, with both pieces' edges.
fn ambiguous(doc: &Document<MockKernel>, when: &str) {
    let FeatureStatus::Failed(error) = status(doc, 3) else {
        panic!("{when}: the fillet is {:?}", status(doc, 3));
    };
    let said = format!("{} {}", error.message, error.detail);
    assert!(said.contains("ambiguous"), "{when}: {said}");
    for piece in [PIECE_0, PIECE_1] {
        assert!(said.contains(&edge(piece).to_string()), "{when}: {said}");
    }
}

/// The front face's two pieces: the first's arc has its middle at 200
/// degrees, the second's at 290, nearer the old edge's 270. By name order
/// the first would come first; the fillet takes the second. A design
/// reopened from its file does the same; one whose file has no places (as
/// written before them) asks.
#[test]
fn a_fillet_on_tied_arcs_keeps_the_nearer_arc() {
    let pieces = || [arc(170.0, 230.0), arc(260.0, 320.0)];
    let mut doc = filleted_block();
    cut_in_two(doc.kernel(), pieces());
    change_the_sketch(&mut doc);
    on_the_nearer_arc(&doc, "after the change");

    // The design file keeps the place, by the name the definition holds.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let places = &file["edge_places"]["F3"];
    let at = places[edge(FRONT).to_string()]
        .as_array()
        .unwrap_or_else(|| panic!("no place: {}", file["edge_places"]));
    let at: Vec<f64> = at.iter().map(|c| c.as_f64().unwrap()).collect();
    assert!(
        at.iter()
            .zip([30.0, -20.0, 10.0])
            .all(|(a, b)| (a - b).abs() <= 1e-9),
        "{at:?}"
    );

    let kernel = MockKernel::default();
    cut_in_two(&kernel, pieces());
    let mut reopened = Document::from_json(&saved, kernel).unwrap();
    reopened.recompute();
    on_the_nearer_arc(&reopened, "reopened");

    let mut older = file;
    assert!(
        older
            .as_object_mut()
            .unwrap()
            .remove("edge_places")
            .is_some()
    );
    let kernel = MockKernel::default();
    cut_in_two(&kernel, pieces());
    let mut reopened = Document::from_json(&older.to_string(), kernel).unwrap();
    reopened.recompute();
    ambiguous(&reopened, "reopened without the places");

    // Rolled back before the fillet, the design writes the same place: the
    // one the fillet's last evaluation needed.
    doc.set_marker(2).unwrap();
    let rolled_back: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(rolled_back["edge_places"], file["edge_places"]);
}

/// A real tie: the pieces' arcs have their middles at 230 and 310 degrees,
/// as near the old edge's 270 each. The fillet still asks which.
#[test]
fn a_fillet_on_arcs_equally_near_stays_a_question() {
    let mut doc = filleted_block();
    cut_in_two(doc.kernel(), [arc(200.0, 260.0), arc(280.0, 340.0)]);
    change_the_sketch(&mut doc);
    ambiguous(&doc, "after the change");
}
