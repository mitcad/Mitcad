// SPDX-License-Identifier: MIT
//! Measure on a single open edge of a surface body (mitcad#6374, GitHub
//! mitcad/Mitcad#1902) with the mock kernel: the measure query's selection
//! takes `{"body", "opening", "at"}`, the edge of the opening nearest the
//! point, and measures it as any edge: a straight one's length, a round
//! one's length, circle and axis; against a face, a named edge and another
//! open edge; placed by its component's occurrence; the entity form the
//! view lists; an opening that is gone and a pick given in half refused in
//! words. The same on the real kernel:
//! `tools/cli/tests/measure_open_edges_6374.json`.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn measure(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// One selection measured alone.
fn alone(doc: &Document<MockKernel>, a: Value) -> Value {
    measure(doc, json!({"query": "measure", "a": a}))["a"].clone()
}

/// Two selections measured.
fn pair(doc: &Document<MockKernel>, a: Value, b: Value) -> Value {
    measure(doc, json!({"query": "measure", "a": a, "b": b}))
}

fn refused(doc: &Document<MockKernel>, a: Value) -> String {
    let query = json!({"query": "measure", "a": a});
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn near(actual: &Value, expected: f64) {
    let value = actual
        .as_f64()
        .unwrap_or_else(|| panic!("{actual} is no number"));
    assert!(
        (value - expected).abs() < 1e-6,
        "{value} instead of {expected}"
    );
}

fn near_point(actual: &Value, expected: [f64; 3]) {
    for (i, expected) in expected.into_iter().enumerate() {
        near(&actual[i], expected);
    }
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

fn circle(center: [f64; 3], radius: f64) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 1.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end: TAU,
        closed: true,
    }
}

/// A surface 10 up from the line (0, 0) to (20, 0) on XY, in the active
/// component, whose open edges the mock kernel gives: the bottom, the top
/// and a side, a hole of radius 2 round (10, 0, 5) and one of radius 3
/// round (50, 0, 5). Its sketch is `sketch`, its body the next feature's.
fn surface(doc: &mut Document<MockKernel>, sketch: &str) {
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures_edge_lengths.set(true);
    doc.kernel().free_edge_curves.borrow_mut().insert(
        0,
        vec![
            line([0.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            line([0.0, 0.0, 10.0], [20.0, 0.0, 10.0]),
            line([0.0, 0.0, 0.0], [0.0, 0.0, 10.0]),
            circle([10.0, 0.0, 5.0], 2.0),
            circle([50.0, 0.0, 5.0], 3.0),
        ],
    );
    command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [0, 0], "end": [20, 0]}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "surface": true,
            "operation": "new_body",
            "curves": {"sketch": sketch, "curves": [made["made"][0]]},
            "extent": {"type": "distance", "distance": 10}}}),
    );
}

/// The opening of a one-face surface body.
fn opening(doc: &Document<MockKernel>, body: &str) -> Value {
    let shape = doc.body_shape(body.parse().unwrap()).expect("a body");
    assert_eq!(shape.faces.len(), 1, "a one-face surface");
    json!({"faces": [shape.faces[0].to_string()]})
}

fn open_edge(doc: &Document<MockKernel>, body: &str, at: [f64; 3]) -> Value {
    json!({"body": body, "opening": opening(doc, body), "at": at})
}

const TOP: [f64; 3] = [10.0, 0.0, 10.0];
/// The half way points of the two holes' circles.
const HOLE: [f64; 3] = [8.0, 0.0, 5.0];
const FAR_HOLE: [f64; 3] = [47.0, 0.0, 5.0];

#[test]
fn an_open_edge_is_measured_as_any_edge() {
    let mut doc = Document::new(MockKernel::default());
    surface(&mut doc, "F1");
    let top = alone(&doc, open_edge(&doc, "F2.b0", TOP));
    assert_eq!(top["kind"], "edge");
    near(&top["length"], 20.0);
    assert!(top.get("circle").is_none(), "{top}");
    // The nearest edge to the point, though the point lies on none.
    let side = alone(&doc, open_edge(&doc, "F2.b0", [-1.0, 0.5, 5.0]));
    near(&side["length"], 10.0);
    let hole = alone(&doc, open_edge(&doc, "F2.b0", HOLE));
    assert_eq!(hole["kind"], "edge");
    near(&hole["length"], 4.0 * PI);
    near(&hole["circle"]["radius"], 2.0);
    near(&hole["circle"]["sweep"], TAU);
    near_point(&hole["circle"]["center"], [10.0, 0.0, 5.0]);
    near_point(&hole["axis"]["origin"], [10.0, 0.0, 5.0]);
    near_point(&hole["axis"]["direction"], [0.0, 1.0, 0.0]);
    // Measuring it changes no body.
    assert_eq!(
        doc.body_shape("F2.b0".parse().unwrap())
            .unwrap()
            .faces
            .len(),
        1
    );
}

#[test]
fn an_open_edge_is_measured_against_a_second_pick() {
    let mut doc = Document::new(MockKernel::default());
    surface(&mut doc, "F1");
    // A block F4.b0 at x 40 to 60, y 0 to 20, z 0 to 20.
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [40, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let top = open_edge(&doc, "F2.b0", TOP);
    let face = json!({"body": "F4.b0", "face": format!("F4:end({R})")});
    // From (20, 0, 10) to the face's corner at (40, 0, 20).
    let to_face = pair(&doc, top.clone(), face.clone());
    near(&to_face["a"]["length"], 20.0);
    assert_eq!(to_face["b"]["kind"], "face");
    near(&to_face["between"]["distance"], 500.0_f64.sqrt());
    near_point(&to_face["between"]["on_a"], [20.0, 0.0, 10.0]);
    near_point(&to_face["between"]["main_points"][1], [40.0, 0.0, 20.0]);
    // The other way round.
    let from_face = pair(&doc, face, top.clone());
    near(&from_face["b"]["length"], 20.0);
    near(&from_face["between"]["distance"], 500.0_f64.sqrt());
    // Two open edges of one body, each its own edge.
    let bottom = open_edge(&doc, "F2.b0", [10.0, 0.0, 0.0]);
    let across = pair(&doc, top.clone(), bottom);
    near(&across["between"]["distance"], 10.0);
    near(&across["between"]["angle"], 0.0);
    let corner = pair(&doc, top, open_edge(&doc, "F2.b0", [0.0, 0.0, 5.0]));
    near(&corner["between"]["angle"], FRAC_PI_2);
    // Two round ones: their centres and their farthest points.
    let rounds = pair(
        &doc,
        open_edge(&doc, "F2.b0", HOLE),
        open_edge(&doc, "F2.b0", FAR_HOLE),
    );
    near(&rounds["a"]["circle"]["radius"], 2.0);
    near(&rounds["b"]["circle"]["radius"], 3.0);
    near(&rounds["between"]["center_distance"], 40.0);
    near(&rounds["between"]["axis_distance"], 40.0);
    near(&rounds["between"]["max_distance"], 45.0);
}

#[test]
fn an_open_edge_is_measured_where_its_occurrence_places_it() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Sheet", "transform": {
            "translation": [100, 20, 30], "rotation": {"axis": [0, 0, 1], "angle": FRAC_PI_2}}}),
    );
    surface(&mut doc, "F1");
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    // The component's point (x, y, z) is (100 - y, 20 + x, 30 + z).
    let mut hole = open_edge(&doc, "F2.b0", HOLE);
    for occurrence in [None, Some("O1"), Some("Sheet:1")] {
        if let Some(path) = occurrence {
            hole["occurrence"] = json!(path);
        }
        let measured = alone(&doc, hole.clone());
        near(&measured["length"], 4.0 * PI);
        near_point(&measured["circle"]["center"], [100.0, 30.0, 35.0]);
        near_point(&measured["axis"]["direction"], [-1.0, 0.0, 0.0]);
        assert_eq!(
            measured.get("occurrence"),
            occurrence.map(|_| json!("O1")).as_ref(),
            "{measured}"
        );
    }
}

#[test]
fn the_entity_the_view_lists_is_measured() {
    let mut doc = Document::new(MockKernel::default());
    surface(&mut doc, "F1");
    let name = json!({"at": TOP, "opening": opening(&doc, "F2.b0")}).to_string();
    let entity = json!({"kind": "edge", "owner": "F2.b0", "name": name, "occurrence": "",
                        "geometry": "line"});
    near(&alone(&doc, entity)["length"], 20.0);
}

#[test]
fn a_pick_that_is_no_open_edge_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    surface(&mut doc, "F1");
    let gone = "the surface has no open edge where it was picked: pick the edge again";
    let mut other = open_edge(&doc, "F2.b0", TOP);
    other["opening"]["index"] = json!(3);
    assert!(refused(&doc, other).contains(gone));
    let mut faces = open_edge(&doc, "F2.b0", TOP);
    faces["opening"]["faces"] = json!(["F2:top"]);
    assert!(refused(&doc, faces).contains(gone));
    let mut none = open_edge(&doc, "F2.b0", TOP);
    none["opening"]["faces"] = json!([]);
    assert!(refused(&doc, none).contains(gone));
    // Half a pick, and a pick of two things.
    let half = "an open edge is given by its \"opening\" and a point on it";
    let whole = json!({"body": "F2.b0", "opening": opening(&doc, "F2.b0")});
    assert!(refused(&doc, whole).contains(half));
    let point = json!({"body": "F2.b0", "at": TOP});
    assert!(refused(&doc, point).contains(half));
    let mut both = open_edge(&doc, "F2.b0", TOP);
    both["face"] = opening(&doc, "F2.b0")["faces"][0].clone();
    assert!(refused(&doc, both).contains("names one face, edge, open edge or vertex"));
    // The surface's edges gone.
    let pick = open_edge(&doc, "F2.b0", TOP);
    doc.kernel().free_edge_curves.borrow_mut().clear();
    assert!(refused(&doc, pick).contains(gone));
}
